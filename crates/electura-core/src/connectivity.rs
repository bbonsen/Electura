//! Copper connectivity of the board and the ratsnest of what is still unrouted.
//!
//! Copper items (pads, track segments, vias) of one net are connected when they share a copper
//! layer and touch. A zone is one conductor on its layer: until zones are poured for real, every
//! item of the zone's net on that layer that lies at least partly inside the zone outline counts
//! as connected to it.
//!
//! The pads of a net fall into islands of connected copper. A net is routed when it has one
//! island; otherwise the ratsnest holds the shortest set of airwires that would join them.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::board::{copper_items, CopperItem, Owner, Shape};
use crate::geom::{box_gap, clearance, overlaps_polygon, points_box, segment_closest, Grid};
use crate::model::*;
use crate::netlist::{natural_cmp, Netlist};

/// Copper closer than this (1 nm) touches.
pub const TOUCH: f64 = 1e-6;

/// A connection that still has to be routed: a straight line between two pieces of copper of
/// the same net that are not connected yet.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Airwire {
    pub net: String,
    /// End points: a pad or via centre, or the nearest point on a track's centre line.
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// What the ends are, as [`Owner::describe`] names them: `R1 pad 2`, `a track`, `a via`.
    pub from_item: String,
    pub to_item: String,
    /// Copper layer to start and end on. The same layer when the two ends share one.
    pub from_layer: usize,
    pub to_layer: usize,
}

/// How far one net is routed.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetStatus {
    pub name: String,
    /// Pads of the net on the board.
    pub pads: usize,
    /// Groups of pads that are connected among themselves; 1 means the net is fully routed.
    pub islands: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ratsnest {
    /// Ordered by net name, then position.
    pub airwires: Vec<Airwire>,
    /// Every net with two or more pads on the board, by name.
    pub nets: Vec<NetStatus>,
    /// Number of connections still to route (the number of airwires).
    pub unrouted: usize,
}

/// The ratsnest of the project's board; empty when there is no board.
pub fn ratsnest(project: &Project, netlist: &Netlist) -> Ratsnest {
    let Some(board) = &project.board else { return Ratsnest::default() };
    let items = copper_items(project, netlist);
    let boxes: Vec<[f64; 4]> = items.iter().map(|i| i.shape.bbox()).collect();
    let pairs = Grid::new(&boxes, TOUCH).pairs();
    solve(board, &items, &pairs).0
}

struct Uf(Vec<u32>);

impl Uf {
    fn find(&mut self, mut a: usize) -> usize {
        while self.0[a] as usize != a {
            self.0[a] = self.0[self.0[a] as usize];
            a = self.0[a] as usize;
        }
        a
    }

    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        // The smaller index stays the root, so the result does not depend on visiting order.
        if ra < rb {
            self.0[rb] = ra as u32;
        } else {
            self.0[ra] = rb as u32;
        }
    }
}

/// Where an airwire may attach to an item: the centre of a pad or via, the centre line of a
/// track segment.
fn anchor(item: &CopperItem) -> ([f64; 2], [f64; 2]) {
    match (&item.owner, item.shape.pts.as_slice()) {
        (Owner::Track { .. }, [a, b]) => (*a, *b),
        _ => (item.at, item.at),
    }
}

/// The layers an airwire between two items starts and ends on: a shared one when there is one,
/// else the two closest.
fn link_layers(a: &CopperItem, b: &CopperItem) -> (usize, usize) {
    if a.shares_layer(b) {
        let l = a.first_layer.max(b.first_layer);
        (l, l)
    } else if a.last_layer < b.first_layer {
        (a.last_layer, b.first_layer)
    } else {
        (a.first_layer, b.last_layer)
    }
}

/// The ratsnest for `items` (as [`copper_items`] gives them), and for every airwire the editor
/// ids of the two items it joins. `pairs` are the index pairs `(i, j)`, `i < j`, of all items
/// whose bounding boxes touch; pairs that are further apart may be in the list as well.
pub(crate) fn solve(board: &Board, items: &[CopperItem], pairs: &[(usize, usize)]) -> (Ratsnest, Vec<[String; 2]>) {
    // Nets by number, in name order; items without a net take no part.
    let mut names: Vec<&str> = items.iter().map(|i| i.net.as_str()).filter(|n| !n.is_empty()).collect();
    names.sort_by(|a, b| natural_cmp(a, b));
    names.dedup();
    let index: BTreeMap<&str, usize> = names.iter().enumerate().map(|(i, n)| (*n, i)).collect();
    let net_of: Vec<Option<usize>> = items.iter().map(|i| index.get(i.net.as_str()).copied()).collect();
    let mut by_net: Vec<Vec<usize>> = vec![Vec::new(); names.len()];
    for (i, net) in net_of.iter().enumerate() {
        if let Some(n) = net {
            by_net[*n].push(i);
        }
    }

    // Join what touches. Zones come after the items in the numbering.
    let mut uf = Uf((0..(items.len() + board.zones.len()) as u32).collect());
    for &(i, j) in pairs {
        if net_of[i].is_some() && net_of[i] == net_of[j] && items[i].shares_layer(&items[j]) && clearance(&items[i].shape, &items[j].shape) <= TOUCH {
            uf.union(i, j);
        }
    }
    // The pieces of one pad are one conductor, whatever its outlines look like.
    for (i, item) in items.iter().enumerate() {
        if i > 0 && item.piece > 0 {
            uf.union(i - 1, i);
        }
    }
    let zone_boxes: Vec<[f64; 4]> = board.zones.iter().map(|z| points_box(&z.outline)).collect();
    for (k, zone) in board.zones.iter().enumerate() {
        if zone.outline.len() < 3 || zone.net.is_empty() {
            continue;
        }
        if let Some(&net) = index.get(zone.net.as_str()) {
            for &i in &by_net[net] {
                let item = &items[i];
                if item.on_layer(zone.layer) && box_gap(&item.shape.bbox(), &zone_boxes[k]) <= 0.0 && overlaps_polygon(&item.shape, &zone.outline) {
                    uf.union(i, items.len() + k);
                }
            }
        }
        // Zones of one net that overlap on a layer are one conductor.
        for (m, other) in board.zones.iter().enumerate().skip(k + 1) {
            if other.net == zone.net
                && other.layer == zone.layer
                && box_gap(&zone_boxes[k], &zone_boxes[m]) <= 0.0
                && overlaps_polygon(&Shape { pts: zone.outline.clone(), r: 0.0 }, &other.outline)
            {
                uf.union(items.len() + k, items.len() + m);
            }
        }
    }

    let mut found: Vec<(Airwire, [String; 2])> = Vec::new();
    let mut nets = Vec::new();
    for (n, name) in names.iter().enumerate() {
        let pads = by_net[n].iter().filter(|&&i| items[i].piece == 0 && matches!(items[i].owner, Owner::Pad { .. })).count();
        if pads < 2 {
            continue;
        }
        // Islands in the order of their first pad; copper that reaches no pad belongs to none.
        let mut island_of_root: BTreeMap<usize, usize> = BTreeMap::new();
        for &i in &by_net[n] {
            if matches!(items[i].owner, Owner::Pad { .. }) {
                let next = island_of_root.len();
                island_of_root.entry(uf.find(i)).or_insert(next);
            }
        }
        let mut islands: Vec<Vec<usize>> = vec![Vec::new(); island_of_root.len()];
        for &i in &by_net[n] {
            if let Some(&k) = island_of_root.get(&uf.find(i)) {
                islands[k].push(i);
            }
        }
        nets.push(NetStatus { name: name.to_string(), pads, islands: islands.len() });
        for link in spanning_links(items, &islands) {
            let (ia, ib) = (&items[link.from], &items[link.to]);
            let (from_layer, to_layer) = link_layers(ia, ib);
            let mut wire = Airwire {
                net: name.to_string(),
                from: link.p,
                to: link.q,
                from_item: ia.owner.describe(),
                to_item: ib.owner.describe(),
                from_layer,
                to_layer,
            };
            let mut ids = [ia.owner.item().to_string(), ib.owner.item().to_string()];
            // Left to right (then top to bottom), whichever island the search started from.
            if wire.to[0].total_cmp(&wire.from[0]).then(wire.to[1].total_cmp(&wire.from[1])).is_lt() {
                std::mem::swap(&mut wire.from, &mut wire.to);
                std::mem::swap(&mut wire.from_item, &mut wire.to_item);
                std::mem::swap(&mut wire.from_layer, &mut wire.to_layer);
                ids.swap(0, 1);
            }
            found.push((wire, ids));
        }
    }
    found.sort_by(|(a, _), (b, _)| {
        natural_cmp(&a.net, &b.net)
            .then(a.from[0].total_cmp(&b.from[0]))
            .then(a.from[1].total_cmp(&b.from[1]))
            .then(a.to[0].total_cmp(&b.to[0]))
            .then(a.to[1].total_cmp(&b.to[1]))
    });
    let (airwires, ids): (Vec<Airwire>, Vec<[String; 2]>) = found.into_iter().unzip();
    (Ratsnest { unrouted: airwires.len(), airwires, nets }, ids)
}

/// Where airwires may attach to one copper item: its anchor segment (a point for pads and vias)
/// and the box around it.
struct Reach {
    item: usize,
    a: [f64; 2],
    b: [f64; 2],
    bounds: [f64; 4],
}

/// A candidate airwire: two items and the closest points of their anchors.
#[derive(Clone, Copy)]
struct Link {
    length: f64,
    from: usize,
    to: usize,
    p: [f64; 2],
    q: [f64; 2],
}

/// The shortest links that join all islands into one (a minimum spanning tree, grown from the
/// first island). Each link runs from an item of the tree so far to an item of the island it adds.
fn spanning_links(items: &[CopperItem], islands: &[Vec<usize>]) -> Vec<Link> {
    let count = islands.len();
    let mut links = Vec::new();
    if count < 2 {
        return links;
    }
    let reach = |&item: &usize| {
        let (a, b) = anchor(&items[item]);
        Reach { item, a, b, bounds: [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])] }
    };
    let reaches: Vec<Vec<Reach>> = islands.iter().map(|members| members.iter().map(reach).collect()).collect();

    // Per island outside the tree: its shortest link to the tree so far.
    let mut best = vec![Link { length: f64::INFINITY, from: 0, to: 0, p: [0.0; 2], q: [0.0; 2] }; count];
    let mut in_tree = vec![false; count];
    let mut newest = 0;
    in_tree[0] = true;
    for _ in 1..count {
        for a in &reaches[newest] {
            for j in (0..count).filter(|&j| !in_tree[j]) {
                for b in &reaches[j] {
                    // The boxes are never further apart than the anchors themselves.
                    if box_gap(&a.bounds, &b.bounds) >= best[j].length {
                        continue;
                    }
                    let (length, p, q) = segment_closest(a.a, a.b, b.a, b.b);
                    if length < best[j].length {
                        best[j] = Link { length, from: a.item, to: b.item, p, q };
                    }
                }
            }
        }
        let next = (0..count).filter(|&j| !in_tree[j]).min_by(|&a, &b| best[a].length.total_cmp(&best[b].length).then(a.cmp(&b)));
        // Nothing reachable is left only when coordinates are not numbers; leave those alone.
        let Some(next) = next.filter(|&j| best[j].length.is_finite()) else { break };
        links.push(best[next]);
        in_tree[next] = true;
        newest = next;
    }
    links
}

//! The copper of zones.
//!
//! A zone in the project is an outline with a net; how much copper it gets follows from everything
//! else on the board. [`pour`] computes it, so that the check, the ratsnest, the fabrication files
//! and the analysis all see the same copper. The result is never stored in the project.
//!
//! What a zone gets, in this order:
//!
//! 1. its outline, less the board edge, cut-outs and keep-outs, less the copper of other nets and
//!    unplated holes, and less what a zone of another net with a higher priority got, each with its
//!    clearance;
//! 2. less whatever is narrower than [`min_width`];
//! 3. pads of its own net stand in a gap that bridges cross ([`Thermal`]); vias and tracks of its net
//!    lie in solid copper;
//! 4. pieces that reach no pad of the net are left out.
//!
//! Zones of the same priority that overlap: the smaller one goes first. Zones of one net may overlap
//! freely; each is poured by itself, and together they are one conductor.
//!
//! The last results are remembered ([`Memory`]): after an edit only the zones whose surroundings
//! changed are poured again.

use crate::board::{copper_items, placed_pads, rules_for, CopperItem, Owner, PlacedPad, Shape};
use crate::clip::{self, filled, grown, to_mm, to_nm, Inside, Piece, Scene, LIMIT, NM};
use crate::geom::{box_gap, clearance, point_shape_distance, points_box, segment_distance, signed_area2, Grid};
use crate::model::*;
use crate::netlist::netlist;
use crate::shape;
use serde::Serialize;
use std::borrow::Cow;

/// The copper of one zone.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PouredZone {
    /// Id of the zone.
    pub zone: Id,
    pub net: String,
    /// Index into [`crate::Stackup::copper`].
    pub layer: usize,
    /// Separate pieces of copper; they do not touch each other.
    pub areas: Vec<Area>,
}

/// One connected piece of copper: everything inside `outline` that is in none of the `holes`.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    pub outline: Vec<[f64; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<[f64; 2]>>,
}

/// The copper of every zone of the board, in the order of the zones. A zone that ends up without
/// copper is listed with no areas.
pub fn pour(project: &Project) -> Vec<PouredZone> {
    if project.board.as_ref().is_none_or(|b| b.zones.is_empty()) {
        return Vec::new();
    }
    let netlist = netlist(project);
    let items = copper_items(project, &netlist);
    let pads = placed_pads(project, &netlist);
    pour_with(project, &items, &pads).zones(project)
}

/// The narrowest copper a zone gets.
pub fn min_width(rules: &DesignRules) -> f64 {
    rules.min_track_width.max(0.1)
}

/// How pads are joined to a zone that does not say it itself.
pub const THERMAL: Thermal = Thermal { gap: 0.5, bridge: 0.5 };

/// The distance a zone keeps from copper of other nets that asks for no more than that itself.
pub fn zone_clearance(rules: &DesignRules, zone: &Zone) -> f64 {
    zone.clearance.unwrap_or_else(|| rules_for(rules, &zone.net).clearance).max(0.0)
}

/// The distance between unplated holes and copper, and between any two holes, where the rules do
/// not say.
pub const HOLE_CLEARANCE: f64 = 0.25;

pub fn hole_clearance(rules: &DesignRules) -> f64 {
    rules.hole_clearance.unwrap_or(HOLE_CLEARANCE).max(0.0)
}

/// Kept on top of every distance, so that rounding never eats into one.
const SPARE: f64 = 0.0005;

/// A drilled or milled hole of the board.
pub(crate) struct Hole {
    pub shape: Shape,
    pub first_layer: usize,
    pub last_layer: usize,
    pub plated: bool,
    /// Empty for an unplated hole.
    pub net: String,
    pub owner: Owner,
}

pub(crate) fn holes(board: &Board, pads: &[PlacedPad]) -> Vec<Hole> {
    let of_pad = |p: &PlacedPad| {
        let plated = p.kind != PadKind::Npth;
        Some(Hole {
            shape: p.hole()?,
            first_layer: p.first_layer,
            last_layer: p.last_layer,
            plated,
            net: if plated { p.net.clone() } else { String::new() },
            owner: Owner::Pad { reference: p.reference.clone(), number: p.number.clone() },
        })
    };
    let of_via = |v: &Via| Hole {
        shape: Shape::circle(v.x, v.y, v.drill / 2.0),
        first_layer: v.from.min(v.to),
        last_layer: v.from.max(v.to),
        plated: true,
        net: v.net.clone(),
        owner: Owner::Via { id: v.id.clone() },
    };
    pads.iter().filter_map(of_pad).chain(board.vias.iter().filter(|v| v.drill > 0.0).map(of_via)).collect()
}

// ---------------------------------------------------------------------------------------------
// The result, with what the check wants to know about it

/// The copper of one zone and what it touches.
#[derive(Default)]
pub(crate) struct Fill {
    pub pieces: Vec<Piece>,
    /// Per piece: the copper items of the zone's net it touches.
    pub touches: Vec<Vec<usize>>,
    /// Pads of the net that stand in a gap in the zone, as an index into the copper items, and how
    /// many bridges each has.
    pub bridges: Vec<(usize, usize)>,
    /// Pieces that were left out because they reach no pad.
    pub islands: usize,
}

pub(crate) struct Poured {
    /// By zone.
    pub fills: Vec<Fill>,
    /// Pieces of two zones of one net that overlap: `[zone, piece]` each.
    pub joined: Vec<[[usize; 2]; 2]>,
}

impl Poured {
    pub fn zones(&self, project: &Project) -> Vec<PouredZone> {
        let zones = project.board.iter().flat_map(|b| &b.zones);
        let ring = |r: &Vec<clip::Point>| r.iter().map(|&p| to_mm(p)).collect::<Vec<_>>();
        zones
            .zip(&self.fills)
            .map(|(z, fill)| PouredZone {
                zone: z.id.clone(),
                net: z.net.clone(),
                layer: z.layer,
                areas: fill.pieces.iter().map(|p| Area { outline: ring(&p.outline), holes: p.holes.iter().map(ring).collect() }).collect(),
            })
            .collect()
    }
}

/// Finds what is near the copper of a zone.
pub(crate) struct Near {
    inside: Inside,
    lines: Vec<[[f64; 2]; 2]>,
    owner: Vec<usize>,
    grid: Grid,
}

impl Near {
    pub fn new(pieces: &[Piece]) -> Near {
        let mut lines = Vec::new();
        let mut owner = Vec::new();
        for (k, ring) in pieces.iter().enumerate().flat_map(|(k, p)| p.rings().map(move |r| (k, r))) {
            for i in 0..ring.len() {
                lines.push([to_mm(ring[i]), to_mm(ring[(i + 1) % ring.len()])]);
                owner.push(k);
            }
        }
        let boxes: Vec<[f64; 4]> = lines.iter().map(|l| points_box(l)).collect();
        Near { inside: Inside::new(pieces), grid: Grid::new(&boxes, 1e-6), lines, owner }
    }

    /// The pieces within `reach` of a shape; 0 for those that touch it.
    pub fn pieces(&self, shape: &Shape, reach: f64) -> Vec<usize> {
        let mut found: Vec<usize> = shape.pts.first().and_then(|&p| self.inside.piece_at(to_nm(p))).into_iter().collect();
        self.lines_near(shape, reach, |k, _| {
            if !found.contains(&self.owner[k]) {
                found.push(self.owner[k]);
            }
        });
        found
    }

    fn lines_near(&self, shape: &Shape, reach: f64, mut found: impl FnMut(usize, f64)) {
        let b = shape.bbox();
        self.grid.query([b[0] - reach, b[1] - reach, b[2] + reach, b[3] + reach], |k| {
            let line = Shape { pts: self.lines[k].to_vec(), r: 0.0 };
            let gap = crate::geom::figure_gap(&line.pts, &shape.pts).0 - shape.r.max(0.0);
            if gap <= reach + 1e-6 {
                found(k, gap);
            }
        });
    }

    /// How far a shape is from the copper when that is less than `reach`, and the line of the
    /// copper's edge that is closest to it. Zero or less when they touch.
    pub fn gap(&self, shape: &Shape, reach: f64) -> Option<(f64, [[f64; 2]; 2])> {
        let mut best: Option<(f64, usize)> = None;
        self.lines_near(shape, reach, |k, gap| {
            if best.is_none_or(|b| gap < b.0) {
                best = Some((gap, k));
            }
        });
        if let Some(&p) = shape.pts.first().filter(|&&p| self.inside.piece_at(to_nm(p)).is_some()) {
            return Some((0.0, [p, p]));
        }
        best.map(|(gap, k)| (gap, self.lines[k]))
    }
}

// ---------------------------------------------------------------------------------------------
// Pouring

/// [`pour`] for copper that is already at hand; the result refers to `items` by index.
pub(crate) fn pour_with(project: &Project, items: &[CopperItem], pads: &[PlacedPad]) -> Poured {
    let Some(board) = &project.board else { return Poured { fills: Vec::new(), joined: Vec::new() } };
    let zones = &board.zones;
    let boxes: Vec<[f64; 4]> = zones.iter().map(|z| points_box(&z.outline)).collect();
    let sizes: Vec<f64> = zones.iter().map(|z| signed_area2(&z.outline).abs()).collect();
    let mut order: Vec<usize> = (0..zones.len()).filter(|&k| zones[k].outline.len() >= 3 && zones[k].layer < board.stackup.copper.len()).collect();
    order.sort_by(|&a, &b| zones[b].priority.cmp(&zones[a].priority).then(sizes[a].total_cmp(&sizes[b])).then(a.cmp(&b)));

    let ground = Ground::new(board, items, pads);
    let mut fills: Vec<Fill> = zones.iter().map(|_| Fill::default()).collect();
    let mut again = vec![true; zones.len()];
    let in_the_way = |above: usize, k: usize| zones[above].layer == zones[k].layer && zones[above].net != zones[k].net && box_gap(&boxes[above], &boxes[k]) <= 0.0;
    // Which pieces are islands is known once all zones of a net are poured. A piece that is left
    // out makes room for the zones below it; those that were poured before have to be done again.
    // That settles after a round or two, and mostly there is just one.
    for _ in 0..4 {
        let todo: Vec<usize> = order.iter().copied().filter(|&k| std::mem::take(&mut again[k])).collect();
        if todo.is_empty() {
            break;
        }
        for (n, &k) in todo.iter().enumerate() {
            let place = order.iter().position(|&o| o == k).unwrap_or(0);
            // Those that go first and are in the way.
            let above: Vec<(&Zone, &[Piece])> = order[..place].iter().filter(|&&m| in_the_way(m, k)).map(|&m| (&zones[m], fills[m].pieces.as_slice())).collect();
            fills[k] = ground.pour(&zones[k], &boxes[k], &above);
            let net = zones[k].net.as_str();
            if net.is_empty() || todo[n + 1..].iter().any(|&m| zones[m].net == net) {
                continue;
            }
            let together = joined(Some(net), zones, &boxes, &fills);
            let dropped = drop_islands(net, zones, items, &mut fills, &together);
            for m in (0..zones.len()).filter(|&m| dropped[m]) {
                let below = order.iter().position(|&o| o == m).unwrap_or(0) + 1;
                for &l in order[below..].iter().filter(|&&l| in_the_way(m, l) && !todo[n + 1..].contains(&l)) {
                    again[l] = true;
                }
            }
        }
    }
    let joined = joined(None, zones, &boxes, &fills);
    Poured { fills, joined }
}

/// Pieces of different zones of one net on one layer that touch; of all nets or of one.
fn joined(net: Option<&str>, zones: &[Zone], boxes: &[[f64; 4]], fills: &[Fill]) -> Vec<[[usize; 2]; 2]> {
    let mut out = Vec::new();
    for a in 0..zones.len() {
        for b in a + 1..zones.len() {
            if net.is_some_and(|n| n != zones[a].net) || zones[a].net != zones[b].net || zones[a].layer != zones[b].layer || box_gap(&boxes[a], &boxes[b]) > 0.0 || fills[a].pieces.is_empty() {
                continue;
            }
            let near = Near::new(&fills[b].pieces);
            for (i, piece) in fills[a].pieces.iter().enumerate() {
                let mut met: Vec<usize> = Vec::new();
                for ring in piece.rings() {
                    for k in 0..ring.len() {
                        let line = [to_mm(ring[k]), to_mm(ring[(k + 1) % ring.len()])];
                        near.grid.query(points_box(&line), |j| {
                            let m = near.lines[j];
                            if !met.contains(&near.owner[j]) && segment_distance(line[0], line[1], m[0], m[1]) <= 1e-6 {
                                met.push(near.owner[j]);
                            }
                        });
                    }
                }
                met.extend(near.inside.piece_at(piece.outline[0]));
                // Pieces of b that lie wholly inside this one.
                let own = Inside::new(std::slice::from_ref(piece));
                met.extend((0..fills[b].pieces.len()).filter(|&j| own.piece_at(fills[b].pieces[j].outline[0]).is_some()));
                met.sort_unstable();
                met.dedup();
                out.extend(met.into_iter().map(|j| [[a, i], [b, j]]));
            }
        }
    }
    out
}

/// Take out the pieces of a net that reach none of its pads, by whatever way: over tracks, vias and other
/// zones too. Tells which zones lost one.
fn drop_islands(net: &str, zones: &[Zone], items: &[CopperItem], fills: &mut [Fill], joined: &[[[usize; 2]; 2]]) -> Vec<bool> {
    let mut dropped = vec![false; zones.len()];
    // Copper of the net: the items first, then the pieces of its zones.
    let mine: Vec<usize> = (0..items.len()).filter(|&i| items[i].net == net).collect();
    let place = |i: usize| mine.binary_search(&i).ok();
    let mut first = vec![usize::MAX; zones.len()];
    let mut count = mine.len();
    for (k, _) in zones.iter().enumerate().filter(|(_, z)| z.net == net) {
        first[k] = count;
        count += fills[k].pieces.len();
    }
    let mut links: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut link = |a: usize, b: usize| {
        links[a].push(b);
        links[b].push(a);
    };
    for (k, _) in zones.iter().enumerate().filter(|(_, z)| z.net == net) {
        for (i, touches) in fills[k].touches.iter().enumerate() {
            touches.iter().filter_map(|&t| place(t)).for_each(|t| link(first[k] + i, t));
        }
    }
    for [a, b] in joined.iter().filter(|[a, _]| zones[a[0]].net == net) {
        link(first[a[0]] + a[1], first[b[0]] + b[1]);
    }
    let boxes: Vec<[f64; 4]> = mine.iter().map(|&i| items[i].shape.bbox()).collect();
    for (a, b) in Grid::new(&boxes, 1e-6).pairs() {
        let (x, y) = (&items[mine[a]], &items[mine[b]]);
        if x.shares_layer(y) && clearance(&x.shape, &y.shape) <= 1e-6 {
            link(a, b);
        }
    }
    // Everything that hangs together with a pad.
    let mut reached = vec![false; count];
    let mut stack: Vec<usize> = (0..mine.len()).filter(|&i| matches!(items[mine[i]].owner, Owner::Pad { .. })).collect();
    stack.iter().for_each(|&i| reached[i] = true);
    while let Some(i) = stack.pop() {
        for &j in &links[i] {
            if !std::mem::replace(&mut reached[j], true) {
                stack.push(j);
            }
        }
    }
    for (k, _) in zones.iter().enumerate().filter(|(_, z)| z.net == net) {
        let fill = &mut fills[k];
        let keep = &reached[first[k]..first[k] + fill.pieces.len()];
        if keep.contains(&false) {
            dropped[k] = true;
            fill.islands += keep.iter().filter(|k| !**k).count();
            let mut it = keep.iter();
            fill.pieces.retain(|_| *it.next().unwrap_or(&true));
            let mut it = keep.iter();
            fill.touches.retain(|_| *it.next().unwrap_or(&true));
        }
    }
    dropped
}

/// Something a zone keeps away from.
struct Obstacle {
    shape: Shape,
    gap: f64,
}

/// What every zone of the board is poured on.
struct Ground<'a> {
    board: &'a Board,
    items: &'a [CopperItem],
    /// Clearance the net of each item asks for.
    asks: Vec<f64>,
    /// The placed pad of every pad item.
    pad_of: Vec<Option<&'a PlacedPad>>,
    /// Every hole, with the pad or via it is in; unplated ones belong to no net.
    holes: Vec<Hole>,
    /// The board without its cut-outs; empty when it has no outline.
    plate: Vec<Piece>,
    /// Every line of the outline and the cut-outs.
    rim: Vec<[[f64; 2]; 2]>,
    /// The cut-outs as points.
    cuts: Vec<Cow<'a, [[f64; 2]]>>,
}

fn lines(ring: &[[f64; 2]]) -> impl Iterator<Item = [[f64; 2]; 2]> + '_ {
    (0..ring.len()).map(|i| [ring[i], ring[(i + 1) % ring.len()]])
}

impl<'a> Ground<'a> {
    fn new(board: &'a Board, items: &'a [CopperItem], pads: &'a [PlacedPad]) -> Ground<'a> {
        let mut known: Vec<(&str, f64)> = Vec::new();
        let asks = items
            .iter()
            .map(|item| match known.iter().rev().find(|k| k.0 == item.net) {
                Some(k) => k.1,
                None => {
                    let c = rules_for(&board.rules, &item.net).clearance;
                    known.push((&item.net, c));
                    c
                }
            })
            .collect();
        // The items list the pads in the same order, some of them in several pieces.
        let mut left = pads.iter().filter(|p| p.kind != PadKind::Npth && !p.outlines().is_empty());
        let mut last = None;
        let pad_of = items
            .iter()
            .map(|item| {
                if !matches!(item.owner, Owner::Pad { .. }) {
                    return None;
                }
                if item.piece == 0 {
                    last = left.next();
                }
                last
            })
            .collect();
        let mut plate = Vec::new();
        let mut rim: Vec<[[f64; 2]; 2]> = Vec::new();
        let (outline, cuts) = (shape::outline(board), shape::cutouts(board));
        if outline.len() >= 3 {
            let mut scene = Scene::default();
            filled(&outline).iter().for_each(|p| scene.add_piece(0, p));
            for cut in cuts.iter().filter(|c| c.len() >= 3) {
                filled(cut).iter().for_each(|p| scene.add_piece(1, p));
            }
            plate = scene.combine(|w| w[0] > 0 && w[1] <= 0);
            rim.extend(lines(&outline));
        }
        rim.extend(cuts.iter().filter(|c| c.len() >= 3).flat_map(|c| lines(c)));
        Ground { board, items, asks, pad_of, holes: holes(board, pads), plate, rim, cuts }
    }

    fn pour(&self, zone: &Zone, area: &[f64; 4], above: &[(&Zone, &[Piece])]) -> Fill {
        let rules = &self.board.rules;
        let own = zone_clearance(rules, zone);
        let width = min_width(rules);
        let thermal = zone.thermal.unwrap_or(THERMAL);
        let stands = thermal.gap > 0.0;
        let is_own = |item: &CopperItem| !zone.net.is_empty() && item.net == zone.net;
        let close = |shape: &Shape, by: f64| box_gap(&shape.bbox(), area) <= by;

        // What has to stay free, as shapes with a distance.
        let mut obstacles: Vec<Obstacle> = Vec::new();
        let mut pads: Vec<usize> = Vec::new();
        for (i, item) in self.items.iter().enumerate().filter(|(_, item)| item.on_layer(zone.layer)) {
            if is_own(item) {
                if self.pad_of[i].is_some() && item.piece == 0 && stands {
                    pads.push(i);
                }
                continue;
            }
            let gap = own.max(self.asks[i]) + SPARE;
            if close(&item.shape, gap + width) {
                obstacles.push(Obstacle { shape: item.shape.clone(), gap });
            }
        }
        // Around the holes of other nets the ring of copper mostly keeps enough distance by itself.
        let gap = hole_clearance(rules) + SPARE;
        for hole in self.holes.iter().filter(|h| h.first_layer <= zone.layer && zone.layer <= h.last_layer && (h.net.is_empty() || h.net != zone.net)) {
            let gap = if hole.plated { gap } else { gap.max(own + SPARE) };
            if close(&hole.shape, gap + width) {
                obstacles.push(Obstacle { shape: hole.shape.clone(), gap });
            }
        }
        let edge = |l: [[f64; 2]; 2], gap: f64| Obstacle { shape: Shape::capsule(l[0], l[1], 0.0), gap };
        let rim = rules.edge_clearance.max(0.0) + SPARE;
        obstacles.extend(self.rim.iter().map(|&l| edge(l, rim)).filter(|o| close(&o.shape, rim + width)));

        let keepouts: Vec<&Keepout> = self.board.keepouts.iter().filter(|k| k.copper && k.outline.len() >= 3 && (k.layers.is_empty() || k.layers.contains(&zone.layer))).collect();
        let above: Vec<(f64, &[Piece])> = above.iter().map(|(other, pieces)| (own.max(zone_clearance(rules, other)) + SPARE, *pieces)).collect();
        // The pieces of a pad are one after the other in the list.
        pads.retain(|&i| self.pad_shapes(i).any(|s| close(s, thermal.gap)));

        let mut key = Key::default();
        key.ring(&zone.outline);
        key.numbers(&[own, width, thermal.gap, thermal.bridge]);
        obstacles.iter().for_each(|o| _ = key.shape(&o.shape).numbers(&[o.gap]));
        key.pieces(&self.plate);
        self.cuts.iter().for_each(|c| key.ring(c));
        key.count(keepouts.len());
        keepouts.iter().for_each(|k| key.ring(&k.outline));
        above.iter().for_each(|&(gap, pieces)| key.numbers(&[gap]).pieces(pieces));
        for (i, pad) in pads.iter().filter_map(|&i| Some((i, self.pad_of[i]?))) {
            key.numbers(&[pad.x, pad.y, pad.rot, pad.w, pad.h]).count(pad.shape as usize);
            pad.hole().iter().chain(self.pad_shapes(i)).for_each(|s| _ = key.shape(s));
        }
        let (pieces, counts) = Memory::get(key.0, || self.copper(zone, &thermal, obstacles, &keepouts, &above, &pads));
        let bridges = pads.into_iter().zip(counts).collect();

        // What it touches, for the ratsnest and for telling islands.
        let near = Near::new(&pieces);
        let mut touches: Vec<Vec<usize>> = vec![Vec::new(); pieces.len()];
        for (i, item) in self.items.iter().enumerate().filter(|(_, item)| is_own(item) && item.on_layer(zone.layer) && close(&item.shape, 0.0)) {
            near.pieces(&item.shape, 0.0).into_iter().for_each(|k| touches[k].push(i));
        }
        Fill { pieces, touches, bridges, islands: 0 }
    }

    fn pad_shapes(&self, i: usize) -> impl Iterator<Item = &'a Shape> + '_ {
        (i..self.items.len()).take_while(move |&j| j == i || self.items[j].piece > 0).map(|j| &self.items[j].shape)
    }

    /// The copper of a zone, and the number of bridges of each pad. Whatever this looks at has to
    /// be in the [`Key`] that [`Ground::pour`] makes.
    fn copper(&self, zone: &Zone, thermal: &Thermal, mut obstacles: Vec<Obstacle>, keepouts: &[&Keepout], above: &[(f64, &[Piece])], pads: &[usize]) -> (Vec<Piece>, Vec<usize>) {
        let width = min_width(&self.board.rules);
        // Just under half the width, so that copper of exactly that width stays.
        let half = width / 2.0 - SPARE;
        let edge = |l: [[f64; 2]; 2], gap: f64| Obstacle { shape: Shape::capsule(l[0], l[1], 0.0), gap };

        // The copper before pads are cut free, less a strip of half the smallest width all around.
        let outline = filled(&zone.outline);
        let mut scene = Scene::default();
        outline.iter().for_each(|p| scene.add_piece(0, p));
        if !self.plate.is_empty() {
            scene.add(1, &[[-LIMIT, -LIMIT], [LIMIT, -LIMIT], [LIMIT, LIMIT], [-LIMIT, LIMIT]]);
            for ring in self.plate.iter().flat_map(Piece::rings) {
                scene.add_weighted(1, ring, -1);
            }
        }
        if self.plate.is_empty() {
            for cut in self.cuts.iter().filter(|c| c.len() >= 3) {
                filled(cut).iter().for_each(|p| scene.add_piece(1, p));
            }
        }
        for k in keepouts {
            filled(&k.outline).iter().for_each(|p| scene.add_piece(1, p));
            obstacles.extend(lines(&k.outline).map(|l| edge(l, 0.0)));
        }
        // Bridges may cross the outline of the zone; they are cut off there.
        for l in lines(&zone.outline) {
            scene.add(1, &grown(&l, half));
        }
        // The stretches of a track are cut out as one band: an arc is many short ones.
        let follows = |a: &Obstacle, b: &Obstacle| {
            a.shape.pts.len() == 2 && b.shape.pts.len() == 2 && a.shape.pts[1] == b.shape.pts[0] && a.shape.r == b.shape.r && a.gap == b.gap
        };
        for line in obstacles.chunk_by(follows) {
            let r = line[0].shape.r + line[0].gap + half;
            if let [one] = line {
                scene.add(1, &grown(&one.shape.pts, r));
            } else {
                let pts: Vec<[f64; 2]> = line[..1].iter().flat_map(|o| o.shape.pts.iter().copied()).chain(line[1..].iter().map(|o| o.shape.pts[1])).collect();
                scene.add(1, &clip::stroked(&pts, r));
            }
        }
        for &(gap, pieces) in above {
            for p in clip::offset(pieces, (gap + half) * NM, true) {
                scene.add_piece(1, &p);
            }
            for ring in pieces.iter().flat_map(|p| p.rings()) {
                obstacles.extend((0..ring.len()).map(|i| edge([to_mm(ring[i]), to_mm(ring[(i + 1) % ring.len()])], gap)));
            }
        }
        for shape in pads.iter().flat_map(|&i| self.pad_shapes(i)) {
            scene.add(1, &grown(&shape.pts, shape.r + thermal.gap + half));
        }
        let core = scene.combine(|w| w[0] > 0 && w[1] <= 0);
        // Growing it back by the same amount brings back everything but the parts that were too
        // narrow to be left.
        let mut pieces = clip::offset(&core, half * NM, false);

        let mut bridges = Vec::new();
        if !pads.is_empty() && thermal.bridge > 0.0 {
            let boxes: Vec<[f64; 4]> = obstacles.iter().map(|o| o.shape.bbox()).collect();
            let widest = obstacles.iter().map(|o| o.gap).fold(0.0, f64::max);
            let grid = Grid::new(&boxes, widest);
            let free = |bridge: &Shape| {
                let mut free = true;
                grid.query(bridge.bbox(), |k| free = free && clearance(bridge, &obstacles[k].shape) >= obstacles[k].gap - 1e-6);
                free
            };
            let inside = Inside::new(&pieces);
            let zone_area = Inside::new(&outline);
            let has = |area: &Inside, p: [f64; 2]| area.piece_at(to_nm(p)).is_some();
            let mut spokes: Vec<Spoke> = Vec::new();
            for &i in pads {
                let Some(pad) = self.pad_of[i] else { continue };
                let shapes: Vec<&Shape> = self.pad_shapes(i).collect();
                spokes.extend(Spoke::of(i, pad, &shapes, thermal, width, &free, &|p| has(&inside, p), &|p| has(&zone_area, p)));
            }
            // Two pads next to each other whose gaps meet: bridges that run into each other join
            // the pads, though neither reaches the copper.
            for a in 0..spokes.len() {
                for b in a + 1..spokes.len() {
                    if spokes[a].pad != spokes[b].pad && spokes[a].holds(spokes[b].end) && spokes[b].holds(spokes[a].end) {
                        (spokes[a].lands, spokes[b].lands) = (true, true);
                    }
                }
            }
            spokes.retain(|s| s.lands);
            bridges = pads.iter().map(|&i| spokes.iter().filter(|s| s.pad == i).count()).collect();
            if !spokes.is_empty() {
                let mut scene = Scene::default();
                const COPPER: i32 = 1 << 16;
                for ring in pieces.iter().flat_map(Piece::rings) {
                    scene.add_weighted(0, ring, COPPER);
                }
                spokes.iter().for_each(|s| scene.add(0, &grown(&s.whole.pts, 0.0)));
                outline.iter().for_each(|p| scene.add_piece(1, p));
                // Nothing across the hole of a pad.
                for hole in pads.iter().filter_map(|&i| self.pad_of[i]?.hole()) {
                    scene.add_weighted(1, &grown(&hole.pts, hole.r), -COPPER);
                }
                pieces = scene.combine(|w| w[1] > -COPPER / 2 && (w[0] >= COPPER || w[0] > 0 && w[1] > 0));
            }
        }
        (pieces, bridges)
    }
}

/// Everything the copper of a zone follows from, as one row of numbers.
#[derive(Default)]
struct Key(Vec<u64>);

impl Key {
    fn count(&mut self, n: usize) {
        self.0.push(n as u64);
    }

    fn numbers(&mut self, numbers: &[f64]) -> &mut Key {
        self.0.extend(numbers.iter().map(|v| v.to_bits()));
        self
    }

    fn ring(&mut self, pts: &[[f64; 2]]) {
        self.count(pts.len());
        self.numbers(pts.as_flattened());
    }

    fn shape(&mut self, shape: &Shape) -> &mut Key {
        self.ring(&shape.pts);
        self.numbers(&[shape.r])
    }

    fn pieces(&mut self, pieces: &[Piece]) {
        self.count(pieces.len());
        for p in pieces {
            self.count(p.holes.len());
            for ring in p.rings() {
                self.count(ring.len());
                self.0.extend(ring.iter().flat_map(|q| [q[0] as u64, q[1] as u64]));
            }
        }
    }
}

/// The zones poured last, the latest at the end, each with everything it follows from. A zone is taken
/// from here only when all of that is exactly the same, so the result never depends on it.
#[derive(Default)]
struct Memory(Vec<Remembered>);

struct Remembered {
    key: Vec<u64>,
    pieces: Vec<Piece>,
    bridges: Vec<usize>,
}

impl Remembered {
    /// Roughly, in numbers of eight bytes.
    fn size(&self) -> usize {
        self.key.len() + self.bridges.len() + 2 * self.pieces.iter().flat_map(Piece::rings).map(Vec::len).sum::<usize>()
    }
}

thread_local! {
    static MEMORY: std::cell::RefCell<Memory> = std::cell::RefCell::default();
}

impl Memory {
    /// 24 MB, some thirty zones of a large board.
    const ROOM: usize = 3 << 20;

    fn get(key: Vec<u64>, pour: impl FnOnce() -> (Vec<Piece>, Vec<usize>)) -> (Vec<Piece>, Vec<usize>) {
        let known = MEMORY.with_borrow_mut(|m| {
            let at = m.0.iter().rposition(|r| r.key == key)?;
            let hit = m.0.remove(at);
            let copy = (hit.pieces.clone(), hit.bridges.clone());
            m.0.push(hit);
            Some(copy)
        });
        known.unwrap_or_else(|| {
            let (pieces, bridges) = pour();
            MEMORY.with_borrow_mut(|m| {
                m.0.push(Remembered { key, pieces: pieces.clone(), bridges: bridges.clone() });
                let mut size: usize = m.0.iter().map(Remembered::size).sum();
                while size > Memory::ROOM && m.0.len() > 1 {
                    size -= m.0.remove(0).size();
                }
            });
            (pieces, bridges)
        })
    }
}

/// A bridge from a pad into the copper around it.
struct Spoke {
    /// Index of the pad's first item.
    pad: usize,
    /// From the middle of the pad to its end in the copper.
    whole: Shape,
    /// The middle of the far end.
    end: [f64; 2],
    /// Whether it ends in copper.
    lands: bool,
}

impl Spoke {
    /// The bridges of one pad that have room: straight out of the four sides of a pad, across the
    /// corners of a round one. A bridge that does not fit in full width is tried narrower. `free`
    /// tells whether there is room for one, `copper` where the zone has copper for it to end in and
    /// `zone` whether a point is within the outline.
    #[allow(clippy::too_many_arguments)]
    fn of(
        id: usize,
        pad: &PlacedPad,
        shapes: &[&Shape],
        thermal: &Thermal,
        narrowest: f64,
        free: &dyn Fn(&Shape) -> bool,
        copper: &dyn Fn([f64; 2]) -> bool,
        zone: &dyn Fn([f64; 2]) -> bool,
    ) -> Vec<Spoke> {
        let round = pad.shape == PadShape::Round && (pad.w - pad.h).abs() < 1e-9;
        let full = thermal.bridge.min(pad.w.min(pad.h)).max(0.0);
        if full < narrowest - 1e-9 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for quarter in 0..4 {
            let angle = (pad.rot + if round { 45.0 } else { 0.0 } + 90.0 * quarter as f64).to_radians();
            let (u, v) = ([angle.cos(), angle.sin()], [-angle.sin(), angle.cos()]);
            let at = |t: f64, s: f64| [pad.x + u[0] * t + v[0] * s, pad.y + u[1] * t + v[1] * s];
            let distance = |t: f64, s: f64| shapes.iter().map(|shape| point_shape_distance(at(t, s), shape)).fold(f64::INFINITY, f64::min);
            // How far the pad reaches in this direction, `s` beside the middle.
            let edge = |s: f64| {
                let (mut lo, mut hi) = (0.0, pad.w + pad.h);
                while hi - lo > 1e-4 {
                    let mid = (lo + hi) / 2.0;
                    if distance(mid, s) <= 0.0 {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                lo
            };
            // And how far the gap around it: that is never nearer than the pad is away.
            let gap = |s: f64| {
                let mut t = edge(s);
                loop {
                    let step = thermal.gap - distance(t, s).max(0.0);
                    if step < 1e-4 {
                        return t;
                    }
                    t += step;
                }
            };
            let start = edge(0.0);
            // Between `from` and `to` beside the middle, out to where the copper starts.
            let end_of = |s: &[f64]| s.iter().map(|&s| gap(s)).fold(0.0, f64::max) + narrowest / 2.0;
            let bar = |t0: f64, t1: f64, from: f64, to: f64| Shape { pts: vec![at(t0, from), at(t1, from), at(t1, to), at(t0, to)], r: 0.0 };
            let h = full / 2.0;
            let end = end_of(&[0.0, -h, h]);
            // Of a pad across the outline only what is inside can be joined.
            if ![0.0, -h, h].iter().any(|&s| zone(at(edge(s), s))) {
                continue;
            }
            let lands = |from: f64, to: f64| [(from + to) / 2.0, from + 0.01 * full, to - 0.01 * full].iter().all(|&s| copper(at(end, s)));
            let mut add = |from: f64, to: f64, lands: bool| out.push(Spoke { pad: id, whole: bar(0.0, end, from, to), end: at(end, (from + to) / 2.0), lands });
            let whole = free(&bar(start, end, -h, h));
            if whole && lands(-h, h) {
                add(-h, h, true);
                continue;
            }
            // Where there is no room for all of it, the widest strip that has room and ends in copper.
            const STRIPS: usize = 12;
            let step = (full - narrowest) / STRIPS as f64;
            let mut best = (0, 0);
            let mut run = 0;
            for k in 0..=STRIPS {
                let s = -h + step * k as f64;
                run = if lands(s, s + narrowest) && (whole || free(&bar(start, end, s, s + narrowest))) { run + 1 } else { 0 };
                if run > best.1 {
                    best = (k + 1 - run, run);
                }
            }
            if best.1 > 0 {
                let from = -h + step * best.0 as f64;
                add(from, from + narrowest + step * (best.1 - 1) as f64, true);
            } else if whole {
                // It may still meet the bridge of a pad next to it.
                add(-h, h, false);
            }
        }
        out
    }

    fn holds(&self, p: [f64; 2]) -> bool {
        point_shape_distance(p, &self.whole) <= 0.0
    }
}

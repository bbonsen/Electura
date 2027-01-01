//! The board as the search sees it: components as boxes with pins, nets as lists of pins, and
//! everything that stays where it is.

use crate::area::{grown, Box4, Region, BOTTOM, TOP};
use crate::decouple::{self, is_ground, Pair};
use crate::num::{quarter, tidy};
use crate::{Options, Start};
use electura_core::board::{component_pads, copper_items, footprint_box, pad_nets, rules_for, CopperItem, Owner, Shape};
use electura_core::connectivity::TOUCH;
use electura_core::geom::{clearance, points_box, Grid};
use electura_core::netlist::Netlist;
use electura_core::{Board, BoardComponent, BoardSide, Footprint, PadKind, Project};
use std::collections::{BTreeMap, BTreeSet};

/// Extra to every required distance, so that rounding never makes it a hair too small.
const HAIR: f64 = 1e-5;
/// Nets with more pads than this are measured by the box around them only.
const LARGE_NET: usize = 64;

/// What a component is for, as far as that decides its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Part,
    /// Belongs to the edge of the board. The direction (0 = right, 1 = down, 2 = left, 3 = up, in the
    /// component's own frame) is where its opening points, when it has one.
    Edge(Option<u8>),
    /// A mounting hole: belongs into a corner.
    Hole,
}

/// A component turned by some quarter turns, around its origin.
#[derive(Clone, Debug)]
pub struct Geo {
    pub bounds: Box4,
    /// Centres of its pins, in the order of `Item::pins`.
    pub pins: Vec<[f64; 2]>,
    /// Copper of its pads, only worked out where there are tracks to run into.
    pub copper: Vec<CopperItem>,
}

pub struct Item {
    /// Index into `Board::components`.
    pub comp: usize,
    pub reference: String,
    pub movable: bool,
    /// Angle at no quarter turns.
    pub base: f64,
    pub sides: u8,
    /// By quarter turns; a component that stays has only the first.
    pub geo: Vec<Geo>,
    /// Indices into `Problem::pins`.
    pub pins: Vec<usize>,
    /// Nets with an effect, each once.
    pub nets: Vec<usize>,
    /// What its box must keep from other boxes, and from the edge of the board.
    pub gap: f64,
    pub margin: f64,
    /// Room it would like around it for the tracks that leave it.
    pub halo: f64,
    pub role: Role,
    /// Index into the groups of components of one sheet.
    pub group: Option<usize>,
    /// Where it was, and how it was turned.
    pub home: [f64; 2],
    pub home_turn: u8,
    /// It was fully on the board.
    pub placed: bool,
    /// Pairs it is part of, as capacitor or as the part that is served.
    pub links: Vec<usize>,
}

pub struct Pin {
    pub item: usize,
    /// Position within `Item::pins`.
    pub slot: usize,
    /// Pins with the same number are joined by copper already.
    pub island: Option<usize>,
}

pub struct Net {
    pub pins: Vec<usize>,
    /// How much a millimetre of it counts.
    pub weight: f64,
    /// Too large to look at each connection.
    pub large: bool,
}

/// A decoupling capacitor and its pin, by item and slot.
pub struct Link {
    pub cap: usize,
    pub cap_slot: usize,
    pub part: usize,
    pub part_slot: usize,
    /// Ground pads: that of the capacitor, those of the part.
    pub ground: Option<(usize, Vec<usize>)>,
    pub weight: f64,
}

/// Copper that stays, for pads to keep clear of.
pub struct Copper {
    pub items: Vec<CopperItem>,
    pub rules: Vec<f64>,
    pub grid: Grid,
}

pub struct Problem {
    pub items: Vec<Item>,
    /// Items the search may move.
    pub movable: Vec<usize>,
    pub pins: Vec<Pin>,
    pub nets: Vec<Net>,
    pub links: Vec<Link>,
    pub pairs: Vec<Pair>,
    pub groups: usize,
    pub region: Region,
    pub copper: Option<Copper>,
    /// Clearance of each net name, for the copper check.
    pub clearances: BTreeMap<String, f64>,
    /// Free distance every pair would like, item by item.
    room: Vec<f32>,
    /// What stays although it is neither locked nor left out: reference and reason.
    pub kept: Vec<(String, String)>,
    pub start: Start,
    pub within: Option<f64>,
}

/// Is this a component that a person plugs something into?
pub fn is_connector(reference: &str, footprint: &str) -> bool {
    let letters: String = reference.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let library = footprint.split(':').next().unwrap_or("");
    matches!(letters.as_str(), "J" | "P" | "CN" | "CON" | "X" | "USB") && !library.starts_with("Crystal")
        || library.starts_with("Connector")
        || library.starts_with("TerminalBlock")
}

/// The side a connector opens to, in the frame of its footprint: pads are at the back, the housing
/// reaches out at the front.
fn opening(fp: &Footprint, b: &Box4) -> Option<u8> {
    let pads: Vec<_> = fp.pads.iter().filter(|p| p.kind != PadKind::Npth).collect();
    if pads.is_empty() {
        return None;
    }
    let n = pads.len() as f64;
    let c = [pads.iter().map(|p| p.x).sum::<f64>() / n, pads.iter().map(|p| p.y).sum::<f64>() / n];
    let lean = |before: f64, after: f64| (after - before) / (after + before).max(1e-9);
    let (x, y) = (lean(c[0] - b[0], b[2] - c[0]), lean(c[1] - b[1], b[3] - c[1]));
    let strongest = x.abs().max(y.abs());
    if strongest > 0.25 {
        let dir = if x.abs() > y.abs() { if x > 0.0 { 0 } else { 2 } } else if y > 0.0 { 1 } else { 3 };
        return Some(dir);
    }
    // Wires enter a screw terminal from below, though its pads are in the middle.
    fp.name.starts_with("TerminalBlock").then_some(1)
}

fn role_of(comp: &BoardComponent, fp: &Footprint, b: &Box4) -> Role {
    if fp.name.starts_with("MountingHole") {
        Role::Hole
    } else if is_connector(&comp.reference, &comp.footprint) {
        Role::Edge(opening(fp, b).map(|d| if comp.side == BoardSide::Bottom && d % 2 == 0 { 2 - d } else { d }))
    } else {
        Role::Part
    }
}

/// Room for the tracks that leave a component, from the number of connected pads and their pitch.
///
/// Up to six pads leave without help. Beyond that, a quarter of the tracks of one side have to turn
/// before they get away and run beside each other; and where the pads are closer than a via with its
/// clearances is wide, a row of vias has to stand outside.
pub fn halo(connected: usize, sides: usize, pitch: f64, track: f64, gap: f64, via: f64) -> f64 {
    if connected <= 6 {
        return 0.0;
    }
    let per_side = connected as f64 / sides as f64;
    let lanes = per_side / 4.0 * (track + gap);
    let vias = if pitch < via + gap { via + gap } else { 0.0 };
    (lanes + vias).min(4.0)
}

/// Smallest distance between two pads of a footprint, centre to centre, and the number of sides
/// (two or four) its pads are on.
fn pitch(fp: &Footprint) -> (f64, usize) {
    let at: Vec<[f64; 2]> = fp.pads.iter().filter(|p| p.kind != PadKind::Npth && !p.number.is_empty()).map(|p| [p.x, p.y]).collect();
    let mut smallest = f64::INFINITY;
    for (i, a) in at.iter().enumerate() {
        for b in &at[i + 1..] {
            let d = crate::num::dist(*a, *b);
            if d > 0.05 {
                smallest = smallest.min(d);
            }
        }
    }
    let b = points_box(&at);
    let columns = at.iter().filter(|p| (p[0] - b[0]).abs() < 0.3 || (p[0] - b[2]).abs() < 0.3).count();
    let rows = at.iter().filter(|p| (p[1] - b[1]).abs() < 0.3 || (p[1] - b[3]).abs() < 0.3).count();
    // Most of the pads in the outer columns and in the outer rows: pads all around.
    (smallest, if columns * 5 >= at.len() * 2 && rows * 5 >= at.len() * 2 && at.len() > 8 { 4 } else { 2 })
}

/// Everything about the rules a component has to do with.
struct Rules<'a> {
    board: &'a Board,
    nets: &'a BTreeMap<(String, String), String>,
    clearances: &'a BTreeMap<String, f64>,
}

impl Rules<'_> {
    fn clearance(&self, net: &str) -> f64 {
        self.clearances.get(net).copied().unwrap_or(self.board.rules.clearance)
    }

    /// What the box of a component has to keep from other boxes and from the edge, so that its
    /// copper keeps what its nets and the edge ask for.
    fn distances(&self, comp: &BoardComponent, fp: &Footprint, b: &Box4) -> (f64, f64) {
        let (mut gap, mut margin) = (self.board.rules.component_clearance.max(0.0), 0.0f64);
        for pad in &fp.pads {
            let e = pad.extent();
            let inset = (e[0] - b[0]).min(e[1] - b[1]).min(b[2] - e[2]).min(b[3] - e[3]);
            let net = self.nets.get(&(comp.reference.clone(), pad.number.clone())).map_or("", String::as_str);
            if pad.kind != PadKind::Npth {
                gap = gap.max(self.clearance(net) - inset);
                margin = margin.max(self.board.rules.edge_clearance - inset);
            }
        }
        (gap + HAIR, margin + if margin > 0.0 { HAIR } else { 0.0 })
    }
}

/// The component turned to `base` and by `turns` quarters, at the origin.
fn geometry(board: &Board, comp: &BoardComponent, fp: &Footprint, b: &Box4, base: f64, turns: u8, copper: Option<&BTreeMap<(String, String), String>>) -> Geo {
    let at_base = BoardComponent { x: 0.0, y: 0.0, rot: base, ..comp.clone() };
    let place = |x: f64, y: f64| {
        let p = at_base.transform(x, y);
        quarter([tidy(p.0), tidy(p.1)], turns)
    };
    // Of a component at 45° this is the box around it: more room than it needs, never less.
    let bounds = points_box(&[place(b[0], b[1]), place(b[2], b[1]), place(b[2], b[3]), place(b[0], b[3])]);
    let copper = copper.map_or(Vec::new(), |nets| {
        let turned = BoardComponent { rot: base + 90.0 * turns as f64, ..at_base.clone() };
        let pads = component_pads(board, &turned, fp, nets);
        let mut out = Vec::new();
        for pad in pads.iter().filter(|p| p.kind != PadKind::Npth) {
            for shape in pad.outlines() {
                out.push(CopperItem {
                    shape: Shape { pts: shape.pts.iter().map(|p| [tidy(p[0]), tidy(p[1])]).collect(), r: shape.r },
                    first_layer: pad.first_layer,
                    last_layer: pad.last_layer,
                    net: pad.net.clone(),
                    owner: Owner::Pad { reference: pad.reference.clone(), number: pad.number.clone() },
                    piece: 0,
                    at: [pad.x, pad.y],
                });
            }
        }
        out
    });
    Geo { bounds, pins: fp.pads.iter().filter(|p| p.kind != PadKind::Npth).map(|p| place(p.x, p.y)).collect(), copper }
}

/// Components that tracks or vias hold in place: copper that is not a pad touches one of their pads.
fn held(project: &Project, netlist: &Netlist) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let items = copper_items(project, netlist);
    let boxes: Vec<Box4> = items.iter().map(|i| i.shape.bbox()).collect();
    for (i, j) in Grid::new(&boxes, TOUCH).pairs() {
        let (pad, other) = match (&items[i].owner, &items[j].owner) {
            (Owner::Pad { .. }, Owner::Pad { .. }) => continue,
            (Owner::Pad { reference, .. }, _) => (reference, (i, j)),
            (_, Owner::Pad { reference, .. }) => (reference, (i, j)),
            _ => continue,
        };
        let (a, b) = (&items[other.0], &items[other.1]);
        if a.shares_layer(b) && clearance(&a.shape, &b.shape) <= TOUCH {
            out.insert(pad.clone());
        }
    }
    out
}

/// For every pad that is joined to others by copper, the number of its island.
fn islands(project: &Project, netlist: &Netlist) -> BTreeMap<(String, String), usize> {
    let items = copper_items(project, netlist);
    let boxes: Vec<Box4> = items.iter().map(|i| i.shape.bbox()).collect();
    let mut root: Vec<usize> = (0..items.len()).collect();
    fn find(root: &mut [usize], mut a: usize) -> usize {
        while root[a] != a {
            root[a] = root[root[a]];
            a = root[a];
        }
        a
    }
    for (i, j) in Grid::new(&boxes, TOUCH).pairs() {
        let (a, b) = (&items[i], &items[j]);
        if !a.net.is_empty() && a.net == b.net && a.shares_layer(b) && clearance(&a.shape, &b.shape) <= TOUCH {
            let (x, y) = (find(&mut root, i), find(&mut root, j));
            root[x.max(y)] = x.min(y);
        }
    }
    let mut out = BTreeMap::new();
    for (i, item) in items.iter().enumerate() {
        if let Owner::Pad { reference, number } = &item.owner {
            out.entry((reference.clone(), number.clone())).or_insert_with(|| find(&mut root, i));
        }
    }
    out
}

impl Problem {
    pub fn new(project: &Project, netlist: &Netlist, options: &Options) -> Result<Problem, String> {
        let board = project.board.as_ref().ok_or("There is no board yet. Create it from the schematic first.")?;
        if board.outline.len() < 3 || electura_core::geom::signed_area2(&electura_core::shape::outline(board)).abs() < 1e-6 {
            return Err("The board has no outline. Draw one first, so that there is something to place the components on.".into());
        }
        let wanted: Option<BTreeSet<&str>> = options.components.as_ref().map(|l| l.iter().map(String::as_str).collect());
        if let Some(r) = wanted.iter().flatten().find(|r| !board.components.iter().any(|c| c.reference == **r)) {
            return Err(format!("There is no component '{r}' on the board."));
        }
        let region = Region::new(board);
        let nets = pad_nets(netlist);
        let clearances: BTreeMap<String, f64> = netlist.nets.iter().map(|n| (n.name.clone(), rules_for(&board.rules, &n.name).clearance)).collect();
        let rules = Rules { board, nets: &nets, clearances: &clearances };
        let has_copper = !board.tracks.is_empty() || !board.vias.is_empty();
        let held = if has_copper { held(project, netlist) } else { BTreeSet::new() };
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        board.components.iter().for_each(|c| *count.entry(&c.reference).or_default() += 1);

        let sheet_of: BTreeMap<&str, &str> = netlist.components.iter().filter_map(|c| Some((c.reference.as_str(), c.units.first()?.path.as_str()))).collect();
        let mut kept = Vec::new();
        let mut items: Vec<Item> = Vec::new();
        for (index, comp) in board.components.iter().enumerate() {
            let chosen = wanted.as_ref().is_none_or(|w| w.contains(comp.reference.as_str()));
            let found = project.footprints.get(&comp.footprint).and_then(|fp| Some((fp, footprint_box(fp)?)));
            let why = if comp.locked {
                None
            } else if found.is_none() {
                Some("its footprint is missing or empty")
            } else if count[comp.reference.as_str()] > 1 {
                Some("another component has the same reference")
            } else if comp.free || !sheet_of.contains_key(comp.reference.as_str()) {
                Some("it is not in the schematic")
            } else if held.contains(&comp.reference) {
                Some("tracks are connected to it")
            } else {
                None
            };
            if let (true, Some(why)) = (chosen, why) {
                kept.push((comp.reference.clone(), why.to_string()));
            }
            let Some((fp, b)) = found else { continue };
            let movable = chosen && !comp.locked && why.is_none();
            let (base, home_turn) = if movable {
                let rot = comp.rot.rem_euclid(360.0);
                let turns = ((rot + 1e-9) / 90.0).floor();
                (tidy((rot - turns * 90.0).max(0.0)), turns as u8 % 4)
            } else {
                (comp.rot, 0)
            };
            let through = fp.pads.iter().any(|p| p.kind != PadKind::Smd);
            let sides = if through { TOP | BOTTOM } else if comp.side == BoardSide::Bottom { BOTTOM } else { TOP };
            let turns = if movable { 4 } else { 1 };
            let geo: Vec<Geo> = (0..turns).map(|k| geometry(board, comp, fp, &b, base, k, (movable && has_copper).then_some(&nets))).collect();
            let (gap, margin) = rules.distances(comp, fp, &b);
            let home = [comp.x, comp.y];
            let here = shifted(&geo[home_turn as usize].bounds, home);
            let placed = region.allows(&here, sides, 0.0);
            // What lies beside the board and is not being placed has no say yet. Locked is locked.
            if !movable && !comp.locked && region.outside(&here, sides) > 0.5 * (here[2] - here[0]) * (here[3] - here[1]) {
                continue;
            }
            items.push(Item {
                comp: index,
                reference: comp.reference.clone(),
                movable,
                base,
                sides,
                geo,
                pins: Vec::new(),
                nets: Vec::new(),
                gap,
                margin,
                halo: 0.0,
                role: role_of(comp, fp, &b),
                group: None,
                home,
                home_turn,
                placed,
                links: Vec::new(),
            });
        }
        let movable: Vec<usize> = (0..items.len()).filter(|&i| items[i].movable).collect();

        // Pins and nets.
        let joined = if has_copper { islands(project, netlist) } else { BTreeMap::new() };
        let mut pins: Vec<Pin> = Vec::new();
        let mut on_net: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        let mut slot_of: BTreeMap<(usize, &str), usize> = BTreeMap::new();
        for (i, item) in items.iter_mut().enumerate() {
            let comp = &board.components[item.comp];
            let fp = &project.footprints[&comp.footprint];
            for (slot, pad) in fp.pads.iter().filter(|p| p.kind != PadKind::Npth).enumerate() {
                let key = (comp.reference.clone(), pad.number.clone());
                slot_of.entry((i, pad.number.as_str())).or_insert(slot);
                item.pins.push(pins.len());
                if let Some(net) = nets.get(&key) {
                    on_net.entry(net).or_default().push(pins.len());
                }
                pins.push(Pin { item: i, slot, island: joined.get(&key).copied() });
            }
        }
        let mut all_nets: Vec<Net> = Vec::new();
        for (name, list) in &on_net {
            // A net matters when something on it moves and it has two ends.
            if list.len() < 2 || !list.iter().any(|&p| items[pins[p].item].movable) {
                continue;
            }
            // Ground and nets with a zone reach their pads through copper areas; their length says little.
            let plane = is_ground(name) || board.zones.iter().any(|z| z.net == *name);
            let weight = if plane { 0.3 } else if list.len() > 12 { 0.6 } else { 1.0 };
            for &p in list {
                let nets = &mut items[pins[p].item].nets;
                if nets.last() != Some(&all_nets.len()) {
                    nets.push(all_nets.len());
                }
            }
            all_nets.push(Net { pins: list.clone(), weight, large: list.len() > LARGE_NET });
        }

        // Decoupling capacitors, those that move or whose part does.
        let pads_of: BTreeMap<&str, usize> = items
            .iter()
            .map(|item| {
                let fp = &project.footprints[&board.components[item.comp].footprint];
                let numbers: BTreeSet<&str> = fp.pads.iter().map(|p| p.number.as_str()).filter(|n| !n.is_empty()).collect();
                (item.reference.as_str(), numbers.len())
            })
            .collect();
        let by_ref: BTreeMap<String, usize> = items.iter().enumerate().map(|(i, item)| (item.reference.clone(), i)).collect();
        let mut pairs = decouple::pairs(project, netlist, &pads_of);
        pairs.retain(|p| {
            let (cap, part) = (by_ref[&p.cap], by_ref[&p.part]);
            slot_of.contains_key(&(cap, p.pads[0].as_str())) && slot_of.contains_key(&(part, p.pin.as_str())) && (items[cap].movable || items[part].movable)
        });
        let mut links: Vec<Link> = Vec::new();
        for p in &pairs {
            let (cap, part) = (by_ref[&p.cap], by_ref[&p.part]);
            let grounds: Vec<usize> = p.grounds.iter().filter_map(|g| slot_of.get(&(part, g.as_str())).copied()).collect();
            links.push(Link {
                cap,
                cap_slot: slot_of[&(cap, p.pads[0].as_str())],
                part,
                part_slot: slot_of[&(part, p.pin.as_str())],
                ground: slot_of.get(&(cap, p.pads[1].as_str())).filter(|_| !grounds.is_empty()).map(|&s| (s, grounds)),
                weight: if p.bulk { 0.4 } else { 1.0 },
            });
            for i in [cap, part] {
                items[i].links.push(links.len() - 1);
            }
        }

        // Components of one sheet stay together, except those of the top sheet.
        let mut paths: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for &i in &movable {
            if let Some(path) = sheet_of.get(items[i].reference.as_str()).filter(|p| **p != "/") {
                paths.entry(path).or_default().push(i);
            }
        }
        paths.retain(|_, members| members.len() > 1);
        for (g, members) in paths.values().enumerate() {
            members.iter().for_each(|&i| items[i].group = Some(g));
        }
        let groups = paths.len();

        // Room for tracks.
        let r = &board.rules;
        for item in &mut items {
            let fp = &project.footprints[&board.components[item.comp].footprint];
            let numbers: BTreeSet<&str> = fp.pads.iter().map(|p| p.number.as_str()).collect();
            let wired = numbers.iter().filter(|n| nets.get(&(item.reference.clone(), n.to_string())).is_some_and(|net| on_net.get(net.as_str()).is_some_and(|l| l.len() > 1))).count();
            let (pitch, sides) = pitch(fp);
            item.halo = halo(wired, sides, pitch, r.track_width, r.clearance, r.via_diameter);
        }

        let copper = has_copper.then(|| {
            let fixed: Vec<CopperItem> = copper_items(project, netlist).into_iter().filter(|c| !matches!(c.owner, Owner::Pad { .. })).collect();
            let rules: Vec<f64> = fixed.iter().map(|c| rules_for(&board.rules, &c.net).clearance).collect();
            let widest = clearances.values().copied().chain(rules.iter().copied()).fold(board.rules.clearance, f64::max);
            let boxes: Vec<Box4> = fixed.iter().map(|c| c.shape.bbox()).collect();
            Copper { grid: Grid::new(&boxes, widest), items: fixed, rules }
        });

        let mut problem = Problem {
            movable,
            pins,
            nets: all_nets,
            links,
            pairs,
            groups,
            region,
            copper,
            clearances,
            room: Vec::new(),
            kept,
            start: options.start,
            within: options.within,
            items,
        };
        problem.share_out_room(options.room.clamp(0.0, 3.0));
        Ok(problem)
    }

    /// How far apart components would like to be. Small ones get up to a millimetre between them and
    /// large ones their room for tracks, more where there is plenty, and less until everything takes
    /// half the board.
    fn share_out_room(&mut self, factor: f64) {
        let least = self.items.iter().map(|i| i.gap).fold(0.0, f64::max).min(1.0);
        let taken = |scale: f64, side: u8| -> f64 {
            let wide = |i: &Item| (i.halo * scale).max(scale).max(i.gap);
            self.items.iter().filter(|i| i.sides & side != 0).map(|i| grown(&i.geo[0].bounds, wide(i) / 2.0)).map(|b| (b[2] - b[0]) * (b[3] - b[1])).sum()
        };
        let fits = |scale: f64| [TOP, BOTTOM].iter().all(|&s| taken(scale, s) <= 0.55 * self.region.free(s));
        let mut scale = 1.7;
        while scale > 0.05 && !fits(scale) {
            scale *= 0.9;
        }
        let scale = scale * factor;
        let n = self.items.len();
        let mut room = vec![0.0f32; n * n];
        for i in 0..n {
            for j in 0..n {
                let (a, b) = (&self.items[i], &self.items[j]);
                room[i * n + j] = (a.halo.max(b.halo) * scale).max(scale).max(a.gap.max(b.gap)).max(least) as f32;
            }
        }
        // What belongs right next to a part may stand in its room.
        for link in &self.links {
            let close = self.items[link.cap].gap.max(self.items[link.part].gap) as f32;
            room[link.cap * n + link.part] = close;
            room[link.part * n + link.cap] = close;
        }
        self.room = room;
    }

    /// Free distance the two would like.
    pub fn room(&self, i: usize, j: usize) -> f64 {
        self.room[i * self.items.len() + j] as f64
    }

    /// Distance the rules ask for between the two.
    pub fn gap(&self, i: usize, j: usize) -> f64 {
        self.items[i].gap.max(self.items[j].gap)
    }

    /// Does the copper of the item, at this place, come too close to a track or via that stays?
    pub fn hits_copper(&self, i: usize, at: [f64; 2], turn: u8) -> bool {
        let Some(copper) = &self.copper else { return false };
        self.items[i].geo[turn as usize].copper.iter().any(|pad| {
            let shape = Shape { pts: pad.shape.pts.iter().map(|p| [p[0] + at[0], p[1] + at[1]]).collect(), r: pad.shape.r };
            let own = self.clearances.get(&pad.net).copied().unwrap_or(0.0);
            let mut hit = false;
            copper.grid.query(shape.bbox(), |k| {
                let other = &copper.items[k];
                let same = !pad.net.is_empty() && pad.net == other.net;
                if !hit && !same && pad.shares_layer(other) && clearance(&shape, &other.shape) < own.max(copper.rules[k]) + HAIR {
                    hit = true;
                }
            });
            hit
        })
    }
}

pub fn shifted(b: &Box4, at: [f64; 2]) -> Box4 {
    [b[0] + at[0], b[1] + at[1], b[2] + at[0], b[3] + at[1]]
}

//! `.brd` → the board of a project.
//!
//! | Eagle | Electura |
//! |---|---|
//! | layer 20, closed | outline (the largest shape) and cut-outs |
//! | element | component; one that is not in the schematic is free |
//! | hole on the board | a free component with one hole |
//! | wire in a signal on layers 1 to 16 | track; an arc as short pieces |
//! | wire on layer 19 | nothing: what is not connected yet follows from the nets |
//! | polygon in a signal | zone, larger by half the pen Eagle draws its edge with |
//! | cut-out polygon | keep-out area for the copper of zones |
//! | layers 39 to 43 | keep-out areas for components, tracks and copper, or vias |
//! | layers 21, 22 and 51 | drawings |
//! | everything else | kept for the way back, with a note |
//!
//! The nets of pads come from the schematic. A signal gets the name of the net most of its pads
//! are on there.

use crate::library::{clean, is_placeholder, kind_of, line, Libraries, Packages, DRAWINGS, EAGLE};
use crate::notes::Notes;
use crate::rules::{assign, classes, rules, Copper, RULES};
use crate::schematic::Read;
use crate::shape::{along, convert, corners, curve_of, join, moved, norm_deg, r6, rectangle, widened, Frame, Rot};
use crate::xml::{self, Element};
use electura_core::board::{free_reference, pad_nets};
use electura_core::geom::{point_in_polygon, points_box, signed_area2};
use electura_core::netlist::netlist;
use electura_core::shape::{close_loops, points_of, Drawn as Ring, Piece};
use electura_core::trace::{chain_tracks, Segment};
use electura_core::{clip, Board, BoardComponent, BoardSide, Drawing, Footprint, Keepout, Pad, PadKind, PadShape, Project, Thermal, Via, Zone};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Prefix of the footprints made for holes in the board.
pub(crate) const HOLE: &str = "eagle:hole:";
/// The most lines an outline is put together from: that takes the square of it.
const MAX_EDGES: usize = 5_000;
/// The most tracks, vias, areas and drawings, and the most pieces of tracks after curves became
/// straight pieces.
const MAX_ITEMS: usize = 200_000;

/// The layers of drawings, by Eagle's number.
pub(crate) const DRAWING_LAYERS: [(&str, &str); 3] = [("21", "silk-top"), ("22", "silk-bottom"), ("51", "fab")];

/// Names of the layers in the file, by number.
pub(crate) fn layer_names(drawing: &Element) -> BTreeMap<u32, String> {
    drawing.items("layers", "layer").filter_map(|l| Some((l.get("number").parse().ok()?, l.get("name").to_string()))).collect()
}

/// Read a board into `project.board`. `schematic` is what the schematic of the same design gave.
pub(crate) fn read(drawing: &Element, board: &Element, project: &mut Project, packages: &mut Packages, schematic: Option<&Read>, notes: &mut Notes) -> Result<(), String> {
    let signals: Vec<&Element> = board.items("signals", "signal").collect();
    let items: usize = signals.iter().map(|s| s.children.len()).sum::<usize>() + board.all("plain").map(|p| p.children.len()).sum::<usize>() + board.items("elements", "element").count();
    if items > MAX_ITEMS {
        return Err(format!("the board has more than {MAX_ITEMS} items, the most that is read"));
    }
    let drc = packages.drc.clone();
    let copper = Copper::read(&drc, board);
    let mut classes = classes(board, notes);
    classes.sort_by_key(|c| c.number);
    let old = project.board.take();
    let mut out = Board { stackup: copper.stackup(&drc, &layer_names(drawing)), rules: rules(&drc, &classes, notes), ..Default::default() };
    if let Some(old) = old {
        (out.name, out.omitted) = (old.name, old.omitted);
        (out.rules.component_clearance, out.rules.silk_clearance) = (old.rules.component_clearance, old.rules.silk_clearance);
        (out.rules.pairs, out.rules.lengths) = (old.rules.pairs, old.rules.lengths);
    }
    let rules_kept: Vec<String> = ["designrules", "autorouter"].iter().filter_map(|n| board.child(n)).map(line).collect();
    if !rules_kept.is_empty() {
        out.foreign.insert(RULES.to_string(), rules_kept);
    }

    // The outline says where the board starts, and with it where everything is.
    let libraries = Libraries::read(board.items("libraries", "library"));
    let plain: Vec<&Element> = board.all("plain").flat_map(|p| &p.children).collect();
    let edges = edges(board, &plain, &libraries, notes);
    let b = points_box(&edges.iter().flat_map(|l| points_of(l)).collect::<Vec<_>>());
    let shift = |v: f64| if v.is_finite() && v < -1e-9 { r6(-v) } else { 0.0 };
    let frame = Frame { schematic: false, shift: [shift(b[0]), shift(b[1])] };
    let moved_by = |p: &[f64; 2]| [r6(p[0] + frame.shift[0]), r6(p[1] + frame.shift[1])];
    let mut loops: Vec<Ring> = edges
        .iter()
        .map(|l| {
            let mut ring = Ring::from_path(l);
            ring.pts = ring.pts.iter().map(moved_by).collect();
            // The same shape starts at the same corner, whatever the order of its lines in the file.
            let first = (0..ring.pts.len()).min_by(|a, b| ring.pts[*a][0].total_cmp(&ring.pts[*b][0]).then(ring.pts[*a][1].total_cmp(&ring.pts[*b][1])));
            ring.counted_from(first.unwrap_or(0))
        })
        .collect();
    let area = |r: &Ring| signed_area2(&r.ring().points()).abs();
    if let Some(largest) = (0..loops.len()).max_by(|a, b| area(&loops[*a]).total_cmp(&area(&loops[*b]))) {
        out.set_outline(loops.swap_remove(largest));
        let around = electura_core::shape::outline(&out).into_owned();
        let (inside, outside): (Vec<_>, Vec<_>) = loops.into_iter().partition(|l| l.ring().points().iter().all(|p| point_in_polygon(*p, &around)));
        if !outside.is_empty() {
            notes.say(format!("Closed shapes on Eagle's layer for the outline that are outside the largest one, which is the board: {}. They are left out.", outside.len()));
        }
        inside.into_iter().for_each(|l| out.add_cutout(l));
    } else {
        notes.say("The board has no closed outline on layer 20 (Dimension).");
    }
    // Lines milled on the board itself.
    for e in plain.iter().filter(|e| e.get("layer") == "46" && e.name == "wire" && e.n("width") > 0.0) {
        let (a, b) = (frame.at(e, "x1", "y1"), frame.at(e, "x2", "y2"));
        match Ring::milled(&Piece::new(a, b, -curve_of(e)), e.n("width")) {
            Some(slot) => out.add_cutout(slot),
            // A bend as narrow as the tool, in pieces.
            None => along(a, b, curve_of(e)).windows(2).for_each(|w| out.add_cutout(Ring::slot(w[0], w[1], e.n("width")))),
        }
    }

    let mut reader = Reader { frame, copper, out, notes, kept: Vec::new(), simpler: Vec::new(), signals: HashMap::new() };
    reader.components(board, &libraries, project, packages);
    reader.names(&signals, project, schematic);
    let curved = |e: &&Element| e.name == "wire" && curve_of(e) != 0.0;
    let pieces: usize = signals.iter().flat_map(|s| &s.children).filter(curved).map(|e| along([e.n("x1"), e.n("y1")], [e.n("x2"), e.n("y2")], curve_of(e)).len()).sum();
    if items + pieces > MAX_ITEMS {
        return Err(format!("the board has more than {MAX_ITEMS} items, the most that is read"));
    }
    reader.signals(&signals, &drc, &classes);
    reader.plain(&plain, project);
    merge_keepouts(&mut reader.out.keepouts, reader.copper.0.len());
    let Reader { mut out, kept, simpler, signals: names, .. } = reader;
    for (key, list) in [(EAGLE, kept), (DRAWINGS, simpler)] {
        if !list.is_empty() {
            out.foreign.insert(key.to_string(), list);
        }
    }
    let members: Vec<(u32, String)> = match schematic {
        Some(s) => s.members.clone(),
        None => signals.iter().map(|s| (s.get("class").parse().unwrap_or(0), names.get(s.get("name")).cloned().unwrap_or_default())).collect(),
    };
    assign(&mut out.rules, &classes, members);
    project.board = Some(out);
    Ok(())
}

/// The closed shapes on the layer of the outline, not moved yet.
fn edges(board: &Element, plain: &[&Element], libraries: &Libraries, notes: &mut Notes) -> Vec<Vec<Piece>> {
    let mut paths: Vec<Vec<Piece>> = plain.iter().filter(|e| e.get("layer") == "20" || e.get("layer") == "46" && e.name == "wire" && e.n("width") == 0.0).filter_map(|e| path(e, |p| Frame::FOOTPRINT.point(p[0], p[1]))).collect();
    if paths.len() > MAX_EDGES {
        notes.say(format!("The outline has more than {MAX_EDGES} pieces: only the first of them were looked at."));
        paths.truncate(MAX_EDGES);
    }
    let (mut loops, mut open) = close_loops(paths.clone());
    if loops.is_empty() || open > 0 {
        // Connectors at the edge can bring a part of the outline with them.
        for e in board.items("elements", "element") {
            let Some(package) = libraries.of(e).and_then(|lib| libraries.item(lib, "package", e.get("package"))) else { continue };
            let rot = Rot::of(e);
            let place = |p: [f64; 2]| {
                let (x, y) = rot.place(p[0], p[1]);
                Frame::FOOTPRINT.point(e.n("x") + x, e.n("y") + y)
            };
            paths.extend(package.children.iter().filter(|e| e.get("layer") == "20").filter_map(|e| path(e, place)));
        }
        if paths.len() <= MAX_EDGES {
            let (with, left) = close_loops(paths);
            if with.len() > loops.len() {
                (loops, open) = (with, left);
            }
        }
    }
    if open > 0 {
        notes.say(format!("{open} lines on layer 20 (Dimension) do not form a closed shape and are not part of the outline."));
    }
    loops
}

/// A drawn thing as lines and arcs; `place` brings points of the file to the board.
fn path(e: &Element, place: impl Fn([f64; 2]) -> [f64; 2]) -> Option<Vec<Piece>> {
    // Points with y up again: bends are worked out with y down.
    let up = |path: Vec<Piece>| path.iter().map(|p| p.mapped(|p| place([p[0], -p[1]]))).collect::<Vec<_>>();
    let frame = Frame::FOOTPRINT;
    match e.name.as_str() {
        // Eagle's bends are counter-clockwise.
        "wire" => Some(up(vec![Piece::new(frame.at(e, "x1", "y1"), frame.at(e, "x2", "y2"), -curve_of(e))])).filter(|p| p[0].from() != p[0].to()),
        "circle" if e.n("radius") > 0.0 => Some(up(Ring::circle(frame.at(e, "x", "y"), 2.0 * e.n("radius")).ring().path())),
        "rectangle" => Some(up(Piece::lines(&rectangle(e, &frame), true))),
        "polygon" => {
            let vertices: Vec<([f64; 2], f64)> = e.all("vertex").map(|v| (frame.at(v, "x", "y"), curve_of(v))).collect();
            let sides = vertices.iter().zip(vertices.iter().cycle().skip(1)).filter(|(a, b)| a.0 != b.0).map(|(a, b)| Piece::new(a.0, b.0, -a.1));
            Some(up(sides.collect())).filter(|p| p.len() > 1)
        }
        _ => None,
    }
}

struct Reader<'n> {
    frame: Frame,
    copper: Copper,
    out: Board,
    notes: &'n mut Notes,
    kept: Vec<String>,
    simpler: Vec<String>,
    /// Signal → net.
    signals: HashMap<String, String>,
}

impl Reader<'_> {
    /// Keep an element for the way back, where it is on this board.
    fn keep(&mut self, e: &Element, what: &str) {
        self.kept.push(line(&moved(e, self.frame.shift[0], -self.frame.shift[1])));
        self.notes.kept.add(what);
    }

    fn components(&mut self, board: &Element, libraries: &Libraries, project: &mut Project, packages: &mut Packages) {
        let list = netlist(project);
        let known: HashMap<&str, _> = list.components.iter().map(|c| (c.reference.as_str(), c)).collect();
        let mut taken: BTreeSet<String> = known.keys().map(|r| r.to_string()).collect();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let (mut missing, mut strangers, mut renamed) = (Vec::new(), Vec::new(), Vec::new());
        // Schematic part → what the board says of it.
        let mut footprints: BTreeMap<String, String> = BTreeMap::new();
        let mut unfitted: BTreeSet<String> = BTreeSet::new();
        let on_nets: BTreeSet<&str> = board.items("signals", "signal").flat_map(|s| s.all("contactref")).map(|c| c.get("element")).collect();
        for e in board.items("elements", "element") {
            let name = e.get("name").trim();
            let Some((lib, package)) = libraries.of(e).and_then(|lib| Some((lib, libraries.item(lib, "package", e.get("package"))?))) else {
                missing.push(name.to_string());
                continue;
            };
            let footprint = packages.add(lib, package, self.notes);
            let part = known.get(name).filter(|_| !seen.contains(name));
            let mut reference = name.to_string();
            if part.is_none() && (reference.is_empty() || taken.contains(&reference)) {
                reference = free_reference(if name.is_empty() { "X1" } else { name }, &taken);
                renamed.push(reference.clone());
            }
            taken.insert(reference.clone());
            seen.insert(reference.clone());
            if let Some(part) = part {
                if part.footprint != footprint {
                    footprints.extend(part.units.iter().map(|u| (u.part.clone(), footprint.clone())));
                }
                if e.get("populate") == "no" {
                    unfitted.extend(part.units.iter().map(|u| u.part.clone()));
                }
            } else if on_nets.contains(name) {
                strangers.push(reference.clone());
            }
            let rot = Rot::of(e);
            let p = self.frame.at(e, "x", "y");
            let mut component = BoardComponent {
                reference,
                footprint,
                x: p[0],
                y: p[1],
                rot: norm_deg(rot.clockwise()),
                side: if rot.mirror { BoardSide::Bottom } else { BoardSide::Top },
                locked: e.get("locked") == "yes",
                source: part.and_then(|p| p.sources().into_iter().next()).unwrap_or_default(),
                free: part.is_none(),
                ..Default::default()
            };
            // Where its name and value stand, and values of the element itself.
            let own: Vec<String> = e.all("attribute").map(|a| line(&moved(a, self.frame.shift[0], -self.frame.shift[1]))).collect();
            if e.get("smashed") == "yes" && !own.is_empty() {
                self.notes.kept.add("places of names and values of components");
            }
            if !own.is_empty() {
                component.foreign.insert(EAGLE.to_string(), own);
            }
            self.out.components.push(component);
        }
        let absent: Vec<&str> = known.iter().filter(|(r, c)| !c.footprint.is_empty() && !seen.contains(**r)).map(|(r, _)| *r).collect();
        let mut absent: Vec<String> = absent.into_iter().map(str::to_string).collect();
        absent.sort_by(|a, b| electura_core::netlist::natural_cmp(a, b));
        for part in project.sheets.iter_mut().flat_map(|s| &mut s.parts) {
            if let Some(fp) = footprints.get(&part.id) {
                part.props.insert("footprint".into(), fp.clone());
            }
            part.dnp |= unfitted.contains(&part.id);
        }
        self.notes.about("The footprint of these components is not in the board file, so they are left out: ", &missing, ".");
        self.notes.about("These components had no name of their own on the board and got one: ", &renamed, ".");
        self.notes.about("These components are on the board but not in the schematic, so their pads have no net: ", &strangers, ".");
        self.notes.about("These components are in the schematic but not on the board: ", &absent, ". Update the board from the schematic to add them.");
    }

    /// Electura's name for each signal.
    fn names(&mut self, signals: &[&Element], project: &Project, schematic: Option<&Read>) {
        let nets = pad_nets(&netlist(project));
        let (mut split, mut unknown) = (Vec::new(), Vec::new());
        for s in signals {
            let name = s.get("name");
            let mut votes: BTreeMap<&str, usize> = BTreeMap::new();
            for c in s.all("contactref") {
                if let Some(net) = nets.get(&(c.get("element").to_string(), c.get("pad").to_string())).filter(|n| !n.is_empty()) {
                    *votes.entry(net).or_default() += 1;
                }
            }
            if votes.len() > 1 {
                split.push(name.to_string());
            }
            let voted = votes.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|(n, _)| n.to_string());
            let known = schematic.and_then(|r| r.nets.get(name)).cloned();
            // A name Eagle made up for copper that is on no pad says nothing.
            if voted.is_none() && known.is_none() && name.starts_with("N$") && s.child("contactref").is_none() {
                self.signals.insert(name.to_string(), String::new());
                continue;
            }
            if voted.is_none() && known.is_none() && s.children.iter().any(|c| c.name != "contactref") {
                unknown.push(name.to_string());
            }
            self.signals.insert(name.to_string(), voted.or(known).unwrap_or_else(|| name.to_string()));
        }
        self.notes.about("The board and the schematic do not agree on these nets, the schematic counts: ", &split, ".");
        self.notes.about("These nets of the board are not in the schematic: ", &unknown, ".");
    }

    fn signals(&mut self, signals: &[&Element], drc: &crate::rules::Drc, classes: &[crate::rules::Class]) {
        let mut segments: Vec<Segment> = Vec::new();
        let mut arcs = 0;
        let ranks: Vec<u32> = signals.iter().flat_map(|s| s.all("polygon")).filter(|p| p.get("pour") != "cutout").map(rank).collect();
        let last = ranks.iter().max().copied().unwrap_or(1);
        for s in signals {
            let net = self.signals.get(s.get("name")).cloned().unwrap_or_default();
            let class = classes.iter().find(|c| c.number.to_string() == s.get("class"));
            for e in &s.children {
                match e.name.as_str() {
                    "wire" if e.get("layer") == "19" => {}
                    "wire" => {
                        let Some(layer) = self.copper.index(e.get("layer")) else {
                            self.keep(e, kind_of(e));
                            continue;
                        };
                        let width = Some(e.n("width")).filter(|w| *w > 0.0).or(class.map(|c| c.width).filter(|w| *w > 0.0)).unwrap_or(self.out.rules.track_width);
                        let curve = curve_of(e);
                        arcs += usize::from(curve != 0.0);
                        let pts = along(self.frame.at(e, "x1", "y1"), self.frame.at(e, "x2", "y2"), curve);
                        segments.extend(pts.windows(2).map(|w| Segment { a: w[0], b: w[1], width: r6(width), layer, net: net.clone(), locked: false }));
                    }
                    "via" => self.via(e, &net, drc),
                    "polygon" => self.zone(e, &net, last),
                    _ => {}
                }
            }
        }
        self.notes.simpler.many("curved tracks (as short straight pieces)", arcs);
        let (tracks, dropped) = chain_tracks(segments);
        self.out.tracks = tracks;
        self.notes.lost.many("tracks without a length", dropped);
    }

    fn via(&mut self, e: &Element, net: &str, drc: &crate::rules::Drc) {
        let p = self.frame.at(e, "x", "y");
        let drill = r6(e.n("drill").abs());
        let (from, to) = e.get("extent").split_once('-').map(|(a, b)| (self.copper.index(a), self.copper.index(b))).unwrap_or_default();
        let (from, to) = (from.unwrap_or(0), to.unwrap_or(self.copper.0.len() - 1));
        if !matches!(e.get("shape"), "" | "round") {
            self.notes.simpler.add("square and octagonal vias (round)");
        }
        self.out.vias.push(Via {
            id: format!("v{}", self.out.vias.len() + 1),
            net: net.to_string(),
            x: p[0],
            y: p[1],
            // What the file gives is the least: Eagle makes it larger until the ring of its rules fits.
            diameter: r6(e.num("diameter").unwrap_or(0.0).max(drc.via_diameter(drill))),
            drill,
            from: from.min(to),
            to: from.max(to),
            locked: e.get("locked") == "yes",
            ..Default::default()
        });
    }

    fn zone(&mut self, e: &Element, net: &str, last_rank: u32) {
        let Some(layer) = self.copper.index(e.get("layer")) else {
            self.keep(e, kind_of(e));
            return;
        };
        let width = e.n("width").max(0.0);
        let outline = widened(&corners(e, &self.frame), width / 2.0);
        if outline.len() < 3 {
            self.notes.lost.add("areas with less than three corners");
            return;
        }
        if e.get("pour") == "cutout" {
            self.keepout(vec![layer], outline, |k| k.copper = true);
            return;
        }
        if e.get("pour") == "hatch" {
            self.notes.simpler.add("hatched areas (filled)");
        }
        self.out.zones.push(Zone {
            id: format!("z{}", self.out.zones.len() + 1),
            net: net.to_string(),
            layer,
            outline,
            clearance: Some(r6(e.n("isolate"))).filter(|c| *c > 0.0),
            priority: last_rank - rank(e),
            thermal: (e.get("thermals") == "no").then_some(Thermal { gap: 0.0, bridge: 0.0 }),
            locked: false,
        });
    }

    /// Add a keep-out area, or a ban to one that is there with the same outline.
    fn keepout(&mut self, layers: Vec<usize>, outline: Vec<[f64; 2]>, ban: impl Fn(&mut Keepout)) {
        if let Some(k) = self.out.keepouts.iter_mut().rev().take(50).find(|k| k.outline == outline && k.layers == layers) {
            ban(k);
            return;
        }
        let mut k = Keepout { id: format!("k{}", self.out.keepouts.len() + 1), layers, outline, ..Default::default() };
        ban(&mut k);
        self.out.keepouts.push(k);
    }

    /// Everything that is on no net.
    fn plain(&mut self, plain: &[&Element], project: &mut Project) {
        let bottom = self.copper.0.len() - 1;
        let mut drawn: Vec<(&'static str, crate::shape::Drawn)> = Vec::new();
        for e in plain {
            let layer = e.get("layer");
            if e.name == "hole" {
                self.hole(e, project);
                continue;
            }
            if layer == "20" || layer == "46" && e.name == "wire" {
                continue;
            }
            if matches!(layer, "39" | "40" | "41" | "42" | "43") {
                let layers = match layer {
                    "39" | "41" => vec![0],
                    "40" | "42" => vec![bottom],
                    _ => Vec::new(),
                };
                let areas: Vec<Vec<[f64; 2]>> = match e.name.as_str() {
                    "polygon" if e.get("pour") != "cutout" => vec![widened(&corners(e, &self.frame), e.n("width").max(0.0) / 2.0)],
                    "rectangle" => vec![rectangle(e, &self.frame)],
                    "circle" => vec![clip::grown(&[self.frame.at(e, "x", "y")], e.n("radius").abs() + e.n("width").max(0.0) / 2.0).into_iter().map(|p| clip::to_mm(p).map(r6)).collect()],
                    "wire" if e.n("width") > 0.0 => along(self.frame.at(e, "x1", "y1"), self.frame.at(e, "x2", "y2"), curve_of(e))
                        .windows(2)
                        .map(|w| clip::grown(&[w[0], w[1]], e.n("width") / 2.0).into_iter().map(|p| clip::to_mm(p).map(r6)).collect())
                        .collect(),
                    _ => Vec::new(),
                };
                let areas: Vec<_> = areas.into_iter().filter(|a| a.len() > 2).collect();
                if areas.is_empty() {
                    self.keep(e, "lines and texts on the layers for keep-out areas");
                }
                for outline in areas {
                    self.keepout(layers.clone(), outline, |k| match layer {
                        "39" | "40" => k.components = true,
                        "43" => k.vias = true,
                        _ => (k.tracks, k.copper) = (true, true),
                    });
                }
                continue;
            }
            let target = DRAWING_LAYERS.iter().find(|l| l.0 == layer).map(|l| l.1).filter(|_| !is_placeholder(e));
            match target.and_then(|l| convert(e, &self.frame).map(|c| (l, c))) {
                Some((name, converted)) => {
                    if let Some(how) = converted.simpler {
                        self.notes.simpler.add(how);
                        self.simpler.push(line(&moved(e, self.frame.shift[0], -self.frame.shift[1])));
                    }
                    drawn.extend(converted.drawn.into_iter().map(|d| (name, d)));
                }
                None => self.keep(e, kind_of(e)),
            }
        }
        for (_, name) in DRAWING_LAYERS {
            let here = drawn.iter().filter(|(l, _)| *l == name).map(|(_, d)| d.clone()).collect();
            for d in join(here) {
                let mut drawing = Drawing { id: format!("d{}", self.out.drawings.len() + 1), layer: name.to_string(), width: None, shape: d.shape };
                drawing.width = (d.width > 0.0 && (d.width - drawing.line_width()).abs() > 1e-6).then_some(d.width);
                self.out.drawings.push(drawing);
            }
        }
    }

    fn hole(&mut self, e: &Element, project: &mut Project) {
        let drill = r6(e.n("drill").abs());
        let id = format!("{HOLE}{drill}");
        project.footprints.entry(id.clone()).or_insert_with(|| {
            let pad = Pad { shape: PadShape::Round, kind: PadKind::Npth, w: drill, h: drill, drill: Some(drill), ..Default::default() };
            Footprint { id: id.clone(), name: format!("Hole {drill} mm"), pads: vec![pad], ..Default::default() }
        });
        let taken: BTreeSet<String> = self.out.components.iter().map(|c| c.reference.clone()).collect();
        let p = self.frame.at(e, "x", "y");
        self.out.components.push(BoardComponent { reference: free_reference("H1", &taken), footprint: id, x: p[0], y: p[1], free: true, ..Default::default() });
    }
}

/// The same area on the top and on the bottom is one, for every layer when there are only two.
fn merge_keepouts(list: &mut Vec<Keepout>, layers: usize) {
    let bottom = layers - 1;
    let mut i = 0;
    while i < list.len() && list.len() < 5_000 {
        let twin = list.iter().enumerate().skip(i + 1).find(|(_, k)| {
            let bans = |k: &Keepout| (k.tracks, k.copper, k.components, k.vias);
            k.outline == list[i].outline && k.layers.len() == 1 && list[i].layers.len() == 1 && k.layers != list[i].layers && bans(k) == bans(&list[i])
        });
        if let Some((twin, _)) = twin {
            list.remove(twin);
            list[i].layers = if layers == 2 { Vec::new() } else { vec![0, bottom] };
        }
        i += 1;
    }
    // Vias are on every layer anyway: their ban goes with the others on every layer.
    let only_vias = |k: &Keepout| k.vias && k.layers.is_empty() && !k.tracks && !k.copper && !k.components;
    let (mut vias, mut others): (Vec<Keepout>, Vec<Keepout>) = std::mem::take(list).into_iter().partition(only_vias);
    for k in others.iter_mut().filter(|k| k.layers.is_empty()) {
        if let Some(at) = vias.iter().position(|v| v.outline == k.outline) {
            vias.remove(at);
            k.vias = true;
        }
    }
    others.extend(vias);
    *list = others;
    for (i, k) in list.iter_mut().enumerate() {
        k.id = format!("k{}", i + 1);
    }
}

/// The order in which Eagle fills areas: 1 comes first.
fn rank(polygon: &Element) -> u32 {
    polygon.get("rank").parse().unwrap_or(1).clamp(1, 7)
}

/// The things kept in a `foreign` field.
pub(crate) fn kept(list: Option<&Vec<String>>) -> Vec<Element> {
    list.map(|l| l.iter().filter_map(|t| xml::parse(t).ok()).collect()).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// A board without a schematic
// ---------------------------------------------------------------------------------------------

/// A sheet with a box for each component of a board and a label at each pin, so that the nets are
/// not lost when there is no schematic.
pub(crate) fn make_schematic(board: &Element, project: &mut Project, packages: &mut Packages, notes: &mut Notes) {
    use electura_core::{Label, LabelKind, Part, PinDir, Side};
    use electura_library::{box_symbol, BoxPin, BoxSpec};
    let libraries = Libraries::read(board.items("libraries", "library"));
    let mut net_of: HashMap<(&str, &str), String> = HashMap::new();
    for s in board.items("signals", "signal") {
        let name = s.get("name").trim();
        let name = if electura_core::bus::is_bus(name) { name.replace(['[', '{'], "(").replace([']', '}'], ")") } else { name.to_string() };
        net_of.extend(s.all("contactref").map(|c| ((c.get("element"), c.get("pad")), name.clone())));
    }
    let mut seen = BTreeSet::new();
    let (mut x, mut y, mut row) = (0.0, 40.0, 0.0f64);
    let (mut parts, mut labels) = (Vec::new(), Vec::new());
    for e in board.items("elements", "element") {
        let name = e.get("name").trim();
        let Some((lib, package)) = libraries.of(e).and_then(|lib| Some((lib, libraries.item(lib, "package", e.get("package"))?))) else { continue };
        let footprint = packages.add(lib, package, notes);
        let mut numbers: Vec<String> = Vec::new();
        for p in &packages.footprints[&footprint].pads {
            if p.kind != PadKind::Npth && !p.number.is_empty() && !numbers.contains(&p.number) {
                numbers.push(p.number.clone());
            }
        }
        let wired = |n: &String| net_of.contains_key(&(name, n.as_str()));
        // Holes and logos are free on the board.
        if name.is_empty() || !numbers.iter().any(wired) || !seen.insert(name) {
            continue;
        }
        let id = format!("eagle:board:{}", clean(footprint.trim_start_matches("eagle:").replace(':', " ").as_str(), "part"));
        let symbol = project.symbols.entry(id.clone()).or_insert_with(|| {
            let half = numbers.len().div_ceil(2);
            let pins = numbers.iter().enumerate().map(|(i, n)| BoxPin { number: n.clone(), side: if i < half { Side::Left } else { Side::Right }, ..Default::default() }).collect();
            let prefix = name.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
            let mut spec = BoxSpec { id: id.clone(), name: package.get("name").to_string(), prefix, pins, ..Default::default() };
            spec.pins.iter_mut().for_each(|p| p.kind = electura_core::PinType::Passive);
            spec.props.insert("footprint".into(), footprint.clone());
            box_symbol(&spec)
        });
        let pins = &symbol.pins;
        let reach = |f: fn(&electura_core::Pin) -> f64| pins.iter().map(f).fold(0.0f64, |m, v| m.max(v.abs()));
        // Room for the labels on both sides.
        let (w, h) = (reach(|p| p.x) + 90.0, reach(|p| p.y) + 40.0);
        if x + 2.0 * w > 1400.0 && x > 0.0 {
            (x, y, row) = (0.0, y + row, 0.0);
        }
        let grid = |v: f64| (v / 10.0).ceil() * 10.0;
        let at = [grid(x + w), grid(y + h)];
        parts.push(Part { id: format!("p{}", parts.len() + 1), symbol: id, x: at[0], y: at[1], unit: 1, reference: name.to_string(), value: e.get("value").to_string(), ..Default::default() });
        for p in pins {
            if let Some(net) = net_of.get(&(name, p.number.as_str())) {
                let rot = match p.dir {
                    PinDir::Right => 180,
                    PinDir::Left => 0,
                    PinDir::Down => 270,
                    PinDir::Up => 90,
                };
                labels.push(Label { id: format!("l{}", labels.len() + 1), x: at[0] + p.x, y: at[1] + p.y, rot, text: net.clone(), kind: LabelKind::Local, ..Default::default() });
            }
        }
        x += 2.0 * w;
        row = row.max(2.0 * h);
    }
    let sheet = &mut project.sheets[0];
    (sheet.parts, sheet.labels) = (parts, labels);
    notes.say("There is no schematic, so one was made from the board: a box for each component, with the names of its nets.");
}

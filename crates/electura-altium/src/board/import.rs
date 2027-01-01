//! A board of Altium to a board of Electura.

use super::footprint::{self, drawing, turn, Place};
use super::path::{self, dist, r6, P};
use super::raw::{is_copper, is_plane, layer, Item, Pcb, What};
use super::rules;
use crate::notes::Notes;
use crate::project::ids;
use crate::schematic::{clean, Instance, Known};
use electura_core::board::pad_nets;
use electura_core::geom::{point_in_polygon, signed_area2};
use electura_core::netlist::{netlist, Netlist};
use electura_core::shape::Drawn;
use electura_core::{Board, BoardComponent, BoardSide, CopperLayer, Drawing, Footprint, Keepout, Pad, PadKind, PadShape, Project, Stackup, Via, Zone};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Copper that is drawn by hand comes before what is poured.
const DRAWN: u32 = 1000;

/// The copper layers of a board from top to bottom, and the names of all layers.
pub struct Layers {
    index: HashMap<u8, usize>,
    order: Vec<u8>,
    stackup: Stackup,
    pub names: BTreeMap<u8, String>,
}

/// The old number of a layer from its new one.
fn old_number(id: i64) -> Option<u8> {
    match id {
        0x0100_FFFF => Some(layer::BOTTOM),
        0x0100_0001..=0x0100_001F => Some((id - 0x0100_0000) as u8),
        0x0101_0001..=0x0101_0010 => Some((id - 0x0101_0000) as u8 + layer::FIRST_PLANE - 1),
        _ => None,
    }
}

impl Layers {
    pub fn read(pcb: &Pcb, notes: &mut Notes) -> Layers {
        let b = &pcb.board;
        let mut out = Layers { index: HashMap::new(), order: Vec::new(), stackup: Stackup { copper: Vec::new(), thickness: 0.0 }, names: BTreeMap::new() };
        for n in 1..=82u8 {
            if let Some(name) = b.get(&format!("LAYER{n}NAME")) {
                out.names.insert(n, name.trim().to_string());
            }
        }
        let mut add = |l: Option<u8>, name: &str, copper: Option<f64>, other: Option<f64>| {
            match l {
                Some(l) if is_copper(l) && !out.index.contains_key(&l) => {
                    let t = copper.filter(|t| *t > 0.0).unwrap_or(0.035);
                    out.index.insert(l, out.order.len());
                    out.order.push(l);
                    out.stackup.copper.push(CopperLayer { name: name.to_string(), thickness_um: r6(t * 1000.0) });
                    out.stackup.thickness += t;
                }
                _ => {}
            }
            out.stackup.thickness += other.filter(|t| (0.0..20.0).contains(t)).unwrap_or(0.0);
        };
        // Newer files have the stack as a list.
        let rows = (0..512).map_while(|i| Some((i, b.get(&format!("V9_STACK_LAYER{i}_LAYERID"))?)));
        let rows: Vec<(usize, i64)> = rows.map(|(i, id)| (i, id.trim().parse().unwrap_or(0))).collect();
        if rows.iter().filter(|r| old_number(r.1).is_some()).count() >= 2 {
            for (i, id) in rows {
                let at = |k: &str| format!("V9_STACK_LAYER{i}_{k}");
                add(old_number(id), b.text(&at("NAME")), b.mm(&at("COPTHICK")), b.mm(&at("DIELHEIGHT")));
            }
        } else {
            // Older ones as a chain, from the top on.
            let (mut l, mut steps) = (i64::from(layer::TOP), 0);
            while (1..=82).contains(&l) && steps < 82 {
                let at = |k: &str| format!("LAYER{l}{k}");
                let next = b.int(&at("NEXT"));
                let below = b.mm(&at("DIELHEIGHT")).filter(|_| next != 0);
                add(Some(l as u8), b.text(&at("NAME")), b.mm(&at("COPTHICK")), below);
                l = next;
                steps += 1;
            }
        }
        // Copper on a layer that the stack does not have is copper all the same.
        let used: BTreeSet<u8> = pcb.items.iter().filter(|i| is_copper(i.layer) && !i.keepout).map(|i| i.layer).collect();
        let missing: Vec<u8> = used.into_iter().chain([layer::TOP, layer::BOTTOM]).filter(|l| !out.index.contains_key(l)).collect();
        for l in missing {
            let name = out.names.get(&l).cloned().unwrap_or_else(|| format!("Layer {l}"));
            if !matches!(l, layer::TOP | layer::BOTTOM) {
                notes.say(format!("There is copper on '{name}', which is not in the layer stack; it is a layer here."));
            }
            let at = if l == layer::TOP { 0 } else { out.order.iter().position(|o| *o == layer::BOTTOM).unwrap_or(out.order.len()) };
            out.order.insert(at, l);
            out.stackup.copper.insert(at, CopperLayer { name, thickness_um: 35.0 });
        }
        out.index = out.order.iter().enumerate().map(|(i, l)| (*l, i)).collect();
        for (i, c) in out.stackup.copper.iter_mut().enumerate().filter(|(_, c)| c.name.trim().is_empty()) {
            c.name = format!("Layer {}", i + 1);
        }
        let t = out.stackup.thickness;
        out.stackup.thickness = if (0.05..20.0).contains(&t) && b.has("LAYER1COPTHICK") { r6(t) } else { 1.6 };
        out
    }

    fn of(&self, l: u8) -> Option<usize> {
        self.index.get(&l).copied()
    }
}

/// The nets of the board and the nets they are in Electura: where most of their pads are.
struct NetMap {
    votes: BTreeMap<String, BTreeMap<String, usize>>,
    alone: BTreeSet<String>,
}

impl NetMap {
    fn name(&mut self, net: &str) -> String {
        if net.is_empty() {
            return String::new();
        }
        let best = self.votes.get(net).and_then(|v| v.iter().max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0))));
        match best {
            Some((name, _)) => name.clone(),
            None => {
                self.alone.insert(net.to_string());
                crate::text::name(net)
            }
        }
    }

    fn notes(self, notes: &mut Notes) {
        let split: Vec<String> = self.votes.iter().filter(|(_, v)| v.len() > 1).map(|(k, v)| format!("{k} ({})", v.keys().cloned().collect::<Vec<_>>().join(", "))).collect();
        notes.about("Nets of the board whose pads are on several nets of the schematic; their copper is on the one with most pads: ", &split, ".");
        // One net of the schematic that is two on the board: something is not up to date, or was read wrongly.
        let mut from: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (k, v) in &self.votes {
            v.keys().for_each(|n| from.entry(n).or_default().push(k));
        }
        let joined: Vec<String> = from.iter().filter(|(_, k)| k.len() > 1).map(|(n, k)| format!("{n} ({})", k.join(", "))).collect();
        notes.about("Nets of the schematic that are several nets on the board: ", &joined, ".");
        notes.about("Nets of the board with copper but without a pad that the schematic knows: ", &self.alone.into_iter().collect::<Vec<_>>(), ".");
    }
}

/// The references a board gives, for the parts of sheets that are there several times.
pub fn known(pcb: &Pcb) -> Vec<Known> {
    let names = known_names(pcb);
    let of = |(i, c): (usize, &crate::record::Props)| Known { path: ids(c.text("SOURCEUNIQUEID")), rooms: c.text("SOURCEHIERARCHICALPATH").to_string(), reference: names[i].clone() };
    pcb.components.iter().enumerate().map(of).filter(|k| !k.path.is_empty()).collect()
}

/// What every component is called on the board.
pub fn known_names(pcb: &Pcb) -> Vec<String> {
    let mut out: Vec<String> = pcb.components.iter().map(|c| c.text("SOURCEDESIGNATOR").trim().to_string()).collect();
    for i in &pcb.items {
        if let (What::Text(t), Some(c)) = (&i.what, i.component) {
            let name = t.text.trim();
            if t.is_designator && !name.is_empty() && !name.starts_with('.') && c < out.len() {
                out[c] = name.to_string();
            }
        }
    }
    out
}

fn component_place(c: &crate::record::Props) -> Place {
    let bottom = c.text("LAYER").eq_ignore_ascii_case("BOTTOM");
    Place { at: [r6(c.mm("X").unwrap_or(0.0)), r6(-c.mm("Y").unwrap_or(0.0))], rot: turn(-c.number("ROTATION").unwrap_or(0.0)), bottom }
}

/// Put a footprint among those of the project, or find the equal one.
fn keep(fp: Footprint, all: &mut BTreeMap<String, Footprint>, variants: &mut Vec<String>) -> String {
    let base = fp.id.clone();
    for n in 1.. {
        let id = if n == 1 { base.clone() } else { format!("{base}~{n}") };
        match all.get(&id) {
            Some(old) if footprint::same(old, &fp) => return id,
            Some(_) => {}
            None => {
                if n > 1 {
                    variants.push(id.clone());
                }
                all.insert(id.clone(), Footprint { id: id.clone(), ..fp });
                return id;
            }
        }
    }
    base
}

/// Parts name the footprint without the number that tells variants of it apart. Give them the one
/// that is on the board, or "Update board" would put another in its place.
fn name_variants(project: &mut Project, list: &Netlist, components: &[BoardComponent], notes: &mut Notes) {
    let on_board: HashMap<&str, &str> = components.iter().map(|c| (c.reference.as_str(), c.footprint.as_str())).collect();
    let mut of_part: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for c in &list.components {
        if let Some(fp) = on_board.get(c.reference.as_str()) {
            for u in &c.units {
                of_part.entry(&u.part).or_default().insert(fp);
            }
        }
    }
    for part in project.sheets.iter_mut().flat_map(|s| &mut s.parts) {
        let Some(name) = part.props.get_mut("footprint") else { continue };
        // A part of a sheet that is shown several times has one footprint for all of them.
        let fp = of_part.get(part.id.as_str()).and_then(|f| f.first());
        if let Some(fp) = fp.filter(|fp| fp.strip_prefix(name.as_str()).is_some_and(|n| n.starts_with('~'))) {
            *name = fp.to_string();
        }
    }
    let part_of: HashMap<&str, &str> = project.sheets.iter().flat_map(|s| &s.parts).filter_map(|p| Some((p.id.as_str(), p.props.get("footprint")?.as_str()))).collect();
    let others: Vec<&str> = list
        .components
        .iter()
        .filter(|c| {
            let of_sheet = c.units.first().and_then(|u| part_of.get(u.part.as_str()));
            on_board.get(c.reference.as_str()).zip(of_sheet).is_some_and(|(a, b)| a != b)
        })
        .map(|c| c.reference.as_str())
        .collect();
    notes.about("Components have another footprint on the board than in the schematic, and \"Update board\" gives them that of the schematic: ", &others, ".");
}

/// The id of the footprint of a component.
pub fn footprint_id(pattern: &str) -> String {
    format!("altium:{}", clean(pattern))
}

/// Read the board into the project.
pub fn import(pcb: &Pcb, project: &mut Project, instances: &[Instance], notes: &mut Notes) {
    let layers = Layers::read(pcb, notes);
    let list = netlist(project);
    let schematic = pad_nets(&list);
    let mut board = Board { stackup: layers.stackup.clone(), ..Default::default() };

    // --- components ----------------------------------------------------------------------------
    let mut of_component: Vec<Vec<&Item>> = vec![Vec::new(); pcb.components.len()];
    let mut loose: Vec<Item> = Vec::new();
    let mut free_pads: Vec<&Item> = Vec::new();
    for i in &pcb.items {
        match i.component {
            Some(c) if c < of_component.len() => of_component[c].push(i),
            _ if matches!(i.what, What::Pad(_)) => free_pads.push(i),
            _ => loose.push(i.clone()),
        }
    }
    let names = known_names(pcb);
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut votes: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    let (mut renamed, mut variants, mut strangers, mut other_names) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut by_part: HashMap<&str, Vec<&Instance>> = HashMap::new();
    for i in instances {
        if let Some(last) = i.path.last().filter(|l| !l.is_empty()) {
            by_part.entry(last).or_default().push(i);
        }
    }
    let known: HashMap<&str, &electura_core::netlist::Component> = list.components.iter().map(|c| (c.reference.as_str(), c)).collect();
    for (n, c) in pcb.components.iter().enumerate() {
        let place = component_place(c);
        let pattern = c.text("PATTERN");
        let made = footprint::footprint(footprint_id(pattern), pattern, &of_component[n], &place, &layers.names, notes);
        let nets: BTreeSet<&str> = of_component[n].iter().filter(|i| matches!(i.what, What::Pad(_))).map(|i| pcb.net(i)).filter(|n| !n.is_empty()).collect();
        for mut l in made.loose {
            l.component = None;
            loose.push(l);
        }
        let empty = made.footprint.pads.is_empty() && made.footprint.graphics.is_empty();
        let on_board = names[n].clone();
        // The part of the schematic: by its unique id, or else by its name.
        let path = ids(c.text("SOURCEUNIQUEID"));
        let linked = path.last().and_then(|l| by_part.get(l.as_str())).and_then(|list| {
            let named = |i: &&&Instance| i.reference == on_board;
            list.iter().find(named).or_else(|| list.first().filter(|_| list.len() == 1)).copied()
        });
        let mut reference = on_board.clone();
        if let Some(i) = linked {
            if i.reference != on_board && !i.reference.ends_with('?') && known.contains_key(i.reference.as_str()) {
                other_names.push(format!("{on_board} ({})", i.reference));
                reference = i.reference.clone();
            }
        }
        if reference.is_empty() {
            reference = "REF1".into();
        }
        if !taken.insert(reference.clone()) {
            let base = reference.clone();
            reference = (2..).map(|k| format!("{base}_{k}")).find(|r| !taken.contains(r)).unwrap_or(base);
            taken.insert(reference.clone());
            renamed.push(reference.clone());
        }
        let part = known.get(reference.as_str());
        if part.is_none() && empty {
            continue;
        }
        for i in &of_component[n] {
            let (What::Pad(p), net) = (&i.what, pcb.net(i)) else { continue };
            if let Some(to) = schematic.get(&(reference.clone(), p.name.trim().to_string())).filter(|t| !t.is_empty() && !net.is_empty()) {
                *votes.entry(net.to_string()).or_default().entry(to.clone()).or_default() += 1;
            }
        }
        if part.is_none() && !nets.is_empty() {
            strangers.push(reference.clone());
        }
        let id = keep(made.footprint, &mut project.footprints, &mut variants);
        let source = linked.filter(|i| i.reference == reference).map(|i| i.source.clone()).or_else(|| part.and_then(|p| p.sources().into_iter().next())).unwrap_or_default();
        board.components.push(BoardComponent {
            reference,
            footprint: id,
            x: place.at[0],
            y: place.at[1],
            rot: place.rot,
            side: if place.bottom { BoardSide::Bottom } else { BoardSide::Top },
            locked: c.yes("LOCKED"),
            source,
            free: part.is_none() && nets.is_empty(),
            ..Default::default()
        });
    }
    name_variants(project, &list, &board.components, notes);
    notes.about("Components that shared a reference on the board were renamed: ", &renamed, ".");
    notes.about("Components have another reference on the board than in the schematic; that of the schematic (in brackets) counts: ", &other_names, ".");
    notes.about("Components on the board that are not in the schematic, so that their pads have no net: ", &strangers, ".");
    notes.about("Footprints that differ from another of the same name were added with a number: ", &variants, ".");
    let on_board: BTreeSet<&str> = board.components.iter().map(|c| c.reference.as_str()).collect();
    if !list.components.is_empty() {
        let missing: Vec<&str> = list.components.iter().map(|c| c.reference.as_str()).filter(|r| !on_board.contains(r)).collect();
        notes.about("Parts of the schematic that are not on the board: ", &missing, ".");
        board.omitted = list.components.iter().filter(|c| !on_board.contains(c.reference.as_str())).filter_map(|c| c.sources().into_iter().next()).collect();
    }
    let mut nets = NetMap { votes, alone: BTreeSet::new() };

    // --- pads that belong to no component ------------------------------------------------------
    for i in free_pads {
        let What::Pad(p) = &i.what else { continue };
        let net = nets.name(pcb.net(i));
        let place = Place { at: [r6(p.at[0]), r6(p.at[1])], rot: 0.0, bottom: false };
        let Some(mut pad) = footprint::pad(p, i.layer, &place, notes) else { continue };
        if !net.is_empty() && pad.kind == PadKind::Through {
            // The nets of pads come from the schematic. A plated hole on a net is a via.
            if pad.shape != PadShape::Round {
                notes.simpler.add("pads without a component on a net (round vias here)");
            }
            let id = format!("v{}", board.vias.len() + 1);
            board.vias.push(Via { id, net, x: place.at[0], y: place.at[1], diameter: pad.w.min(pad.h), drill: r6(p.hole), from: 0, to: layers.order.len() - 1, locked: true, ..Default::default() });
            continue;
        }
        if !net.is_empty() {
            // A bare area of copper on its net.
            let outline = pad_outline(&pad, place.at);
            let on = if pad.side == BoardSide::Bottom { layers.order.len() - 1 } else { 0 };
            notes.simpler.add("pads without a component on a net (areas of copper here)");
            add_zone(&mut board, net, on, outline, DRAWN, None, Some(electura_core::Thermal::default()));
            continue;
        }
        (pad.x, pad.y) = (0.0, 0.0);
        let name = if pad.kind == PadKind::Npth { "Hole" } else { "Pad" };
        let size = if pad.kind == PadKind::Smd { pad.w } else { p.hole };
        let fp = Footprint { id: format!("altium:{name} {:.2}", size), name: format!("{name} {size:.2} mm"), pads: vec![pad], ..Default::default() };
        let id = keep(fp, &mut project.footprints, &mut Vec::new());
        let reference = (1..).map(|k| format!("{}{k}", if name == "Hole" { "MH" } else { "PAD" })).find(|r| !taken.contains(r)).unwrap_or_default();
        taken.insert(reference.clone());
        board.components.push(BoardComponent { reference, footprint: id, x: place.at[0], y: place.at[1], free: true, locked: i.locked, ..Default::default() });
    }

    // --- everything that is drawn --------------------------------------------------------------
    let read = rules::read(pcb, notes, |n| nets.name(n));
    let edge = path::drawn(&path::corners(&pcb.board));
    let outline = edge.ring().points().into_owned();
    let mut pieces = Vec::new();
    let (mut curved, mut drawn) = (0, 0);
    for i in &loose {
        let on = layers.of(i.layer);
        let on_all = i.layer == layer::MULTI;
        if let What::Region(r) = &i.what {
            if r.board_cutout {
                board.add_cutout(r.drawn.clone().unwrap_or_else(|| Drawn { pts: r.outline.clone(), ..Default::default() }));
                continue;
            }
            if r.kind == 1 {
                add_keepout(&mut board, on, r.outline.clone(), |k| k.copper = true);
                continue;
            }
        }
        // What a polygon was filled with; Electura fills it anew.
        if i.polygon.is_some() && !matches!(i.what, What::Via { .. } | What::Text(_)) {
            continue;
        }
        if i.keepout || i.layer == layer::KEEPOUT {
            if i.keeps & 7 == 0 {
                notes.lost.add("areas that only keep pads out");
                continue;
            }
            for o in footprint::outlines(&i.what) {
                add_keepout(&mut board, on, o, |k| (k.vias, k.tracks, k.copper) = (i.keeps & 1 != 0, i.keeps & 2 != 0, i.keeps & 4 != 0));
            }
            continue;
        }
        match &i.what {
            What::Via { at, diameter, hole, layers: [a, b], stacked } => {
                if *stacked {
                    notes.simpler.add("vias whose size differs from layer to layer");
                }
                let (a, b) = (layers.of(*a).unwrap_or(0), layers.of(*b).unwrap_or(layers.order.len() - 1));
                let id = format!("v{}", board.vias.len() + 1);
                board.vias.push(Via { id, net: nets.name(pcb.net(i)), x: r6(at[0]), y: r6(at[1]), diameter: r6(*diameter), drill: r6(*hole), from: a.min(b), to: a.max(b), locked: i.locked, ..Default::default() });
            }
            What::Track { .. } | What::Arc { .. } if on.is_some() || on_all => {
                if is_plane(i.layer) {
                    notes.lost.add("lines in the copper of plane layers");
                    continue;
                }
                let (pts, width) = match &i.what {
                    What::Track { a, b, width } => (vec![*a, *b], *width),
                    What::Arc { c, r, from, to, width } => {
                        curved += 1;
                        (path::arc_points(*c, *r, *from, *to), *width)
                    }
                    _ => continue,
                };
                let net = nets.name(pcb.net(i));
                if net.is_empty() && width < read.rules.min_track_width - 1e-6 {
                    // A picture filled with fine lines, which would be thousands of tracks.
                    drawn += 1;
                    continue;
                }
                let all: Vec<usize> = on.map_or_else(|| (0..layers.order.len()).collect(), |l| vec![l]);
                for l in all {
                    pieces.extend(pts.windows(2).map(|w| path::Piece { a: w[0], b: w[1], width, layer: l, net: net.clone(), locked: i.locked }));
                }
            }
            What::Fill { a, b, rot } if on.is_some() || on_all => {
                let net = nets.name(pcb.net(i));
                for l in on.map_or_else(|| (0..layers.order.len()).collect::<Vec<_>>(), |l| vec![l]) {
                    add_zone(&mut board, net.clone(), l, path::turned_box(*a, *b, *rot), DRAWN, None, Some(electura_core::Thermal::default()));
                }
            }
            What::Region(r) if r.kind == 0 && on.is_some() => {
                let net = nets.name(pcb.net(i));
                add_zone(&mut board, net, on.unwrap_or(0), with_holes(r.outline.clone(), &r.holes), DRAWN, None, Some(electura_core::Thermal::default()));
            }
            What::Text(t) => {
                let name = match i.layer {
                    layer::TOP_SILK => "silk-top",
                    layer::BOTTOM_SILK => "silk-bottom",
                    _ => {
                        notes.lost.add(if on.is_some() { "texts in copper" } else { "texts on mechanical and other layers" });
                        continue;
                    }
                };
                let back = i.layer == layer::BOTTOM_SILK;
                if t.mirrored != back {
                    notes.simpler.add("texts on the board that are to be read from the other side");
                }
                for shape in footprint::text(t, &|p| p, notes) {
                    let shape = if back { footprint::seen_from_behind(shape) } else { shape };
                    board.drawings.push(Drawing { id: format!("d{}", board.drawings.len() + 1), layer: name.into(), width: (t.stroke > 0.0).then(|| r6(t.stroke)), shape });
                }
            }
            what => {
                let name = match i.layer {
                    layer::TOP_SILK => "silk-top",
                    layer::BOTTOM_SILK => "silk-bottom",
                    _ => {
                        if !matches!(what, What::Body | What::Other) {
                            notes.lost.add("lines and areas on mechanical and other layers");
                        }
                        continue;
                    }
                };
                if let Some((shape, width)) = drawing(what, &|p| [r6(p[0]), r6(p[1])], false) {
                    board.drawings.push(Drawing { id: format!("d{}", board.drawings.len() + 1), layer: name.into(), width: (width > 0.0).then(|| r6(width)), shape });
                }
            }
        }
    }
    notes.lost.many("lines without a net in copper, finer than any track (a picture or a logo)", drawn);
    notes.simpler.many("arcs of tracks (straight pieces here, up to 0.005 mm beside them)", curved);
    board.tracks = path::tracks(&pieces);

    polygons(pcb, &layers, &outline, &read, &mut board, &mut nets, notes);
    board.rules = read.rules;
    notes.lost.many("dimensions", pcb.dimensions);

    // The outline, with its corner at the origin.
    if outline.len() < 3 {
        notes.say("The board has no outline.");
    } else {
        let b = electura_core::geom::points_box(&outline);
        board.set_outline(edge);
        shift(&mut board, -b[0], -b[1]);
    }
    nets.notes(notes);
    project.board = Some(board);
}

/// Areas of copper that Altium pours, and the planes.
fn polygons(pcb: &Pcb, layers: &Layers, board_outline: &[P], read: &rules::Read, board: &mut Board, nets: &mut NetMap, notes: &mut Notes) {
    let net_of = |p: &crate::record::Props| p.get("NET").and_then(|n| n.trim().parse::<usize>().ok()).and_then(|n| pcb.nets.get(n)).cloned().unwrap_or_default();
    let last = pcb.polygons.iter().map(|p| p.int("POURINDEX")).max().unwrap_or(0).clamp(0, 900);
    // The parts of a split plane have no order; one that lies in another is the smaller one.
    let areas: Vec<(&str, f64)> = pcb.polygons.iter().map(|p| (p.text("LAYER"), signed_area2(&path::from_props(p)).abs())).collect();
    for (p, (own_layer, own_area)) in pcb.polygons.iter().zip(&areas) {
        let outline = path::from_props(p);
        let Some(on) = super::raw::layer_by_name(p.text("LAYER")).and_then(|l| layers.of(l)) else {
            notes.lost.add("polygons on layers without copper");
            continue;
        };
        if outline.len() < 3 {
            continue;
        }
        if p.yes("SHELVED") {
            notes.lost.add("shelved polygons");
            continue;
        }
        if p.get("HATCHSTYLE").is_some_and(|h| !matches!(h, "Solid" | "None" | "")) {
            notes.simpler.add("hatched polygons (solid here)");
        }
        // Altium pours them one after the other; the first gets the copper.
        let priority = (last - p.int("POURINDEX").clamp(0, last)) as u32;
        let split = is_plane(layers.order[on]);
        let net = nets.name(&net_of(p));
        let own = read.named.get(&polygon_name(p.text("NAME"))).copied().unwrap_or_default();
        add_zone(board, net, on, outline, if split { 1 + areas.iter().filter(|(l, a)| l == own_layer && a > own_area).count() as u32 } else { priority }, own.0.or(read.polygon_clearance), own.1.or(read.thermal));
    }
    for (on, l) in layers.order.iter().enumerate().filter(|(_, l)| is_plane(**l)) {
        let name = pcb.board.text(&format!("PLANE{}NETNAME", l - layer::FIRST_PLANE + 1)).trim();
        let net = if name == "(No Net)" || name == "(Multiple Nets)" { String::new() } else { nets.name(name) };
        if board_outline.len() >= 3 && !net.is_empty() {
            add_zone(board, net, on, board_outline.to_vec(), 0, None, read.thermal);
        }
    }
}

/// The name of a polygon, which may be written as the numbers of its characters.
fn polygon_name(text: &str) -> String {
    let codes: Option<Vec<u16>> = text.split(',').map(|n| n.trim().parse().ok()).collect();
    codes.map_or_else(|| text.to_string(), |c| String::from_utf16_lossy(&c))
}

fn add_zone(board: &mut Board, net: String, layer: usize, outline: Vec<P>, priority: u32, clearance: Option<f64>, thermal: Option<electura_core::Thermal>) {
    if outline.len() >= 3 && signed_area2(&outline).abs() > 1e-9 {
        let id = format!("z{}", board.zones.len() + 1);
        board.zones.push(Zone { id, net, layer, outline, clearance, priority, thermal, locked: false });
    }
}

fn add_keepout(board: &mut Board, on: Option<usize>, outline: Vec<P>, set: impl Fn(&mut Keepout)) {
    if outline.len() >= 3 {
        let mut k = Keepout { id: format!("k{}", board.keepouts.len() + 1), layers: on.into_iter().collect(), outline, ..Default::default() };
        set(&mut k);
        board.keepouts.push(k);
    }
}

/// An outline that goes into each of its holes and out again by the same way.
fn with_holes(mut outline: Vec<P>, holes: &[Vec<P>]) -> Vec<P> {
    for hole in holes.iter().take(500) {
        // Looking for the shortest way takes the product of the two; a wild file is not worth it.
        if outline.len().saturating_mul(hole.len()) > 20_000_000 || !hole.iter().all(|p| point_in_polygon(*p, &outline)) {
            continue;
        }
        let pairs = outline.iter().enumerate().flat_map(|(i, p)| hole.iter().enumerate().map(move |(j, q)| (i, j, dist(*p, *q))));
        let Some((i, j, _)) = pairs.min_by(|a, b| a.2.total_cmp(&b.2)) else { continue };
        let mut ring: Vec<P> = hole[j..].iter().chain(&hole[..=j]).copied().collect();
        if (signed_area2(&outline) > 0.0) == (signed_area2(hole) > 0.0) {
            ring.reverse();
        }
        let back = outline[i];
        ring.push(back);
        outline.splice(i + 1..i + 1, ring);
    }
    outline
}

/// The outline of the copper of a pad around a place.
fn pad_outline(p: &Pad, at: P) -> Vec<P> {
    let mut one = p.clone();
    (one.x, one.y) = (at[0], at[1]);
    let shape = electura_core::board::pad_shapes(&one).into_iter().next();
    shape.map_or_else(Vec::new, |s| match &s.pts[..] {
        [c] => path::tidy(path::arc_points(*c, s.r, 0.0, 360.0)),
        [a, b] if s.r > 0.0 => {
            let angle = -(b[1] - a[1]).atan2(b[0] - a[0]).to_degrees();
            path::tidy([path::arc_points(*b, s.r, angle - 90.0, angle + 90.0), path::arc_points(*a, s.r, angle + 90.0, angle + 270.0)].concat())
        }
        pts => pts.to_vec(),
    })
}

/// Move everything on the board.
fn shift(b: &mut Board, dx: f64, dy: f64) {
    let go = |p: &mut P| *p = [r6(p[0] + dx), r6(p[1] + dy)];
    let lists = b.zones.iter_mut().map(|z| &mut z.outline).chain(b.keepouts.iter_mut().map(|k| &mut k.outline)).chain(b.tracks.iter_mut().map(|t| &mut t.pts));
    lists.chain(b.cutouts.iter_mut()).chain([&mut b.outline]).flatten().for_each(go);
    let step = |x: &mut f64, y: &mut f64| (*x, *y) = (r6(*x + dx), r6(*y + dy));
    b.components.iter_mut().for_each(|c| step(&mut c.x, &mut c.y));
    b.vias.iter_mut().for_each(|v| step(&mut v.x, &mut v.y));
    for d in &mut b.drawings {
        use electura_core::Graphic::*;
        match &mut d.shape {
            Line { pts, .. } => pts.iter_mut().for_each(go),
            Rect { x, y, .. } | Text { x, y, .. } => step(x, y),
            Circle { cx, cy, .. } | Arc { cx, cy, .. } => step(cx, cy),
        }
    }
}


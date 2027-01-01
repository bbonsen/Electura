//! The board of a project → `<board>`. The table is that of the import, read the other way.

use super::library::{restore, tidy, Libraries};
use super::Shared;
use crate::board::{kept, DRAWING_LAYERS, HOLE};
use crate::library::{DRAWINGS, EAGLE};
use crate::rules::{self, Copper, RULES};
use crate::shape::{elements, number, r6, widened, Drawn, Rot};
use crate::xml::Element;
use electura_core::shape;
use electura_core::board::pad_nets;
use electura_core::connectivity::ratsnest;
use electura_core::netlist::natural_cmp;
use electura_core::teardrop::teardrops;
use electura_core::{BoardSide, Fill, Graphic, Keepout, PadKind};
use std::collections::{BTreeMap, HashMap};

fn wire(a: [f64; 2], b: [f64; 2], width: f64, layer: u32) -> Element {
    let e = Element::new("wire").with("x1", number(a[0])).with("y1", number(-a[1])).with("x2", number(b[0])).with("y2", number(-b[1]));
    e.with("width", number(width)).with("layer", layer.to_string())
}

/// How far a line bends. In Eagle that is counter-clockwise.
fn bend(piece: &shape::Piece) -> Option<String> {
    if let shape::Piece::Arc(a) = piece { Some(number(-a.angle)) } else { None }
}

fn polygon(outline: &[[f64; 2]], width: f64, layer: u32) -> Element {
    // The edge is drawn with a pen, half of which is outside.
    let inside = widened(outline, -width / 2.0);
    let (pts, width) = if inside == outline { (outline.to_vec(), 0.0) } else { (inside, width) };
    let vertices = pts.iter().map(|p| Element::new("vertex").with("x", number(p[0])).with("y", number(-p[1])));
    Element::new("polygon").with("width", number(width)).with("layer", layer.to_string()).inside(vertices)
}

pub(super) fn write(shared: &mut Shared) -> Option<Element> {
    let project = shared.project;
    let board = project.board.as_ref()?;
    let numbers = Copper::numbers(board).0;
    let layer = |i: usize| numbers.get(i).copied().unwrap_or(16);
    let mut plain: Vec<Element> = Vec::new();
    let mut packages = Libraries::default();
    let index: HashMap<String, usize> = shared.list.nets.iter().enumerate().map(|(i, n)| (n.name.clone(), i)).collect();
    let nets = pad_nets(&shared.list);
    // Net → what is on it.
    let mut signals: BTreeMap<String, Vec<Element>> = BTreeMap::new();

    // --- Components ---------------------------------------------------------------------------
    let mut parts: Vec<Element> = Vec::new();
    let mut missing: Vec<&str> = Vec::new();
    for c in &board.components {
        let Some(fp) = project.footprints.get(&c.footprint) else {
            missing.push(&c.reference);
            continue;
        };
        if let (true, [hole], true) = (c.free && c.footprint.starts_with(HOLE), &fp.pads[..], c.foreign.is_empty()) {
            plain.push(Element::new("hole").with("x", number(c.x)).with("y", number(-c.y)).with("drill", number(hole.drill.unwrap_or(0.0))));
            continue;
        }
        let known = shared.parts.get(&c.reference).filter(|_| !c.free);
        let name = known.map_or_else(|| tidy(&c.reference, "PART"), |(name, _)| name.clone());
        let library = known.map_or_else(|| Libraries::library_of(fp), |(_, placed)| placed.library.clone());
        // Named as in the schematic: that asked for its packages in the order of its parts.
        let package = shared.libraries.package(&library, fp, &mut shared.notes);
        packages.adopt(&shared.libraries, &library, &package);
        let part = shared.list.components.iter().find(|p| p.reference == c.reference);
        if part.is_some_and(|p| !c.free && p.footprint.trim() != c.footprint) {
            shared.notes.say(format!("{} has another footprint on the board than in the schematic. Update the board first, or Eagle finds the two do not agree.", c.reference));
        }
        let turn = Rot::from_clockwise(c.rot, c.side == BoardSide::Bottom);
        let own = kept(c.foreign.get(EAGLE));
        let smashed = own.iter().any(|a| a.attr("x").is_some());
        let mut e = Element::new("element").with("name", name.as_str()).with("library", library).with("package", package).with("value", part.map_or("", |p| p.value.as_str())).with("x", number(c.x)).with("y", number(-c.y));
        e = e.with_opt("locked", c.locked.then_some("yes")).with_opt("populate", part.is_some_and(|p| p.dnp).then_some("no")).with_opt("smashed", smashed.then_some("yes"));
        e = e.with_opt("rot", (turn.angle != 0.0 || turn.mirror).then(|| turn.text()));
        if let Some(p) = part {
            for config in &project.configurations {
                if p.sources().iter().find_map(|s| config.fitted.get(s)) == Some(&false) {
                    e.children.push(Element::new("variant").with("name", tidy(&config.name, &config.id)).with("populate", "no"));
                }
            }
        }
        e.children.extend(own);
        parts.push(e);
        if c.free {
            continue;
        }
        for (pad, pad_name) in fp.pads.iter().zip(super::library::pad_names(fp)).filter(|(p, _)| p.kind != PadKind::Npth) {
            if let Some(net) = nets.get(&(c.reference.clone(), pad.number.clone())).filter(|n| !n.is_empty()) {
                // A pad that is alone is on a net when the schematic draws one.
                if index.get(net).is_some_and(|i| shared.list.nets[*i].nodes.len() > 1 || shared.nets.contains_key(i)) {
                    signals.entry(net.clone()).or_default().push(Element::new("contactref").with("element", name.as_str()).with("pad", pad_name));
                }
            }
        }
    }
    shared.notes.about("The footprint of these components is not in the project, so they are left out: ", &missing, ".");

    // --- Copper -------------------------------------------------------------------------------
    let pen = r6(board.rules.min_track_width.max(0.1));
    let last = board.zones.iter().map(|z| z.priority).max().unwrap_or(0);
    if last > 5 {
        shared.notes.say("Eagle has six ranks for areas. Areas below the sixth share a rank.");
    }
    for z in board.zones.iter().filter(|z| z.outline.len() > 2) {
        let mut e = polygon(&z.outline, pen, layer(z.layer));
        e = e.with_opt("isolate", z.clearance.map(number)).with_opt("rank", (last > 0).then(|| (last - z.priority + 1).clamp(1, 6).to_string()));
        if let Some(t) = z.thermal {
            if t.gap <= 0.0 {
                e = e.with("thermals", "no");
            } else {
                shared.notes.simpler.add("areas with thermal bridges of their own width");
            }
        }
        signals.entry(z.net.clone()).or_default().push(e);
    }
    let mut cut: Vec<&Keepout> = Vec::new();
    for k in board.keepouts.iter().filter(|k| k.outline.len() > 2) {
        // For copper alone that is an area cut out of the others, which belongs to a signal.
        if k.copper && !k.tracks {
            cut.push(k);
        }
        plain.extend(keepout(shared, k, &numbers));
    }
    for k in cut {
        for l in (0..numbers.len()).filter(|l| k.layers.is_empty() || k.layers.contains(l)) {
            let net = board.zones.iter().find(|z| z.layer == l).map(|z| z.net.clone());
            match net {
                Some(net) => signals.entry(net).or_default().push(polygon(&k.outline, pen, layer(l)).with("pour", "cutout")),
                None => shared.notes.lost.add("areas kept free of the copper of zones, on layers without a zone"),
            }
        }
    }
    for t in &board.tracks {
        let list = signals.entry(t.net.clone()).or_default();
        list.extend(t.path().iter().map(|piece| wire(piece.from(), piece.to(), t.width, layer(t.layer)).with_opt("curve", bend(piece))));
        shared.notes.lost.many("locks on tracks", usize::from(t.locked));
    }
    shared.notes.lost.many("teardrops", teardrops(project, &shared.list).len());
    for v in &board.vias {
        let e = Element::new("via").with("x", number(v.x)).with("y", number(-v.y)).with("extent", format!("{}-{}", layer(v.from), layer(v.to)));
        let e = e.with("drill", number(v.drill)).with("diameter", number(v.diameter)).with_opt("locked", v.locked.then_some("yes"));
        signals.entry(v.net.clone()).or_default().push(e);
    }
    for a in ratsnest(project, &shared.list).airwires {
        signals.entry(a.net).or_default().push(wire(a.from, a.to, 0.0, 19).with("extent", format!("{}-{}", layer(a.from_layer), layer(a.to_layer))));
    }

    // --- Everything else ----------------------------------------------------------------------
    for ring in std::iter::once(shape::outline_ring(board)).chain(shape::cutout_rings(board)).filter(|r| r.pts.len() > 2) {
        plain.extend(ring.path().iter().map(|piece| {
            wire(piece.from(), piece.to(), 0.0, 20).with_opt("curve", bend(piece))
        }));
    }
    let simple = kept(board.foreign.get(DRAWINGS));
    for (number, name) in DRAWING_LAYERS {
        let mut shapes: Vec<Drawn> = board.drawings.iter().filter(|d| d.layer == name).map(|d| Drawn { width: d.line_width(), shape: d.shape.clone() }).collect();
        plain.extend(restore(simple.clone(), &mut shapes, |e| e.get("layer") == number));
        plain.extend(shapes.iter().flat_map(|d| elements(&d.shape, d.width, number.parse().unwrap_or(21), name == "silk-bottom", false)));
    }
    shared.notes.lost.many("drawings on layers Eagle has not", board.drawings.iter().filter(|d| !DRAWING_LAYERS.iter().any(|(_, n)| *n == d.layer)).count());
    shared.notes.lost.many("locks on zones", board.zones.iter().filter(|z| z.locked).count());
    plain.extend(kept(board.foreign.get(EAGLE)));

    let mut named: Vec<(String, usize, Vec<Element>)> = Vec::new();
    for (net, items) in signals {
        let name = match index.get(&net) {
            Some(i) => shared.net(*i),
            // Copper on no net still is a signal in Eagle, one with a made-up name.
            None if net.is_empty() => shared.made_up_name(),
            None => tidy(&net, "NET"),
        };
        let class = shared.class(&net);
        named.push((name, class, items));
    }
    named.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    let signals = named.into_iter().map(|(name, class, items)| Element::new("signal").with("name", name).with_opt("class", (class > 0).then(|| class.to_string())).inside(items));
    let placed = board.components.iter().filter_map(|c| project.footprints.get(&c.footprint)).flat_map(|f| &f.pads);
    let holes: Vec<(f64, f64)> = placed.filter(|p| p.kind == PadKind::Through).map(|p| (p.drill.unwrap_or(0.0), p.w.min(p.h))).collect();
    let variants = project.configurations.iter().map(|c| Element::new("variantdef").with("name", tidy(&c.name, &c.id)));
    let autorouter = kept(board.foreign.get(RULES)).into_iter().find(|e| e.name == "autorouter");
    let mut out = Element::new("board").inside([
        Element::new("plain").inside(plain),
        packages.element(true),
        Element::new("attributes"),
        Element::new("variantdefs").inside(variants),
        shared.classes_element(),
        rules::element(board, &holes),
    ]);
    out.children.extend(autorouter);
    out.children.extend([Element::new("elements").inside(parts), Element::new("signals").inside(signals)]);
    Some(out)
}

/// A keep-out area on Eagle's layers for them; that for the copper of zones alone is no such.
fn keepout(shared: &mut Shared, k: &Keepout, numbers: &[u32]) -> Vec<Element> {
    let bottom = numbers.len() - 1;
    let on = |l: usize| k.layers.is_empty() || k.layers.contains(&l);
    let mut layers: Vec<u32> = Vec::new();
    for (side, component, track) in [(0, 39, 41), (bottom, 40, 42)] {
        if on(side) {
            layers.extend(k.components.then_some(component));
            layers.extend(k.tracks.then_some(track));
        }
    }
    layers.extend(k.vias.then_some(43));
    if k.tracks && !k.copper {
        shared.notes.simpler.add("areas kept free of tracks (in Eagle also of the copper of zones)");
    }
    if k.tracks && (1..bottom).any(on) {
        shared.notes.simpler.add("keep-out areas on inner layers (Eagle has them for the top and the bottom)");
    }
    let shape = Graphic::Line { pts: k.outline.clone(), closed: true, fill: Fill::Solid, unit: 0 };
    layers.into_iter().flat_map(|l| elements(&shape, 0.0, l, false, false)).collect()
}

//! Libraries: packages → footprints, and symbols with their device set → symbols.
//!
//! An Eagle part is a *device*: a symbol for each gate, a package, and which pin is on which pad.
//! In Electura that is one symbol with a unit for each gate, whose pin numbers are the pads.
//!
//! * A pin that is on several pads becomes as many pins at the same place, all but the first
//!   hidden.
//! * `NAME@1` tells pins of the same name apart in Eagle; here the pad does, and the name is `NAME`.
//! * A pad whose diameter is not given gets the one the design rules of the board say.
//! * Copper drawn on a pad belongs to the pad, a slot milled through it is its drill.
//! * What Electura has no place for stays with the footprint, as Eagle has it, and goes back.

use crate::notes::{plain_text, Notes};
use crate::rules::Drc;
use crate::shape::{convert, corners, curve_of, join, norm_deg, r6, rectangle, units, widened, Converted, Drawn, Frame, Rot};
use crate::xml::{self, Element};
use electura_core::board::pad_shapes;
use electura_core::geom::{overlaps_polygon, point_in_polygon};
use electura_core::{clip, BoardSide, Fill, Footprint, FootprintGraphic, Graphic, Pad, PadKind, PadShape, Paste, Pin, PinDir, PinType, Symbol};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Key in the `foreign` fields of what is kept, as Eagle has it.
pub(crate) const EAGLE: &str = "eagle";
/// Key of drawings that are shown in a simpler form.
pub(crate) const DRAWINGS: &str = "eagle-drawings";

/// The most things on copper in one package that are looked at one by one.
const MAX_COPPER: usize = 400;

/// Names for libraries that are unique: Eagle tells two of the same name apart by an address.
#[derive(Debug, Default)]
pub(crate) struct LibraryNames(BTreeMap<(String, String), String>);

impl LibraryNames {
    pub fn get(&mut self, name: &str, urn: &str) -> String {
        if let Some(known) = self.0.get(&(name.to_string(), urn.to_string())) {
            return known.clone();
        }
        let clean = clean(name, "library");
        let mut out = clean.clone();
        let mut n = 2;
        while self.0.values().any(|v| *v == out) {
            out = format!("{clean}~{n}");
            n += 1;
        }
        self.0.insert((name.to_string(), urn.to_string()), out.clone());
        out
    }
}

impl LibraryNames {
    /// The name a library has already, by its address or else by its name alone.
    fn known(&self, name: &str, urn: &str) -> Option<&str> {
        let exact = self.0.get(&(name.to_string(), urn.to_string()));
        exact.or_else(|| self.0.iter().find(|((n, _), _)| n == name).map(|(_, v)| v)).map(String::as_str)
    }
}

/// A name as a part of an id: without what separates the parts.
pub(crate) fn clean(name: &str, instead: &str) -> String {
    let out: String = name.trim().chars().map(|c| if c == ':' || c == '|' || c.is_control() { '_' } else { c }).collect();
    if out.is_empty() { instead.to_string() } else { out }
}

/// The libraries of a file, found by name.
#[derive(Debug, Default)]
pub(crate) struct Libraries<'a> {
    by: HashMap<(&'a str, &'a str), &'a Element>,
    /// Item by kind, library (its place in memory) and name.
    items: HashMap<(usize, &'static str, &'a str), &'a Element>,
}

const KINDS: [(&str, &str); 3] = [("packages", "package"), ("symbols", "symbol"), ("devicesets", "deviceset")];

impl<'a> Libraries<'a> {
    pub fn read(list: impl Iterator<Item = &'a Element>) -> Libraries<'a> {
        let mut out = Libraries::default();
        for lib in list {
            out.by.entry((lib.get("name"), lib.get("urn"))).or_insert(lib);
            for (group, kind) in KINDS {
                for item in lib.items(group, kind) {
                    out.items.entry((std::ptr::from_ref(lib) as usize, kind, item.get("name"))).or_insert(item);
                }
            }
        }
        out
    }

    /// The library that `library` and `library_urn` of an element name.
    pub fn of(&self, e: &'a Element) -> Option<&'a Element> {
        let (name, urn) = (e.get("library"), e.get("library_urn"));
        self.by.get(&(name, urn)).or_else(|| self.by.iter().filter(|((n, _), _)| *n == name).min_by_key(|(k, _)| **k).map(|(_, l)| l)).copied()
    }

    pub fn item(&self, lib: &'a Element, kind: &'static str, name: &'a str) -> Option<&'a Element> {
        self.items.get(&(std::ptr::from_ref(lib) as usize, kind, name)).copied()
    }
}

// ---------------------------------------------------------------------------------------------
// Packages
// ---------------------------------------------------------------------------------------------

/// Electura's layer for a drawing in a package on an Eagle layer.
fn footprint_layer(layer: &str) -> Option<&'static str> {
    match layer {
        "21" => Some("silk"),
        "51" => Some("fab"),
        "39" => Some("courtyard"),
        "20" | "46" => Some("edge"),
        _ => None,
    }
}

/// What a kept thing is, for a note.
pub(crate) fn kind_of(e: &Element) -> &'static str {
    match (e.name.as_str(), e.get("layer")) {
        ("dimension", _) => "dimensions",
        ("text", _) => "texts on other layers",
        (_, "1" | "16") => "drawings on copper",
        (_, "29" | "30" | "31" | "32") => "drawings on the solder mask or for solder paste",
        (_, "39" | "40" | "41" | "42" | "43") => "keep-out areas of footprints",
        _ => "drawings on other layers",
    }
}

/// `>NAME` and the like: Electura shows names in its own way.
pub(crate) fn is_placeholder(e: &Element) -> bool {
    e.name == "text" && e.text.trim_start().starts_with('>')
}

/// One line of text for an element that is kept.
pub(crate) fn line(e: &Element) -> String {
    xml::to_text(e).replace('\n', if e.children.is_empty() { "&#10;" } else { "" }).trim_end_matches("&#10;").to_string()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

/// A package as a footprint.
pub(crate) fn footprint(package: &Element, id: String, drc: &Drc, notes: &mut Notes) -> Footprint {
    let mut fp = Footprint { id, name: package.get("name").to_string(), description: package.child("description").map(|d| plain_text(&d.text)).unwrap_or_default(), ..Default::default() };
    let frame = Frame::FOOTPRINT;
    let mut first = true;
    // Pads without a mask opening or paste of their own, to be found among the drawings.
    let mut masked: Vec<usize> = Vec::new();
    let mut unpasted: Vec<usize> = Vec::new();
    for e in &package.children {
        let p = frame.at(e, "x", "y");
        let rot = Rot::of(e).clockwise();
        let mut pad = Pad { number: e.get("name").to_string(), x: p[0], y: p[1], rot, ..Default::default() };
        match e.name.as_str() {
            "pad" => {
                let drill = e.n("drill").abs();
                let d = e.num("diameter").filter(|d| *d > 0.0).map_or_else(|| drc.pad_diameter(drill), |d| d.max(drill));
                pad.kind = PadKind::Through;
                pad.drill = Some(r6(drill));
                (pad.w, pad.h) = (r6(d), r6(d));
                let forced = match drc.get(if first || e.get("first") == "yes" { "psFirst" } else { "psTop" }, -1.0) as i32 {
                    -1 if first || e.get("first") == "yes" => drc.get("psTop", -1.0) as i32,
                    shape => shape,
                };
                let shape = match forced {
                    0 => "square",
                    1 => "round",
                    2 => "octagon",
                    _ => e.get("shape"),
                };
                match shape {
                    "square" => pad.shape = PadShape::Rect,
                    "octagon" => (pad.shape, pad.polygons) = (PadShape::Polygon, vec![octagon(d)]),
                    "long" => (pad.shape, pad.w) = (PadShape::Oval, r6(d * (1.0 + drc.get("psElongationLong", 100.0).clamp(0.0, 1000.0) / 100.0))),
                    "offset" => {
                        // As long as a long one, with the hole in one end.
                        let long = d * drc.get("psElongationOffset", 100.0).clamp(0.0, 1000.0) / 100.0;
                        let oval = clip::grown(&[[0.0, 0.0], [long, 0.0]], d / 2.0).into_iter().map(|p| clip::to_mm(p).map(r6)).collect();
                        (pad.shape, pad.polygons) = (PadShape::Polygon, vec![oval]);
                    }
                    _ => pad.shape = PadShape::Round,
                }
                pad.fit_if_polygon();
                first = false;
            }
            "smd" => {
                (pad.w, pad.h) = (r6(e.n("dx").abs()), r6(e.n("dy").abs()));
                let short = pad.w.min(pad.h);
                let radius = drc.corner(short, e.n("roundness").clamp(0.0, 100.0));
                pad.shape = if radius >= 0.5 {
                    if near(pad.w, pad.h) { PadShape::Round } else { PadShape::Oval }
                } else if radius > 0.0 {
                    pad.radius = Some(radius);
                    PadShape::RoundRect
                } else {
                    PadShape::Rect
                };
                pad.side = if e.get("layer") == "16" { BoardSide::Bottom } else { BoardSide::Top };
                if e.get("cream") == "no" {
                    pad.paste = Some(Paste::NONE);
                    unpasted.push(fp.pads.len());
                }
            }
            "hole" => {
                let d = r6(e.n("drill").abs());
                (pad.kind, pad.shape, pad.number, pad.rot) = (PadKind::Npth, PadShape::Round, String::new(), 0.0);
                (pad.w, pad.h, pad.drill) = (d, d, Some(d));
            }
            _ => continue,
        }
        if e.get("stop") == "no" {
            // Closed, unless something is drawn on the mask in its place.
            pad.mask_margin = Some(r6(-pad.w.min(pad.h) / 2.0));
            masked.push(fp.pads.len());
        }
        fp.pads.push(pad);
    }

    let mut kept: Vec<&Element> = Vec::new();
    let mut copper: Vec<(&Element, BoardSide, Vec<[f64; 2]>)> = Vec::new();
    let mut windows: Vec<(&Element, BoardSide, Vec<[f64; 2]>)> = Vec::new();
    let mut drawn: BTreeMap<&'static str, Vec<Drawn>> = BTreeMap::new();
    let mut simpler: Vec<&Element> = Vec::new();
    let mut slots: Vec<&Element> = Vec::new();
    for e in &package.children {
        let layer = e.get("layer");
        if matches!(e.name.as_str(), "pad" | "smd" | "hole" | "description") {
            continue;
        }
        let side = if matches!(layer, "16" | "30" | "32") { BoardSide::Bottom } else { BoardSide::Top };
        if matches!(layer, "1" | "16") && copper.len() < MAX_COPPER {
            let shapes = copper_shapes(e, &frame);
            if !shapes.is_empty() {
                copper.extend(shapes.into_iter().map(|s| (e, side, s)));
                continue;
            }
        }
        if e.name == "rectangle" && matches!(layer, "31" | "32") && !unpasted.is_empty() {
            windows.push((e, side, rectangle(e, &frame)));
            continue;
        }
        if e.name == "rectangle" && matches!(layer, "29" | "30") && opens(&mut fp.pads, &masked, side, &rectangle(e, &frame)) {
            continue;
        }
        if layer == "46" && e.name == "wire" && fp.pads.iter().any(|p| through_middle(p, e, &frame)) {
            slots.push(e);
            continue;
        }
        match footprint_layer(layer).filter(|_| !is_placeholder(e)).and_then(|l| convert(e, &frame).map(|c| (l, c))) {
            Some((layer, Converted { drawn: shapes, simpler: how })) => {
                if let Some(how) = how {
                    notes.simpler.add(how);
                    simpler.push(e);
                }
                drawn.entry(layer).or_default().extend(shapes);
            }
            None => {
                if !is_placeholder(e) {
                    notes.kept.add(kind_of(e));
                }
                kept.push(e);
            }
        }
    }
    kept.extend(merge_copper(&mut fp.pads, copper, notes));
    for e in slots {
        if !slot(&mut fp.pads, e, &frame) {
            drawn.entry("edge").or_default().extend(convert(e, &frame).map(|c| c.drawn).unwrap_or_default());
        }
    }
    kept.extend(paste_windows(&mut fp.pads, &unpasted, windows, notes));
    for (layer, shapes) in drawn {
        for d in join(shapes) {
            let mut g = FootprintGraphic::new(layer, d.shape);
            g.width = (d.width > 0.0 && !near(d.width, g.line_width())).then_some(d.width);
            fp.graphics.push(g);
        }
    }
    for (key, list) in [(EAGLE, kept), (DRAWINGS, simpler)] {
        if !list.is_empty() {
            fp.foreign.insert(key.to_string(), list.into_iter().map(line).collect());
        }
    }
    fp
}

trait Fit {
    fn fit_if_polygon(&mut self);
}

impl Fit for Pad {
    fn fit_if_polygon(&mut self) {
        if self.shape == PadShape::Polygon {
            self.fit_polygons();
            (self.w, self.h) = (r6(self.w), r6(self.h));
        }
    }
}

/// A regular octagon with a flat side on top.
pub(crate) fn octagon(d: f64) -> Vec<[f64; 2]> {
    let (a, b) = (r6(d / 2.0), r6(d / 2.0 * (std::f64::consts::PI / 8.0).tan()));
    vec![[-b, -a], [b, -a], [a, -b], [a, b], [b, a], [-b, a], [-a, b], [-a, -b]]
}

/// The outlines of something drawn on copper, its line width included.
fn copper_shapes(e: &Element, frame: &Frame) -> Vec<Vec<[f64; 2]>> {
    let width = e.n("width").max(0.0);
    let thick = |a: [f64; 2], b: [f64; 2]| clip::grown(&[a, b], width / 2.0).into_iter().map(|p| clip::to_mm(p).map(r6)).collect::<Vec<_>>();
    match e.name.as_str() {
        "wire" if width > 0.0 => crate::shape::along(frame.at(e, "x1", "y1"), frame.at(e, "x2", "y2"), curve_of(e)).windows(2).take(MAX_COPPER).map(|w| thick(w[0], w[1])).collect(),
        "rectangle" => vec![rectangle(e, frame)],
        "polygon" if e.get("pour") != "cutout" => {
            let pts = corners(e, frame);
            if pts.len() < 3 { Vec::new() } else { vec![widened(&pts, width / 2.0)] }
        }
        "circle" if width == 0.0 && e.n("radius") > 0.0 => {
            let c = frame.at(e, "x", "y");
            vec![clip::grown(&[c], e.n("radius")).into_iter().map(|p| clip::to_mm(p).map(r6)).collect()]
        }
        _ => Vec::new(),
    }
}

/// The copper of a pad with a simple shape as an outline about its middle.
fn outline_of(pad: &Pad) -> Vec<Vec<[f64; 2]>> {
    let at_origin = Pad { x: 0.0, y: 0.0, ..pad.clone() };
    if pad.shape == PadShape::Polygon {
        let (s, c) = pad.rot.to_radians().sin_cos();
        return pad.polygons.iter().map(|p| p.iter().map(|q| [r6(q[0] * c - q[1] * s), r6(q[0] * s + q[1] * c)]).collect()).collect();
    }
    pad_shapes(&at_origin)
        .into_iter()
        .map(|s| if s.r > 0.0 { clip::grown(&s.pts, s.r).into_iter().map(|p| clip::to_mm(p).map(r6)).collect() } else { s.pts.into_iter().map(|p| p.map(r6)).collect() })
        .collect()
}

/// Copper drawn on a pad, or on copper that is on the pad, becomes part of it. Returns the rest.
fn merge_copper<'a>(pads: &mut [Pad], copper: Vec<(&'a Element, BoardSide, Vec<[f64; 2]>)>, notes: &mut Notes) -> Vec<&'a Element> {
    let mut left = copper;
    let mut added: BTreeMap<usize, Vec<Vec<[f64; 2]>>> = BTreeMap::new();
    let mut elements: BTreeMap<usize, Vec<&Element>> = BTreeMap::new();
    loop {
        let before = left.len();
        let mut rest = Vec::new();
        for (e, side, poly) in left {
            let touched = pads.iter().enumerate().position(|(i, pad)| {
                let here = pad.kind == PadKind::Through || pad.kind == PadKind::Smd && pad.side == side;
                here && (pad_shapes(pad).iter().any(|s| overlaps_polygon(s, &poly))
                    || added.get(&i).is_some_and(|list| list.iter().any(|a| electura_core::geom::convex_pieces(a).into_iter().any(|pts| overlaps_polygon(&electura_core::board::Shape { pts, r: 0.0 }, &poly)))))
            });
            match touched {
                Some(i) => {
                    let on = elements.entry(i).or_default();
                    if !on.iter().any(|o| std::ptr::eq(*o, e)) {
                        on.push(e);
                    }
                    let list = added.entry(i).or_default();
                    if !list.contains(&poly) {
                        list.push(poly);
                    }
                }
                None => rest.push((e, side, poly)),
            }
        }
        left = rest;
        if left.len() == before || left.is_empty() {
            break;
        }
    }
    for (i, list) in added {
        let pad = &mut pads[i];
        if pad.kind == PadKind::Through && whole_shape(pad, &elements[&i]) {
            continue;
        }
        let mut polygons: Vec<Vec<[f64; 2]>> = list.into_iter().map(|p| p.into_iter().map(|q| [r6(q[0] - pad.x), r6(q[1] - pad.y)]).collect()).collect();
        // The pad itself, unless what is drawn covers it.
        let within = |own: &Vec<[f64; 2]>| polygons.iter().any(|p| own.iter().all(|q| point_in_polygon([q[0] * 0.9999, q[1] * 0.9999], p)));
        let own: Vec<_> = outline_of(pad).into_iter().filter(|o| !within(o)).collect();
        polygons.splice(0..0, own);
        (pad.shape, pad.rot, pad.radius, pad.polygons) = (PadShape::Polygon, 0.0, None, polygons);
        pad.fit_if_polygon();
        notes.simpler.add("pads with copper drawn on them (one shape, with one opening in the solder mask)");
    }
    let mut seen = HashSet::new();
    let rest: Vec<&Element> = left.into_iter().map(|(e, ..)| e).filter(|e| seen.insert(std::ptr::from_ref(*e))).collect();
    rest.iter().for_each(|e| notes.kept.add(kind_of(e)));
    rest
}

/// Eagle has no rectangular or oval pads with a hole, so they are drawn: one line or rectangle on
/// both sides, about the middle of the pad and over all of it. Those are pads of that shape.
fn whole_shape(pad: &mut Pad, drawn: &[&Element]) -> bool {
    let without_layer = |e: &Element| Element { attrs: e.attrs.iter().filter(|(n, _)| n != "layer").cloned().collect(), ..e.clone() };
    let [a, b] = drawn else { return false };
    if a.get("layer") == b.get("layer") || without_layer(a) != without_layer(b) {
        return false;
    }
    let frame = Frame::FOOTPRINT;
    let (p, q) = (frame.at(a, "x1", "y1"), frame.at(a, "x2", "y2"));
    if !near((p[0] + q[0]) / 2.0, pad.x) || !near((p[1] + q[1]) / 2.0, pad.y) || pad.shape != PadShape::Round {
        return false;
    }
    match a.name.as_str() {
        "wire" if curve_of(a) == 0.0 && a.n("width") + 1e-6 >= pad.w => {
            pad.shape = PadShape::Oval;
            (pad.w, pad.h) = (r6((p[0] - q[0]).hypot(p[1] - q[1]) + a.n("width")), r6(a.n("width")));
            pad.rot = norm_deg((q[1] - p[1]).atan2(q[0] - p[0]).to_degrees());
        }
        "rectangle" => {
            let (w, h) = (r6((p[0] - q[0]).abs()), r6((p[1] - q[1]).abs()));
            if w.min(h) + 1e-6 < pad.w {
                return false;
            }
            (pad.shape, pad.w, pad.h, pad.rot) = (PadShape::Rect, w, h, Rot::of(a).clockwise());
        }
        _ => return false,
    }
    true
}

/// A rectangle on the solder mask that is the opening of a pad that has none of its own.
fn opens(pads: &mut [Pad], masked: &[usize], side: BoardSide, rect: &[[f64; 2]]) -> bool {
    let b = electura_core::geom::points_box(rect);
    for i in masked {
        let pad = &mut pads[*i];
        let e = pad.extent();
        let margins = [e[0] - b[0], e[1] - b[1], b[2] - e[2], b[3] - e[3]];
        if (pad.kind == PadKind::Through || pad.side == side) && margins.iter().all(|m| near(*m, margins[0]) && *m > -pad.w.min(pad.h) / 2.0) {
            pad.mask_margin = Some(r6(margins[0]));
            return true;
        }
    }
    false
}

fn through_middle(pad: &Pad, e: &Element, frame: &Frame) -> bool {
    let (a, b) = (frame.at(e, "x1", "y1"), frame.at(e, "x2", "y2"));
    pad.kind != PadKind::Smd && near(pad.x, (a[0] + b[0]) / 2.0) && near(pad.y, (a[1] + b[1]) / 2.0)
}

/// A line milled through a pad or a hole, along one of its sides and about its middle: a slot.
fn slot(pads: &mut [Pad], e: &Element, frame: &Frame) -> bool {
    let (a, b, width) = (frame.at(e, "x1", "y1"), frame.at(e, "x2", "y2"), e.n("width"));
    let len = (a[0] - b[0]).hypot(a[1] - b[1]);
    let Some(pad) = pads.iter_mut().find(|p| through_middle(p, e, frame)) else { return false };
    if pad.kind == PadKind::Npth && curve_of(e) == 0.0 && near(width, pad.w) && len > 1e-3 {
        (pad.shape, pad.w, pad.slot) = (PadShape::Oval, r6(len + width), Some(r6(len + width)));
        pad.rot = norm_deg((b[1] - a[1]).atan2(b[0] - a[0]).to_degrees()) % 180.0;
        return true;
    }
    if curve_of(e) != 0.0 || width <= 0.0 || width + 1e-6 < pad.drill.unwrap_or(0.0) || len < 1e-3 {
        return false;
    }
    let angle = ((b[1] - a[1]).atan2(b[0] - a[0]).to_degrees() - pad.rot).rem_euclid(180.0);
    let along = angle.min(180.0 - angle) < 0.1;
    if !along && (angle - 90.0).abs() > 0.1 || pad.w.max(pad.h) <= pad.w.min(pad.h) + 1e-6 || along != (pad.w > pad.h) {
        return false;
    }
    (pad.drill, pad.slot) = (Some(r6(width)), Some(r6(len + width)));
    true
}

/// Rectangles of paste on pads that have none of their own. Returns those that are on no pad.
fn paste_windows<'a>(pads: &mut [Pad], unpasted: &[usize], windows: Vec<(&'a Element, BoardSide, Vec<[f64; 2]>)>, notes: &mut Notes) -> Vec<&'a Element> {
    let mut on: BTreeMap<usize, Vec<[f64; 4]>> = BTreeMap::new();
    let mut rest = Vec::new();
    for (e, side, rect) in windows {
        let b = electura_core::geom::points_box(&rect);
        let mid = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let holds = |p: &Pad| p.side == side && p.kind == PadKind::Smd && { let e = p.extent(); mid[0] >= e[0] && mid[0] <= e[2] && mid[1] >= e[1] && mid[1] <= e[3] };
        match unpasted.iter().find(|i| holds(&pads[**i])) {
            Some(i) => on.entry(*i).or_default().push(b),
            None => {
                notes.kept.add(kind_of(e));
                rest.push(e);
            }
        }
    }
    for (i, boxes) in on {
        let pad = &mut pads[i];
        let count = |axis: usize| boxes.iter().map(|b| ((b[axis] + b[axis + 2]) * 500.0).round() as i64).collect::<BTreeSet<_>>().len() as u32;
        let (mut cols, mut rows) = (count(0), count(1));
        let area: f64 = boxes.iter().map(|b| (b[2] - b[0]) * (b[3] - b[1])).sum();
        let coverage = r6((area / (pad.w * pad.h)).clamp(0.0, 1.0));
        if (pad.rot / 90.0).round() as i64 % 2 != 0 {
            std::mem::swap(&mut cols, &mut rows);
        }
        let even = (cols * rows) as usize == boxes.len();
        let paste = Paste { coverage, cols: if even { cols } else { 1 }, rows: if even { rows } else { 1 } };
        pad.paste = Some(paste);
        let mut wanted: Vec<[f64; 2]> = pad.paste_windows().iter().map(|w| [w[2], w[3]]).collect();
        wanted.dedup();
        let size = |b: &[f64; 4]| [b[2] - b[0], b[3] - b[1]];
        if !even || pad.rot % 90.0 != 0.0 || boxes.iter().any(|b| (size(b)[0].max(size(b)[1]) - wanted[0][0].max(wanted[0][1])).abs() > 0.02) {
            notes.simpler.add("pads with solder paste of a shape of its own (as much paste, evenly spread)");
        }
    }
    rest
}

/// The footprints of a design. Those of the board come first: what it has is what is made.
#[derive(Debug, Default)]
pub(crate) struct Packages {
    pub names: LibraryNames,
    pub drc: Drc,
    pub footprints: BTreeMap<String, Footprint>,
}

impl Packages {
    /// The id of a package's footprint, which is added when it is new.
    pub fn add(&mut self, lib: &Element, package: &Element, notes: &mut Notes) -> String {
        let name = clean(package.get("name"), "package");
        // The same library may have an address in one file and none in the other.
        let known = self.names.known(lib.get("name"), lib.get("urn")).map(|l| format!("eagle:{l}:{name}")).filter(|id| self.footprints.contains_key(id));
        let id = known.unwrap_or_else(|| format!("eagle:{}:{name}", self.names.get(lib.get("name"), lib.get("urn"))));
        if !self.footprints.contains_key(&id) {
            self.footprints.insert(id.clone(), footprint(package, id.clone(), &self.drc, notes));
        }
        id
    }
}

// ---------------------------------------------------------------------------------------------
// Symbols
// ---------------------------------------------------------------------------------------------

/// A device: what a part in a schematic is.
#[derive(Clone, Debug)]
pub(crate) struct Device<'a> {
    pub set: &'a Element,
    pub device: Option<&'a Element>,
    /// The gates with their symbols, in order: the units.
    pub gates: Vec<(&'a str, &'a Element)>,
    /// Gate and pin → pads.
    pads: HashMap<(&'a str, &'a str), Vec<&'a str>>,
}

/// What a symbol is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Role {
    /// A component.
    Part,
    /// A supply symbol that names a net of the whole design.
    Supply,
    /// A supply symbol within a module, where it names a net of the module.
    LocalSupply,
    /// Nothing but a drawing.
    Drawing,
}

impl<'a> Device<'a> {
    pub fn find(libs: &Libraries<'a>, lib: &'a Element, set: &'a str, device: &'a str) -> Option<Device<'a>> {
        let set = libs.item(lib, "deviceset", set)?;
        let device = set.items("devices", "device").find(|d| d.get("name") == device);
        let gates = set.items("gates", "gate").filter_map(|g| Some((g.get("name"), libs.item(lib, "symbol", g.get("symbol"))?))).collect();
        let mut pads: HashMap<(&str, &str), Vec<&str>> = HashMap::new();
        for c in device.into_iter().flat_map(|d| d.items("connects", "connect")) {
            pads.entry((c.get("gate"), c.get("pin"))).or_default().extend(c.get("pad").split_whitespace());
        }
        Some(Device { set, device, gates, pads })
    }

    pub fn package(&self) -> Option<&'a str> {
        self.device.and_then(|d| d.attr("package")).filter(|p| !p.is_empty())
    }

    fn pins(&self) -> impl Iterator<Item = (&'a str, &'a Element)> + '_ {
        self.gates.iter().flat_map(|(gate, symbol)| symbol.all("pin").map(move |p| (*gate, p)))
    }

    pub fn unit(&self, gate: &str) -> Option<usize> {
        self.gates.iter().position(|(g, _)| *g == gate)
    }

    /// What the device is, by its pins and its package.
    pub fn role(&self, in_module: bool) -> Role {
        let mut pins = self.pins().peekable();
        if self.package().is_some() || pins.peek().is_some() && !self.pins().all(|(_, p)| p.get("direction") == "sup") {
            return Role::Part;
        }
        match self.pins().count() {
            0 => Role::Drawing,
            1 if !in_module => Role::Supply,
            _ => Role::LocalSupply,
        }
    }

    /// The numbers of a pin: the pads it is on, or a name of its own when it is on none.
    pub fn numbers(&self, gate: &str, pin: &str) -> Vec<String> {
        if let Some(pads) = self.pads.get(&(gate, pin)).filter(|p| !p.is_empty()) {
            let mut seen = BTreeSet::new();
            return pads.iter().filter(|p| seen.insert(**p)).map(|p| p.to_string()).collect();
        }
        let suffix = pin.rsplit_once('@').map(|(_, n)| n).filter(|n| !n.is_empty());
        let same = |name: &str| self.pins().filter(|(_, p)| p.get("name").rsplit_once('@').map_or(p.get("name"), |(_, n)| n) == name).count();
        let name = match suffix {
            Some(n) if self.package().is_none() && same(n) == 1 => n,
            _ => pin,
        };
        let taken = self.pads.values().flatten().any(|p| *p == name) || self.pins().filter(|(_, p)| p.get("name") == pin).count() > 1;
        vec![if taken { format!("{gate}.{name}") } else { name.to_string() }]
    }

    pub fn symbol(&self, id: String, footprint: Option<&str>, role: Role, notes: &mut Notes) -> Symbol {
        let device_name = self.device.map(|d| d.get("name")).unwrap_or("");
        let prefix = self.set.get("prefix").trim();
        let mut sym = Symbol {
            id,
            name: shown_name(self.set.get("name"), device_name, ""),
            prefix: match role {
                Role::Supply => "#PWR".to_string(),
                Role::LocalSupply | Role::Drawing => "#".to_string(),
                Role::Part => if prefix.is_empty() { "U$".to_string() } else { prefix.to_string() },
            },
            description: self.set.child("description").map(|d| plain_text(&d.text)).unwrap_or_default(),
            units: self.gates.len().max(1) as u32,
            power: role == Role::Supply,
            ..Default::default()
        };
        if let Some(fp) = footprint {
            sym.props.insert("footprint".into(), fp.into());
        }
        let shows = |what: &[&str]| self.pins().any(|(_, p)| what.contains(&if p.get("visible").is_empty() { "both" } else { p.get("visible") }));
        sym.hide_pin_names = role != Role::Part || !shows(&["both", "pin"]);
        sym.hide_pin_numbers = role != Role::Part || self.package().is_none() || !shows(&["both", "pad"]);
        let several = self.gates.len() > 1;
        for (i, (gate, symbol)) in self.gates.iter().enumerate() {
            let unit = if several { i as u32 + 1 } else { 0 };
            let mut drawn = Vec::new();
            for e in &symbol.children {
                match e.name.as_str() {
                    "pin" => self.add_pins(&mut sym, gate, e, unit),
                    "description" => {}
                    _ if is_placeholder(e) => {}
                    // 98 holds guide lines, which Eagle does not print.
                    _ if e.get("layer") == "98" => {}
                    _ => {
                        if let Some(c) = convert(e, &Frame::SYMBOL) {
                            if let Some(how) = c.simpler.filter(|h| *h != "texts of several lines") {
                                notes.simpler.add(how);
                            }
                            drawn.extend(c.drawn);
                        } else {
                            notes.lost.add("things drawn in symbols");
                        }
                    }
                }
            }
            for d in join(drawn) {
                sym.graphics.push(in_unit(d.shape, unit, role == Role::Part));
            }
        }
        sym
    }

    fn add_pins(&self, sym: &mut Symbol, gate: &str, e: &Element, unit: u32) {
        let rot = Rot::of(e);
        let p = Frame::SYMBOL.at(e, "x", "y");
        let dir = match rot.direction() {
            0 => PinDir::Right,
            90 => PinDir::Down,
            180 => PinDir::Left,
            _ => PinDir::Up,
        };
        let length = match e.get("length") {
            "point" => 0.0,
            "short" => units(2.54),
            "middle" => units(5.08),
            _ => units(7.62),
        };
        let kind = match e.get("direction") {
            "nc" => PinType::Nc,
            "in" => PinType::Input,
            "out" => PinType::Output,
            "oc" => PinType::OpenCollector,
            "pwr" | "sup" => PinType::PowerIn,
            "pas" => PinType::Passive,
            "hiz" => PinType::TriState,
            _ => PinType::Bidirectional,
        };
        let numbers = self.numbers(gate, e.get("name"));
        let name = e.get("name").rsplit_once('@').map_or(e.get("name"), |(n, _)| if n.is_empty() { e.get("name") } else { n });
        let name = if numbers.len() == 1 && numbers[0] == name { "" } else { name };
        let function = e.get("function");
        for (i, number) in numbers.into_iter().enumerate() {
            sym.pins.push(Pin {
                number,
                name: name.to_string(),
                x: p[0],
                y: p[1],
                length,
                dir,
                // A hidden supply pin would join the net of its name.
                kind: if i > 0 && kind == PinType::PowerIn { PinType::Passive } else { kind },
                unit,
                hidden: i > 0,
                inverted: function.contains("dot"),
                clock: function.contains("clk"),
            });
        }
    }
}

/// A shape as a part of a unit; the outline of a component gets the colour of a body.
fn in_unit(shape: Graphic, unit: u32, body: bool) -> Graphic {
    match shape {
        Graphic::Line { pts, closed, fill, .. } => Graphic::Line { pts, closed, fill, unit },
        Graphic::Rect { x, y, w, h, fill, .. } => Graphic::Rect { x, y, w, h, fill: if body && fill == Fill::None { Fill::Body } else { fill }, unit },
        Graphic::Circle { cx, cy, r, fill, .. } => Graphic::Circle { cx, cy, r, fill, unit },
        Graphic::Arc { cx, cy, r, a1, a2, .. } => Graphic::Arc { cx, cy, r, a1, a2, unit },
        Graphic::Text { x, y, text, size, anchor, .. } => Graphic::Text { x, y, text, size, anchor, unit },
    }
}

/// The name of a device as Eagle puts it together: `?` stands for the device, `*` for the
/// technology, and what has no place in the name goes at its end.
pub(crate) fn shown_name(set: &str, device: &str, technology: &str) -> String {
    let mut out = set.to_string();
    out = if out.contains('*') { out.replacen('*', technology, 1) } else if out.contains('?') { out } else { format!("{out}{device}{technology}") };
    if out.contains('?') {
        out = out.replacen('?', device, 1);
        if !set.contains('*') {
            out.push_str(technology);
        }
    } else if set.contains('*') {
        out.push_str(device);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;

    fn package(inside: &str) -> (Footprint, Vec<String>) {
        let mut notes = Notes::default();
        let fp = footprint(&parse(&format!("<package name=\"P\">{inside}</package>")).unwrap(), "eagle:l:P".into(), &Drc::default(), &mut notes);
        (fp, notes.done())
    }

    #[test]
    fn pads_of_all_shapes() {
        let (fp, _) = package(
            r#"<pad name="1" x="0" y="1" drill="1" diameter="2" shape="square"/><pad name="2" x="0" y="2" drill="0.8"/><pad name="3" x="0" y="3" drill="1" diameter="2" shape="long" rot="R90"/>
            <pad name="4" x="0" y="4" drill="1" diameter="2" shape="octagon"/><pad name="5" x="0" y="5" drill="1" diameter="2" shape="offset"/>
            <smd name="6" x="-1" y="0" dx="2" dy="1" layer="1" roundness="50" rot="R45" cream="no"/><smd name="7" x="0" y="0" dx="1" dy="1" layer="16" roundness="100" stop="no"/><hole x="5" y="5" drill="3"/>"#,
        );
        let p = |n: &str| fp.pads.iter().find(|p| p.number == n).unwrap();
        assert_eq!((p("1").shape, p("1").y, p("1").w), (PadShape::Rect, -1.0, 2.0));
        assert_eq!((p("2").shape, p("2").w), (PadShape::Round, 1.308));
        assert_eq!((p("3").shape, p("3").w, p("3").h, p("3").rot), (PadShape::Oval, 4.0, 2.0, 270.0));
        assert_eq!((p("4").shape, p("4").w, p("4").h, p("4").polygons[0].len()), (PadShape::Polygon, 2.0, 2.0, 8));
        assert_eq!((p("5").shape, p("5").w, p("5").h), (PadShape::Polygon, 4.0, 2.0));
        assert_eq!((p("6").shape, p("6").radius, p("6").rot, p("6").paste), (PadShape::RoundRect, Some(0.25), 315.0, Some(Paste::NONE)));
        assert_eq!((p("7").shape, p("7").side, p("7").mask_margin), (PadShape::Round, BoardSide::Bottom, Some(-0.5)));
        assert_eq!((p("").kind, p("").drill), (PadKind::Npth, Some(3.0)));
    }

    #[test]
    fn copper_on_a_pad_is_the_pad() {
        let (fp, notes) = package(
            r#"<smd name="1" x="0" y="0" dx="1" dy="1" layer="1"/><rectangle x1="0" y1="-0.5" x2="3" y2="0.5" layer="1"/><rectangle x1="2.5" y1="-2" x2="3" y2="2" layer="1"/>
            <rectangle x1="5" y1="5" x2="6" y2="6" layer="1"/><smd name="2" x="0" y="0" dx="1" dy="1" layer="16"/>"#,
        );
        assert_eq!((fp.pads[0].shape, fp.pads[0].polygons.len(), fp.pads[0].w, fp.pads[0].h), (PadShape::Polygon, 3, 3.5, 4.0));
        assert_eq!(fp.pads[1].shape, PadShape::Rect);
        assert_eq!(fp.foreign[EAGLE].len(), 1);
        assert!(notes.iter().any(|n| n.contains("1 drawings on copper")), "{notes:?}");
    }

    #[test]
    fn slots_openings_and_paste() {
        let (fp, notes) = package(
            r#"<pad name="1" x="1" y="1" drill="0.8" diameter="2" shape="long"/><wire x1="0.4" y1="1" x2="1.6" y2="1" width="1" layer="46"/>
            <smd name="2" x="5" y="0" dx="4" dy="2" layer="1" stop="no" cream="no"/><rectangle x1="2.9" y1="-1.1" x2="7.1" y2="1.1" layer="29"/>
            <rectangle x1="3.2" y1="-0.8" x2="4.8" y2="0.8" layer="31"/><rectangle x1="5.2" y1="-0.8" x2="6.8" y2="0.8" layer="31"/>"#,
        );
        assert_eq!((fp.pads[0].drill, fp.pads[0].slot), (Some(1.0), Some(2.2)));
        assert_eq!((fp.pads[1].mask_margin, fp.pads[1].paste), (Some(0.1), Some(Paste { coverage: 0.64, cols: 2, rows: 1 })));
        assert!(notes.is_empty() && fp.graphics.is_empty() && fp.foreign.is_empty(), "{notes:?} {fp:?}");
    }

    #[test]
    fn drawn_pads_with_a_hole_have_their_shape() {
        let (fp, notes) = package(
            r#"<pad name="1" x="0" y="0" drill="1" diameter="1.6"/><wire x1="0" y1="-1" x2="0" y2="1" width="1.6" layer="1"/><wire x1="0" y1="-1" x2="0" y2="1" width="1.6" layer="16"/><wire x1="0" y1="-0.5" x2="0" y2="0.5" width="1" layer="46"/>
            <pad name="2" x="5" y="0" drill="1" diameter="1.6"/><rectangle x1="3" y1="-1" x2="7" y2="1" layer="1" rot="R30"/><rectangle x1="3" y1="-1" x2="7" y2="1" layer="16" rot="R30"/>
            <hole x="9" y="0" drill="1"/><wire x1="8" y1="0" x2="10" y2="0" width="1" layer="46"/>"#,
        );
        let p = &fp.pads;
        assert_eq!((p[0].shape, p[0].w, p[0].h, p[0].rot, p[0].slot), (PadShape::Oval, 3.6, 1.6, 270.0, Some(2.0)));
        assert_eq!((p[1].shape, p[1].w, p[1].h, p[1].rot), (PadShape::Rect, 4.0, 2.0, 330.0));
        assert_eq!((p[2].shape, p[2].w, p[2].h, p[2].slot, p[2].drill), (PadShape::Oval, 3.0, 1.0, Some(3.0), Some(1.0)));
        assert!(notes.is_empty() && fp.graphics.is_empty(), "{notes:?} {:?}", fp.graphics);
    }

    #[test]
    fn a_name_is_put_together_as_eagle_does() {
        assert_eq!(shown_name("LM317", "DT", "-ADJ"), "LM317DT-ADJ");
        assert_eq!(shown_name("74*00", "D", "HC"), "74HC00D");
        assert_eq!(shown_name("74*00?", "D", "HC"), "74HC00D");
        assert_eq!(shown_name("X?Y", "D", "HC"), "XDYHC");
    }

    #[test]
    fn a_device_becomes_a_symbol_with_units() {
        let lib = parse(
            r#"<library name="l"><symbols>
            <symbol name="A"><pin name="IN" x="-7.62" y="2.54" length="short" direction="in"/><pin name="GND@1" x="0" y="-5.08" direction="pwr" rot="R90" function="dot"/>
              <wire x1="-5" y1="5" x2="5" y2="5" width="0.2" layer="94"/><wire x1="5" y1="5" x2="5" y2="-5" width="0.2" layer="94"/>
              <wire x1="5" y1="-5" x2="-5" y2="-5" width="0.2" layer="94"/><wire x1="-5" y1="-5" x2="-5" y2="5" width="0.2" layer="94"/><text x="0" y="0" size="1.27" layer="95">&gt;NAME</text></symbol>
            <symbol name="B"><pin name="1" x="0" y="0"/></symbol><symbol name="S"><pin name="GND" x="0" y="0" direction="sup"/></symbol></symbols>
            <devicesets><deviceset name="D" prefix="IC"><gates><gate name="G1" symbol="A" x="0" y="0"/><gate name="G2" symbol="B" x="0" y="0"/></gates>
              <devices><device name="X" package="P"><connects><connect gate="G1" pin="IN" pad="1"/><connect gate="G1" pin="GND@1" pad="2 3"/></connects></device><device name="Y"/></devices></deviceset>
            <deviceset name="GND"><gates><gate name="1" symbol="S" x="0" y="0"/></gates><devices><device name=""/></devices></deviceset></devicesets></library>"#,
        )
        .unwrap();
        let libs = Libraries::read(std::iter::once(&lib));
        let d = Device::find(&libs, &lib, "D", "X").unwrap();
        let s = d.symbol("i".into(), Some("eagle:l:P"), d.role(false), &mut Notes::default());
        assert_eq!((s.name.as_str(), s.prefix.as_str(), s.units, s.props["footprint"].as_str()), ("DX", "IC", 2, "eagle:l:P"));
        let pins: Vec<_> = s.pins.iter().map(|p| (p.number.as_str(), p.name.as_str(), p.unit, p.hidden, p.kind)).collect();
        // Pad 1 is taken, so the pin called 1 of the other gate needs a number of its own.
        assert_eq!(pins, [("1", "IN", 1, false, PinType::Input), ("2", "GND", 1, false, PinType::PowerIn), ("3", "GND", 1, true, PinType::Passive), ("G2.1", "1", 2, false, PinType::Bidirectional)]);
        assert_eq!((s.pins[0].x, s.pins[0].y, s.pins[0].length, s.pins[0].dir), (-30.0, -10.0, 10.0, PinDir::Right));
        assert_eq!((s.pins[1].dir, s.pins[1].inverted), (PinDir::Up, true));
        assert!(matches!(s.graphics[..], [Graphic::Rect { fill: Fill::Body, unit: 1, .. }]), "{:?}", s.graphics);
        let y = Device::find(&libs, &lib, "D", "Y").unwrap();
        assert_eq!((y.role(false), y.numbers("G1", "GND@1"), y.numbers("G2", "1")), (Role::Part, vec!["GND@1".to_string()], vec!["1".to_string()]));
        let gnd = Device::find(&libs, &lib, "GND", "").unwrap();
        assert_eq!((gnd.role(false), gnd.role(true)), (Role::Supply, Role::LocalSupply));
    }
}

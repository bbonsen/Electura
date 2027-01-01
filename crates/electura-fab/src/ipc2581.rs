//! Writes a board as IPC-2581, revision C: one XML file with the layer stack, the copper and the other
//! layers, holes, outline, nets, components and the parts list. [`read`] reads such files again.
//!
//! What lies on the layers comes from [`crate::plot`], as it does for Gerber, so both show the same.
//! Millimetres with six decimals, y up, zero at the lower left corner of the board. The text of the
//! standard is not free, so the order of elements follows public examples and what KiCad writes.

pub mod read;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use electura_core::board::{component_pads, footprint_box};
use electura_core::bom::{bom, footprint_name, BomRow};
use electura_core::geom::{point_in_polygon, signed_area2};
use electura_core::netlist::Netlist;
use electura_core::pour::Area;
use electura_core::shape::{close_loops, points_of, Piece};
use electura_core::xml::{to_text, Element};
use electura_core::{Board, BoardComponent, BoardSide, Footprint, PadKind, Project};

use crate::gerber::{nm, num, Header};
use crate::place;
use crate::plot::{stamp, Blob, Draw, Hole, LayerKind, Object, Plot, Side, Stamp, Use};

type P = [f64; 2];

fn el(name: &str) -> Element {
    Element::new(name)
}

fn at(name: &str, p: P) -> Element {
    el(name).with("x", num(p[0])).with("y", num(p[1]))
}

/// A point of a stamp or footprint, y up.
fn up(p: P) -> P {
    [p[0], -p[1]]
}

// ---------------------------------------------------------------------------------------------
// Names

/// Names of one kind as the file can carry them: a colon has a meaning of its own there, and no two
/// things have the same name.
#[derive(Default)]
struct Names {
    given: HashMap<String, String>,
    taken: HashSet<String>,
}

impl Names {
    /// The name of the thing known here as `key`, as close to `wish` as it can be.
    fn get(&mut self, key: &str, wish: &str) -> String {
        if let Some(name) = self.given.get(key) {
            return name.clone();
        }
        let clean: String = wish.trim().chars().map(|c| if c == ':' { '_' } else { c }).filter(|c| !c.is_control()).collect();
        let clean = if clean.is_empty() { "unnamed".into() } else { clean };
        let mut name = clean.clone();
        let mut n = 2;
        while !self.taken.insert(name.clone()) {
            name = format!("{clean}_{n}");
            n += 1;
        }
        self.given.insert(key.into(), name.clone());
        name
    }
}

// ---------------------------------------------------------------------------------------------
// Lines and outlines

enum Step {
    Line(P),
    Arc { to: P, centre: P, clockwise: bool },
}

/// A line or outline from `start` along `steps`. What is shorter than the unit of the file is left out:
/// as an arc it would be read as a full circle.
fn line(name: &str, start: P, steps: impl IntoIterator<Item = Step>) -> Element {
    let same = |a: P, b: P| a.map(nm) == b.map(nm);
    let mut from = start;
    let mut out = vec![at("PolyBegin", start)];
    for step in steps {
        let (Step::Line(to) | Step::Arc { to, .. }) = step;
        if same(from, to) {
            continue;
        }
        out.push(match step {
            Step::Line(to) => at("PolyStepSegment", to),
            Step::Arc { to, centre, clockwise } => {
                at("PolyStepCurve", to).with("centerX", num(centre[0])).with("centerY", num(centre[1])).with("clockwise", clockwise.to_string())
            }
        });
        from = to;
    }
    el(name).inside(out)
}

/// An outline with corners only.
fn polygon(name: &str, pts: &[P]) -> Element {
    line(name, pts[0], pts[1..].iter().chain(&pts[..1]).map(|p| Step::Line(*p)))
}

/// Lines and arcs of the board, in the coordinates of the file.
fn along(name: &str, path: &[Piece], header: &Header) -> Element {
    let steps = path.iter().map(|p| match p {
        Piece::Line(l) => Step::Line(header.at(l[1])),
        Piece::Arc(a) => Step::Arc { to: header.at(a.to), centre: header.at(a.centre), clockwise: a.angle > 0.0 },
    });
    line(name, path.first().map_or([0.0; 2], |p| header.at(p.from())), steps)
}

fn pen(width: f64) -> Element {
    el("LineDesc").with("lineWidth", num(width)).with("lineEnd", "ROUND")
}

fn area(a: &Area, header: &Header) -> Element {
    let ring = |name: &str, pts: &[P]| polygon(name, &pts.iter().map(|p| header.at(*p)).collect::<Vec<_>>());
    el("Contour").inside(std::iter::once(ring("Polygon", &a.outline)).chain(a.holes.iter().filter(|h| h.len() >= 3).map(|h| ring("Cutout", h))))
}

// ---------------------------------------------------------------------------------------------
// Shapes of pads

/// A shape from one of the two lists at the start of the file, and how far it is turned where it is
/// used, in degrees counter-clockwise.
#[derive(Clone, Debug, PartialEq)]
struct Shaped {
    reference: &'static str,
    id: String,
    turn: f64,
}

impl Shaped {
    fn element(&self) -> Element {
        el(self.reference).with("id", self.id.clone())
    }
}

/// The lists of shapes, each there once.
#[derive(Default)]
struct Shapes {
    standard: Vec<Element>,
    user: Vec<Element>,
    known: HashMap<String, String>,
}

/// An angle in the file, 0 up to `period`.
fn turn(degrees: f64, period: f64) -> f64 {
    let a = (degrees * 1e6).round() / 1e6;
    let a = a.rem_euclid(period);
    if a == 0.0 { 0.0 } else { a }
}

impl Shapes {
    fn add(&mut self, user: bool, shape: Element, turn: f64) -> Shaped {
        let text = to_text(&shape);
        let next = format!("SHAPE_{}", self.known.len() + 1);
        let id = self.known.entry(text).or_insert_with(|| {
            let entry = el(if user { "EntryUser" } else { "EntryStandard" }).with("id", next.clone()).inside([shape]);
            if user { self.user.push(entry) } else { self.standard.push(entry) }
            next
        });
        Shaped { reference: if user { "UserPrimitiveRef" } else { "StandardPrimitiveRef" }, id: id.clone(), turn }
    }

    /// The shape of a stamp; with `fixed` in the way it lies on the board, not to be turned.
    fn stamp(&mut self, s: &Stamp, fixed: bool) -> Shaped {
        let sized = |name: &str, w: f64, h: f64| el(name).with("width", num(w)).with("height", num(h));
        let corner = |x: f64, y: f64, rot: f64| -> P { electura_core::board::rotate(x, y, rot).into() };
        match s {
            Stamp::Round { d } => self.add(false, el("Circle").with("diameter", num(*d)), 0.0),
            Stamp::Rect { w, h, rot } => match turn(-rot, 180.0) {
                t if t == 0.0 || !fixed => self.add(false, sized("RectCenter", *w, *h), t),
                _ => {
                    let (x, y) = (w / 2.0, h / 2.0);
                    self.add(false, outline(&Blob { pts: [[-x, -y], [x, -y], [x, y], [-x, y]].map(|p| corner(p[0], p[1], *rot)).to_vec(), r: 0.0 }), 0.0)
                }
            },
            Stamp::Oval { w, h, rot } => match turn(-rot, 180.0) {
                t if t == 0.0 || !fixed => self.add(false, sized("Oval", *w, *h), t),
                _ => {
                    let half = (w - h).abs() / 2.0;
                    let e = if w >= h { corner(half, 0.0, *rot) } else { corner(0.0, half, *rot) };
                    self.add(false, outline(&Blob { pts: vec![[-e[0], -e[1]], e], r: w.min(*h) / 2.0 }), 0.0)
                }
            },
            Stamp::Free(blobs) => {
                let whole: Vec<&Blob> = blobs.iter().filter(|b| b.r > 0.0 && !b.pts.is_empty() || b.pts.len() >= 3).collect();
                match whole[..] {
                    [blob] => match rounded(blob).filter(|(_, t)| !fixed || *t == 0.0) {
                        Some((shape, t)) => self.add(false, shape, t),
                        None => self.add(false, outline(blob), 0.0),
                    },
                    _ => self.add(true, el("UserSpecial").inside(whole.into_iter().map(outline)), 0.0),
                }
            }
        }
    }
}

/// The corners of a blob, y up and counter-clockwise, none twice.
fn corners(b: &Blob) -> Vec<P> {
    let mut pts: Vec<P> = b.pts.iter().map(|p| up(*p)).collect();
    let near = |a: &P, b: &P| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-7;
    pts.dedup_by(|a, b| near(a, b));
    while pts.len() > 1 && near(&pts[0], &pts[pts.len() - 1]) {
        pts.pop();
    }
    if signed_area2(&pts) < 0.0 {
        pts.reverse();
    }
    pts
}

/// A blob around the middle as a circle, an oval or a rectangle with round corners, when it is one.
fn rounded(b: &Blob) -> Option<(Element, f64)> {
    let pts = corners(b);
    let n = pts.len() as f64;
    let middle = pts.iter().fold([0.0, 0.0], |m, p| [m[0] + p[0] / n, m[1] + p[1] / n]);
    if b.r <= 0.0 || middle[0].hypot(middle[1]) > 1e-6 {
        return None;
    }
    let side = |i: usize| [pts[(i + 1) % pts.len()][0] - pts[i][0], pts[(i + 1) % pts.len()][1] - pts[i][1]];
    let long = |s: P| s[0].hypot(s[1]);
    let sized = |name: &str, w: f64, h: f64| el(name).with("width", num(w)).with("height", num(h));
    match pts.len() {
        1 => Some((el("Circle").with("diameter", num(2.0 * b.r)), 0.0)),
        2 => Some((sized("Oval", long(side(0)) + 2.0 * b.r, 2.0 * b.r), turn(side(0)[1].atan2(side(0)[0]).to_degrees(), 180.0))),
        4 => {
            let (a, c) = (side(0), side(1));
            let square = (a[0] * c[0] + a[1] * c[1]).abs() < 1e-6 && (a[0] + side(2)[0]).hypot(a[1] + side(2)[1]) < 1e-6;
            square.then(|| {
                let shape = sized("RectRound", long(a) + 2.0 * b.r, long(c) + 2.0 * b.r).with("radius", num(b.r));
                let shape = ["upperRight", "upperLeft", "lowerRight", "lowerLeft"].iter().fold(shape, |s, c| s.with(c, "true"));
                (shape, turn(a[1].atan2(a[0]).to_degrees(), 180.0))
            })
        }
        _ => None,
    }
}

/// The outline of a blob, with an arc around every corner when it is grown.
fn outline(b: &Blob) -> Element {
    let pts = corners(b);
    if b.r <= 0.0 {
        return el("Contour").inside([polygon("Polygon", &pts)]);
    }
    if let [c] = pts[..] {
        let [right, left] = [[c[0] + b.r, c[1]], [c[0] - b.r, c[1]]];
        let half = |to| Step::Arc { to, centre: c, clockwise: false };
        return el("Contour").inside([line("Polygon", right, [half(left), half(right)])]);
    }
    // Every side moved outwards, and the way around the corner at its end.
    let moved: Vec<[P; 2]> = (0..pts.len())
        .map(|i| {
            let (a, c) = (pts[i], pts[(i + 1) % pts.len()]);
            let k = b.r / (c[0] - a[0]).hypot(c[1] - a[1]);
            let n = [(c[1] - a[1]) * k, (a[0] - c[0]) * k];
            [[a[0] + n[0], a[1] + n[1]], [c[0] + n[0], c[1] + n[1]]]
        })
        .collect();
    let steps = (0..pts.len()).flat_map(|i| {
        let next = (i + 1) % pts.len();
        [Step::Line(moved[i][1]), Step::Arc { to: moved[next][0], centre: pts[next], clockwise: false }]
    });
    el("Contour").inside([line("Polygon", moved[0][0], steps)])
}

// ---------------------------------------------------------------------------------------------
// Pads and vias through all layers

/// A pad or via: its hole and its shape on every layer. It becomes a pad stack.
#[derive(Default)]
struct Site {
    hole: Option<usize>,
    pin: Option<(String, String)>,
    /// Layer and shape. All of them are turned alike.
    shapes: Vec<(LayerKind, Shaped)>,
    name: String,
}

struct Sites {
    all: Vec<Site>,
    /// By layer and place in its list of objects.
    of: BTreeMap<(LayerKind, usize), usize>,
    /// The site of a hole.
    drilled: HashMap<usize, usize>,
    stacks: Vec<Element>,
}

fn flash(o: &Object) -> Option<(P, &Stamp)> {
    if let Draw::Flash { at, stamp } = &o.draw { Some((*at, stamp)) } else { None }
}

fn sites(plot: &Plot, shapes: &mut Shapes, layer_names: &BTreeMap<LayerKind, String>) -> Sites {
    let mut out = Sites { all: Vec::new(), of: BTreeMap::new(), drilled: HashMap::new(), stacks: Vec::new() };
    let mut by_place: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
    for (i, h) in plot.holes.iter().enumerate().filter(|(_, h)| h.via) {
        by_place.entry(h.at.map(nm)).or_default().push(out.all.len());
        out.drilled.insert(i, out.all.len());
        out.all.push(Site { hole: Some(i), ..Default::default() });
    }
    let mut pad_holes: HashMap<[i64; 2], usize> = plot.holes.iter().enumerate().filter(|(_, h)| !h.via && h.plated).map(|(i, h)| (h.at.map(nm), i)).collect();
    for layer in &plot.layers {
        let LayerKind::Copper(number) = layer.kind else { continue };
        for (i, object) in layer.objects.iter().enumerate() {
            let Some((place, s)) = flash(object) else { continue };
            let shape = shapes.stamp(s, false);
            let here = by_place.entry(place.map(nm)).or_default();
            let found = here.iter().copied().find(|k| {
                let site: &Site = &out.all[*k];
                let free = !site.shapes.iter().any(|(l, _)| *l == layer.kind) && site.shapes.iter().all(|(_, s)| s.turn == shape.turn);
                let through = site.hole.is_none_or(|h| plot.holes[h].from <= number && number <= plot.holes[h].to);
                free && through && site.pin == object.pin && (object.used == Use::ViaPad) == site.hole.is_some_and(|h| plot.holes[h].via)
            });
            let k = found.unwrap_or_else(|| {
                let hole = if object.used == Use::ComponentPad { pad_holes.remove(&place.map(nm)) } else { None };
                if let Some(h) = hole {
                    out.drilled.insert(h, out.all.len());
                }
                here.push(out.all.len());
                out.all.push(Site { hole, pin: object.pin.clone(), ..Default::default() });
                out.all.len() - 1
            });
            out.all[k].shapes.push((layer.kind, shape));
            out.of.insert((layer.kind, i), k);
        }
    }
    // Openings in the mask and paste that lie on a pad belong to it.
    let bottom = plot.layers.iter().filter(|l| matches!(l.kind, LayerKind::Copper(_))).count().max(1) - 1;
    for layer in &plot.layers {
        let (LayerKind::Mask(side) | LayerKind::Paste(side)) = layer.kind else { continue };
        let copper = LayerKind::Copper(if side == Side::Top { 0 } else { bottom });
        for (i, object) in layer.objects.iter().enumerate() {
            let Some((place, s)) = flash(object) else { continue };
            let shape = shapes.stamp(s, false);
            let found = by_place.get(&place.map(nm)).into_iter().flatten().copied().find(|k| {
                let site = &out.all[*k];
                let fits = site.shapes.iter().any(|(l, _)| *l == copper) && site.shapes.iter().all(|(l, s)| *l != layer.kind && s.turn == shape.turn);
                site.pin.is_some() && fits
            });
            if let Some(k) = found {
                out.all[k].shapes.push((layer.kind, shape));
                out.of.insert((layer.kind, i), k);
            }
        }
    }
    let mut known: HashMap<String, String> = HashMap::new();
    for site in &mut out.all {
        let hole = site.hole.map(|h| &plot.holes[h]).filter(|h| h.slot.is_none()).map(|h| {
            let e = el("PadstackHoleDef").with("name", format!("HOLE_{}", num(h.d))).with("diameter", num(h.d)).with("platingStatus", plating(h));
            e.with("plusTol", "0.0").with("minusTol", "0.0").with("x", "0.0").with("y", "0.0")
        });
        let pads = site.shapes.iter().map(|(l, s)| el("PadstackPadDef").with("layerRef", layer_names[l].clone()).with("padUse", "REGULAR").inside([at("Location", [0.0, 0.0]), s.element()]));
        let inside: Vec<Element> = hole.into_iter().chain(pads).collect();
        let text: String = inside.iter().map(to_text).collect();
        let next = format!("PADSTACK_{}", known.len() + 1);
        site.name = known
            .entry(text)
            .or_insert_with(|| {
                out.stacks.push(el("PadStackDef").with("name", next.clone()).inside(inside));
                next
            })
            .clone();
    }
    out
}

fn plating(h: &Hole) -> &'static str {
    match (h.plated, h.via) {
        (_, true) => "VIA",
        (true, _) => "PLATED",
        _ => "NONPLATED",
    }
}

// ---------------------------------------------------------------------------------------------
// Components and the parts list

/// A component that is a part of the product and has a place on the board.
struct Part<'a> {
    comp: &'a BoardComponent,
    fp: &'a Footprint,
    package: String,
    fitted: bool,
}

/// The rows of the parts list with every part on the board, fitted or not.
fn list(netlist: &Netlist, parts: &BTreeMap<&str, Part>) -> Vec<BomRow> {
    let mut all = netlist.clone();
    all.components.retain(|c| parts.contains_key(c.reference.as_str()));
    all.components.iter_mut().for_each(|c| c.dnp = false);
    bom(&all)
}

/// References that are in the parts list but have no place on the board, so that this file cannot
/// have them.
pub fn without_place(project: &Project, netlist: &Netlist) -> Vec<String> {
    let on_board: HashSet<&str> = project.board.iter().flat_map(|b| &b.components).filter(|c| !c.free && project.footprints.contains_key(&c.footprint)).map(|c| c.reference.as_str()).collect();
    netlist.components.iter().filter(|c| !c.dnp && !c.reference.starts_with('#') && !on_board.contains(c.reference.as_str())).map(|c| c.reference.clone()).collect()
}

fn package(name: &str, fp: &Footprint, project: &Project, shapes: &mut Shapes) -> Element {
    let home = BoardComponent { footprint: fp.id.clone(), ..Default::default() };
    let board = project.board.as_ref().expect("the board was there when its layers were laid out");
    let pads: Vec<_> = component_pads(board, &home, fp, &BTreeMap::new()).into_iter().filter(|p| p.kind != PadKind::Npth && !p.number.is_empty()).collect();
    let first = pads.iter().find(|p| p.number == "1" || p.number == "A1").or(pads.first());
    let side = |v: f64| if v > 1e-3 { 1 } else if v < -1e-3 { -1 } else { 0 };
    let lies = match first.map(|p| (side(p.x), side(-p.y))) {
        Some((-1, 1)) => "UPPER_LEFT",
        Some((-1, 0)) => "LEFT",
        Some((-1, _)) => "LOWER_LEFT",
        Some((0, 1)) => "UPPER_CENTER",
        Some((0, -1)) => "LOWER_CENTER",
        Some((1, 1)) => "UPPER_RIGHT",
        Some((1, 0)) => "RIGHT",
        Some((1, _)) => "LOWER_RIGHT",
        Some(_) => "CENTER",
        None => "OTHER",
    };
    let mut inside = Vec::new();
    if let Some([x1, y1, x2, y2]) = footprint_box(fp) {
        inside.push(el("Outline").inside([polygon("Polygon", &[[x1, y1], [x1, y2], [x2, y2], [x2, y1]].map(up)), pen(0.05)]));
    }
    inside.push(at("PickupPoint", up(place::middle(&home, fp))));
    for p in &pads {
        let shape = shapes.stamp(&stamp(p, 0.0), false);
        let pin = el("Pin").with("number", p.number.clone()).with("electricalType", "ELECTRICAL").with("type", if p.kind == PadKind::Smd { "SURFACE" } else { "THRU" });
        inside.push(pin.inside(xform(shape.turn, false).into_iter().chain([at("Location", up([p.x, p.y])), shape.element()])));
    }
    el("Package").with("name", name).with("type", "OTHER").with("pinOne", first.map_or("", |p| &p.number)).with("pinOneOrientation", lies).inside(inside)
}

/// How something is turned, when it is. The angle comes first and the mirror after it, as KiCad has it
/// since version 9.0.8: a part on the bottom is turned counter-clockwise as seen from below.
fn xform(turn: f64, mirror: bool) -> Option<Element> {
    (turn != 0.0 || mirror).then(|| {
        let e = if turn != 0.0 { el("Xform").with("rotation", num(turn)) } else { el("Xform") };
        if mirror { e.with("mirror", "true") } else { e }
    })
}

// ---------------------------------------------------------------------------------------------
// The file

fn layer(name: &str, function: &str, side: &str) -> Element {
    el("Layer").with("name", name).with("layerFunction", function).with("side", side).with("polarity", "POSITIVE")
}

/// Takes the next layer of the stack: name, function, side, thickness and words about it.
type Add<'a> = dyn FnMut(&str, &str, &str, f64, &[&str]) + 'a;

/// The layers from the top of the board to its bottom, what they are made of and how thick they are.
struct Stack {
    names: BTreeMap<LayerKind, String>,
    layers: Vec<Element>,
    specs: Vec<Element>,
    rows: Vec<Element>,
    thickness: f64,
}

fn stack(board: &Board, copper: usize, names: &mut Names) -> Stack {
    let thick = |i: usize| board.stackup.copper.get(i).map_or(0.035, |c| c.thickness_um / 1000.0);
    let gaps = copper.max(2) - 1;
    let conductors: f64 = (0..copper).map(thick).sum();
    let between = ((board.stackup.thickness - conductors) / gaps as f64).max(0.0);
    let mut out = Stack { names: BTreeMap::new(), layers: vec![], specs: vec![], rows: vec![], thickness: conductors + between * gaps as f64 };
    // The names of copper layers are the project's own; the others stay clear of them.
    for i in 0..copper {
        let given = board.stackup.copper.get(i).map_or("", |c| &c.name);
        let wish = if given.trim().is_empty() { format!("COPPER_{}", i + 1) } else { given.to_string() };
        out.names.insert(LayerKind::Copper(i), names.get(&format!("copper {i}"), &wish));
    }
    let mut add = |name: &str, function: &str, side: &str, thickness: f64, texts: &[&str]| {
        out.layers.push(layer(name, function, side));
        let id = format!("{name}_SPEC");
        let row = el("StackupLayer").with("layerOrGroupRef", name).with("thickness", num(thickness)).with("tolPlus", "0.0").with("tolMinus", "0.0");
        out.rows.push(row.with("sequence", out.rows.len().to_string()).inside([el("SpecRef").with("id", id.clone())]));
        let mut spec = el("Spec").with("name", id).inside([el("General").with("type", "MATERIAL").inside(texts.iter().map(|t| el("Property").with("text", *t)))]);
        if function == "CONDUCTOR" {
            spec.children.push(el("Conductor").with("type", "CONDUCTIVITY").inside([el("Property").with("unit", "SIEMENS/M").with("value", "5.8E7")]));
        }
        out.specs.push(spec);
    };
    let coats = |side: Side| {
        let (word, coats) = if side == Side::Top { ("TOP", [0, 1, 2]) } else { ("BOTTOM", [2, 1, 0]) };
        let kinds = [
            (LayerKind::Silk(side), "SILKSCREEN", "SILKSCREEN", "Silkscreen"),
            (LayerKind::Paste(side), "PASTE", "SOLDERPASTE", "Solder paste"),
            (LayerKind::Mask(side), "SOLDERMASK", "SOLDERMASK", "Solder mask"),
        ];
        coats.map(|i| (kinds[i], word))
    };
    let mut known = Vec::new();
    let mut coat = |side: Side, add: &mut Add| {
        for ((kind, wish, function, text), word) in coats(side) {
            let name = names.get(&format!("{wish} {word}"), &format!("{wish}_{word}"));
            add(&name, function, word, 0.0, &[text, "Colour and thickness: not specified"]);
            known.push((kind, name));
        }
    };
    coat(Side::Top, &mut add);
    for i in 0..copper {
        add(&out.names[&LayerKind::Copper(i)], "CONDUCTOR", if i == 0 { "TOP" } else if i + 1 == copper { "BOTTOM" } else { "INTERNAL" }, thick(i), &["COPPER"]);
        if i < gaps && (i + 1 < copper || copper == 1) {
            let texts = ["Board material: not specified", "Thickness: the total divided evenly, as the project states the total only"];
            let function = if i % 2 == 1 || copper <= 2 { "DIELCORE" } else { "DIELPREG" };
            add(&format!("DIELECTRIC_{}", i + 1), function, "INTERNAL", between, &texts[..if copper > 2 { 2 } else { 1 }]);
        }
    }
    coat(Side::Bottom, &mut add);
    out.names.extend(known);
    let edge = names.get("edge", "BOARD_OUTLINE");
    out.layers.push(layer(&edge, "BOARD_OUTLINE", "ALL"));
    out.names.insert(LayerKind::Outline, edge);
    out
}

/// Write the board of a project. `plot` is what is on its layers; `header` names the project and says
/// which corner is zero.
pub fn write(project: &Project, netlist: &Netlist, plot: &Plot, header: &Header) -> Result<String, String> {
    let board = project.board.as_ref().ok_or("The project has no board yet.")?;
    // The format has places for a date that may not stay empty.
    let made = header.date.as_deref().filter(|d| is_moment(d)).ok_or("An IPC-2581 file must say when it was made: give the date and time, such as 2026-12-30T12:00:00+01:00.")?;
    let step = header.project.as_str();
    let copper = plot.layers.iter().filter(|l| matches!(l.kind, LayerKind::Copper(_))).count();

    let mut names = Names::default();
    let Stack { names: layer_names, mut layers, specs, rows: stack, thickness } = stack(board, copper, &mut names);

    // Components: what is bought and placed, not the holes and logos of the board itself.
    let mut packages = Names::default();
    let mut parts: BTreeMap<&str, Part> = BTreeMap::new();
    let mut order: Vec<&str> = Vec::new();
    let mut shapes = Shapes::default();
    let mut package_list = Vec::new();
    for comp in board.components.iter().filter(|c| !c.free) {
        let Some(part) = netlist.components.iter().find(|n| n.reference == comp.reference && !n.reference.starts_with('#')) else { continue };
        let Some(fp) = project.footprints.get(&comp.footprint) else { continue };
        let known = packages.given.contains_key(&comp.footprint);
        let name = packages.get(&comp.footprint, footprint_name(&comp.footprint));
        if !known {
            package_list.push(package(&name, fp, project, &mut shapes));
        }
        if parts.insert(&comp.reference, Part { comp, fp, package: name, fitted: !part.dnp }).is_none() {
            order.push(&comp.reference);
        }
    }

    let sites = sites(plot, &mut shapes, &layer_names);
    let mut nets = Names::default();
    let mut net = |name: &Option<String>| name.as_deref().filter(|n| !n.is_empty()).map(|n| nets.get(n, n));
    let pin_ref = |pin: &Option<(String, String)>| {
        let (reference, number) = pin.as_ref().filter(|(r, n)| parts.contains_key(r.as_str()) && !n.is_empty())?;
        Some(el("PinRef").with("componentRef", reference.clone()).with("pin", number.clone()))
    };

    // What is on the layers.
    let mut features = Vec::new();
    let mut connected: BTreeMap<String, BTreeSet<(String, String)>> = BTreeMap::new();
    let mut hole_nets: HashMap<usize, Option<String>> = HashMap::new();
    for sheet in &plot.layers {
        #[derive(PartialEq)]
        enum Group {
            Pads,
            Vias,
            Lines,
            Alone,
        }
        // Everything of one net and kind in one set, in the order it was drawn.
        let mut sets: Vec<(Element, Vec<Element>, bool)> = Vec::new();
        let mut place: HashMap<(Option<String>, u8), usize> = HashMap::new();
        for (i, object) in sheet.objects.iter().enumerate() {
            let name = net(&object.net);
            let site = sites.of.get(&(sheet.kind, i)).map(|k| &sites.all[*k]);
            let (group, element) = match (&object.draw, site) {
                (Draw::Flash { at: p, .. }, Some(site)) => {
                    let shape = &site.shapes.iter().find(|(l, _)| *l == sheet.kind).expect("the site has a shape on the layer it was found on").1;
                    let pin = pin_ref(&site.pin);
                    if let (Some(name), Some((r, n)), Some(_)) = (&name, &site.pin, &pin) {
                        connected.entry(name.clone()).or_default().insert((r.clone(), n.clone()));
                    }
                    if let (Some(h), LayerKind::Copper(_)) = (site.hole, sheet.kind) {
                        hole_nets.insert(h, name.clone());
                    }
                    let pad = el("Pad").with("padstackDefRef", site.name.clone()).inside(xform(shape.turn, false).into_iter().chain([at("Location", header.at(*p)), shape.element()]).chain(pin));
                    (if object.used == Use::ViaPad { Group::Vias } else { Group::Pads }, pad)
                }
                (Draw::Flash { at: p, stamp }, None) => (Group::Alone, el("Features").inside([at("Location", header.at(*p)), shapes.stamp(stamp, true).element()])),
                (Draw::Line { pts, width }, _) => {
                    let pts: Vec<P> = pts.iter().map(|p| header.at(*p)).collect();
                    let (a, b) = (pts[0], pts[pts.len() - 1]);
                    let element = if pts.len() > 2 {
                        line("Polyline", a, pts[1..].iter().map(|p| Step::Line(*p)))
                    } else {
                        el("Line").with("startX", num(a[0])).with("startY", num(a[1])).with("endX", num(b[0])).with("endY", num(b[1]))
                    };
                    (Group::Lines, element.inside([pen(*width)]))
                }
                (Draw::Path { path, width }, _) => (Group::Lines, along("Polyline", path, header).inside([pen(*width)])),
                (Draw::Area(a), _) if a.outline.len() >= 3 => (Group::Lines, area(a, header)),
                (Draw::Area(_), _) => continue,
            };
            let lines = group == Group::Lines;
            let set = name.iter().fold(el("Set"), |s, n| s.with("net", n.clone()));
            let set = if group == Group::Vias { set.with("padUsage", "VIA") } else { set };
            if group == Group::Alone {
                sets.push((set, vec![element], false));
                continue;
            }
            let at = *place.entry((name, group as u8)).or_insert_with(|| {
                sets.push((set, Vec::new(), lines));
                sets.len() - 1
            });
            sets[at].1.push(element);
        }
        if sets.is_empty() {
            continue;
        }
        let sets = sets.into_iter().map(|(set, inside, lines)| if lines { set.inside([el("Features").inside([el("UserSpecial").inside(inside)])]) } else { set.inside(inside) });
        features.push(el("LayerFeature").with("layerRef", layer_names[&sheet.kind].clone()).inside(sets));
    }

    // Holes: one layer for every pair of copper layers they join, and slots apart, as they are milled.
    let mut drilled: BTreeMap<(usize, usize, bool), Vec<usize>> = BTreeMap::new();
    for (i, h) in plot.holes.iter().enumerate() {
        drilled.entry((h.from, h.to, h.slot.is_some())).or_default().push(i);
    }
    for ((from, to, slots), holes) in drilled {
        let wish = format!("{}_{}_{}", if slots { "SLOTS" } else { "HOLES" }, from + 1, to + 1);
        let name = names.get(&wish, &wish);
        let span = el("Span").with("fromLayer", layer_names[&LayerKind::Copper(from)].clone()).with("toLayer", layer_names[&LayerKind::Copper(to)].clone());
        layers.push(layer(&name, if slots { "ROUT" } else { "DRILL" }, "ALL").inside([span]));
        let sets = holes.into_iter().enumerate().map(|(n, i)| {
            let h = &plot.holes[i];
            let set = match sites.drilled.get(&i).filter(|_| !slots) {
                Some(k) => el("Set").with("geometry", sites.all[*k].name.clone()),
                None => el("Set"),
            };
            let set = hole_nets.get(&i).cloned().flatten().iter().fold(set, |s, n| s.with("net", n.clone()));
            let about = |e: Element, name: &str| e.with("name", format!("{name}{}", n + 1));
            set.inside([match h.slot {
                None => {
                    let [x, y] = header.at(h.at);
                    about(el("Hole"), "HOLE_").with("diameter", num(h.d)).with("platingStatus", plating(h)).with("plusTol", "0.0").with("minusTol", "0.0").with("x", num(x)).with("y", num(y))
                }
                Some([a, b]) => {
                    let (a, b) = (up(a), up(b));
                    let angle = turn((b[1] - a[1]).atan2(b[0] - a[0]).to_degrees(), 180.0);
                    let length = (b[0] - a[0]).hypot(b[1] - a[1]) + h.d;
                    about(el("SlotCavity"), "SLOT_").with("platingStatus", plating(h)).with("plusTol", "0.0").with("minusTol", "0.0").inside(
                        [at("Location", header.at(h.at))].into_iter().chain(xform(angle, false)).chain([el("Oval").with("width", num(length)).with("height", num(h.d))]),
                    )
                }
            }])
        });
        features.push(el("LayerFeature").with("layerRef", name).inside(sets));
    }

    // The edge: the largest closed line, and what is cut out of it, by the board or by a footprint.
    let runs = plot.layers.iter().filter(|l| l.kind == LayerKind::Outline).flat_map(|l| &l.objects).filter_map(|o| match &o.draw {
        Draw::Path { path, .. } => Some(path.clone()),
        Draw::Line { pts, .. } => Some(Piece::lines(pts, false)),
        _ => None,
    });
    let mut loops: Vec<(Vec<P>, Vec<Piece>)> = close_loops(runs.collect()).0.into_iter().map(|l| (points_of(&l), l)).collect();
    loops.sort_by(|a, b| signed_area2(&b.0).abs().total_cmp(&signed_area2(&a.0).abs()));
    let profile = loops.split_first().map(|(edge, rest)| {
        let inside = rest.iter().filter(|l| l.0.iter().all(|p| point_in_polygon(*p, &edge.0)));
        el("Profile").inside(std::iter::once(along("Polygon", &edge.1, header)).chain(inside.map(|l| along("Cutout", &l.1, header))))
    });

    // The parts list, and where the parts go.
    let mut numbers = Names::default();
    let mut makers = Names::default();
    let (mut items, mut vendors, mut enterprises) = (Vec::new(), Vec::new(), vec![el("Enterprise").with("id", "UNKNOWN").with("code", "NONE")]);
    let mut number_of: HashMap<&str, String> = HashMap::new();
    let rows = list(netlist, &parts);
    for (n, row) in rows.iter().enumerate() {
        let wish = if row.mpn.trim().is_empty() { format!("{} {}", row.value, footprint_name(&row.footprint)) } else { row.mpn.clone() };
        let number = numbers.get(&n.to_string(), &wish);
        let here: Vec<&Part> = row.refs.iter().map(|r| &parts[r.as_str()]).collect();
        let missing: Vec<&str> = row.refs.iter().zip(&here).filter(|(_, p)| !p.fitted).map(|(r, _)| r.as_str()).collect();
        let pins: BTreeSet<&str> = here[0].fp.pads.iter().filter(|p| p.kind != PadKind::Npth && !p.number.is_empty()).map(|p| p.number.as_str()).collect();
        let item = el("BomItem").with("OEMDesignNumberRef", number.clone()).with("quantity", (row.refs.len() - missing.len()).to_string()).with("pinCount", pins.len().to_string()).with("category", "ELECTRICAL");
        let item = if row.description.is_empty() { item } else { item.with("description", row.description.clone()) };
        let refs = row.refs.iter().zip(&here).map(|(r, p)| {
            number_of.insert(p.comp.reference.as_str(), number.clone());
            el("RefDes").with("name", r.clone()).with("packageRef", p.package.clone()).with("populate", p.fitted.to_string()).with("layerRef", layer_names[&side_of(p.comp, copper)].clone())
        });
        let not_fitted = missing.join(", ");
        let facts = [
            ("Value", &row.value),
            ("Manufacturer", &row.manufacturer),
            ("MPN", &row.mpn),
            ("LCSC", &row.lcsc),
            ("Mouser", &row.mouser),
            ("Digi-Key", &row.digikey),
            ("Not fitted", &not_fitted),
        ];
        let facts = facts.into_iter().filter(|(_, v)| !v.is_empty());
        let facts = facts.map(|(k, v)| el("Textual").with("definitionSource", "ELECTURA").with("textualCharacteristicName", k).with("textualCharacteristicValue", v.clone()));
        items.push(item.inside(refs.chain([el("Characteristics").with("category", "ELECTRICAL").inside(facts)]).collect::<Vec<_>>()));

        let sources = [(row.manufacturer.as_str(), &row.mpn), ("LCSC", &row.lcsc), ("Mouser", &row.mouser), ("Digi-Key", &row.digikey)];
        let sources = sources.into_iter().filter(|(_, n)| !n.trim().is_empty()).map(|(maker, n)| {
            let id = if maker.trim().is_empty() {
                "UNKNOWN".to_string()
            } else {
                let known = makers.given.len();
                let id = makers.get(maker, &format!("VENDOR_{}", known + 1));
                if makers.given.len() > known {
                    enterprises.push(el("Enterprise").with("id", id.clone()).with("name", maker).with("code", "NONE"));
                }
                id
            };
            el("AvlVmpn").with("qualified", "false").with("chosen", "false").inside([el("AvlMpn").with("name", n.clone()), el("AvlVendor").with("enterpriseRef", id)])
        });
        vendors.push(el("AvlItem").with("OEMDesignNumber", number).inside(sources.collect::<Vec<_>>()));
    }
    let components = order.iter().map(|r| {
        let Part { comp, fp, package, .. } = &parts[r];
        let bottom = comp.side == BoardSide::Bottom;
        // Turned clockwise on screen; seen from below that is the other way round.
        let angle = turn(if bottom { comp.rot } else { -comp.rot }, 360.0);
        let mount = if place::mounting(fp) == "Thru-hole" { "THMT" } else { "SMT" };
        let e = el("Component").with("refDes", *r).with("packageRef", package.clone()).with("part", number_of.get(r).cloned().unwrap_or_default());
        e.with("layerRef", layer_names[&side_of(comp, copper)].clone()).with("mountType", mount).inside(xform(angle, bottom).into_iter().chain([at("Location", header.at([comp.x, comp.y]))]))
    });
    let components: Vec<Element> = components.collect();
    let logical = connected.into_iter().map(|(net, pins)| el("LogicalNet").with("name", net).inside(pins.into_iter().map(|(r, p)| el("PinRef").with("componentRef", r).with("pin", p))));

    // All of it in order.
    let units = |name: &str| el(name).with("units", "MILLIMETER");
    let (bom_name, avl_name) = (format!("{step}_BOM"), "VENDORS");
    // A bare board has no parts list: an empty one is not allowed.
    let bare = items.is_empty();
    let content = el("Content").with("roleRef", "OWNER").inside(
        [el("FunctionMode").with("mode", if bare { "FABRICATION" } else { "ASSEMBLY" }), el("StepRef").with("name", step)]
            .into_iter()
            .chain(layers.iter().map(|l| el("LayerRef").with("name", l.get("name"))))
            .chain([el("BomRef").with("name", bom_name.clone()), el("AvlRef").with("name", avl_name)].into_iter().filter(|_| !bare))
            .chain([units("DictionaryStandard").inside(shapes.standard), units("DictionaryUser").inside(shapes.user)]),
    );
    let date = |e: Element, name: &str| e.with(name, made);
    let logistic = el("LogisticHeader").inside(
        [el("Role").with("id", "OWNER").with("roleFunction", "SENDER")].into_iter().chain(enterprises).chain([el("Person").with("name", "UNKNOWN").with("enterpriseRef", "UNKNOWN").with("roleRef", "OWNER")]),
    );
    let software = el("SoftwarePackage").with("name", "Electura").with("revision", env!("CARGO_PKG_VERSION")).with("vendor", "Electura").inside([el("Certification").with("certificationStatus", "SELFTEST")]);
    let history = date(date(el("HistoryRecord").with("number", "1"), "origination").with("software", "Electura"), "lastChange")
        .inside([el("FileRevision").with("fileRevisionId", "1").with("comment", "").with("label", "").inside([software])]);
    let total = num(thickness);
    let group = el("StackupGroup").with("name", "STACKUP_GROUP").with("thickness", total.clone()).with("tolPlus", "0.0").with("tolMinus", "0.0").inside(stack);
    let stackup = el("Stackup").with("name", "STACKUP").with("overallThickness", total).with("tolPlus", "0.0").with("tolMinus", "0.0").with("whereMeasured", "METAL").with("stackupStatus", "PROPOSED").inside([group]);
    let body = el("Step").with("name", step).with("type", "BOARD").inside(
        sites.stacks.into_iter().chain([at("Datum", [0.0, 0.0])]).chain(profile).chain(package_list).chain(components).chain(logical).chain(features),
    );
    let root = el("IPC-2581")
        .with("revision", "C")
        .with("xmlns", "http://webstds.ipc.org/2581")
        .with("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance")
        .with("xsi:schemaLocation", "http://webstds.ipc.org/2581 http://webstds.ipc.org/2581/IPC-2581C.xsd")
        .inside([
            Some(content),
            Some(logistic),
            Some(history),
            (!bare).then(|| el("Bom").with("name", bom_name).inside([el("BomHeader").with("revision", "1").with("assembly", step).inside([el("StepRef").with("name", step)])].into_iter().chain(items))),
            Some(el("Ecad").with("name", "DESIGN").inside([units("CadHeader").inside(specs), el("CadData").inside(layers.into_iter().chain([stackup, body]))])),
            (!bare).then(|| el("Avl").with("name", avl_name).inside([date(el("AvlHeader").with("title", "Parts").with("source", "Electura").with("author", "UNKNOWN"), "datetime").with("version", "1")].into_iter().chain(vendors))),
        ].into_iter().flatten());
    Ok(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{}", to_text(&root)))
}

/// Whether a text starts with a date and a time to the second.
fn is_moment(text: &str) -> bool {
    let shape = "0000-00-00T00:00:00";
    text.len() >= shape.len() && text.bytes().zip(shape.bytes()).all(|(c, s)| if s == b'0' { c.is_ascii_digit() } else { c == s })
}

fn side_of(comp: &BoardComponent, copper: usize) -> LayerKind {
    LayerKind::Copper(if comp.side == BoardSide::Bottom { copper.max(1) - 1 } else { 0 })
}

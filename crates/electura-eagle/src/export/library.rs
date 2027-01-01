//! Symbols and footprints → libraries of an Eagle file.
//!
//! Eagle wants the package of a device in the same library as its symbol, so a footprint goes into
//! the library of each symbol that uses it.

use crate::board::kept;
use crate::library::{clean, is_placeholder, octagon, DRAWINGS, EAGLE};
use crate::notes::Notes;
use crate::shape::{convert, elements, mm, norm_deg, number, r6, widened, Drawn, Frame, Rot};
use crate::xml::Element;
use electura_core::board::footprint_box;
use electura_core::geom::{point_in_polygon, point_segment_distance, points_box};
use electura_core::{BoardSide, Footprint, Graphic, Pad, PadKind, PadShape, Pin, PinDir, PinType, Symbol};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The pen of areas on copper in packages. Half of it is outside, so they are drawn smaller.
const PEN: f64 = 0.01;
/// Line width in symbols: Electura has none of its own.
const LINE: f64 = 1.0;

/// A name without spaces, which Eagle does not have in names.
pub(super) fn tidy(name: &str, instead: &str) -> String {
    let out: String = name.trim().chars().map(|c| if c.is_whitespace() || c.is_control() { '_' } else { c }).collect();
    if out.is_empty() { instead.to_string() } else { out }
}

/// `eagle:lib:NAME` → library and name; what is from elsewhere gets a library that says so.
fn split(id: &str) -> (String, String) {
    let id = id.strip_prefix("eagle:").unwrap_or(id);
    let (lib, name) = id.rsplit_once(':').unwrap_or(("electura", id));
    // The names of libraries may have spaces.
    (clean(lib, "electura"), tidy(&name.replace(['*', '?'], "_"), "part"))
}

#[derive(Debug, Default)]
struct Library {
    packages: BTreeMap<String, Element>,
    symbols: BTreeMap<String, Element>,
    sets: BTreeMap<String, Set>,
}

#[derive(Debug, Default)]
struct Set {
    prefix: String,
    description: String,
    gates: Vec<Element>,
    devices: Vec<Element>,
}

/// Where a part finds its device.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Placed {
    pub library: String,
    pub set: String,
    pub device: String,
    /// Unit and pin number → the name of the pin; the pins of a unit that Eagle has as one have
    /// one name.
    pub pins: HashMap<(u32, String), String>,
}

/// The libraries of a file, filled as parts need them.
#[derive(Debug, Default)]
pub(super) struct Libraries {
    list: BTreeMap<String, Library>,
    /// Symbol and value of supply symbols → library and set.
    sets: HashMap<(String, String), (String, String)>,
    /// Library and footprint → package.
    packages: HashMap<(String, String), String>,
    /// Library, set and footprint → device.
    devices: HashMap<(String, String, String), String>,
    pins: HashMap<String, HashMap<(u32, String), String>>,
}

/// The name of a gate.
pub(super) fn gate(unit: u32) -> String {
    format!("G${}", unit.max(1))
}

impl Libraries {
    /// The package of a footprint in a library.
    pub fn package(&mut self, library: &str, fp: &Footprint, notes: &mut Notes) -> String {
        let key = (library.to_string(), fp.id.clone());
        if let Some(name) = self.packages.get(&key) {
            return name.clone();
        }
        let list = &mut self.list.entry(library.to_string()).or_default().packages;
        let name = free(&split(&fp.id).1, |n| list.contains_key(n));
        list.insert(name.clone(), package(fp, &name, notes));
        self.packages.insert(key, name.clone());
        name
    }

    /// Take over a package from the libraries of the schematic.
    pub fn adopt(&mut self, from: &Libraries, library: &str, package: &str) {
        let mine = &mut self.list.entry(library.to_string()).or_default().packages;
        if !mine.contains_key(package) {
            let e = from.list.get(library).and_then(|l| l.packages.get(package));
            mine.extend(e.map(|e| (package.to_string(), e.clone())));
        }
    }

    /// The library a footprint is in when no symbol says otherwise.
    pub fn library_of(fp: &Footprint) -> String {
        split(&fp.id).0
    }

    /// The device of a symbol with a footprint. `supply` is the net a supply symbol stands for.
    pub fn device(&mut self, id: &str, symbol: &Symbol, footprint: Option<&Footprint>, supply: Option<&str>, notes: &mut Notes) -> Placed {
        let key = (id.to_string(), supply.unwrap_or("").to_string());
        let (library, set) = match self.sets.get(&key) {
            Some(known) => known.clone(),
            None => {
                let (library, name) = split(id.trim_end_matches("~module"));
                // A supply symbol of Eagle is named after its pin, and so after its net.
                let name = match supply {
                    Some(net) if tidy(net, "") != name && symbol.pins.first().is_none_or(|p| p.name != net && p.number != net) => tidy(&net.replace(['*', '?'], "_"), &name),
                    _ => name,
                };
                let lib = self.list.entry(library.clone()).or_default();
                let name = free(&name, |n| lib.sets.contains_key(n));
                let (set, pins) = add_set(lib, &name, symbol, supply, notes);
                lib.sets.insert(name.clone(), set);
                self.pins.insert(format!("{library}:{name}"), pins);
                self.sets.insert(key, (library.clone(), name.clone()));
                (library, name)
            }
        };
        let pins = self.pins[&format!("{library}:{set}")].clone();
        let package = footprint.map(|fp| self.package(&library, fp, notes));
        let device_key = (library.clone(), set.clone(), package.clone().unwrap_or_default());
        if let Some(device) = self.devices.get(&device_key) {
            return Placed { library, set, device: device.clone(), pins };
        }
        let list = &mut self.list.entry(library.clone()).or_default().sets.entry(set.clone()).or_default().devices;
        let usual = footprint.is_none_or(|fp| symbol.props.get("footprint").is_none_or(|own| *own == fp.id));
        let wanted = if usual || list.is_empty() && footprint.is_none() { String::new() } else { format!("-{}", package.as_deref().unwrap_or("NONE")) };
        let device = if list.iter().any(|d| d.get("name") == wanted) { free(&format!("-{}", package.as_deref().unwrap_or("NONE")), |n| list.iter().any(|d| d.get("name") == n)) } else { wanted };
        let mut e = Element::new("device").with("name", device.as_str()).with_opt("package", package.as_deref());
        if let Some(fp) = footprint {
            let names = pad_names(fp);
            let mut connects: BTreeMap<(u32, &str), Vec<String>> = BTreeMap::new();
            let mut order: Vec<(u32, &str)> = Vec::new();
            let mut open = 0;
            for p in &symbol.pins {
                let unit = p.unit.max(1);
                let Some(name) = pins.get(&(unit, p.number.clone())) else { continue };
                let pads: Vec<String> = names.iter().zip(&fp.pads).filter(|(_, pad)| pad.number == p.number && pad.kind != PadKind::Npth).map(|(n, _)| n.clone()).collect();
                open += usize::from(pads.is_empty());
                let list = connects.entry((unit, name)).or_insert_with(|| {
                    order.push((unit, name));
                    Vec::new()
                });
                list.extend(pads.into_iter().filter(|p| !p.is_empty()));
            }
            notes.simpler.many("pins that have no pad in their footprint", open);
            let list = order.into_iter().filter_map(|k| Some((k, connects.remove(&k)?))).filter(|(_, pads)| !pads.is_empty());
            let list: Vec<Element> = list.map(|((unit, pin), pads)| Element::new("connect").with("gate", gate(unit)).with("pin", pin).with("pad", pads.join(" "))).collect();
            if !list.is_empty() {
                e.children.push(Element::new("connects").inside(list));
            }
        }
        e.children.push(Element::new("technologies").inside([Element::new("technology").with("name", "")]));
        list.push(e);
        self.devices.insert(device_key, device.clone());
        Placed { library, set, device, pins }
    }

    /// The names of the pins of a symbol that a part has already.
    pub fn names(&self, id: &str, supply: Option<&str>) -> HashMap<(u32, String), String> {
        let set = self.sets.get(&(id.to_string(), supply.unwrap_or("").to_string()));
        set.and_then(|(library, set)| self.pins.get(&format!("{library}:{set}"))).cloned().unwrap_or_default()
    }

    /// `<libraries>` with everything, or with the packages only.
    pub fn element(&self, packages_only: bool) -> Element {
        let list = self.list.iter().filter(|(_, l)| !packages_only || !l.packages.is_empty());
        Element::new("libraries").inside(list.map(|(name, l)| content(Element::new("library").with("name", name.as_str()), l, packages_only)))
    }

    /// Everything as one library, for a file of its own.
    pub fn single(self) -> Element {
        let mut all = Library::default();
        for l in self.list.into_values() {
            all.packages.extend(l.packages);
            all.symbols.extend(l.symbols);
            all.sets.extend(l.sets);
        }
        content(Element::new("library"), &all, false)
    }
}

fn content(e: Element, l: &Library, packages_only: bool) -> Element {
    let e = e.inside([Element::new("packages").inside(l.packages.values().cloned())]);
    if packages_only {
        return e;
    }
    let sets = l.sets.iter().map(|(name, s)| {
        Element::new("deviceset").with("name", name.as_str()).with("prefix", s.prefix.as_str()).with("uservalue", "yes").inside([
            Element { text: s.description.clone(), ..Element::new("description") },
            Element::new("gates").inside(s.gates.iter().cloned()),
            Element::new("devices").inside(s.devices.iter().cloned()),
        ])
    });
    e.inside([Element::new("symbols").inside(l.symbols.values().cloned()), Element::new("devicesets").inside(sets)])
}

/// `wanted`, or the first of `wanted-2`, … that is not taken.
pub(super) fn free(wanted: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(wanted) {
        return wanted.to_string();
    }
    (2..).map(|n| format!("{wanted}-{n}")).find(|n| !taken(n)).expect("numbers do not end")
}

// ---------------------------------------------------------------------------------------------
// Symbols
// ---------------------------------------------------------------------------------------------

/// The lengths Eagle has, in schematic units.
const LENGTHS: [(f64, &str); 4] = [(30.0, "long"), (20.0, "middle"), (10.0, "short"), (0.0, "point")];

fn add_set(lib: &mut Library, name: &str, symbol: &Symbol, supply: Option<&str>, notes: &mut Notes) -> (Set, HashMap<(u32, String), String>) {
    let mut set = Set { prefix: tidy(symbol.prefix.trim_start_matches('#'), ""), description: symbol.description.clone(), ..Default::default() };
    let mut pins = HashMap::new();
    let units = symbol.units.clamp(1, 1000);
    if units > 1 && symbol.pins.iter().any(|p| p.unit == 0) {
        notes.simpler.add("symbols with pins that all their units share (they are in the first unit)");
    }
    for unit in 1..=units {
        let of_symbol = if units > 1 { format!("{name}-{unit}") } else { name.to_string() };
        let of_symbol = free(&of_symbol, |n| lib.symbols.contains_key(n));
        let mut e = Element::new("symbol").with("name", of_symbol.as_str());
        let mut box_: Vec<[f64; 2]> = Vec::new();
        for g in symbol.graphics.iter().filter(|g| g.unit() == 0 || g.unit() == unit) {
            e.children.extend(elements(g, LINE, 94, false, true));
            box_.extend(extent(g));
        }
        let mine: Vec<&Pin> = symbol.pins.iter().filter(|p| p.unit == unit || p.unit == 0 && unit == 1).collect();
        for (p, name) in name_pins(&mine, supply) {
            let fresh = !e.children.iter().any(|c| c.name == "pin" && c.get("name") == name);
            pins.insert((unit, p.number.clone()), name.clone());
            if fresh {
                e.children.extend(pin_elements(p, &name, symbol, supply.is_some(), notes));
                box_.push([p.x, p.y]);
            }
        }
        let b = if box_.is_empty() { [0.0; 4] } else { points_box(&box_) };
        let text = |t: &str, y: f64, layer: &str| Element { text: t.to_string(), ..Element::new("text").with("x", number(mm(b[0]))).with("y", number(mm(-y))).with("size", "1.778").with("layer", layer) };
        if !symbol.prefix.starts_with('#') {
            e.children.push(text(">NAME", b[1] - 3.0, "95"));
        }
        if !symbol.prefix.starts_with('#') || supply.is_some() {
            e.children.push(text(">VALUE", b[3] + 10.0, "96"));
        }
        lib.symbols.insert(of_symbol.clone(), e);
        // Next to each other in the device set, as Eagle wants them.
        set.gates.push(Element::new("gate").with("name", gate(unit)).with("symbol", of_symbol).with("x", number(f64::from(unit - 1) * 50.8)).with("y", "0"));
    }
    (set, pins)
}

fn extent(g: &Graphic) -> Vec<[f64; 2]> {
    match g {
        Graphic::Line { pts, .. } => pts.clone(),
        Graphic::Rect { x, y, w, h, .. } => vec![[*x, *y], [x + w, y + h]],
        Graphic::Circle { cx, cy, r, .. } | Graphic::Arc { cx, cy, r, .. } => vec![[cx - r, cy - r], [cx + r, cy + r]],
        Graphic::Text { x, y, .. } => vec![[*x, *y]],
    }
}

/// Names for the pins of a unit: Eagle tells them apart by name. Pins at the same place that the
/// drawing shows as one are one pin.
fn name_pins<'a>(pins: &[&'a Pin], supply: Option<&str>) -> Vec<(&'a Pin, String)> {
    let mut out: Vec<(&Pin, String)> = Vec::new();
    let mut used: BTreeSet<String> = BTreeSet::new();
    let count = |name: &str| pins.iter().filter(|p| p.name == name && !p.hidden).count();
    // The visible ones first, so that a hidden one finds the pin it is under.
    let (shown, hidden): (Vec<&Pin>, Vec<&Pin>) = pins.iter().partition(|p| !p.hidden);
    for p in shown.into_iter().chain(hidden) {
        let same_place = |o: &Pin| (o.x - p.x).abs() < 0.02 && (o.y - p.y).abs() < 0.02;
        if let Some(name) = out.iter().find(|(o, _)| p.hidden && same_place(o)).map(|(_, n)| n.clone()) {
            out.push((p, name));
            continue;
        }
        let own = supply.unwrap_or(&p.name);
        let wanted = if own.trim().is_empty() { tidy(&p.number, "P") } else if supply.is_none() && count(own) > 1 { format!("{}@{}", tidy(own, "P"), tidy(&p.number, "")) } else { tidy(own, "P") };
        let name = if used.contains(&wanted) { free(&format!("{wanted}@{}", tidy(&p.number, "")), |n| used.contains(n)) } else { wanted };
        used.insert(name.clone());
        out.push((p, name));
    }
    out
}

fn pin_elements(p: &Pin, name: &str, symbol: &Symbol, supply: bool, notes: &mut Notes) -> Vec<Element> {
    let (length, word) = LENGTHS.into_iter().find(|(l, _)| *l <= p.length + 0.01).unwrap_or((0.0, "point"));
    let rot = match p.dir {
        PinDir::Right => "R0",
        PinDir::Up => "R90",
        PinDir::Left => "R180",
        PinDir::Down => "R270",
    };
    let visible = match (p.hidden, symbol.hide_pin_names, symbol.hide_pin_numbers) {
        (true, ..) | (_, true, true) => "off",
        (_, true, false) => "pad",
        (_, false, true) => "pin",
        _ => "both",
    };
    let direction = match p.kind {
        _ if supply => "sup",
        PinType::Input => "in",
        PinType::Output => "out",
        PinType::PowerOut => {
            notes.simpler.add("pins that supply power (as outputs)");
            "out"
        }
        PinType::TriState => "hiz",
        PinType::Passive => "pas",
        PinType::PowerIn => "pwr",
        PinType::OpenCollector | PinType::OpenEmitter => "oc",
        PinType::Nc => "nc",
        PinType::Bidirectional | PinType::Unspecified => "io",
    };
    let function = match (p.inverted, p.clock) {
        (true, true) => Some("dotclk"),
        (true, false) => Some("dot"),
        (false, true) => Some("clk"),
        _ => None,
    };
    let e = Element::new("pin").with("name", name).with("x", number(mm(p.x))).with("y", number(mm(-p.y))).with("visible", visible).with("length", word).with("direction", direction);
    let mut out = vec![e.with_opt("function", function).with_opt("rot", (rot != "R0").then_some(rot))];
    if p.length > length + 0.01 && !p.hidden {
        // What Eagle's length lacks is drawn.
        let (dx, dy) = match p.dir {
            PinDir::Right => (1.0, 0.0),
            PinDir::Left => (-1.0, 0.0),
            PinDir::Up => (0.0, -1.0),
            PinDir::Down => (0.0, 1.0),
        };
        let at = |l: f64| [p.x + dx * l, p.y + dy * l];
        out.extend(elements(&Graphic::Line { pts: vec![at(length), at(p.length)], closed: false, fill: Default::default(), unit: 0 }, LINE, 94, false, true));
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Packages
// ---------------------------------------------------------------------------------------------

/// Names for the pads: Eagle wants each once. Empty for holes, which have none.
pub(super) fn pad_names(fp: &Footprint) -> Vec<String> {
    let mut used: BTreeSet<String> = BTreeSet::new();
    fp.pads
        .iter()
        .map(|p| {
            if p.kind == PadKind::Npth {
                return String::new();
            }
            let own = tidy(&p.number, "P$1");
            let name = if used.contains(&own) { (2..).map(|n| format!("{own}@{n}")).find(|n| !used.contains(n)).expect("numbers do not end") } else { own };
            used.insert(name.clone());
            name
        })
        .collect()
}

/// Put the elements back that Eagle had for shapes that are still as they were shown. What is
/// left has to be drawn anew.
pub(super) fn restore(kept: Vec<Element>, shapes: &mut Vec<Drawn>, layer: impl Fn(&Element) -> bool) -> Vec<Element> {
    let mut out = Vec::new();
    for e in kept.into_iter().filter(layer) {
        let Some(c) = convert(&e, &Frame::FOOTPRINT) else { continue };
        let found: Vec<usize> = c.drawn.iter().filter_map(|d| shapes.iter().position(|s| s.shape == d.shape)).collect();
        if !found.is_empty() && found.len() == c.drawn.len() {
            let mut i = 0;
            shapes.retain(|_| {
                i += 1;
                !found.contains(&(i - 1))
            });
            out.push(e);
        }
    }
    out
}

fn package(fp: &Footprint, name: &str, notes: &mut Notes) -> Element {
    let mut e = Element::new("package").with("name", name);
    if !fp.description.is_empty() {
        e.children.push(Element { text: fp.description.clone(), ..Element::new("description") });
    }
    let mut numbers = BTreeSet::new();
    if fp.pads.iter().any(|p| p.kind != PadKind::Npth && !numbers.insert(p.number.as_str())) {
        notes.simpler.add("footprints with several pads of the same number (Eagle gives each a name: 1, 1@2)");
    }
    for (pad, name) in fp.pads.iter().zip(pad_names(fp)) {
        e.children.extend(pad_elements(pad, &name));
    }
    let own = kept(fp.foreign.get(EAGLE));
    let simple = kept(fp.foreign.get(DRAWINGS));
    for (layer, number) in [("silk", 21), ("fab", 51), ("courtyard", 39), ("edge", 20)] {
        let mut shapes: Vec<Drawn> = fp.graphics.iter().filter(|g| g.layer == layer).map(|g| Drawn { width: g.line_width(), shape: g.shape.clone() }).collect();
        e.children.extend(restore(simple.clone(), &mut shapes, |e| e.get("layer") == number.to_string()));
        e.children.extend(shapes.iter().flat_map(|d| elements(&d.shape, d.width, number, false, false)));
    }
    notes.lost.many("drawings of footprints on layers Eagle has not", fp.graphics.iter().filter(|g| !matches!(g.layer.as_str(), "silk" | "fab" | "courtyard" | "edge")).count());
    if !own.iter().any(is_placeholder) {
        // Where the name and the value stand: above and below.
        let b = footprint_box(fp).unwrap_or([0.0; 4]);
        for (text, y, layer) in [(">NAME", b[1] - 0.5, "25"), (">VALUE", b[3] + 1.5, "27")] {
            e.children.push(Element { text: text.into(), ..Element::new("text").with("x", number(b[0])).with("y", number(-y)).with("size", "1").with("layer", layer) });
        }
    }
    e.children.extend(own);
    e
}

/// The largest circle about the middle of a pad that is on its copper.
fn room(polygons: &[Vec<[f64; 2]>]) -> f64 {
    let around = |p: &Vec<[f64; 2]>| (0..p.len()).map(|i| point_segment_distance([0.0, 0.0], p[i], p[(i + 1) % p.len()])).fold(f64::INFINITY, f64::min);
    polygons.iter().filter(|p| p.len() > 2 && point_in_polygon([0.0, 0.0], p)).map(around).fold(0.0, f64::max)
}

/// The polygons of a pad, or what a rounded rectangle is, on the layers `layers`.
fn copper(pad: &Pad, polygons: &[Vec<[f64; 2]>], layers: &[u32]) -> Vec<Element> {
    let (s, c) = pad.rot.to_radians().sin_cos();
    let mut out = Vec::new();
    for p in polygons.iter().filter(|p| p.len() > 2) {
        let placed: Vec<[f64; 2]> = p.iter().map(|q| [pad.x + q[0] * c - q[1] * s, pad.y + q[0] * s + q[1] * c]).collect();
        let smaller = widened(&placed, -PEN / 2.0);
        for layer in layers {
            out.extend(elements(&Graphic::Line { pts: smaller.clone(), closed: true, fill: electura_core::Fill::Solid, unit: 0 }, PEN, *layer, false, false));
        }
    }
    out
}

/// A rectangle about the middle of a pad and turned with it, or one off the middle.
fn rectangle(pad: &Pad, at: [f64; 2], w: f64, h: f64, layer: u32) -> Element {
    let (s, c) = pad.rot.to_radians().sin_cos();
    let (x, y) = (pad.x + at[0] * c - at[1] * s, -(pad.y + at[0] * s + at[1] * c));
    let rot = Rot::from_clockwise(pad.rot, false);
    Element::new("rectangle")
        .with("x1", number(x - w / 2.0))
        .with("y1", number(y - h / 2.0))
        .with("x2", number(x + w / 2.0))
        .with("y2", number(y + h / 2.0))
        .with("layer", layer.to_string())
        .with_opt("rot", (rot.angle != 0.0).then(|| rot.text()))
}

fn pad_elements(pad: &Pad, name: &str) -> Vec<Element> {
    let rot = Rot::from_clockwise(pad.rot, false);
    let turned = (rot.angle != 0.0).then(|| rot.text());
    let at = |e: Element| e.with("x", number(pad.x)).with("y", number(-pad.y));
    let drill = pad.drill.unwrap_or(0.0);
    let mut out = Vec::new();
    // A line along the longer side, `length` with its round ends.
    let line = |length: f64, width: f64, layer: u32| {
        let half = (length - width).max(0.0) / 2.0;
        let (dx, dy) = if pad.h > pad.w { (0.0, half) } else { (half, 0.0) };
        let (s, c) = pad.rot.to_radians().sin_cos();
        let (dx, dy) = (dx * c - dy * s, dx * s + dy * c);
        let shape = Graphic::Line { pts: vec![[r6(pad.x - dx), r6(pad.y - dy)], [r6(pad.x + dx), r6(pad.y + dy)]], closed: false, fill: Default::default(), unit: 0 };
        elements(&shape, width, layer, false, false)
    };
    let closed = pad.mask_margin.is_some_and(|m| m <= -pad.w.min(pad.h) / 2.0 + 1e-6);
    let stop = pad.mask_margin.map(|_| "no");
    match pad.kind {
        PadKind::Npth => {
            out.push(at(Element::new("hole")).with("drill", number(drill)));
            if let Some(slot) = pad.slot {
                out.extend(line(slot, drill, 46));
            }
            return out;
        }
        PadKind::Through => {
            let (short, long) = (pad.w.min(pad.h), pad.w.max(pad.h));
            let even = long - short < 1e-6;
            let octagonal = pad.polygons.len() == 1 && pad.rot == 0.0 && pad.shape == PadShape::Polygon && {
                let whole = octagon(pad.w);
                pad.polygons[0].len() == 8 && pad.polygons[0].iter().zip(&whole).all(|(a, b)| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3)
            };
            // Polygons, for what Eagle has no name for.
            let polygons = match pad.shape {
                PadShape::Polygon if !octagonal => pad.polygons.clone(),
                PadShape::RoundRect => vec![round_corners(pad)],
                _ => Vec::new(),
            };
            let shape = match pad.shape {
                PadShape::Rect if even => Some("square"),
                PadShape::Oval if (long - 2.0 * short).abs() < 1e-6 && pad.w > pad.h => Some("long"),
                PadShape::Polygon if octagonal => Some("octagon"),
                _ => None,
            };
            let diameter = if polygons.is_empty() { short } else { (2.0 * room(&polygons) - 0.001).clamp(drill, short.max(drill)) };
            out.push(at(Element::new("pad").with("name", name)).with("drill", number(drill)).with("diameter", number(diameter)).with_opt("shape", shape).with_opt("rot", turned.clone()).with_opt("stop", stop));
            out.extend(copper(pad, &polygons, &[1, 16]));
            if shape.is_none() && !even && polygons.is_empty() {
                for layer in [1, 16] {
                    match pad.shape {
                        PadShape::Rect => out.push(rectangle(pad, [0.0, 0.0], pad.w, pad.h, layer)),
                        _ => out.extend(line(long, short, layer)),
                    }
                }
            }
            if let Some(slot) = pad.slot.filter(|s| *s > drill + 1e-6) {
                out.extend(line(slot, drill, 46));
            }
        }
        PadKind::Smd => {
            let layer = if pad.side == BoardSide::Bottom { 16 } else { 1 };
            let polygon = pad.shape == PadShape::Polygon;
            let (w, h) = if polygon {
                let side = r6((room(&pad.polygons) * std::f64::consts::SQRT_2 * 0.99).max(0.05).min(pad.w.min(pad.h).max(0.05)));
                (side, side)
            } else {
                (pad.w, pad.h)
            };
            let roundness = match pad.shape {
                PadShape::Round | PadShape::Oval => 100.0,
                PadShape::RoundRect => (pad.radius.unwrap_or(0.25) * 200.0).round().clamp(0.0, 100.0),
                _ => 0.0,
            };
            let cream = pad.paste.map(|_| "no");
            let e = at(Element::new("smd").with("name", name)).with("dx", number(w)).with("dy", number(h)).with("layer", layer.to_string());
            out.push(e.with_opt("roundness", (roundness > 0.0).then(|| number(roundness))).with_opt("rot", turned.filter(|_| !polygon)).with_opt("stop", stop).with_opt("cream", cream));
            if polygon {
                out.extend(copper(pad, &pad.polygons, &[layer]));
            }
            if pad.paste.is_some() {
                let paste = if layer == 16 { 32 } else { 31 };
                out.extend(pad.paste_windows().into_iter().map(|[x, y, w, h]| rectangle(pad, [x, y], w, h, paste)));
            }
        }
    }
    if let Some(margin) = pad.mask_margin.filter(|_| !closed) {
        let layers: &[u32] = match (pad.kind, pad.side) {
            (PadKind::Through, _) => &[29, 30],
            (_, BoardSide::Bottom) => &[30],
            _ => &[29],
        };
        out.extend(layers.iter().map(|l| rectangle(pad, [0.0, 0.0], pad.w + 2.0 * margin, pad.h + 2.0 * margin, *l)));
    }
    out
}

/// The outline of a rectangle with round corners, about its middle.
fn round_corners(pad: &Pad) -> Vec<[f64; 2]> {
    let r = pad.w.min(pad.h) * pad.radius.unwrap_or(0.25).clamp(0.0, 0.5);
    let (x, y) = (pad.w / 2.0 - r, pad.h / 2.0 - r);
    let mut out = Vec::new();
    for (i, (cx, cy)) in [(x, y), (-x, y), (-x, -y), (x, -y)].into_iter().enumerate() {
        for step in 0..=6 {
            let a = norm_deg(i as f64 * 90.0 + f64::from(step) * 15.0).to_radians();
            out.push([r6(cx + r * a.cos()), r6(cy + r * a.sin())]);
        }
    }
    out.dedup();
    out
}

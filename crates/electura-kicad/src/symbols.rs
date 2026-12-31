//! KiCad symbol libraries (`.kicad_sym`) ⇄ Electura [`Symbol`]s.
//!
//! ## Coordinates
//!
//! KiCad symbol coordinates are millimetres with **y up**; Electura symbols use schematic units
//! (0.254 mm) with **y down**. Import flips y and divides by 0.254, rounding to 0.01 unit.
//!
//! A KiCad pin `(at x y angle)` is the connection point; the pin line extends from it in the
//! direction `angle` (0 = right, 90 = up, 180 = left, 270 = down, as seen on screen). That is
//! exactly Electura's [`PinDir`]: the direction from the connection point toward the body.
//!
//! ## What is kept
//!
//! `(extends …)` symbols are resolved into complete symbols.
//!
//! ## Body styles
//!
//! A KiCad symbol can be drawn in several ways: the 74xx gates also have their De Morgan form.
//! Electura has one drawing per symbol, so every further body style becomes a symbol of its own,
//! `kicad:74xx:74LS00/2` named `74LS00 (De Morgan)`, with the units and fields of the first. The
//! exporters put them together again when the symbol they belong to is there as well. Styles with
//! names of their own exist since KiCad 10, and only that version opens a file with them.

use crate::util::{
    atom, effects, is_blank, is_hidden, kicad_field_name, mm_to_units, node, norm_deg, nums, prop_key, quadrant, ref_prefix,
    round2, string, stroke, units_to_mm, yes_no,
};
use electura_core::sexpr::{self, Sexpr};
use electura_core::{Fill, Graphic, Pin, PinDir, PinType, Symbol, MM_PER_UNIT};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// File format version written by the exporters: KiCad 8.0, which KiCad 8, 9 and 10 all open.
pub(crate) const SYMBOL_LIB_VERSION: &str = "20231120";
/// Default KiCad text size in millimetres (50 mil).
pub(crate) const TEXT_MM: f64 = 1.27;
/// Number of line segments used to approximate a Bezier curve.
const BEZIER_SEGMENTS: usize = 16;
/// Longest accepted `extends` chain (KiCad itself only allows one level).
const MAX_EXTENDS_DEPTH: usize = 16;
/// What the second body style is called when the file gives it no name.
const DE_MORGAN: &str = "De Morgan";
/// Property with the name of a body style, on symbols whose styles have names of their own.
const STYLE_PROP: &str = "body_style";

// ---------------------------------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------------------------------

/// Parse a `.kicad_sym` library. `lib_name` is the library nickname (the file stem); symbol ids
/// become `kicad:<lib_name>:<symbol name>` and the category is `lib_name`.
///
/// Symbols are returned in file order. Derived symbols (`extends`) are returned as complete
/// symbols: the parent's graphics and pins with the child's properties. Alternate body styles
/// follow the symbol they belong to, see the module documentation.
pub fn import_symbol_lib(text: &str, lib_name: &str) -> Result<Vec<Symbol>, String> {
    let root = sexpr::parse(text).map_err(|e| format!("symbol library '{lib_name}': {e}"))?;
    if root.tag() != Some("kicad_symbol_lib") {
        return Err(format!(
            "symbol library '{lib_name}': not a KiCad symbol library (expected '(kicad_symbol_lib …', found '({} …')",
            root.tag().unwrap_or("?")
        ));
    }
    let nodes: Vec<&Sexpr> = root.children("symbol").collect();
    convert_symbols(&nodes, Some(lib_name)).map_err(|e| format!("symbol library '{lib_name}': {e}"))
}

/// Convert a set of KiCad `(symbol …)` nodes that may refer to each other through
/// `(extends "Parent")`.
///
/// * `lib_name = Some(nick)`: the nodes come from a library file; ids are `kicad:<nick>:<name>`.
/// * `lib_name = None`: the nodes come from a schematic's `lib_symbols`, where names already
///   carry the nickname (`Device:R`); ids are `kicad:<name as written>`.
pub fn convert_symbols(nodes: &[&Sexpr], lib_name: Option<&str>) -> Result<Vec<Symbol>, String> {
    Ok(convert_with_styles(nodes, lib_name)?.into_iter().flatten().collect())
}

/// [`convert_symbols`] with the body styles of each node together, the normal one first.
pub(crate) fn convert_with_styles(nodes: &[&Sexpr], lib_name: Option<&str>) -> Result<Vec<Vec<Symbol>>, String> {
    let mut by_name: HashMap<&str, &Sexpr> = HashMap::with_capacity(nodes.len());
    for n in nodes {
        if let Some(name) = n.arg_text(0) {
            by_name.insert(name, n);
        }
    }
    // Bodies are parsed once per base symbol and shared by all symbols derived from it.
    let mut bodies: HashMap<&str, Vec<Body>> = HashMap::new();
    let mut out = Vec::with_capacity(nodes.len());
    for n in nodes {
        let name = n.arg_text(0).ok_or_else(|| "a symbol without a name".to_string())?;
        // Walk up the `extends` chain: chain[0] is the symbol itself, the last one is the base.
        let mut chain: Vec<&Sexpr> = vec![n];
        let mut seen: BTreeSet<&str> = BTreeSet::from([name]);
        let mut top: &Sexpr = n;
        while let Some(parent_name) = top.child_text("extends") {
            let parent = lookup_parent(&by_name, parent_name).ok_or_else(|| {
                format!("symbol '{name}' extends '{parent_name}', which is not in the library")
            })?;
            let parent_key = parent.arg_text(0).unwrap_or(parent_name);
            if !seen.insert(parent_key) || chain.len() > MAX_EXTENDS_DEPTH {
                return Err(format!("symbol '{name}' has a circular 'extends' chain"));
            }
            chain.push(parent);
            top = parent;
        }
        let base_name = top.arg_text(0).unwrap_or(name);
        if !bodies.contains_key(base_name) {
            bodies.insert(base_name, parse_bodies(top));
        }
        let styles = bodies.get(base_name).ok_or_else(|| format!("symbol '{name}': internal error"))?;
        // Properties: the base's first, overridden by each more derived symbol.
        let mut props: Vec<(&str, &str)> = Vec::new();
        for sym in chain.iter().rev() {
            for p in sym.children("property") {
                let (Some(key), Some(value)) = (p.arg_text(0), p.arg_text(1)) else { continue };
                match props.iter_mut().find(|(k, _)| *k == key) {
                    Some(slot) => slot.1 = value,
                    None => props.push((key, value)),
                }
            }
        }
        out.push(styles.iter().map(|body| assemble(name, lib_name, body, &props)).collect());
    }
    Ok(out)
}

/// Convert one stand-alone KiCad `(symbol …)` node in its normal body style, as found in a library or in a schematic's
/// `lib_symbols`. See [`convert_symbols`] for `lib_name`. Fails for a derived symbol
/// (`extends`), which needs its parent: use [`convert_symbols`] for those.
pub fn convert_symbol(symbol: &Sexpr, lib_name: Option<&str>) -> Result<Symbol, String> {
    if symbol.tag() != Some("symbol") {
        return Err("expected a '(symbol …)' node".to_string());
    }
    convert_symbols(&[symbol], lib_name)?.into_iter().next().ok_or_else(|| "no symbol converted".to_string())
}

/// Find the parent of a derived symbol. In a schematic's `lib_symbols` the parent may be written
/// with or without the library nickname.
fn lookup_parent<'a>(by_name: &HashMap<&str, &'a Sexpr>, parent: &str) -> Option<&'a Sexpr> {
    if let Some(n) = by_name.get(parent) {
        return Some(n);
    }
    by_name.iter().find(|(k, _)| k.rsplit(':').next() == Some(parent)).map(|(_, n)| *n)
}

/// Everything of a symbol that derived symbols inherit unchanged.
#[derive(Default)]
struct Body {
    /// Body style, from 1, and its name where the file gives one.
    style: u32,
    style_name: Option<String>,
    units: u32,
    /// The symbol carries KiCad's `(power)` flag.
    power_flag: bool,
    hide_pin_names: bool,
    hide_pin_numbers: bool,
    pins: Vec<Pin>,
    graphics: Vec<Graphic>,
}

impl Body {
    /// KiCad's rule for a power symbol that names a global net: it carries the `(power)` flag
    /// and has a power-input pin. `power:PWR_FLAG` has the flag but a power *output* pin: it
    /// marks a net as driven and must not tie nets together, so it is not an Electura power
    /// symbol.
    fn is_global_power(&self) -> bool {
        self.power_flag && self.pins.iter().any(|p| p.kind == PinType::PowerIn)
    }
}

/// The body of a symbol in each of its styles: at least the normal one.
fn parse_bodies(symbol: &Sexpr) -> Vec<Body> {
    let units = || symbol.children("symbol").map(|s| unit_and_style(s.arg_text(0).unwrap_or("")));
    let named = symbol.child("body_styles").filter(|s| !s.has_flag("demorgan"));
    let names: Vec<&str> = named.map(|n| n.args().iter().filter_map(|a| a.text()).collect()).unwrap_or_default();
    let declared = if symbol.child("body_styles").is_some() { names.len().max(2 * usize::from(named.is_none())) as u32 } else { 1 };
    let mut styles: BTreeSet<u32> = units().map(|(_, style)| style).filter(|s| *s > 1).collect();
    styles.extend(1..=declared.max(1));
    let count = units().map(|(unit, _)| unit).fold(1, u32::max);
    let parse = |style| Body { units: count, style_name: names.get(style as usize - 1).map(|n| n.to_string()), ..parse_body(symbol, style) };
    styles.into_iter().map(parse).collect()
}

fn parse_body(symbol: &Sexpr, wanted: u32) -> Body {
    let mut body = Body { style: wanted, ..Default::default() };
    for child in symbol.args() {
        match child.tag() {
            Some("power") => body.power_flag = true,
            Some("pin_names") => body.hide_pin_names = is_hidden(child),
            Some("pin_numbers") => body.hide_pin_numbers = is_hidden(child),
            Some("body_styles") => {}
            Some("symbol") => {
                let (unit, style) = unit_and_style(child.arg_text(0).unwrap_or(""));
                // Style 0 is shared by all body styles.
                if style == 0 || style == wanted {
                    for item in child.args() {
                        convert_item(item, unit, &mut body);
                    }
                }
            }
            // Very old files may hold drawing items directly in the symbol.
            Some(_) => convert_item(child, 0, &mut body),
            None => {}
        }
    }
    body
}

/// Split a unit sub-symbol name `Name_<unit>_<style>` into `(unit, style)`.
fn unit_and_style(name: &str) -> (u32, u32) {
    let mut parts = name.rsplitn(3, '_');
    let style = parts.next().and_then(|s| s.parse::<u32>().ok());
    let unit = parts.next().and_then(|s| s.parse::<u32>().ok());
    match (unit, style) {
        (Some(u), Some(s)) => (u, s),
        _ => (0, 1),
    }
}

fn assemble(name: &str, lib_name: Option<&str>, body: &Body, props: &[(&str, &str)]) -> Symbol {
    let (id, short_name, category) = match lib_name {
        Some(lib) => (format!("kicad:{lib}:{name}"), name.to_string(), lib.to_string()),
        None => match name.split_once(':') {
            Some((lib, item)) => (format!("kicad:{name}"), item.to_string(), lib.to_string()),
            None => (format!("kicad:{name}"), name.to_string(), String::new()),
        },
    };
    let mut sym = Symbol {
        id,
        name: short_name,
        prefix: "U".to_string(),
        category,
        units: body.units.max(1),
        power: body.is_global_power(),
        hide_pin_names: body.hide_pin_names,
        hide_pin_numbers: body.hide_pin_numbers,
        pins: body.pins.clone(),
        graphics: body.graphics.clone(),
        ..Default::default()
    };
    if let Some(style) = &body.style_name {
        sym.props.insert(STYLE_PROP.to_string(), style.clone());
    }
    if body.style > 1 {
        let name = body.style_name.clone().unwrap_or_else(|| if body.style == 2 { DE_MORGAN.to_string() } else { format!("style {}", body.style) });
        sym.id = format!("{}/{}", sym.id, body.style);
        sym.name = format!("{} ({name})", sym.name);
    }
    for (key, value) in props {
        match *key {
            "Reference" => {
                let prefix = ref_prefix(value);
                if !prefix.is_empty() {
                    sym.prefix = prefix;
                }
            }
            "Description" | "ki_description" => sym.description = value.trim().to_string(),
            "ki_keywords" => sym.keywords = value.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase(),
            // Editor bookkeeping that has no Electura counterpart.
            k if k.starts_with("ki_") => {}
            _ => {
                if !is_blank(value) {
                    sym.props.insert(prop_key(key), value.to_string());
                }
            }
        }
    }
    sym
}

/// Read `(tag x y)` as a point in Electura symbol coordinates (unrounded units, y flipped).
fn point(parent: &Sexpr, tag: &str) -> Option<(f64, f64)> {
    let n = parent.child(tag)?;
    Some((n.arg_f64(0)? / MM_PER_UNIT, -n.arg_f64(1)? / MM_PER_UNIT))
}

fn points(parent: &Sexpr) -> Vec<(f64, f64)> {
    let Some(pts) = parent.child("pts") else { return Vec::new() };
    pts.children("xy")
        .filter_map(|xy| Some((xy.arg_f64(0)? / MM_PER_UNIT, -xy.arg_f64(1)? / MM_PER_UNIT)))
        .collect()
}

fn fill_of(item: &Sexpr) -> Fill {
    match item.child("fill").and_then(|f| f.child_text("type")) {
        Some("outline") => Fill::Solid,
        Some("background") | Some("color") => Fill::Body,
        _ => Fill::None,
    }
}

fn rounded(pts: &[(f64, f64)]) -> Vec<[f64; 2]> {
    pts.iter().map(|(x, y)| [round2(*x), round2(*y)]).collect()
}

/// Text size (height) of an item with `(effects (font (size h w)))`, in schematic units.
fn text_size(item: &Sexpr) -> f64 {
    let mm = item
        .child("effects")
        .and_then(|e| e.child("font"))
        .and_then(|f| f.child("size"))
        .and_then(|s| s.arg_f64(0))
        .unwrap_or(TEXT_MM);
    mm_to_units(mm)
}

fn text_anchor(item: &Sexpr) -> &'static str {
    let justify = item.child("effects").and_then(|e| e.child("justify"));
    match justify {
        Some(j) if j.has_flag("left") => "start",
        Some(j) if j.has_flag("right") => "end",
        _ => "middle",
    }
}

/// Convert one drawing item or pin of a symbol unit. Unknown items are ignored.
fn convert_item(item: &Sexpr, unit: u32, body: &mut Body) {
    match item.tag() {
        Some("polyline") => {
            let pts = points(item);
            if let Some(g) = polyline(&pts, fill_of(item), unit) {
                body.graphics.push(g);
            }
        }
        Some("bezier") => {
            let ctrl = points(item);
            let pts = if ctrl.len() == 4 { flatten_bezier(&ctrl) } else { ctrl };
            if let Some(g) = polyline(&pts, fill_of(item), unit) {
                body.graphics.push(g);
            }
        }
        Some("rectangle") => {
            if let (Some(a), Some(b)) = (point(item, "start"), point(item, "end")) {
                body.graphics.push(rect(a, b, fill_of(item), unit));
            }
        }
        Some("circle") => {
            if let (Some(c), Some(r)) = (point(item, "center"), item.child_f64("radius")) {
                body.graphics.push(Graphic::Circle {
                    cx: round2(c.0),
                    cy: round2(c.1),
                    r: mm_to_units(r),
                    fill: fill_of(item),
                    unit,
                });
            }
        }
        Some("arc") => {
            if let Some(g) = arc(item, unit) {
                body.graphics.push(g);
            }
        }
        Some("text") => {
            if let (Some(text), Some(at)) = (item.arg_text(0), point(item, "at")) {
                body.graphics.push(Graphic::Text {
                    x: round2(at.0),
                    y: round2(at.1),
                    text: text.to_string(),
                    size: text_size(item),
                    anchor: text_anchor(item).to_string(),
                    unit,
                });
            }
        }
        Some("text_box") => {
            // A framed text: `at` is one corner, `size` the (signed) extent in KiCad's y-up frame.
            let (Some(text), Some(at), Some(size)) = (item.arg_text(0), point(item, "at"), item.child("size")) else { return };
            let (Some(w), Some(h)) = (size.arg_f64(0), size.arg_f64(1)) else { return };
            let far = (at.0 + w / MM_PER_UNIT, at.1 - h / MM_PER_UNIT);
            let framed = item.child("stroke").and_then(|s| s.child_f64("width")).is_none_or(|w| w >= 0.0);
            if framed {
                body.graphics.push(rect(at, far, fill_of(item), unit));
            }
            body.graphics.push(Graphic::Text {
                x: round2((at.0 + far.0) / 2.0),
                y: round2((at.1 + far.1) / 2.0),
                text: text.to_string(),
                size: text_size(item),
                anchor: "middle".to_string(),
                unit,
            });
        }
        Some("pin") => {
            if let Some(p) = pin(item, unit) {
                body.pins.push(p);
            }
        }
        _ => {}
    }
}

/// Build a polyline graphic; a line that returns to its first point becomes a closed polygon.
fn polyline(pts: &[(f64, f64)], fill: Fill, unit: u32) -> Option<Graphic> {
    let mut pts = rounded(pts);
    if pts.len() < 2 {
        return None;
    }
    let closed = pts.len() > 3 && pts.first() == pts.last();
    if closed {
        pts.pop();
    }
    Some(Graphic::Line { pts, closed, fill, unit })
}

fn rect(a: (f64, f64), b: (f64, f64), fill: Fill, unit: u32) -> Graphic {
    let (x0, x1) = (round2(a.0.min(b.0)), round2(a.0.max(b.0)));
    let (y0, y1) = (round2(a.1.min(b.1)), round2(a.1.max(b.1)));
    Graphic::Rect { x: x0, y: y0, w: round2(x1 - x0), h: round2(y1 - y0), fill, unit }
}

/// Approximate a cubic Bezier curve (4 control points) with a polyline.
fn flatten_bezier(c: &[(f64, f64)]) -> Vec<(f64, f64)> {
    (0..=BEZIER_SEGMENTS)
        .map(|i| {
            let t = i as f64 / BEZIER_SEGMENTS as f64;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            (
                w[0] * c[0].0 + w[1] * c[1].0 + w[2] * c[2].0 + w[3] * c[3].0,
                w[0] * c[0].1 + w[1] * c[1].1 + w[2] * c[2].1 + w[3] * c[3].1,
            )
        })
        .collect()
}

/// A circular arc in the y-down frame: centre, radius and the canvas-convention angles
/// (`a1` → `a2` with increasing angle, `a1` in `[0, 360)`, `a2` in `(a1, a1 + 360]`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ArcGeom {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub a1: f64,
    pub a2: f64,
}

/// The arc from `s` through `m` to `e` (y-down coordinates). `None` when the points are
/// collinear or coincide.
pub(crate) fn arc_through(s: (f64, f64), m: (f64, f64), e: (f64, f64)) -> Option<ArcGeom> {
    // Circumcentre of the triangle s, m, e.
    let d = 2.0 * (s.0 * (m.1 - e.1) + m.0 * (e.1 - s.1) + e.0 * (s.1 - m.1));
    let scale = (s.0 - e.0).hypot(s.1 - e.1).max((s.0 - m.0).hypot(s.1 - m.1));
    if scale == 0.0 || d.abs() < 1e-9 * scale * scale {
        return None;
    }
    let (ss, mm, ee) = (s.0 * s.0 + s.1 * s.1, m.0 * m.0 + m.1 * m.1, e.0 * e.0 + e.1 * e.1);
    let cx = (ss * (m.1 - e.1) + mm * (e.1 - s.1) + ee * (s.1 - m.1)) / d;
    let cy = (ss * (e.0 - m.0) + mm * (s.0 - e.0) + ee * (m.0 - s.0)) / d;
    let r = (s.0 - cx).hypot(s.1 - cy);
    let ang = |p: (f64, f64)| (p.1 - cy).atan2(p.0 - cx).to_degrees();
    // With y down, a positive cross product means turning toward +y: increasing canvas angle.
    let cross = (m.0 - s.0) * (e.1 - m.1) - (m.1 - s.1) * (e.0 - m.0);
    let (from, to) = if cross > 0.0 { (ang(s), ang(e)) } else { (ang(e), ang(s)) };
    let a1 = norm_deg(from);
    let mut a2 = norm_deg(to);
    if a2 <= a1 {
        a2 += 360.0;
    }
    Some(ArcGeom { cx, cy, r, a1, a2 })
}

fn arc(item: &Sexpr, unit: u32) -> Option<Graphic> {
    let s = point(item, "start")?;
    let e = point(item, "end")?;
    let geom = if let Some(m) = point(item, "mid") {
        match arc_through(s, m, e) {
            Some(g) => g,
            // Degenerate arc: keep it as the straight line it is.
            None => return polyline(&[s, e], Fill::None, unit),
        }
    } else {
        // KiCad 6.0 pre-release form: (radius (at cx cy) (length r) (angles a1 a2)), drawn
        // counter-clockwise from start to end in KiCad's y-up frame and never more than 180°.
        let radius = item.child("radius")?;
        let c = point(radius, "at")?;
        let r = (s.0 - c.0).hypot(s.1 - c.1);
        let ang = |p: (f64, f64)| norm_deg((p.1 - c.1).atan2(p.0 - c.0).to_degrees());
        let (mut a1, mut a2) = (ang(e), ang(s));
        if a2 <= a1 {
            a2 += 360.0;
        }
        if a2 - a1 > 180.0 {
            // More than half a circle: it was meant the other way round.
            (a1, a2) = (norm_deg(a2), a1);
            if a2 <= a1 {
                a2 += 360.0;
            }
        }
        ArcGeom { cx: c.0, cy: c.1, r, a1, a2 }
    };
    Some(Graphic::Arc {
        cx: round2(geom.cx),
        cy: round2(geom.cy),
        r: round2(geom.r),
        a1: round2(geom.a1),
        a2: round2(geom.a2),
        unit,
    })
}

fn pin(item: &Sexpr, unit: u32) -> Option<Pin> {
    let at = item.child("at")?;
    let (x, y) = (at.arg_f64(0)?, at.arg_f64(1)?);
    let dir = match quadrant(at.arg_f64(2).unwrap_or(0.0)) {
        90 => PinDir::Up,
        180 => PinDir::Left,
        270 => PinDir::Down,
        _ => PinDir::Right,
    };
    let kind = match item.arg_text(0).unwrap_or("") {
        "input" => PinType::Input,
        "output" => PinType::Output,
        "bidirectional" => PinType::Bidirectional,
        "tri_state" => PinType::TriState,
        "power_in" => PinType::PowerIn,
        "power_out" => PinType::PowerOut,
        "open_collector" => PinType::OpenCollector,
        "open_emitter" => PinType::OpenEmitter,
        "no_connect" | "unconnected" => PinType::Nc,
        "unspecified" => PinType::Unspecified,
        // `passive`, and `free` (a pin that may be wired freely and is never checked).
        _ => PinType::Passive,
    };
    let style = item.arg_text(1).unwrap_or("line");
    let name = item.child_text("name").unwrap_or("");
    Some(Pin {
        number: item.child_text("number").unwrap_or("").to_string(),
        name: if name == "~" { String::new() } else { name.to_string() },
        x: mm_to_units(x),
        y: mm_to_units(-y),
        length: mm_to_units(item.child_f64("length").unwrap_or(2.54)),
        dir,
        kind,
        unit,
        hidden: is_hidden(item),
        inverted: matches!(style, "inverted" | "inverted_clock"),
        clock: matches!(style, "clock" | "inverted_clock" | "clock_low" | "edge_clock_high"),
    })
}

// ---------------------------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------------------------

/// Export symbols to the text of a `.kicad_sym` library (KiCad 8 format, which KiCad 8 and newer
/// open). Symbol names come from [`Symbol::name`], made unique and free of characters KiCad
/// does not allow.
pub fn export_symbol_lib(symbols: &[Symbol]) -> String {
    let ids: BTreeMap<&str, &Symbol> = symbols.iter().map(|s| (s.id.as_str(), s)).collect();
    let known = |id: &str| ids.contains_key(id);
    let mut items = vec![
        node("version", vec![atom(SYMBOL_LIB_VERSION)]),
        node("generator", vec![string("electura")]),
        node("generator_version", vec![string(env!("CARGO_PKG_VERSION"))]),
    ];
    let mut used: BTreeSet<String> = BTreeSet::new();
    for sym in symbols.iter().filter(|s| style_of(&s.id, &known).is_none()) {
        let wanted = if sym.name.trim().is_empty() { sym.id.rsplit(':').next().unwrap_or("symbol") } else { &sym.name };
        let base = sanitize_name(wanted);
        let mut name = base.clone();
        let mut n = 2;
        while !used.insert(name.clone()) {
            name = format!("{base}_{n}");
            n += 1;
        }
        let styles: Vec<(u32, &Symbol)> = symbols.iter().filter_map(|s| style_of(&s.id, &known).filter(|(base, _)| *base == sym.id).map(|(_, n)| (n, s))).collect();
        items.push(symbol_node(sym, &styles, &name, &name));
    }
    sexpr::to_string(&node("kicad_symbol_lib", items))
}

/// The symbol another one is an alternate body style of, with the number of the style, when the
/// project or library has both.
pub(crate) fn style_of<'a>(id: &'a str, known: &dyn Fn(&str) -> bool) -> Option<(&'a str, u32)> {
    let (base, style) = id.rsplit_once('/')?;
    let style = style.parse().ok().filter(|n| *n > 1)?;
    known(base).then_some((base, style))
}

/// Replace the characters KiCad does not accept in symbol and library names.
pub(crate) fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| if c.is_control() || matches!(c, ':' | '/' | '\\' | '"' | '{' | '}' | ' ') { '_' } else { c })
        .collect();
    if cleaned.is_empty() {
        "symbol".to_string()
    } else {
        cleaned
    }
}

/// Bounding box of a symbol's graphics and pins in symbol coordinates: `(x0, y0, x1, y1)`.
/// `unit = 0` takes every unit.
pub(crate) fn symbol_bbox(sym: &Symbol, unit: u32) -> (f64, f64, f64, f64) {
    let mut b = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut add = |x: f64, y: f64| {
        b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
    };
    let wanted = |u: u32| unit == 0 || u == 0 || u == unit;
    for g in sym.graphics.iter().filter(|g| wanted(g.unit())) {
        match g {
            Graphic::Line { pts, .. } => pts.iter().for_each(|p| add(p[0], p[1])),
            Graphic::Rect { x, y, w, h, .. } => {
                add(*x, *y);
                add(x + w, y + h);
            }
            Graphic::Circle { cx, cy, r, .. } | Graphic::Arc { cx, cy, r, .. } => {
                add(cx - r, cy - r);
                add(cx + r, cy + r);
            }
            Graphic::Text { x, y, .. } => add(*x, *y),
        }
    }
    for p in sym.pins.iter().filter(|p| wanted(p.unit)) {
        add(p.x, p.y);
        let (dx, dy) = pin_vector(p.dir);
        add(p.x + dx * p.length, p.y + dy * p.length);
    }
    if b.0 > b.2 {
        (0.0, 0.0, 0.0, 0.0)
    } else {
        b
    }
}

/// Unit vector from a pin's connection point toward the body (y down).
pub(crate) fn pin_vector(dir: PinDir) -> (f64, f64) {
    match dir {
        PinDir::Right => (1.0, 0.0),
        PinDir::Left => (-1.0, 0.0),
        PinDir::Up => (0.0, -1.0),
        PinDir::Down => (0.0, 1.0),
    }
}

/// `(xy x y)` of a symbol point, converted to KiCad's y-up millimetres.
fn xy(x: f64, y: f64) -> Sexpr {
    nums("xy", &[units_to_mm(x), units_to_mm(-y)])
}

fn tagged_point(tag: &str, x: f64, y: f64) -> Sexpr {
    nums(tag, &[units_to_mm(x), units_to_mm(-y)])
}

fn fill_node(fill: Fill) -> Sexpr {
    let kind = match fill {
        Fill::None => "none",
        Fill::Body => "background",
        Fill::Solid => "outline",
    };
    node("fill", vec![node("type", vec![atom(kind)])])
}

fn property(name: &str, value: &str, x_mm: f64, y_mm: f64, hide: bool) -> Sexpr {
    node("property", vec![string(name), string(value), nums("at", &[x_mm, y_mm, 0.0]), effects(TEXT_MM, &[], hide)])
}

/// Build the KiCad `(symbol …)` node of an Electura symbol and its alternate body `styles`.
///
/// `name` is the name written on the symbol itself (`R` in a library, `Device:R` inside a
/// schematic's `lib_symbols`); `unit_base` is the prefix of the unit sub-symbols (`R`).
pub(crate) fn symbol_node(sym: &Symbol, styles: &[(u32, &Symbol)], name: &str, unit_base: &str) -> Sexpr {
    let mut items = vec![string(name)];
    // References that start with `#` are KiCad's "virtual" parts (power symbols, flags): they
    // carry the power flag and stay out of the BOM and off the board.
    let reference = if sym.power && !sym.prefix.starts_with('#') { format!("#{}", sym.prefix) } else { sym.prefix.clone() };
    let is_virtual = reference.starts_with('#');
    if sym.power || (is_virtual && sym.pins.iter().any(|p| p.kind == PinType::PowerOut)) {
        items.push(node("power", vec![]));
    }
    if sym.hide_pin_numbers {
        items.push(node("pin_numbers", vec![atom("hide")]));
    }
    let mut pin_names = vec![nums("offset", &[0.508])];
    if sym.hide_pin_names {
        pin_names.push(atom("hide"));
    }
    items.push(node("pin_names", pin_names));
    // Unnamed styles need no list: a second one is the De Morgan form.
    if sym.props.contains_key(STYLE_PROP) || styles.iter().any(|(n, s)| *n > 2 || s.props.contains_key(STYLE_PROP)) {
        let last = styles.iter().map(|(n, _)| *n).fold(1, u32::max);
        let name = |n: u32| {
            let symbol = if n == 1 { Some(sym) } else { styles.iter().find(|(i, _)| *i == n).map(|(_, s)| *s) };
            string(&symbol.and_then(|s| s.props.get(STYLE_PROP).cloned()).unwrap_or_else(|| format!("Style {n}")))
        };
        items.push(node("body_styles", (1..=last).map(name).collect()));
    }
    items.push(yes_no("exclude_from_sim", false));
    items.push(yes_no("in_bom", !is_virtual));
    items.push(yes_no("on_board", !is_virtual));

    // Properties: reference above the body, value below it, the rest hidden at the origin.
    let (x0, y0, x1, y1) = symbol_bbox(sym, 0);
    let cx = units_to_mm((x0 + x1) / 2.0);
    let prop = |key: &str| sym.props.get(key).map(String::as_str).unwrap_or("");
    let value = if prop("value").is_empty() { sym.name.as_str() } else { prop("value") };
    items.push(property("Reference", &reference, cx, units_to_mm(-y0) + 1.27, is_virtual));
    items.push(property("Value", value, cx, units_to_mm(-y1) - 1.27, false));
    items.push(property("Footprint", prop("footprint"), 0.0, 0.0, true));
    items.push(property("Datasheet", prop("datasheet"), 0.0, 0.0, true));
    items.push(property("Description", &sym.description, 0.0, 0.0, true));
    if !sym.keywords.is_empty() {
        items.push(property("ki_keywords", &sym.keywords, 0.0, 0.0, true));
    }
    for (key, value) in &sym.props {
        if matches!(key.as_str(), "value" | "footprint" | "datasheet" | STYLE_PROP) || is_reserved_field(key) {
            continue;
        }
        items.push(property(&kicad_field_name(key), value, 0.0, 0.0, true));
    }

    // One sub-symbol per unit that has content; every unit of a multi-unit symbol gets one so
    // that the unit count survives.
    for (style, sym) in std::iter::once((1, sym)).chain(styles.iter().copied()) {
        let units = sym.units.max(1);
        let highest = sym.pins.iter().map(|p| p.unit).chain(sym.graphics.iter().map(Graphic::unit)).fold(units, u32::max);
        for unit in 0..=highest {
            let mut sub: Vec<Sexpr> = sym.graphics.iter().filter(|g| g.unit() == unit).map(graphic_node).collect();
            sub.extend(sym.pins.iter().filter(|p| p.unit == unit).map(|p| pin_node(p, sym.power)));
            if sub.is_empty() && (unit == 0 || units == 1) {
                continue;
            }
            sub.insert(0, string(&format!("{unit_base}_{unit}_{style}")));
            items.push(node("symbol", sub));
        }
    }
    node("symbol", items)
}

/// Field names KiCad reserves for itself on symbols.
pub(crate) fn is_reserved_field(key: &str) -> bool {
    matches!(key, "Reference" | "Value" | "Footprint" | "Datasheet" | "Description") || key.starts_with("ki_")
}

/// Line width in millimetres. Electura does not store one: body-filled shapes (the symbol
/// outline) get KiCad's customary 10 mil, everything else the default width.
fn outline_width(fill: Fill) -> f64 {
    if fill == Fill::Body {
        0.254
    } else {
        0.0
    }
}

fn graphic_node(g: &Graphic) -> Sexpr {
    match g {
        Graphic::Line { pts, closed, fill, .. } => {
            let mut xys: Vec<Sexpr> = pts.iter().map(|p| xy(p[0], p[1])).collect();
            if *closed {
                if let Some(first) = pts.first() {
                    xys.push(xy(first[0], first[1]));
                }
            }
            node("polyline", vec![node("pts", xys), stroke(outline_width(*fill)), fill_node(*fill)])
        }
        Graphic::Rect { x, y, w, h, fill, .. } => node(
            "rectangle",
            vec![tagged_point("start", *x, *y), tagged_point("end", x + w, y + h), stroke(outline_width(*fill)), fill_node(*fill)],
        ),
        Graphic::Circle { cx, cy, r, fill, .. } => node(
            "circle",
            vec![tagged_point("center", *cx, *cy), nums("radius", &[units_to_mm(*r)]), stroke(outline_width(*fill)), fill_node(*fill)],
        ),
        Graphic::Arc { cx, cy, r, a1, a2, .. } => {
            let at = |deg: f64| {
                let rad = deg.to_radians();
                (cx + r * rad.cos(), cy + r * rad.sin())
            };
            let (s, m, e) = (at(*a1), at((a1 + a2) / 2.0), at(*a2));
            node(
                "arc",
                vec![
                    tagged_point("start", s.0, s.1),
                    tagged_point("mid", m.0, m.1),
                    tagged_point("end", e.0, e.1),
                    stroke(0.0),
                    fill_node(Fill::None),
                ],
            )
        }
        Graphic::Text { x, y, text, size, anchor, .. } => {
            let justify: &[&str] = match anchor.as_str() {
                "start" => &["left"],
                "end" => &["right"],
                _ => &[],
            };
            node(
                "text",
                vec![string(text), nums("at", &[units_to_mm(*x), units_to_mm(-y), 0.0]), effects(units_to_mm(*size), justify, false)],
            )
        }
    }
}

fn pin_node(p: &Pin, power_symbol: bool) -> Sexpr {
    let kind = match p.kind {
        // The pin of a power symbol must be a power input for KiCad to treat it as a global net.
        _ if power_symbol => "power_in",
        PinType::Input => "input",
        PinType::Output => "output",
        PinType::Bidirectional => "bidirectional",
        PinType::TriState => "tri_state",
        PinType::Passive => "passive",
        PinType::PowerIn => "power_in",
        PinType::PowerOut => "power_out",
        PinType::OpenCollector => "open_collector",
        PinType::OpenEmitter => "open_emitter",
        PinType::Nc => "no_connect",
        PinType::Unspecified => "unspecified",
    };
    let style = match (p.inverted, p.clock) {
        (true, true) => "inverted_clock",
        (true, false) => "inverted",
        (false, true) => "clock",
        (false, false) => "line",
    };
    let angle = match p.dir {
        PinDir::Right => 0.0,
        PinDir::Up => 90.0,
        PinDir::Left => 180.0,
        PinDir::Down => 270.0,
    };
    let mut items = vec![
        atom(kind),
        atom(style),
        nums("at", &[units_to_mm(p.x), units_to_mm(-p.y), angle]),
        nums("length", &[units_to_mm(p.length)]),
    ];
    if p.hidden {
        items.push(atom("hide"));
    }
    let name = if p.name.is_empty() { "~" } else { p.name.as_str() };
    items.push(node("name", vec![string(name), effects(TEXT_MM, &[], false)]));
    items.push(node("number", vec![string(&p.number), effects(TEXT_MM, &[], false)]));
    node("pin", items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_unit_names() {
        assert_eq!(unit_and_style("R_0_1"), (0, 1));
        assert_eq!(unit_and_style("74LS00_3_2"), (3, 2));
        assert_eq!(unit_and_style("A_B_C_12_1"), (12, 1));
        assert_eq!(unit_and_style("odd"), (0, 1));
    }

    #[test]
    fn arc_direction_follows_the_canvas_convention() {
        // Quarter circle around the origin from +x through the lower right (y down) to +y:
        // increasing canvas angle.
        let h = std::f64::consts::FRAC_1_SQRT_2 * 10.0;
        let g = arc_through((10.0, 0.0), (h, h), (0.0, 10.0)).unwrap();
        assert!((g.cx).abs() < 1e-9 && (g.cy).abs() < 1e-9 && (g.r - 10.0).abs() < 1e-9);
        assert!((g.a1 - 0.0).abs() < 1e-9 && (g.a2 - 90.0).abs() < 1e-9);
        // The same points in the opposite order describe the same arc.
        let g2 = arc_through((0.0, 10.0), (h, h), (10.0, 0.0)).unwrap();
        assert!((g2.a1 - 0.0).abs() < 1e-9 && (g2.a2 - 90.0).abs() < 1e-9);
        // Going the long way round: from +x through -x to +y is 270° of decreasing angle,
        // i.e. the arc from 90° up to 360°.
        let g3 = arc_through((10.0, 0.0), (-10.0, 0.0), (0.0, 10.0)).unwrap();
        assert!((g3.a1 - 90.0).abs() < 1e-9 && (g3.a2 - 360.0).abs() < 1e-9);
        assert!(arc_through((0.0, 0.0), (1.0, 1.0), (2.0, 2.0)).is_none());
    }

    #[test]
    fn sanitizes_names() {
        assert_eq!(sanitize_name("My Part:1/2"), "My_Part_1_2");
        assert_eq!(sanitize_name("  "), "symbol");
    }
}

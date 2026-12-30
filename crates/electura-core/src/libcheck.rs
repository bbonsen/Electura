//! Checks of library items: a footprint on its own and against the pins of its symbol, and a
//! symbol. The library editors run them while a person draws.

use crate::board::{pad_shapes, Shape};
use crate::netlist::{natural_cmp, Severity};
use crate::geom::{box_gap, clearance, points_box, self_intersects, signed_area2};
use crate::model::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Pads of different connections closer than this can hardly be made or soldered.
const MIN_PAD_GAP: f64 = 0.1;
/// Copper around a plated hole that any board house can make.
const MIN_RING: f64 = 0.1;
/// Lines thinner than this do not print.
const MIN_SILK: f64 = 0.1;
/// Wires end on this grid (schematic units), so pins have to as well.
const PIN_GRID: f64 = 5.0;

/// One finding about a footprint or a symbol.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LibIssue {
    pub severity: Severity,
    /// Stable identifier of the rule.
    pub code: &'static str,
    pub message: String,
    /// Indices of the pads (footprint) or pins (symbol) the finding is about.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<usize>,
}

fn issue(severity: Severity, code: &'static str, message: String, items: Vec<usize>) -> LibIssue {
    LibIssue { severity, code, message, items }
}

/// `1, 2 and 3`, at most six names.
fn list(names: &[&str]) -> String {
    let more = names.len().saturating_sub(6);
    let shown = &names[..names.len() - more];
    match (shown, more) {
        ([], _) => String::new(),
        ([one], 0) => one.to_string(),
        ([first @ .., last], 0) => format!("{} and {last}", first.join(", ")),
        (shown, n) => format!("{} and {n} more", shown.join(", ")),
    }
}

/// `pad 1`, `pads 1 and 2`.
fn pads(names: &[&str]) -> String {
    format!("pad{} {}", if names.len() == 1 { "" } else { "s" }, list(names))
}

/// How a message calls a pad inside a sentence.
fn pad_name(p: &Pad) -> String {
    match (p.kind, p.number.is_empty()) {
        (PadKind::Npth, _) => "a hole".into(),
        (_, true) => "a pad without a number".into(),
        _ => format!("pad {}", p.number),
    }
}

/// The same at the start of a sentence.
fn pad_name_first(p: &Pad) -> String {
    let name = pad_name(p);
    name[..1].to_uppercase() + &name[1..]
}

/// The strokes of a drawing as copper-like shapes, for distances. Arcs become short lines.
fn strokes(g: &FootprintGraphic) -> Vec<Shape> {
    let r = g.line_width() / 2.0;
    let along = |pts: &[[f64; 2]], closed: bool| -> Vec<Shape> {
        let mut out: Vec<Shape> = pts.windows(2).map(|w| Shape { pts: w.to_vec(), r }).collect();
        if let (true, Some(first), Some(last)) = (closed, pts.first(), pts.last()) {
            out.push(Shape { pts: vec![*last, *first], r });
        }
        out
    };
    let arc = |cx: f64, cy: f64, radius: f64, a1: f64, a2: f64| {
        let steps = (((a2 - a1).abs() / 10.0).ceil() as usize).max(1);
        let pts: Vec<[f64; 2]> = (0..=steps)
            .map(|i| (a1 + (a2 - a1) * i as f64 / steps as f64).to_radians())
            .map(|a| [cx + radius * a.cos(), cy + radius * a.sin()])
            .collect();
        along(&pts, false)
    };
    let solid = |fill: &Fill, outline: Vec<[f64; 2]>| (*fill != Fill::None).then(|| crate::geom::convex_pieces(&outline).into_iter().map(|pts| Shape { pts, r }).collect::<Vec<_>>());
    match &g.shape {
        Graphic::Line { pts, closed, fill, .. } => solid(fill, pts.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| along(pts, *closed)),
        Graphic::Rect { x, y, w, h, fill, .. } => {
            let pts = vec![[*x, *y], [x + w, *y], [x + w, y + h], [*x, y + h]];
            solid(fill, pts.clone()).unwrap_or_else(|| along(&pts, true))
        }
        Graphic::Circle { cx, cy, r: radius, fill, .. } if *fill != Fill::None => vec![Shape { pts: vec![[*cx, *cy]], r: radius + r }],
        Graphic::Circle { cx, cy, r: radius, .. } => arc(*cx, *cy, *radius, 0.0, 360.0),
        Graphic::Arc { cx, cy, r: radius, a1, a2, .. } => {
            let end = if a2 < a1 { a2 + 360.0 } else { *a2 };
            arc(*cx, *cy, *radius, *a1, end)
        }
        Graphic::Text { .. } => Vec::new(),
    }
}

/// Check a footprint. With `pins`, the pin numbers of the symbol it is meant for, also that every
/// pin has a pad.
pub fn check_footprint(fp: &Footprint, pins: Option<&[String]>) -> Vec<LibIssue> {
    use Severity::*;
    let mut out = Vec::new();
    if fp.pads.is_empty() {
        out.push(issue(Error, "no-pads", "This footprint has no pads yet.".into(), vec![]));
    }

    // Each pad by itself.
    for (i, p) in fp.pads.iter().enumerate() {
        let (name, inner) = (pad_name_first(p), pad_name(p));
        let finite = [p.x, p.y, p.w, p.h, p.rot].iter().all(|v| v.is_finite());
        if !finite || p.w <= 0.0 || p.h <= 0.0 {
            out.push(issue(Error, "pad-size", format!("{name} has no size."), vec![i]));
            continue;
        }
        if p.number.is_empty() && p.kind != PadKind::Npth {
            out.push(issue(Warning, "pad-number", format!("The pad at {:.2}, {:.2} has no number, so it connects to nothing.", p.x, p.y), vec![i]));
        }
        if p.shape == PadShape::Polygon {
            if p.polygons.iter().any(|o| self_intersects(o)) {
                out.push(issue(Error, "pad-outline", format!("The outline of {inner} crosses itself."), vec![i]));
            } else if p.polygons.is_empty() || p.polygons.iter().any(|o| o.len() < 3 || signed_area2(o).abs() < 1e-9) {
                out.push(issue(Error, "pad-outline", format!("{name} needs an outline with at least three corners."), vec![i]));
            } else if pad_shapes(p).iter().all(|s| clearance(s, &Shape { pts: vec![[p.x, p.y]], r: 0.0 }) > 1e-6) {
                out.push(issue(Warning, "pad-position", format!("The position of {inner} is not on its copper; tracks snap to it."), vec![i]));
            }
        }
        if p.kind != PadKind::Smd {
            match p.drill {
                Some(d) if d > 0.0 => {
                    // A slot runs along the longer side of its pad.
                    let (short, long) = (p.w.min(p.h), p.w.max(p.h));
                    let ring = ((short - d) / 2.0).min((long - p.slot.unwrap_or(d).max(d)) / 2.0);
                    if p.kind == PadKind::Through && p.shape != PadShape::Polygon {
                        if ring <= 1e-9 {
                            out.push(issue(Error, "ring", format!("The hole of {inner} is as large as the pad: no copper is left around it."), vec![i]));
                        } else if ring < MIN_RING - 1e-9 {
                            out.push(issue(Warning, "ring", format!("{name} has {ring:.2} mm of copper around its hole; {MIN_RING:.2} mm is the least most board houses make."), vec![i]));
                        }
                    }
                }
                _ => out.push(issue(Error, "drill", format!("{name} needs a drill size."), vec![i])),
            }
        }
    }

    // Pads against each other.
    let shapes: Vec<Vec<Shape>> = fp.pads.iter().map(|p| if p.w > 0.0 && p.h > 0.0 { pad_shapes(p) } else { Vec::new() }).collect();
    let side = |p: &Pad| (p.kind == PadKind::Smd).then_some(p.side);
    let boxes: Vec<[f64; 4]> = fp.pads.iter().map(Pad::extent).collect();
    for (i, a) in fp.pads.iter().enumerate() {
        for (j, b) in fp.pads.iter().enumerate().skip(i + 1) {
            let same_side = match (side(a), side(b)) {
                (Some(x), Some(y)) => x == y,
                _ => true,
            };
            let connected = a.number == b.number && !a.number.is_empty();
            // Two numbers on exactly the same land is a deliberate way to join two contacts.
            let one_land = (a.x, a.y, a.w, a.h, a.rot) == (b.x, b.y, b.w, b.h, b.rot);
            if connected || !same_side || one_land || box_gap(&boxes[i], &boxes[j]) >= MIN_PAD_GAP {
                continue;
            }
            let gap = shapes[i].iter().flat_map(|x| shapes[j].iter().map(move |y| clearance(x, y))).fold(f64::INFINITY, f64::min);
            let (na, nb) = (pad_name_first(a), pad_name(b));
            if gap <= 1e-9 {
                out.push(issue(Error, "pads-touch", format!("{na} and {nb} touch."), vec![i, j]));
            } else if gap < MIN_PAD_GAP - 1e-9 {
                out.push(issue(Warning, "pads-close", format!("{na} and {nb} are {gap:.2} mm apart; less than {MIN_PAD_GAP:.2} mm is hard to make."), vec![i, j]));
            }
        }
    }

    // Silkscreen.
    let silk: Vec<&FootprintGraphic> = fp.graphics.iter().filter(|g| g.layer == "silk").collect();
    let silk_shapes: Vec<Shape> = silk.iter().flat_map(|g| strokes(g)).collect();
    let printed: Vec<usize> = (0..fp.pads.len()).filter(|&i| shapes[i].iter().any(|p| silk_shapes.iter().any(|s| clearance(p, s) < 1e-6))).collect();
    if !printed.is_empty() {
        let names: Vec<&str> = printed.iter().map(|&i| fp.pads[i].number.as_str()).collect();
        out.push(issue(Warning, "silk-on-pad", format!("Silkscreen runs over {}; the board house will cut it away.", pads(&names)), printed));
    }
    if silk.iter().any(|g| g.line_width() < MIN_SILK - 1e-9) {
        out.push(issue(Warning, "silk-thin", format!("Some silkscreen lines are thinner than {MIN_SILK:.2} mm and may not print."), vec![]));
    }

    // Courtyard.
    let mut yard = Vec::new();
    for g in fp.graphics.iter().filter(|g| g.layer == "courtyard") {
        for s in strokes(g) {
            yard.extend(s.pts);
        }
    }
    if !fp.pads.is_empty() {
        if yard.is_empty() {
            out.push(issue(Warning, "courtyard", "There is no courtyard, so the board check cannot tell when another part is too close.".into(), vec![]));
        } else {
            let y = points_box(&yard);
            let e = 1e-3;
            let outside: Vec<usize> = (0..fp.pads.len())
                .filter(|&i| {
                    let b = fp.pads[i].extent();
                    b[0] < y[0] - e || b[1] < y[1] - e || b[2] > y[2] + e || b[3] > y[3] + e
                })
                .collect();
            if !outside.is_empty() {
                let names: Vec<&str> = outside.iter().map(|&i| fp.pads[i].number.as_str()).collect();
                out.push(issue(Warning, "courtyard", format!("The courtyard does not go around {}.", pads(&names)), outside));
            }
        }
    }

    // Against the symbol.
    if let Some(pins) = pins {
        let have: BTreeSet<&str> = fp.pads.iter().filter(|p| p.kind != PadKind::Npth).map(|p| p.number.as_str()).filter(|n| !n.is_empty()).collect();
        let mut seen = BTreeSet::new();
        let wanted: Vec<&str> = pins.iter().map(String::as_str).filter(|n| !n.is_empty() && seen.insert(*n)).collect();
        let mut missing: Vec<&str> = wanted.iter().copied().filter(|n| !have.contains(n)).collect();
        missing.sort_by(|a, b| natural_cmp(a, b));
        if !missing.is_empty() && !fp.pads.is_empty() {
            let s = if missing.len() == 1 { "" } else { "s" };
            out.push(issue(Error, "pin-without-pad", format!("There is no pad for pin{s} {} of the symbol.", list(&missing)), vec![]));
        }
        let extra: Vec<usize> = (0..fp.pads.len()).filter(|&i| have.contains(fp.pads[i].number.as_str()) && !seen.contains(fp.pads[i].number.as_str())).collect();
        if !extra.is_empty() {
            let names: BTreeSet<&str> = extra.iter().map(|&i| fp.pads[i].number.as_str()).collect();
            let mut names: Vec<&str> = names.into_iter().collect();
            names.sort_by(|a, b| natural_cmp(a, b));
            out.push(issue(Warning, "pad-without-pin", format!("The symbol has no pin for {}; {} unconnected.", pads(&names), if names.len() == 1 { "it stays" } else { "they stay" }), extra));
        }
    }
    out.sort_by_key(|i| i.severity != Error);
    out
}

/// Check a symbol.
pub fn check_symbol(sym: &Symbol) -> Vec<LibIssue> {
    use Severity::*;
    let mut out = Vec::new();
    if sym.pins.is_empty() {
        out.push(issue(Warning, "no-pins", "This symbol has no pins, so nothing can be connected to it.".into(), vec![]));
    }
    let mut by_number: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut by_place: BTreeMap<(i64, i64, u32), Vec<usize>> = BTreeMap::new();
    let (mut off_grid, mut unnumbered) = (Vec::new(), Vec::new());
    for (i, p) in sym.pins.iter().enumerate() {
        if p.number.is_empty() {
            unnumbered.push(i);
        } else {
            by_number.entry(&p.number).or_default().push(i);
        }
        by_place.entry(((p.x * 100.0).round() as i64, (p.y * 100.0).round() as i64, p.unit)).or_default().push(i);
        let off = |v: f64| (v / PIN_GRID - (v / PIN_GRID).round()).abs() > 1e-6;
        if !p.hidden && (off(p.x) || off(p.y)) {
            off_grid.push(i);
        }
    }
    let name = |i: usize| {
        let p = &sym.pins[i];
        if p.number.is_empty() { p.name.as_str() } else { p.number.as_str() }
    };
    if !unnumbered.is_empty() && !sym.power {
        let n = unnumbered.len();
        let text = if n == 1 { "One pin has no number, so it cannot reach a pad.".to_string() } else { format!("{n} pins have no number, so they cannot reach a pad.") };
        out.push(issue(Warning, "pin-number", text, unnumbered));
    }
    for (number, pins) in &by_number {
        if pins.len() > 1 && pins.iter().any(|&i| sym.pins[i].name != sym.pins[pins[0]].name) {
            out.push(issue(Error, "pin-duplicate", format!("Pin number {number} is used for {} different pins.", pins.len()), pins.clone()));
        }
    }
    for pins in by_place.values() {
        // Hidden pins stacked under a visible one are a common way to draw many ground pins.
        let visible: Vec<usize> = pins.iter().copied().filter(|&i| !sym.pins[i].hidden).collect();
        if visible.len() > 1 {
            let names: Vec<&str> = visible.iter().map(|&i| name(i)).collect();
            out.push(issue(Warning, "pins-stacked", format!("Pins {} are at the same place.", list(&names)), visible));
        }
    }
    if !off_grid.is_empty() {
        let names: Vec<&str> = off_grid.iter().map(|&i| name(i)).collect();
        let (s, are) = if names.len() == 1 { ("", "is") } else { ("s", "are") };
        out.push(issue(Error, "pin-grid", format!("Pin{s} {} {are} off the grid, so wires cannot reach them exactly.", list(&names)), off_grid));
    }
    for unit in 1..=sym.units {
        if sym.units > 1 && !sym.pins.iter().any(|p| p.unit == unit || p.unit == 0) {
            out.push(issue(Warning, "unit-empty", format!("Unit {unit} has no pins."), vec![]));
        }
    }
    out.sort_by_key(|i| i.severity != Error);
    out
}

//! What to look at before files go to a board house: is the board finished, is its copper what the
//! files say, can the house make it, and can it order the parts.

use std::collections::BTreeMap;

use electura_core::board::{bottom_layer, copper_items, placed_pads, BoardIssue, CopperItem, Shape};
use electura_core::geom::{margin_inside, overlaps_polygon};
use electura_core::netlist::{natural_cmp, Netlist, Severity};
use electura_core::pour::{Area, PouredZone};
use electura_core::{drc, erc, shape, Board, PadKind, Project};
use serde::Serialize;

use crate::plot::Plot;
use crate::preset::{Limits, Preset, Service};

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Errors first. With an error left, the board should not be ordered.
    pub issues: Vec<BoardIssue>,
    pub errors: usize,
    pub warnings: usize,
    /// What the files leave out or change, for the reader to know.
    pub notes: Vec<String>,
}

impl Report {
    fn add(&mut self, severity: Severity, code: &str, message: String, at: Option<[f64; 2]>, items: Vec<String>) {
        self.issues.push(BoardIssue { severity, code: code.into(), message, x: at.map(|p| p[0]), y: at.map(|p| p[1]), layer: None, items });
    }

    pub(crate) fn finish(mut self) -> Report {
        self.issues.sort_by_key(|i| i.severity);
        self.errors = self.issues.iter().filter(|i| i.severity == Severity::Error).count();
        self.warnings = self.issues.len() - self.errors;
        self
    }
}

/// `R1, R2, R3 and 4 more`
pub(crate) fn list(names: &[String], most: usize) -> String {
    let shown = names.iter().take(most).cloned().collect::<Vec<_>>().join(", ");
    match names.len().saturating_sub(most) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Numbers that are too small, of one kind: how many, and the worst.
#[derive(Default)]
struct Small {
    found: Vec<(f64, String, Option<[f64; 2]>, String)>,
}

impl Small {
    /// Note `value` when it is below `limit`; `name` says what it is, `item` is its id.
    fn look(&mut self, value: f64, limit: Option<f64>, name: impl Fn() -> String, at: Option<[f64; 2]>, item: &str) {
        if limit.is_some_and(|l| value < l - 1e-6) {
            self.found.push((value, name(), at, item.to_string()));
        }
    }

    fn report(mut self, out: &mut Report, what: [&str; 2], limit: Option<f64>, house: &str) {
        self.found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (Some((value, name, at, _)), Some(limit)) = (self.found.first(), limit) else { return };
        let message = format!(
            "{} below the {limit} mm {house} makes; the smallest is {name} with {value:.3} mm.",
            count(self.found.len(), &format!("{} is", what[0]), &format!("{} are", what[1]))
        );
        out.add(Severity::Error, "house-limit", message, *at, self.found.iter().map(|f| f.3.clone()).collect());
    }
}

/// Copper of a zone that lies over a shape: inside the outline, and not cleared away by a hole.
fn covers(area: &Area, shape: &Shape) -> bool {
    overlaps_polygon(shape, &area.outline) && !area.holes.iter().any(|h| margin_inside(shape, h) >= -1e-6)
}

/// Zones whose copper touches other nets or leaves the board. This looks at the copper itself, not
/// at how it was made: a second opinion on what is about to be ordered.
fn zones(board: &Board, items: &[CopperItem], holes: &Plot, pours: &[PouredZone], edge: f64, out: &mut Report) {
    let (outline, cutouts) = (shape::outline(board), shape::cutouts(board));
    for zone in pours {
        let layer = board.stackup.copper.get(zone.layer).map_or("?", |l| l.name.as_str());
        let hit = |shape: &Shape| zone.areas.iter().any(|a| covers(a, shape));
        let mut met: Vec<String> = Vec::new();
        let mut at = None;
        for item in items.iter().filter(|i| i.on_layer(zone.layer) && i.net != zone.net && hit(&i.shape)) {
            at = at.or(Some(item.at));
            let name = item.owner.describe();
            let name = if item.net.is_empty() || name.contains("pad") { name } else { format!("{name} on {}", item.net) };
            if !met.contains(&name) {
                met.push(name);
            }
        }
        for h in holes.holes.iter().filter(|h| !h.plated) {
            let [a, b] = h.slot.unwrap_or([h.at, h.at]);
            if hit(&Shape::capsule(a, b, h.d / 2.0)) {
                at = at.or(Some(h.at));
                met.push("an unplated hole".into());
            }
        }
        if !met.is_empty() {
            met.sort_by(|a, b| natural_cmp(a, b));
            met.dedup();
            let message = format!(
                "The copper of the zone on {} ({layer}) covers {} and would short them. Do not order this board.",
                zone.net,
                list(&met, 4)
            );
            out.add(Severity::Error, "zone-short", message, at, vec![zone.zone.clone()]);
        }
        let side = |a: &Area| {
            let n = a.outline.len();
            (0..n).map(|i| Shape::capsule(a.outline[i], a.outline[(i + 1) % n], 0.0)).collect::<Vec<_>>()
        };
        let close = |s: &Shape| {
            outline.len() >= 3 && margin_inside(s, &outline) < edge - 1e-6
                || cutouts.iter().any(|c| overlaps_polygon(&Shape { pts: s.pts.clone(), r: edge }, c))
        };
        if let Some(s) = zone.areas.iter().flat_map(side).find(close) {
            let message = format!("The zone on {} ({layer}) comes closer than {edge:.2} mm to the board edge; its copper would be cut open there. Set the distance to the board edge in the rules of the board to that.", zone.net);
            out.add(Severity::Error, "zone-edge", message, Some(s.pts[0]), vec![zone.zone.clone()]);
        }
    }
}

fn limits(project: &Project, netlist: &Netlist, preset: &Preset, service: &Service, out: &mut Report) {
    let Some(board) = &project.board else { return };
    let house = preset.name.as_str();
    let layers = bottom_layer(board) + 1;
    let l: &Limits = &service.limits;
    if !service.makes(layers) {
        let message = format!("The board has {}; \"{}\" of {house} does not make that. Choose another service.", count(layers, "copper layer", "copper layers"), service.name);
        out.add(Severity::Error, "house-layers", message, None, vec![]);
    }
    let b = shape::bounds(board);
    if b[0].is_finite() {
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        let (short, long) = (w.min(h), w.max(h));
        let sorted = |s: [f64; 2]| [s[0].min(s[1]), s[0].max(s[1])];
        if l.min_size.map(sorted).is_some_and(|m| short < m[0] - 1e-6 || long < m[1] - 1e-6) || l.max_size.map(sorted).is_some_and(|m| short > m[0] + 1e-6 || long > m[1] + 1e-6) {
            let of = |s: Option<[f64; 2]>| s.map_or("?".into(), |s| format!("{} × {} mm", s[0], s[1]));
            let message = format!("The board is {w:.1} × {h:.1} mm; {house} makes {} to {}.", of(l.min_size), of(l.max_size));
            out.add(Severity::Error, "house-size", message, None, vec![]);
        }
    }

    let mut tracks = Small::default();
    for t in &board.tracks {
        tracks.look(t.width, l.track, || format!("a track on {}", t.net), t.pts.first().copied(), &t.id);
    }
    tracks.report(out, ["track", "tracks"], l.track, house);

    let ring_of = |outer: Option<f64>| if layers > 2 { l.ring_inner.or(outer) } else { outer };
    let (via_ring, pad_ring) = (ring_of(l.via_ring), ring_of(l.ring));
    let (mut drills, mut rings) = (Small::default(), Small::default());
    let mut inside = Vec::new();
    for v in &board.vias {
        let name = || format!("a via on {}", v.net);
        drills.look(v.drill, l.via_drill, name, Some([v.x, v.y]), &v.id);
        rings.look((v.diameter - v.drill) / 2.0, via_ring, name, Some([v.x, v.y]), &v.id);
        if v.from.min(v.to) > 0 || v.from.max(v.to) + 1 < layers {
            inside.push(v);
        }
    }
    drills.report(out, ["via hole", "via holes"], l.via_drill, house);
    rings.report(out, ["copper ring of a via", "copper rings of vias"], via_ring, house);
    if let (Some(first), false) = (inside.first(), service.blind_vias == Some(true)) {
        let vias = count(inside.len(), "via does", "vias do");
        let ids = inside.iter().map(|v| v.id.clone()).collect();
        let at = Some([first.x, first.y]);
        match service.blind_vias {
            Some(_) => out.add(Severity::Error, "house-vias", format!("{vias} not go through the whole board; {house} does not make blind or buried vias."), at, ids),
            None => out.add(Severity::Warning, "house-vias", format!("{vias} not go through the whole board. Ask {house} whether they make blind or buried vias before you order."), at, ids),
        }
    }

    let [mut plated, mut unplated, mut slots, mut bare_slots, mut pad_rings] = [(); 5].map(|_| Small::default());
    for p in placed_pads(project, netlist) {
        let Some(d) = p.drill.filter(|_| p.kind != PadKind::Smd) else { continue };
        let name = || format!("{} pad {}", p.reference, p.number);
        let (at, slot) = (Some([p.x, p.y]), p.slot.is_some_and(|s| s > d));
        match (p.kind == PadKind::Through, slot) {
            (true, false) => plated.look(d, l.drill, name, at, &p.reference),
            (true, true) => slots.look(d, l.slot, name, at, &p.reference),
            (false, false) => unplated.look(d, l.unplated_drill, || format!("a hole of {}", p.reference), at, &p.reference),
            (false, true) => bare_slots.look(d, l.unplated_slot, || format!("a slot of {}", p.reference), at, &p.reference),
        }
        if p.kind == PadKind::Through && p.shape != electura_core::PadShape::Polygon {
            // Across the narrow side of the pad the hole is `d` wide, slot or not.
            pad_rings.look((p.w.min(p.h) - d) / 2.0, pad_ring, name, at, &p.reference);
        }
    }
    plated.report(out, ["hole of a component", "holes of components"], l.drill, house);
    slots.report(out, ["plated slot", "plated slots"], l.slot, house);
    unplated.report(out, ["unplated hole", "unplated holes"], l.unplated_drill, house);
    bare_slots.report(out, ["unplated slot", "unplated slots"], l.unplated_slot, house);
    pad_rings.report(out, ["copper ring of a pad", "copper rings of pads"], pad_ring, house);

    // The check of the board looks at the tool its own rules have.
    if let Some(tool) = l.unplated_slot.filter(|t| *t > board.rules.cutter.unwrap_or(shape::CUTTER) + 1e-6) {
        for i in drc::cutout_corners(board, tool) {
            out.add(Severity::Warning, "house-limit", format!("{house}: {}", i.message), i.x.zip(i.y).map(|(x, y)| [x, y]), vec![]);
        }
    }

    // Distances need the whole check once more, but only where the board's own rules ask for less
    // than the house does.
    let rules = &board.rules;
    let tightest = rules.classes.values().filter_map(|c| c.clearance).fold(rules.clearance, f64::min);
    let need = l.clearance.filter(|c| tightest < c - 1e-6);
    let edge = if layers > 2 { l.edge_inner.or(l.edge) } else { l.edge };
    let need_edge = edge.filter(|e| rules.edge_clearance < e - 1e-6);
    if need.is_some() || need_edge.is_some() {
        let mut strict = project.clone();
        if let Some(b) = &mut strict.board {
            b.rules.clearance = l.clearance.unwrap_or(0.0);
            b.rules.edge_clearance = edge.unwrap_or(0.0);
            b.rules.classes.values_mut().for_each(|c| c.clearance = None);
        }
        for i in drc::check_with(&strict, netlist).issues {
            if i.code == "clearance" && need.is_some() || i.code == "edge-clearance" && need_edge.is_some() {
                out.issues.push(BoardIssue { code: "house-limit".into(), message: format!("Too close for {house}: {}", i.message), ..i });
            }
        }
    }
}

/// Whether a number looks like the house's own: `C#` is a C followed by digits.
fn looks_like(number: &str, pattern: &str) -> bool {
    let (before, after) = pattern.split_once('#').unwrap_or((pattern, ""));
    let middle = number.trim().strip_prefix(before).and_then(|n| n.strip_suffix(after));
    middle.is_some_and(|m| !m.is_empty() && m.bytes().all(|b| b.is_ascii_digit()))
}

fn parts(project: &Project, netlist: &Netlist, preset: &Preset, out: &mut Report) {
    let order = &preset.order_numbers;
    let (mut without, mut odd) = (Vec::new(), Vec::new());
    for c in netlist.components.iter().filter(|c| !c.dnp && !c.reference.starts_with('#')) {
        let numbers: Vec<&str> = order.fields.iter().filter_map(|f| c.props.get(f)).map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
        match (&order.pattern, numbers.first()) {
            (_, None) => without.push(c.reference.clone()),
            (Some(p), Some(n)) if !looks_like(n, p) => odd.push(format!("{} ({n})", c.reference)),
            _ => {}
        }
    }
    without.sort_by(|a, b| natural_cmp(a, b));
    if !without.is_empty() {
        let message = format!("{} without {} {}: {}. This matters only when you have the board assembled.", count(without.len(), "part", "parts"), if order.label.starts_with("LCSC") { "an" } else { "a" }, order.label, list(&without, 8));
        out.add(Severity::Warning, "no-order-number", message, None, without);
    }
    if !odd.is_empty() {
        out.add(Severity::Warning, "odd-order-number", format!("This does not look like an {}: {}.", order.label, list(&odd, 8)), None, vec![]);
    }
    // The same name twice makes the lists contradict each other.
    let on_board = project.board.iter().flat_map(|b| &b.components);
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    on_board.for_each(|c| *seen.entry(&c.reference).or_default() += 1);
    let twice: Vec<String> = seen.iter().filter(|(_, n)| **n > 1).map(|(r, _)| r.to_string()).collect();
    if !twice.is_empty() {
        out.add(Severity::Error, "same-name", format!("More than one component is called {}.", list(&twice, 8)), None, twice);
    }
}

/// Everything that should be known before the files leave.
pub fn check(project: &Project, netlist: &Netlist, plot: &Plot, pours: &[PouredZone], preset: &Preset, service: &Service) -> Report {
    let mut out = Report::default();
    let Some(board) = &project.board else {
        out.add(Severity::Error, "no-board", "The project has no board yet.".into(), None, vec![]);
        return out.finish();
    };
    if board.outline.len() < 3 {
        out.add(Severity::Error, "no-outline", "The board has no outline: nobody can tell where to cut it.".into(), None, vec![]);
    }
    let report = drc::check_with(project, netlist);
    let mut open: BTreeMap<&str, usize> = BTreeMap::new();
    for a in &report.ratsnest.airwires {
        *open.entry(&a.net).or_default() += 1;
    }
    if !open.is_empty() {
        let mut nets: Vec<_> = open.iter().collect();
        nets.sort_by(|a, b| b.1.cmp(a.1).then_with(|| natural_cmp(a.0, b.0)));
        let names: Vec<String> = nets.iter().map(|(n, c)| if **c > 1 { format!("{n} ({c})") } else { n.to_string() }).collect();
        let total: usize = open.values().sum();
        out.add(Severity::Error, "open-connections", format!("{} not routed yet: {}.", count(total, "connection is", "connections are"), list(&names, 6)), None, vec![]);
    }
    out.issues.extend(report.issues.iter().filter(|i| i.severity == Severity::Error && !matches!(i.code.as_str(), "unrouted" | "no-outline")).cloned());
    if report.warnings > 0 {
        let message = format!("The design rule check has {}; see the list below the board.", count(report.warnings, "warning", "warnings"));
        out.add(Severity::Warning, "drc-warnings", message, None, vec![]);
    }
    let schematic = erc::check(project);
    if schematic.errors > 0 {
        let message = format!("The electrical check of the schematic has {}; the board copies them.", count(schematic.errors, "error", "errors"));
        out.add(Severity::Warning, "erc-errors", message, None, vec![]);
    }
    let l = &service.limits;
    let edge = if bottom_layer(board) > 1 { l.edge_inner.or(l.edge) } else { l.edge };
    zones(board, &copper_items(project, netlist), plot, pours, edge.unwrap_or(0.0).max(board.rules.edge_clearance), &mut out);
    limits(project, netlist, preset, service, &mut out);
    parts(project, netlist, preset, &mut out);

    let left_out: Vec<String> = netlist.components.iter().filter(|c| c.dnp).map(|c| c.reference.clone()).collect();
    if !left_out.is_empty() {
        out.notes.push(format!("Not fitted, and so not in the parts list and the placement file: {}.", list(&left_out, 12)));
    }
    if !plot.unnamed.is_empty() {
        out.notes.push(format!("No room on the silkscreen for the {} of {}.", if plot.unnamed.len() == 1 { "name" } else { "names" }, list(&plot.unnamed, 12)));
    }
    out.finish()
}

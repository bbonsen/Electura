//! Design rule check of the board.
//!
//! Like the electrical rule check, every finding says in plain words what is wrong, names the
//! items and the numbers, and points at a place on the board. The rule codes are stable:
//!
//! | code | severity | what |
//! |---|---|---|
//! | `short` | error | copper of two different nets touches |
//! | `clearance` | error | copper of different nets closer than the clearance rule |
//! | `clearance-footprint` | warning | pads inside one footprint closer than the rule |
//! | `track-width` | error | track narrower than the board minimum |
//! | `track-width-class` | warning | track narrower than its net class asks for |
//! | `via-size` | error | via not larger than its drill |
//! | `drill-size` | error | via or pad drill below the minimum |
//! | `annular-ring` | error | copper ring around a drill too narrow |
//! | `edge-clearance` | error | copper too close to the board edge or a cut-out, or outside the board |
//! | `cutout` | error | cut-out that crosses the board edge or another cut-out, or lies outside |
//! | `cutout-corner` | warning | inner corner of a cut-out that is sharper than the milling tool leaves it, or a cut-out narrower than the tool |
//! | `hole-clearance` | error | two holes too close to each other (warning inside one footprint) |
//! | `hole-copper` | error | copper too close to a hole it does not belong to (warning inside one footprint) |
//! | `keepout` | error | track, via or component in an area that is kept free of it |
//! | `silk-over-pad` | warning | silkscreen on, or too close to, a pad |
//! | `outside-board` | error | component not fully on the board |
//! | `no-outline` | warning | copper but no board outline |
//! | `component-overlap` | error | two components on one side overlap |
//! | `component-clearance` | warning | two components closer than the rule |
//! | `unrouted` | error | a connection that is not routed yet |
//! | `zone-empty` | warning | zone that gets no copper |
//! | `zone-overlap` | warning | zones of different nets overlap and none has priority |
//! | `thermal` | warning | pad joined to its zone by a single thermal bridge |
//! | `length` | warning | net that is to have the length of others, and is longer or shorter |
//! | `net-unknown` | warning | track, via or zone on a net the schematic does not have |
//! | `track-dangling` | warning | track end that connects to nothing |
//! | `footprint-missing` | error | component whose footprint is not in the project |
//! | `pad-missing` | error | schematic pin without a pad in the footprint |
//! | `not-placed` | warning | schematic component that is not on the board |
//! | `not-in-schematic` | warning | board component the schematic does not have |
//! | `layer-unknown` | error | track, via or zone on a layer the stackup does not have |
//!
//! Zones are checked with the copper they really get, see [`crate::pour`]. Components that do not
//! come from the schematic ([`BoardComponent::free`]) are not held against it, nor are those the
//! layout leaves out on purpose ([`Board::omitted`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Serialize;

use crate::board::{bottom_layer, component_outline, copper_items, placed_pads, rules_for, BoardIssue, CopperItem, Owner, PlacedPad, Shape};
use crate::connectivity::{self, Ratsnest, TOUCH};
use crate::geom::{box_gap, centroid, clearance, closest_on_segment, closest_points, convex_pieces, margin_inside, overlaps_polygon, point_in_polygon, points_box, segment_closest, Grid};
use crate::lengths;
use crate::model::*;
use crate::netlist::{natural_cmp, Netlist, Severity};
use crate::pour::{self, pour_with, Hole, Near, Poured, PouredZone};
use crate::shape;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DrcReport {
    /// Errors first, then by rule code and position.
    pub issues: Vec<BoardIssue>,
    pub errors: usize,
    pub warnings: usize,
    pub ratsnest: Ratsnest,
}

/// Run the design rule check on the project's board. A project without a board has nothing to
/// check and gives an empty report.
pub fn check(project: &Project) -> DrcReport {
    if project.board.is_none() {
        return DrcReport::default();
    }
    check_with(project, &crate::netlist::netlist(project))
}

/// [`check`] for a netlist that is already at hand.
pub fn check_with(project: &Project, netlist: &Netlist) -> DrcReport {
    check_and_pour(project, netlist).0
}

/// [`check_with`], and the copper of the zones, which the check needs anyway: what
/// [`pour::pour`] would give, without computing it twice.
pub fn check_and_pour(project: &Project, netlist: &Netlist) -> (DrcReport, Vec<PouredZone>) {
    let Some(board) = &project.board else { return Default::default() };
    let mut out = Vec::new();
    let items = copper_items(project, netlist);
    let pads = placed_pads(project, netlist);

    // One grid serves every search for neighbours: boxes grown by half the largest clearance, so
    // that any two items that could violate a rule come out as a pair.
    let rules = &board.rules;
    let widest = rules.classes.values().filter_map(|c| c.clearance).fold(rules.clearance, f64::max).max(0.0);
    let boxes: Vec<[f64; 4]> = items.iter().map(|i| i.shape.bbox()).collect();
    let grid = Grid::new(&boxes, widest / 2.0 + TOUCH);
    let pairs = grid.pairs();
    let entities = entities(&items);

    schematic_match(project, board, netlist, &mut out);
    nets_and_layers(board, netlist, &mut out);
    sizes(board, &pads, &mut out);
    // Pins that nothing is wired to still get a net of their own from the netlist; to the reader
    // of a message such a pad is simply not connected.
    let lone: BTreeSet<&str> = netlist.nets.iter().filter(|n| !n.named && n.nodes.len() <= 1).map(|n| n.name.as_str()).collect();
    copper_gaps(board, &items, &boxes, &pairs, &entities, &lone, &mut out);
    board_edge(project, board, &items, &entities, &mut out);
    component_spacing(project, board, &mut out);
    let holes = pour::holes(board, &pads);
    hole_spacing(rules, &holes, &mut out);
    copper_at_holes(board, &items, &boxes, &entities, &holes, &mut out);
    silk_on_pads(project, board, &pads, &mut out);
    keepouts(project, board, &mut out);
    let poured = pour_with(project, &items, &pads);
    let near: Vec<Near> = poured.fills.iter().map(|f| Near::new(&f.pieces)).collect();
    zones(board, &items, &boxes, &poured, &near, &mut out);
    dangling_tracks(board, &items, &grid, &entities, &near, &mut out);

    let (ratsnest, ends) = connectivity::solve(&items, &pairs, &poured);
    for (wire, ids) in ratsnest.airwires.iter().zip(ends) {
        let mid = [(wire.from[0] + wire.to[0]) / 2.0, (wire.from[1] + wire.to[1]) / 2.0];
        out.push(issue(
            Severity::Error,
            "unrouted",
            format!("{}: {} and {} are not connected yet.", wire.net, wire.from_item, wire.to_item),
            Some(mid),
            (wire.from_layer == wire.to_layer).then_some(wire.from_layer),
            ids.to_vec(),
        ));
    }

    unequal_lengths(board, &pads, &ratsnest, &mut out);

    let place = |v: Option<f64>| v.unwrap_or(f64::NEG_INFINITY);
    out.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| a.code.cmp(&b.code))
            .then_with(|| place(a.x).total_cmp(&place(b.x)))
            .then_with(|| place(a.y).total_cmp(&place(b.y)))
            .then_with(|| natural_cmp(&a.message, &b.message))
    });
    let report = DrcReport {
        errors: out.iter().filter(|i| i.severity == Severity::Error).count(),
        warnings: out.iter().filter(|i| i.severity == Severity::Warning).count(),
        issues: out,
        ratsnest,
    };
    (report, poured.zones(project))
}

// ---------------------------------------------------------------------------------------------
// Helpers

fn issue(severity: Severity, code: &str, message: String, at: Option<[f64; 2]>, layer: Option<usize>, mut items: Vec<String>) -> BoardIssue {
    items.dedup();
    // Whole nanometres keep the numbers in the report readable.
    let round = |v: f64| (v * 1e6).round() / 1e6 + 0.0;
    BoardIssue { severity, code: code.to_string(), message, x: at.map(|p| round(p[0])), y: at.map(|p| round(p[1])), layer, items }
}

/// A length and the rule it is held against, written with as few decimals as still tell them
/// apart ("0.20 mm ... the rule is 0.20 mm" would help nobody).
fn mm_pair(value: f64, rule: f64) -> (String, String) {
    let mut digits = 2;
    loop {
        let (a, b) = (format!("{value:.digits$}"), format!("{rule:.digits$}"));
        if a != b || digits >= 4 {
            return (a, b);
        }
        digits += 1;
    }
}

/// How a message names a piece of copper: `R1 pad 2`, `Track on GND`, `a via on +5V`.
fn label(item: &CopperItem, first: bool) -> String {
    let what = match item.owner {
        Owner::Pad { .. } => return item.owner.describe(),
        Owner::Track { .. } => "track",
        Owner::Via { .. } => "via",
    };
    let net = if item.net.is_empty() { "without a net".to_string() } else { format!("on {}", item.net) };
    if first {
        format!("{}{} {net}", what[..1].to_uppercase(), &what[1..])
    } else {
        format!("a {what} {net}")
    }
}

/// Tracks first, then vias, then pads: "Track on GND is 0.12 mm from R1 pad 2".
fn rank(item: &CopperItem) -> u8 {
    match item.owner {
        Owner::Track { .. } => 0,
        Owner::Via { .. } => 1,
        Owner::Pad { .. } => 2,
    }
}

/// Per copper item, the first item of the thing it belongs to: all segments of a track are one
/// thing, and so are the pads of a component that share a number. Findings are counted per pair
/// of things, so that two long tracks side by side give one finding rather than one per segment.
fn entities(items: &[CopperItem]) -> Vec<usize> {
    let mut pads: HashMap<(&str, &str), usize> = HashMap::new();
    let mut out: Vec<usize> = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let e = match &item.owner {
            Owner::Pad { reference, number } => *pads.entry((reference.as_str(), number.as_str())).or_insert(i),
            Owner::Track { segment, .. } if *segment > 0 && i > 0 => out[i - 1],
            _ => i,
        };
        out.push(e);
    }
    out
}

fn pad_reference(item: &CopperItem) -> Option<&str> {
    match &item.owner {
        Owner::Pad { reference, .. } => Some(reference),
        _ => None,
    }
}

fn pad_number(item: &CopperItem) -> &str {
    match &item.owner {
        Owner::Pad { number, .. } => number,
        _ => "",
    }
}

// ---------------------------------------------------------------------------------------------
// The board against the schematic

fn schematic_match(project: &Project, board: &Board, netlist: &Netlist, out: &mut Vec<BoardIssue>) {
    let known: BTreeSet<&str> = netlist.components.iter().map(|c| c.reference.as_str()).collect();
    let mut placed: BTreeMap<&str, &BoardComponent> = BTreeMap::new();
    for comp in &board.components {
        placed.entry(comp.reference.as_str()).or_insert(comp);
        let at = Some([comp.x, comp.y]);
        if !project.footprints.contains_key(&comp.footprint) {
            out.push(issue(
                Severity::Error,
                "footprint-missing",
                format!("{} uses footprint '{}', which is not in the project. Assign a footprint and update the board.", comp.reference, comp.footprint),
                at,
                None,
                vec![comp.reference.clone()],
            ));
        }
        if !comp.free && !known.contains(comp.reference.as_str()) {
            out.push(issue(
                Severity::Warning,
                "not-in-schematic",
                format!("{} is on the board but not in the schematic. Update the board from the schematic, or remove it.", comp.reference),
                at,
                None,
                vec![comp.reference.clone()],
            ));
        }
    }
    for c in &netlist.components {
        if !c.reference.contains('?') && !c.footprint.trim().is_empty() && !placed.contains_key(c.reference.as_str()) && !board.leaves_out(c) {
            out.push(issue(
                Severity::Warning,
                "not-placed",
                format!("{} is in the schematic but not on the board. Update the board from the schematic.", c.reference),
                None,
                None,
                vec![c.reference.clone()],
            ));
        }
    }
    let mut seen: BTreeSet<(&str, &str)> = BTreeSet::new();
    for node in netlist.nets.iter().flat_map(|n| &n.nodes) {
        let Some(comp) = placed.get(node.reference.as_str()) else { continue };
        let Some(fp) = project.footprints.get(&comp.footprint) else { continue };
        if fp.pads.iter().any(|p| p.number == node.pin) || !seen.insert((node.reference.as_str(), node.pin.as_str())) {
            continue;
        }
        out.push(issue(
            Severity::Error,
            "pad-missing",
            format!(
                "{} pin {} has no pad {} in footprint '{}'. Pick a footprint that matches the symbol, or correct the pin numbers.",
                node.reference, node.pin, node.pin, fp.name
            ),
            Some([comp.x, comp.y]),
            None,
            vec![comp.reference.clone()],
        ));
    }
}

fn nets_and_layers(board: &Board, netlist: &Netlist, out: &mut Vec<BoardIssue>) {
    let nets: BTreeSet<&str> = netlist.nets.iter().map(|n| n.name.as_str()).collect();
    let layers = board.stackup.copper.len();
    let net = |what: &str, name: &str, at: Option<[f64; 2]>, layer: usize, id: &str, out: &mut Vec<BoardIssue>| {
        if nets.contains(name) {
            return;
        }
        let message = if name.is_empty() {
            format!("A {what} has no net. Give it a net or delete it.")
        } else {
            format!("A {what} is on net '{name}', which is not in the schematic. Give it an existing net or delete it.")
        };
        out.push(issue(Severity::Warning, "net-unknown", message, at, (layer < layers).then_some(layer), vec![id.to_string()]));
    };
    let unknown_layer = |what: &str, name: &str, at: Option<[f64; 2]>, layer: usize, id: &str, out: &mut Vec<BoardIssue>| {
        if layer < layers {
            return;
        }
        let on = if name.is_empty() { String::new() } else { format!(" on {name}") };
        let have = if layers == 1 { "1 copper layer".to_string() } else { format!("{layers} copper layers") };
        out.push(issue(
            Severity::Error,
            "layer-unknown",
            format!("A {what}{on} is on copper layer {}, but the board has {have}. Move it to an existing layer.", layer + 1),
            at,
            None,
            vec![id.to_string()],
        ));
    };
    for t in &board.tracks {
        let at = t.pts.first().copied();
        net("track", &t.net, at, t.layer, &t.id, out);
        unknown_layer("track", &t.net, at, t.layer, &t.id, out);
    }
    for v in &board.vias {
        let at = Some([v.x, v.y]);
        net("via", &v.net, at, v.from.min(v.to), &v.id, out);
        unknown_layer("via", &v.net, at, v.from.max(v.to), &v.id, out);
    }
    for z in &board.zones {
        let at = (!z.outline.is_empty()).then(|| centroid(&z.outline));
        net("zone", &z.net, at, z.layer, &z.id, out);
        unknown_layer("zone", &z.net, at, z.layer, &z.id, out);
    }
}

// ---------------------------------------------------------------------------------------------
// Widths, drills and rings

fn sizes(board: &Board, pads: &[PlacedPad], out: &mut Vec<BoardIssue>) {
    let rules = &board.rules;
    let layers = board.stackup.copper.len();
    for t in board.tracks.iter().filter(|t| t.pts.len() >= 2) {
        let at = Some([(t.pts[0][0] + t.pts[1][0]) / 2.0, (t.pts[0][1] + t.pts[1][1]) / 2.0]);
        let layer = (t.layer < layers).then_some(t.layer);
        let on = if t.net.is_empty() { String::new() } else { format!(" on {}", t.net) };
        if t.width < rules.min_track_width - TOUCH {
            let (w, min) = mm_pair(t.width, rules.min_track_width);
            out.push(issue(
                Severity::Error,
                "track-width",
                format!("A track{on} is {w} mm wide; the minimum is {min} mm."),
                at,
                layer,
                vec![t.id.clone()],
            ));
            continue;
        }
        // Only a class that sets a width asks for one; the board's default width is a default.
        let class = rules_for(rules, &t.net).class;
        if let Some(want) = rules.classes.get(&class).and_then(|c| c.track_width) {
            if t.width < want - TOUCH {
                let (w, want) = mm_pair(t.width, want);
                out.push(issue(
                    Severity::Warning,
                    "track-width-class",
                    format!("A track{on} is {w} mm wide; net class {class} asks for {want} mm."),
                    at,
                    layer,
                    vec![t.id.clone()],
                ));
            }
        }
    }

    for v in &board.vias {
        let at = Some([v.x, v.y]);
        let on = if v.net.is_empty() { String::new() } else { format!(" on {}", v.net) };
        if v.drill < rules.min_drill - TOUCH {
            let (d, min) = mm_pair(v.drill, rules.min_drill);
            out.push(issue(
                Severity::Error,
                "drill-size",
                format!("A via{on} has a {d} mm drill; the minimum is {min} mm."),
                at,
                None,
                vec![v.id.clone()],
            ));
        }
        if v.diameter <= v.drill + TOUCH {
            out.push(issue(
                Severity::Error,
                "via-size",
                format!("A via{on} is {:.2} mm across with a {:.2} mm drill: no copper is left around the hole. Make it larger than its drill.", v.diameter, v.drill),
                at,
                None,
                vec![v.id.clone()],
            ));
        } else if (v.diameter - v.drill) / 2.0 < rules.min_annular_ring - TOUCH {
            let (ring, min) = mm_pair((v.diameter - v.drill) / 2.0, rules.min_annular_ring);
            out.push(issue(
                Severity::Error,
                "annular-ring",
                format!("A via{on} has a copper ring of {ring} mm around its drill; the minimum is {min} mm."),
                at,
                None,
                vec![v.id.clone()],
            ));
        }
    }

    // Drills and rings of pads belong to the footprint: one finding per component, at its worst
    // pad, rather than one per pad.
    struct Worst<'a> {
        value: f64,
        pad: &'a PlacedPad,
        count: usize,
    }
    fn note<'a>(map: &mut BTreeMap<&'a str, Worst<'a>>, pad: &'a PlacedPad, value: f64) {
        let w = map.entry(pad.reference.as_str()).or_insert(Worst { value: f64::INFINITY, pad, count: 0 });
        w.count += 1;
        if value < w.value - TOUCH {
            w.value = value;
            w.pad = pad;
        }
    }
    let mut drills: BTreeMap<&str, Worst> = BTreeMap::new();
    let mut rings: BTreeMap<&str, Worst> = BTreeMap::new();
    for pad in pads {
        let Some(drill) = pad.drill else { continue };
        if pad.kind == PadKind::Smd {
            continue;
        }
        if drill < rules.min_drill - TOUCH {
            note(&mut drills, pad, drill);
        }
        if pad.kind == PadKind::Through {
            let mut ring = (pad.w.min(pad.h) - drill) / 2.0;
            if let Some(slot) = pad.slot.filter(|s| *s > drill) {
                ring = ring.min((pad.w.max(pad.h) - slot) / 2.0);
            }
            if pad.shape == PadShape::Polygon {
                // The hole is at the pad's position; the ring ends where the nearest outline does.
                ring = pad.polygons.iter().map(|poly| margin_inside(&Shape::circle(0.0, 0.0, drill / 2.0), poly)).fold(f64::NEG_INFINITY, f64::max);
            }
            if ring < rules.min_annular_ring - TOUCH {
                note(&mut rings, pad, ring);
            }
        }
    }
    let more = |count: usize| match count {
        1 => String::new(),
        2 => " (1 more pad of it likewise)".to_string(),
        n => format!(" ({} more pads of it likewise)", n - 1),
    };
    for w in drills.values() {
        let (d, min) = mm_pair(w.value, rules.min_drill);
        out.push(issue(
            Severity::Error,
            "drill-size",
            format!("{} pad {} has a {d} mm drill; the minimum is {min} mm{}.", w.pad.reference, w.pad.number, more(w.count)),
            Some([w.pad.x, w.pad.y]),
            None,
            vec![w.pad.reference.clone()],
        ));
    }
    for w in rings.values() {
        let (ring, min) = mm_pair(w.value, rules.min_annular_ring);
        out.push(issue(
            Severity::Error,
            "annular-ring",
            format!(
                "{} pad {} has a copper ring of {ring} mm around its drill; the minimum is {min} mm{}.",
                w.pad.reference,
                w.pad.number,
                more(w.count)
            ),
            Some([w.pad.x, w.pad.y]),
            None,
            vec![w.pad.reference.clone()],
        ));
    }
}

// ---------------------------------------------------------------------------------------------
// Shorts and clearance

/// The closest approach of two things: the gap, the rule, and the two copper items it is between.
#[derive(Clone, Copy)]
struct Gap {
    gap: f64,
    rule: f64,
    a: usize,
    b: usize,
}

fn copper_gaps(
    board: &Board,
    items: &[CopperItem],
    boxes: &[[f64; 4]],
    pairs: &[(usize, usize)],
    entities: &[usize],
    lone: &BTreeSet<&str>,
    out: &mut Vec<BoardIssue>,
) {
    // Nets by number (0 = no net) and the clearance each asks for.
    let mut numbers: HashMap<&str, usize> = HashMap::new();
    let mut rule: Vec<f64> = Vec::new();
    let mut class: Vec<String> = Vec::new();
    numbers.insert("", 0);
    let r = rules_for(&board.rules, "");
    rule.push(r.clearance);
    class.push(r.class);
    let net: Vec<usize> = items
        .iter()
        .map(|item| {
            *numbers.entry(item.net.as_str()).or_insert_with(|| {
                let r = rules_for(&board.rules, &item.net);
                rule.push(r.clearance);
                class.push(r.class);
                rule.len() - 1
            })
        })
        .collect();

    // Within a differential pair the gap of the pair counts, where that is smaller.
    let mut pairs_of: HashMap<(usize, usize), f64> = HashMap::new();
    for p in &board.rules.pairs {
        if let (Some(&a), Some(&b)) = (numbers.get(p.nets[0].as_str()), numbers.get(p.nets[1].as_str())) {
            pairs_of.entry((a.min(b), a.max(b))).or_insert(p.gap.max(0.0));
        }
    }

    // The closest approach per pair of things. Equal gaps (within a nanometre) keep the first one
    // found, so that the finding does not hop between equally bad places.
    let mut worst: HashMap<(usize, usize), Gap> = HashMap::new();
    // Per component: its closest pair of pads, and how many pairs are too close.
    type PadGaps = (Gap, BTreeSet<(usize, usize)>);
    let mut in_footprint: BTreeMap<&str, PadGaps> = BTreeMap::new();
    for &(i, j) in pairs {
        let (a, b) = (&items[i], &items[j]);
        if entities[i] == entities[j] || (net[i] != 0 && net[i] == net[j]) || !a.shares_layer(b) {
            continue;
        }
        let required = match pairs_of.get(&(net[i].min(net[j]), net[i].max(net[j]))) {
            Some(gap) => rule[net[i]].max(rule[net[j]]).min(*gap),
            None => rule[net[i]].max(rule[net[j]]),
        };
        if box_gap(&boxes[i], &boxes[j]) > required.max(TOUCH) {
            continue;
        }
        let gap = clearance(&a.shape, &b.shape);
        if gap > TOUCH && gap >= required - TOUCH {
            continue;
        }
        let found = Gap { gap, rule: required, a: i, b: j };
        let same_component = pad_reference(a).is_some() && pad_reference(a) == pad_reference(b);
        // Pads of one footprint cannot be moved apart; only a real short between two nets is
        // an error there.
        if same_component && (gap > TOUCH || net[i] == 0 || net[j] == 0) {
            let entry = in_footprint.entry(pad_reference(a).unwrap_or_default()).or_insert_with(|| (found, BTreeSet::new()));
            entry.1.insert((entities[i].min(entities[j]), entities[i].max(entities[j])));
            if gap < entry.0.gap - TOUCH {
                entry.0 = found;
            }
            continue;
        }
        let key = (entities[i].min(entities[j]), entities[i].max(entities[j]));
        let entry = worst.entry(key).or_insert(found);
        if gap < entry.gap - TOUCH {
            *entry = found;
        }
    }

    for g in worst.values() {
        // Name the track or via first, then by the order on the board.
        let (i, j) = if (rank(&items[g.b]), g.b) < (rank(&items[g.a]), g.a) { (g.b, g.a) } else { (g.a, g.b) };
        let (a, b) = (&items[i], &items[j]);
        let (pa, pb) = closest_points(&a.shape, &b.shape);
        let at = Some([(pa[0] + pb[0]) / 2.0, (pa[1] + pb[1]) / 2.0]);
        let layer = Some(a.first_layer.max(b.first_layer));
        let ids = vec![a.owner.item().to_string(), b.owner.item().to_string()];
        if g.gap <= TOUCH {
            let loose = |item: &CopperItem| item.net.is_empty() || lone.contains(item.net.as_str());
            let message = match (loose(a), loose(b)) {
                (false, false) => format!(
                    "{} touches {}: nets {} and {} are shorted. Move them apart.",
                    label(a, true),
                    label(b, false),
                    a.net,
                    b.net
                ),
                (true, true) => format!("{} touches {}. Move them apart.", label(a, true), label(b, false)),
                (a_free, _) => {
                    let (free, wired) = if a_free { (a, b) } else { (b, a) };
                    if matches!(free.owner, Owner::Pad { .. }) {
                        format!(
                            "{} touches {}, which is not connected in the schematic. Move them apart, or connect the pad to {} in the schematic.",
                            label(wired, true),
                            label(free, false),
                            wired.net
                        )
                    } else {
                        format!("{} touches {}. Give it the net {} or move it away.", label(free, true), label(wired, false), wired.net)
                    }
                }
            };
            out.push(issue(Severity::Error, "short", message, at, layer, ids));
        } else {
            let (gap, rule_text) = mm_pair(g.gap, g.rule);
            // Say where a rule comes from when it is not the board's own.
            let strict = if rule[net[i]] >= rule[net[j]] { &class[net[i]] } else { &class[net[j]] };
            let rule_part = if g.rule < rule[net[i]].max(rule[net[j]]) {
                format!("the pair asks for {rule_text} mm")
            } else if strict.is_empty() { format!("the rule is {rule_text} mm") } else { format!("net class {strict} asks for {rule_text} mm") };
            out.push(issue(
                Severity::Error,
                "clearance",
                format!("{} is {gap} mm from {}; {rule_part}.", label(a, true), label(b, false)),
                at,
                layer,
                ids,
            ));
        }
    }

    for (reference, (g, pairs)) in &in_footprint {
        let (a, b) = (&items[g.a], &items[g.b]);
        let (pa, pb) = closest_points(&a.shape, &b.shape);
        let more = match pairs.len() {
            1 => String::new(),
            2 => " (so is 1 more pair of its pads)".to_string(),
            n => format!(" (so are {} more pairs of its pads)", n - 1),
        };
        let message = if g.gap <= TOUCH {
            format!(
                "{reference}: pads {} and {} touch{more}. The footprint joins them; check that this is intended.",
                pad_number(a),
                pad_number(b)
            )
        } else {
            let (gap, rule_text) = mm_pair(g.gap, g.rule);
            format!(
                "{reference}: pads {} and {} are {gap} mm apart; the rule is {rule_text} mm{more}. The footprint is finer than the rule allows: lower the clearance or choose another footprint.",
                pad_number(a),
                pad_number(b)
            )
        };
        out.push(issue(
            Severity::Warning,
            "clearance-footprint",
            message,
            Some([(pa[0] + pb[0]) / 2.0, (pa[1] + pb[1]) / 2.0]),
            Some(a.first_layer.max(b.first_layer)),
            vec![reference.to_string()],
        ));
    }
}

// ---------------------------------------------------------------------------------------------
// Lengths

/// Nets that are to be equally long. One that is not routed completely has no length to speak of yet.
fn unequal_lengths(board: &Board, pads: &[PlacedPad], ratsnest: &Ratsnest, out: &mut Vec<BoardIssue>) {
    let routed = |net: &str| ratsnest.nets.iter().any(|n| n.name == net && n.islands == 1);
    for (rule, found) in board.rules.lengths.iter().zip(lengths::matched(board, pads)) {
        // Without a target the longest net sets it, which only counts when all are there.
        let whole = rule.target.is_some() || rule.nets.iter().all(|n| routed(n));
        for n in found.nets.iter().filter(|n| whole && !n.ok && routed(&n.net)) {
            let track = board.tracks.iter().filter(|t| t.net == n.net && t.pts.len() >= 2).max_by(|a, b| lengths::along(&a.pts).total_cmp(&lengths::along(&b.pts)));
            let at = track.map(|t| centroid(&t.pts[..2]));
            let how = if n.off < 0.0 { "shorter" } else { "longer" };
            out.push(issue(
                Severity::Warning,
                "length",
                format!("{} is {:.2} mm {how} than the {:.2} mm asked for; {:.2} mm are allowed.", n.net, n.off.abs(), found.target, found.tolerance),
                at,
                track.map(|t| t.layer),
                track.map(|t| vec![t.id.clone()]).unwrap_or_default(),
            ));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The board edge

fn board_edge(project: &Project, board: &Board, items: &[CopperItem], entities: &[usize], out: &mut Vec<BoardIssue>) {
    let outline = &*shape::outline(board);
    cutouts(board, items, entities, out);
    if outline.len() < 3 {
        if !items.is_empty() {
            out.push(issue(
                Severity::Warning,
                "no-outline",
                "The board has no outline. Draw one, so that copper and components can be checked against the board edge.".to_string(),
                None,
                None,
                Vec::new(),
            ));
        }
        return;
    }
    let rule = board.rules.edge_clearance.max(0.0);
    let bottom = bottom_layer(board);
    let on_outline = |p: [f64; 2]| {
        let mut best = (f64::INFINITY, p);
        for k in 0..outline.len() {
            let q = closest_on_segment(p, outline[k], outline[(k + 1) % outline.len()]);
            let d = (q[0] - p[0]).hypot(q[1] - p[1]);
            if d < best.0 {
                best = (d, q);
            }
        }
        best.1
    };

    // Components that are not fully on the board.
    let mut off_board: BTreeSet<&str> = BTreeSet::new();
    for comp in &board.components {
        let Some(corners) = project.footprints.get(&comp.footprint).and_then(|fp| component_outline(comp, fp)) else { continue };
        let area = Shape { pts: corners.to_vec(), r: 0.0 };
        let margin = margin_inside(&area, outline);
        if margin >= -TOUCH {
            continue;
        }
        off_board.insert(comp.reference.as_str());
        let centre = centroid(&corners);
        let (message, at) = if overlaps_polygon(&area, outline) {
            (format!("{} reaches {:.2} mm over the board edge. Move it fully onto the board.", comp.reference, -margin), on_outline(centre))
        } else {
            (format!("{} is outside the board outline. Move it onto the board.", comp.reference), centre)
        };
        let layer = if comp.side == BoardSide::Bottom { bottom } else { 0 };
        out.push(issue(Severity::Error, "outside-board", message, Some(at), Some(layer), vec![comp.reference.clone()]));
    }

    // Copper. Only what is near an edge needs measuring; the rest is inside or outside.
    let edge_boxes: Vec<[f64; 4]> = (0..outline.len())
        .map(|k| {
            let (a, b) = (outline[k], outline[(k + 1) % outline.len()]);
            [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]
        })
        .collect();
    let edges = Grid::new(&edge_boxes, 0.0);
    let mut worst: BTreeMap<usize, (f64, usize)> = BTreeMap::new();
    for (i, item) in items.iter().enumerate() {
        let Some(&first) = item.shape.pts.first() else { continue };
        let b = item.shape.bbox();
        if !b.iter().all(|v| v.is_finite()) {
            continue;
        }
        let mut near = false;
        edges.query([b[0] - rule, b[1] - rule, b[2] + rule, b[3] + rule], |_| near = true);
        if !near && point_in_polygon(first, outline) {
            continue;
        }
        let margin = margin_inside(&item.shape, outline);
        if margin >= rule - TOUCH {
            continue;
        }
        // The pads of a component that hangs over the edge are reported with the component.
        if margin <= TOUCH && pad_reference(item).is_some_and(|r| off_board.contains(r)) {
            continue;
        }
        let entry = worst.entry(entities[i]).or_insert((margin, i));
        if margin < entry.0 - TOUCH {
            *entry = (margin, i);
        }
    }
    for &(margin, i) in worst.values() {
        let item = &items[i];
        let centre = centroid(&item.shape.pts);
        let (message, at) = if margin > TOUCH {
            let (m, r) = mm_pair(margin, rule);
            (format!("{} is {m} mm from the board edge; the rule is {r} mm.", label(item, true)), on_outline(centre))
        } else if overlaps_polygon(&item.shape, outline) {
            (format!("{} crosses the board edge. Keep it {rule:.2} mm inside the outline.", label(item, true)), on_outline(centre))
        } else {
            (format!("{} is outside the board outline.", label(item, true)), centre)
        };
        out.push(issue(Severity::Error, "edge-clearance", message, Some(at), Some(item.first_layer), vec![item.owner.item().to_string()]));
    }
}

/// Cut-outs are part of the board edge: copper keeps the same distance from them.
fn cutouts(board: &Board, items: &[CopperItem], entities: &[usize], out: &mut Vec<BoardIssue>) {
    let rule = board.rules.edge_clearance.max(0.0);
    out.extend(cutout_corners(board, board.rules.cutter.unwrap_or(shape::CUTTER)));
    let outline = shape::outline(board);
    let cuts: Vec<Shape> = shape::cutouts(board).into_iter().filter(|c| c.len() >= 3).map(|c| Shape { pts: c.into_owned(), r: 0.0 }).collect();
    for (k, cut) in cuts.iter().enumerate() {
        let mut bad = |message: &str| out.push(issue(Severity::Error, "cutout", message.into(), Some(centroid(&cut.pts)), None, Vec::new()));
        if outline.len() >= 3 && margin_inside(cut, &outline) < TOUCH {
            bad(if overlaps_polygon(cut, &outline) {
                "A cut-out reaches the board edge. Make it part of the outline, or move it inside."
            } else {
                "A cut-out lies outside the board outline. Move it onto the board or delete it."
            });
        }
        if cuts[k + 1..].iter().any(|other| overlaps_polygon(cut, &other.pts)) {
            bad("Two cut-outs overlap. Draw them as one, or move them apart.");
        }
        let b = cut.bbox();
        let mut worst: BTreeMap<usize, (f64, usize)> = BTreeMap::new();
        for (i, item) in items.iter().enumerate().filter(|(_, i)| box_gap(&i.shape.bbox(), &b) < rule.max(TOUCH)) {
            let gap = clearance(&item.shape, cut);
            if gap < rule - TOUCH || gap <= TOUCH {
                let entry = worst.entry(entities[i]).or_insert((gap, i));
                if gap < entry.0 - TOUCH {
                    *entry = (gap, i);
                }
            }
        }
        for (gap, i) in worst.into_values() {
            let item = &items[i];
            let message = if gap > TOUCH {
                let (g, r) = mm_pair(gap, rule);
                format!("{} is {g} mm from a cut-out; the rule is {r} mm.", label(item, true))
            } else {
                format!("{} runs into a cut-out. Keep it {rule:.2} mm away.", label(item, true))
            };
            let at = closest_points(&item.shape, cut).1;
            out.push(issue(Severity::Error, "edge-clearance", message, Some(at), Some(item.first_layer), vec![item.owner.item().to_string()]));
        }
    }
}

/// Where a round tool of this diameter does not get into the corners of the cut-outs, one finding for
/// each cut-out.
pub fn cutout_corners(board: &Board, cutter: f64) -> Vec<BoardIssue> {
    let mut out = Vec::new();
    for ring in shape::cutout_rings(board).filter(|r| r.pts.len() >= 3) {
        let found = shape::unreached(&ring, cutter);
        let Some(first) = found.first() else { continue };
        let (message, at) = match found.iter().find(|u| u.narrow) {
            Some(u) => {
                let (w, t) = mm_pair(2.0 * u.radius, cutter);
                (format!("A cut-out is {w} mm wide, narrower than the milling tool of {t} mm. Make it at least as wide as the tool."), u.at)
            }
            None => {
                let what = if found.len() == 1 { "A corner of a cut-out is sharper".into() } else { format!("{} corners of a cut-out are sharper", found.len()) };
                let it = if found.len() == 1 { "it" } else { "them" };
                (format!("{what} than the milling tool of {cutter:.2} mm leaves {it}. Give {it} a radius of at least {:.2} mm.", (cutter * 50.0 - 1e-6).ceil() / 100.0), first.at)
            }
        };
        out.push(issue(Severity::Warning, "cutout-corner", message, Some(at), None, Vec::new()));
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Holes

/// How a message names a hole: `the hole of H1`, `R1 pad 2`, `a via on GND`.
fn hole_label(hole: &Hole) -> String {
    match &hole.owner {
        Owner::Pad { reference, number } if number.is_empty() => format!("a hole of {reference}"),
        Owner::Pad { reference, number } => format!("the hole of {reference} pad {number}"),
        _ if hole.net.is_empty() => "the hole of a via".into(),
        _ => format!("the hole of a via on {}", hole.net),
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

fn reference_of(owner: &Owner) -> Option<&str> {
    match owner {
        Owner::Pad { reference, .. } => Some(reference),
        _ => None,
    }
}

/// Findings inside one footprint: nobody can move its holes apart, so one warning per component, at
/// the worst place.
#[derive(Default)]
struct PerFootprint<'a>(BTreeMap<&'a str, (f64, usize, BoardIssue)>);

impl<'a> PerFootprint<'a> {
    fn note(&mut self, reference: &'a str, value: f64, found: BoardIssue) {
        match self.0.get_mut(reference) {
            Some(e) => {
                e.1 += 1;
                if value < e.0 - TOUCH {
                    (e.0, e.2) = (value, found);
                }
            }
            None => drop(self.0.insert(reference, (value, 1, found))),
        }
    }

    fn report(self, out: &mut Vec<BoardIssue>) {
        for (_, count, mut found) in self.0.into_values() {
            found.severity = Severity::Warning;
            if count > 1 {
                found.message += &format!(" The footprint has {} more place{} like it.", count - 1, if count == 2 { "" } else { "s" });
            }
            out.push(found);
        }
    }
}

fn hole_spacing(rules: &DesignRules, holes: &[Hole], out: &mut Vec<BoardIssue>) {
    let rule = pour::hole_clearance(rules);
    let boxes: Vec<[f64; 4]> = holes.iter().map(|h| h.shape.bbox()).collect();
    let mut inside = PerFootprint::default();
    for (i, j) in Grid::new(&boxes, rule / 2.0 + TOUCH).pairs() {
        let (a, b) = (&holes[i], &holes[j]);
        let gap = clearance(&a.shape, &b.shape);
        if gap >= rule - TOUCH || a.first_layer > b.last_layer || b.first_layer > a.last_layer {
            continue;
        }
        let (p, q) = closest_points(&a.shape, &b.shape);
        let message = if gap <= TOUCH {
            format!("{} and {} run into each other. Move them apart.", capital(&hole_label(a)), hole_label(b))
        } else {
            let (g, r) = mm_pair(gap, rule);
            format!("{} is {g} mm from {}; the rule for holes is {r} mm.", capital(&hole_label(a)), hole_label(b))
        };
        let ids = vec![a.owner.item().to_string(), b.owner.item().to_string()];
        let found = issue(Severity::Error, "hole-clearance", message, Some([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]), None, ids);
        match reference_of(&a.owner).filter(|r| Some(*r) == reference_of(&b.owner)) {
            Some(reference) => inside.note(reference, gap, found),
            None => out.push(found),
        }
    }
    inside.report(out);
}

/// Copper next to a hole that is not its own. Around plated holes the clearance between the copper
/// of the two nets mostly says enough; the hole counts where its ring is thin.
fn copper_at_holes(board: &Board, items: &[CopperItem], boxes: &[[f64; 4]], entities: &[usize], holes: &[Hole], out: &mut Vec<BoardIssue>) {
    let rule = pour::hole_clearance(&board.rules);
    let grid = Grid::new(boxes, TOUCH);
    let mut inside = PerFootprint::default();
    for hole in holes {
        let b = hole.shape.bbox();
        let mut worst: BTreeMap<usize, (f64, usize)> = BTreeMap::new();
        grid.query([b[0] - rule, b[1] - rule, b[2] + rule, b[3] + rule], |i| {
            let item = &items[i];
            let own = item.owner == hole.owner && hole.plated || !hole.net.is_empty() && item.net == hole.net;
            if own || item.first_layer > hole.last_layer || hole.first_layer > item.last_layer {
                return;
            }
            let gap = clearance(&item.shape, &hole.shape);
            if gap >= rule - TOUCH {
                return;
            }
            if hole.plated {
                let ring = items.iter().find(|r| r.owner == hole.owner && clearance(&r.shape, &hole.shape) <= TOUCH);
                let asks = lengths::clearance_between(&board.rules, &item.net, &hole.net);
                if ring.is_some_and(|r| clearance(&r.shape, &item.shape) < asks - TOUCH) {
                    return;
                }
            }
            let entry = worst.entry(entities[i]).or_insert((gap, i));
            if gap < entry.0 - TOUCH {
                *entry = (gap, i);
            }
        });
        for (gap, i) in worst.into_values() {
            let item = &items[i];
            let (p, q) = closest_points(&item.shape, &hole.shape);
            let message = if gap <= TOUCH {
                format!("{} runs into {}. Move it away.", label(item, true), hole_label(hole))
            } else {
                let (g, r) = mm_pair(gap, rule);
                format!("{} is {g} mm from {}; the rule for holes is {r} mm.", label(item, true), hole_label(hole))
            };
            let ids = vec![item.owner.item().to_string(), hole.owner.item().to_string()];
            let found = issue(Severity::Error, "hole-copper", message, Some([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]), Some(item.first_layer), ids);
            match pad_reference(item).filter(|r| Some(*r) == reference_of(&hole.owner)) {
                Some(reference) => inside.note(reference, gap, found),
                None => out.push(found),
            }
        }
    }
    inside.report(out);
}

// ---------------------------------------------------------------------------------------------
// Silkscreen

/// The lines and areas a graphic prints, `width` being that of its lines. Text counts with the box
/// around it.
fn printed(g: &Graphic, width: f64) -> Vec<Shape> {
    let r = width / 2.0;
    let path = |pts: &[[f64; 2]], closed: bool| {
        let mut out: Vec<Shape> = pts.windows(2).map(|s| Shape::capsule(s[0], s[1], r)).collect();
        if let (true, [first, .., last]) = (closed, pts) {
            out.push(Shape::capsule(*last, *first, r));
        }
        out
    };
    let area = |pts: &[[f64; 2]]| convex_pieces(pts).into_iter().map(|pts| Shape { pts, r }).collect::<Vec<_>>();
    let arc = |cx: f64, cy: f64, radius: f64, from: f64, to: f64| {
        let n = ((to - from) / 12.0).ceil().max(1.0) as usize;
        let at = |i: usize| {
            let a = (from + (to - from) * i as f64 / n as f64).to_radians();
            [cx + radius * a.cos(), cy + radius * a.sin()]
        };
        (0..=n).map(at).collect::<Vec<_>>()
    };
    match g {
        Graphic::Line { pts, closed, fill, .. } if *closed && *fill != Fill::None => area(pts),
        Graphic::Line { pts, closed, .. } => path(pts, *closed),
        Graphic::Rect { x, y, w, h, fill, .. } => {
            let pts = [[*x, *y], [x + w, *y], [x + w, y + h], [*x, y + h]];
            if *fill == Fill::None {
                path(&pts, true)
            } else {
                vec![Shape { pts: pts.to_vec(), r }]
            }
        }
        Graphic::Circle { cx, cy, r: radius, fill, .. } if *fill != Fill::None => vec![Shape::circle(*cx, *cy, radius + r)],
        Graphic::Circle { cx, cy, r: radius, .. } => path(&arc(*cx, *cy, *radius, 0.0, 360.0), false),
        Graphic::Arc { cx, cy, r: radius, a1, a2, .. } => path(&arc(*cx, *cy, *radius, *a1, if a2 < a1 { a2 + 360.0 } else { *a2 }), false),
        Graphic::Text { x, y, text, size, anchor, .. } => {
            let w = text.chars().count() as f64 * size * 0.93;
            let left = match anchor.as_str() {
                "start" => *x,
                "end" => x - w,
                _ => x - w / 2.0,
            };
            if w <= 0.0 {
                return Vec::new();
            }
            vec![Shape { pts: vec![[left, y - size / 2.0], [left + w, y - size / 2.0], [left + w, y + size / 2.0], [left, y + size / 2.0]], r: 0.0 }]
        }
    }
}

fn silk_on_pads(project: &Project, board: &Board, pads: &[PlacedPad], out: &mut Vec<BoardIssue>) {
    let rule = board.rules.silk_clearance.unwrap_or(0.0).max(0.0);
    let bottom = bottom_layer(board);
    // Copper that is soldered to, on the outer layers.
    let copper: Vec<(&PlacedPad, Shape)> = pads.iter().filter(|p| p.kind != PadKind::Npth).flat_map(|p| p.outlines().into_iter().map(move |s| (p, s))).collect();
    let boxes: Vec<[f64; 4]> = copper.iter().map(|c| c.1.bbox()).collect();
    let grid = Grid::new(&boxes, rule + TOUCH);
    // One finding for a component's drawing and the pads of one component.
    let mut look = |who: &str, id: &str, on_bottom: bool, shapes: Vec<Shape>| {
        let layer = if on_bottom { bottom } else { 0 };
        let mut worst: BTreeMap<&str, (f64, usize, [f64; 2])> = BTreeMap::new();
        for shape in &shapes {
            grid.query(shape.bbox(), |k| {
                let (pad, area) = &copper[k];
                if pad.first_layer > layer || layer > pad.last_layer {
                    return;
                }
                let gap = clearance(shape, area);
                if gap < rule - TOUCH || gap < -TOUCH {
                    let entry = worst.entry(pad.reference.as_str()).or_insert((f64::INFINITY, k, [0.0; 2]));
                    if gap < entry.0 - TOUCH {
                        *entry = (gap, k, closest_points(shape, area).1);
                    }
                }
            });
        }
        for (reference, (gap, k, at)) in worst {
            let number = &copper[k].0.number;
            let message = if gap <= TOUCH {
                format!("{who} runs over {reference} pad {number}. Ink on a pad spoils the joint; the board house will cut it away.")
            } else {
                let (g, r) = mm_pair(gap, rule);
                format!("{who} is {g} mm from {reference} pad {number}; the rule for silkscreen is {r} mm.")
            };
            let ids = [id, reference].iter().filter(|i| !i.is_empty()).map(|i| i.to_string()).collect();
            out.push(issue(Severity::Warning, "silk-over-pad", message, Some(at), Some(layer), ids));
        }
    };
    for comp in &board.components {
        let Some(fp) = project.footprints.get(&comp.footprint) else { continue };
        let place = |p: &[f64; 2]| {
            let (x, y) = comp.transform(p[0], p[1]);
            [x, y]
        };
        let mut sides = [Vec::new(), Vec::new()];
        for g in fp.graphics.iter().filter(|g| !matches!(g.shape, Graphic::Text { .. })) {
            let back = match g.layer.as_str() {
                "silk" | "silk-top" => false,
                "silk-bottom" => true,
                _ => continue,
            };
            let shapes = printed(&g.shape, g.line_width()).into_iter().map(|s| Shape { pts: s.pts.iter().map(place).collect(), r: s.r });
            sides[usize::from(back != (comp.side == BoardSide::Bottom))].extend(shapes);
        }
        let [top, below] = sides;
        for (on_bottom, shapes) in [(false, top), (true, below)] {
            if !shapes.is_empty() {
                look(&format!("Silkscreen of {}", comp.reference), &comp.reference, on_bottom, shapes);
            }
        }
    }
    for d in board.drawings.iter().filter(|d| d.layer.starts_with("silk")) {
        let who = match &d.shape {
            Graphic::Text { text, .. } => format!("The text '{text}'"),
            _ => "A silkscreen drawing".to_string(),
        };
        let back = d.layer == "silk-bottom";
        let mut shape = d.shape.clone();
        if let (true, Graphic::Text { anchor, .. }) = (back, &mut shape) {
            // Text on the back is mirrored about its anchor.
            *anchor = match anchor.as_str() { "start" => "end", "end" => "start", _ => "middle" }.to_string();
        }
        look(&who, &d.id, back, printed(&shape, d.line_width()));
    }
}

// ---------------------------------------------------------------------------------------------
// Areas to keep free

fn keepouts(project: &Project, board: &Board, out: &mut Vec<BoardIssue>) {
    let bottom = bottom_layer(board);
    for k in board.keepouts.iter().filter(|k| k.outline.len() >= 3) {
        let on = |first: usize, last: usize| k.layers.is_empty() || k.layers.iter().any(|&l| first <= l && l <= last);
        let area = points_box(&k.outline);
        let hits = |shape: &Shape| box_gap(&shape.bbox(), &area) <= 0.0 && overlaps_polygon(shape, &k.outline) && clearance(shape, &Shape { pts: k.outline.clone(), r: 0.0 }) < -TOUCH;
        let mut bad = |what: String, at: [f64; 2], layer: Option<usize>, id: &str| {
            out.push(issue(Severity::Error, "keepout", format!("{what} is in an area that is kept free of it. Move it out, or change the area."), Some(at), layer, vec![id.to_string(), k.id.clone()]));
        };
        for t in board.tracks.iter().filter(|t| k.tracks && on(t.layer, t.layer)) {
            if let Some(seg) = t.pts.windows(2).map(|s| Shape::capsule(s[0], s[1], t.width / 2.0)).find(|s| hits(s)) {
                let name = if t.net.is_empty() { "A track".to_string() } else { format!("A track on {}", t.net) };
                // Where the track is in the area: the middle, unless only an end is.
                let mid = centroid(&seg.pts);
                let at = [mid, seg.pts[0], seg.pts[1]].into_iter().find(|p| point_in_polygon(*p, &k.outline)).unwrap_or(mid);
                bad(name, at, Some(t.layer), &t.id);
            }
        }
        for v in board.vias.iter().filter(|v| k.vias && on(v.from.min(v.to), v.from.max(v.to))) {
            if hits(&Shape::circle(v.x, v.y, v.diameter / 2.0)) {
                bad(if v.net.is_empty() { "A via".to_string() } else { format!("A via on {}", v.net) }, [v.x, v.y], None, &v.id);
            }
        }
        for c in board.components.iter().filter(|_| k.components) {
            let Some(fp) = project.footprints.get(&c.footprint) else { continue };
            let Some(corners) = component_outline(c, fp) else { continue };
            let side = if c.side == BoardSide::Bottom { bottom } else { 0 };
            let through = fp.pads.iter().any(|p| p.kind != PadKind::Smd);
            if (on(side, side) || through && on(0, bottom)) && hits(&Shape { pts: corners.to_vec(), r: 0.0 }) {
                bad(c.reference.clone(), [c.x, c.y], Some(side), &c.reference);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Zones

fn zones(board: &Board, items: &[CopperItem], boxes: &[[f64; 4]], poured: &Poured, near: &[Near], out: &mut Vec<BoardIssue>) {
    let layers = board.stackup.copper.len();
    let name = |z: &Zone| if z.net.is_empty() { "without a net".to_string() } else { format!("on {}", z.net) };
    let areas: Vec<[f64; 4]> = board.zones.iter().map(|z| points_box(&z.outline)).collect();
    for (k, zone) in board.zones.iter().enumerate().filter(|(_, z)| z.outline.len() >= 3 && z.layer < layers) {
        let fill = &poured.fills[k];
        if fill.pieces.is_empty() {
            let why = if fill.islands > 0 && !zone.net.is_empty() {
                format!("it reaches no pad of {}", zone.net)
            } else {
                "there is no room for it".to_string()
            };
            out.push(issue(
                Severity::Warning,
                "zone-empty",
                format!("The zone {} gets no copper: {why}. Change its outline, or delete it.", name(zone)),
                Some(centroid(&zone.outline)),
                Some(zone.layer),
                vec![zone.id.clone()],
            ));
            continue;
        }

        // Pads on a single bridge. A track that leaves the pad carries current as well.
        let track_from = |i: usize| {
            let pieces: Vec<&Shape> = items[i..].iter().enumerate().take_while(|(n, p)| *n == 0 || p.piece > 0).map(|(_, p)| &p.shape).collect();
            let inside = |p: [f64; 2]| pieces.iter().any(|s| crate::geom::point_shape_distance(p, s) <= TOUCH);
            items.iter().any(|t| matches!(t.owner, Owner::Track { .. }) && t.net == zone.net && t.on_layer(zone.layer) && t.shape.pts.len() == 2 && inside(t.shape.pts[0]) != inside(t.shape.pts[1]))
        };
        for &(i, _) in fill.bridges.iter().filter(|(i, count)| *count == 1 && !track_from(*i)) {
            out.push(issue(
                Severity::Warning,
                "thermal",
                format!("{} hangs on a single thermal bridge to the zone {}. Make room around it, or connect it with a track as well.", items[i].owner.describe(), name(zone)),
                Some(items[i].at),
                Some(zone.layer),
                vec![items[i].owner.item().to_string(), zone.id.clone()],
            ));
        }

        // The pour keeps its distance by construction; this checks that it did.
        let own = pour::zone_clearance(&board.rules, zone);
        let mut judge = |what: String, id: &str, shape: &Shape, rule: f64| {
            let Some((gap, edge)) = near[k].gap(shape, rule) else { return };
            // Bridges start inside their pad. When it is the pad that is too close, that is said
            // already.
            let pads = fill.bridges.iter().filter(|b| b.1 > 0).flat_map(|b| items[b.0..].iter().enumerate().take_while(|(n, p)| *n == 0 || p.piece > 0));
            if gap >= rule - 1e-5 || pads.into_iter().any(|(_, p)| clearance(&p.shape, shape) <= gap + 1e-5) {
                return;
            }
            let at = closest_points(&Shape { pts: edge.to_vec(), r: 0.0 }, shape).0;
            let (code, message) = if gap <= TOUCH {
                ("short", format!("The zone {} touches {what}. Move them apart.", name(zone)))
            } else {
                let (g, r) = mm_pair(gap, rule);
                ("clearance", format!("The zone {} is {g} mm from {what}; the rule is {r} mm.", name(zone)))
            };
            out.push(issue(Severity::Error, code, message, Some(at), Some(zone.layer), vec![zone.id.clone(), id.to_string()]));
        };
        let mut asks: HashMap<&str, f64> = HashMap::new();
        for (i, item) in items.iter().enumerate().filter(|(_, i)| i.on_layer(zone.layer) && (i.net != zone.net || i.net.is_empty())) {
            let rule = own.max(*asks.entry(item.net.as_str()).or_insert_with(|| rules_for(&board.rules, &item.net).clearance));
            if box_gap(&boxes[i], &areas[k]) <= rule {
                judge(label(item, false), item.owner.item(), &item.shape, rule);
            }
        }

        for (m, other) in board.zones.iter().enumerate().skip(k + 1) {
            if other.layer != zone.layer || other.net == zone.net || other.outline.len() < 3 || box_gap(&areas[k], &areas[m]) > 0.0 {
                continue;
            }
            let both = Shape { pts: zone.outline.clone(), r: 0.0 };
            if other.priority == zone.priority && overlaps_polygon(&both, &other.outline) {
                out.push(issue(
                    Severity::Warning,
                    "zone-overlap",
                    format!("The zones {} and {} overlap and have the same priority, so the smaller one gets the copper. Give one of them a higher priority.", name(zone), name(other)),
                    Some(centroid(if points_area(&areas[m]) < points_area(&areas[k]) { &other.outline } else { &zone.outline })),
                    Some(zone.layer),
                    vec![zone.id.clone(), other.id.clone()],
                ));
            }
        }
    }
}

fn points_area(b: &[f64; 4]) -> f64 {
    (b[2] - b[0]) * (b[3] - b[1])
}

// ---------------------------------------------------------------------------------------------
// Components

fn component_spacing(project: &Project, board: &Board, out: &mut Vec<BoardIssue>) {
    const TOP: u8 = 1;
    const BOTTOM: u8 = 2;
    let rule = board.rules.component_clearance.max(0.0);
    let bottom = bottom_layer(board);
    let mut comps: Vec<(&BoardComponent, Shape, u8)> = Vec::new();
    for comp in &board.components {
        let Some(fp) = project.footprints.get(&comp.footprint) else { continue };
        let Some(corners) = component_outline(comp, fp) else { continue };
        // A part with holes needs the room on both sides of the board.
        let sides = if fp.pads.iter().any(|p| p.kind != PadKind::Smd) {
            TOP | BOTTOM
        } else if comp.side == BoardSide::Bottom {
            BOTTOM
        } else {
            TOP
        };
        comps.push((comp, Shape { pts: corners.to_vec(), r: 0.0 }, sides));
    }
    let boxes: Vec<[f64; 4]> = comps.iter().map(|c| c.1.bbox()).collect();
    for (i, j) in Grid::new(&boxes, rule / 2.0 + TOUCH).pairs() {
        let ((ca, a, sa), (cb, b, sb)) = (&comps[i], &comps[j]);
        let shared = sa & sb;
        if shared == 0 {
            continue;
        }
        let (first, second) = if natural_cmp(&cb.reference, &ca.reference).is_lt() { (cb, ca) } else { (ca, cb) };
        // The outlines are turned with their components, so what counts is the outlines and not
        // the boxes around them.
        let gap = clearance(a, b);
        if gap >= rule - TOUCH {
            continue;
        }
        // The middle of the gap, or of the area in both.
        let (a, b) = (&a.pts, &b.pts);
        let at = if gap > TOUCH { middle_of_gap(a, b, gap) } else { middle_of_overlap(a, b) };
        let at = Some(at);
        let layer = match shared {
            TOP => Some(0),
            BOTTOM => Some(bottom),
            _ => None,
        };
        let ids = vec![first.reference.clone(), second.reference.clone()];
        if gap < -TOUCH {
            out.push(issue(
                Severity::Error,
                "component-overlap",
                format!("{} and {} overlap. Move one of them.", first.reference, second.reference),
                at,
                layer,
                ids,
            ));
            continue;
        }
        let (g, r) = mm_pair(gap.max(0.0), rule);
        out.push(issue(
            Severity::Warning,
            "component-clearance",
            format!("{} and {} are {g} mm apart; the rule is {r} mm.", first.reference, second.reference),
            at,
            layer,
            ids,
        ));
    }
}

/// The middle of where two outlines are closest: for sides that face each other, half way along.
fn middle_of_gap(a: &[[f64; 2]], b: &[[f64; 2]], gap: f64) -> [f64; 2] {
    let mut close = Vec::new();
    for (from, to) in [(a, b), (b, a)] {
        for &p in from {
            for k in 0..to.len() {
                let q = closest_on_segment(p, to[k], to[(k + 1) % to.len()]);
                if (q[0] - p[0]).hypot(q[1] - p[1]) <= gap + TOUCH {
                    close.extend([p, q]);
                }
            }
        }
    }
    let b = points_box(&close);
    [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]
}

/// A point in the middle of what two convex outlines have in common.
fn middle_of_overlap(a: &[[f64; 2]], b: &[[f64; 2]]) -> [f64; 2] {
    let mut corners: Vec<[f64; 2]> = a.iter().filter(|p| point_in_polygon(**p, b)).chain(b.iter().filter(|p| point_in_polygon(**p, a))).copied().collect();
    for i in 0..a.len() {
        for j in 0..b.len() {
            let (d, p, _) = segment_closest(a[i], a[(i + 1) % a.len()], b[j], b[(j + 1) % b.len()]);
            if d <= TOUCH {
                corners.push(p);
            }
        }
    }
    if corners.is_empty() {
        return centroid(a);
    }
    let b = points_box(&corners);
    [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]
}

// ---------------------------------------------------------------------------------------------
// Loose track ends

fn dangling_tracks(board: &Board, items: &[CopperItem], grid: &Grid, entities: &[usize], near: &[Near], out: &mut Vec<BoardIssue>) {
    // The copper items of a track start where its segment 0 is, in the order of the tracks.
    let mut starts = items.iter().enumerate().filter(|(_, i)| matches!(i.owner, Owner::Track { segment: 0, .. })).map(|(i, _)| i);
    for track in board.tracks.iter().filter(|t| t.pts.len() >= 2) {
        let Some(own) = starts.next() else { break };
        let (first, last) = (track.pts[0], track.pts[track.pts.len() - 1]);
        if track.net.is_empty() || first == last {
            continue;
        }
        for end in [first, last] {
            let cap = Shape::circle(end[0], end[1], (track.width / 2.0).max(0.0));
            let mut connected = board
                .zones
                .iter()
                .zip(near)
                .any(|(z, near)| z.net == track.net && z.layer == track.layer && !near.pieces(&cap, 0.0).is_empty());
            if !connected {
                grid.query(cap.bbox(), |k| {
                    let other = &items[k];
                    if !connected && entities[k] != own && other.net == track.net && other.on_layer(track.layer) && clearance(&cap, &other.shape) <= TOUCH {
                        connected = true;
                    }
                });
            }
            if !connected {
                out.push(issue(
                    Severity::Warning,
                    "track-dangling",
                    format!(
                        "A track on {} ends without reaching anything. Connect the end to a pad, a via or another track of {}, or delete it.",
                        track.net, track.net
                    ),
                    Some(end),
                    (track.layer < board.stackup.copper.len()).then_some(track.layer),
                    vec![track.id.clone()],
                ));
            }
        }
    }
}

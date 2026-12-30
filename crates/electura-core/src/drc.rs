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
//! | `edge-clearance` | error | copper too close to the board edge, or outside it |
//! | `outside-board` | error | component not fully on the board |
//! | `no-outline` | warning | copper but no board outline |
//! | `component-overlap` | error | two components on one side overlap |
//! | `component-clearance` | warning | two components closer than the rule |
//! | `unrouted` | error | a connection that is not routed yet |
//! | `net-unknown` | warning | track, via or zone on a net the schematic does not have |
//! | `track-dangling` | warning | track end that connects to nothing |
//! | `footprint-missing` | error | component whose footprint is not in the project |
//! | `pad-missing` | error | schematic pin without a pad in the footprint |
//! | `not-placed` | warning | schematic component that is not on the board |
//! | `not-in-schematic` | warning | board component the schematic does not have |
//! | `layer-unknown` | error | track, via or zone on a layer the stackup does not have |

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Serialize;

use crate::board::{bottom_layer, component_box, copper_items, placed_pads, rules_for, BoardIssue, CopperItem, Owner, PlacedPad, Shape};
use crate::connectivity::{self, Ratsnest, TOUCH};
use crate::geom::{box_gap, centroid, clearance, closest_on_segment, closest_points, margin_inside, overlaps_polygon, point_in_polygon, Grid};
use crate::model::*;
use crate::netlist::{natural_cmp, Netlist, Severity};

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
    let Some(board) = &project.board else { return DrcReport::default() };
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
    dangling_tracks(board, &items, &grid, &entities, &mut out);

    let (ratsnest, ends) = connectivity::solve(board, &items, &pairs);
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

    let place = |v: Option<f64>| v.unwrap_or(f64::NEG_INFINITY);
    out.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| a.code.cmp(&b.code))
            .then_with(|| place(a.x).total_cmp(&place(b.x)))
            .then_with(|| place(a.y).total_cmp(&place(b.y)))
            .then_with(|| natural_cmp(&a.message, &b.message))
    });
    DrcReport {
        errors: out.iter().filter(|i| i.severity == Severity::Error).count(),
        warnings: out.iter().filter(|i| i.severity == Severity::Warning).count(),
        issues: out,
        ratsnest,
    }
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
        if !known.contains(comp.reference.as_str()) {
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
        if !c.reference.contains('?') && !c.footprint.trim().is_empty() && !placed.contains_key(c.reference.as_str()) {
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
        let required = rule[net[i]].max(rule[net[j]]);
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
            let rule_part = if strict.is_empty() { format!("the rule is {rule_text} mm") } else { format!("net class {strict} asks for {rule_text} mm") };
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
// The board edge

fn board_edge(project: &Project, board: &Board, items: &[CopperItem], entities: &[usize], out: &mut Vec<BoardIssue>) {
    let outline = &board.outline;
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
        let Some(b) = project.footprints.get(&comp.footprint).and_then(|fp| component_box(comp, fp)) else { continue };
        let area = Shape { pts: vec![[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]], r: 0.0 };
        let margin = margin_inside(&area, outline);
        if margin >= -TOUCH {
            continue;
        }
        off_board.insert(comp.reference.as_str());
        let centre = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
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

// ---------------------------------------------------------------------------------------------
// Components

fn component_spacing(project: &Project, board: &Board, out: &mut Vec<BoardIssue>) {
    const TOP: u8 = 1;
    const BOTTOM: u8 = 2;
    let rule = board.rules.component_clearance.max(0.0);
    let bottom = bottom_layer(board);
    let mut comps: Vec<(&BoardComponent, [f64; 4], u8)> = Vec::new();
    for comp in &board.components {
        let Some(fp) = project.footprints.get(&comp.footprint) else { continue };
        let Some(b) = component_box(comp, fp) else { continue };
        // A part with holes needs the room on both sides of the board.
        let sides = if fp.pads.iter().any(|p| p.kind != PadKind::Smd) {
            TOP | BOTTOM
        } else if comp.side == BoardSide::Bottom {
            BOTTOM
        } else {
            TOP
        };
        comps.push((comp, b, sides));
    }
    let boxes: Vec<[f64; 4]> = comps.iter().map(|c| c.1).collect();
    for (i, j) in Grid::new(&boxes, rule / 2.0 + TOUCH).pairs() {
        let ((ca, a, sa), (cb, b, sb)) = (comps[i], comps[j]);
        let shared = sa & sb;
        if shared == 0 {
            continue;
        }
        let (first, second) = if natural_cmp(&cb.reference, &ca.reference).is_lt() { (cb, ca) } else { (ca, cb) };
        // The middle of the overlap, or of the gap.
        let at = Some([(a[0].max(b[0]) + a[2].min(b[2])) / 2.0, (a[1].max(b[1]) + a[3].min(b[3])) / 2.0]);
        let layer = match shared {
            TOP => Some(0),
            BOTTOM => Some(bottom),
            _ => None,
        };
        let ids = vec![first.reference.clone(), second.reference.clone()];
        let (ox, oy) = (a[2].min(b[2]) - a[0].max(b[0]), a[3].min(b[3]) - a[1].max(b[1]));
        if ox > TOUCH && oy > TOUCH {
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
        let gap = box_gap(&a, &b);
        if gap < rule - TOUCH {
            let (g, r) = mm_pair(gap, rule);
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
}

// ---------------------------------------------------------------------------------------------
// Loose track ends

fn dangling_tracks(board: &Board, items: &[CopperItem], grid: &Grid, entities: &[usize], out: &mut Vec<BoardIssue>) {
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
                .any(|z| z.net == track.net && z.layer == track.layer && overlaps_polygon(&cap, &z.outline));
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

//! The result as a proposal. A component that was moved and the tracks that were laid for that need
//! each other, and so do tracks one of which lies where the other one was: such changes are one, and
//! each change can be accepted without the others.

use super::{board, Moved, Outcome, Report};
use crate::board::{component_box, pad_nets, Shape};
use crate::connectivity::{ratsnest, TOUCH};
use crate::geom::clearance;
use crate::netlist::{natural_cmp, Netlist};
use crate::pour::hole_clearance;
use crate::proposal::{apply, Change, Proposal};
use crate::{BoardComponent, Project};
use std::collections::{BTreeMap, BTreeSet};

/// Copper on one layer, or on all of them.
type Copper = (Option<usize>, Shape);

#[derive(Default)]
struct OfNet {
    items: Vec<String>,
    added: Vec<Copper>,
    removed: Vec<Copper>,
    length: f64,
    vias: usize,
}

/// One thing that changed: a component or the copper of a net.
struct Thing {
    /// What it takes up no longer, and what it takes up now.
    removed: Vec<Copper>,
    added: Vec<Copper>,
}

/// The proposal that leads from the board as it was given to the one that was found. Of the report,
/// what stayed open and what was tried is known already. `placing` are the components
/// that were to get a place.
pub fn outcome(given: &Project, found: &Project, netlist: &Netlist, mut report: Report, placing: &[String], within: f64) -> Outcome {
    let mut found = found.clone();
    let old = board(given);
    // What a person drew and is as it was is still theirs.
    let new = found.board.as_mut().expect("has one");
    for t in &mut new.tracks {
        if let Some(o) = old.tracks.iter().find(|o| o.id == t.id && (&o.pts, &o.net, o.layer, o.width) == (&t.pts, &t.net, t.layer, t.width)) {
            t.auto = o.auto;
        }
    }
    for v in &mut new.vias {
        if let Some(o) = old.vias.iter().find(|o| o.id == v.id && (o.x, o.y, &o.net, o.diameter, o.drill) == (v.x, v.y, &v.net, v.diameter, v.drill)) {
            v.auto = o.auto;
        }
    }
    let new = board(&found);

    let mut components: Vec<(&BoardComponent, &BoardComponent)> = old.components.iter().zip(&new.components).filter(|(a, b)| a != b).collect();
    components.sort_by(|a, b| natural_cmp(&a.0.reference, &b.0.reference));
    let nets = of_nets(given, &found);
    let names: Vec<&str> = nets.keys().map(String::as_str).collect();

    // What needs what: components first, then nets.
    let body = |project: &Project, c: &BoardComponent| -> Vec<Copper> {
        let Some([x1, y1, x2, y2]) = project.footprints.get(&c.footprint).and_then(|fp| component_box(c, fp)) else { return Vec::new() };
        vec![(None, Shape { pts: vec![[x1, y1], [x2, y1], [x2, y2], [x1, y2]], r: 0.0 })]
    };
    let mut things: Vec<Thing> = components.iter().map(|(a, b)| Thing { removed: body(given, a), added: body(&found, b) }).collect();
    things.extend(nets.values().map(|n| Thing { removed: n.removed.clone(), added: n.added.clone() }));
    let mut root: Vec<usize> = (0..things.len()).collect();
    let rules = &old.rules;
    let gap = rules.classes.values().filter_map(|c| c.clearance).fold(rules.clearance, f64::max).max(rules.component_clearance).max(hole_clearance(rules));
    for i in 0..things.len() {
        for j in 0..things.len() {
            if i != j && top(&root, i) != top(&root, j) && meet(&things[i].added, &things[j].removed, gap) {
                join(&mut root, i, j);
            }
        }
    }
    for ((reference, _), net) in pad_nets(netlist) {
        let (c, n) = (components.iter().position(|(a, _)| a.reference == reference), names.iter().position(|n| *n == net));
        if let (Some(c), Some(n)) = (c, n) {
            join(&mut root, c, components.len() + n);
        }
    }

    let places: BTreeSet<&String> = placing.iter().filter(|r| !report.unplaced.contains(r)).collect();
    let is_placed = |c: &BoardComponent| places.contains(&c.reference);
    let moved = |(a, b): &(&BoardComponent, &BoardComponent)| Moved {
        reference: a.reference.clone(),
        by: ((a.x - b.x).hypot(a.y - b.y) * 1000.0).round() / 1000.0,
        turned: (((b.rot - a.rot).rem_euclid(360.0)) * 1000.0).round() / 1000.0,
    };
    report.placed = components.iter().filter(|(a, _)| is_placed(a)).map(|(a, _)| a.reference.clone()).collect();
    report.moved = components.iter().filter(|(a, _)| !is_placed(a)).map(moved).collect();

    let (before, after) = (ratsnest(given, netlist), ratsnest(&found, netlist));
    let islands = |r: &crate::connectivity::Ratsnest| -> BTreeMap<String, usize> { r.nets.iter().map(|n| (n.name.clone(), n.islands)).collect() };
    let (had, has) = (islands(&before), islands(&after));
    let made = |net: &str| had.get(net).copied().unwrap_or(1).saturating_sub(has.get(net).copied().unwrap_or(1));

    let mut changes: Vec<Change> = Vec::new();
    for i in (0..things.len()).filter(|&i| top(&root, i) == i) {
        let all: Vec<usize> = (0..things.len()).filter(|&j| top(&root, j) == i).collect();
        let parts: Vec<&(&BoardComponent, &BoardComponent)> = all.iter().filter_map(|&j| components.get(j)).collect();
        let wires: Vec<&str> = all.iter().filter(|&&j| j >= components.len()).map(|&j| names[j - components.len()]).collect();
        let mut items: Vec<String> = parts.iter().map(|(a, _)| format!("c:{}", a.reference)).collect();
        items.extend(wires.iter().flat_map(|n| nets[*n].items.clone()));
        let (placed, shifted): (Vec<_>, Vec<_>) = parts.iter().copied().partition(|(a, _)| is_placed(a));
        let mut said = Vec::new();
        if !placed.is_empty() {
            said.push(format!("Place {}", listed(&placed.iter().map(|(a, _)| a.reference.clone()).collect::<Vec<_>>())));
        }
        if !shifted.is_empty() {
            let one = |m: Moved| match (m.by > 0.0, m.turned > 0.0) {
                (true, true) => format!("{} by {} mm and turn it {:.0}°", m.reference, mm(m.by), m.turned),
                (false, true) => format!("{} around by {:.0}°", m.reference, m.turned),
                _ => format!("{} by {} mm", m.reference, mm(m.by)),
            };
            let told: Vec<String> = shifted.iter().map(|c| one(moved(c))).collect();
            said.push(format!("{} {}", if said.is_empty() { "Move" } else { "move" }, listed(&told)));
        }
        if !wires.is_empty() {
            let text = routed(&wires, &nets, &made);
            said.push(if said.is_empty() { text } else { text[..1].to_lowercase() + &text[1..] });
        }
        let (id, kind) = match (placed.first(), shifted.first(), wires.first()) {
            (Some((a, _)), ..) => (format!("c:{}", a.reference), "place"),
            (_, Some((a, _)), _) => (format!("c:{}", a.reference), "move"),
            (.., net) => (format!("net:{}", net.unwrap_or(&"")), "route"),
        };
        changes.push(Change { id, kind: kind.into(), text: listed_all(&said), items });
    }
    let rank = |c: &Change| usize::from(c.id.starts_with("net:"));
    changes.sort_by(|a, b| rank(a).cmp(&rank(b)).then(natural_cmp(&a.id, &b.id)));

    report.routed = before.unrouted.saturating_sub(after.unrouted);
    report.length = (nets.values().map(|n| n.length).sum::<f64>() * 1000.0).round() / 1000.0;
    report.vias = nets.values().map(|n| n.vias).sum();
    let mut proposal = Proposal { title: title(&report), summary: summary(&report, changes.is_empty(), within), project: found, changes };
    // The list says everything: what comes of it is the project that is shown.
    if let Ok(applied) = apply(given, &proposal, None, None) {
        proposal.project = applied.project;
    }
    Outcome { proposal, report }
}

/// Tracks and vias that are not what they were, by net.
fn of_nets(given: &Project, found: &Project) -> BTreeMap<String, OfNet> {
    let mut nets: BTreeMap<String, OfNet> = BTreeMap::new();
    let (old, new) = (board(given), board(found));
    let lines = |t: &crate::Track| t.pts.windows(2).map(|s| (Some(t.layer), Shape::capsule(s[0], s[1], t.width / 2.0))).collect::<Vec<Copper>>();
    let was: BTreeMap<&str, &crate::Track> = old.tracks.iter().map(|t| (t.id.as_str(), t)).collect();
    let is: BTreeMap<&str, &crate::Track> = new.tracks.iter().map(|t| (t.id.as_str(), t)).collect();
    for t in old.tracks.iter().filter(|t| is.get(t.id.as_str()) != Some(t)) {
        let n = nets.entry(t.net.clone()).or_default();
        n.items.push(format!("t:{}", t.id));
        n.removed.extend(lines(t));
    }
    for t in new.tracks.iter().filter(|t| was.get(t.id.as_str()) != Some(t)) {
        let n = nets.entry(t.net.clone()).or_default();
        n.items.push(format!("t:{}", t.id));
        n.length += t.pts.windows(2).map(|s| (s[0][0] - s[1][0]).hypot(s[0][1] - s[1][1])).sum::<f64>();
        n.added.extend(lines(t));
    }
    let hole = |v: &crate::Via| (None, Shape::circle(v.x, v.y, v.diameter / 2.0));
    let was: BTreeMap<&str, &crate::Via> = old.vias.iter().map(|v| (v.id.as_str(), v)).collect();
    let is: BTreeMap<&str, &crate::Via> = new.vias.iter().map(|v| (v.id.as_str(), v)).collect();
    for v in old.vias.iter().filter(|v| is.get(v.id.as_str()) != Some(v)) {
        let n = nets.entry(v.net.clone()).or_default();
        n.items.push(format!("v:{}", v.id));
        n.removed.push(hole(v));
    }
    for v in new.vias.iter().filter(|v| was.get(v.id.as_str()) != Some(v)) {
        let n = nets.entry(v.net.clone()).or_default();
        n.items.push(format!("v:{}", v.id));
        n.vias += 1;
        n.added.push(hole(v));
    }
    for n in nets.values_mut() {
        n.items.sort();
        n.items.dedup();
    }
    nets
}

fn meet(a: &[Copper], b: &[Copper], gap: f64) -> bool {
    a.iter().any(|(k, s)| b.iter().any(|(l, t)| (k.is_none() || l.is_none() || k == l) && clearance(s, t) < gap - TOUCH))
}

fn top(root: &[usize], mut a: usize) -> usize {
    while root[a] != a {
        a = root[a];
    }
    a
}

fn join(root: &mut [usize], a: usize, b: usize) {
    let (a, b) = (top(root, a), top(root, b));
    root[a.max(b)] = a.min(b);
}

/// What happens to some nets, in words.
fn routed(names: &[&str], nets: &BTreeMap<String, OfNet>, made: &dyn Fn(&str) -> usize) -> String {
    let mut done: Vec<String> = names.iter().filter(|n| made(n) > 0).map(|n| n.to_string()).collect();
    let mut again: Vec<String> = names.iter().filter(|n| made(n) == 0).map(|n| n.to_string()).collect();
    done.sort_by(|a, b| natural_cmp(a, b));
    again.sort_by(|a, b| natural_cmp(a, b));
    let count: usize = names.iter().map(|n| made(n)).sum();
    let (length, vias) = names.iter().fold((0.0, 0), |(l, v), n| (l + nets[*n].length, v + nets[*n].vias));
    let mut size = vec![format!("{length:.1} mm")];
    if vias > 0 {
        size.push(plural(vias, "via", "vias"));
    }
    let size = size.join(", ");
    match (done.is_empty(), again.is_empty()) {
        (false, true) => format!("Route {}: {}, {size}", listed(&done), plural(count, "connection", "connections")),
        (false, false) => format!("Route {}: {}, with new tracks for {}, {size}", listed(&done), plural(count, "connection", "connections"), listed(&again)),
        _ if length == 0.0 && vias == 0 => format!("Take out tracks of {} that no longer fit", listed(&again)),
        _ => format!("Route {} again: {size}", listed(&again)),
    }
}

/// A distance as one would say it: 0.25, 1.5, 3.
fn mm(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn listed(names: &[String]) -> String {
    match names {
        [first @ .., _] if first.len() >= 5 => format!("{} and {} more", names[..4].join(", "), names.len() - 4),
        _ => listed_all(names),
    }
}

fn listed_all(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn title(r: &Report) -> String {
    let routes = plural(r.routed, "connection", "connections");
    match (r.placed.len(), r.routed) {
        (0, 0) => "Place and route the board".into(),
        (0, _) => format!("Route {routes}"),
        (n, 0) => format!("Place {}", plural(n, "component", "components")),
        (n, _) => format!("Place {} and route {routes}", plural(n, "component", "components")),
    }
}

fn summary(r: &Report, unchanged: bool, within: f64) -> String {
    let mut out = Vec::new();
    let open = r.open.len();
    match (open, unchanged) {
        (0, true) => return "Everything is placed and connected already, and nothing better was found.".into(),
        (0, false) => out.push("Everything is connected.".to_string()),
        (n, true) => {
            out.push(format!("Nothing better was found: {} still open.", if n == 1 { "one connection is".to_string() } else { format!("{n} connections are") }));
            if r.attempts > 0 {
                out.push(format!("Moving components by up to {within} mm did not help."));
            }
        }
        (n, false) => out.push(format!("{} of {} routed; {} stayed open.", r.routed, plural(r.routed + n, "connection", "connections"), if n == 1 { "one".to_string() } else { n.to_string() })),
    }
    if !r.moved.is_empty() {
        let names: Vec<String> = r.moved.iter().map(|m| m.reference.clone()).collect();
        let furthest = r.moved.iter().map(|m| m.by).fold(0.0, f64::max);
        let far = if furthest > 0.0 { format!(" by {}{} mm", if names.len() > 1 { "up to " } else { "" }, mm(furthest)) } else { String::new() };
        out.push(format!("{} moved{far} to make room.", if names.len() == 1 { format!("{} was", names[0]) } else { format!("{} were", listed(&names)) }));
    }
    if r.length > 0.0 {
        let vias = if r.vias == 0 { String::new() } else { format!(" and {}", plural(r.vias, "via", "vias")) };
        out.push(format!("{:.0} mm of new track{vias}.", r.length));
    }
    if !r.unplaced.is_empty() {
        out.push(format!("No room for {}: make the board larger or let go of something that is locked.", listed(&r.unplaced)));
    }
    out.join(" ")
}

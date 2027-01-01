//! What the routing has brought: the board with its new tracks, the changes as a proposal, and what
//! stayed open with what is in the way.

use crate::ground::What;
use crate::run::Router;
use crate::space::{dist, key, tidy, P, TINY};
use crate::wires::{Kind, Wire};
use electura_core::connectivity::{ratsnest, Ratsnest};
use electura_core::drc::check_with;
use electura_core::geom::{point_in_polygon, segment_distance};
use electura_core::netlist::{natural_cmp, Severity};
use electura_core::proposal::{Change, Proposal};
use electura_core::{Board, Project, Track, Via};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Something that is in the way of a connection.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Blocker {
    /// Key of the item as in a proposal: `c:U3`, `t:t12`, `v:v3`, `k:k1`; `n:GND` for all tracks of a
    /// net; empty for the board edge and cut-outs.
    pub item: String,
    pub text: String,
    /// Where it is in the way.
    pub at: P,
}

/// A connection that stayed open.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Left {
    pub net: String,
    pub from: P,
    pub to: P,
    pub from_item: String,
    pub to_item: String,
    pub from_layer: usize,
    pub to_layer: usize,
    /// Why, in words.
    pub why: String,
    pub blockers: Vec<Blocker>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Connections made, and those that were asked for and are still open.
    pub routed: usize,
    pub open: Vec<Left>,
    /// Length of the new tracks in millimetres, and the number of new vias.
    pub length: f64,
    pub vias: usize,
    /// Nets whose earlier tracks were laid anew or taken away.
    pub redone: Vec<String>,
    /// Nets with tracks that are in places narrower than their rules ask for, but never narrower than
    /// the board allows: between pads that are close together, and where nothing else is left.
    pub narrowed: Vec<String>,
}

/// The result of the routing: a proposal, and its report beside it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Routed {
    #[serde(flatten)]
    pub proposal: Proposal,
    pub report: Report,
}

/// Which tracks and vias of the board are as they were.
struct Kept {
    tracks: Vec<bool>,
    vias: Vec<bool>,
}

fn kept(r: &Router, board: &Board) -> Kept {
    let mut length = vec![0.0; board.tracks.len()];
    let mut vias: Vec<bool> = board.vias.iter().map(|v| !v.auto || v.locked).collect();
    for w in r.w.all() {
        match w.from {
            Some(i) if i < length.len() => length[i] += w.length(),
            Some(i) => vias[i - length.len()] = true,
            None => {}
        }
    }
    let whole = |t: &Track| t.pts.windows(2).map(|s| dist(s[0], s[1])).sum::<f64>();
    let layers = board.stackup.copper.len();
    let tracks = board.tracks.iter().zip(&length).map(|(t, l)| !t.auto || t.locked || t.layer < layers && (whole(t) - l).abs() < 1e-4).collect();
    Kept { tracks, vias }
}

/// The project with the copper as it is now, and which new item is made of which wires' net.
pub fn with_wires(r: &Router) -> (Project, BTreeSet<String>) {
    let mut project = r.project.clone();
    let board = project.board.as_mut().expect("checked when the work began");
    let keep = kept(r, board);
    let count = board.tracks.len();
    let ids = board.tracks.iter().map(|t| &t.id).chain(board.vias.iter().map(|v| &v.id)).chain(board.zones.iter().map(|z| &z.id)).chain(board.keepouts.iter().map(|k| &k.id)).chain(board.drawings.iter().map(|d| &d.id));
    let mut last = ids.filter_map(|id| id.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<u64>().ok()).filter(|n| *n < 1 << 50).max().unwrap_or(0);
    let mut id = |prefix: &str| {
        last += 1;
        format!("{prefix}{last}")
    };
    let mut new = BTreeSet::new();

    let mut it = keep.tracks.iter();
    board.tracks.retain(|_| *it.next().unwrap_or(&true));
    let mut it = keep.vias.iter();
    board.vias.retain(|_| *it.next().unwrap_or(&true));

    let loose = |w: &&Wire| w.from.is_none_or(|i| i < count && !keep.tracks[i]);
    let mut wires: Vec<&Wire> = r.w.all().filter(loose).collect();
    let place = |w: &Wire| match w.kind {
        Kind::Line { layer, a, b } => (layer, key(a).min(key(b)), key(a).max(key(b))),
        Kind::Via { p, .. } => (usize::MAX, key(p), key(p)),
    };
    wires.sort_by_key(|w| (w.net, place(w)));
    let bottom = board.stackup.copper.len().max(1) - 1;
    for chain in chains(&wires) {
        let track = Track { id: id("t"), net: r.g.nets[chain.net].name.clone(), layer: chain.layer, width: tidy([2.0 * chain.half, 0.0])[0], pts: chain.pts, auto: true, ..Default::default() };
        new.insert(format!("t:{}", track.id));
        board.tracks.push(track);
    }
    for w in &wires {
        if let Kind::Via { p, drill } = w.kind {
            let via = Via { id: id("v"), net: r.g.nets[w.net].name.clone(), x: p[0], y: p[1], diameter: tidy([2.0 * w.half, 0.0])[0], drill, from: 0, to: bottom, locked: false, auto: true };
            new.insert(format!("v:{}", via.id));
            board.vias.push(via);
        }
    }
    (project, new)
}

struct Chain {
    net: usize,
    layer: usize,
    half: f64,
    pts: Vec<P>,
}

/// Lines that follow each other, joined to tracks.
fn chains(wires: &[&Wire]) -> Vec<Chain> {
    type End = (usize, usize, i64, (i64, i64));
    let lines: Vec<(usize, usize, f64, P, P)> = wires.iter().filter_map(|w| if let Kind::Line { layer, a, b } = w.kind { Some((w.net, layer, w.half, a, b)) } else { None }).collect();
    let end = |i: usize, p: P| -> End { (lines[i].0, lines[i].1, (lines[i].2 * 1e6).round() as i64, key(p)) };
    let mut at: BTreeMap<End, Vec<usize>> = BTreeMap::new();
    for (i, l) in lines.iter().enumerate() {
        at.entry(end(i, l.3)).or_default().push(i);
        at.entry(end(i, l.4)).or_default().push(i);
    }
    let mut used = vec![false; lines.len()];
    let mut out = Vec::new();
    // From the ends first, then what is left are rings.
    for ends_only in [true, false] {
        for i in 0..lines.len() {
            for (from, to) in [(lines[i].3, lines[i].4), (lines[i].4, lines[i].3)] {
                if used[i] || ends_only && at[&end(i, from)].len() == 2 {
                    continue;
                }
                let mut pts = vec![from, to];
                used[i] = true;
                let mut here = to;
                let mut last = i;
                while let [a, b] = at[&end(last, here)][..] {
                    let next = if a == last { b } else { a };
                    if used[next] {
                        break;
                    }
                    used[next] = true;
                    here = if key(lines[next].3) == key(here) { lines[next].4 } else { lines[next].3 };
                    last = next;
                    pts.push(here);
                }
                out.push(Chain { net: lines[i].0, layer: lines[i].1, half: lines[i].2, pts: straightened(pts) });
            }
        }
    }
    out
}

/// Without the points in the middle of a straight line.
fn straightened(pts: Vec<P>) -> Vec<P> {
    let mut out: Vec<P> = Vec::new();
    for p in pts {
        if let [.., a, b] = out[..] {
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [p[0] - b[0], p[1] - b[1]]);
            if (u[0] * v[1] - u[1] * v[0]).abs() < 1e-9 && u[0] * v[0] + u[1] * v[1] > 0.0 {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// Hold the result against the design rule check, and take back what it finds new faults with. True
/// when there was something: the check has to be made again.
pub fn check(r: &mut Router) -> bool {
    let (now, new) = with_wires(r);
    if new.is_empty() {
        return false;
    }
    let mut bad: BTreeSet<&str> = BTreeSet::new();
    let report = check_with(&now, &r.netlist);
    for i in report.issues.iter().filter(|i| i.severity == Severity::Error && i.code != "unrouted") {
        bad.extend(i.items.iter().filter(|id| new.contains(&format!("t:{id}")) || new.contains(&format!("v:{id}"))).map(String::as_str));
    }
    if bad.is_empty() {
        return false;
    }
    let board = now.board.as_ref().expect("still there");
    let mut spots: Vec<(Option<usize>, P, P)> = Vec::new();
    for t in board.tracks.iter().filter(|t| bad.contains(t.id.as_str())) {
        spots.extend(t.pts.windows(2).map(|s| (Some(t.layer), s[0], s[1])));
    }
    spots.extend(board.vias.iter().filter(|v| bad.contains(v.id.as_str())).map(|v| (None, [v.x, v.y], [v.x, v.y])));
    r.take_back(&|w| {
        let (a, b) = match w.kind {
            Kind::Line { a, b, .. } => (a, b),
            Kind::Via { p, .. } => (p, p),
        };
        spots.iter().any(|(l, p, q)| *l == w.layer() && segment_distance(a, b, *p, *q) < TINY && segment_distance(a, a, *p, *q) < 1e-4 && segment_distance(b, b, *p, *q) < 1e-4)
    })
}

/// The connections that are still open, without the reasons yet.
pub fn left(r: &Router) -> Vec<Left> {
    let (now, _) = with_wires(r);
    let (old, rats) = (ratsnest(&r.project, &r.netlist), ratsnest(&now, &r.netlist));
    let (before, after) = (islands(&old), islands(&rats));
    let lost = |net: &str| after.get(net) > before.get(net);
    let mut open = Vec::new();
    for a in rats.airwires.iter().cloned() {
        let Some(net) = r.g.nets.iter().position(|n| n.name == a.net) else { continue };
        let pads = [r.pad_at(net, a.from, a.from_layer), r.pad_at(net, a.to, a.to_layer)];
        if !(r.wanted[net] && r.asked_for(net, pads) || lost(&a.net)) {
            continue;
        }
        // "A track" says little; where it comes from does.
        let end = |item: String, pad: Option<usize>| match (item.strip_prefix("a "), pad) {
            (Some(what), Some(pad)) => format!("the {what} from {}", r.g.pad_name(pad)),
            _ => item,
        };
        open.push(Left { net: a.net, from: a.from, to: a.to, from_item: end(a.from_item, pads[0]), to_item: end(a.to_item, pads[1]), from_layer: a.from_layer, to_layer: a.to_layer, why: String::new(), blockers: Vec::new() });
    }
    open
}

fn islands(r: &Ratsnest) -> BTreeMap<&str, usize> {
    r.nets.iter().map(|n| (n.name.as_str(), n.islands)).collect()
}

/// Find out what is in the way of a connection.
pub fn explain(r: &mut Router, index: usize) {
    let left = r.left[index].clone();
    let Some(net) = r.g.nets.iter().position(|n| n.name == left.net) else { return };
    let board = r.project.board.as_ref().expect("checked");
    let outline = electura_core::shape::outline(board);
    let outside: Vec<&String> = [(&left.from, &left.from_item), (&left.to, &left.to_item)].into_iter().filter(|(p, _)| outline.len() >= 3 && !point_in_polygon(**p, &outline)).map(|(_, i)| i).collect();
    if let Some(item) = outside.first() {
        let part = item.split(" pad ").next().and_then(|i| i.rsplit(' ').next()).unwrap_or(item);
        r.left[index].why = format!("{part} does not lie on the board. Place it first.");
        r.left[index].blockers = vec![Blocker { item: format!("c:{part}"), text: part.to_string(), at: if outline.len() >= 3 && !point_in_polygon(left.from, &outline) { left.from } else { left.to } }];
        return;
    }
    let space = &r.g.space;
    let place = |p: P, layer: usize| space.nearest(p).map(|n| layer * space.per_layer + n);
    let (Some(from), Some(to)) = (place(left.from, left.from_layer), place(left.to, left.to_layer)) else { return };
    let Some(wires) = r.ask(net, from, to) else {
        r.left[index].why = "The board has one copper layer only, and the two ends are on different sides.".into();
        return;
    };
    let board = r.project.board.as_ref().expect("checked");
    let locked: BTreeSet<&str> = board.tracks.iter().filter(|t| t.locked).map(|t| t.id.as_str()).chain(board.vias.iter().filter(|v| v.locked).map(|v| v.id.as_str())).collect();
    let mut found: Vec<(Blocker, usize)> = Vec::new();
    let mut note = |item: String, text: String, at: P| match found.iter_mut().find(|(b, _)| b.text == text) {
        Some((_, n)) => *n += 1,
        None => found.push((Blocker { item, text, at }, 1)),
    };
    let net_of = |id: &str| board.tracks.iter().find(|t| t.id == id).map(|t| &t.net).or_else(|| board.vias.iter().find(|v| v.id == id).map(|v| &v.net)).cloned().unwrap_or_default();
    for w in &wires {
        let middle = match w.kind {
            Kind::Line { a, b, .. } => [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
            Kind::Via { p, .. } => p,
        };
        r.g.in_the_way(net, &w.shape(), w.layer(), |f| {
            let at = f.shape.pts.first().copied().unwrap_or(middle);
            let how = |id: &str| if locked.contains(id) { "locked" } else { "drawn by hand" };
            match &f.what {
                What::Pad(p) if f.net == Some(net) => _ = p,
                What::Pad(p) => note(format!("c:{}", r.g.pads[*p].reference), r.g.pad_name(*p), at),
                What::Track(id) => note(format!("t:{id}"), format!("a track on {} that is {}", net_of(id), how(id)), at),
                What::Via(id) if f.net != Some(net) => note(format!("v:{id}"), format!("a via on {} that is {}", net_of(id), how(id)), at),
                What::Via(_) => {}
                What::Hole(part) => note(format!("c:{part}"), format!("the hole of {part}"), at),
                What::Edge => note(String::new(), "the edge of the board".into(), middle),
                What::Cutout => note(String::new(), "a cut-out".into(), middle),
                What::Keepout(id) => note(format!("k:{id}"), "a keep-out area".into(), middle),
            }
        });
        for id in r.w.against(&r.g, w) {
            let name = &r.g.nets[r.w.get(id).net].name;
            note(format!("n:{name}"), format!("the tracks of {name}"), middle);
        }
    }
    // Things in the way that stay come first: they are what the user can change.
    found.sort_by_key(|(b, _)| b.text.starts_with("the tracks of"));
    let blockers: Vec<Blocker> = found.into_iter().map(|(b, _)| b).collect();
    let names: Vec<String> = blockers.iter().map(|b| b.text.clone()).collect();
    let rule = &r.g.nets[net];
    r.left[index].why = if names.is_empty() {
        "There is room, but not enough time was given to find the way.".into()
    } else {
        format!("In the way: {}. The track needs {:.2} mm with its clearance.", listed(&names), 2.0 * (rule.half(&r.g) + rule.clearance))
    };
    r.left[index].blockers = blockers;
}

fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] if first.len() < 4 => format!("{} and {last}", first.join(", ")),
        _ => format!("{} and {} more", names[..3].join(", "), names.len() - 3),
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[derive(Default)]
struct OfNet {
    items: Vec<String>,
    added: Vec<(Option<usize>, P, P, f64)>,
    removed: Vec<(Option<usize>, P, P, f64)>,
    length: f64,
    vias: usize,
}

/// The result of the work.
pub fn routed(r: &Router) -> Routed {
    let (project, new) = with_wires(r);
    let (old, now) = (r.project.board.as_ref().expect("checked"), project.board.as_ref().expect("still there"));
    let mut nets: BTreeMap<&str, OfNet> = BTreeMap::new();
    let have: BTreeSet<&str> = now.tracks.iter().map(|t| t.id.as_str()).collect();
    let have_vias: BTreeSet<&str> = now.vias.iter().map(|v| v.id.as_str()).collect();
    let lines = |t: &Track| t.pts.windows(2).map(|s| (Some(t.layer), s[0], s[1], t.width / 2.0)).collect::<Vec<_>>();
    for t in old.tracks.iter().filter(|t| !have.contains(t.id.as_str())) {
        let n = nets.entry(&t.net).or_default();
        n.items.push(format!("t:{}", t.id));
        n.removed.extend(lines(t));
    }
    for v in old.vias.iter().filter(|v| !have_vias.contains(v.id.as_str())) {
        let n = nets.entry(&v.net).or_default();
        n.items.push(format!("v:{}", v.id));
        n.removed.push((None, [v.x, v.y], [v.x, v.y], v.diameter / 2.0));
    }
    for t in now.tracks.iter().filter(|t| new.contains(&format!("t:{}", t.id))) {
        let n = nets.entry(&t.net).or_default();
        n.items.push(format!("t:{}", t.id));
        n.length += t.pts.windows(2).map(|s| dist(s[0], s[1])).sum::<f64>();
        n.added.extend(lines(t));
    }
    for v in now.vias.iter().filter(|v| new.contains(&format!("v:{}", v.id))) {
        let n = nets.entry(&v.net).or_default();
        n.items.push(format!("v:{}", v.id));
        n.vias += 1;
        n.added.push((None, [v.x, v.y], [v.x, v.y], v.diameter / 2.0));
    }

    // A net whose new track lies where another net's old one was needs that one to go: such nets are
    // accepted together or not at all.
    let names: Vec<&str> = nets.keys().copied().collect();
    let mut root: Vec<usize> = (0..names.len()).collect();
    let clearance = |name: &str| electura_core::board::rules_for(&old.rules, name).clearance;
    for i in 0..names.len() {
        for j in (0..names.len()).filter(|&j| j != i) {
            let gap = clearance(names[i]).max(clearance(names[j]));
            let meet = |a: &(Option<usize>, P, P, f64), b: &(Option<usize>, P, P, f64)| (a.0.is_none() || b.0.is_none() || a.0 == b.0) && segment_distance(a.1, a.2, b.1, b.2) < a.3 + b.3 + gap - TINY;
            if nets[names[i]].added.iter().any(|a| nets[names[j]].removed.iter().any(|b| meet(a, b))) {
                let (a, b) = (top(&root, i), top(&root, j));
                root[a.max(b)] = a.min(b);
            }
        }
    }
    let before = ratsnest(&r.project, &r.netlist);
    let after = ratsnest(&project, &r.netlist);
    let (had, has) = (islands(&before), islands(&after));
    let made = |net: &str| had.get(net).copied().unwrap_or(1).saturating_sub(has.get(net).copied().unwrap_or(1));
    let told = |net: &str| {
        let n = &nets[net];
        let what = [(n.length > 0.0).then(|| format!("{:.1} mm", n.length)), (n.vias > 0).then(|| plural(n.vias, "via", "vias"))].into_iter().flatten().collect::<Vec<_>>().join(", ");
        match (made(net), n.added.is_empty()) {
            (_, true) => format!("Take out a track on {net} that no longer fits"),
            (0, _) => format!("Route {net} again: {what}"),
            (c, _) => format!("Route {net}: {}, {what}", plural(c, "connection", "connections")),
        }
    };
    let mut changes: Vec<Change> = Vec::new();
    for i in (0..names.len()).filter(|&i| top(&root, i) == i) {
        let all: Vec<&str> = (0..names.len()).filter(|&j| top(&root, j) == i).map(|j| names[j]).collect();
        // The one with the most to tell first.
        let lead = all.iter().copied().max_by(|a, b| made(a).cmp(&made(b)).then(natural_cmp(b, a))).unwrap_or(names[i]);
        let mut others: Vec<String> = all.iter().filter(|n| **n != lead).map(|n| n.to_string()).collect();
        others.sort_by(|a, b| natural_cmp(a, b));
        let text = if others.is_empty() { told(lead) } else { format!("{}; with new tracks for {} to make room", told(lead), listed(&others)) };
        changes.push(Change { id: format!("net:{lead}"), kind: "route".into(), text, items: all.iter().flat_map(|n| nets[n].items.clone()).collect() });
    }
    changes.sort_by(|a, b| natural_cmp(&a.id, &b.id));

    let mut redone: Vec<String> = nets.iter().filter(|(_, n)| !n.removed.is_empty()).map(|(n, _)| n.to_string()).collect();
    redone.sort_by(|a, b| natural_cmp(a, b));
    let mut narrowed: Vec<String> = now.tracks.iter().filter(|t| new.contains(&format!("t:{}", t.id)) && t.width < electura_core::board::rules_for(&old.rules, &t.net).track_width - TINY).map(|t| t.net.clone()).collect();
    narrowed.sort_by(|a, b| natural_cmp(a, b));
    narrowed.dedup();
    let report = Report {
        routed: before.unrouted.saturating_sub(after.unrouted),
        open: r.left.clone(),
        length: (nets.values().map(|n| n.length).sum::<f64>() * 1000.0).round() / 1000.0,
        vias: nets.values().map(|n| n.vias).sum(),
        redone,
        narrowed,
    };
    let title = if report.routed == 0 { "Route the board".to_string() } else { format!("Route {}", plural(report.routed, "connection", "connections")) };
    Routed { proposal: Proposal { title, summary: summary(&report, changes.is_empty()), project, changes }, report }
}

fn top(root: &[usize], mut a: usize) -> usize {
    while root[a] != a {
        a = root[a];
    }
    a
}

fn summary(r: &Report, unchanged: bool) -> String {
    let mut out = Vec::new();
    match (r.routed, r.open.len()) {
        (0, 0) if unchanged => out.push("Everything that was asked for is routed already.".to_string()),
        (_, 0) => out.push("Everything that was asked for is routed.".to_string()),
        (n, open) => out.push(format!("{} of {} routed; {} stayed open.", n, plural(n + open, "connection", "connections"), if open == 1 { "one".to_string() } else { open.to_string() })),
    }
    if r.length > 0.0 {
        let vias = if r.vias == 0 { String::new() } else { format!(" and {}", plural(r.vias, "via", "vias")) };
        out.push(format!("{:.0} mm of new track{vias}.", r.length));
    }
    if !r.redone.is_empty() {
        out.push(format!("Earlier automatic tracks were changed on {}.", listed(&r.redone)));
    }
    if !r.narrowed.is_empty() {
        out.push(format!("{} narrower than usual where there is no room for more.", if r.narrowed.len() == 1 { format!("The tracks of {} are", r.narrowed[0]) } else { format!("The tracks of {} are", listed(&r.narrowed)) }));
    }
    out.join(" ")
}

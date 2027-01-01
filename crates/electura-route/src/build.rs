//! A board as a [`World`], and what has changed in it back as tracks and vias.
//!
//! Tracks of the board are cut where another track, a via or a pad meets them, and put together where
//! two of the same kind meet end to end: what lies between two joints then moves as one piece.

use crate::curve::*;
use crate::figure::*;
use crate::world::*;
use electura_core::board::{bottom_layer, placed_pads, rules_for, PlacedPad, Shape};
use electura_core::geom::{clearance, convex_pieces, point_in_polygon, point_shape_distance};
use electura_core::lengths::pair_gap;
use electura_core::netlist::Netlist;
use electura_core::pour::hole_clearance;
use electura_core::{shape, Board, PadKind, Project, Track, Via};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What the end of a piece of track, or a cut in it, is held by.
#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    Open,
    Stays,
    Via(usize),
    Joint(usize),
}

struct Run {
    net: usize,
    layer: usize,
    half: f64,
    pts: Vec<P>,
    bows: Vec<Bow>,
    auto: bool,
    locked: bool,
    ends: [At; 2],
    cuts: Vec<(usize, P, At)>,
    bounds: [f64; 4],
}

struct Piece {
    pts: Vec<P>,
    arcs: Vec<shape::Arc>,
    ends: [At; 2],
    sources: Vec<usize>,
    run: usize,
}

fn figure(s: &Shape) -> Figure {
    Figure::new(&s.pts)
}

/// The world of a project's board. Where one of `pins` lies on a track, the track stays: something
/// new begins there.
pub fn world(project: &Project, netlist: &Netlist, pins: &[(P, usize)]) -> Result<World, String> {
    let board = project.board.as_ref().ok_or("the project has no board")?;
    let rules = &board.rules;
    let bottom = bottom_layer(board);
    let pads = placed_pads(project, netlist);

    let mut area = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let outline = shape::outline(board);
    let points = outline.iter().copied().chain(pads.iter().map(|p| [p.x, p.y])).chain(board.tracks.iter().flat_map(|t| t.points().into_owned())).chain(board.vias.iter().map(|v| [v.x, v.y]));
    for p in points.filter(|p| p.iter().all(|v| v.is_finite())) {
        area = join(area, [p[0], p[1], p[0], p[1]]);
    }
    if !area[0].is_finite() {
        area = [0.0; 4];
    }
    let mut w = World::new(grow(area, 5.0), bottom + 1, hole_clearance(rules), rules.edge_clearance.max(0.0));
    let asks = |name: &str| rules_for(rules, name).clearance;
    w.nets[0].clearance = asks("").max(0.0);

    let still = |net: usize, first: usize, last: usize, half: f64, what: What| Item { net, first, last, half, what, fixed: true, new: false };

    // ---- what never moves ------------------------------------------------------------------------
    w.pads = pads.iter().map(|p| (p.reference.clone(), p.number.clone())).collect();
    for (n, pad) in pads.iter().enumerate() {
        let net = if pad.kind == PadKind::Npth { 0 } else { w.net(&pad.net, asks) };
        if pad.kind != PadKind::Npth {
            for s in pad.outlines() {
                w.add(still(net, pad.first_layer, pad.last_layer, s.r.max(0.0), What::Pad(n, figure(&s))));
            }
        }
        if let Some(hole) = pad.hole() {
            w.add(still(net, 0, bottom, hole.r, What::Hole(n, figure(&hole), pad.kind == PadKind::Through)));
        }
    }
    let ring = |pts: &[P]| (0..pts.len()).map(|i| Figure::Line(pts[i], pts[(i + 1) % pts.len()])).collect::<Vec<_>>();
    if outline.len() >= 3 {
        for side in ring(&outline) {
            w.add(still(0, 0, bottom, 0.0, What::Edge(side)));
        }
        w.outline = outline.into_owned();
    }
    for cut in shape::cutouts(board).into_iter().filter(|c| c.len() >= 3) {
        for side in ring(&cut) {
            w.add(still(0, 0, bottom, 0.0, What::Cutout(side)));
        }
        w.cutouts.push(cut.into_owned());
    }
    for (number, k) in board.keepouts.iter().enumerate() {
        w.keepouts.push(k.id.clone());
        if k.outline.len() < 3 || !(k.tracks || k.vias) {
            continue;
        }
        let layers: Vec<usize> = if k.layers.is_empty() { (0..=bottom).collect() } else { k.layers.clone() };
        for piece in convex_pieces(&k.outline) {
            for &l in layers.iter().filter(|l| **l <= bottom) {
                w.add(still(0, l, l, 0.0, What::Keepout { number, figure: Figure::new(&piece), tracks: k.tracks, vias: k.vias }));
            }
        }
    }
    for z in &board.zones {
        let net = w.net(&z.net, asks);
        w.zones.push((net, z.outline.clone()));
    }

    // ---- tracks and vias, and what holds them ----------------------------------------------------
    w.track_ids = board.tracks.iter().map(|t| t.id.clone()).collect();
    w.via_ids = board.vias.iter().map(|v| v.id.clone()).collect();
    let mut runs: Vec<Run> = Vec::with_capacity(board.tracks.len());
    for t in &board.tracks {
        let (pts, bows) = if t.arcs.is_empty() {
            let mut pts: Vec<P> = Vec::with_capacity(t.pts.len());
            for &p in &t.pts {
                if pts.last().is_none_or(|&q| !same(p, q)) {
                    pts.push(p);
                }
            }
            (pts, Vec::new())
        } else {
            laid(&t.path().into_iter().filter(|p| !same(p.from(), p.to())).collect::<Vec<_>>())
        };
        let half = t.width.max(0.0) / 2.0;
        let bounds = pts.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| join(b, [p[0], p[1], p[0], p[1]]));
        runs.push(Run { net: w.net(&t.net, asks), layer: t.layer, half, pts, bows, auto: t.auto, locked: t.locked, ends: [At::Open; 2], cuts: Vec::new(), bounds: grow(bounds, half) });
    }
    let via_nets: Vec<usize> = board.vias.iter().map(|v| w.net(&v.net, asks)).collect();
    let mut by_net: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (i, r) in runs.iter().enumerate().filter(|(_, r)| r.pts.len() >= 2) {
        by_net.entry((r.net, r.layer)).or_default().push(i);
    }
    let mut pads_of: HashMap<usize, Vec<(&PlacedPad, Vec<Shape>)>> = HashMap::new();
    for pad in pads.iter().filter(|p| p.kind != PadKind::Npth) {
        pads_of.entry(w.number(&pad.net).unwrap_or(0)).or_default().push((pad, pad.outlines()));
    }
    let mut vias_of: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, &n) in via_nets.iter().enumerate() {
        vias_of.entry(n).or_default().push(i);
    }
    let on = |v: &Via, layer: usize| v.from.min(v.to) <= layer && layer <= v.from.max(v.to);
    let far = |b: &[f64; 4], p: P, by: f64| p[0] < b[0] - by || p[0] > b[2] + by || p[1] < b[1] - by || p[1] > b[3] + by;
    const CLOSE: f64 = 1e-4;

    for i in 0..runs.len() {
        if runs[i].locked || runs[i].pts.len() < 2 {
            continue;
        }
        let r = &runs[i];
        let tips = [r.pts[0], r.pts[r.pts.len() - 1]];
        let mut ends = r.ends;
        let mut cuts: Vec<(usize, P, At)> = Vec::new();
        for (pad, shapes) in pads_of.get(&r.net).into_iter().flatten().filter(|(p, _)| r.net != 0 && p.first_layer <= r.layer && r.layer <= p.last_layer) {
            let held = tips.map(|p| shapes.iter().any(|s| point_shape_distance(p, s) <= r.half + TOUCH));
            (0..2).filter(|&e| held[e]).for_each(|e| ends[e] = At::Stays);
            let size = pad.w.max(pad.h);
            if !held[0] && !held[1] && !far(&r.bounds, [pad.x, pad.y], size) && r.pts.windows(2).any(|s| shapes.iter().any(|q| clearance(q, &Shape::capsule(s[0], s[1], r.half)) <= TOUCH)) {
                let (k, q, _) = nearest(&r.pts, [pad.x, pad.y]);
                cuts.push((k, q, At::Stays));
            }
        }
        for &(p, _) in pins.iter().filter(|p| p.1 == r.layer) {
            let (k, q, d) = nearest(&r.pts, p);
            // A point on an arc is not exactly on the lines that stand for it.
            if d <= if r.bows.is_empty() { CLOSE } else { 2.0 * shape::ERROR } {
                cuts.push((k, q, At::Stays));
            }
        }
        for &j in &by_net[&(r.net, r.layer)] {
            let o = &runs[j];
            if j == i || !o.locked || r.net == 0 || !overlap(&r.bounds, &o.bounds) {
                continue;
            }
            for e in 0..2 {
                if ends[e] == At::Open && nearest(&o.pts, tips[e]).2 <= r.half + o.half + TOUCH {
                    ends[e] = At::Stays;
                }
            }
            for tip in [o.pts[0], o.pts[o.pts.len() - 1]] {
                let (k, q, d) = nearest(&r.pts, tip);
                if d <= r.half + o.half + TOUCH {
                    cuts.push((k, q, At::Stays));
                }
            }
        }
        for &v in vias_of.get(&r.net).into_iter().flatten().filter(|_| r.net != 0) {
            let via = &board.vias[v];
            let (p, reach) = ([via.x, via.y], via.diameter / 2.0 + r.half + TOUCH);
            if !on(via, r.layer) || far(&r.bounds, p, reach) {
                continue;
            }
            let hold = if via.locked { At::Stays } else { At::Via(v) };
            let held = tips.map(|t| dist(t, p) <= reach);
            for e in 0..2 {
                if held[e] && ends[e] != At::Stays {
                    ends[e] = hold;
                }
            }
            let (k, q, d) = nearest(&r.pts, p);
            if !held[0] && !held[1] && d <= reach {
                cuts.push((k, q, hold));
            }
        }
        (runs[i].ends, runs[i].cuts) = (ends, cuts);
    }

    // Ends that lie on another track.
    let mut joints: Vec<(P, usize, usize)> = Vec::new();
    let mut known: HashMap<(usize, usize, (i64, i64)), usize> = HashMap::new();
    let mut joint = |net: usize, layer: usize, p: P| {
        *known.entry((net, layer, key(p))).or_insert_with(|| {
            joints.push((p, net, layer));
            joints.len() - 1
        })
    };
    for i in 0..runs.len() {
        if runs[i].locked || runs[i].pts.len() < 2 {
            continue;
        }
        for e in 0..2 {
            let r = &runs[i];
            if r.ends[e] != At::Open {
                continue;
            }
            let tip = if e == 0 { r.pts[0] } else { r.pts[r.pts.len() - 1] };
            let mut best: Option<(f64, usize, usize, P)> = None;
            for &j in by_net[&(r.net, r.layer)].iter().filter(|&&j| j != i && r.net != 0) {
                let o = &runs[j];
                let reach = r.half + o.half + TOUCH;
                if o.locked || far(&o.bounds, tip, reach) {
                    continue;
                }
                let (k, q, d) = nearest(&o.pts, tip);
                if d <= reach && best.is_none_or(|b| d < b.0) {
                    best = Some((d, j, k, q));
                }
            }
            runs[i].ends[e] = match best {
                None => At::Stays,
                Some((_, j, k, q)) => {
                    let (net, layer) = (runs[j].net, runs[j].layer);
                    let n = runs[j].pts.len();
                    let end = (0..2).find(|&f| dist(runs[j].pts[if f == 0 { 0 } else { n - 1 }], q) <= CLOSE);
                    match end {
                        Some(f) if runs[j].ends[f] != At::Open => runs[j].ends[f],
                        Some(f) => {
                            let at = At::Joint(joint(net, layer, runs[j].pts[if f == 0 { 0 } else { n - 1 }]));
                            runs[j].ends[f] = at;
                            at
                        }
                        None => {
                            let at = At::Joint(joint(net, layer, q));
                            runs[j].cuts.push((k, q, at));
                            at
                        }
                    }
                }
            };
        }
    }

    // Vias that sit on a pad, a locked track or each other stay.
    let stays: Vec<bool> = board.vias.iter().enumerate().map(|(i, v)| {
        let (p, r, net) = ([v.x, v.y], v.diameter / 2.0, via_nets[i]);
        v.locked
            || pads_of.get(&net).into_iter().flatten().any(|(pad, shapes)| pad.first_layer <= v.from.max(v.to) && v.from.min(v.to) <= pad.last_layer && shapes.iter().any(|s| point_shape_distance(p, s) <= r + TOUCH))
            || vias_of[&net].iter().any(|&j| j != i && dist([board.vias[j].x, board.vias[j].y], p) <= r + board.vias[j].diameter / 2.0 + TOUCH)
            || (0..=bottom).filter(|&l| on(v, l)).any(|l| by_net.get(&(net, l)).into_iter().flatten().any(|&j| runs[j].locked && nearest(&runs[j].pts, p).2 <= r + runs[j].half + TOUCH))
    }).collect();

    // ---- pieces ----------------------------------------------------------------------------------
    let mut pieces: Vec<Option<Piece>> = Vec::new();
    for (i, r) in runs.iter_mut().enumerate().filter(|(_, r)| !r.locked && r.pts.len() >= 2) {
        let (pts, arcs) = (&r.pts, r.bows.iter().map(|b| b.arc).collect::<Vec<_>>());
        r.cuts.sort_by(|a, b| a.0.cmp(&b.0).then(dist(pts[a.0], a.1).total_cmp(&dist(pts[b.0], b.1))).then(rank(b.2).cmp(&rank(a.2))));
        let (mut line, mut from, mut next) = (vec![pts[0]], r.ends[0], 1);
        let last = pts[pts.len() - 1];
        for &(k, q, at) in &r.cuts {
            if same(q, pts[0]) || same(q, last) {
                continue;
            }
            while next <= k {
                line.push(pts[next]);
                next += 1;
            }
            if same(q, line[0]) {
                continue;
            }
            if !same(q, line[line.len() - 1]) {
                line.push(q);
            }
            pieces.push(Some(Piece { pts: std::mem::replace(&mut line, vec![q]), arcs: arcs.clone(), ends: [from, at], sources: vec![i], run: i }));
            from = at;
        }
        line.extend(&pts[next..]);
        pieces.push(Some(Piece { pts: line, arcs, ends: [from, r.ends[1]], sources: vec![i], run: i }));
    }

    // Put together what meets end to end.
    let mut at_joint: Vec<Vec<(usize, usize)>> = vec![Vec::new(); joints.len()];
    for (i, p) in pieces.iter().enumerate() {
        for e in 0..2 {
            if let At::Joint(j) = p.as_ref().expect("all are there").ends[e] {
                at_joint[j].push((i, e));
            }
        }
    }
    for j in 0..joints.len() {
        let [(a, ea), (b, eb)] = at_joint[j][..] else { continue };
        let alike = |x: &Run, y: &Run| x.half == y.half && x.auto == y.auto;
        let (pa, pb) = (pieces[a].as_ref().expect("in the list"), pieces[b].as_ref().expect("in the list"));
        let tip = |p: &Piece, e: usize| if e == 0 { p.pts[0] } else { p.pts[p.pts.len() - 1] };
        if a == b || !alike(&runs[pa.run], &runs[pb.run]) || !same(tip(pa, ea), tip(pb, eb)) {
            continue;
        }
        let (Some(mut first), Some(mut second)) = (pieces[a].take(), pieces[b].take()) else { continue };
        let turned = |arcs: &mut Vec<shape::Arc>| arcs.iter_mut().for_each(|a| *a = shape::Arc { from: a.to, to: a.from, angle: -a.angle, ..*a });
        if ea == 0 {
            first.pts.reverse();
            turned(&mut first.arcs);
            first.ends.reverse();
            first.sources.reverse();
        }
        if eb == 1 {
            second.pts.reverse();
            turned(&mut second.arcs);
            second.ends.reverse();
            second.sources.reverse();
        }
        first.pts.extend(&second.pts[1..]);
        first.arcs.extend(second.arcs);
        for s in second.sources {
            if !first.sources.contains(&s) {
                first.sources.push(s);
            }
        }
        first.ends[1] = second.ends[1];
        at_joint[j].clear();
        for (e, end) in first.ends.iter().enumerate() {
            if let At::Joint(k) = *end {
                at_joint[k].retain(|x| x.0 != a && x.0 != b);
                at_joint[k].push((a, e));
            }
        }
        // A ring has both ends at one joint.
        if let [At::Joint(k), At::Joint(l)] = first.ends {
            if k == l {
                at_joint[k].retain(|x| x.0 != a);
                at_joint[k].extend([(a, 0), (a, 1)]);
            }
        }
        pieces[a] = Some(first);
    }

    // ---- items -----------------------------------------------------------------------------------
    for r in runs.iter().enumerate().filter(|(_, r)| r.locked && r.pts.len() >= 2) {
        let line = Line { pts: r.1.pts.clone(), bows: r.1.bows.clone(), radius: 0.0, ends: [None; 2], sources: vec![r.0], auto: r.1.auto };
        w.add(still(r.1.net, r.1.layer, r.1.layer, r.1.half, What::Line(line)));
    }
    let mut via_items = Vec::with_capacity(board.vias.len());
    for (i, v) in board.vias.iter().enumerate() {
        let p = [v.x, v.y];
        let zones = (0..w.zones.len()).filter(|&z| w.zones[z].0 == via_nets[i] && point_in_polygon(p, &w.zones[z].1)).collect();
        let dot = Dot { p, drill: v.drill.max(1e-3), lines: Vec::new(), source: Some(i), auto: v.auto, zones };
        via_items.push(w.add(Item { net: via_nets[i], first: v.from.min(v.to), last: v.from.max(v.to), half: v.diameter / 2.0, what: What::Dot(dot), fixed: stays[i], new: false }));
    }
    let mut joint_items: Vec<Option<Id>> = vec![None; joints.len()];
    for piece in pieces.into_iter().flatten() {
        let r = &runs[piece.run];
        let mut dots = [None; 2];
        for e in 0..2 {
            dots[e] = match piece.ends[e] {
                At::Via(v) if !stays[v] => Some(via_items[v]),
                At::Joint(j) => {
                    let (p, net, layer) = joints[j];
                    Some(*joint_items[j].get_or_insert_with(|| {
                        let dot = Dot { p, drill: 0.0, lines: Vec::new(), source: None, auto: false, zones: Vec::new() };
                        w.add(Item { net, first: layer, last: layer, half: 0.0, what: What::Dot(dot), fixed: false, new: false })
                    }))
                }
                _ => None,
            };
        }
        let (pts, bows) = if piece.arcs.is_empty() { (piece.pts, Vec::new()) } else { laid(&recover(&piece.pts, &piece.arcs)) };
        let line = Line { pts, radius: usual(&bows), bows, ends: dots, sources: piece.sources, auto: r.auto };
        let id = w.add(Item { net: r.net, first: r.layer, last: r.layer, half: r.half, what: What::Line(line), fixed: false, new: false });
        for (e, dot) in dots.into_iter().enumerate() {
            let Some(d) = dot else { continue };
            let mut item = w.get(d).clone();
            if let What::Dot(x) = &mut item.what {
                x.lines.push((id, e));
                if x.drill <= 0.0 {
                    item.half = item.half.max(r.half);
                }
            }
            w.set(d, Some(item));
        }
    }

    for p in &rules.pairs {
        if let (Some(a), Some(b), Some(gap)) = (w.number(&p.nets[0]), w.number(&p.nets[1]), pair_gap(rules, &p.nets[0], &p.nets[1])) {
            if w.nets[a].partner.is_none() && w.nets[b].partner.is_none() {
                w.nets[a].partner = Some((b, gap));
                w.nets[b].partner = Some((a, gap));
            }
        }
    }
    Ok(w)
}

fn rank(at: At) -> u8 {
    match at {
        At::Stays => 3,
        At::Via(_) => 2,
        At::Joint(_) => 1,
        At::Open => 0,
    }
}

/// What changes on the board: tracks and vias to put in the place of those with the same id, new ones
/// (without an id), and the ids of those that go.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    pub removed: Vec<String>,
}

impl Patch {
    pub fn is_empty(&self) -> bool {
        *self == Patch::default()
    }

    /// Make these changes to a board. New tracks and vias get ids; the result is those of them.
    pub fn apply(&self, board: &mut Board) -> Vec<String> {
        let mut last = board.tracks.iter().map(|t| &t.id).chain(board.vias.iter().map(|v| &v.id)).filter_map(|id| number(id)).max().unwrap_or(0);
        let mut made = Vec::new();
        let mut name = |id: &mut String, letter: char| {
            last += 1;
            *id = format!("{letter}{last}");
            made.push(id.clone());
        };
        board.tracks.retain(|t| !self.removed.contains(&t.id));
        board.vias.retain(|v| !self.removed.contains(&v.id));
        for t in &self.tracks {
            match board.tracks.iter_mut().find(|o| o.id == t.id) {
                Some(old) if !t.id.is_empty() => old.clone_from(t),
                _ => {
                    let mut t = t.clone();
                    name(&mut t.id, 't');
                    board.tracks.push(t);
                }
            }
        }
        for v in &self.vias {
            match board.vias.iter_mut().find(|o| o.id == v.id) {
                Some(old) if !v.id.is_empty() => old.clone_from(v),
                _ => {
                    let mut v = v.clone();
                    name(&mut v.id, 'v');
                    board.vias.push(v);
                }
            }
        }
        made
    }
}

/// The number at the end of an id.
fn number(id: &str) -> Option<u64> {
    let digits = id.len() - id.bytes().rev().take_while(u8::is_ascii_digit).count();
    id[digits..].parse().ok()
}

/// What was changed in a world since `mark`.
pub fn patch(w: &World, mark: usize) -> Patch {
    let mut out = Patch::default();
    // The tracks that something was changed on, and every line that is a part of them.
    let mut touched: BTreeSet<usize> = BTreeSet::new();
    let mut ways: BTreeMap<Id, usize> = BTreeMap::new();
    let mut fresh: Vec<Id> = Vec::new();
    for (id, before) in w.since(mark) {
        let Some(now) = w.find(id) else {
            let old = before.map(|b| &b.what);
            match old {
                Some(What::Line(l)) => touched.extend(&l.sources),
                Some(What::Dot(d)) => out.removed.extend(d.source.map(|s| w.via_ids[s].clone())),
                _ => {}
            }
            continue;
        };
        if before == Some(now) {
            continue;
        }
        match &now.what {
            What::Line(_) if now.new => fresh.push(id),
            What::Line(l) if before.and_then(|b| b.line()).is_none_or(|b| b.pts != l.pts) => touched.extend(&l.sources),
            What::Dot(d) if d.drill > 0.0 && before.and_then(|b| b.dot()).is_none_or(|b| b.p != d.p) => out.vias.push(Via {
                id: d.source.map_or(String::new(), |s| w.via_ids[s].clone()),
                net: w.nets[now.net].name.clone(),
                x: d.p[0],
                y: d.p[1],
                diameter: round(now.half * 2.0),
                drill: d.drill,
                from: now.first,
                to: now.last,
                locked: false,
                auto: d.auto,
            }),
            _ => {}
        }
    }
    loop {
        let before = (touched.len(), ways.len());
        for (id, item) in w.all() {
            let Some(l) = item.line().filter(|l| !item.new && !item.fixed && l.sources.iter().any(|s| touched.contains(s))) else { continue };
            ways.insert(id, l.sources[0]);
            touched.extend(&l.sources);
        }
        if (touched.len(), ways.len()) == before {
            break;
        }
    }
    let track = |id: String, net: usize, layer: usize, half: f64, path: &[shape::Piece], auto: bool| {
        let (pts, arcs) = shape::kept_of(&merged(path));
        Track { id, net: w.nets[net].name.clone(), layer, width: round(half * 2.0), pts, arcs, auto, ..Default::default() }
    };

    // Lines of one track that still follow each other are one track again.
    let mut lines: Vec<(Id, Vec<shape::Piece>, Vec<usize>)> = ways.keys().filter_map(|&id| w.get(id).line().map(|l| (id, l.path(), l.sources.clone()))).filter(|l| !l.1.is_empty()).collect();
    let mut i = 0;
    while i < lines.len() {
        let next = (0..lines.len()).find_map(|j| {
            if i == j || w.get(lines[i].0).half != w.get(lines[j].0).half || !lines[i].2.iter().any(|s| lines[j].2.contains(s)) {
                return None;
            }
            let ends = |k: usize| [lines[k].1[0].from(), lines[k].1[lines[k].1.len() - 1].to()];
            let (a, b) = (ends(i), ends(j));
            (0..2).flat_map(|e| (0..2).map(move |f| (e, f))).find(|&(e, f)| same(a[e], b[f])).map(|(e, f)| (j, e, f))
        });
        let Some((j, e, f)) = next else {
            i += 1;
            continue;
        };
        let (_, mut more, sources) = lines.remove(j);
        if j < i {
            i -= 1;
        }
        if e == 0 {
            lines[i].1 = reversed(&lines[i].1);
        }
        if f == 1 {
            more = reversed(&more);
        }
        lines[i].1.extend(more);
        for s in sources {
            if !lines[i].2.contains(&s) {
                lines[i].2.push(s);
            }
        }
    }
    let mut used: BTreeSet<usize> = BTreeSet::new();
    for (id, path, sources) in lines {
        let item = w.get(id);
        if path.iter().map(shape::Piece::length).sum::<f64>() <= TOUCH {
            continue;
        }
        let own = sources.iter().copied().find(|s| !used.contains(s));
        used.extend(own);
        out.tracks.push(track(own.map_or(String::new(), |s| w.track_ids[s].clone()), item.net, item.first, item.half, &path, item.line().is_some_and(|l| l.auto)));
    }
    out.removed.extend(touched.iter().filter(|s| !used.contains(s)).map(|s| w.track_ids[*s].clone()));

    // What was drawn, put together where one stretch follows the other.
    let mut drawn: Vec<(usize, usize, f64, Vec<shape::Piece>)> = Vec::new();
    for id in fresh {
        let item = w.get(id);
        let Some(l) = item.line() else { continue };
        let before = drawn.iter_mut().rev().find(|d| (d.0, d.1, d.2) == (item.net, item.first, item.half) && d.3.last().is_some_and(|q| same(q.to(), l.pts[0])));
        match before {
            Some(d) => d.3.extend(l.path()),
            None => drawn.push((item.net, item.first, item.half, l.path())),
        }
    }
    for (net, layer, half, path) in drawn {
        let new = track(String::new(), net, layer, half, &path, false);
        if new.pts.len() >= 2 {
            out.tracks.push(new);
        }
    }
    out
}

fn round(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

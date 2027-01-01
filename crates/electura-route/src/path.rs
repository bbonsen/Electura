//! The way of a track around what stays.
//!
//! Around everything near the line that is in the way an outline is laid that keeps the distance. The
//! line and these outlines cut each other into short stretches; the shortest way over the stretches
//! that are really free is the way around, on whichever side that is. Then corners are cut where
//! there is room. The outlines only offer places: whether a stretch is free is measured on the true
//! shapes, by the measure of the design rule check.

use crate::curve::*;
use crate::figure::*;
use crate::world::*;
use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::hash::{BuildHasherDefault, Hasher};

pub struct Way<'a> {
    pub w: &'a World,
    pub probe: Probe,
    /// What the track has to go around.
    pub solid: &'a dyn Fn(Id) -> bool,
    /// How much may still be done for this step of the pointer: one for each look at the board.
    pub work: &'a Cell<usize>,
}

/// A way along an outline counts for this much more than one along the line as it was drawn.
const ASIDE: f64 = 1.3;

/// How far around a place to look for a way, in millimetres: first close by, then further.
const MARGINS: [f64; 3] = [1.6, 5.0, 14.0];

/// Numbers as keys of a map that is made anew for every look for a way: quick is what matters.
#[derive(Default)]
struct Quick(u64);

impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 29
    }
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|b| self.write_u64(u64::from(*b)));
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn write_i64(&mut self, n: i64) {
        self.write_u64(n as u64);
    }
    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

type Map<K, V> = HashMap<K, V, BuildHasherDefault<Quick>>;

struct Hop {
    cost: f64,
    node: usize,
}
impl PartialEq for Hop {
    fn eq(&self, o: &Hop) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Hop {}
impl PartialOrd for Hop {
    fn partial_cmp(&self, o: &Hop) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Hop {
    fn cmp(&self, o: &Hop) -> Ordering {
        o.cost.total_cmp(&self.cost).then(o.node.cmp(&self.node))
    }
}

/// A straight stretch a way may follow, with the places where others cut it.
struct Rail {
    a: P,
    b: P,
    /// A part of the line itself.
    own: bool,
    cuts: Vec<(f64, usize)>,
}

#[derive(Default)]
struct Nodes {
    at: Vec<P>,
    known: Map<(i64, i64), usize>,
}

impl Nodes {
    fn number(&mut self, p: P) -> usize {
        *self.known.entry(key(p)).or_insert_with(|| {
            self.at.push(p);
            self.at.len() - 1
        })
    }
}

fn within(p: P, b: &[f64; 4]) -> bool {
    b[0] <= p[0] && p[0] <= b[2] && b[1] <= p[1] && p[1] <= b[3]
}

fn box_of(a: P, b: P) -> [f64; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]
}

impl Way<'_> {
    pub fn free(&self, a: P, b: P) -> bool {
        let left = self.work.get();
        self.work.set(left.saturating_sub(1));
        left > 0 && self.w.free(&self.probe, a, b, self.solid)
    }

    pub fn all_free(&self, pts: &[P]) -> bool {
        pts.windows(2).all(|s| self.free(s[0], s[1]))
    }

    /// A line that had arcs, or is to have some, with its corners rounded off as far as there is room.
    pub fn rounded(&self, pts: &[P], wants: &[Want], rest: &[electura_core::shape::Arc], radius: f64) -> Rounded {
        rounded(pts, wants, rest, radius, &|a, b| self.free(a, b))
    }

    /// What is in the way of a stretch.
    pub fn blockers(&self, a: P, b: P) -> Vec<Id> {
        let mut out = Vec::new();
        self.w.clashes(&self.probe, a, b, |id, _| {
            if (self.solid)(id) && !out.contains(&id) {
                out.push(id);
            }
        });
        out.sort_unstable();
        out
    }

    /// The line, led around what is in its way. Its ends stay. If there is no way: what blocks it.
    pub fn around(&self, line: &[P]) -> Result<Vec<P>, Vec<Id>> {
        let mut pts = simplify(line);
        let (Some(&first), Some(&last)) = (pts.first(), pts.last()) else { return Ok(pts) };
        for end in [first, last] {
            let blocked = self.blockers(end, end);
            if !blocked.is_empty() {
                return Err(blocked);
            }
        }
        for _ in 0..24 {
            let Some(k) = pts.windows(2).position(|s| !self.free(s[0], s[1])) else { return Ok(pts) };
            let blocked = self.blockers(pts[k], pts[k + 1]);
            if self.work.get() == 0 {
                return Err(blocked);
            }
            let focus = self.focus(pts[k], pts[k + 1]);
            let next = MARGINS.iter().find_map(|m| self.detour(&pts, grow(focus, m + self.probe.half)));
            pts = next.ok_or(blocked)?;
        }
        let blocked = pts.windows(2).flat_map(|s| self.blockers(s[0], s[1])).collect::<Vec<_>>();
        if blocked.is_empty() { Ok(pts) } else { Err(blocked) }
    }

    fn hull(&self, id: Id, figure: &Figure) -> Option<Vec<P>> {
        let need = self.w.need(&self.probe, id)?;
        Some(around(figure, (need + self.w.get(id).half + self.probe.half).max(0.0)))
    }

    /// The part of a stretch where something is in its way, at the first such place.
    fn focus(&self, a: P, b: P) -> [f64; 4] {
        let mut spans: Vec<(f64, f64)> = Vec::new();
        let d = sub(b, a);
        self.w.figures(box_of(a, b), |id, f| {
            if !(self.solid)(id) {
                return;
            }
            let Some(ring) = self.hull(id, f) else { return };
            // Where the stretch is inside a convex ring.
            let (mut t0, mut t1) = (0.0f64, 1.0f64);
            let turn = if area(&ring) >= 0.0 { 1.0 } else { -1.0 };
            for i in 0..ring.len() {
                let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
                let e = sub(q, p);
                let (at, by) = (cross(e, sub(a, p)) * turn, cross(e, d) * turn);
                if by.abs() < 1e-12 {
                    if at < 0.0 {
                        return;
                    }
                } else if by > 0.0 {
                    t0 = t0.max(-at / by);
                } else {
                    t1 = t1.min(-at / by);
                }
            }
            // One it only runs along is not in the way.
            if t1 - t0 > 1e-9 && self.near(id, f, add(a, d, t0), add(a, d, t1)) {
                spans.push((t0, t1));
            }
        });
        spans.sort_by(|x, y| x.0.total_cmp(&y.0));
        let (mut t0, mut t1) = spans.first().copied().unwrap_or((0.0, 1.0));
        for s in &spans {
            if s.0 <= t1 {
                t1 = t1.max(s.1);
            }
        }
        (t0, t1) = (t0.clamp(0.0, 1.0), t1.clamp(0.0, 1.0));
        box_of(add(a, d, t0), add(a, d, t1))
    }

    fn near(&self, id: Id, f: &Figure, a: P, b: P) -> bool {
        let need = self.w.need(&self.probe, id).unwrap_or(f64::NEG_INFINITY);
        f.distance(a, b) - self.w.get(id).half - self.probe.half < need - 0.9 * TOUCH
    }

    /// The line with the part inside `window` led around everything there.
    fn detour(&self, pts: &[P], window: [f64; 4]) -> Option<Vec<P>> {
        let mut rings: Vec<Vec<P>> = Vec::new();
        self.w.figures(window, |id, f| {
            if (self.solid)(id) {
                if let Some(ring) = self.hull(id, f) {
                    rings.push(ring);
                }
            }
        });
        if rings.len() > 260 {
            return None;
        }
        let mut nodes = Nodes::default();
        nodes.known.reserve(rings.len() * 24);
        let mut rails: Vec<Rail> = Vec::new();
        let mut rail = |a: P, b: P, own: bool, nodes: &mut Nodes| {
            let mut cuts = Vec::with_capacity(8);
            cuts.extend([(0.0, nodes.number(a)), (1.0, nodes.number(b))]);
            rails.push(Rail { a, b, own, cuts });
        };
        for s in pts.windows(2) {
            rail(s[0], s[1], true, &mut nodes);
        }
        for ring in &rings {
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                if !same(a, b) && overlap(&box_of(a, b), &window) {
                    rail(a, b, false, &mut nodes);
                }
            }
        }
        // Where the line enters and leaves the window.
        for r in rails.iter_mut().filter(|r| r.own) {
            let d = sub(r.b, r.a);
            for (axis, side) in [(0, window[0]), (1, window[1]), (0, window[2]), (1, window[3])] {
                let t = (side - r.a[axis]) / d[axis];
                if t.is_finite() && t > 0.0 && t < 1.0 {
                    let p = tidy(add(r.a, d, t));
                    if within(p, &grow(window, 1e-5)) {
                        r.cuts.push((t, nodes.number(p)));
                    }
                }
            }
        }
        // Laying everything out costs time too.
        self.work.set(self.work.get().saturating_sub(rails.len() / 4));
        self.cut(&mut rails, &mut nodes);

        // From each node: (other node, length, along the line, checked).
        let mut ways: Vec<Vec<(usize, f64, bool)>> = (0..nodes.at.len()).map(|_| Vec::with_capacity(4)).collect();
        for r in &mut rails {
            r.cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            for s in r.cuts.windows(2) {
                let (a, b) = (s[0].1, s[1].1);
                if a != b {
                    let d = dist(nodes.at[a], nodes.at[b]) * if r.own { 1.0 } else { ASIDE };
                    ways[a].push((b, d, r.own));
                    ways[b].push((a, d, r.own));
                }
            }
        }
        let (start, goal) = (nodes.number(pts[0]), nodes.number(pts[pts.len() - 1]));
        if start == goal {
            // A ring stays as it is.
            return None;
        }
        let mut best: Vec<(f64, usize)> = vec![(f64::INFINITY, usize::MAX); nodes.at.len()];
        let mut open: Map<(usize, usize), bool> = Map::default();
        open.reserve(nodes.at.len());
        let mut heap = BinaryHeap::with_capacity(nodes.at.len());
        best[start].0 = 0.0;
        heap.push(Hop { cost: dist(pts[0], nodes.at[goal]), node: start });
        while let Some(Hop { cost, node }) = heap.pop() {
            if node == goal {
                break;
            }
            let here = best[node].0;
            if cost > here + dist(nodes.at[node], nodes.at[goal]) + 1e-9 {
                continue;
            }
            for &(to, d, own) in &ways[node] {
                if here + d >= best[to].0 - 1e-12 {
                    continue;
                }
                let (a, b) = (nodes.at[node], nodes.at[to]);
                let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                let inside = within(middle, &window);
                if !inside && !own {
                    continue;
                }
                // What is wrong elsewhere on the line is dealt with later.
                if inside && !*open.entry((node.min(to), node.max(to))).or_insert_with(|| self.free(a, b)) {
                    continue;
                }
                best[to] = (here + d, node);
                heap.push(Hop { cost: here + d + dist(b, nodes.at[goal]), node: to });
            }
        }
        if !best[goal].0.is_finite() {
            return None;
        }
        let mut way = vec![nodes.at[goal]];
        let mut n = goal;
        while n != start {
            n = best[n].1;
            way.push(nodes.at[n]);
        }
        way.reverse();
        let way = simplify(&way);
        let ahead = way.iter().zip(pts).take_while(|(a, b)| same(**a, **b)).count().clamp(1, way.len() - 1);
        let behind = way.iter().rev().zip(pts.iter().rev()).take_while(|(a, b)| same(**a, **b)).count().clamp(1, way.len() - ahead);
        let end = way.len() - behind;
        Some(self.tighten(way, ahead, end))
    }

    /// Find where the rails cut each other.
    fn cut(&self, rails: &mut [Rail], nodes: &mut Nodes) {
        let boxes: Vec<[f64; 4]> = rails.iter().map(|r| grow(box_of(r.a, r.b), 2.0 * TOUCH)).collect();
        let mut order: Vec<usize> = (0..rails.len()).collect();
        order.sort_by(|&a, &b| boxes[a][0].total_cmp(&boxes[b][0]));
        for x in 0..order.len() {
            let i = order[x];
            for &j in &order[x + 1..] {
                if boxes[j][0] > boxes[i][2] {
                    break;
                }
                if boxes[i][1] > boxes[j][3] || boxes[j][1] > boxes[i][3] || rails[i].own && rails[j].own {
                    continue;
                }
                let (a, b, c, d) = (rails[i].a, rails[i].b, rails[j].a, rails[j].b);
                let (u, v) = (sub(b, a), sub(d, c));
                let (lu, lv) = (dist(a, b), dist(c, d));
                let n = cross(u, v);
                if n.abs() < 1e-7 * lu * lv {
                    // Side by side: they meet where the end of one is on the other.
                    if cross(u, sub(c, a)).abs() > 1.5 * TOUCH * lu {
                        continue;
                    }
                    for p in [c, d] {
                        let t = dot(sub(p, a), u) / (lu * lu);
                        if (0.0..=1.0).contains(&t) {
                            let k = nodes.number(p);
                            rails[i].cuts.push((t, k));
                        }
                    }
                    for p in [a, b] {
                        let t = dot(sub(p, c), v) / (lv * lv);
                        if (0.0..=1.0).contains(&t) {
                            let k = nodes.number(p);
                            rails[j].cuts.push((t, k));
                        }
                    }
                    continue;
                }
                let (t, s) = (cross(sub(c, a), v) / n, cross(sub(c, a), u) / n);
                let (et, es) = (1.5 * TOUCH / lu, 1.5 * TOUCH / lv);
                if t < -et || t > 1.0 + et || s < -es || s > 1.0 + es {
                    continue;
                }
                let k = nodes.number(tidy(add(a, u, t.clamp(0.0, 1.0))));
                rails[i].cuts.push((t.clamp(0.0, 1.0), k));
                rails[j].cuts.push((s.clamp(0.0, 1.0), k));
            }
        }
    }

    /// Take out corners and cut them where there is room, between the corners `from` and `to` (that
    /// one not included) and their neighbours.
    pub fn tighten(&self, mut pts: Vec<P>, from: usize, mut to: usize) -> Vec<P> {
        let from = from.max(1);
        'again: for _ in 0..24 {
            let end = to.min(pts.len() - 1);
            for i in from - 1..end {
                for j in (i + 2..=(i + 6).min(end)).rev() {
                    let have = length(&pts[i..=j]);
                    for posture in [Posture::Diagonal, Posture::Straight] {
                        let way = bend(pts[i], pts[j], posture);
                        let l = length(&way);
                        let better = l < have - 1e-5 || l < have + 1e-5 && way.len() < j - i + 1;
                        if better && self.all_free(&way) {
                            let new = way.len();
                            pts.splice(i..=j, way);
                            to = (end + new).saturating_sub(j - i + 1).max(from);
                            continue 'again;
                        }
                    }
                }
            }
            for i in from..end {
                let (a, b, c) = (pts[i - 1], pts[i], pts[i + 1]);
                let (Some(u), Some(v)) = (unit(b, a), unit(b, c)) else { continue };
                let cos = dot(u, v);
                if cos < -0.1 {
                    continue;
                }
                // At a sharp corner the cut meets the other side at a right angle, which is cut next.
                let k = if cos > 0.1 { cos } else { 1.0 };
                let most = dist(a, b).min(dist(b, c) / k);
                for part in [1.0, 0.5, 0.25, 0.125] {
                    let d = most * part;
                    if d < 0.03 {
                        break;
                    }
                    let d = if part < 1.0 { (d * 1000.0).floor() / 1000.0 } else { d };
                    let (p, q) = (tidy(add(b, u, d)), tidy(add(b, v, d * k)));
                    if self.free(p, q) {
                        let before = pts.len();
                        let mut new = pts[..i].to_vec();
                        new.extend([p, q]);
                        new.extend(&pts[i + 1..]);
                        pts = simplify(&new);
                        to = (end + pts.len()).saturating_sub(before).max(from);
                        continue 'again;
                    }
                }
            }
            break;
        }
        pts
    }

    /// The nearest place to `p` where the probe may be by itself.
    pub fn place(&self, p: P, reach: f64) -> Option<P> {
        let ok = |q: P| self.w.on_board(q) && self.free(q, q);
        if ok(p) {
            return Some(p);
        }
        for margin in [reach * 0.3, reach] {
            let window = grow([p[0], p[1], p[0], p[1]], margin);
            let mut rings: Vec<Vec<P>> = Vec::new();
            self.w.figures(window, |id, f| {
                if (self.solid)(id) {
                    if let Some(ring) = self.hull(id, f) {
                        rings.push(ring);
                    }
                }
            });
            if rings.len() > 260 {
                continue;
            }
            let mut sides: Vec<(P, P)> = Vec::new();
            let mut places: Vec<(f64, P)> = Vec::new();
            for ring in &rings {
                for i in 0..ring.len() {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    if same(a, b) || !overlap(&box_of(a, b), &window) {
                        continue;
                    }
                    sides.push((a, b));
                    places.push((0.0, a));
                    places.push((0.0, electura_core::geom::closest_on_segment(p, a, b)));
                }
            }
            for i in 0..sides.len() {
                let (a, b) = sides[i];
                for &(c, d) in &sides[i + 1..] {
                    if !overlap(&box_of(a, b), &box_of(c, d)) {
                        continue;
                    }
                    let (u, v) = (sub(b, a), sub(d, c));
                    let n = cross(u, v);
                    if n.abs() < 1e-9 {
                        continue;
                    }
                    let (t, s) = (cross(sub(c, a), v) / n, cross(sub(c, a), u) / n);
                    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s) {
                        places.push((0.0, add(a, u, t)));
                    }
                }
            }
            places.iter_mut().for_each(|q| *q = { let t = tidy(q.1); (dist(t, p), t) });
            places.retain(|q| q.0 <= margin);
            places.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1[0].total_cmp(&b.1[0])).then(a.1[1].total_cmp(&b.1[1])));
            places.dedup_by(|a, b| same(a.1, b.1));
            if let Some(q) = places.into_iter().take(600).find(|q| ok(q.1)) {
                return Some(q.1);
            }
        }
        None
    }
}

fn area(ring: &[P]) -> f64 {
    (0..ring.len()).map(|i| cross(ring[i], ring[(i + 1) % ring.len()])).sum()
}

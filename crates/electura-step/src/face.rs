//! Faces as triangles.
//!
//! A flat face is cut up as it is. On any other surface the edges are drawn in the plane of u and v, and
//! the area between them is cut into upright strips: at every corner, and wherever the surface has
//! turned far enough. In a strip the edges are lines that do not cross, so the area is what lies between
//! the first and the second, the third and the fourth. This needs no order of the edges and bears with
//! small faults in a file.

use crate::space::{cross, distance, length, middle, sub, unit, P};
use crate::surface::Surface;
use crate::{Model, NEAR};
use electura_core::clip::{area2, to_mm, to_nm, Piece, Scene};
use electura_core::solid::triangulate::triangulate;
use std::collections::HashMap;

/// Pieces of one face, about.
const MAX_PIECES: usize = 20_000;

/// Strips that the edges of one face cross, all together. KiCad's largest coil has a few hundred thousand.
const MAX_CROSSED: usize = 20_000_000;

/// The edge of a face in u and v. Where it goes around the surface it does not end where it began.
#[derive(Clone, Debug)]
struct Chain {
    uv: Vec<[f64; 2]>,
    /// How many times around, per coordinate.
    turns: [i32; 2],
}

impl Chain {
    fn area(&self) -> f64 {
        (0..self.uv.len()).map(|i| (self.uv[i], self.uv[(i + 1) % self.uv.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0
    }

    fn reach(&self, axis: usize) -> [f64; 2] {
        self.uv.iter().fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], p| [a.min(p[axis]), b.max(p[axis])])
    }

    fn shifted(&self, axis: usize, by: f64) -> Chain {
        let mut c = self.clone();
        c.uv.iter_mut().for_each(|p| p[axis] += by);
        c
    }
}

/// Follow a closed line on the surface. Where a coordinate has no meaning, at the tip of a cone, it goes
/// over to the next one; `other_way` decides which way around when both are equally far.
fn chain(s: &Surface, line: &[P], other_way: bool) -> Option<Chain> {
    let mut hint = None;
    let mut found: Vec<[Option<f64>; 2]> = Vec::with_capacity(line.len());
    for p in line {
        let uv = s.find(*p, hint);
        hint = uv[0].zip(uv[1]).map(|(u, v)| [u, v]).or(hint);
        found.push(uv);
    }
    let start = found.iter().position(|f| f[0].is_some() && f[1].is_some())?;
    let n = line.len();
    let period = [s.period(0), s.period(1)];
    let first = found[start].map(|v| v.unwrap_or(0.0));
    let (mut uv, mut from) = (vec![first], first);
    let mut lost = [false; 2];
    for i in 1..=n {
        let f = found[(start + i) % n];
        let mut to = from;
        for axis in 0..2 {
            let Some(v) = f[axis] else { continue };
            to[axis] = match period[axis] {
                Some(p) => {
                    let mut turn = (v - from[axis] + p / 2.0).rem_euclid(p) - p / 2.0;
                    if lost[axis] && other_way && turn.abs() > p * 0.45 {
                        turn -= p * turn.signum();
                    }
                    from[axis] + turn
                }
                None => v,
            };
        }
        for axis in 0..2 {
            if lost[axis] && f[axis].is_some() {
                let mut corner = from;
                corner[axis] = to[axis];
                uv.push(corner);
            }
            lost[axis] = f[axis].is_none();
        }
        uv.push(to);
        from = to;
    }
    let last = uv.pop()?;
    let turns = [0, 1].map(|a| period[a].map_or(0, |p| ((last[a] - first[a]) / p).round() as i32));
    let c = Chain { uv, turns };
    Some(if s.simple() { c } else { followed(s, c, &period) })
}

/// Put in points where a straight step in u and v leaves the line in space.
fn followed(s: &Surface, c: Chain, period: &[Option<f64>; 2]) -> Chain {
    fn split(s: &Surface, a: [f64; 2], b: [f64; 2], depth: usize, out: &mut Vec<[f64; 2]>) {
        let want = middle(s.at(a), s.at(b));
        let half = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        if depth > 4 || distance(s.at(half), want) < 2.0 * NEAR {
            return;
        }
        if let [Some(u), Some(v)] = s.find(want, Some(half)) {
            // Not if that would be somewhere else altogether.
            let between = |a: f64, b: f64, m: f64| (m - (a + b) / 2.0).abs() <= (a - b).abs();
            if between(a[0], b[0], u) && between(a[1], b[1], v) {
                split(s, a, [u, v], depth + 1, out);
                out.push([u, v]);
                split(s, [u, v], b, depth + 1, out);
            }
        }
    }
    let n = c.uv.len();
    let mut uv = Vec::with_capacity(n);
    for i in 0..n {
        let a = c.uv[i];
        let mut b = c.uv[(i + 1) % n];
        if i + 1 == n {
            (0..2).for_each(|k| b[k] += f64::from(c.turns[k]) * period[k].unwrap_or(0.0));
        }
        uv.push(a);
        split(s, a, b, 0, &mut uv);
    }
    Chain { uv, ..c }
}

/// Add a face to the model. `lines` are its edges, walked with the face on the left when one looks at
/// it from outside; `same` says whether outside is where the surface faces. Without edges it is the
/// whole surface. Returns false when nothing could be made of it.
pub fn face(out: &mut Model, s: &Surface, same: bool, lines: &[Vec<P>], color: u8) -> bool {
    let lines: Vec<&Vec<P>> = lines.iter().filter(|l| l.len() > 1 || !matches!(s, Surface::Plane(_))).collect();
    if let Surface::Plane(_) = s {
        return flat(out, s, same, &lines, color);
    }
    bent(out, s, same, &lines, color).is_some()
}

fn flat(out: &mut Model, s: &Surface, same: bool, lines: &[&Vec<P>], color: u8) -> bool {
    let mut rings: Vec<Vec<[i64; 2]>> = Vec::new();
    for l in lines {
        let mut ring: Vec<[i64; 2]> = l.iter().map(|p| to_nm(s.find(*p, None).map(|v| v.unwrap_or(0.0)))).collect();
        ring.dedup();
        while ring.len() > 1 && ring[0] == ring[ring.len() - 1] {
            ring.pop();
        }
        if ring.len() > 2 && area2(&ring) != 0 {
            rings.push(ring);
        }
    }
    // A face that is thinner than a nanometre has nothing to show.
    let Some(outer) = (0..rings.len()).max_by_key(|i| area2(&rings[*i]).abs()) else { return true };
    let turned = |mut r: Vec<[i64; 2]>, left: bool| {
        if (area2(&r) > 0) != left {
            r.reverse();
        }
        r
    };
    let outline = turned(rings.swap_remove(outer), true);
    let piece = Piece { outline, holes: rings.into_iter().map(|r| turned(r, false)).collect() };
    let whole = piece.area2();
    let covers = |p: &Piece, list: &[[u32; 3]]| {
        let at: Vec<[i64; 2]> = p.rings().flatten().copied().collect();
        list.iter().map(|t| area2(&t.map(|i| at[i as usize]))).sum::<i128>()
    };
    let mut pieces = vec![piece];
    let mut cut = vec![triangulate(&pieces[0])];
    if (covers(&pieces[0], &cut[0]) - whole).abs() > whole.abs() / 1000 {
        // Edges that cross or lie on each other: sort out first what is inside.
        let mut scene = Scene::default();
        pieces[0].rings().for_each(|r| scene.add(0, r));
        pieces = scene.combine(|w| w[0] != 0);
        cut = pieces.iter().map(triangulate).collect();
    }
    let normal = s.normal([0.0; 2]).map(|v| if same { v } else { -v });
    for (piece, triangles) in pieces.iter().zip(cut) {
        let first = out.points.len() as u32;
        for p in piece.rings().flatten() {
            out.point(s.at(to_mm(*p)), normal, color);
        }
        for t in triangles {
            let [a, b, c] = t.map(|i| i + first);
            out.triangles.push(if same { [a, b, c] } else { [a, c, b] });
        }
    }
    true
}

fn bent(out: &mut Model, s: &Surface, same: bool, lines: &[&Vec<P>], color: u8) -> Option<()> {
    let whole = || Some([s.range(0)?, s.range(1)?]);
    let frame = |[u, v]: [[f64; 2]; 2]| Chain { uv: vec![[u[0], v[0]], [u[1], v[0]], [u[1], v[1]], [u[0], v[1]]], turns: [0; 2] };
    let sense = if same { 1.0 } else { -1.0 };
    let mut chains: Vec<Chain> = Vec::new();
    for l in lines.iter().filter(|l| l.len() > 1) {
        let mut c = chain(s, l, false)?;
        if c.turns == [0, 0] && lines.len() == 1 && c.area() * sense < 0.0 {
            c = chain(s, l, true).filter(|c| c.area() * sense > 0.0).unwrap_or(c);
        }
        chains.push(c);
    }
    if chains.is_empty() {
        chains.push(frame(whole()?));
    }
    // Strips stand on the coordinate that the edges go around.
    let axis = usize::from(chains.iter().all(|c| c.turns[0] == 0) && chains.iter().any(|c| c.turns[1] != 0));
    let other = 1 - axis;
    let period = [s.period(0), s.period(1)];
    let mut domain = None;
    if chains.iter().any(|c| c.turns[axis] != 0) {
        let p = period[axis]?;
        let from = chains.iter().find(|c| c.turns[axis] != 0)?.uv[0][axis];
        domain = Some([from, from + p]);
        // With u and v changed over, left is right.
        let sense = if axis == 0 { sense } else { -sense };
        let net = chains.iter().map(|c| f64::from(c.turns[axis]) * sense).sum::<f64>();
        if net.abs() > 0.5 {
            // One edge all the way around: the face goes on to the tip, or to the end of the surface.
            let end = if axis == 0 { s.poles()[usize::from(net > 0.0)] } else { None }.or_else(|| Some(s.range(other)?[usize::from(net > 0.0)]))?;
            let corner = |t: f64| if axis == 0 { [t, end] } else { [end, t] };
            chains.push(Chain { uv: vec![corner(from)], turns: if axis == 0 { [1, 0] } else { [0, 1] } });
        }
        // On a ring the edges may be a turn apart in the other coordinate. The face lies above the one
        // that goes forward and below the one that goes back.
        if let Some(q) = period[other] {
            let forward = |c: &Chain| f64::from(c.turns[axis]) * sense > 0.0;
            let low = chains.iter().position(forward).unwrap_or(0);
            let base = chains[low].uv[0][other];
            for (_, c) in chains.iter_mut().enumerate().filter(|(i, _)| *i != low) {
                let gap = c.uv[0][other] - base;
                let k = if c.turns[axis] != 0 && forward(c) { (gap / q).round() } else { (gap / q - 1e-9).ceil() - 1.0 };
                *c = c.shifted(other, -k * q);
            }
        }
    } else {
        let outer = (0..chains.len()).max_by(|a, b| chains[*a].area().abs().total_cmp(&chains[*b].area().abs()))?;
        chains.swap(0, outer);
        let size = [0, 1].map(|a| chains[0].reach(a)).map(|[a, b]| b - a);
        let thin = (0..2).find(|a| size[*a] < 1e-7 * size[1 - *a].max(1e-3));
        if let Some(thin) = thin {
            // Along the seam there and back: that is the edge of a closed surface.
            let long = s.range(1 - thin).map(|[a, b]| b - a);
            let closed = period[thin].is_some() && long.is_some_and(|l| (size[1 - thin] - l).abs() < l * 1e-3);
            if !closed {
                return Some(());
            }
            let mut all = [chains[0].reach(0), chains[0].reach(1)];
            all[thin][1] = all[thin][0] + period[thin]?;
            chains[0] = frame(all);
        } else if chains[0].area() * sense < 0.0 && matches!(s, Surface::Sphere(..) | Surface::Torus(..)) && (0..2).all(|a| period[a].is_none_or(|p| size[a] < p * 0.999)) {
            // The edge of a hole in a closed surface. Not when it runs along a seam: that shows which
            // part is meant, and some files have such an edge the wrong way round.
            let [u, v] = whole()?;
            let c = chains[0].reach(0);
            let mid = (c[0] + c[1]) / 2.0;
            let half = (u[1] - u[0]) / 2.0;
            chains.insert(0, frame([[mid - half, mid + half], v]));
        }
        let [ru, rv] = [chains[0].reach(0), chains[0].reach(1)];
        for c in chains.iter_mut().skip(1) {
            for (a, r) in [(0, ru), (1, rv)] {
                if let Some(p) = period[a] {
                    let [lo, hi] = c.reach(a);
                    *c = c.shifted(a, (((r[0] + r[1]) - (lo + hi)) / 2.0 / p).round() * p);
                }
            }
        }
    }
    let [lo, hi] = domain.unwrap_or_else(|| chains.iter().map(|c| c.reach(axis)).fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], [c, d]| [a.min(c), b.max(d)]));
    strips(out, s, same, color, &chains, axis, [lo, hi], domain.is_some())
}

#[allow(clippy::too_many_arguments)]
fn strips(out: &mut Model, s: &Surface, same: bool, color: u8, chains: &[Chain], axis: usize, [lo, hi]: [f64; 2], around: bool) -> Option<()> {
    let other = 1 - axis;
    let size = hi - lo;
    let reach = chains.iter().map(|c| c.reach(other)).fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], [c, d]| [a.min(c), b.max(d)]);
    if !(size > 0.0 && size.is_finite() && reach[0].is_finite() && reach[1].is_finite()) {
        return None;
    }
    let tiny = size * 1e-7;
    // The edges as [from, to], with the strips' coordinate first; once more a turn further where the
    // face goes around.
    let mut edges: Vec<[[f64; 2]; 2]> = Vec::new();
    let shifts: &[f64] = if around { &[-2.0, -1.0, 0.0, 1.0, 2.0] } else { &[0.0] };
    for c in chains {
        let n = c.uv.len();
        for i in 0..n {
            let mut b = c.uv[(i + 1) % n];
            if i + 1 == n {
                (0..2).for_each(|k| b[k] += f64::from(c.turns[k]) * s.period(k).unwrap_or(0.0));
            }
            let (a, b) = ([c.uv[i][axis], c.uv[i][other]], [b[axis], b[other]]);
            for k in shifts {
                let d = k * size;
                let (a, b) = ([a[0] + d, a[1]], [b[0] + d, b[1]]);
                if a[0].max(b[0]) > lo + tiny && a[0].min(b[0]) < hi - tiny {
                    edges.push(if a[0] <= b[0] { [a, b] } else { [b, a] });
                }
            }
        }
    }
    let mut stops: Vec<f64> = edges.iter().flatten().map(|p| p[0]).filter(|t| *t > lo && *t < hi).chain([lo, hi]).collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|b, a| *b - *a < tiny);
    // Where the surface bends, unless a corner is there already.
    let own = stops.clone();
    // A winding of a coil can ask for a million pieces; then it is drawn less finely.
    let mut near = NEAR;
    let (own_cuts, levels) = loop {
        let both = (s.cuts(axis, [lo, hi], reach, near), s.cuts(other, reach, [lo, hi], near));
        if (both.0.len() + own.len()) * (both.1.len() + 1) < MAX_PIECES || near > 0.2 {
            break both;
        }
        near *= 2.0;
    };
    for t in own_cuts {
        let i = own.partition_point(|v| *v < t);
        let free = (size * 1e-3).min(0.02);
        if own.get(i).is_none_or(|v| v - t > free) && (i == 0 || t - own[i - 1] > free) {
            stops.push(t);
        }
    }
    stops.sort_by(f64::total_cmp);
    let index = |t: f64| {
        let i = stops.partition_point(|v| *v < t);
        if i == stops.len() || (i > 0 && t - stops[i - 1] < stops[i] - t) { i - 1 } else { i }
    };
    let mut in_strip: Vec<Vec<[f64; 2]>> = vec![Vec::new(); stops.len() - 1];
    let mut room = MAX_CROSSED;
    for [a, b] in &edges {
        let (i, j) = (index(a[0].max(lo)), index(b[0].min(hi)));
        let at = |t: f64| a[1] + (b[1] - a[1]) * ((t - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0);
        room = room.checked_sub(j.saturating_sub(i))?;
        for k in i..j {
            in_strip[k].push([at(stops[k]), at(stops[k + 1])]);
        }
    }
    let mut known: HashMap<(usize, i64), u32> = HashMap::new();
    let fine = ((reach[1] - reach[0]) * 1e-7).max(1e-12);
    let flip = same != (axis == 0);
    for (k, mut list) in in_strip.into_iter().enumerate() {
        list.sort_by(|a, b| (a[0] + a[1]).total_cmp(&(b[0] + b[1])));
        for pair in list.as_chunks::<2>().0 {
            let ([a0, b0], [a1, b1]) = (pair[0], pair[1]);
            let (low, high) = (a0.min(b0), a1.max(b1));
            if high - low < fine {
                continue;
            }
            let corners = [[0.0, a0], [1.0, b0], [1.0, b1.max(b0)], [0.0, a1.max(a0)]];
            let from = levels.partition_point(|v| *v <= low + fine);
            let to = levels.partition_point(|v| *v < high - fine);
            let inner = &levels[from..to.max(from)];
            for i in 0..=inner.len() {
                let mut part = corners.to_vec();
                if i > 0 {
                    part = half(&part, inner[i - 1], 1.0);
                }
                if i < inner.len() {
                    part = half(&part, inner[i], -1.0);
                }
                let mut ids: Vec<u32> = Vec::with_capacity(part.len());
                for [x, v] in part {
                    // A level crosses a strip in its middle only; those points belong to no other strip.
                    let side = if x < 1e-9 { Some(k) } else if x > 1.0 - 1e-9 { Some(k + 1) } else { None };
                    let make = |out: &mut Model| {
                        let t = stops[k] + (stops[k + 1] - stops[k]) * x;
                        let uv = if axis == 0 { [t, v] } else { [v, t] };
                        out.point(s.at(uv), s.normal(uv).map(|n| if same { n } else { -n }), color)
                    };
                    let id = match side {
                        Some(i) => *known.entry((i, ((v - reach[0]) / fine).round() as i64)).or_insert_with(|| make(out)),
                        None => make(out),
                    };
                    if ids.last() != Some(&id) && ids.first() != Some(&id) {
                        ids.push(id);
                    }
                }
                for w in 1..ids.len().saturating_sub(1) {
                    let t = [ids[0], ids[w], ids[w + 1]];
                    let p = t.map(|i| out.points[i as usize].map(f64::from));
                    // At a tip two corners are one point.
                    if length(cross(sub(p[1], p[0]), sub(p[2], p[0]))) > 1e-12 {
                        out.triangles.push(if flip { [t[0], t[2], t[1]] } else { t });
                    }
                }
            }
        }
    }
    Some(())
}

/// What of a convex piece lies above (`side` 1) or below (-1) a level of its second coordinate.
fn half(p: &[[f64; 2]], level: f64, side: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::with_capacity(p.len() + 1);
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (da, db) = ((a[1] - level) * side, (b[1] - level) * side);
        if da >= 0.0 {
            out.push(a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            out.push([a[0] + (b[0] - a[0]) * da / (da - db), level]);
        }
    }
    out
}

/// The plane through a closed line that has none of its own.
pub fn plane_of(line: &[P]) -> Option<Surface> {
    let n = (0..line.len()).map(|i| cross(line[i], line[(i + 1) % line.len()])).fold([0.0; 3], crate::space::add);
    Some(Surface::Plane(crate::space::Axes::new(*line.first()?, Some(unit(n)?), None)))
}

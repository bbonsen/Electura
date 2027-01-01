//! Lines with arcs in them.
//!
//! What is measured and what ways are looked for along are points: an arc is there as the points the
//! design rule check sees as well. Next to them it is kept which of them belong to an arc. To change a
//! line, its arcs are turned into the sharp corners they round off ([`sharpen`]), and what comes out is
//! rounded again ([`rounded`]), with the same arcs where nothing changed.

use crate::figure::*;
use electura_core::shape::{Arc, Piece, ERROR};

/// The points `at..=at + n` of a line are an arc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bow {
    pub at: usize,
    pub n: usize,
    pub arc: Arc,
}

/// A corner of a sharp line, and the radius it is to have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Want {
    pub at: P,
    pub radius: f64,
    /// The arc that was there.
    pub arc: Option<Arc>,
}

/// A line with its arcs turned into corners.
#[derive(Clone, Debug, Default)]
pub struct Sharp {
    pub pts: Vec<P>,
    /// All its corners, the sharp ones with a radius of 0.
    pub wants: Vec<Want>,
    /// Arcs that are still there, as points.
    pub rest: Vec<Arc>,
}

/// A corner that did not get the radius it was to have.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Limited {
    pub at: P,
    pub asked: f64,
    pub got: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Rounded {
    pub pts: Vec<P>,
    pub bows: Vec<Bow>,
    pub limited: Vec<Limited>,
    /// Each corner that is round now, with its radius.
    pub corners: Vec<(P, f64)>,
}

/// An arc that turns further than this is two corners.
const WIDEST: f64 = 170.0;
/// A corner that takes off less of its sides stays sharp.
const LEAST: f64 = 0.01;
/// What rounding to whole nanometres may have done to ends and corners.
const NEAR: f64 = 2e-5;

fn arc(from: P, to: P, angle: f64) -> Option<Arc> {
    Arc::turning(from, to, (angle * 1e7).round() / 1e7)
}

/// The points of a path, and which of them are arcs.
pub fn laid(path: &[Piece]) -> (Vec<P>, Vec<Bow>) {
    let (mut pts, mut bows) = (Vec::new(), Vec::new());
    for piece in path {
        match piece {
            Piece::Line([a, _]) => pts.push(*a),
            Piece::Arc(a) => {
                let at = pts.len();
                pts.extend(a.points(ERROR));
                bows.push(Bow { at, n: pts.len() - at, arc: *a });
            }
        }
    }
    pts.extend(path.last().map(Piece::to));
    (pts, bows)
}

pub fn path_of(pts: &[P], bows: &[Bow]) -> Vec<Piece> {
    let (mut out, mut i) = (Vec::new(), 0);
    for b in bows {
        out.extend(Piece::lines(&pts[i..=b.at], false));
        out.push(Piece::Arc(b.arc));
        i = b.at + b.n;
    }
    out.extend(Piece::lines(&pts[i.min(pts.len())..], false));
    out
}

/// How long a line is, along its arcs.
pub fn long(pts: &[P], bows: &[Bow]) -> f64 {
    if bows.is_empty() { length(pts) } else { path_of(pts, bows).iter().map(Piece::length).sum() }
}

pub fn reversed(path: &[Piece]) -> Vec<Piece> {
    path.iter().rev().map(Piece::reversed).collect()
}

/// Without corners that are none, and with arcs around one centre that follow each other as one.
pub fn merged(path: &[Piece]) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut run: Vec<P> = Vec::new();
    for piece in path {
        match piece {
            Piece::Line([a, b]) => {
                if run.is_empty() {
                    run.push(*a);
                }
                run.push(*b);
            }
            Piece::Arc(a) => {
                let between = simplify(&std::mem::take(&mut run));
                out.extend(Piece::lines(&between, false));
                let one = match out.last() {
                    Some(Piece::Arc(o)) if same(o.to, a.from) && o.angle * a.angle > 0.0 && dist(o.centre, a.centre) < 0.01 + 0.002 * a.radius && (o.radius - a.radius).abs() < 0.01 + 0.002 * a.radius && (o.angle + a.angle).abs() < 355.0 => arc(o.from, a.to, o.angle + a.angle),
                    _ => None,
                };
                match one {
                    // Where the one stops to follow the other they are two after all.
                    Some(one) if (dist(one.centre, a.from) - one.radius).abs() < 2.0 * ERROR => *out.last_mut().expect("there is one") = Piece::Arc(one),
                    _ => out.push(Piece::Arc(*a)),
                }
            }
        }
    }
    out.extend(Piece::lines(&simplify(&run), false));
    out
}

/// The line through these points, with what is left in it of some arcs.
pub fn recover(pts: &[P], arcs: &[Arc]) -> Vec<Piece> {
    if arcs.is_empty() {
        return Piece::lines(pts, false);
    }
    // First and last point, and the arc between them.
    let mut found: Vec<(usize, usize, Arc)> = Vec::new();
    for a in arcs {
        let on: Vec<P> = a.points(ERROR).chain([a.to]).collect();
        let n = on.len() - 1;
        let mut k = 1;
        while k < n {
            let Some(i) = (0..pts.len()).find(|&i| same(pts[i], on[k]) && !found.iter().any(|f| f.0 < i && i < f.1)) else {
                k += 1;
                continue;
            };
            let (mut i0, mut k0, mut i1, mut k1) = (i, k, i, k);
            while i0 > 0 && k0 > 0 && same(pts[i0 - 1], on[k0 - 1]) {
                (i0, k0) = (i0 - 1, k0 - 1);
            }
            while i1 + 1 < pts.len() && k1 < n && same(pts[i1 + 1], on[k1 + 1]) {
                (i1, k1) = (i1 + 1, k1 + 1);
            }
            // An end between two of its points.
            let part = |p: P, near: usize, next: usize| {
                let d = dist(on[near], on[next]);
                let q = electura_core::geom::closest_on_segment(p, on[near], on[next]);
                (dist(p, q) < 3.0 * TOUCH).then(|| dist(on[near], q) / d)
            };
            let (mut start, mut end) = (k0 as f64, k1 as f64);
            if k0 > 0 && i0 > 0 {
                if let Some(t) = part(pts[i0 - 1], k0, k0 - 1) {
                    (i0, start) = (i0 - 1, start - t);
                }
            }
            if k1 < n && i1 + 1 < pts.len() {
                if let Some(t) = part(pts[i1 + 1], k1, k1 + 1) {
                    (i1, end) = (i1 + 1, end + t);
                }
            }
            if k0 == 0 && k1 == n {
                found.push((i0, i1, *a));
            } else if i1 - i0 >= 2 {
                found.extend(arc(pts[i0], pts[i1], a.angle * (end - start) / n as f64).map(|a| (i0, i1, a)));
            }
            k = k1 + 1;
        }
    }
    found.sort_by_key(|f| f.0);
    let (mut out, mut i) = (Vec::new(), 0);
    for (from, to, a) in found {
        if from < i {
            continue;
        }
        out.extend(Piece::lines(&pts[i..=from], false));
        out.push(Piece::Arc(a));
        i = to;
    }
    out.extend(Piece::lines(&pts[i..], false));
    out
}

/// The direction a piece has at its start and at its end.
fn ways(piece: &Piece) -> Option<[P; 2]> {
    match piece {
        Piece::Line([a, b]) => unit(*a, *b).map(|u| [u; 2]),
        Piece::Arc(a) => {
            let along = |p: P| {
                let r = unit(a.centre, p)?;
                Some(if a.angle > 0.0 { [-r[1], r[0]] } else { [r[1], -r[0]] })
            };
            Some([along(a.from)?, along(a.to)?])
        }
    }
}

/// The corner that an arc rounds off. Where it follows on a straight line, its side is that line.
fn corner_of(a: &Arc, before: Option<&Piece>, after: Option<&Piece>) -> Option<P> {
    let [mut u, mut v] = ways(&Piece::Arc(*a))?;
    let straight = |p: Option<&Piece>, d: P| p.filter(|p| matches!(p, Piece::Line(_))).and_then(ways).map(|w| w[0]).filter(|w| dot(*w, d) > 0.9999);
    u = straight(before, u).unwrap_or(u);
    v = straight(after, v).unwrap_or(v);
    crossing(a.from, u, a.to, v).map(tidy)
}

/// An arc in parts that are corners each.
fn parts(a: &Arc) -> Vec<Arc> {
    let n = (a.angle.abs() / WIDEST).ceil().max(1.0) as usize;
    if n == 1 {
        return vec![*a];
    }
    let at = |i: usize| if i == 0 { a.from } else if i == n { a.to } else { tidy(a.point(i as f64 / n as f64)) };
    (0..n).filter_map(|i| arc(at(i), at(i + 1), a.angle / n as f64)).collect()
}

/// A line with corners instead of its arcs, where `free` says that there is room for them.
pub fn sharpen(path: &[Piece], free: &dyn Fn(P, P) -> bool) -> Sharp {
    let mut out = Sharp::default();
    // Each point, whether it is only the end of an arc, and the arc it is the corner of.
    let mut at: Vec<(P, bool, Option<Arc>)> = Vec::new();
    let mut ends = false;
    for (i, piece) in path.iter().enumerate() {
        match piece {
            Piece::Line([a, _]) => {
                at.push((*a, ends, None));
                ends = false;
            }
            Piece::Arc(a) => {
                let parts = parts(a);
                let last = parts.len() - 1;
                let corners: Option<Vec<P>> = parts.iter().enumerate().map(|(k, p)| corner_of(p, if k == 0 && i > 0 { path.get(i - 1) } else { None }, if k == last { path.get(i + 1) } else { None })).collect();
                match corners.filter(|c| c.iter().zip(&parts).all(|(c, p)| free(p.from, *c) && free(*c, p.to))) {
                    Some(corners) => {
                        for (c, p) in corners.into_iter().zip(parts) {
                            at.push((p.from, true, None));
                            at.push((c, false, Some(p)));
                        }
                        ends = true;
                    }
                    None => {
                        out.rest.push(*a);
                        at.extend(a.points(ERROR).map(|p| (p, false, None)));
                        ends = false;
                    }
                }
            }
        }
    }
    at.extend(path.last().map(|p| (p.to(), false, None)));
    for (i, &(p, end, arc)) in at.iter().enumerate() {
        if let (true, Some(&a), Some(&(b, ..))) = (end, out.pts.last(), at.get(i + 1)) {
            // The end of an arc on a straight line is no corner.
            let off = cross(sub(p, a), sub(b, a)).abs() / dist(a, b).max(TOUCH);
            if off < NEAR && dot(sub(p, a), sub(b, p)) >= 0.0 {
                continue;
            }
        }
        if out.pts.last().is_some_and(|&q| same(p, q)) {
            continue;
        }
        out.pts.push(p);
        if i > 0 && i + 1 < at.len() {
            out.wants.push(Want { at: p, radius: arc.map_or(0.0, |a| a.radius), arc });
        }
    }
    out
}

/// The way around something cuts corners off in steps of 45 degrees. Where such a step is too short for
/// two round corners of this radius it is one corner again, if `free` says so. Corners that were sharp
/// before, as `wants` tells, stay.
pub fn whole_corners(mut pts: Vec<P>, wants: &[Want], radius: f64, free: &dyn Fn(P, P) -> bool) -> Vec<P> {
    let mut i = 1;
    while radius > 0.0 && i + 2 < pts.len() {
        let [a, b, c, d] = [pts[i - 1], pts[i], pts[i + 1], pts[i + 2]];
        let whole = || {
            let (u, v, w) = (unit(a, b)?, unit(b, c)?, unit(c, d)?);
            let turn = |u: P, v: P| cross(u, v).atan2(dot(u, v));
            let (x, y) = (turn(u, v), turn(v, w));
            let small = dist(b, c) < radius * ((x.abs() / 2.0).tan() + (y.abs() / 2.0).tan()) * 0.999;
            if x * y <= 0.0 || (x + y).abs() > 1.7 || !small || wants.iter().any(|k| k.radius <= 0.0 && (same(k.at, b) || same(k.at, c))) {
                return None;
            }
            let at = tidy(crossing(b, u, c, w)?);
            (free(b, at) && free(at, c)).then_some(at)
        };
        match whole() {
            Some(at) => {
                pts.splice(i..i + 2, [at]);
                i = i.saturating_sub(1).max(1);
            }
            None => i += 1,
        }
    }
    pts
}

/// Every corner of a line with the radius it is to have: what is said for it, or else `radius`.
pub fn wanted(pts: &[P], wants: &[Want], radius: f64) -> Vec<Want> {
    let inner = pts.get(1..pts.len().saturating_sub(1)).unwrap_or(&[]);
    inner.iter().map(|&at| wants.iter().find(|w| same(w.at, at)).copied().unwrap_or(Want { at, radius, arc: None })).collect()
}

/// A line with its corners rounded off as far as there is room: along its sides, and as `free` says.
/// Corners that `wants` does not name get `radius`. `rest` are arcs that are in the line as points.
pub fn rounded(pts: &[P], wants: &[Want], rest: &[Arc], radius: f64, free: &dyn Fn(P, P) -> bool) -> Rounded {
    if pts.len() < 2 || rest.is_empty() && radius <= 0.0 && wants.iter().all(|w| w.radius <= 0.0) {
        return Rounded { pts: pts.to_vec(), ..Default::default() };
    }
    let clear = |a: &Arc| {
        let mut last = a.from;
        a.points(ERROR).skip(1).chain([a.to]).all(|p| free(std::mem::replace(&mut last, p), p))
    };
    let mut path: Vec<Piece> = Vec::new();
    for piece in recover(pts, rest) {
        match &piece {
            // A part of an arc has other points than the whole.
            Piece::Arc(a) if !rest.contains(a) && !clear(a) => {
                let from = pts.iter().position(|p| same(*p, a.from)).unwrap_or(0);
                let to = pts.iter().position(|p| same(*p, a.to)).unwrap_or(from);
                path.extend(Piece::lines(&pts[from..=to.max(from)], false));
            }
            _ => path.push(piece),
        }
    }
    struct Corner {
        at: P,
        ways: [P; 2],
        turn: f64,
        want: Want,
        off: f64,
    }
    let corners: Vec<Option<Corner>> = path.windows(2).map(|s| {
        let (Piece::Line([a, b]), Piece::Line([_, c])) = (&s[0], &s[1]) else { return None };
        let (u, v) = (unit(*a, *b)?, unit(*b, *c)?);
        let turn = cross(u, v).atan2(dot(u, v));
        let want = wants.iter().find(|w| same(w.at, *b)).copied().unwrap_or(Want { at: *b, radius, arc: None });
        if want.radius <= 0.0 || turn.abs() < 1e-3 || turn.abs() > 3.1 {
            return None;
        }
        Some(Corner { at: *b, ways: [u, v], turn, want, off: want.radius * (turn.abs() / 2.0).tan() })
    }).collect();
    let off = |i: Option<usize>| i.and_then(|i| corners.get(i)).and_then(|c| c.as_ref()).map_or(0.0, |c| c.off);
    // How much of what its corners ask for a side can give.
    let share: Vec<f64> = path.iter().enumerate().map(|(i, piece)| {
        let asked = off(i.checked_sub(1)) + off(Some(i));
        let part = if asked > 0.0 { piece.length() / asked } else { 1.0 };
        if part > 1.0 - 1e-4 { 1.0 } else { part }
    }).collect();
    let (mut limited, mut done) = (Vec::new(), Vec::new());
    let mut arcs: Vec<Option<Arc>> = Vec::with_capacity(corners.len());
    for (i, c) in corners.iter().enumerate() {
        let Some(c) = c else {
            arcs.push(None);
            continue;
        };
        let most = share[i].min(share[i + 1]);
        let half = (c.turn.abs() / 2.0).tan();
        let mut found = None;
        for part in [1.0, 0.8, 0.6, 0.45, 0.3, 0.2, 0.1, 0.05] {
            let whole = most * part >= 1.0;
            let was = c.want.arc.filter(|a| {
                let on = |p: P, d: P| cross(sub(p, c.at), d).abs() < NEAR && dot(sub(p, c.at), d) > 0.0;
                whole && (a.radius - c.want.radius).abs() < 1e-6 && on(a.from, [-c.ways[0][0], -c.ways[0][1]]) && on(a.to, c.ways[1]) && a.angle * c.turn > 0.0
            });
            let r = if whole { c.want.radius } else { (c.want.radius * most * part * 1000.0).floor() / 1000.0 };
            let off = r * half;
            if off < LEAST && was.is_none() {
                break;
            }
            let new = was.or_else(|| arc(tidy(add(c.at, c.ways[0], -off)), tidy(add(c.at, c.ways[1], off)), c.turn.to_degrees()));
            found = new.filter(|a| clear(a));
            if found.is_some() {
                break;
            }
        }
        let got = found.map_or(0.0, |a| a.radius);
        if got < c.want.radius * 0.999 {
            limited.push(Limited { at: c.at, asked: c.want.radius, got });
        }
        done.extend(found.map(|a| (c.at, a.radius)));
        arcs.push(found);
    }
    let mut out: Vec<Piece> = Vec::with_capacity(path.len() * 2);
    for (i, piece) in path.iter().enumerate() {
        let before = i.checked_sub(1).and_then(|i| arcs[i]);
        let after = arcs.get(i).copied().flatten();
        match piece {
            Piece::Line([a, b]) => {
                let (a, b) = (before.map_or(*a, |x| x.to), after.map_or(*b, |x| x.from));
                if !same(a, b) {
                    out.push(Piece::Line([a, b]));
                } else if let (Some(Piece::Arc(x)), Some(y)) = (out.last_mut(), after) {
                    // The two arcs meet: in one point, not in two that are nearly the same.
                    if x.to != y.from {
                        if let Some(z) = arc(x.from, y.from, x.angle) {
                            *x = z;
                        }
                    }
                }
            }
            Piece::Arc(_) => out.push(*piece),
        }
        out.extend(after.map(Piece::Arc));
    }
    let (pts, bows) = laid(&out);
    Rounded { pts, bows, limited, corners: done }
}

/// The radius that new corners of a line get: the usual one of its arcs.
pub fn usual(bows: &[Bow]) -> f64 {
    let mut all: Vec<f64> = bows.iter().filter(|b| b.arc.angle.abs() <= WIDEST).map(|b| b.arc.radius).collect();
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 2).map_or(0.0, |r| (r * 1e4).round() / 1e4)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn always(_: P, _: P) -> bool {
        true
    }

    fn path(pts: &[P], radius: f64) -> Vec<Piece> {
        let r = rounded(pts, &[], &[], radius, &always);
        path_of(&r.pts, &r.bows)
    }

    #[test]
    fn corners_become_arcs_and_corners_again() {
        let pts = [[0.0, 0.0], [10.0, 0.0], [14.0, 4.0], [14.0, 12.0], [3.0, 12.0]];
        let r = rounded(&pts, &[], &[], 1.5, &always);
        assert_eq!((r.bows.len(), r.limited.len()), (3, 0));
        assert!(r.bows.iter().all(|b| (b.arc.radius - 1.5).abs() < 1e-5));
        let s = sharpen(&path_of(&r.pts, &r.bows), &always);
        assert_eq!(s.pts, pts);
        // Rounded again they are the same arcs, to the last digit.
        let again = rounded(&s.pts, &s.wants, &s.rest, 0.0, &always);
        assert_eq!((again.pts, again.bows), (r.pts, r.bows));
    }

    #[test]
    fn arcs_of_any_kind_come_back_as_they_were() {
        let wide = |from: P, to: P, angle: f64| Piece::new(from, to, angle);
        for path in [
            vec![wide([0.0, 0.0], [4.0, 0.0], 180.0)],
            vec![Piece::Line([[0.0, 0.0], [5.0, 0.0]]), wide([5.0, 0.0], [5.0, 4.0], 270.0), Piece::Line([[5.0, 4.0], [5.0, 9.0]])],
            vec![wide([0.0, 0.0], [2.0, 2.0], 90.0), wide([2.0, 2.0], [4.0, 4.0], -90.0), wide([4.0, 4.0], [9.0, 4.0], 30.0)],
        ] {
            let s = sharpen(&path, &always);
            assert!(s.rest.is_empty());
            let r = rounded(&s.pts, &s.wants, &s.rest, 0.0, &always);
            let back = merged(&path_of(&r.pts, &r.bows));
            assert_eq!(back.len(), path.len(), "{back:?}");
            for (a, b) in path.iter().zip(&back) {
                assert!(same(a.from(), b.from()) && same(a.to(), b.to()) && dist(a.middle(), b.middle()) < 1e-5, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_radius_is_as_large_as_the_sides_allow() {
        // Two right angles 2 mm apart.
        let r = rounded(&[[0.0, 0.0], [10.0, 0.0], [10.0, 2.0], [0.0, 2.0]], &[], &[], 5.0, &always);
        assert_eq!(r.bows.len(), 2);
        assert!(r.bows.iter().all(|b| (b.arc.radius - 1.0).abs() < 1e-3), "{:?}", r.bows);
        assert_eq!(r.limited.len(), 2);
        // What `free` refuses is made smaller.
        let small = rounded(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], &[], &[], 5.0, &|a, b| a[0].min(b[0]) >= 8.0 || a[1] == b[1]);
        assert!(small.bows[0].arc.radius <= 2.0 && small.limited[0].asked == 5.0);
    }

    #[test]
    fn a_part_of_an_arc_is_found_again() {
        let p = path(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], 4.0);
        let (pts, bows) = laid(&p);
        assert_eq!(recover(&pts, &[bows[0].arc]), p);
        // Cut in the middle of one of its lines, in two, and put together again.
        let k = bows[0].at + 3;
        let q = [(pts[k][0] + pts[k + 1][0]) / 2.0, (pts[k][1] + pts[k + 1][1]) / 2.0];
        let mut first = pts[..=k].to_vec();
        first.push(q);
        let mut second = vec![q];
        second.extend(&pts[k + 1..]);
        let mut both = recover(&first, &[bows[0].arc]);
        assert!(matches!(both[..], [Piece::Line(_), Piece::Arc(_)]));
        both.extend(recover(&second, &[bows[0].arc]));
        let back = merged(&both);
        assert_eq!(back.len(), 3, "{back:?}");
        assert!((back[1].length() - p[1].length()).abs() < 1e-5);
    }
}

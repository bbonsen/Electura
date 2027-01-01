//! Points, lines and the outlines around things that a track may touch.
//!
//! Everything is in millimetres. New points lie on whole nanometres; most of them on whole
//! micrometres, because the ways around things are laid out on those.

use electura_core::geom::{closest_on_segment, point_in_polygon};
use std::sync::Arc;

pub type P = [f64; 2];

/// Copper closer than this touches; what rounding may do to a distance.
pub const TOUCH: f64 = 1e-6;

const MICRON: f64 = 1e-3;

/// The middle of a piece of copper, to be grown by a radius: a line (a point when both ends are the
/// same) or a convex area.
#[derive(Clone, Debug, PartialEq)]
pub enum Figure {
    Line(P, P),
    Area(Arc<[P]>),
    /// Lines one after the other: a part of an arc.
    Bow(Arc<[P]>),
}

impl Figure {
    pub fn new(pts: &[P]) -> Figure {
        match pts {
            [] => Figure::Line([f64::NAN; 2], [f64::NAN; 2]),
            [p] => Figure::Line(*p, *p),
            [a, b] => Figure::Line(*a, *b),
            _ => Figure::Area(pts.into()),
        }
    }

    pub fn points(&self) -> impl Iterator<Item = P> + '_ {
        let (line, area) = match self {
            Figure::Line(a, b) => (Some([*a, *b]), None),
            Figure::Area(pts) | Figure::Bow(pts) => (None, Some(pts)),
        };
        line.into_iter().flatten().chain(area.into_iter().flat_map(|a| a.iter().copied()))
    }

    /// Distance to the line `a`-`b`; 0 when they touch, cross, or the line is inside.
    pub fn distance(&self, a: P, b: P) -> f64 {
        match self {
            Figure::Line(c, d) => segment_distance(a, b, *c, *d),
            Figure::Bow(pts) => pts.windows(2).map(|s| segment_distance(a, b, s[0], s[1])).fold(f64::INFINITY, f64::min),
            Figure::Area(pts) => {
                if point_in_polygon(a, pts) {
                    return 0.0;
                }
                (0..pts.len()).map(|i| segment_distance(a, b, pts[i], pts[(i + 1) % pts.len()])).fold(f64::INFINITY, f64::min)
            }
        }
    }

    /// `[x1, y1, x2, y2]`, grown by `r`.
    pub fn bounds(&self, r: f64) -> [f64; 4] {
        self.points().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| {
            [b[0].min(p[0] - r), b[1].min(p[1] - r), b[2].max(p[0] + r), b[3].max(p[1] + r)]
        })
    }
}

pub fn dist(a: P, b: P) -> f64 {
    let d = sub(a, b);
    // `hypot` is slow in WebAssembly, and nothing here is so large or small that it would matter.
    dot(d, d).sqrt()
}

/// Distance between the lines `a`-`b` and `c`-`d`; 0 when they cross. As `geom::segment_distance`, which
/// also tells where; this is what a step of the pointer does most.
pub fn segment_distance(a: P, b: P, c: P, d: P) -> f64 {
    let (u, v) = (sub(b, a), sub(d, c));
    let (ac, ad, bc) = (sub(c, a), sub(d, a), sub(c, b));
    if cross(v, ac) * cross(v, bc) < 0.0 && cross(u, ac) * cross(u, ad) < 0.0 {
        return 0.0;
    }
    // From `p` to the line from `o` along `w`, squared.
    let to = |p: P, o: P, w: P, long: f64| {
        let r = sub(p, o);
        let t = if long > 0.0 { (dot(r, w) / long).clamp(0.0, 1.0) } else { 0.0 };
        let q = add(r, w, -t);
        dot(q, q)
    };
    let (lu, lv) = (dot(u, u), dot(v, v));
    to(a, c, v, lv).min(to(b, c, v, lv)).min(to(c, a, u, lu)).min(to(d, a, u, lu)).sqrt()
}

pub fn same(a: P, b: P) -> bool {
    (a[0] - b[0]).abs() < 1.5 * TOUCH && (a[1] - b[1]).abs() < 1.5 * TOUCH
}

pub fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

pub fn add(a: P, b: P, t: f64) -> P {
    [a[0] + b[0] * t, a[1] + b[1] * t]
}

pub fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

pub fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// The direction from `a` to `b`, one long; nothing when they are the same.
pub fn unit(a: P, b: P) -> Option<P> {
    let d = dist(a, b);
    (d > TOUCH).then(|| [(b[0] - a[0]) / d, (b[1] - a[1]) / d])
}

/// On whole nanometres.
pub fn tidy(p: P) -> P {
    [(p[0] / TOUCH).round() * 1e-6 + 0.0, (p[1] / TOUCH).round() * 1e-6 + 0.0].map(|v| (v * 1e6).round() / 1e6)
}

/// A point as whole nanometres, to look it up.
pub fn key(p: P) -> (i64, i64) {
    ((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64)
}

pub fn length(pts: &[P]) -> f64 {
    pts.windows(2).map(|s| dist(s[0], s[1])).sum()
}

pub fn overlap(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

pub fn grow(b: [f64; 4], by: f64) -> [f64; 4] {
    [b[0] - by, b[1] - by, b[2] + by, b[3] + by]
}

pub fn join(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// Drop repeated points and corners that are none.
pub fn simplify(pts: &[P]) -> Vec<P> {
    let mut out: Vec<P> = Vec::with_capacity(pts.len());
    for &p in pts {
        if out.last().is_some_and(|&q| same(p, q)) {
            continue;
        }
        while out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let (Some(u), Some(v)) = (unit(a, b), unit(b, p)) else { break };
            // Straight on: the corner is less than half a nanometre off the line.
            let off = cross(sub(b, a), sub(p, a)).abs() / dist(a, p).max(TOUCH);
            if dot(u, v) <= 0.0 || off > 0.6 * TOUCH {
                break;
            }
            out.pop();
        }
        out.push(p);
    }
    out
}

/// Which part of a connection with one corner is laid first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Posture {
    #[default]
    Diagonal,
    Straight,
}

impl Posture {
    pub fn other(self) -> Posture {
        match self {
            Posture::Diagonal => Posture::Straight,
            Posture::Straight => Posture::Diagonal,
        }
    }
}

/// From `a` to `b` with one corner of 45 degrees, or straight where that is a multiple of it.
pub fn bend(a: P, b: P, posture: Posture) -> Vec<P> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let (ax, ay) = (dx.abs(), dy.abs());
    if ax < TOUCH || ay < TOUCH || (ax - ay).abs() < TOUCH {
        return vec![a, b];
    }
    let d = ax.min(ay);
    let diagonal = [dx.signum() * d, dy.signum() * d];
    let corner = match posture {
        Posture::Diagonal => [a[0] + diagonal[0], a[1] + diagonal[1]],
        Posture::Straight => [b[0] - diagonal[0], b[1] - diagonal[1]],
    };
    vec![a, tidy(corner), b]
}

/// Whether a direction is a multiple of 45 degrees.
pub fn eighth(d: P) -> bool {
    let (x, y) = (d[0].abs(), d[1].abs());
    let m = x.max(y) * 1e-5 + TOUCH;
    x < m || y < m || (x - y).abs() < m
}

/// Where the lines through `a` along `u` and through `b` along `v` cross.
pub fn crossing(a: P, u: P, b: P, v: P) -> Option<P> {
    let n = cross(u, v);
    (n.abs() > 1e-9).then(|| add(a, u, cross(sub(b, a), v) / n))
}

/// The outline a middle line keeps outside of, to be `reach` away from a figure: eight sides at
/// multiples of 45 degrees on whole micrometres, cut down along sides of the figure at other angles.
pub fn around(figure: &Figure, reach: f64) -> Vec<P> {
    let up = |v: f64| ((v + 0.0002) / MICRON).ceil() * MICRON;
    let most = |f: &dyn Fn(P) -> f64| figure.points().map(f).fold(f64::NEG_INFINITY, f64::max);
    let r2 = reach * std::f64::consts::SQRT_2;
    let (e, s, w, n) = (up(most(&|p| p[0]) + reach), up(most(&|p| p[1]) + reach), -up(most(&|p| -p[0]) + reach), -up(most(&|p| -p[1]) + reach));
    let (se, sw, nw, ne) = (up(most(&|p| p[0] + p[1]) + r2), up(most(&|p| p[1] - p[0]) + r2), up(most(&|p| -p[0] - p[1]) + r2), up(most(&|p| p[0] - p[1]) + r2));
    let mut ring = vec![[e, e - ne], [e, se - e], [se - s, s], [s - sw, s], [w, w + sw], [w, -nw - w], [-nw - n, n], [ne + n, n]];
    let sides: Vec<(P, P)> = match figure {
        Figure::Line(a, b) if same(*a, *b) => Vec::new(),
        Figure::Line(a, b) => vec![(*a, *b), (*b, *a)],
        // The line between its ends closes a part of an arc.
        Figure::Area(pts) | Figure::Bow(pts) => (0..pts.len()).map(|i| (pts[i], pts[(i + 1) % pts.len()])).collect(),
    };
    for (a, b) in sides {
        let Some(u) = unit(a, b) else { continue };
        if eighth(sub(b, a)) {
            continue;
        }
        // The side away from the figure, whichever way round its points go.
        let mut out = [u[1], -u[0]];
        if figure.points().any(|p| dot(sub(p, a), out) > TOUCH) {
            if figure.points().any(|p| dot(sub(p, a), out) < -TOUCH) {
                continue;
            }
            out = [-out[0], -out[1]];
        }
        ring = cut(&ring, add(a, out, reach + 0.0006), out);
    }
    ring.into_iter().map(tidy).collect()
}

/// The part of a convex ring behind the line through `at` across `out`.
fn cut(ring: &[P], at: P, out: P) -> Vec<P> {
    let side = |p: P| dot(sub(p, at), out);
    let mut kept = Vec::with_capacity(ring.len() + 1);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let (x, y) = (side(a), side(b));
        if x <= 0.0 {
            kept.push(a);
        }
        if x * y < 0.0 {
            kept.push(add(a, sub(b, a), x / (x - y)));
        }
    }
    kept
}

/// The nearest point of a line through several points: `(segment, point, distance)`.
pub fn nearest(pts: &[P], p: P) -> (usize, P, f64) {
    let mut best = (0, pts[0], dist(pts[0], p));
    for (i, s) in pts.windows(2).enumerate() {
        let q = closest_on_segment(p, s[0], s[1]);
        let d = dist(p, q);
        if d < best.2 - 1e-12 {
            best = (i, q, d);
        }
    }
    best
}

/// A line beside another, `by` to the right of the way it goes (y down), with mitred corners.
pub fn beside(pts: &[P], by: f64) -> Vec<P> {
    let right = |s: &[P]| unit(s[0], s[1]).map(|u| [-u[1], u[0]]);
    let mut out = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        let before = i.checked_sub(1).and_then(|j| right(&pts[j..=i]));
        let after = pts.get(i..i + 2).and_then(right);
        let n = match (before, after) {
            (Some(a), Some(b)) => {
                let m = [a[0] + b[0], a[1] + b[1]];
                let k = dot(m, a);
                if k < 1e-3 { a } else { [m[0] / k, m[1] / k] }
            }
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => [0.0, 0.0],
        };
        out.push(tidy(add(pts[i], n, by)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_are_those_of_the_design_rule_check() {
        let mut n = 7u64;
        let mut v = || {
            n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((n >> 40) % 9) as f64 * 0.37 + (n >> 60) as f64 * 1e-4
        };
        for _ in 0..20_000 {
            let [a, b, c, d] = [0; 4].map(|_| [v(), v()]);
            let (mine, theirs) = (segment_distance(a, b, c, d), electura_core::geom::segment_distance(a, b, c, d));
            assert!((mine - theirs).abs() < 1e-12, "{a:?} {b:?} {c:?} {d:?}: {mine} {theirs}");
        }
    }

    #[test]
    fn the_outline_around_a_figure_keeps_the_distance_and_stays_close() {
        let figures = [
            Figure::new(&[[1.0, 2.0]]),
            Figure::new(&[[0.0, 0.0], [3.0, 3.0]]),
            Figure::new(&[[0.0, 0.0], [3.0, 1.0]]),
            Figure::new(&[[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [0.0, 1.0]]),
            Figure::new(&[[0.0, 1.0], [1.9, 1.6], [2.2, 0.6], [0.3, 0.0]]),
        ];
        for f in &figures {
            let ring = around(f, 0.325);
            assert!(ring.len() >= 8);
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                let d = f.distance(a, b);
                assert!((0.325..0.327).contains(&d) || dist(a, b) < 0.4 && d < 0.5, "{f:?}: {d} at {a:?}-{b:?}");
                assert!(d >= 0.325);
            }
        }
    }

    #[test]
    fn corners_and_repeated_points_that_mean_nothing_go() {
        assert_eq!(simplify(&[[0.0, 0.0], [1.0, 0.0], [1.0, 0.0], [2.0, 0.0], [3.0, 1.0], [2.5, 0.5]]), vec![[0.0, 0.0], [2.0, 0.0], [3.0, 1.0], [2.5, 0.5]]);
        assert_eq!(bend([0.0, 0.0], [3.0, 1.0], Posture::Diagonal), vec![[0.0, 0.0], [1.0, 1.0], [3.0, 1.0]]);
        assert_eq!(bend([0.0, 0.0], [3.0, 1.0], Posture::Straight), vec![[0.0, 0.0], [2.0, 0.0], [3.0, 1.0]]);
        assert_eq!(bend([0.0, 0.0], [-2.0, 2.0], Posture::Straight).len(), 2);
    }

    #[test]
    fn a_line_beside_another_stays_parallel() {
        let line = [[0.0, 0.0], [5.0, 0.0], [8.0, 3.0], [8.0, 9.0]];
        let side = beside(&line, 0.5);
        assert_eq!(side[0], [0.0, 0.5]);
        assert_eq!(side[3], [7.5, 9.0]);
        for (a, b) in line.windows(2).zip(side.windows(2)) {
            assert!((segment_distance(a[0], a[1], b[0], b[1]) - 0.5).abs() < 1e-5);
        }
    }
}

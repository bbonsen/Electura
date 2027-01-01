//! Surfaces with their two coordinates, here called u and v. What leads from a point in space back to
//! its u and v is what makes it possible to cut a face into triangles in the plane.

use crate::curve::{bases, flat, round_step, Curve, Spline};
use crate::space::{add, cross, distance, dot, length, sub, times, unit, Axes, P};
use std::f64::consts::{FRAC_PI_2, TAU};

/// Nearer to an axis than this, a direction around it has no meaning.
const AT_AXIS: f64 = 1e-6;

#[derive(Clone, Debug)]
pub struct SplineSurface {
    pub degree: [usize; 2],
    /// Control points times their weight, and the weight; v runs faster.
    pub points: Vec<[f64; 4]>,
    pub count: [usize; 2],
    pub knots: [Vec<f64>; 2],
    /// Points on it, to begin a search from.
    samples: Vec<([f64; 2], P)>,
    period: [Option<f64>; 2],
}

#[derive(Clone, Debug)]
pub enum Surface {
    Plane(Axes),
    Cylinder(Axes, f64),
    /// The radius at zero, and by how much it grows per length of the axis.
    Cone(Axes, f64, f64),
    Sphere(Axes, f64),
    /// The radius of the ring and that of the tube.
    Torus(Axes, f64, f64),
    /// A curve turned about the z of a place.
    Turned(Axes, Curve),
    /// A curve drawn out along a direction.
    Drawn(Curve, P),
    Spline(Box<SplineSurface>),
}

impl SplineSurface {
    pub fn new(degree: [usize; 2], count: [usize; 2], points: Vec<[f64; 4]>, knots: [Vec<f64>; 2]) -> SplineSurface {
        let mut s = SplineSurface { degree, points, count, knots, samples: Vec::new(), period: [None; 2] };
        let [ru, rv] = [s.range(0), s.range(1)];
        let n = count.map(|c| (c * 2).clamp(4, 40));
        for i in 0..=n[0] {
            for j in 0..=n[1] {
                let uv = [ru[0] + (ru[1] - ru[0]) * i as f64 / n[0] as f64, rv[0] + (rv[1] - rv[0]) * j as f64 / n[1] as f64];
                s.samples.push((uv, s.at(uv)));
            }
        }
        let meets = |s: &SplineSurface, axis: usize| {
            let (r, other) = (s.range(axis), s.range(1 - axis));
            let mut apart = 0.0f64;
            let mut long = 0.0f64;
            for k in 0..=4 {
                let mut a = [0.0; 2];
                a[1 - axis] = other[0] + (other[1] - other[0]) * k as f64 / 4.0;
                let (mut b, mut m) = (a, a);
                (a[axis], b[axis], m[axis]) = (r[0], r[1], (r[0] + r[1]) / 2.0);
                apart = apart.max(distance(s.at(a), s.at(b)));
                long = long.max(distance(s.at(a), s.at(m)));
            }
            (apart < 1e-6 && long > 1e-5).then_some(r[1] - r[0])
        };
        s.period = [meets(&s, 0), meets(&s, 1)];
        s
    }

    pub fn range(&self, axis: usize) -> [f64; 2] {
        [self.knots[axis][self.degree[axis]], self.knots[axis][self.count[axis]]]
    }

    fn at(&self, uv: [f64; 2]) -> P {
        let (fu, nu) = bases(self.degree[0], &self.knots[0], self.count[0], uv[0]);
        let (fv, nv) = bases(self.degree[1], &self.knots[1], self.count[1], uv[1]);
        let mut sum = [0.0; 4];
        for (i, a) in nu[..=self.degree[0]].iter().enumerate() {
            let row = (fu + i) * self.count[1] + fv;
            for (p, b) in self.points[row..=row + self.degree[1]].iter().zip(nv) {
                for k in 0..4 {
                    sum[k] += p[k] * a * b;
                }
            }
        }
        flat(sum)
    }

    /// The curve along `axis` at the other coordinate `t`.
    fn along(&self, axis: usize, t: f64) -> Curve {
        let other = 1 - axis;
        let (first, n) = bases(self.degree[other], &self.knots[other], self.count[other], t);
        let points = (0..self.count[axis]).map(|i| {
            let mut sum = [0.0; 4];
            for (k, b) in n[..=self.degree[other]].iter().enumerate() {
                let p = self.points[if axis == 0 { i * self.count[1] + first + k } else { (first + k) * self.count[1] + i }];
                (0..4).for_each(|c| sum[c] += p[c] * b);
            }
            sum
        });
        Curve::Spline(Spline { degree: self.degree[axis], points: points.collect(), knots: self.knots[axis].clone() })
    }
}

/// Where in `range` `far` is smallest: of `n` places the best ones are followed in ever smaller steps.
/// Not only the best, because a large curve can come near to a point without going through it.
fn search(range: [f64; 2], n: usize, hint: Option<f64>, far: &dyn Fn(f64) -> f64) -> f64 {
    if let Some(h) = hint.filter(|h| *h >= range[0] && *h <= range[1] && far(*h) < 1e-7) {
        return h;
    }
    let first = (range[1] - range[0]) / n as f64;
    let all: Vec<f64> = (0..=n).map(|i| far(range[0] + first * i as f64)).collect();
    let mut low: Vec<usize> = (0..=n).filter(|i| (*i == 0 || all[*i] <= all[i - 1]) && (*i == n || all[*i] <= all[i + 1])).collect();
    low.sort_by(|a, b| all[*a].total_cmp(&all[*b]));
    let mut found = (range[0], f64::INFINITY);
    for i in low.into_iter().take(4) {
        let (mut t, mut best, mut step) = (range[0] + first * i as f64, all[i], first);
        while step > (range[1] - range[0]) * 1e-11 && best > 1e-9 {
            let mut moved = false;
            for to in [t - step, t + step].map(|v| v.clamp(range[0], range[1])) {
                let d = far(to);
                if d < best {
                    (t, best, moved) = (to, d, true);
                }
            }
            if !moved {
                step /= 2.0;
            }
        }
        if best < found.1 {
            found = (t, best);
        }
        if best < 1e-6 {
            return t;
        }
    }
    // Two places may lie within one step.
    if n < 1000 { search(range, 2048, None, far) } else { found.0 }
}

impl Surface {
    pub fn at(&self, [u, v]: [f64; 2]) -> P {
        let (s, c) = u.sin_cos();
        match self {
            Surface::Plane(a) => a.out([u, v, 0.0]),
            Surface::Cylinder(a, r) => a.out([r * c, r * s, v]),
            Surface::Cone(a, r, k) => a.out([(r + v * k) * c, (r + v * k) * s, v]),
            Surface::Sphere(a, r) => a.out([r * v.cos() * c, r * v.cos() * s, r * v.sin()]),
            Surface::Torus(a, big, r) => a.out([(big + r * v.cos()) * c, (big + r * v.cos()) * s, r * v.sin()]),
            Surface::Turned(a, curve) => {
                let p = a.inward(curve.at(v));
                a.out([p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]])
            }
            Surface::Drawn(curve, d) => add(curve.at(u), times(*d, v)),
            Surface::Spline(sp) => {
                let wrap = |axis: usize, t: f64| {
                    let r = sp.range(axis);
                    if sp.period[axis].is_some() && (t < r[0] || t > r[1]) { r[0] + (t - r[0]).rem_euclid(r[1] - r[0]) } else { t }
                };
                sp.at([wrap(0, u), wrap(1, v)])
            }
        }
    }

    /// Where the surface faces at a point of its.
    pub fn normal(&self, [u, v]: [f64; 2]) -> P {
        let (s, c) = u.sin_cos();
        match self {
            Surface::Plane(a) => a.z,
            Surface::Cylinder(a, _) => a.turn([c, s, 0.0]),
            Surface::Cone(a, _, k) => unit(a.turn([c, s, -k])).unwrap_or(a.z),
            Surface::Sphere(a, _) | Surface::Torus(a, ..) => a.turn([v.cos() * c, v.cos() * s, v.sin()]),
            _ => {
                let (ru, rv) = (self.range(0).unwrap_or([0.0, 1.0]), self.range(1).unwrap_or([0.0, 1.0]));
                let size = [ru[1] - ru[0], rv[1] - rv[0]];
                // On an edge that is a single point there is no direction; a little beside it there is.
                for shift in [0.0, 1e-4, 1e-2] {
                    let inward = |t: f64, r: [f64; 2], size: f64| if t > (r[0] + r[1]) / 2.0 { t - shift * size } else { t + shift * size };
                    let at = [inward(u, ru, size[0]), inward(v, rv, size[1])];
                    let slope = |axis: usize| {
                        let h = size[axis] * 1e-5;
                        let (mut a, mut b) = (at, at);
                        a[axis] -= h;
                        b[axis] += h;
                        sub(self.at(b), self.at(a))
                    };
                    let (du, dv) = (slope(0), slope(1));
                    let n = cross(du, dv);
                    if length(n) > 1e-6 * length(du).max(length(dv)).powi(2) {
                        if let Some(n) = unit(n) {
                            return n;
                        }
                    }
                }
                [0.0, 0.0, 1.0]
            }
        }
    }

    /// After how much a coordinate comes back to the same point.
    pub fn period(&self, axis: usize) -> Option<f64> {
        match (self, axis) {
            (Surface::Cylinder(..) | Surface::Cone(..) | Surface::Sphere(..) | Surface::Turned(..), 0) | (Surface::Torus(..), _) => Some(TAU),
            (Surface::Turned(_, c), 1) | (Surface::Drawn(c, _), 0) => c.period(),
            (Surface::Spline(s), _) => s.period[axis],
            _ => None,
        }
    }

    /// From where to where a coordinate runs, where the surface itself has an end.
    pub fn range(&self, axis: usize) -> Option<[f64; 2]> {
        match (self, axis) {
            (Surface::Sphere(..), 1) => Some([-FRAC_PI_2, FRAC_PI_2]),
            (Surface::Cylinder(..) | Surface::Cone(..) | Surface::Sphere(..) | Surface::Turned(..), 0) | (Surface::Torus(..), _) => Some([0.0, TAU]),
            (Surface::Turned(_, c), 1) | (Surface::Drawn(c, _), 0) => c.range(),
            (Surface::Spline(s), _) => Some(s.range(axis)),
            _ => None,
        }
    }

    /// Values of v at which all the way around is one point: below and above.
    pub fn poles(&self) -> [Option<f64>; 2] {
        let at_end = |i: usize| {
            let v = self.range(1)?[i];
            let r = self.range(0)?;
            let p = self.at([r[0], v]);
            (1..4).all(|k| distance(p, self.at([r[0] + (r[1] - r[0]) * k as f64 / 4.0, v])) < 1e-5).then_some(v)
        };
        match self {
            Surface::Cone(_, r, k) if *k > 0.0 => [Some(-r / k), None],
            Surface::Cone(_, r, k) if *k < 0.0 => [None, Some(-r / k)],
            Surface::Sphere(..) | Surface::Turned(..) | Surface::Spline(_) => [at_end(0), at_end(1)],
            _ => [None; 2],
        }
    }

    /// The coordinates of a point on it; one is missing where it can be anything. `hint` is a place near
    /// by, if one is known.
    pub fn find(&self, p: P, hint: Option<[f64; 2]>) -> [Option<f64>; 2] {
        let around = |q: P| (q[0].hypot(q[1]) > AT_AXIS).then(|| q[1].atan2(q[0]));
        match self {
            Surface::Plane(a) => {
                let q = a.inward(p);
                [Some(q[0]), Some(q[1])]
            }
            Surface::Cylinder(a, _) => {
                let q = a.inward(p);
                [around(q), Some(q[2])]
            }
            Surface::Cone(a, r, k) => {
                let q = a.inward(p);
                // Beyond the tip the cone goes on, on the other side.
                let u = around(q).map(|u| if r + q[2] * k < 0.0 { u + std::f64::consts::PI } else { u });
                [u, Some(q[2])]
            }
            Surface::Sphere(a, _) => {
                let q = a.inward(p);
                [around(q), Some(q[2].atan2(q[0].hypot(q[1])))]
            }
            Surface::Torus(a, big, _) => {
                let q = a.inward(p);
                [around(q), Some(q[2].atan2(q[0].hypot(q[1]) - big))]
            }
            Surface::Turned(a, curve) => {
                let q = a.inward(p);
                let want = [q[0].hypot(q[1]), q[2]];
                // The curve lies in a plane with the axis and may go through it. The side it is on tells
                // two places apart that are equally far out.
                let range = curve.range().unwrap_or([-3.0, 3.0]);
                let some: Vec<P> = (0..=8).map(|i| a.inward(curve.at(range[0] + (range[1] - range[0]) * i as f64 / 8.0))).collect();
                let out = some.iter().copied().max_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1]))).and_then(|p| unit([p[0], p[1], 0.0])).unwrap_or([1.0, 0.0, 0.0]);
                let flat = some.iter().all(|p| (p[0] * out[1] - p[1] * out[0]).abs() < 1e-6);
                let signed = |t: f64| {
                    let c = a.inward(curve.at(t));
                    [if flat { dot(c, out) } else { c[0].hypot(c[1]) }, c[2]]
                };
                let on_side = |side: f64, n: usize| {
                    let far = |t: f64| {
                        let c = signed(t);
                        (c[0] - want[0] * side).hypot(c[1] - want[1])
                    };
                    let t = search(range, n, hint.map(|h| h[1]), &far);
                    (t, far(t))
                };
                let along = || {
                    let first = if hint.is_some_and(|h| signed(h[1])[0] < 0.0) { -1.0 } else { 1.0 };
                    let mut best = on_side(first, 64);
                    if best.1 > 1e-6 && flat {
                        let other = on_side(-first, 64);
                        if other.1 < best.1 {
                            best = other;
                        }
                    }
                    best.0
                };
                let v = match curve {
                    Curve::Line { o, d } => {
                        let (o, d) = (a.inward(*o), [dot(*d, a.x), dot(*d, a.y), dot(*d, a.z)]);
                        if d[2].abs() > 1e-9 * length(d) {
                            (q[2] - o[2]) / d[2]
                        } else {
                            // A flat ring: where the line is as far from the axis as the point.
                            let (k2, k1, k0) = (d[0] * d[0] + d[1] * d[1], o[0] * d[0] + o[1] * d[1], o[0] * o[0] + o[1] * o[1] - want[0] * want[0]);
                            let root = (k1 * k1 - k2 * k0).max(0.0).sqrt();
                            let both = [(-k1 + root) / k2, (-k1 - root) / k2];
                            let near = hint.map_or(0.0, |h| h[1]);
                            if (both[0] - near).abs() <= (both[1] - near).abs() { both[0] } else { both[1] }
                        }
                    }
                    _ => along(),
                };
                let u = around(q).zip(around(a.inward(curve.at(v)))).map(|(p, c)| p - c);
                [u, Some(v)]
            }
            Surface::Drawn(curve, d) => {
                let along = dot(*d, *d);
                let level = |q: P| sub(q, times(*d, dot(q, *d) / along));
                let want = level(p);
                let u = match curve {
                    Curve::Line { o, d: dir } => {
                        let (o, dir) = (level(*o), level(*dir));
                        dot(sub(want, o), dir) / dot(dir, dir).max(1e-18)
                    }
                    _ => search(curve.range().unwrap_or([-3.0, 3.0]), 64, hint.map(|h| h[0]), &|t| distance(level(curve.at(t)), want)),
                };
                [Some(u), Some(dot(sub(p, curve.at(u)), *d) / along)]
            }
            Surface::Spline(s) => {
                let mut best = hint.map(|h| self.slide(p, h));
                // Files have points up to a thousandth beside their surface.
                if best.is_none_or(|b| b.1 > 1e-3) {
                    let mut near: Vec<&([f64; 2], P)> = s.samples.iter().collect();
                    near.sort_by(|a, b| distance(a.1, p).total_cmp(&distance(b.1, p)));
                    for start in near.into_iter().take(4) {
                        let found = self.slide(p, start.0);
                        if best.is_none_or(|b| found.1 < b.1) {
                            best = Some(found);
                        }
                        if found.1 < 1e-6 {
                            break;
                        }
                    }
                }
                let uv = best.map_or([0.0; 2], |b| b.0);
                let anything = |axis: usize| {
                    let r = s.range(axis);
                    let edge = s.range(1 - axis);
                    (uv[1 - axis] - edge[0]).min(edge[1] - uv[1 - axis]) < (edge[1] - edge[0]) * 1e-4
                        && (0..4).all(|k| {
                            let mut at = uv;
                            at[axis] = r[0] + (r[1] - r[0]) * k as f64 / 3.0;
                            distance(self.at(at), p) < 1e-5
                        })
                };
                [(!anything(0)).then_some(uv[0]), (!anything(1)).then_some(uv[1])]
            }
        }
    }

    /// From a place on a spline surface to the one nearest to `p`, and how far it still is.
    fn slide(&self, p: P, mut at: [f64; 2]) -> ([f64; 2], f64) {
        let r = [0, 1].map(|axis| self.range(axis).unwrap_or([0.0, 1.0]));
        let held = |axis: usize, t: f64| if self.period(axis).is_some() { t } else { t.clamp(r[axis][0], r[axis][1]) };
        let mut far = distance(self.at(at), p);
        for _ in 0..30 {
            if far < 1e-9 {
                break;
            }
            let slope = |axis: usize| {
                let h = (r[axis][1] - r[axis][0]) * 1e-6;
                let (mut a, mut b) = (at, at);
                a[axis] = held(axis, at[axis] - h);
                b[axis] = held(axis, at[axis] + h);
                times(sub(self.at(b), self.at(a)), 1.0 / (b[axis] - a[axis]))
            };
            let (du, dv, miss) = (slope(0), slope(1), sub(p, self.at(at)));
            let (a, b, c) = (dot(du, du), dot(du, dv), dot(dv, dv));
            let (e, f) = (dot(du, miss), dot(dv, miss));
            let det = a * c - b * b;
            let step = if det > 1e-12 * a * c { [(e * c - f * b) / det, (f * a - e * b) / det] } else { [e / a.max(1e-18), f / c.max(1e-18)] };
            let mut share = 1.0;
            loop {
                let to = [held(0, at[0] + step[0] * share), held(1, at[1] + step[1] * share)];
                let d = distance(self.at(to), p);
                if d < far {
                    let gained = far - d;
                    (at, far) = (to, d);
                    if gained < 1e-12 {
                        return (at, far);
                    }
                    break;
                }
                share /= 2.0;
                if share < 1e-3 {
                    return (at, far);
                }
            }
        }
        (at, far)
    }

    /// Values of a coordinate at which a face has to be cut, so that flat pieces stray from the surface
    /// by no more than `near`. `across` is where the face reaches from and to in the other coordinate.
    pub fn cuts(&self, axis: usize, [lo, hi]: [f64; 2], across: [f64; 2], near: f64) -> Vec<f64> {
        let even = |step: f64| -> Vec<f64> {
            // At the same places for every face of the surface.
            let n = (TAU / step).ceil().max(4.0);
            let step = TAU / n;
            (((lo / step).floor() as i64 + 1)..).map(|i| i as f64 * step).take_while(|t| *t < hi).collect()
        };
        match (self, axis) {
            (Surface::Cylinder(_, r), 0) => even(round_step(*r, near)),
            (Surface::Cone(_, r, k), 0) => even(round_step(across.map(|v| (r + k * v).abs()).into_iter().fold(0.0, f64::max), near)),
            (Surface::Sphere(_, r), _) => even(round_step(*r, near)),
            (Surface::Torus(_, big, r), 0) => even(round_step(big + r, near)),
            (Surface::Torus(_, _, r), 1) => even(round_step(*r, near)),
            (Surface::Turned(a, c), 0) => {
                let [from, to] = c.range().unwrap_or([0.0, 1.0]);
                let widest = (0..=8).map(|i| a.inward(c.at(from + (to - from) * i as f64 / 8.0))).map(|p| p[0].hypot(p[1])).fold(0.0, f64::max);
                even(round_step(widest, near))
            }
            (Surface::Turned(_, c), 1) | (Surface::Drawn(c, _), 0) => match (c.period(), c.range()) {
                (Some(p), Some([a, b])) => {
                    let base = c.between(a, b, near);
                    let whole = base.into_iter().chain([b]);
                    let turns = ((lo - a) / p).floor() as i64..=((hi - a) / p).floor() as i64;
                    let all: Vec<f64> = whole.collect();
                    turns.flat_map(|k| all.iter().map(move |t| t + p * k as f64)).filter(|t| *t > lo && *t < hi).collect()
                }
                _ => c.between(lo, hi, near),
            },
            (Surface::Spline(s), _) => {
                let (r, other) = (s.range(axis), s.range(1 - axis));
                let mut breaks = s.knots[axis][s.degree[axis]..=s.count[axis]].to_vec();
                breaks.dedup();
                let mut parts = vec![1usize; breaks.len() - 1];
                for k in 0..=4 {
                    let line = s.along(axis, other[0] + (other[1] - other[0]) * k as f64 / 4.0);
                    let stops = line.between(r[0], r[1], near);
                    for (i, w) in breaks.windows(2).enumerate() {
                        let inner = stops.iter().filter(|t| **t > w[0] && **t < w[1]).count();
                        parts[i] = parts[i].max(inner + 1).min(64);
                    }
                }
                let one: Vec<f64> = breaks.windows(2).zip(&parts).flat_map(|(w, n)| (0..*n).map(|i| w[0] + (w[1] - w[0]) * i as f64 / *n as f64).collect::<Vec<_>>()).chain([r[1]]).collect();
                let long = r[1] - r[0];
                let turns = if s.period[axis].is_some() { ((lo - r[0]) / long).floor() as i64..=((hi - r[0]) / long).floor() as i64 } else { 0..=0 };
                turns.flat_map(|k| one.iter().map(move |t| t + long * k as f64)).filter(|t| *t > lo && *t < hi).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Whether a straight line in u and v is one in space wherever both ends are on a line of the
    /// surface, so that nothing has to be looked at between them.
    pub fn simple(&self) -> bool {
        matches!(self, Surface::Plane(_) | Surface::Cylinder(..) | Surface::Cone(..) | Surface::Sphere(..) | Surface::Torus(..))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dome() -> Surface {
        // A hill of degree two in both directions.
        let points = (0..9).map(|i| [(i / 3) as f64, (i % 3) as f64, if i == 4 { 2.0 } else { 0.0 }, 1.0]).collect();
        let k = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        Surface::Spline(Box::new(SplineSurface::new([2, 2], [3, 3], points, [k.clone(), k])))
    }

    #[test]
    fn a_point_is_found_again() {
        let a = Axes::new([1.0, 2.0, 3.0], Some([1.0, 1.0, 0.2]), Some([0.0, 1.0, 0.0]));
        let circle = Curve::Ellipse { at: Axes::new([5.0, 0.0, 0.0], Some([0.0, 1.0, 0.0]), None), a: 1.0, b: 1.0 };
        let all = [
            Surface::Plane(a),
            Surface::Cylinder(a, 2.0),
            Surface::Cone(a, 2.0, 0.5),
            Surface::Cone(a, 2.0, -0.5),
            Surface::Sphere(a, 2.0),
            Surface::Torus(a, 5.0, 1.0),
            Surface::Turned(Axes::HERE, circle.clone()),
            Surface::Turned(a, Curve::Line { o: [4.0, 2.0, 3.0], d: [0.3, 0.1, 1.0] }),
            Surface::Drawn(circle, [0.2, 2.0, 0.0]),
            dome(),
        ];
        for s in &all {
            for uv in [[0.3, 0.4], [0.9, 0.7], [0.1, 0.95]] {
                let p = s.at(uv);
                let [u, v] = s.find(p, None).map(Option::unwrap);
                assert!(distance(s.at([u, v]), p) < 1e-6, "{s:?} {uv:?}: {u} {v}");
                // The direction is that of u across v.
                let h = 1e-5;
                let (du, dv) = (sub(s.at([uv[0] + h, uv[1]]), p), sub(s.at([uv[0], uv[1] + h]), p));
                assert!(dot(unit(cross(du, dv)).unwrap(), s.normal(uv)) > 0.999, "{s:?}");
            }
        }
    }

    #[test]
    fn ends_that_are_one_point() {
        assert_eq!(Surface::Cone(Axes::HERE, 2.0, 0.5).poles(), [Some(-4.0), None]);
        assert_eq!(Surface::Cylinder(Axes::HERE, 1.0).poles(), [None; 2]);
        assert!(Surface::Sphere(Axes::HERE, 1.0).poles().iter().all(Option::is_some));
        assert_eq!(Surface::Sphere(Axes::HERE, 1.0).find([0.0, 0.0, 1.0], None)[0], None);
        assert_eq!(dome().poles(), [None; 2]);
    }

    #[test]
    fn cuts_are_where_it_bends() {
        assert_eq!(Surface::Cylinder(Axes::HERE, 1.0).cuts(1, [0.0, 100.0], [0.0, 1.0], 0.01), Vec::<f64>::new());
        let c = Surface::Cylinder(Axes::HERE, 1.0).cuts(0, [0.0, TAU], [0.0, 1.0], 0.01);
        assert!(c.len() > 15 && c[0] > 0.0 && *c.last().unwrap() < TAU);
        assert!(dome().cuts(0, [0.0, 1.0], [0.0, 1.0], 0.01).len() > 3);
    }
}

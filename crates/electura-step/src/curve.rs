//! Curves in space and how to walk along them in straight steps.

use crate::space::{add, distance, dot, middle, sub, times, Axes, P};
use std::f64::consts::{PI, TAU};

/// The largest turn from one step to the next on anything round: half a right angle would show.
const MAX_TURN: f64 = PI / 6.0;

/// How far one may turn on a circle of radius `r` without the straight line straying by more than `near`.
pub fn round_step(r: f64, near: f64) -> f64 {
    (2.0 * (1.0 - (near / r.max(1e-9)).min(0.5)).acos()).min(MAX_TURN)
}

/// A spline by its control points, which carry their weight as a fourth number.
#[derive(Clone, Debug)]
pub struct Spline {
    pub degree: usize,
    pub points: Vec<[f64; 4]>,
    pub knots: Vec<f64>,
}

/// Values of the spline bases at `t`: the first control point they belong to, and one for each.
pub fn bases(degree: usize, knots: &[f64], count: usize, t: f64) -> (usize, [f64; MAX_DEGREE + 1]) {
    let t = t.clamp(knots[degree], knots[count]);
    let span = knots[degree + 1..count].partition_point(|k| *k <= t) + degree;
    let mut n = [0.0; MAX_DEGREE + 1];
    n[0] = 1.0;
    for d in 1..=degree {
        let mut carry = 0.0;
        for i in 0..d {
            let (left, right) = (knots[span + i + 1 - d], knots[span + i + 1]);
            let share = if right > left { n[i] / (right - left) } else { 0.0 };
            n[i] = carry + (right - t) * share;
            carry = (t - left) * share;
        }
        n[d] = carry;
    }
    (span - degree, n)
}

/// More than any program writes.
pub const MAX_DEGREE: usize = 15;

/// Whether these numbers describe a spline at all.
pub fn fits(degree: usize, knots: &[f64], count: usize) -> bool {
    (1..=MAX_DEGREE).contains(&degree) && count > degree && knots.len() == count + degree + 1 && knots.windows(2).all(|w| w[0] <= w[1]) && knots[degree] < knots[count]
}

pub fn flat(p: [f64; 4]) -> P {
    [p[0] / p[3], p[1] / p[3], p[2] / p[3]]
}

impl Spline {
    pub fn range(&self) -> [f64; 2] {
        [self.knots[self.degree], self.knots[self.points.len()]]
    }

    pub fn at(&self, t: f64) -> P {
        let (first, n) = bases(self.degree, &self.knots, self.points.len(), t);
        let mut sum = [0.0; 4];
        for (p, b) in self.points[first..=first + self.degree].iter().zip(n) {
            for k in 0..4 {
                sum[k] += p[k] * b;
            }
        }
        flat(sum)
    }

    /// The knots without repetition.
    fn breaks(&self) -> Vec<f64> {
        let mut k = self.knots[self.degree..=self.points.len()].to_vec();
        k.dedup();
        k
    }
}

#[derive(Clone, Debug)]
pub enum Curve {
    Line { o: P, d: P },
    /// A circle or an ellipse with its half axes along x and y.
    Ellipse { at: Axes, a: f64, b: f64 },
    Hyperbola { at: Axes, a: f64, b: f64 },
    Parabola { at: Axes, f: f64 },
    Spline(Spline),
    Chain(Vec<P>),
}

impl Curve {
    pub fn at(&self, t: f64) -> P {
        match self {
            Curve::Line { o, d } => add(*o, times(*d, t)),
            Curve::Ellipse { at, a, b } => at.out([a * t.cos(), b * t.sin(), 0.0]),
            Curve::Hyperbola { at, a, b } => at.out([a * t.cosh(), b * t.sinh(), 0.0]),
            Curve::Parabola { at, f } => at.out([f * t * t, 2.0 * f * t, 0.0]),
            Curve::Spline(s) => s.at(t),
            Curve::Chain(p) => {
                let i = (t.max(0.0) as usize).min(p.len() - 2);
                let k = t - i as f64;
                add(times(p[i], 1.0 - k), times(p[i + 1], k))
            }
        }
    }

    /// From where to where it runs by itself; a line runs on for ever.
    pub fn range(&self) -> Option<[f64; 2]> {
        match self {
            Curve::Ellipse { .. } => Some([0.0, TAU]),
            Curve::Spline(s) => Some(s.range()),
            Curve::Chain(p) => Some([0.0, (p.len() - 1) as f64]),
            _ => None,
        }
    }

    pub fn period(&self) -> Option<f64> {
        match self {
            Curve::Ellipse { .. } => Some(TAU),
            Curve::Spline(_) | Curve::Chain(_) => {
                let [a, b] = self.range()?;
                (distance(self.at(a), self.at(b)) < 1e-7).then_some(b - a)
            }
            _ => None,
        }
    }

    /// Where on the curve the point nearest to `p` is.
    pub fn nearest(&self, p: P) -> f64 {
        match self {
            Curve::Line { o, d } => dot(sub(p, *o), *d) / dot(*d, *d),
            Curve::Ellipse { at, a, b } => {
                let q = at.inward(p);
                let mut t = (q[1] * a).atan2(q[0] * b);
                if (a - b).abs() > 1e-9 {
                    t = self.closer(p, t, 0.1);
                }
                t.rem_euclid(TAU)
            }
            Curve::Hyperbola { at, b, .. } => (at.inward(p)[1] / b).asinh(),
            Curve::Parabola { at, f } => at.inward(p)[1] / (2.0 * f),
            Curve::Spline(_) | Curve::Chain(_) => {
                let [a, b] = self.range().unwrap_or([0.0, 1.0]);
                // The ends first: that is where the corners of an edge are as a rule.
                for t in [a, b] {
                    if distance(self.at(t), p) < 1e-6 {
                        return t;
                    }
                }
                let n = if let Curve::Spline(s) = self { (s.points.len() * 4).min(400) } else { 200 };
                let step = (b - a) / n as f64;
                let far = |i: &usize| distance(self.at(a + step * *i as f64), p);
                let best = (0..=n).min_by(|i, j| far(i).total_cmp(&far(j))).unwrap_or(0);
                self.closer(p, a + step * best as f64, step).clamp(a, b)
            }
        }
    }

    /// Improve `t` by halving, within `reach` of it.
    fn closer(&self, p: P, mut t: f64, mut reach: f64) -> f64 {
        let far = |t: f64| distance(self.at(t), p);
        let mut best = far(t);
        for _ in 0..60 {
            let mut moved = false;
            for to in [t - reach, t + reach] {
                let d = far(to);
                if d < best {
                    (t, best, moved) = (to, d, true);
                }
            }
            if !moved {
                reach /= 2.0;
            }
        }
        t
    }

    /// Points between `from` and `to`, without the first and the last, near enough that the straight
    /// lines between them stray from the curve by no more than `near`.
    pub fn between(&self, from: f64, to: f64, near: f64) -> Vec<f64> {
        match self {
            Curve::Line { .. } => Vec::new(),
            Curve::Ellipse { a, b, .. } => {
                let n = ((to - from).abs() / round_step(a.max(*b), near) - 1e-6).ceil().max(1.0) as usize;
                (1..n).map(|i| from + (to - from) * i as f64 / n as f64).collect()
            }
            _ => {
                let mut stops = vec![from];
                let (lo, hi) = (from.min(to), from.max(to));
                let breaks: Vec<f64> = match self {
                    Curve::Spline(s) => s.breaks(),
                    Curve::Chain(p) => (0..p.len()).map(|i| i as f64).collect(),
                    _ => Vec::new(),
                };
                let tiny = (hi - lo) * 1e-6;
                let mut inner: Vec<f64> = breaks.into_iter().filter(|k| *k > lo + tiny && *k < hi - tiny).collect();
                if from > to {
                    inner.reverse();
                }
                stops.extend(inner);
                stops.push(to);
                let mut out = Vec::new();
                for w in stops.windows(2) {
                    self.split(w[0], w[1], near, 0, &mut out);
                    out.push(w[1]);
                }
                out.pop();
                out
            }
        }
    }

    fn split(&self, a: f64, b: f64, near: f64, depth: usize, out: &mut Vec<f64>) {
        let (pa, pb) = (self.at(a), self.at(b));
        let strays = [0.25, 0.5, 0.75].iter().any(|k| {
            let p = self.at(a + (b - a) * k);
            distance(p, add(times(pa, 1.0 - k), times(pb, *k))) > near
        });
        let m = (a + b) / 2.0;
        // A curve that comes back to where it began has no chord to compare with.
        let closed = depth == 0 && distance(pa, pb) < near && distance(self.at(m), middle(pa, pb)) > near;
        if depth < 8 && (strays || closed) {
            self.split(a, m, near, depth + 1, out);
            out.push(m);
            self.split(m, b, near, depth + 1, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quarter of a circle as a spline with weights, exact.
    fn quarter() -> Curve {
        let w = 0.5f64.sqrt();
        Curve::Spline(Spline { degree: 2, points: vec![[2.0, 0.0, 0.0, 1.0], [2.0 * w, 2.0 * w, 0.0, w], [0.0, 2.0, 0.0, 1.0]], knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0] })
    }

    #[test]
    fn a_spline_with_weights_is_round() {
        let c = quarter();
        for i in 0..=10 {
            let p = c.at(i as f64 / 10.0);
            assert!((p[0].hypot(p[1]) - 2.0).abs() < 1e-12);
        }
        let t = c.nearest([3.0f64.sqrt(), 1.0, 0.0]);
        assert!(distance(c.at(t), [3.0f64.sqrt(), 1.0, 0.0]) < 1e-6);
        let steps = c.between(0.0, 1.0, 0.01);
        assert!(steps.len() > 3 && steps.len() < 20 && steps.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn circles_take_as_many_steps_as_they_need() {
        let c = |r: f64| Curve::Ellipse { at: Axes::HERE, a: r, b: r };
        assert_eq!(c(0.01).between(0.0, TAU, 0.01).len(), 11);
        let n = c(50.0).between(0.0, TAU, 0.01).len() + 1;
        assert!(50.0 * (1.0 - (PI / n as f64).cos()) <= 0.01 + 1e-9);
        assert!((c(3.0).nearest([0.0, -5.0, 1.0]) - 1.5 * PI).abs() < 1e-12);
        let e = Curve::Ellipse { at: Axes::HERE, a: 3.0, b: 1.0 };
        assert!((e.nearest(e.at(1.0)) - 1.0).abs() < 1e-6);
    }
}

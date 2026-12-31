//! The grid the search walks on, and which of its points a piece of copper covers.
//!
//! Points lie on whole nanometres, `pitch` apart, the same on every layer. A point is named by its
//! number on one layer, a place by that number plus `layer * per_layer`.

use electura_core::board::Shape;
use electura_core::geom::point_shape_distance;

pub type P = [f64; 2];

/// What rounding may do to a distance: one nanometre.
pub const TINY: f64 = 1e-6;

const NM: f64 = 1e6;

/// The eight ways to go on, turning by 45 degrees: right, right and down, down, ...
pub const STEPS: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

pub fn dist(a: P, b: P) -> f64 {
    let (dx, dy) = (a[0] - b[0], a[1] - b[1]);
    (dx * dx + dy * dy).sqrt()
}

/// A point on whole nanometres.
pub fn tidy(p: P) -> P {
    [(p[0] * NM).round() / NM + 0.0, (p[1] * NM).round() / NM + 0.0]
}

/// The same point as whole numbers, to compare and to look up.
pub fn key(p: P) -> (i64, i64) {
    ((p[0] * NM).round() as i64, (p[1] * NM).round() as i64)
}

pub struct Space {
    /// Distance between two points, and the first one, in nanometres.
    pitch_nm: i64,
    x0: i64,
    y0: i64,
    pub pitch: f64,
    pub w: usize,
    pub h: usize,
    pub layers: usize,
    /// Points on one layer.
    pub per_layer: usize,
}

impl Space {
    /// A grid over `area`, `pitch` millimetres apart or a little more.
    pub fn new(area: [f64; 4], pitch: f64, layers: usize) -> Space {
        // Rounded up, so that tracks that many points apart are never too close.
        let pitch_nm = ((pitch * NM / 100.0 - 1e-6).ceil() as i64).max(1) * 100;
        let down = |v: f64| (v * NM / pitch_nm as f64).floor() as i64;
        let (cx, cy) = (down(area[0]), down(area[1]));
        let count = |from: i64, to: f64| ((to * NM / pitch_nm as f64).ceil() as i64 - from + 1).max(1) as usize;
        let (w, h) = (count(cx, area[2]), count(cy, area[3]));
        Space { pitch_nm, x0: cx * pitch_nm, y0: cy * pitch_nm, pitch: pitch_nm as f64 / NM, w, h, layers, per_layer: w * h }
    }

    /// Where the point of a place is.
    pub fn at(&self, place: usize) -> P {
        let n = place % self.per_layer;
        self.point(n % self.w, n / self.w)
    }

    pub fn point(&self, x: usize, y: usize) -> P {
        [(self.x0 + x as i64 * self.pitch_nm) as f64 / NM, (self.y0 + y as i64 * self.pitch_nm) as f64 / NM]
    }

    /// The column and row a point is in, as fractions.
    fn cell(&self, p: P) -> (f64, f64) {
        ((p[0] * NM - self.x0 as f64) / self.pitch_nm as f64, (p[1] * NM - self.y0 as f64) / self.pitch_nm as f64)
    }

    /// The point of the grid nearest to `p`, unless that is outside.
    pub fn nearest(&self, p: P) -> Option<usize> {
        let (x, y) = self.cell(p);
        let (x, y) = (x.round(), y.round());
        (x >= 0.0 && y >= 0.0 && x < self.w as f64 && y < self.h as f64).then(|| y as usize * self.w + x as usize)
    }

    /// Call `found` for every point closer to the shape than `reach`.
    pub fn cover(&self, shape: &Shape, reach: f64, mut found: impl FnMut(usize)) {
        let radius = shape.r.max(0.0) + reach - TINY;
        if radius <= 0.0 && shape.pts.len() < 3 || shape.pts.is_empty() {
            return;
        }
        let by = |v: f64, count: usize| v.clamp(0.0, count as f64) as usize;
        let b = shape.bbox();
        let (x1, y1) = self.cell([b[0] - reach, b[1] - reach]);
        let (x2, y2) = self.cell([b[2] + reach, b[3] + reach]);
        let (rows, columns) = (by(y1.ceil(), self.h)..by(y2.floor() + 1.0, self.h), (x1, x2));
        if shape.pts.len() >= 3 {
            for y in rows {
                for x in by(columns.0.ceil(), self.w)..by(columns.1.floor() + 1.0, self.w) {
                    if point_shape_distance(self.point(x, y), shape) < reach - TINY {
                        found(y * self.w + x);
                    }
                }
            }
            return;
        }
        // A line: in each row only the stretch near it.
        let (a, b) = (shape.pts[0], *shape.pts.last().unwrap_or(&shape.pts[0]));
        let d = [b[0] - a[0], b[1] - a[1]];
        let length2 = d[0] * d[0] + d[1] * d[1];
        for y in rows {
            let py = self.point(0, y)[1];
            let (mut t0, mut t1) = (0.0, 1.0);
            if d[1].abs() > 1e-12 {
                let (u, v) = ((py - radius - a[1]) / d[1], (py + radius - a[1]) / d[1]);
                (t0, t1) = (u.min(v).max(0.0), u.max(v).min(1.0));
                if t0 > t1 {
                    continue;
                }
            }
            let (u, v) = (a[0] + d[0] * t0, a[0] + d[0] * t1);
            let from = self.cell([u.min(v) - radius, py]).0;
            let to = self.cell([u.max(v) + radius, py]).0;
            for x in by(from.ceil(), self.w)..by(to.floor() + 1.0, self.w) {
                let p = self.point(x, y);
                let t = if length2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / length2).clamp(0.0, 1.0) } else { 0.0 };
                let (ex, ey) = (p[0] - a[0] - d[0] * t, p[1] - a[1] - d[1] * t);
                if ex * ex + ey * ey < radius * radius {
                    found(y * self.w + x);
                }
            }
        }
    }

    /// The points along a line, each with its nearest point on the line, in order.
    pub fn along(&self, a: P, b: P) -> Vec<(usize, P)> {
        let steps = (dist(a, b) / self.pitch * 2.0).ceil().max(1.0) as usize;
        let mut out: Vec<(usize, P)> = Vec::new();
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            if let Some(n) = self.nearest(p) {
                if out.last().is_none_or(|l| l.0 != n) && !out.iter().rev().take(3).any(|l| l.0 == n) {
                    let on = electura_core::geom::closest_on_segment(self.at(n), a, b);
                    let on = if dist(on, self.at(n)) < 2.0 * TINY { self.at(n) } else { tidy(on) };
                    out.push((n, on));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_finds_exactly_the_points_within_reach() {
        let s = Space::new([-1.0, -2.0, 7.0, 5.0], 0.1125, 1);
        let shapes = [
            Shape::circle(1.0, 1.0, 0.3),
            Shape::capsule([0.0, 0.0], [4.0, 3.0], 0.125),
            Shape::capsule([5.0, -1.5], [5.0, 4.0], 0.1),
            Shape::capsule([6.0, 4.0], [0.0, 4.0], 0.1),
            Shape { pts: vec![[2.0, -1.0], [3.0, -1.0], [3.5, 0.0], [2.2, 0.4]], r: 0.05 },
        ];
        for shape in &shapes {
            let mut found = Vec::new();
            s.cover(shape, 0.325, |n| found.push(n));
            let all: Vec<usize> = (0..s.per_layer).filter(|&n| point_shape_distance(s.at(n), shape) < 0.325 - TINY).collect();
            assert_eq!(found, all, "{shape:?}");
            assert!(!all.is_empty());
        }
    }

    #[test]
    fn points_are_whole_nanometres_and_never_closer_than_asked() {
        let s = Space::new([0.0, 0.0, 1.0, 1.0], 0.45 / 4.0, 2);
        assert_eq!(s.pitch, 0.1125);
        let s = Space::new([0.0, 0.0, 1.0, 1.0], 0.1126, 2);
        let fine = Space::new([0.0, 0.0, 1.0, 1.0], s.pitch / 2.0, 2);
        assert!((0..s.per_layer).all(|n| fine.nearest(s.at(n)).is_some_and(|m| fine.at(m) == s.at(n))));
        assert!(Space::new([0.0, 0.0, 1.0, 1.0], 0.1, 1).pitch >= 0.1);
        assert_eq!(s.nearest(s.at(s.per_layer + 13)), Some(13));
        assert_eq!(s.nearest([-9.0, 0.0]), None);
    }

    #[test]
    fn a_line_between_points_of_the_grid_is_followed_point_by_point() {
        let s = Space::new([0.0, 0.0, 2.0, 2.0], 0.1, 1);
        let line = s.along(s.point(2, 2), s.point(7, 7));
        assert_eq!(line.len(), 6);
        assert!(line.iter().all(|(n, on)| s.at(*n) == *on));
    }
}

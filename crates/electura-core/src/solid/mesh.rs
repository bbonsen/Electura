//! Solids as triangles, to look at.
//!
//! Every corner has the direction the surface faces there. Round walls share theirs between
//! neighbours, so that they look round; everything else is flat.

use super::triangulate::triangulate;
use super::{Loop, Material, Solid};
use crate::clip::{to_mm, to_nm, Piece, Point};

/// How far a chain of lines may stray from a circle.
const ROUND_ERROR: f64 = 0.01;

/// Neighbouring walls that turn by less than this (as a cosine) are one round surface.
const SMOOTH: f64 = 0.88;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub points: Vec<[f32; 3]>,
    /// Where the surface faces, one for each point, 127 being one.
    pub normals: Vec<[i8; 3]>,
    /// What each point belongs to: an index into [`Material::ALL`].
    pub materials: Vec<u8>,
    /// Three points each, counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
}

impl Mesh {
    fn point(&mut self, p: [f64; 3], n: [f64; 3], material: Material) -> u32 {
        self.points.push(p.map(|v| v as f32));
        self.normals.push(n.map(|v| (v * 127.0).round().clamp(-127.0, 127.0) as i8));
        self.materials.push(material as u8);
        self.points.len() as u32 - 1
    }

    /// A flat face over the piece, facing the way `place` says; turned over when `flip` is set.
    fn face(&mut self, piece: &Piece, normal: [f64; 3], flip: bool, material: Material, place: impl Fn([f64; 2]) -> [f64; 3]) {
        let first = self.points.len() as u32;
        for p in piece.rings().flatten() {
            self.point(place(to_mm(*p)), normal, material);
        }
        for t in triangulate(piece) {
            let [a, b, c] = t.map(|i| i + first);
            self.triangles.push(if flip { [a, c, b] } else { [a, b, c] });
        }
    }

    /// The wall under a closed line that has its material on the left. `place` takes a point and tells
    /// where it is at the bottom and at the top, `turn` does the same for directions.
    fn wall(&mut self, ring: &[[f64; 2]], place: impl Fn([f64; 2]) -> [[f64; 3]; 2], turn: impl Fn([f64; 2]) -> [f64; 3], material: impl Fn([f64; 2], [f64; 2]) -> Material) {
        let n = ring.len();
        let out: Vec<[f64; 2]> = (0..n)
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l = dx.hypot(dy).max(1e-12);
                [dy / l, -dx / l]
            })
            .collect();
        // The direction at a corner as the wall `k` sees it, whose neighbour there is `o`.
        let at = |k: usize, o: usize| {
            let (a, b) = (out[k], out[o]);
            if a[0] * b[0] + a[1] * b[1] < SMOOTH {
                return turn(a);
            }
            let (x, y) = (a[0] + b[0], a[1] + b[1]);
            let l = x.hypot(y);
            turn([x / l, y / l])
        };
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            let m = material(a, b);
            let (na, nb) = (at(i, (i + n - 1) % n), at(i, (i + 1) % n));
            let ([a0, a1], [b0, b1]) = (place(a), place(b));
            let p = self.point(a0, na, m);
            self.point(b0, nb, m);
            self.point(b1, nb, m);
            self.point(a1, na, m);
            self.triangles.push([p, p + 1, p + 2]);
            self.triangles.push([p, p + 2, p + 3]);
        }
    }

    /// A piece as a plate from `z[0]` to `z[1]`; its faces only where they are wanted. `wall` says what
    /// the wall between two points is made of.
    pub fn plate(&mut self, piece: &Piece, z: [f64; 2], faces: [bool; 2], material: Material, wall: impl Fn([f64; 2], [f64; 2]) -> Material) {
        for (k, wanted) in faces.into_iter().enumerate() {
            if wanted {
                let up = if k == 1 { 1.0 } else { -1.0 };
                self.face(piece, [0.0, 0.0, up], k == 0, material, |p| [p[0], p[1], z[k]]);
            }
        }
        for ring in piece.rings().filter(|_| z[0] < z[1]) {
            let ring: Vec<[f64; 2]> = ring.iter().map(|p| to_mm(*p)).collect();
            self.wall(&ring, |p| [[p[0], p[1], z[0]], [p[0], p[1], z[1]]], |d| [d[0], d[1], 0.0], &wall);
        }
    }

    pub fn solid(&mut self, s: &Solid) {
        let f = s.frame;
        let piece = Piece { outline: points(&s.profile.outline, true), holes: s.profile.holes.iter().map(|h| points(h, false)).collect() };
        let w = f.w();
        self.face(&piece, w, false, s.material, |p| f.at(p, s.length));
        self.face(&piece, w.map(|v| -v), true, s.material, |p| f.at(p, 0.0));
        for ring in piece.rings() {
            let ring: Vec<[f64; 2]> = ring.iter().map(|p| to_mm(*p)).collect();
            self.wall(&ring, |p| [f.at(p, 0.0), f.at(p, s.length)], |d| f.along(d), |_, _| s.material);
        }
    }

    /// What the triangles enclose, when they are closed.
    pub fn volume(&self) -> f64 {
        let at = |i: u32| self.points[i as usize].map(f64::from);
        self.triangles
            .iter()
            .map(|t| {
                let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
                let n = super::cross(b, c);
                (a[0] * n[0] + a[1] * n[1] + a[2] * n[2]) / 6.0
            })
            .sum()
    }
}

/// A loop as a chain of points: outlines counter-clockwise, holes clockwise.
pub(crate) fn points(l: &Loop, outline: bool) -> Vec<Point> {
    let arc = |c: [f64; 2], r: f64, from: f64, sweep: f64| {
        let step = 2.0 * (1.0 - (ROUND_ERROR / r.max(1e-6)).min(0.3)).acos();
        // Whole quarters, so that a circle is as wide as it says.
        let n = 4 * ((sweep.abs() / step / 4.0).ceil() as usize).max(2);
        (0..=n).map(move |i| {
            let (s, co) = (from + sweep * i as f64 / n as f64).sin_cos();
            to_nm([c[0] + r * co, c[1] + r * s])
        })
    };
    let mut pts: Vec<Point> = match l {
        Loop::Points(p) => return p.iter().map(|p| to_nm(*p)).collect(),
        Loop::Path(p) => return crate::shape::points_of(p).iter().map(|p| to_nm(*p)).collect(),
        Loop::Circle { at, r } => arc(*at, *r, 0.0, std::f64::consts::TAU).collect(),
        Loop::Slot { a, b, r } => {
            let along = (b[1] - a[1]).atan2(b[0] - a[0]);
            let half = std::f64::consts::PI;
            arc(*b, *r, along - half / 2.0, half).chain(arc(*a, *r, along + half / 2.0, half)).collect()
        }
    };
    pts.dedup();
    while pts.len() > 1 && pts[0] == pts[pts.len() - 1] {
        pts.pop();
    }
    if !outline {
        pts.reverse();
    }
    pts
}

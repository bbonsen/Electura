//! Where a track can begin: from a piece of copper to a point of the grid. Pads hardly ever lie on the
//! grid, and between the pins of a fine part there is just room for a track that leaves straight.

use crate::ground::{code, Ground, What};
use crate::space::{dist, tidy, P, TINY};
use crate::wires::{Kind, Part, Wires};
use electura_core::board::Shape;
use electura_core::geom::point_shape_distance;

#[derive(Clone, Debug, PartialEq)]
pub struct Access {
    /// Place on the grid, with the layer.
    pub place: usize,
    /// From the copper to that place; empty where it lies on the copper anyway.
    pub stub: Vec<P>,
    /// Half the width of the stub: less than the track's where the pads are close together.
    pub half: f64,
}

/// Rows and columns of a large pad that are left out between two that are used.
const COARSE: usize = 4;

fn open(g: &Ground, net: usize, place: usize) -> bool {
    let c = g.tracks[g.nets[net].profile][place];
    c == 0 || c == code(Some(net))
}

fn stub_fits(g: &Ground, net: usize, layer: usize, stub: &[P], half: f64) -> bool {
    stub.windows(2).all(|s| g.fits(net, &Shape::capsule(s[0], s[1], half), Some(layer)))
}

/// All ways to and from a pad.
pub fn of_pad(g: &Ground, net: usize, pad: usize) -> Vec<Access> {
    let p = &g.pads[pad];
    let half = g.nets[net].half(g);
    let mut out = Vec::new();
    for layer in p.first..=p.last.min(g.space.layers - 1) {
        let from = layer * g.space.per_layer;
        let mut inside: Vec<usize> = Vec::new();
        for s in &p.shapes {
            if s.pts.len() >= 3 {
                g.space.cover(s, 2.0 * TINY, |n| inside.push(n));
            } else {
                g.space.cover(s, 0.0, |n| inside.push(n));
            }
        }
        inside.sort_unstable();
        inside.dedup();
        if inside.len() > 150 {
            let rim = |n: usize| p.shapes.iter().map(|s| rim_distance(g.space.at(n), s)).fold(f64::INFINITY, f64::min) < 1.5 * g.space.pitch;
            inside.retain(|&n| (n % g.space.w).is_multiple_of(COARSE) && (n / g.space.w).is_multiple_of(COARSE) || rim(n));
        }
        let before = out.len();
        for n in inside.into_iter().filter(|&n| open(g, net, from + n)) {
            let stub = if p.free_form { Vec::new() } else { elbow(p.at, g.space.at(n), |q| p.shapes.iter().any(|s| point_shape_distance(q, s) <= TINY)) };
            if stub_fits(g, net, layer, &stub, half) {
                out.push(Access { place: from + n, stub, half });
            }
        }
        if out.len() - before < 12 && !p.free_form {
            exits(g, net, pad, layer, &mut out);
        }
    }
    out
}

/// How far a point inside a shape is from its outline.
fn rim_distance(p: P, s: &Shape) -> f64 {
    if s.pts.len() < 3 {
        return -point_shape_distance(p, s);
    }
    let n = s.pts.len();
    (0..n).map(|i| electura_core::geom::point_segment_distance(p, s.pts[i], s.pts[(i + 1) % n])).fold(f64::INFINITY, f64::min) + s.r
}

/// Straight out of the four sides of a pad, and over to the grid at 45 degrees behind it.
fn exits(g: &Ground, net: usize, pad: usize, layer: usize, out: &mut Vec<Access>) {
    let p = &g.pads[pad];
    let full = g.nets[net].half(g);
    // As wide as the pad where the full width does not pass, or else as narrow as it may be.
    let mut widths = vec![(full, 1.0), ((p.size[0].min(p.size[1]) / 2.0).min(full).max(g.min_half), 2.2), (g.min_half.min(full), 2.2)];
    widths.dedup_by(|a, b| a.0 > b.0 - TINY);
    let pitch = g.space.pitch;
    let from = layer * g.space.per_layer;
    let turned = [-p.axis[1], p.axis[0]];
    for (u, reach) in [(p.axis, p.size[0] / 2.0), ([-p.axis[0], -p.axis[1]], p.size[0] / 2.0), (turned, p.size[1] / 2.0), ([-turned[0], -turned[1]], p.size[1] / 2.0)] {
        let v = [-u[1], u[0]];
        for &(half, further) in &widths {
            // Points of the grid beside the line out of the pad, the nearest first.
            let far = reach + further;
            let mut near: Vec<(f64, f64, usize)> = Vec::new();
            g.space.cover(&Shape::capsule(p.at, [p.at[0] + u[0] * far, p.at[1] + u[1] * far], 0.0), 0.75 * pitch, |n| {
                let q = g.space.at(n);
                let d = [q[0] - p.at[0], q[1] - p.at[1]];
                let (along, beside) = (d[0] * u[0] + d[1] * u[1], d[0] * v[0] + d[1] * v[1]);
                if along - beside.abs() >= 0.0 && along >= 0.5 * reach {
                    near.push((along + beside.abs(), beside, n));
                }
            });
            near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
            let mut found = 0;
            for (sum, beside, n) in near {
                let place = from + n;
                if !open(g, net, place) || out.iter().any(|a| a.place == place) {
                    continue;
                }
                let turn = sum - 2.0 * beside.abs();
                let mut stub = vec![p.at, tidy([p.at[0] + u[0] * turn, p.at[1] + u[1] * turn]), g.space.at(n)];
                if beside.abs() < 1e-4 {
                    stub.remove(1);
                }
                stub.dedup_by(|a, b| dist(*a, *b) < 1e-4);
                if stub_fits(g, net, layer, &stub, half) {
                    out.push(Access { place, stub, half });
                    found += 1;
                    if found == 4 {
                        break;
                    }
                }
            }
            if found > 0 {
                break;
            }
        }
    }
}

/// From `a` to `b` over a corner of 45 degrees that is inside, or straight.
fn elbow(a: P, b: P, inside: impl Fn(P) -> bool) -> Vec<P> {
    let d = [b[0] - a[0], b[1] - a[1]];
    if dist(a, b) < 1e-4 {
        return Vec::new();
    }
    let m = d[0].abs().min(d[1].abs());
    if m < 1e-4 || (d[0].abs() - d[1].abs()).abs() < 1e-4 {
        return vec![a, b];
    }
    // Straight first, so that the turn is near the end.
    let corner = tidy([b[0] - m * d[0].signum(), b[1] - m * d[1].signum()]);
    if inside(corner) { vec![a, corner, b] } else { vec![a, b] }
}

/// All ways to and from any part of a net's copper but poured copper.
pub fn of_part(g: &Ground, wires: &Wires, net: usize, part: Part, pads: &mut dyn FnMut(usize) -> Vec<Access>) -> Vec<Access> {
    let half = g.nets[net].half(g);
    let mut out = Vec::new();
    let mut line = |a: P, b: P, layer: usize| {
        for (n, on) in g.space.along(a, b) {
            let place = layer * g.space.per_layer + n;
            if open(g, net, place) {
                let q = g.space.at(n);
                let stub = if q == on { Vec::new() } else { vec![on, q] };
                if stub_fits(g, net, layer, &stub, half) {
                    out.push(Access { place, stub, half });
                }
            }
        }
    };
    match part {
        Part::Pad(p) => return pads(p),
        Part::Piece(_) => {}
        Part::Wire(id) => match wires.get(id).kind {
            Kind::Line { layer, a, b } => line(a, b, layer),
            Kind::Via { p, .. } => (0..g.space.layers).for_each(|l| line(p, p, l)),
        },
        Part::Fixed(f) => {
            let f = &g.fixed[f];
            if let (What::Track(_) | What::Via(_), Some(&a), Some(&b)) = (&f.what, f.shape.pts.first(), f.shape.pts.last()) {
                (f.first..=f.last.min(g.space.layers - 1)).for_each(|l| line(a, b, l));
            }
        }
    }
    out
}

impl crate::ground::Net {
    /// Half the width of its tracks.
    pub fn half(&self, g: &Ground) -> f64 {
        g.profiles[self.profile].half
    }
}

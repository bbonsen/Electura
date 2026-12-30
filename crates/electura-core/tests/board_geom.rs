//! Tests of the board geometry: distances between copper outlines checked against closed-form
//! answers and against brute force on random shapes, containment in outlines, the neighbour grid.

use electura_core::board::Shape;
use electura_core::geom::*;

type P = [f64; 2];

/// A small deterministic random number generator (no dependency, same numbers everywhere).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }
    fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n - 1)
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn rect(x1: f64, y1: f64, x2: f64, y2: f64, r: f64) -> Shape {
    Shape { pts: vec![[x1, y1], [x2, y1], [x2, y2], [x1, y2]], r }
}

fn reversed(s: &Shape) -> Shape {
    Shape { pts: s.pts.iter().rev().copied().collect(), r: s.r }
}

// ---------------------------------------------------------------------------------------------
// Closed-form cases

#[test]
fn segments() {
    // Crossing, with the crossing point.
    let (d, p, q) = segment_closest([0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]);
    assert!(close(d, 0.0) && close(p[0], 1.0) && close(p[1], 1.0) && p == q);
    // Parallel.
    assert!(close(segment_distance([0.0, 0.0], [4.0, 0.0], [1.0, 3.0], [9.0, 3.0]), 3.0));
    // Collinear, apart and overlapping.
    assert!(close(segment_distance([0.0, 0.0], [1.0, 0.0], [3.0, 0.0], [5.0, 0.0]), 2.0));
    assert!(close(segment_distance([0.0, 0.0], [4.0, 0.0], [3.0, 0.0], [5.0, 0.0]), 0.0));
    // End to middle (a T that does not quite touch) and touching.
    assert!(close(segment_distance([0.0, 0.0], [4.0, 0.0], [2.0, 0.5], [2.0, 3.0]), 0.5));
    assert!(close(segment_distance([0.0, 0.0], [4.0, 0.0], [2.0, 0.0], [2.0, 3.0]), 0.0));
    // End to end, diagonally.
    assert!(close(segment_distance([0.0, 0.0], [1.0, 0.0], [4.0, 4.0], [4.0, 9.0]), 5.0));
    // Zero-length segments are points.
    assert!(close(segment_distance([0.0, 0.0], [0.0, 0.0], [3.0, 4.0], [3.0, 4.0]), 5.0));
    assert!(close(segment_distance([1.0, 1.0], [1.0, 1.0], [0.0, 0.0], [4.0, 0.0]), 1.0));
    assert!(close(point_segment_distance([5.0, 1.0], [0.0, 0.0], [4.0, 0.0]), 2f64.sqrt()));
    assert_eq!(closest_on_segment([2.0, 7.0], [0.0, 0.0], [4.0, 0.0]), [2.0, 0.0]);
}

#[test]
fn clearance_of_simple_shapes() {
    let c = |x, y, r| Shape::circle(x, y, r);
    // Circles: apart, touching, overlapping, one inside the other.
    assert!(close(clearance(&c(0.0, 0.0, 1.0), &c(5.0, 0.0, 1.5)), 2.5));
    assert!(close(clearance(&c(0.0, 0.0, 1.0), &c(2.5, 0.0, 1.5)), 0.0));
    assert!(close(clearance(&c(0.0, 0.0, 1.0), &c(2.0, 0.0, 1.5)), -0.5));
    assert!(clearance(&c(0.0, 0.0, 3.0), &c(0.5, 0.0, 0.2)) < -0.2);
    // A track next to a via.
    let track = Shape::capsule([0.0, 0.0], [10.0, 0.0], 0.125);
    assert!(close(clearance(&track, &c(5.0, 0.6, 0.3)), 0.6 - 0.125 - 0.3));
    assert!(close(clearance(&track, &c(11.0, 0.0, 0.3)), 1.0 - 0.125 - 0.3));
    // Two tracks: parallel, crossing, end to side.
    assert!(close(clearance(&track, &Shape::capsule([2.0, 0.5], [8.0, 0.5], 0.125)), 0.25));
    assert!(clearance(&track, &Shape::capsule([5.0, -3.0], [5.0, 3.0], 0.125)) < -0.25 + 1e-9);
    assert!(close(clearance(&track, &Shape::capsule([5.0, 0.45], [5.0, 3.0], 0.125)), 0.2));
    // Rectangles: side by side, corner to corner, overlapping, nested.
    let a = rect(0.0, 0.0, 2.0, 1.0, 0.0);
    assert!(close(clearance(&a, &rect(2.3, 0.2, 4.0, 0.8, 0.0)), 0.3));
    assert!(close(clearance(&a, &rect(5.0, 5.0, 6.0, 6.0, 0.0)), 5.0));
    assert!(close(clearance(&a, &rect(2.0, 0.0, 3.0, 1.0, 0.0)), 0.0), "sharing an edge is touching");
    assert!(close(clearance(&a, &rect(1.6, 0.2, 4.0, 0.8, 0.0)), -0.4), "overlap is the depth");
    assert!(close(clearance(&rect(0.0, 0.0, 10.0, 10.0, 0.0), &rect(1.0, 4.0, 2.0, 5.0, 0.0)), -2.0), "nested: the way out");
    // Rounded rectangle next to a circle: corner to circle.
    let rr = rect(0.0, 0.0, 2.0, 1.0, 0.25);
    assert!(close(clearance(&rr, &c(5.0, 5.0, 1.0)), 5.0 - 0.25 - 1.0));
    // A point inside a polygon, a polygon inside a rounded polygon.
    assert!(close(clearance(&a, &c(0.5, 0.5, 0.0)), -0.5));
    assert!(clearance(&rect(0.0, 0.0, 10.0, 10.0, 0.5), &rect(4.0, 4.0, 5.0, 5.0, 0.1)) < 0.0);
}

#[test]
fn clearance_does_not_depend_on_order_or_winding() {
    let mut rng = Lcg(7);
    for _ in 0..300 {
        let (a, b) = (random_shape(&mut rng), random_shape(&mut rng));
        let d = clearance(&a, &b);
        assert!((d - clearance(&b, &a)).abs() < 1e-9, "{a:?} {b:?}");
        assert!((d - clearance(&reversed(&a), &b)).abs() < 1e-9, "{a:?} {b:?}");
        assert!((d - clearance(&a, &reversed(&b))).abs() < 1e-9, "{a:?} {b:?}");
    }
}

#[test]
fn rotated_pad_against_track() {
    // A 2 x 1 pad turned 45 degrees: its corner points at the track.
    let (s, c) = 45f64.to_radians().sin_cos();
    let at = |x: f64, y: f64| [x * c - y * s, x * s + y * c];
    let pad = Shape { pts: vec![at(-1.0, -0.5), at(1.0, -0.5), at(1.0, 0.5), at(-1.0, 0.5)], r: 0.0 };
    let lowest = at(1.0, 0.5)[1];
    let track = Shape::capsule([-5.0, 2.0], [5.0, 2.0], 0.1);
    assert!(close(clearance(&pad, &track), 2.0 - lowest - 0.1));
    let (p, q) = closest_points(&pad, &track);
    assert!(close(p[1], lowest) && close(q[1], 1.9) && close(p[0], q[0]));
}

#[test]
fn closest_points_span_the_gap() {
    let mut rng = Lcg(99);
    let mut apart = 0;
    for _ in 0..400 {
        let (a, b) = (random_shape(&mut rng), random_shape(&mut rng));
        let d = clearance(&a, &b);
        let (p, q) = closest_points(&a, &b);
        if d > 1e-6 {
            apart += 1;
            let len = (p[0] - q[0]).hypot(p[1] - q[1]);
            assert!((len - d).abs() < 1e-9, "{a:?} {b:?}: {len} vs {d}");
            // Each point lies on its own outline: at distance 0 from its shape.
            assert!(clearance(&a, &Shape::circle(p[0], p[1], 0.0)).abs() < 1e-9);
            assert!(clearance(&b, &Shape::circle(q[0], q[1], 0.0)).abs() < 1e-9);
        } else {
            // Overlapping: the marker lands in or on both shapes.
            let mid = Shape::circle((p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, 0.0);
            assert!(clearance(&a, &mid) <= 1e-9 && clearance(&b, &mid) <= 1e-9, "{a:?} {b:?}");
        }
    }
    assert!(apart > 50, "the sample should hold shapes that are apart: {apart}");
}

// ---------------------------------------------------------------------------------------------
// Brute force

/// A random circle, capsule or convex polygon (rounded or sharp, either winding) near the origin.
fn random_shape(rng: &mut Lcg) -> Shape {
    let (cx, cy) = (rng.range(-1.8, 1.8), rng.range(-1.8, 1.8));
    let r = if rng.next() < 0.3 { 0.0 } else { rng.range(0.05, 0.8) };
    let n = [1, 2, 3, 4, 4, 5, 6][rng.below(7)];
    if n == 1 {
        return Shape::circle(cx, cy, r.max(0.05));
    }
    // Points on an ellipse in order of angle are the corners of a convex polygon.
    let (rx, ry, turn) = (rng.range(0.3, 2.5), rng.range(0.3, 2.5), rng.range(0.0, std::f64::consts::TAU));
    let mut angles: Vec<f64> = (0..n).map(|_| rng.range(0.0, std::f64::consts::TAU)).collect();
    angles.sort_by(f64::total_cmp);
    if rng.next() < 0.5 {
        angles.reverse();
    }
    let pts = angles
        .iter()
        .map(|a| {
            let (x, y) = (rx * a.cos(), ry * a.sin());
            [cx + x * turn.cos() - y * turn.sin(), cy + x * turn.sin() + y * turn.cos()]
        })
        .collect();
    Shape { pts, r }
}

/// Points along the boundary of the core figure (point, segment or polygon), `step` apart.
fn boundary_samples(pts: &[P], step: f64) -> Vec<P> {
    if pts.len() == 1 {
        return vec![pts[0]];
    }
    let edges = if pts.len() == 2 { 1 } else { pts.len() };
    let mut out = Vec::new();
    for i in 0..edges {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let n = ((a[0] - b[0]).hypot(a[1] - b[1]) / step).ceil().max(1.0) as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}

/// How deep `p` lies inside the convex polygon (distance to the nearest edge line), or `None`
/// when it is outside. Written with half-planes, independently of the code under test.
fn depth_inside(p: P, poly: &[P]) -> Option<f64> {
    if poly.len() < 3 {
        return None;
    }
    let mut area = 0.0;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        area += a[0] * b[1] - b[0] * a[1];
    }
    let sign = if area >= 0.0 { 1.0 } else { -1.0 };
    let mut depth = f64::INFINITY;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        if len == 0.0 {
            continue;
        }
        let side = sign * ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / len;
        if side < 0.0 {
            return None;
        }
        depth = depth.min(side);
    }
    Some(depth)
}

/// The smallest translation that separates two convex figures, by trying directions all round.
fn brute_penetration(a: &[P], b: &[P], directions: usize) -> f64 {
    let mut best = f64::INFINITY;
    for k in 0..directions {
        let t = std::f64::consts::TAU * k as f64 / directions as f64;
        let n = [t.cos(), t.sin()];
        let a_hi = a.iter().map(|p| p[0] * n[0] + p[1] * n[1]).fold(f64::NEG_INFINITY, f64::max);
        let b_lo = b.iter().map(|p| p[0] * n[0] + p[1] * n[1]).fold(f64::INFINITY, f64::min);
        best = best.min(a_hi - b_lo);
    }
    best
}

#[test]
fn clearance_matches_brute_force_on_random_shapes() {
    let mut rng = Lcg(20261223);
    let step = 0.02;
    let (mut apart, mut overlapping, mut nested) = (0, 0, 0);
    for case in 0..1500 {
        let (a, b) = (random_shape(&mut rng), random_shape(&mut rng));
        let got = clearance(&a, &b);
        assert_eq!(got <= 0.0, clearance(&b, &a) <= 0.0);
        let (sa, sb) = (boundary_samples(&a.pts, step), boundary_samples(&b.pts, step));
        let mut sampled = f64::INFINITY;
        for p in &sa {
            for q in &sb {
                sampled = sampled.min((p[0] - q[0]).hypot(p[1] - q[1]));
            }
        }
        // The deepest sampled point of one figure inside the other, if any.
        let deepest = sa
            .iter()
            .filter_map(|p| depth_inside(*p, &b.pts))
            .chain(sb.iter().filter_map(|q| depth_inside(*q, &a.pts)))
            .fold(f64::NEG_INFINITY, f64::max);
        let radii = a.r + b.r;
        let context = format!("case {case}: {a:?} {b:?}: clearance {got}, sampled {sampled}, deepest {deepest}");

        // Sampled points are points of the figures, so the sampled distance can only be too long.
        assert!(got <= sampled - radii + 1e-9, "{context}");
        if deepest > f64::NEG_INFINITY {
            // The figures overlap: at least as deep as the deepest point found, plus the radii.
            overlapping += 1;
            assert!(got <= -(deepest + radii) + 1e-9, "{context}");
            if deepest > 1e-6 || radii > 0.0 {
                assert!(got < 0.0, "{context}");
            }
            if sampled > 2.0 * step {
                nested += 1;
            }
            // The exact depth, by trying every direction.
            let directions = 3600;
            let brute = brute_penetration(&a.pts, &b.pts, directions);
            let reach = 12.0 * std::f64::consts::TAU / directions as f64;
            let depth = -got - radii;
            assert!(depth <= brute + 1e-9 && depth >= brute - reach, "{context}, brute depth {brute}");
        } else if sampled > 2.0 * step {
            // Clearly apart: the sampled distance is at most one step too long.
            apart += 1;
            assert!(got >= sampled - radii - step, "{context}");
        }
    }
    assert!(apart > 300 && overlapping > 300 && nested > 20, "the sample should cover all cases: {apart} apart, {overlapping} overlapping, {nested} nested");
}

#[test]
fn crossing_tracks_overlap_even_without_width() {
    // Two centre lines that cross have no corner inside the other; they still overlap.
    let a = Shape::capsule([0.0, 0.0], [4.0, 0.0], 0.0);
    let b = Shape::capsule([1.0, -1.0], [1.0, 3.0], 0.0);
    assert!(clearance(&a, &b) < -0.5, "{}", clearance(&a, &b));
    let brute = brute_penetration(&a.pts, &b.pts, 3600);
    assert!((-clearance(&a, &b) - brute).abs() < 1e-6);
}

// ---------------------------------------------------------------------------------------------
// Polygons

const L_SHAPE: [P; 6] = [[0.0, 0.0], [10.0, 0.0], [10.0, 4.0], [4.0, 4.0], [4.0, 10.0], [0.0, 10.0]];

#[test]
fn point_in_polygon_handles_concave_outlines_and_both_windings() {
    let rev: Vec<P> = L_SHAPE.iter().rev().copied().collect();
    for poly in [&L_SHAPE[..], &rev[..]] {
        assert!(point_in_polygon([1.0, 1.0], poly));
        assert!(point_in_polygon([9.0, 3.0], poly));
        assert!(point_in_polygon([2.0, 9.0], poly));
        assert!(!point_in_polygon([6.0, 6.0], poly), "in the notch");
        assert!(!point_in_polygon([-1.0, 5.0], poly));
        assert!(!point_in_polygon([5.0, 11.0], poly));
        assert!(!point_in_polygon([11.0, 2.0], poly));
    }
    assert!(!point_in_polygon([0.5, 0.5], &[[0.0, 0.0], [1.0, 1.0]]), "two points enclose nothing");
    assert!(!point_in_polygon([0.0, 0.0], &[]));
}

#[test]
fn point_in_polygon_matches_winding_count_on_random_polygons() {
    // A star-shaped polygon (random radius per angle) is simple but far from convex.
    let mut rng = Lcg(5);
    for _ in 0..50 {
        let n = 5 + rng.below(12);
        let radii: Vec<f64> = (0..n).map(|_| rng.range(0.5, 3.0)).collect();
        let poly: Vec<P> = (0..n)
            .map(|i| {
                let t = std::f64::consts::TAU * i as f64 / n as f64;
                [radii[i] * t.cos(), radii[i] * t.sin()]
            })
            .collect();
        for _ in 0..200 {
            let p = [rng.range(-3.5, 3.5), rng.range(-3.5, 3.5)];
            // Sum of the angles the edges are seen under: a full turn inside, nothing outside.
            let mut turn = 0.0;
            for i in 0..n {
                let (a, b) = (poly[i], poly[(i + 1) % n]);
                let (u, v) = ([a[0] - p[0], a[1] - p[1]], [b[0] - p[0], b[1] - p[1]]);
                turn += (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
            }
            assert_eq!(point_in_polygon(p, &poly), turn.abs() > 3.0, "{p:?} in {poly:?}");
        }
    }
}

#[test]
fn margin_inside_an_outline() {
    let board: [P; 4] = [[0.0, 0.0], [50.0, 0.0], [50.0, 30.0], [0.0, 30.0]];
    // Well inside: distance to the nearest edge, minus the radius.
    assert!(close(margin_inside(&Shape::circle(10.0, 12.0, 0.5), &board), 9.5));
    assert!(close(margin_inside(&Shape::capsule([5.0, 2.0], [45.0, 2.0], 0.25), &board), 1.75));
    assert!(close(margin_inside(&rect(1.0, 1.0, 3.0, 2.0, 0.0), &board), 1.0));
    // Touching the edge from inside, crossing it, and outside.
    assert!(close(margin_inside(&Shape::circle(0.5, 10.0, 0.5), &board), 0.0));
    assert!(close(margin_inside(&Shape::circle(0.2, 10.0, 0.5), &board), -0.3));
    assert!(close(margin_inside(&Shape::circle(-2.0, 10.0, 0.5), &board), -2.5));
    assert!(close(margin_inside(&Shape::capsule([40.0, 10.0], [53.0, 10.0], 0.25), &board), -3.25));
    assert!(close(margin_inside(&rect(49.0, 29.0, 51.0, 32.0, 0.0), &board), -(1f64.hypot(2.0))));
    // Both windings give the same answer.
    let rev: Vec<P> = board.iter().rev().copied().collect();
    assert!(close(margin_inside(&Shape::circle(10.0, 12.0, 0.5), &rev), 9.5));
    // A notch: a track with both ends inside that cuts through it is not inside.
    assert!(close(margin_inside(&Shape::capsule([8.0, 2.0], [2.0, 3.0], 0.1), &L_SHAPE), 8.0 / 37f64.sqrt() - 0.1), "past the inner corner");
    assert!(margin_inside(&Shape::capsule([9.0, 3.0], [3.0, 9.0], 0.1), &L_SHAPE) <= 0.0);
    assert!(close(margin_inside(&Shape::circle(5.0, 5.0, 0.2), &L_SHAPE), -1.2), "in the notch is outside");
    assert!(close(margin_inside(&Shape::circle(3.0, 3.0, 0.2), &L_SHAPE), 2f64.sqrt() - 0.2), "the inner corner is nearest");
    // No outline, no inside.
    assert!(margin_inside(&Shape::circle(1.0, 1.0, 0.1), &[]) < 0.0);
    assert!(margin_inside(&Shape::circle(1.0, 1.0, 0.1), &[[0.0, 0.0], [5.0, 5.0]]) < 0.0);
}

#[test]
fn margin_inside_matches_sampling() {
    // Against a dense sample of the shape's outline: the margin is the smallest distance from an
    // outline point to the board edge when all of them are inside.
    let board: [P; 5] = [[-3.5, -3.5], [4.0, -3.0], [3.5, 3.5], [0.0, 4.5], [-4.0, 3.0]];
    let to_edge = |p: P| (0..board.len()).map(|i| point_segment_distance(p, board[i], board[(i + 1) % board.len()])).fold(f64::INFINITY, f64::min);
    let mut rng = Lcg(31);
    let (mut inside, mut outside) = (0, 0);
    for _ in 0..400 {
        let shape = random_shape(&mut rng);
        let got = margin_inside(&shape, &board);
        // Outline points: the core boundary pushed out by the radius in every direction.
        let core = boundary_samples(&shape.pts, 0.02);
        let mut all_in = true;
        let mut least = f64::INFINITY;
        for p in &core {
            for k in 0..24 {
                let t = std::f64::consts::TAU * k as f64 / 24.0;
                let q = [p[0] + shape.r * t.cos(), p[1] + shape.r * t.sin()];
                if depth_inside(q, &board).is_none() {
                    all_in = false;
                }
                least = least.min(to_edge(q));
            }
        }
        if all_in && least > 0.05 {
            inside += 1;
            assert!(got > 0.0 && got <= least + 1e-9 && got >= least - 0.05, "{shape:?}: {got} vs {least}");
        } else if !all_in {
            outside += 1;
            assert!(got <= 1e-9, "{shape:?}: {got}");
        }
    }
    assert!(inside > 100 && outside > 20, "{inside} inside, {outside} outside");
}

#[test]
fn overlap_with_a_polygon() {
    assert!(overlaps_polygon(&Shape::circle(1.0, 1.0, 0.1), &L_SHAPE), "inside");
    assert!(overlaps_polygon(&Shape::circle(-0.3, 5.0, 0.5), &L_SHAPE), "reaching in over the edge");
    assert!(!overlaps_polygon(&Shape::circle(-0.8, 5.0, 0.5), &L_SHAPE), "outside");
    assert!(!overlaps_polygon(&Shape::circle(7.0, 7.0, 0.5), &L_SHAPE), "in the notch");
    assert!(overlaps_polygon(&Shape::capsule([-5.0, 2.0], [15.0, 2.0], 0.1), &L_SHAPE), "passing through");
    assert!(overlaps_polygon(&rect(-5.0, -5.0, 20.0, 20.0, 0.0), &L_SHAPE), "containing it");
    assert!(!overlaps_polygon(&Shape::circle(1.0, 1.0, 0.1), &[[0.0, 0.0], [5.0, 5.0]]));
}

#[test]
fn boxes_and_centres() {
    assert_eq!(points_box(&[[1.0, 5.0], [-2.0, 3.0], [4.0, 4.0]]), [-2.0, 3.0, 4.0, 5.0]);
    assert!(close(box_gap(&[0.0, 0.0, 1.0, 1.0], &[4.0, 5.0, 6.0, 7.0]), 5.0));
    assert!(close(box_gap(&[0.0, 0.0, 1.0, 1.0], &[0.5, 3.0, 6.0, 7.0]), 2.0));
    assert!(close(box_gap(&[0.0, 0.0, 1.0, 1.0], &[0.5, 0.5, 6.0, 7.0]), 0.0));
    assert_eq!(centroid(&[[0.0, 0.0], [2.0, 0.0], [2.0, 4.0], [0.0, 4.0]]), [1.0, 2.0]);
}

// ---------------------------------------------------------------------------------------------
// Neighbour grid

fn random_boxes(rng: &mut Lcg, n: usize) -> Vec<[f64; 4]> {
    (0..n)
        .map(|i| {
            let (x, y) = (rng.range(0.0, 100.0), rng.range(0.0, 60.0));
            // Mostly small boxes, now and then a long one (a track across the board).
            let (w, h) = match i % 17 {
                0 => (rng.range(20.0, 90.0), rng.range(0.1, 0.5)),
                1 => (rng.range(0.1, 0.5), rng.range(10.0, 50.0)),
                _ => (rng.range(0.1, 3.0), rng.range(0.1, 3.0)),
            };
            [x, y, x + w, y + h]
        })
        .collect()
}

fn touching(a: &[f64; 4], b: &[f64; 4], pad: f64) -> bool {
    a[0] - pad <= b[2] + pad && b[0] - pad <= a[2] + pad && a[1] - pad <= b[3] + pad && b[1] - pad <= a[3] + pad
}

#[test]
fn grid_pairs_match_comparing_everything() {
    let mut rng = Lcg(11);
    for (n, pad) in [(0, 0.0), (1, 0.0), (2, 0.5), (60, 0.0), (700, 0.1), (700, 1.5)] {
        let boxes = random_boxes(&mut rng, n);
        let mut expected = Vec::new();
        for i in 0..n {
            for j in i + 1..n {
                if touching(&boxes[i], &boxes[j], pad) {
                    expected.push((i, j));
                }
            }
        }
        assert_eq!(Grid::new(&boxes, pad).pairs(), expected, "{n} boxes, pad {pad}");
    }
}

#[test]
fn grid_query_matches_comparing_everything() {
    let mut rng = Lcg(12);
    let boxes = random_boxes(&mut rng, 500);
    for pad in [0.0, 0.4] {
        let grid = Grid::new(&boxes, pad);
        for area in random_boxes(&mut rng, 200).into_iter().chain([[-50.0, -50.0, 500.0, 500.0], [200.0, 200.0, 300.0, 300.0]]) {
            let mut got = Vec::new();
            grid.query(area, |i| got.push(i));
            got.sort_unstable();
            let expected: Vec<usize> = (0..boxes.len())
                .filter(|&i| {
                    let b = &boxes[i];
                    b[0] - pad <= area[2] && area[0] <= b[2] + pad && b[1] - pad <= area[3] && area[1] <= b[3] + pad
                })
                .collect();
            assert_eq!(got, expected, "area {area:?}, pad {pad}");
        }
    }
}

#[test]
fn grid_copes_with_odd_input() {
    // Identical boxes, a box without size, and boxes that are not numbers.
    let boxes = vec![
        [1.0, 1.0, 2.0, 2.0],
        [1.0, 1.0, 2.0, 2.0],
        [1.5, 1.5, 1.5, 1.5],
        [f64::NAN, 0.0, 1.0, 1.0],
        [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY],
        [50.0, 50.0, 51.0, 51.0],
    ];
    let grid = Grid::new(&boxes, 0.0);
    assert_eq!(grid.pairs(), [(0, 1), (0, 2), (1, 2)]);
    let mut got = Vec::new();
    grid.query([0.0, 0.0, 100.0, 100.0], |i| got.push(i));
    got.sort_unstable();
    assert_eq!(got, [0, 1, 2, 5]);
    // All boxes at one point: a grid of one cell.
    let same = vec![[3.0, 3.0, 3.0, 3.0]; 4];
    assert_eq!(Grid::new(&same, 0.0).pairs().len(), 6);
    assert!(Grid::new(&[], 1.0).pairs().is_empty());
}

/// Area of a polygon by the shoelace rule.
fn area(p: &[[f64; 2]]) -> f64 {
    signed_area2(p).abs() / 2.0
}

#[test]
fn polygons_are_cut_into_convex_pieces() {
    let ell = vec![[0.0, 0.0], [3.0, 0.0], [3.0, 1.0], [1.0, 1.0], [1.0, 4.0], [0.0, 4.0]];
    let comb = vec![[0.0, 0.0], [7.0, 0.0], [7.0, 3.0], [6.0, 3.0], [6.0, 1.0], [4.0, 1.0], [4.0, 3.0], [3.0, 3.0], [3.0, 1.0], [1.0, 1.0], [1.0, 3.0], [0.0, 3.0]];
    let star: Vec<[f64; 2]> = (0..10)
        .map(|i| (if i % 2 == 0 { 2.0 } else { 0.8 }, i as f64 * std::f64::consts::PI / 5.0))
        .map(|(r, a): (f64, f64)| [r * a.cos(), r * a.sin()])
        .collect();
    // Points in the middle of an edge and a repeated first point do no harm.
    let extra = vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [2.0, 2.0], [1.0, 1.0], [0.0, 2.0], [0.0, 1.0], [0.0, 0.0]];
    for (poly, most) in [(ell, 2), (comb, 5), (star, 8), (extra, 4)] {
        for mirrored in [false, true] {
            let poly: Vec<[f64; 2]> = if mirrored { poly.iter().map(|p| [-p[0], p[1]]).collect() } else { poly.clone() };
            let pieces = convex_pieces(&poly);
            assert!(pieces.len() <= most, "{} pieces of {poly:?}", pieces.len());
            assert!((pieces.iter().map(|p| area(p)).sum::<f64>() - area(&poly)).abs() < 1e-9, "the pieces cover the polygon once");
            for piece in &pieces {
                assert!((area(&convex_hull(piece)) - area(piece)).abs() < 1e-9, "not convex: {piece:?}");
            }
        }
    }
    // Edges that cross: the hull, and nothing at all for less than three points.
    let bow = [[0.0, 0.0], [2.0, 2.0], [2.0, 0.0], [0.0, 2.0]];
    assert!(self_intersects(&bow));
    assert_eq!(convex_pieces(&bow).iter().map(|p| area(p)).sum::<f64>(), 4.0);
    assert!(convex_pieces(&[[0.0, 0.0], [1.0, 0.0]]).is_empty());
}

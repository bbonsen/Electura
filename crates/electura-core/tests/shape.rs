//! The shape of the board: round and cut corners, arcs, and what becomes of them when the board changes.

use electura_core::geom::{point_segment_distance, points_box, signed_area2};
use electura_core::shape::*;
use electura_core::{ArcSide, Board, Corner, CornerCut, RingShape};
use std::f64::consts::PI;

type P = [f64; 2];

fn rect(w: f64, h: f64) -> Drawn {
    Drawn { pts: vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]], shape: RingShape::default() }
}

fn with(mut ring: Drawn, edits: &[Edit]) -> Drawn {
    edits.iter().for_each(|e| ring.edit(e).unwrap());
    ring
}

fn fillet(corners: Option<Vec<usize>>, radius: f64) -> Edit {
    Edit::Fillet { corners, radius: Some(radius), to: None, step: None }
}

fn chamfer(corners: Option<Vec<usize>>, length: f64) -> Edit {
    Edit::Chamfer { corners, length: Some(length), to: None, step: None }
}

fn bend(side: usize, angle: f64) -> Edit {
    Edit::Arc { side, angle: Some(angle), radius: None, to: None, step: None }
}

fn area(ring: &Drawn) -> f64 {
    signed_area2(&ring.ring().points()).abs() / 2.0
}

fn arcs(path: &[Piece]) -> Vec<Arc> {
    path.iter().filter_map(|p| if let Piece::Arc(a) = p { Some(*a) } else { None }).collect()
}

fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

/// Every piece begins where the one before it ends, and every arc is where its numbers say.
fn sound(path: &[Piece]) {
    for (i, p) in path.iter().enumerate() {
        assert_eq!(p.to(), path[(i + 1) % path.len()].from(), "piece {i} of {path:?}");
        if let Piece::Arc(a) = p {
            for q in [a.from, a.to, a.middle(), a.point(1.0)] {
                near((q[0] - a.centre[0]).hypot(q[1] - a.centre[1]), a.radius, 1e-6);
            }
            near((a.point(1.0)[0] - a.to[0]).hypot(a.point(1.0)[1] - a.to[1]), 0.0, 1e-6);
        }
    }
}

/// How far the chain of points is from the exact line at most.
fn strays(ring: &Drawn) -> f64 {
    let pts = ring.ring().points().into_owned();
    let to_chain = |p: P| (0..pts.len()).map(|i| point_segment_distance(p, pts[i], pts[(i + 1) % pts.len()])).fold(f64::INFINITY, f64::min);
    arcs(&ring.ring().path()).iter().flat_map(|a| (0..=1000).map(|k| a.point(k as f64 / 1000.0)).collect::<Vec<_>>()).map(to_chain).fold(0.0, f64::max)
}

#[test]
fn a_plain_ring_is_its_points() {
    let r = rect(50.0, 30.0);
    assert!(matches!(r.ring().points(), std::borrow::Cow::Borrowed(p) if p == r.pts));
    assert_eq!(r.ring().path().len(), 4);
}

#[test]
fn round_corners_touch_both_sides_and_take_off_what_they_should() {
    let r = with(rect(50.0, 30.0), &[fillet(None, 4.0)]);
    let path = r.ring().path();
    sound(&path);
    assert_eq!(path.len(), 8);
    for a in arcs(&path) {
        near(a.radius, 4.0, 1e-9);
        near(a.angle, 90.0, 1e-9);
    }
    near(area(&r), 50.0 * 30.0 - (4.0 - PI) * 16.0, 0.05);
    assert!(strays(&r) <= ERROR + 1e-9, "{}", strays(&r));
    assert_eq!(points_box(&r.ring().points()), [0.0, 0.0, 50.0, 30.0]);
}

#[test]
fn corners_that_are_not_square_and_rings_that_run_the_other_way() {
    for turned in [false, true] {
        let mut pts = vec![[0.0, 0.0], [40.0, 5.0], [25.0, 20.0], [45.0, 40.0], [0.0, 30.0]];
        if turned {
            pts.reverse();
        }
        let r = with(Drawn { pts, shape: RingShape::default() }, &[fillet(None, 3.0)]);
        let path = r.ring().path();
        sound(&path);
        let round = arcs(&path);
        assert_eq!(round.len(), 5);
        // One of them turns the other way: the corner that points inwards.
        assert_eq!(round.iter().filter(|a| a.angle > 0.0).count(), if turned { 1 } else { 4 });
        // Smooth all along: every piece goes on in the direction of the one before.
        for (i, p) in path.iter().enumerate() {
            let q = path[(i + 1) % path.len()];
            let last = |p: &Piece| match p {
                Piece::Line([a, b]) => [*a, *b],
                Piece::Arc(a) => [a.point(0.9999), a.to],
            };
            let first = |p: &Piece| match p {
                Piece::Line([a, b]) => [*a, *b],
                Piece::Arc(a) => [a.from, a.point(0.0001)],
            };
            let angle = |l: [P; 2]| (l[1][1] - l[0][1]).atan2(l[1][0] - l[0][0]);
            let d = (angle(last(p)) - angle(first(&q))).rem_euclid(2.0 * PI);
            assert!(d.min(2.0 * PI - d) < 1e-3, "a kink after piece {i}");
        }
        assert!(strays(&r) <= ERROR + 1e-9);
    }
}

#[test]
fn a_cut_corner_begins_as_far_from_it_as_asked() {
    let r = with(rect(20.0, 10.0), &[chamfer(Some(vec![1]), 2.0)]);
    assert_eq!(r.ring().points().into_owned(), vec![[0.0, 0.0], [18.0, 0.0], [20.0, 2.0], [20.0, 10.0], [0.0, 10.0]]);
}

#[test]
fn what_does_not_fit_is_limited_and_says_so() {
    let r = with(rect(50.0, 10.0), &[fillet(None, 8.0)]);
    let corners = r.ring().corners();
    for c in &corners {
        assert_eq!(c.cut, Some(CornerCut::Fillet(8.0)), "what was asked for is kept");
        near(c.size, 5.0, 1e-6);
    }
    sound(&r.ring().path());
    assert_eq!(r.ring().path().len(), 6, "the short sides are used up");
    near(area(&r), 400.0 + PI * 25.0, 0.1);

    // A small corner gets what it asks for; the large one beside it what is left.
    let r = with(rect(50.0, 10.0), &[fillet(Some(vec![1]), 20.0), fillet(Some(vec![2]), 1.0)]);
    let c = r.ring().corners();
    near(c[1].size, 9.0, 1e-6);
    near(c[2].size, 1.0, 1e-9);
    // A sharp corner says how much there is room for.
    near(c[0].most, 10.0, 1e-6);
    near(c[3].most, 10.0, 1e-6);

    // A corner limited by another side leaves room on this one.
    let r = with(
        Drawn { pts: vec![[0.0, 0.0], [20.0, 0.0], [20.0, 2.0], [40.0, 2.0], [40.0, 30.0], [0.0, 30.0]], shape: RingShape::default() },
        &[fillet(Some(vec![0]), 19.0), fillet(Some(vec![1]), 30.0)],
    );
    let c = r.ring().corners();
    near(c[1].size, 2.0, 1e-6);
    near(c[0].size, 18.0, 1e-6);
    sound(&r.ring().path());
}

#[test]
fn a_radius_stays_when_the_board_changes() {
    let mut r = with(rect(50.0, 30.0), &[fillet(None, 4.0)]);
    r.pts = rect(6.0, 6.0).pts;
    near(r.ring().corners()[0].size, 3.0, 1e-6);
    r.pts = rect(80.0, 60.0).pts;
    near(r.ring().corners()[0].size, 4.0, 1e-9);
}

#[test]
fn sides_as_arcs() {
    // A half circle on the right side.
    let r = with(rect(20.0, 10.0), &[bend(1, 180.0)]);
    sound(&r.ring().path());
    near(area(&r), 200.0 + PI * 12.5, 0.05);
    near(points_box(&r.ring().points())[2], 25.0, 1e-9);
    // Hollow instead.
    let r = with(rect(20.0, 10.0), &[bend(1, -180.0)]);
    near(area(&r), 200.0 - PI * 12.5, 0.05);
    // By radius, and the larger part of the circle.
    let by_radius = |r: f64| Edit::Arc { side: 1, angle: None, radius: Some(r), to: None, step: None };
    let r = with(rect(20.0, 10.0), &[by_radius(10.0)]);
    near(r.ring().side_list()[1].radius.unwrap(), 10.0, 1e-9);
    near(r.ring().side_list()[1].angle, 60.0, 1e-9);
    let r = with(rect(20.0, 10.0), &[bend(1, 270.0), by_radius(10.0)]);
    near(r.ring().side_list()[1].angle, 300.0, 1e-9);
    near(with(rect(20.0, 10.0), &[by_radius(2.0)]).ring().side_list()[1].angle, 180.0, 1e-9);
    // Through a point.
    let r = with(rect(20.0, 10.0), &[Edit::Arc { side: 1, angle: None, radius: None, to: Some([25.0, 5.0]), step: None }]);
    near(r.ring().side_list()[1].angle, 180.0, 1e-6);
    let flat = with(r, &[Edit::Arc { side: 1, angle: None, radius: None, to: Some([20.3, 5.0]), step: Some(0.5) }]);
    assert!(flat.shape.is_plain());
}

#[test]
fn round_corners_between_lines_and_arcs() {
    for angle in [-170.0, -90.0, -30.0, 30.0, 90.0, 200.0] {
        for radius in [0.5, 2.0] {
            let r = with(rect(40.0, 20.0), &[bend(1, angle), bend(2, angle / 2.0), fillet(None, radius)]);
            let path = r.ring().path();
            sound(&path);
            // The narrow points beside the deepest hollow have no room for the large radius.
            if angle != -170.0 || radius < 1.0 {
                r.ring().corners().iter().for_each(|c| near(c.size, radius, 1e-9));
            }
            // Smooth: the next piece goes on where this one points.
            for (i, p) in path.iter().enumerate() {
                let q = path[(i + 1) % path.len()];
                let ((Piece::Arc(_), _) | (_, Piece::Arc(_))) = (p, q) else { continue };
                let d = |p: &Piece, end: bool| -> P {
                    let (a, b) = match p {
                        Piece::Line([a, b]) => (*a, *b),
                        Piece::Arc(a) if end => (a.point(1.0 - 1e-6), a.point(1.0)),
                        Piece::Arc(a) => (a.from, a.point(1e-6)),
                    };
                    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                    [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
                };
                let (a, b) = (d(p, true), d(&q, false));
                assert!((a[0] * b[1] - a[1] * b[0]).abs() < 1e-3 && a[0] * b[0] + a[1] * b[1] > 0.0, "angle {angle}, radius {radius}: a kink after piece {i}: {a:?} {b:?}");
            }
            assert!(strays(&r) <= ERROR + 1e-9);
        }
    }
}

#[test]
fn a_radius_too_large_for_an_arc_is_limited_too() {
    let r = with(rect(20.0, 10.0), &[bend(1, 120.0), fillet(Some(vec![1]), 1e3)]);
    let c = r.ring().corners()[1];
    assert!(c.size > 0.0 && c.size < 100.0, "{c:?}");
    sound(&r.ring().path());
    let r = with(rect(20.0, 10.0), &[bend(1, -120.0), fillet(None, 1e3)]);
    sound(&r.ring().path());
}

#[test]
fn a_circle_and_a_slot() {
    let c = Drawn::circle([10.0, 5.0], 3.2);
    assert_eq!(c.ring().circle(), Some(([10.0, 5.0], 3.2)));
    near(area(&c), PI * 1.6 * 1.6, 0.02);
    assert!(strays(&c) <= ERROR + 1e-9);
    assert_eq!(rect(3.0, 3.0).ring().circle(), None);

    let s = Drawn::slot([0.0, 0.0], [6.0, 8.0], 2.0);
    sound(&s.ring().path());
    near(area(&s), 20.0 + PI, 0.02);
    assert_eq!(s.ring().circle(), None);
    assert!(Drawn::slot([1.0, 1.0], [1.0, 1.0], 2.0).ring().circle().is_some());
}

#[test]
fn a_new_corner_leaves_the_others_as_they_are() {
    let r = with(rect(20.0, 10.0), &[fillet(Some(vec![0]), 1.0), chamfer(Some(vec![2]), 2.0), bend(2, 60.0)]);
    let before = area(&r);
    let more = with(r.clone(), &[Edit::Insert { side: 1, at: [20.0, 5.0] }]);
    assert_eq!(more.pts.len(), 5);
    assert_eq!(more.shape.corners, [Corner { at: 0, cut: CornerCut::Fillet(1.0) }, Corner { at: 3, cut: CornerCut::Chamfer(2.0) }]);
    assert_eq!(more.shape.arcs, [ArcSide { at: 3, angle: 60.0 }]);
    near(area(&more), before, 1e-6);
    // On the arc: two arcs of the same circle.
    let more = with(r.clone(), &[Edit::Insert { side: 2, at: [12.0, 12.0] }]);
    assert_eq!(more.shape.arcs.len(), 2);
    near(area(&more), before, 0.02);
    // And away again.
    let back = with(with(r.clone(), &[Edit::Insert { side: 0, at: [7.0, 0.0] }]), &[Edit::Remove { corner: 1 }]);
    assert_eq!(back, r);
    // The first corner: the last side goes with it.
    let less = with(r, &[Edit::Remove { corner: 0 }]);
    assert_eq!(less.shape.corners, [Corner { at: 1, cut: CornerCut::Chamfer(2.0) }]);
    assert_eq!(less.shape.arcs, [ArcSide { at: 1, angle: 60.0 }]);
    assert!(rect(1.0, 1.0).edit(&Edit::Remove { corner: 9 }).is_err());
}

#[test]
fn dragging_a_corner_follows_the_pointer() {
    let drag = |p: P, step: Option<f64>, chamfer: bool| {
        let (corners, to) = (Some(vec![0]), Some(p));
        let e = if chamfer { Edit::Chamfer { corners, length: None, to, step } } else { Edit::Fillet { corners, radius: None, to, step } };
        with(rect(50.0, 30.0), &[e])
    };
    // The middle of a round corner of radius 5 is 5 (√2 − 1) from the corner.
    let d = 5.0 * (2f64.sqrt() - 1.0) / 2f64.sqrt();
    assert_eq!(drag([d, d], None, false).shape.corners[0].cut, CornerCut::Fillet(5.0));
    assert_eq!(drag([d + 0.01, d], Some(0.5), false).shape.corners[0].cut, CornerCut::Fillet(5.0));
    assert_eq!(drag([1.0, 1.0], None, true).shape.corners[0].cut, CornerCut::Chamfer(2.0));
    assert!(drag([-3.0, -3.0], None, false).shape.is_plain(), "outwards it is sharp again");
    assert_eq!(drag([25.0, 25.0], None, false).shape.corners[0].cut, CornerCut::Fillet(30.0), "no further than there is room");
}

#[test]
fn a_shape_made_of_lines_and_arcs_is_read_back_as_drawn() {
    let plain = with(rect(50.0, 30.0), &[fillet(Some(vec![0, 2]), 4.0)]);
    let round = with(rect(50.0, 30.0), &[fillet(None, 3.0), bend(1, 40.0)]);
    let hollow = with(
        Drawn { pts: vec![[0.0, 0.0], [20.0, 0.0], [20.0, 8.0], [40.0, 8.0], [40.0, 30.0], [0.0, 30.0]], shape: RingShape::default() },
        &[fillet(None, 2.5)],
    );
    for (r, same) in [(plain, true), (round, false), (hollow, true), (Drawn::circle([5.0, 5.0], 3.0), true), (Drawn::slot([0.0, 0.0], [9.0, 0.0], 2.0), true)] {
        let path = r.ring().path();
        let back = Drawn::from_path(&path);
        near(area(&back), area(&r), 1e-3);
        if same {
            // It may start at another corner.
            let k = back.pts.iter().position(|p| (p[0] - r.pts[0][0]).hypot(p[1] - r.pts[0][1]) < 1e-6).expect("the first corner");
            let n = r.pts.len();
            assert_eq!(back.pts.len(), n);
            let moved = |c: usize| (c + n - k) % n;
            let mut corners: Vec<(usize, CornerCut)> = back.shape.corners.iter().map(|c| (moved(c.at), c.cut)).collect();
            corners.sort_by_key(|c| c.0);
            assert_eq!(corners, r.shape.corners.iter().map(|c| (c.at, c.cut)).collect::<Vec<_>>());
            assert_eq!(back.shape.arcs.len(), r.shape.arcs.len());
        }
    }
    // A board of one line and half a circle still has three corners.
    let d = Drawn::from_path(&[Piece::Line([[0.0, 0.0], [0.0, 10.0]]), Piece::new([0.0, 10.0], [0.0, 0.0], -180.0)]);
    assert_eq!(d.pts.len(), 3);
    near(area(&d), PI * 12.5, 0.03);
}

#[test]
fn loose_pieces_become_closed_lines() {
    let line = |a: P, b: P| vec![Piece::Line([a, b])];
    let (loops, open) = close_loops(vec![
        line([0.0, 0.0], [10.0, 0.0]),
        line([10.0, 5.0], [0.0, 5.0]),
        // Half a circle, drawn against the direction of the rest, its ends a little off.
        vec![Piece::new([10.0, 5.004], [10.0, 0.0], -180.0)],
        line([0.0, 5.0], [0.0, 0.0]),
        // A stray line.
        line([20.0, 0.0], [30.0, 0.0]),
        Drawn::circle([3.0, 2.0], 1.0).ring().path(),
        Drawn::circle([40.0, 2.0], 1.0).ring().path(),
    ]);
    assert_eq!((loops.len(), open), (3, 1));
    loops.iter().for_each(|l| sound(l));
    let (outline, cutouts, outside) = sorted(loops);
    near(area(&outline.unwrap()), 50.0 + PI * 3.125, 0.05);
    assert_eq!(cutouts.iter().map(|c| c.ring().circle().unwrap().1).collect::<Vec<_>>(), [1.0]);
    assert_eq!(outside, 1);
}

#[test]
fn arcs_through_three_points() {
    let a = Arc::through([-1.0, 0.0], [0.0, -1.0], [1.0, 0.0]).unwrap();
    near(a.angle, 180.0, 1e-9);
    near(a.radius, 1.0, 1e-12);
    let b = Arc::through([1.0, 0.0], [0.0, -1.0], [-1.0, 0.0]).unwrap();
    near(b.angle, -180.0, 1e-9);
    let c = Arc::through([1.0, 0.0], [-1.0, 0.0], [0.0, 1.0]).unwrap();
    near(c.angle, -270.0, 1e-9);
    assert!(Arc::through([0.0, 0.0], [1.0, 1.0], [2.0, 2.0]).is_none());
    assert!(Arc::through([0.0, 0.0], [0.0, 0.0], [2.0, 2.0]).is_none());
    near(Arc::around([0.0, 0.0], [1.0, 0.0], [0.0, 1.0], true).unwrap().angle, 90.0, 1e-9);
    near(Arc::around([0.0, 0.0], [1.0, 0.0], [0.0, 1.0], false).unwrap().angle, -270.0, 1e-9);
}

#[test]
fn what_a_milling_tool_does_not_reach() {
    let found = |r: &Drawn, tool: f64| unreached(&r.ring(), tool).len();
    assert_eq!(found(&rect(10.0, 5.0), 1.0), 4);
    assert_eq!(found(&with(rect(10.0, 5.0), &[fillet(None, 0.5)]), 1.0), 0);
    assert_eq!(found(&with(rect(10.0, 5.0), &[fillet(None, 0.2)]), 1.0), 4);
    assert_eq!(found(&with(rect(10.0, 5.0), &[fillet(Some(vec![0, 1]), 0.5)]), 1.0), 2);
    // Corners that point into the cut-out are no trouble, whichever way round it is drawn.
    let mut l = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [5.0, 5.0], [5.0, 10.0], [0.0, 10.0]];
    assert_eq!(found(&Drawn { pts: l.clone(), shape: RingShape::default() }, 1.0), 5);
    l.reverse();
    assert_eq!(found(&Drawn { pts: l, shape: RingShape::default() }, 1.0), 5);
    assert_eq!(found(&Drawn::circle([0.0, 0.0], 1.0), 1.0), 0);
    assert!(found(&Drawn::circle([0.0, 0.0], 0.8), 1.0) > 0);
    assert_eq!(found(&Drawn::slot([0.0, 0.0], [5.0, 0.0], 1.0), 1.0), 0);
    assert!(found(&Drawn::slot([0.0, 0.0], [5.0, 0.0], 0.6), 1.0) > 0);
    // A slot of an older file, in twelve steps to each half circle.
    let old: Vec<P> = (0..24).map(|i| (i as f64 * PI / 12.0).sin_cos()).map(|(s, c)| [0.5 * c, 0.5 * s]).collect();
    assert_eq!(found(&Drawn { pts: old, shape: RingShape::default() }, 1.0), 0);
}

#[test]
fn random_shapes_hold_together() {
    // A small generator of our own: the same numbers everywhere.
    let mut seed = 7u64;
    let mut next = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as f64 / (1u64 << 31) as f64
    };
    for round in 0..3000 {
        let n = 3 + (next() * 6.0) as usize;
        let pts: Vec<P> = (0..n).map(|i| ((i as f64 + 0.8 * next()) / n as f64 * 2.0 * PI, 5.0 + 30.0 * next())).map(|(a, r)| [r * a.cos(), r * a.sin()]).collect();
        let mut r = Drawn { pts, shape: RingShape::default() };
        for i in 0..n {
            if next() < 0.3 {
                r.edit(&bend(i, (next() - 0.5) * 300.0)).unwrap();
            }
            if next() < 0.7 {
                let size = 0.1 + 40.0 * next() * next();
                r.edit(&if next() < 0.6 { fillet(Some(vec![i]), size) } else { chamfer(Some(vec![i]), size) }).unwrap();
            }
        }
        let path = r.ring().path();
        sound(&path);
        assert!(path.iter().all(|p| p.length().is_finite() && p.length() > 0.0), "round {round}");
        if round % 30 == 0 {
            assert!(strays(&r) <= ERROR + 1e-7, "round {round}: {}", strays(&r));
        }
        for (i, c) in r.ring().corners().iter().enumerate() {
            let asked = match c.cut { Some(CornerCut::Fillet(v) | CornerCut::Chamfer(v)) => v, None => 0.0 };
            assert!(c.size <= asked + 1e-9 && c.most >= c.size - 1e-5, "round {round}, corner {i}: {c:?}");
        }
    }
}

#[test]
fn the_board_keeps_its_lists_in_step() {
    let mut b = Board::default();
    b.set_outline(with(rect(50.0, 30.0), &[fillet(None, 2.0)]));
    b.add_cutout(rect(5.0, 5.0));
    b.add_cutout(Drawn::circle([20.0, 10.0], 4.0));
    assert_eq!(b.cutout_shapes.len(), 2);
    assert_eq!(cutouts(&b)[0].len(), 4);
    assert!(cutouts(&b)[1].len() > 20);
    let flat = flattened(&b).into_owned();
    assert_eq!(flat.outline, outline(&b).into_owned());
    assert!(flat.outline_shape.is_plain() && flat.cutout_shapes.is_empty());
    b.set_cutout_shape(1, RingShape::default());
    assert!(b.cutout_shapes.is_empty());
    assert!(matches!(flattened(&Board::default()), std::borrow::Cow::Borrowed(_)));
}

#[test]
fn a_side_has_points_from_corner_to_corner() {
    let r = with(rect(20.0, 10.0), &[bend(1, 180.0), fillet(Some(vec![0]), 2.0)]);
    let sides = r.ring().side_list();
    assert_eq!(sides[0].points, [[0.0, 0.0], [20.0, 0.0]]);
    let arc = &sides[1].points;
    assert!(arc[0] == [20.0, 0.0] && *arc.last().unwrap() == [20.0, 10.0] && arc.len() > 20);
    arc.iter().for_each(|p| near((p[0] - 20.0).hypot(p[1] - 5.0), 5.0, ERROR));
}

#[test]
fn a_slot_is_known_until_it_is_something_else() {
    for (a, b, d) in [([0.0, 0.0], [10.0, 0.0], 2.0), ([3.0, 4.0], [-5.0, 9.5], 1.2), ([0.0, 0.0], [0.5, 0.0], 6.0)] {
        let s = Drawn::slot(a, b, d);
        for k in 0..4 {
            let (from, to, width) = s.clone().counted_from(k).ring().slot().expect("a slot");
            let ends = if (from[0] - a[0]).abs() < 1e-5 { [from, to] } else { [to, from] };
            ends.iter().zip([a, b]).for_each(|(p, q)| [0, 1].into_iter().for_each(|i| near(p[i], q[i], 2e-6)));
            near(width, d, 2e-6);
        }
        let mut bent = s.clone();
        bent.pts[0][0] += 0.3;
        bent.pts[0][1] += 0.3;
        assert_eq!(bent.ring().slot(), None);
    }
    // Bent inwards it is no slot, and neither is a rectangle.
    assert_eq!(with(rect(10.0, 2.0), &[bend(1, -180.0), bend(3, -180.0)]).ring().slot(), None);
    assert_eq!(rect(10.0, 2.0).ring().slot(), None);
    assert_eq!(Drawn::circle([0.0, 0.0], 3.0).ring().slot(), None);
}

#[test]
fn a_tool_that_goes_along_an_arc_mills_a_bent_slot() {
    let way = Arc::turning([10.0, 0.0], [0.0, 10.0], 90.0).unwrap();
    let s = Drawn::milled(&Piece::Arc(way), 2.0).unwrap();
    near(area(&s), way.length() * 2.0 + PI, 0.03);
    sound(&s.ring().path());
    assert!(s.ring().points().iter().all(|p| ((p[0] - way.centre[0]).hypot(p[1] - way.centre[1]) - way.radius).abs() <= 1.0 + 1e-6));
    // Narrower than the tool inside the bend.
    assert!(Drawn::milled(&Piece::Arc(Arc::turning([1.0, 0.0], [0.0, 1.0], 90.0).unwrap()), 2.5).is_none());
    assert_eq!(Drawn::milled(&Piece::Line([[0.0, 0.0], [5.0, 0.0]]), 1.0), Some(Drawn::slot([0.0, 0.0], [5.0, 0.0], 1.0)));
}

#[test]
fn counted_from_another_corner_it_is_the_same_line() {
    let r = with(rect(20.0, 10.0), &[fillet(Some(vec![1]), 2.0), chamfer(Some(vec![3]), 1.0), bend(2, 40.0)]);
    for k in 0..6 {
        let s = r.clone().counted_from(k);
        assert_eq!(s.pts[0], r.pts[k % 4]);
        near(area(&s), area(&r), 1e-9);
        assert_eq!(s.ring().points().iter().filter(|p| !r.ring().points().iter().any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-9)).count(), 0);
    }
}

#[test]
fn a_mirrored_arc_turns_the_other_way() {
    let a = Arc::turning([0.0, 0.0], [10.0, 0.0], 250.0).unwrap();
    for (to, sign) in [((-1.0, 1.0), -1.0), ((-1.0, -1.0), 1.0)] {
        let m = Piece::Arc(a).mapped(|p| [p[0] * to.0, p[1] * to.1]);
        let Piece::Arc(b) = m else { panic!("an arc") };
        near(b.angle, 250.0 * sign, 1e-9);
        near(b.middle()[0], a.middle()[0] * to.0, 1e-9);
        near(b.middle()[1], a.middle()[1] * to.1, 1e-9);
    }
}

#[test]
fn arcs_are_found_again_in_the_points_made_of_them() {
    let r = with(rect(20.0, 10.0), &[fillet(None, 2.0), bend(1, 30.0), fillet(Some(vec![1, 2]), 1.0)]);
    let Traced::Path(path) = traced(&r.ring().points(), &r.ring().arcs()) else { panic!("not a circle") };
    let (was, is) = (arcs(&r.ring().path()), arcs(&path));
    assert_eq!(is.len(), was.len());
    for a in &was {
        assert!(is.iter().any(|b| (a.radius - b.radius).abs() < 1e-6 && (a.angle - b.angle).abs() < 1e-4));
    }
    let c = Drawn::circle([5.0, 6.0], 3.0);
    let Traced::Circle { centre, radius } = traced(&c.ring().points(), &c.ring().arcs()) else { panic!("a circle") };
    assert!((centre[0] - 5.0).abs() < 1e-9 && (centre[1] - 6.0).abs() < 1e-9);
    near(radius, 1.5, 1e-9);
    // Without the arcs they are only lines.
    let Traced::Path(lines) = traced(&r.ring().points(), &[]) else { panic!() };
    assert_eq!((arcs(&lines).len(), lines.len()), (0, r.ring().points().len()));
}

/// Files of before the arcs have short lines where the arc is.
#[test]
fn short_lines_of_before_are_known_as_the_arc() {
    let r = with(rect(20.0, 10.0), &[fillet(None, 3.0)]);
    let coarse: Vec<[f64; 2]> = r.ring().path().iter().flat_map(|p| match p {
        Piece::Line([a, _]) => vec![*a],
        Piece::Arc(a) => a.points(0.004).collect(),
    }).collect();
    assert!(r.ring().in_short_lines(&coarse));
    let mut moved = coarse.clone();
    moved[3][0] += 0.05;
    assert!(!r.ring().in_short_lines(&moved));
    assert!(!r.ring().in_short_lines(&r.pts), "without the round corners");
}

/// A closed piece of a file, as a polygon or a circle, is a line by itself.
#[test]
fn closed_runs_stay_by_themselves() {
    let circle = Drawn::circle([5.0, 5.0], 2.0).ring().path();
    let (loops, left) = close_loops(vec![rect(20.0, 10.0).ring().path(), circle, vec![Piece::Line([[30.0, 0.0], [40.0, 0.0]])]]);
    assert_eq!((loops.len(), left), (2, 1));
    let (outline, cutouts, outside) = sorted(loops);
    assert_eq!((outline.unwrap().pts.len(), cutouts.len(), outside), (4, 1, 0));
    near(cutouts[0].ring().circle().unwrap().1, 2.0, 1e-6);
}

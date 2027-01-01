//! What drawing, dragging and making longer do on small boards.

#[path = "../../electura-core/tests/board_common/mod.rs"]
mod board_common;

use board_common::Design;
use electura_core::board::placed_pads;
use electura_core::drc::check;
use electura_core::netlist::{netlist, Severity};
use electura_core::*;
use electura_route::{round, Begin, How, Mode, Patch, Session, Step, Wish, P};

fn faults(p: &Project) -> Vec<String> {
    check(p).issues.into_iter().filter(|i| i.severity == Severity::Error && i.code != "unrouted").map(|i| i.message).collect()
}

fn after(d: &Design, patch: &Patch) -> Project {
    let mut p = d.project.clone();
    patch.apply(p.board.as_mut().unwrap());
    assert_eq!(faults(&p), Vec::<String>::new());
    p
}

fn begin(d: &Design, net: &str, at: P) -> Session {
    Session::track(&d.project, &netlist(&d.project), &Begin { at, layer: 0, net: net.into(), width: None }).unwrap()
}

fn go(s: &mut Session, to: P) -> Step {
    s.step(to, &How::default())
}

fn length_of(p: &Project, net: &str) -> f64 {
    lengths::of_net(p.board.as_ref().unwrap(), &placed_pads(p, &netlist(p)), net)
}

/// R1 on the left with net A, and a track of B across the board from R2 to R3.
fn crossing() -> Design {
    let mut d = Design::new();
    d.add("R1", "R", 20.0, 40.0, &[("1", "X"), ("2", "A")]);
    d.add("R4", "R", 60.0, 40.0, &[("1", "A"), ("2", "Y")]);
    d.add("R2", "R", 15.0, 45.0, &[("1", "Z"), ("2", "B")]);
    d.add("R3", "R", 65.0, 45.0, &[("1", "B"), ("2", "W")]);
    d.track("B", 0, 0.25, &[[15.8, 45.0], [64.2, 45.0]]);
    d
}

#[test]
fn a_track_that_is_drawn_too_close_pushes_another_aside_and_it_comes_back() {
    let d = crossing();
    let mut s = begin(&d, "A", [20.8, 40.0]);
    let step = go(&mut s, [40.0, 44.9]);
    assert_eq!(step.blocked, None);
    assert_eq!(step.end, [40.0, 44.9]);
    let b = step.patch.tracks.iter().find(|t| t.net == "B").expect("B gives way");
    assert!(b.pts.iter().any(|p| p[1] > 45.0), "{b:?}");
    assert!(electura_core::lengths::along(&b.pts) < 48.4 + 1.0, "no more than it has to: {b:?}");
    after(&d, &step.patch);

    // Away from it again, B is where it was.
    let step = go(&mut s, [40.0, 42.0]);
    assert_eq!(step.patch.tracks.iter().map(|t| t.net.as_str()).collect::<Vec<_>>(), ["A"]);
}

#[test]
fn what_is_locked_stays_and_is_gone_around() {
    let mut d = crossing();
    d.board().tracks[0].pts = vec![[15.8, 45.0], [50.0, 45.0]];
    d.board().tracks[0].locked = true;
    let mut s = begin(&d, "A", [20.8, 40.0]);
    let step = go(&mut s, [48.0, 50.0]);
    assert_eq!(step.blocked, None, "around its end");
    assert_eq!(step.patch.tracks.len(), 1);
    after(&d, &step.patch);

    // All the way across there is no way on this layer.
    d.board().tracks[0].pts = vec![[0.3, 45.0], [99.7, 45.0]];
    let mut s = begin(&d, "A", [20.8, 40.0]);
    let step = go(&mut s, [48.0, 50.0]);
    let blocked = step.blocked.unwrap();
    assert_eq!(blocked.why, "A locked track on B is in the way.");
    assert_eq!(blocked.items[0].item, format!("t:{}", d.board().tracks[0].id));
}

#[test]
fn a_via_is_pushed_with_its_tracks_on_both_sides() {
    let mut d = crossing();
    d.board().tracks.clear();
    d.track("B", 0, 0.25, &[[15.8, 45.0], [40.0, 45.0]]);
    d.track("B", 1, 0.25, &[[40.0, 45.0], [40.0, 60.0]]);
    d.via("B", 40.0, 45.0);
    let mut s = begin(&d, "A", [20.8, 40.0]);
    let step = go(&mut s, [55.0, 44.8]);
    assert_eq!(step.blocked, None);
    assert_eq!((step.patch.vias.len(), step.patch.tracks.len()), (1, 3), "{:?}", step.patch);
    let via = &step.patch.vias[0];
    assert!(via.y > 45.0 || via.y < 44.8);
    for t in step.patch.tracks.iter().filter(|t| t.net == "B") {
        assert!(t.pts.contains(&[via.x, via.y]), "{t:?} {via:?}");
    }
    after(&d, &step.patch);
}

#[test]
fn a_track_goes_on_on_the_other_side_after_a_via() {
    let d = crossing();
    let mut s = begin(&d, "A", [20.8, 40.0]);
    let step = s.step([30.0, 42.0], &How { via: true, ..Default::default() });
    assert_eq!(step.patch.vias.len(), 1);
    assert!(s.place());
    assert_eq!(s.position(), (&[[30.0, 42.0]][..], 1));
    // B is on the other side now.
    let step = go(&mut s, [30.0, 60.0]);
    assert_eq!(step.patch.tracks.len(), 2, "{:?}", step.patch);
    assert!(s.place());
    let p = after(&d, &s.finish());
    assert!((length_of(&p, "A") - step.lengths[0]).abs() < 1e-9, "the length that is shown is that of the board");
    // Step by step back to nothing.
    assert_eq!(s.back().patch.tracks.len(), 1);
    assert!(s.back().patch.is_empty() && s.back().patch.is_empty());
    assert!(s.finish().is_empty());
}

#[test]
fn dragging_a_stretch_keeps_the_angles() {
    let mut d = Design::new();
    d.track("A", 0, 0.25, &[[20.0, 20.0], [30.0, 30.0], [50.0, 30.0], [60.0, 20.0]]);
    let id = d.board().tracks[0].id.clone();
    let mut s = Session::drag(&d.project, &netlist(&d.project), &id, [40.0, 30.0]).unwrap();
    let step = go(&mut s, [43.0, 26.0]);
    assert_eq!(step.patch.tracks[0].pts, [[20.0, 20.0], [26.0, 26.0], [54.0, 26.0], [60.0, 20.0]]);
    let step = go(&mut s, [43.0, 33.0]);
    assert_eq!(step.patch.tracks[0].pts, [[20.0, 20.0], [33.0, 33.0], [47.0, 33.0], [60.0, 20.0]]);
    // From an end it leaves at 45 degrees.
    d.board().tracks[0].pts = vec![[20.0, 30.0], [50.0, 30.0]];
    let mut s = Session::drag(&d.project, &netlist(&d.project), &id, [40.0, 30.0]).unwrap();
    assert_eq!(go(&mut s, [40.0, 32.0]).patch.tracks[0].pts, [[20.0, 30.0], [22.0, 32.0], [48.0, 32.0], [50.0, 30.0]]);
    // Past the stretch before it: that one goes, instead of a way there and back.
    d.board().tracks[0].pts = vec![[30.0, 10.0], [20.0, 20.0], [20.0, 40.0]];
    let mut s = Session::drag(&d.project, &netlist(&d.project), &id, [20.0, 30.0]).unwrap();
    assert_eq!(go(&mut s, [33.0, 30.0]).patch.tracks[0].pts, [[30.0, 10.0], [33.0, 13.0], [33.0, 27.0], [20.0, 40.0]]);
    // What was dragged by hand is the user's own.
    assert!(!step.patch.tracks[0].auto);
}

#[test]
fn dragging_a_via_takes_its_tracks_along() {
    let mut d = Design::new();
    d.track("A", 0, 0.25, &[[20.0, 20.0], [30.0, 20.0]]);
    d.track("A", 1, 0.25, &[[30.0, 20.0], [30.0, 40.0]]);
    d.via("A", 30.0, 20.0);
    let id = d.board().vias[0].id.clone();
    let mut s = Session::drag(&d.project, &netlist(&d.project), &id, [30.1, 20.0]).unwrap();
    let step = go(&mut s, [34.1, 23.0]);
    assert_eq!([step.patch.vias[0].x, step.patch.vias[0].y], [34.0, 23.0]);
    assert!(step.patch.tracks.iter().all(|t| t.pts.contains(&[34.0, 23.0])), "{:?}", step.patch);
    d.board().vias[0].locked = true;
    assert_eq!(Session::drag(&d.project, &netlist(&d.project), &id, [30.0, 20.0]).err().unwrap(), "the via is locked");
}

fn pair() -> Design {
    let mut d = Design::new();
    d.add("R1", "R", 20.0, 39.0, &[("1", "X"), ("2", "D+")]);
    d.add("R2", "R", 20.0, 41.0, &[("1", "Y"), ("2", "D-")]);
    d.add("R3", "R", 60.0, 49.0, &[("1", "D+"), ("2", "Z")]);
    d.add("R4", "R", 60.0, 51.0, &[("1", "D-"), ("2", "W")]);
    d.board().rules.pairs.push(DiffPair { name: "USB".into(), nets: ["D+".into(), "D-".into()], width: 0.3, gap: 0.15 });
    d
}

/// The part of two tracks that is as close as the gap asks.
fn side_by_side(p: &Project, width: f64, gap: f64) -> f64 {
    // Between arcs it is up to 0.002 mm more.
    let of = |net: &str| p.board.as_ref().unwrap().tracks.iter().filter(|t| t.net == net).cloned().collect::<Vec<_>>();
    let (a, b) = (of("D+"), of("D-"));
    let near = |q: P, layer: usize| b.iter().filter(|t| t.layer == layer).flat_map(|t| t.points().windows(2).map(|s| [s[0], s[1]]).collect::<Vec<_>>()).map(|s| geom::point_segment_distance(q, s[0], s[1])).fold(f64::INFINITY, f64::min);
    let mut sum = 0.0;
    for t in &a {
        for s in t.points().windows(2) {
            let l = lengths::along(s);
            let n = (l / 0.05).ceil();
            for i in 0..n as usize {
                let f = (i as f64 + 0.5) / n;
                let d = near([s[0][0] + (s[1][0] - s[0][0]) * f, s[0][1] + (s[1][1] - s[0][1]) * f], t.layer);
                sum += if (d - width - gap).abs() < 5e-3 { l / n } else { 0.0 };
            }
        }
    }
    sum
}

#[test]
fn a_pair_runs_side_by_side_from_pads_to_pads() {
    let d = pair();
    let start = Begin { at: [20.8, 39.0], layer: 0, net: "D+".into(), width: None };
    let mut s = Session::pair(&d.project, &netlist(&d.project), &start).unwrap();
    let step = go(&mut s, [35.0, 40.0]);
    assert_eq!((step.blocked, step.patch.tracks.len()), (None, 2));
    assert!(s.place());
    let step = s.step([59.2, 49.0], &How { exact: true, ..Default::default() });
    assert_eq!(step.blocked, None);
    assert!(s.place());
    let p = after(&d, &s.finish());
    assert_eq!(check(&p).ratsnest.unrouted, 0);
    let all = length_of(&p, "D+");
    assert!(side_by_side(&p, 0.3, 0.15) > all - 4.0, "{} of {all}", side_by_side(&p, 0.3, 0.15));
    assert_eq!(p.board.unwrap().tracks.len(), 2);
}

#[test]
fn a_pair_changes_sides_and_goes_around_what_is_locked() {
    let mut d = pair();
    d.track("B", 0, 0.25, &[[40.0, 30.0], [40.0, 60.0]]);
    d.board().tracks[0].locked = true;
    d.add("TH1", "TH", 32.0, 40.0, &[("1", "Q"), ("2", "")]);
    let start = Begin { at: [20.8, 41.0], layer: 0, net: "D-".into(), width: None };
    let mut s = Session::pair(&d.project, &netlist(&d.project), &start).unwrap();
    let step = s.step([37.5, 40.0], &How { via: true, ..Default::default() });
    assert_eq!((step.blocked, step.patch.vias.len()), (None, 2));
    assert!(s.place());
    assert_eq!(s.position().1, 1);
    let step = s.step([45.0, 46.0], &How { via: true, ..Default::default() });
    assert_eq!((step.blocked, step.patch.vias.len()), (None, 4));
    assert!(s.place());
    let step = s.step([59.2, 49.0], &How { exact: true, ..Default::default() });
    assert_eq!(step.blocked, None);
    assert!(s.place());
    let p = after(&d, &s.finish());
    assert_eq!(check(&p).ratsnest.unrouted, 0);
    for net in ["D+", "D-"] {
        let n = usize::from(net == "D+");
        assert!((length_of(&p, net) - step.lengths[n]).abs() < 1e-9);
    }
}

#[test]
fn a_track_gets_as_long_as_it_has_to_be() {
    let mut d = Design::new();
    d.track("A", 0, 0.2, &[[20.0, 20.0], [50.0, 20.0], [60.0, 30.0]]);
    d.track("B", 0, 0.2, &[[20.0, 21.0], [35.0, 21.0]]);
    let id = d.board().tracks[0].id.clone();
    let before = length_of(&d.project, "A");
    for more in [0.05, 1.0, 7.3, 20.0] {
        let wish = Wish { target: before + more, ..Default::default() };
        let mut s = Session::tune(&d.project, &netlist(&d.project), &id, [21.0, 20.0], &wish).unwrap();
        let step = go(&mut s, [58.0, 28.0]);
        assert_eq!(step.blocked, None);
        assert!((step.lengths[0] - before - more).abs() < 1e-4, "{more}: {}", step.lengths[0] - before);
        assert!(s.place());
        assert!((length_of(&after(&d, &s.finish()), "A") - before - more).abs() < 1e-4);
    }
    // More than there is room for: as much as there is.
    let wish = Wish { target: 1000.0, ..Default::default() };
    let mut s = Session::tune(&d.project, &netlist(&d.project), &id, [21.0, 20.0], &wish).unwrap();
    let step = go(&mut s, [30.0, 20.0]);
    assert!(step.lengths[0] > before + 5.0 && step.lengths[0] < 1000.0);
    after(&d, &step.patch);
}

#[test]
fn without_rules_it_goes_where_the_pointer_is() {
    let d = crossing();
    let mut s = begin(&d, "A", [20.8, 40.0]);
    let step = s.step([40.0, 44.9], &How { mode: Mode::Free, ..Default::default() });
    assert_eq!((step.blocked, step.end, step.patch.tracks.len()), (None, [40.0, 44.9], 1));
}

#[test]
fn a_dragged_track_stops_at_what_is_locked() {
    let mut d = Design::new();
    d.track("A", 0, 0.2, &[[20.0, 20.0], [40.0, 20.0]]);
    d.track("B", 0, 0.2, &[[20.0, 23.0], [40.0, 23.0]]);
    d.board().tracks[1].locked = true;
    let id = d.board().tracks[0].id.clone();
    let mut s = Session::drag(&d.project, &netlist(&d.project), &id, [30.0, 20.0]).unwrap();
    let mut reach = 0.0;
    for y in [21.0, 22.0, 22.9, 23.0] {
        let step = s.step([30.0, y], &How::default());
        assert_eq!(step.blocked, None);
        reach = step.patch.tracks[0].pts[1][1];
    }
    // As near as the clearance allows, and not back where it came from.
    assert!(reach > 22.5 && reach < 22.61, "{reach}");
    assert!(s.place());
    after(&d, &s.finish());
}

#[test]
fn a_pair_goes_on_nearly_straight() {
    for off in [0.0, 0.001, 0.025, 0.06, 0.1, 0.2, 0.3, 0.7] {
        let mut d = Design::new();
        d.track("D+", 0, 0.25, &[[5.0, 50.0], [8.0, 50.0]]);
        d.track("D-", 0, 0.25, &[[5.0, 50.45], [8.0, 50.45]]);
        d.board().rules.pairs = vec![DiffPair { name: "D".into(), nets: ["D+".into(), "D-".into()], width: 0.25, gap: 0.2 }];
        let start = Begin { at: [8.0, 50.0], layer: 0, net: "D+".into(), width: None };
        let mut s = Session::pair(&d.project, &netlist(&d.project), &start).unwrap();
        for x in [20.0, 32.0] {
            let step = s.step([x, 50.225 + off * x / 20.0], &How::default());
            assert_eq!(step.blocked, None, "{off} {x}");
            let y = 50.225 + off * x / 20.0;
            assert!((step.end[0] - x).hypot(step.end[1] - y) < 0.23);
            assert!(s.place());
        }
        after(&d, &s.finish());
    }
}

// ---- arcs ----------------------------------------------------------------------------------------

fn radii(t: &Track) -> Vec<f64> {
    t.path().iter().filter_map(|p| if let shape::Piece::Arc(a) = p { Some((a.radius * 1000.0).round() / 1000.0) } else { None }).collect()
}

/// Nothing turns at a point: each part goes on the way the last one went.
fn smooth(t: &Track) -> bool {
    let path = t.path();
    let to = |p: &shape::Piece, end: bool| -> P {
        let pts = match p {
            shape::Piece::Line(l) => return [(l[1][0] - l[0][0]) / p.length(), (l[1][1] - l[0][1]) / p.length()],
            shape::Piece::Arc(a) => a,
        };
        let q = if end { pts.to } else { pts.from };
        let r = [(q[0] - pts.centre[0]) / pts.radius, (q[1] - pts.centre[1]) / pts.radius];
        if pts.angle > 0.0 { [-r[1], r[0]] } else { [r[1], -r[0]] }
    };
    path.windows(2).all(|w| {
        let (a, b) = (to(&w[0], true), to(&w[1], false));
        a[0] * b[0] + a[1] * b[1] > 0.9999
    })
}

fn with(radius: f64) -> How {
    How { radius: Some(radius), ..Default::default() }
}

fn of_net<'a>(patch: &'a Patch, net: &str) -> &'a Track {
    patch.tracks.iter().find(|t| t.net == net).expect("a track of that net")
}

#[test]
fn corners_are_round_while_drawing_at_the_last_click_too() {
    let mut d = Design::new();
    d.add("R1", "R", 20.0, 40.0, &[("1", "X"), ("2", "A")]);
    let mut s = begin(&d, "A", [20.8, 40.0]);
    let step = s.step([30.0, 44.0], &with(2.0));
    assert_eq!((radii(of_net(&step.patch, "A")), step.radius), (vec![2.0], None));
    assert!(s.place());
    // The next stretch turns where the last one ended.
    let step = s.step([30.0, 60.0], &with(2.0));
    let t = of_net(&step.patch, "A");
    assert_eq!((step.patch.tracks.len(), radii(t)), (1, vec![2.0, 2.0]));
    assert!(smooth(t), "{t:?}");
    assert!((step.lengths[0] - t.length()).abs() < 1e-9);
    after(&d, &step.patch);
    // Where there is no room for it, it is smaller and that is said.
    let step = s.step([30.0, 45.0], &with(2.0));
    let least = step.radius.expect("a corner with less");
    assert!(least < 2.0 && radii(of_net(&step.patch, "A")).iter().any(|r| (r - least).abs() < 2e-3), "{least} {:?}", radii(of_net(&step.patch, "A")));
    // Taken back, and without a radius as it always was.
    assert!(s.back().patch.is_empty());
    assert!(go(&mut s, [30.0, 60.0]).patch.tracks.iter().all(|t| t.arcs.is_empty()));
}

/// As `crossing`, with two round corners in the track of B.
fn round_crossing() -> Design {
    let mut d = crossing();
    d.board().tracks[0].pts = vec![[15.8, 45.0], [30.0, 45.0], [34.0, 49.0], [64.2, 49.0], [64.2, 45.0]];
    let r = round(&d.project, &netlist(&d.project), &["t1".into()], 3.0).unwrap();
    assert_eq!((r.round, r.limited.len(), r.patch.tracks.len()), (3, 0, 1));
    r.patch.apply(d.board());
    assert_eq!(radii(&d.board().tracks[0]), [3.0; 3]);
    d
}

#[test]
fn a_track_that_is_pushed_keeps_its_arcs() {
    let d = round_crossing();
    let before = radii(&d.project.board.as_ref().unwrap().tracks[0]);
    let mut s = begin(&d, "A", [20.8, 40.0]);
    // Against the straight part in the middle: the arcs stay, and what is new is round too.
    let step = go(&mut s, [40.0, 48.9]);
    assert_eq!(step.blocked, None);
    let b = of_net(&step.patch, "B");
    assert!(smooth(b) && b.pts.iter().any(|p| p[1] > 49.0), "{b:?}");
    assert!(radii(b).len() >= 2 && radii(b).iter().all(|r| *r == before[0]), "{:?}", radii(b));
    after(&d, &step.patch);
    // Against an arc.
    let step = go(&mut s, [34.0, 48.6]);
    assert_eq!(step.blocked, None);
    assert!(!of_net(&step.patch, "B").arcs.is_empty());
    after(&d, &step.patch);
    // And away from it, it is as it was.
    assert!(go(&mut s, [30.0, 41.0]).patch.tracks.iter().all(|t| t.net == "A"));
}

#[test]
fn a_dragged_stretch_keeps_the_radius_of_its_corners() {
    let d = round_crossing();
    let mut s = Session::drag(&d.project, &netlist(&d.project), "t1", [45.0, 49.0]).unwrap();
    let step = go(&mut s, [45.0, 52.0]);
    assert_eq!(step.blocked, None);
    let b = of_net(&step.patch, "B");
    assert!(b.pts.iter().any(|p| p[1] == 52.0) && b.pts.iter().all(|p| p[1] <= 52.0), "{b:?}");
    assert_eq!(radii(b), [3.0; 3]);
    assert!(smooth(b));
    after(&d, &step.patch);
}

#[test]
fn dragging_an_arc_gives_it_another_radius() {
    let d = round_crossing();
    let t = d.project.board.as_ref().unwrap().tracks[0].clone();
    // The right angle on the right, where the corner is at (64.2, 49).
    let arc = t.path().into_iter().rev().find_map(|p| if let shape::Piece::Arc(a) = p { Some(a) } else { None }).unwrap();
    let at = arc.middle();
    let mut s = Session::drag(&d.project, &netlist(&d.project), "t1", at).unwrap();
    let step = go(&mut s, [at[0] + 0.5, at[1] + 0.5]);
    let b = of_net(&step.patch, "B");
    // From the corner to the arc it is √2 − 1 of the radius.
    let want = 3.0 - 0.5 * 2f64.sqrt() / (2f64.sqrt() - 1.0);
    assert!((radii(b)[2] - want).abs() < 2e-3 && radii(b)[..2] == [3.0, 3.0], "{:?}, {want}", radii(b));
    assert!(smooth(b));
    after(&d, &step.patch);
    // No larger than the short side allows, and that is said.
    let step = go(&mut s, [at[0] - 2.0, at[1] - 2.0]);
    assert!((radii(of_net(&step.patch, "B"))[2] - 4.0).abs() < 2e-3 && step.radius.is_some_and(|r| (r - 4.0).abs() < 2e-3), "{:?}", step.radius);
}

#[test]
fn an_arc_that_is_no_corner_gets_flatter_or_rounder() {
    let mut d = crossing();
    d.board().tracks[0].pts = vec![[15.8, 45.0], [64.2, 45.0]];
    d.board().tracks[0].arcs = vec![ArcSide { at: 0, angle: -60.0 }];
    let at = d.board().tracks[0].path()[0].middle();
    let mut s = Session::drag(&d.project, &netlist(&d.project), "t1", at).unwrap();
    let step = go(&mut s, [at[0], at[1] + 3.0]);
    let b = of_net(&step.patch, "B");
    assert_eq!((b.pts.as_slice(), b.arcs.len()), (&[[15.8, 45.0], [64.2, 45.0]][..], 1));
    let now = b.path()[0].middle();
    assert!((now[0] - at[0]).hypot(now[1] - at[1] - 3.0) < 1e-3, "{now:?}");
}

#[test]
fn rounding_stops_at_what_joins_and_says_what_has_no_room() {
    let mut d = Design::new();
    // A right angle with a branch at its corner, and one that a via of another net sits in.
    d.track("A", 0, 0.25, &[[10.0, 10.0], [20.0, 10.0], [20.0, 20.0], [40.0, 20.0]]);
    d.track("A", 0, 0.25, &[[20.0, 10.0], [25.0, 10.0]]);
    d.via("B", 21.5, 18.5);
    let list = netlist(&d.project);
    let ids: Vec<String> = vec!["t1".into(), "t2".into()];
    let r = round(&d.project, &list, &ids, 5.0).unwrap();
    assert_eq!(r.limited.len(), 1, "{r:?}");
    assert_eq!((r.limited[0].at, r.limited[0].asked), ([20.0, 20.0], 5.0));
    assert!(r.limited[0].got > 2.0 && r.limited[0].got < 3.6, "{r:?}");
    let p = after(&d, &r.patch);
    let b = p.board.as_ref().unwrap();
    assert!(b.tracks.iter().any(|t| t.pts.contains(&[20.0, 10.0])), "the corner with the branch is where it was");
    // Sharp again.
    let back = round(&p, &list, &["t1".into()], 0.0).unwrap();
    let mut q = p.clone();
    back.patch.apply(q.board.as_mut().unwrap());
    assert!(q.board.as_ref().unwrap().tracks.iter().all(|t| t.arcs.is_empty()));
    assert!((length_of(&q, "A") - length_of(&d.project, "A")).abs() < 1e-5);
    // A locked track stays.
    d.board().tracks[0].locked = true;
    let r = round(&d.project, &list, &ids, 5.0).unwrap();
    assert_eq!((r.locked, r.patch.is_empty()), (vec!["t1".to_string()], true));
    assert!(round(&d.project, &list, &["no".into()], 1.0).is_err() && round(&d.project, &list, &ids, -1.0).is_err());
}

#[test]
fn a_pair_turns_around_one_centre() {
    let d = pair();
    let b = d.project.board.as_ref().unwrap();
    let (width, gap) = (b.rules.pairs[0].width, b.rules.pairs[0].gap);
    let pads = placed_pads(&d.project, &netlist(&d.project));
    let pad = pads.iter().find(|p| p.net == b.rules.pairs[0].nets[0]).unwrap();
    let net = b.rules.pairs[0].nets[0].clone();
    let mut s = Session::pair(&d.project, &netlist(&d.project), &Begin { at: [pad.x, pad.y], layer: 0, net, width: None }).unwrap();
    let step = s.step([pad.x + 12.0, pad.y + 15.0], &with(3.0));
    assert_eq!(step.blocked, None);
    let p = after(&d, &step.patch);
    let apart = side_by_side(&p, width, gap);
    assert!(apart > 5.0, "side by side over {apart} mm");
    let arcs: Vec<_> = step.patch.tracks.iter().flat_map(|t| t.path()).filter_map(|p| if let shape::Piece::Arc(a) = p { Some(a) } else { None }).collect();
    let with_one_centre = arcs.iter().enumerate().any(|(i, a)| arcs[i + 1..].iter().any(|b| (a.centre[0] - b.centre[0]).hypot(a.centre[1] - b.centre[1]) < 1e-3 && ((a.radius - b.radius).abs() - width - gap).abs() < 0.005));
    assert!(with_one_centre, "{arcs:?}");
}

#[test]
fn meanders_with_round_corners_are_as_long_as_asked() {
    let d = crossing();
    let wish = Wish { target: 60.0, ..Default::default() };
    for radius in [0.1, 0.25, 5.0] {
        let mut s = Session::tune(&d.project, &netlist(&d.project), "t1", [20.0, 45.0], &wish).unwrap();
        let step = s.step([60.0, 45.0], &with(radius));
        assert_eq!(step.blocked, None);
        let b = of_net(&step.patch, "B");
        assert!(b.arcs.len() >= 8 && smooth(b), "{radius}: {b:?}");
        let p = after(&d, &step.patch);
        assert!((length_of(&p, "B") - 60.0).abs() < 1e-3, "{radius}: {}", length_of(&p, "B"));
    }
}

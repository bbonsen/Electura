//! What drawing, dragging and making longer do on small boards.

#[path = "../../electura-core/tests/board_common/mod.rs"]
mod board_common;

use board_common::Design;
use electura_core::board::placed_pads;
use electura_core::drc::check;
use electura_core::netlist::{netlist, Severity};
use electura_core::*;
use electura_route::{Begin, How, Mode, Patch, Session, Step, Wish, P};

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
    let of = |net: &str| p.board.as_ref().unwrap().tracks.iter().filter(|t| t.net == net).cloned().collect::<Vec<_>>();
    let (a, b) = (of("D+"), of("D-"));
    let near = |q: P, layer: usize| b.iter().filter(|t| t.layer == layer).flat_map(|t| t.pts.windows(2)).map(|s| geom::point_segment_distance(q, s[0], s[1])).fold(f64::INFINITY, f64::min);
    let mut sum = 0.0;
    for t in &a {
        for s in t.pts.windows(2) {
            let l = lengths::along(s);
            let n = (l / 0.05).ceil();
            for i in 0..n as usize {
                let f = (i as f64 + 0.5) / n;
                let d = near([s[0][0] + (s[1][0] - s[0][0]) * f, s[0][1] + (s[1][1] - s[0][1]) * f], t.layer);
                sum += if (d - width - gap).abs() < 1e-3 { l / n } else { 0.0 };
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

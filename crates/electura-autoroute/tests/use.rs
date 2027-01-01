//! The router as others call it: in steps, stopped halfway, for one net or a few components, on a
//! board where some tracks were drawn by hand, after something was moved, and where there is no way.

mod common;

use common::designs::{component, rect, Design};
use common::*;
use electura_autoroute::{route, Options, Router};
use electura_core::job::{Budget, Job};
use electura_core::{proposal, Keepout, NetClass, Project, Track, Via, Zone};
use serde_json::Value;

fn all() -> Options {
    Options::default()
}

fn some(names: &[&str]) -> Option<Vec<String>> {
    Some(names.iter().map(|r| r.to_string()).collect())
}

/// Two rows of resistors on a board of 30 by 20 mm: R1 to R4 above, R5 to R8 below, with nets A to D
/// from the one row to the other in the opposite order, so that they have to cross.
fn crossing() -> Project {
    let mut d = Design::new("Crossing");
    for (i, net) in ["A", "B", "C", "D"].iter().enumerate() {
        d.r(&format!("R{}", i + 1), "1k", net, "GND");
        d.r(&format!("R{}", 8 - i), "1k", net, "VCC");
    }
    let mut p = d.board(&rect(30.0, 20.0));
    for i in 1..=8 {
        let c = component(&mut p, &format!("R{i}"));
        (c.x, c.y) = (6.0 * ((i - 1) % 4) as f64 + 6.0, if i <= 4 { 5.0 } else { 15.0 });
    }
    p
}

fn track(id: &str, net: &str, layer: usize, pts: &[[f64; 2]]) -> Track {
    Track { id: id.into(), net: net.into(), layer, width: 0.25, pts: pts.to_vec(), ..Default::default() }
}

/// What a person drew or locked, as it is in the file.
fn by_hand(p: &Project) -> (Vec<Track>, Vec<Via>) {
    (board(p).tracks.iter().filter(|t| !t.auto || t.locked).cloned().collect(), board(p).vias.iter().filter(|v| !v.auto || v.locked).cloned().collect())
}

/// Nothing new is wrong, and what a person drew is still there, unchanged and in the same order.
fn sound(before: &Project, after: &Project) {
    let known = faults(before);
    let new: Vec<String> = faults(after).into_iter().filter(|f| !known.contains(f)).collect();
    assert!(new.is_empty(), "{new:#?}");
    assert_eq!(by_hand(before), by_hand(after));
}

fn in_steps(project: &Project, options: &Options, pieces: u64) -> Value {
    let mut job = Router::new(project, options).unwrap();
    let mut last = 0.0;
    loop {
        let p = job.step(&Budget::pieces(pieces));
        assert!(p.progress >= last && p.progress <= 1.0, "{} after {last}", p.progress);
        last = p.progress;
        if p.done {
            return p.result.unwrap();
        }
    }
}

#[test]
fn the_same_result_in_steps_of_any_size() {
    let board = board_of("amplifier");
    let whole = serde_json::to_value(route(&board, &all()).unwrap()).unwrap();
    assert_eq!(whole, in_steps(&board, &all(), 1));
    assert_eq!(whole, in_steps(&board, &all(), 1000));
}

#[test]
fn stopping_drops_the_work_or_keeps_what_is_finished() {
    let before = with_plane(board_of("channels"), 1);
    let half = |steps: usize| {
        let mut job = Router::new(&before, &all()).unwrap();
        for _ in 0..steps {
            assert!(!job.step(&Budget::pieces(20)).done);
        }
        job
    };
    assert_eq!(half(5).cancel(false), None);
    assert_eq!(half(0).cancel(true), None, "nothing has been done yet");
    let mut last = 0;
    for steps in [2, 6, 12] {
        let result = half(steps).cancel(true).unwrap();
        let after: Project = serde_json::from_value(result["project"].clone()).unwrap();
        sound(&before, &after);
        let routed = result["report"]["routed"].as_u64().unwrap();
        assert!(routed >= last && routed > 0, "{routed} after {last}");
        last = routed;
        assert_eq!(open(&before) - routed as usize, open(&after));
        assert_eq!(result["report"]["open"].as_array().unwrap().len(), open(&after));
    }
}

#[test]
fn what_a_person_drew_or_locked_stays_as_it_is() {
    for (name, plane) in [("amplifier", false), ("channels", true)] {
        let before = if plane { with_plane(board_of(name), 1) } else { board_of(name) };
        let mut mixed = route(&before, &all()).unwrap().proposal.project;
        // A third as if drawn by hand, a third locked; and a component that is moved away from both.
        let b = board_mut(&mut mixed);
        for (i, t) in b.tracks.iter_mut().enumerate() {
            (t.auto, t.locked) = (i % 3 != 0, i % 3 == 1);
        }
        for (i, v) in b.vias.iter_mut().enumerate() {
            (v.auto, v.locked) = (i % 3 != 0, i % 3 == 1);
        }
        for redo in [false, true] {
            let r = route(&mixed, &Options { redo, ..all() }).unwrap();
            sound(&mixed, &r.proposal.project);
            assert_eq!(r.report.open, []);
        }
    }
}

#[test]
fn one_net_only() {
    let before = crossing();
    let r = route(&before, &Options { nets: some(&["GND"]), ..all() }).unwrap();
    assert_eq!((r.report.routed, r.report.open.len()), (3, 0));
    assert!(board(&r.proposal.project).tracks.iter().all(|t| t.net == "GND"));
    assert_eq!(open(&r.proposal.project), open(&before) - 3);
    assert_eq!(r.proposal.changes.len(), 1);
    assert_eq!(route(&before, &Options { nets: some(&["NO"]), ..all() }).unwrap_err(), "there is no net 'NO'");
}

#[test]
fn the_connections_of_a_component_only() {
    let before = crossing();
    let r = route(&before, &Options { components: some(&["R1"]), ..all() }).unwrap();
    // A, and to the nearest pad of GND, but not the rest of GND.
    assert_eq!((r.report.routed, r.report.open.len()), (2, 0));
    assert_eq!(open(&r.proposal.project), open(&before) - 2);
    assert_eq!(route(&before, &Options { components: some(&["U9"]), ..all() }).unwrap_err(), "there is no component 'U9' on the board");
}

#[test]
fn earlier_tracks_give_way_to_a_component_that_was_moved() {
    let routed = route(&board_of("amplifier"), &all()).unwrap().proposal.project;
    let bare = |p: &Project| {
        let mut p = p.clone();
        (board_mut(&mut p).tracks, board_mut(&mut p).vias) = Default::default();
        p
    };
    let mut count = 0;
    for reference in ["R12", "R17", "R18", "R23", "R26", "C21"] {
        // To the first place with room for it where tracks of others run.
        let moved = (1..200).find_map(|i| {
            let mut p = routed.clone();
            let c = component(&mut p, reference);
            (c.x, c.y) = (c.x + (i % 14) as f64 - 7.0, c.y + (i / 14) as f64 - 7.0);
            (faults(&bare(&p)).is_empty() && !faults(&p).is_empty()).then_some(p)
        });
        let Some(moved) = moved else { continue };
        count += 1;
        let r = route(&moved, &all()).unwrap();
        assert_eq!(r.report.open, [], "{reference}");
        assert!(faults(&r.proposal.project).is_empty(), "{reference}");
        assert!(!r.report.redone.is_empty());
        // Only what had to change did.
        let (before, after) = (&board(&routed).tracks, &board(&r.proposal.project).tracks);
        let same = before.iter().filter(|t| after.contains(t)).count();
        assert!(same * 2 > before.len(), "{reference}: {same} of {}", before.len());
    }
    assert!(count >= 3, "{count} components found a place");
}

#[test]
fn a_board_that_is_routed_stays_as_it_is() {
    let routed = route(&crossing(), &all()).unwrap().proposal.project;
    let again = route(&routed, &all()).unwrap();
    assert_eq!(again.proposal.changes, []);
    assert_eq!(again.proposal.project, routed);
    assert_eq!(again.proposal.summary, "Everything that was asked for is routed already.");
}

#[test]
fn starting_over_is_never_worse() {
    let first = route(&board_of("channels"), &Options { effort: 0.2, ..all() }).unwrap();
    let again = route(&first.proposal.project, &Options { redo: true, ..all() }).unwrap();
    assert!(again.report.open.len() <= first.report.open.len());
    sound(&board_of("channels"), &again.proposal.project);
}

/// Any part of the proposal can be taken without the rest.
#[test]
fn every_change_holds_by_itself() {
    let before = board_of("channels");
    // Something to change: route the ground first, then the rest around and through it.
    let ground = route(&before, &Options { nets: some(&["GND"]), ..all() }).unwrap().proposal.project;
    let r = route(&ground, &all()).unwrap();
    assert!(r.proposal.changes.len() > 10);
    for change in &r.proposal.changes {
        let one = proposal::apply(&ground, &r.proposal, Some(std::slice::from_ref(&change.id)), None).unwrap();
        sound(&ground, &one.project);
        assert!(open(&one.project) <= open(&ground), "{}", change.text);
    }
}

#[test]
fn widths_and_clearances_of_the_net_classes() {
    let mut p = crossing();
    let rules = &mut board_mut(&mut p).rules;
    rules.classes.insert("Power".into(), NetClass { track_width: Some(0.8), clearance: Some(0.5), nets: vec!["GND".into(), "VCC".into()], ..Default::default() });
    let r = route(&p, &all()).unwrap();
    assert_eq!(r.report.open, []);
    sound(&p, &r.proposal.project);
    for t in &board(&r.proposal.project).tracks {
        assert_eq!(t.width, if ["GND", "VCC"].contains(&t.net.as_str()) { 0.8 } else { 0.25 }, "{}", t.net);
    }
}

#[test]
fn pads_on_a_zone_need_no_track() {
    let plane = with_plane(crossing(), 0);
    let r = route(&plane, &all()).unwrap();
    assert_eq!(r.report.open, []);
    assert!(board(&r.proposal.project).tracks.iter().all(|t| t.net != "GND"));
    // On the other side a via for each pad, as the pads are on the top.
    let below = route(&with_plane(crossing(), 1), &Options { nets: some(&["GND"]), ..all() }).unwrap();
    assert_eq!((below.report.open.len(), open(&below.proposal.project)), (0, open(&with_plane(crossing(), 1)) - below.report.routed));
}

/// A zone that tracks would cut in two is kept whole, or joined again.
#[test]
fn a_zone_that_is_cut_is_joined_again() {
    let mut p = crossing();
    // Two strips of ground on both sides.
    for layer in 0..2 {
        board_mut(&mut p).zones.push(Zone { id: format!("z{layer}"), net: "GND".into(), layer, outline: vec![[1.0, 1.0], [29.0, 1.0], [29.0, 19.0], [1.0, 19.0]], ..Default::default() });
    }
    let r = route(&p, &all()).unwrap();
    assert_eq!((r.report.open.len(), open(&r.proposal.project)), (0, 0));
    sound(&p, &r.proposal.project);
}

#[test]
fn keep_outs_cut_outs_and_the_edge() {
    let mut p = crossing();
    let b = board_mut(&mut p);
    b.keepouts.push(Keepout { id: "k1".into(), outline: vec![[0.0, 9.0], [20.0, 9.0], [20.0, 10.0], [0.0, 10.0]], tracks: true, vias: true, ..Default::default() });
    b.cutouts.push(vec![[24.0, 8.0], [28.0, 8.0], [28.0, 12.0], [24.0, 12.0]]);
    let r = route(&p, &all()).unwrap();
    assert_eq!(r.report.open, []);
    sound(&p, &r.proposal.project);
}

// ---------------------------------------------------------------------------------------------
// What stays open

/// R1 fenced in on one layer.
fn fenced(locked: bool) -> Project {
    let mut p = crossing();
    let b = board_mut(&mut p);
    b.stackup.copper.truncate(1);
    let fence = [[3.5, 2.5], [8.5, 2.5], [8.5, 7.5], [3.5, 7.5], [3.5, 2.5]];
    b.tracks.push(Track { locked, ..track("t1", "VCC", 0, &fence) });
    p
}

#[test]
fn what_is_in_the_way_is_named() {
    for (locked, how) in [(false, "a track on VCC that is drawn by hand"), (true, "a track on VCC that is locked")] {
        let p = fenced(locked);
        let r = route(&p, &Options { nets: some(&["A"]), ..all() }).unwrap();
        assert_eq!((r.report.routed, r.report.open.len()), (0, 1));
        let left = &r.report.open[0];
        assert_eq!(left.net, "A");
        assert!(left.why.starts_with("In the way: ") && left.why.contains(how), "{}", left.why);
        assert!(left.blockers.iter().any(|b| b.item == "t:t1" && b.text == how), "{:?}", left.blockers);
        assert_eq!(r.proposal.changes, []);
        sound(&p, &r.proposal.project);
    }
}

#[test]
fn a_component_beside_the_board_is_named() {
    let mut p = crossing();
    component(&mut p, "R1").y = 40.0;
    let r = route(&p, &all()).unwrap();
    let left: Vec<_> = r.report.open.iter().filter(|l| l.net == "A").collect();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].why, "R1 does not lie on the board. Place it first.");
    assert_eq!(left[0].blockers[0].item, "c:R1");
    // The rest is not held up by it.
    assert!(r.report.open.iter().all(|l| l.why.contains("R1")), "{:?}", r.report.open);
}

#[test]
fn a_keep_out_in_the_way_is_named() {
    let mut p = crossing();
    board_mut(&mut p).keepouts.push(Keepout { id: "k1".into(), outline: vec![[0.0, 9.0], [30.0, 9.0], [30.0, 10.0], [0.0, 10.0]], tracks: true, vias: true, ..Default::default() });
    let r = route(&p, &Options { nets: some(&["B"]), ..all() }).unwrap();
    assert_eq!(r.report.open.len(), 1);
    assert!(r.report.open[0].blockers.iter().any(|b| b.item == "k:k1"), "{:?}", r.report.open[0]);
}

#[test]
fn without_a_board_there_is_nothing_to_route() {
    let mut p = crossing();
    p.board = None;
    assert_eq!(route(&p, &all()).unwrap_err(), "The project has no board yet. Update the board from the schematic first.");
}

/// Tracks that a person drew with arcs are kept clear of along the curve, and may be joined.
#[test]
fn arcs_are_gone_around() {
    let mut p = crossing();
    let arc = |t: Track, angle: f64| Track { arcs: vec![electura_core::ArcSide { at: 0, angle }], ..t };
    board_mut(&mut p).tracks = vec![
        arc(track("h1", "X", 0, &[[8.0, 7.5], [22.0, 7.5]]), -180.0),
        arc(track("h2", "Y", 1, &[[4.0, 12.0], [14.0, 12.0]]), 120.0),
    ];
    let r = route(&p, &all()).unwrap();
    sound(&p, &r.proposal.project);
    assert_eq!(board(&r.proposal.project).tracks.iter().filter(|t| !t.arcs.is_empty()).count(), 2);
    assert!(board(&r.proposal.project).tracks.len() > 6, "it found ways");
}

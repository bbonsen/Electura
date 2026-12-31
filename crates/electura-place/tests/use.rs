//! The placer as others call it: in steps, stopped halfway, for a few components, in little room.

mod common;

use common::*;
use electura_core::drc::check;
use electura_core::job::{Budget, Job};
use electura_core::{proposal, Keepout, Project, Track};
use electura_place::{place, Options, Placed, Placer, Start};
use serde_json::Value;

fn quick() -> Options {
    Options { effort: 0.05, ..Default::default() }
}

fn some(references: &[&str]) -> Option<Vec<String>> {
    Some(references.iter().map(|r| r.to_string()).collect())
}

fn at(project: &Project, reference: &str) -> (f64, f64, f64) {
    let c = component(&mut project.clone(), reference).clone();
    (c.x, c.y, c.rot)
}

/// References of the components that differ.
fn moved(a: &Project, b: &Project) -> Vec<String> {
    let (a, b) = (&a.board.as_ref().unwrap().components, &b.board.as_ref().unwrap().components);
    a.iter().zip(b).filter(|(a, b)| a != b).map(|(a, _)| a.reference.clone()).collect()
}

/// Findings about where components are.
fn faults(project: &Project) -> Vec<String> {
    let codes = ["component-overlap", "component-clearance", "outside-board", "edge-clearance", "short", "clearance"];
    check(project).issues.into_iter().filter(|i| codes.contains(&i.code.as_str())).map(|i| i.message).collect()
}

fn in_steps(project: &Project, options: &Options, pieces: u64) -> Value {
    let mut job = Placer::new(project, options).unwrap();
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
fn the_same_seed_gives_the_same_result_in_steps_of_any_size() {
    let board = amplifier();
    let whole = serde_json::to_value(place(&board, &quick()).unwrap()).unwrap();
    assert_eq!(whole, serde_json::to_value(place(&board, &quick()).unwrap()).unwrap());
    assert_eq!(whole, in_steps(&board, &quick(), 7));
    assert_eq!(whole, in_steps(&board, &quick(), 1000));
    let other = serde_json::to_value(place(&board, &Options { seed: 2, ..quick() }).unwrap()).unwrap();
    assert_ne!(whole["project"], other["project"]);
}

#[test]
fn stopping_drops_the_work_or_keeps_what_is_legal() {
    let board = amplifier();
    let half = |steps: usize| {
        let mut job = Placer::new(&board, &quick()).unwrap();
        for _ in 0..steps {
            assert!(!job.step(&Budget::pieces(100)).done);
        }
        job
    };
    assert_eq!(half(3).cancel(false), None);
    assert_eq!(half(0).cancel(true), None, "nothing has been done yet");
    // Amid the first phase, and later.
    for steps in [3, 12, 25] {
        let result = half(steps).cancel(true).unwrap();
        let project: Project = serde_json::from_value(result["project"].clone()).unwrap();
        assert_eq!(faults(&project), Vec::<String>::new(), "after {steps} steps");
        for r in ["J1", "J2", "J3"] {
            assert_eq!(at(&project, r), at(&board, r));
        }
    }
}

#[test]
fn a_selection_moves_and_the_rest_stays() {
    let placed = place(&sensor(), &quick()).unwrap().proposal.project;
    let chosen = ["U3", "C12", "C13", "C14", "C15"];
    let Placed { proposal, report } = place(&placed, &Options { components: some(&chosen), ..quick() }).unwrap();
    assert!(moved(&placed, &proposal.project).iter().all(|r| chosen.contains(&r.as_str())));
    assert_eq!(report.unplaced, Vec::<String>::new());
    assert_eq!(faults(&proposal.project), Vec::<String>::new());
}

#[test]
fn only_what_waits_beside_the_board_is_placed_among_the_rest() {
    let board = channels();
    let mut placed = place(&board, &quick()).unwrap().proposal.project;
    for r in ["C1", "R5"] {
        *component(&mut placed, r) = component(&mut board.clone(), r).clone();
    }
    let Placed { proposal, report } = place(&placed, &Options { components: some(&["C1", "R5"]), ..quick() }).unwrap();
    assert_eq!((moved(&placed, &proposal.project), report.after.outside), (vec!["C1".to_string(), "R5".to_string()], 0));
    assert_eq!(faults(&proposal.project), Vec::<String>::new());
}

#[test]
fn an_arrangement_is_improved_and_never_made_worse() {
    let first = place(&amplifier(), &quick()).unwrap().proposal.project;
    let again = Options { start: Start::Current, ..quick() };
    let second = place(&first, &again).unwrap();
    assert_eq!((second.report.after.outside, faults(&second.proposal.project)), (0, Vec::new()));
    assert!(second.report.after.length < 1.1 * second.report.before.length, "{:?}", second.report);
}

/// What the router asks for: a few components make room, none goes far.
#[test]
fn a_few_components_make_room_and_do_not_go_far() {
    let mut placed = place(&sensor(), &quick()).unwrap().proposal.project;
    let r = box_of(&placed, "R4");
    // A strip through the middle of R4 has to become free.
    let y = (r[1] + r[3]) / 2.0;
    let strip = [r[0] - 0.5, y - 0.3, r[2] + 0.5, y + 0.3];
    let outline = vec![[strip[0], strip[1]], [strip[2], strip[1]], [strip[2], strip[3]], [strip[0], strip[3]]];
    placed.board.as_mut().unwrap().keepouts.push(Keepout { id: "room".into(), outline, components: true, ..Default::default() });
    let near: Vec<String> = placed.board.as_ref().unwrap().components.iter().map(|c| c.reference.clone()).filter(|r| r.starts_with(['R', 'C'])).collect();
    let Placed { proposal, report } = place(&placed, &Options { components: Some(near), within: Some(4.0), ..quick() }).unwrap();
    let after = proposal.project;
    assert_eq!((report.unplaced, faults(&after)), (Vec::<String>::new(), Vec::new()));
    let b = box_of(&after, "R4");
    assert!(b[0] >= strip[2] || strip[0] >= b[2] || b[1] >= strip[3] || strip[1] >= b[3], "R4 is still in the way");
    for r in moved(&placed, &after) {
        let (a, b) = (at(&placed, &r), at(&after, &r));
        assert!((a.0 - b.0).abs() <= 4.0 + 1e-6 && (a.1 - b.1).abs() <= 4.0 + 1e-6, "{r} went from {a:?} to {b:?}");
    }
}

#[test]
fn what_does_not_fit_is_named_and_waits_beside_the_board() {
    let mut board = sensor();
    board.board.as_mut().unwrap().outline = rect(24.0, 20.0);
    let Placed { proposal, report } = place(&board, &quick()).unwrap();
    assert!(!report.unplaced.is_empty() && report.placed > 10, "{report:?}");
    assert_eq!(report.after.overlaps, 0);
    assert!(proposal.summary.contains("No room for"), "{}", proposal.summary);
    let on_board = |r: &str| !report.unplaced.iter().any(|u| u == r);
    let mut fits = proposal.project.clone();
    fits.board.as_mut().unwrap().components.retain(|c| on_board(&c.reference));
    assert_eq!(faults(&fits), Vec::<String>::new());
}

#[test]
fn components_with_tracks_stay_and_others_keep_clear_of_the_tracks() {
    let mut placed = place(&sensor(), &quick()).unwrap().proposal.project;
    let pad = |p: &Project, r: &str, n: &str| {
        let c = component(&mut p.clone(), r).clone();
        let pad = p.footprints[&c.footprint].pads.iter().find(|q| q.number == n).unwrap().clone();
        <[f64; 2]>::from(c.transform(pad.x, pad.y))
    };
    let from = pad(&placed, "R9", "2");
    let track = Track { id: "t1".into(), net: "LED_A".into(), layer: 0, width: 0.25, pts: vec![from, [from[0], from[1] + 0.2]], ..Default::default() };
    placed.board.as_mut().unwrap().tracks.push(track);
    let Placed { proposal, report } = place(&placed, &quick()).unwrap();
    assert_eq!(at(&proposal.project, "R9"), at(&placed, "R9"));
    let kept: Vec<(&str, &str)> = report.kept.iter().map(|k| (k.reference.as_str(), k.why.as_str())).collect();
    assert_eq!(kept, [("R9", "tracks are connected to it")]);
    assert_eq!(faults(&proposal.project), Vec::<String>::new());
}

#[test]
fn a_part_of_the_changes_can_be_taken_over() {
    let board = amplifier();
    let result = place(&board, &quick()).unwrap().proposal;
    let accept = vec!["c:U1".to_string(), "c:C11".to_string()];
    let applied = proposal::apply(&board, &result, Some(&accept), Some(&board)).unwrap();
    assert_eq!((moved(&board, &applied.project), applied.skipped), (vec!["C11".to_string(), "U1".to_string()], Vec::new()));
    assert_eq!(at(&applied.project, "U1"), at(&result.project, "U1"));
    // With all of them it is the proposed project, so that nothing changes without being listed.
    assert_eq!(proposal::apply(&board, &result, None, Some(&board)).unwrap().project, result.project);
}

#[test]
fn what_cannot_be_placed_is_said_in_words() {
    let error = |p: &Project, o: Options| Placer::new(p, &o).err().unwrap();
    let mut none = amplifier();
    none.board = None;
    assert!(error(&none, quick()).contains("no board yet"));
    let mut open = amplifier();
    open.board.as_mut().unwrap().outline.clear();
    assert!(error(&open, quick()).contains("no outline"));
    assert!(error(&amplifier(), Options { components: some(&["R99"]), ..quick() }).contains("no component 'R99'"));
    assert!(error(&amplifier(), Options { components: some(&["J1"]), ..quick() }).contains("locked"));
}

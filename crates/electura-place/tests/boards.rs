//! The finish line of package C1: five boards of different kinds.

mod common;

use common::*;
use electura_core::drc::check;
use electura_core::Project;
use electura_place::{measure, place, Decoupling, Options, Placed};

fn issues<'a>(report: &'a electura_core::drc::DrcReport, codes: &[&str]) -> Vec<&'a str> {
    report.issues.iter().filter(|i| codes.contains(&i.code.as_str())).map(|i| i.message.as_str()).collect()
}

/// What placement answers for. Open connections and findings inside a footprint are not its doing.
const PLACEMENT: [&str; 6] = ["component-overlap", "component-clearance", "outside-board", "edge-clearance", "short", "clearance"];

/// Without optimisation a fifth of the search has to do, and it does.
const EFFORT: f64 = if cfg!(debug_assertions) { 0.2 } else { 1.0 };

/// The capacitor and what cannot move, nothing else.
fn alone(project: &Project, cap: &str) -> Project {
    let mut p = project.clone();
    p.board.as_mut().unwrap().components.retain(|c| c.locked || c.reference == cap);
    p
}

/// Whether a capacitor has any place within 3 mm of its pin, looking at locked components and the
/// shape of the board only. A part that is not locked could always stand where there is room.
fn has_room(before: &Project, d: &Decoupling) -> bool {
    if !component(&mut before.clone(), &d.reference).locked {
        return true;
    }
    let mut p = alone(before, &d.cap);
    let part = component(&mut p, &d.reference).clone();
    let pad = |p: &Project, r: &electura_core::BoardComponent, number: &str| {
        let pad = p.footprints[&r.footprint].pads.iter().find(|q| q.number == number).unwrap().clone();
        <[f64; 2]>::from(r.transform(pad.x, pad.y))
    };
    let pin = pad(&p, &part, &d.pin);
    let keepouts: Vec<[f64; 4]> = p.board.as_ref().unwrap().keepouts.iter().filter(|k| k.components).map(|k| electura_core::geom::points_box(&k.outline)).collect();
    let step = 0.5;
    for turn in 0..4 {
        for (i, j) in (-12..=12).flat_map(|i| (-12..=12).map(move |j| (i, j))) {
            let c = component(&mut p, &d.cap);
            (c.x, c.y, c.rot) = (pin[0] + step * i as f64, pin[1] + step * j as f64, 90.0 * turn as f64);
            let c = c.clone();
            if ["1", "2"].iter().all(|n| dist(pad(&p, &c, n), pin) > 3.0) {
                continue;
            }
            let b = box_of(&p, &c.reference);
            if keepouts.iter().any(|k| b[0] < k[2] && k[0] < b[2] && b[1] < k[3] && k[1] < b[3]) {
                continue;
            }
            if issues(&check(&p), &PLACEMENT).is_empty() {
                return true;
            }
        }
    }
    false
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Everything "Done when" asks of a board.
fn reaches_the_finish_line(before: &Project) {
    let options = Options { effort: EFFORT, ..Default::default() };
    let Placed { proposal, report } = place(before, &options).unwrap();
    let after = &proposal.project;

    // Everything has a place, and the design rule check has nothing to say about it.
    assert_eq!((&report.unplaced, report.after.outside, report.after.overlaps), (&Vec::new(), 0, 0));
    assert_eq!(issues(&check(after), &PLACEMENT), Vec::<&str>::new());
    for k in after.board.as_ref().unwrap().keepouts.iter().filter(|k| k.components) {
        let k = electura_core::geom::points_box(&k.outline);
        for c in after.board.as_ref().unwrap().components.iter().filter(|c| !c.locked) {
            let b = box_of(after, &c.reference);
            assert!(b[0] >= k[2] || k[0] >= b[2] || b[1] >= k[3] || k[1] >= b[3], "{} is in a keep-out", c.reference);
        }
    }

    // Only places and turns are different, and those of locked components are not.
    let (old, new) = (&before.board.as_ref().unwrap().components, &after.board.as_ref().unwrap().components);
    assert_eq!(old.len(), new.len());
    for (a, b) in old.iter().zip(new) {
        let mut same = b.clone();
        if !a.locked {
            (same.x, same.y, same.rot) = (a.x, a.y, a.rot);
        }
        assert_eq!(*a, same);
    }

    // Shorter, with fewer crossings.
    assert!(report.after.length < 0.6 * report.before.length, "{report:?}");
    assert!(report.after.crossings < report.before.crossings / 2, "{report:?}");
    assert_eq!(report.after, measure(after));

    // Decoupling capacitors at their pins, where there is room.
    assert!(!report.decoupling.is_empty());
    for d in report.decoupling.iter().filter(|d| !d.bulk && d.distance > 3.0) {
        assert!(!has_room(before, d), "{} is {:.2} mm from {} pin {}", d.cap, d.distance, d.reference, d.pin);
    }
}

#[test]
fn sensor_board() {
    reaches_the_finish_line(&sensor());
}

#[test]
fn channels_board() {
    reaches_the_finish_line(&channels());
}

#[test]
fn amplifier_board() {
    reaches_the_finish_line(&amplifier());
}

#[test]
fn carrier_board() {
    reaches_the_finish_line(&carrier());
}

#[test]
fn logic_board() {
    reaches_the_finish_line(&logic());
}

/// Write a table of all boards, and the projects before and after to the folder in `PLACE_OUT`.
#[test]
#[ignore]
fn table() {
    let out = std::env::var("PLACE_OUT").ok();
    let options = Options {
        effort: std::env::var("PLACE_EFFORT").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0),
        seed: std::env::var("PLACE_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1),
        ..Default::default()
    };
    let only = std::env::var("PLACE_ONLY").unwrap_or_default();
    let one = |(name, project): (&str, electura_core::Project)| {
        let clock = std::time::Instant::now();
        let Placed { proposal, report } = place(&project, &options).unwrap();
        let took = clock.elapsed().as_secs_f64();
        let drc = check(&proposal.project);
        let d: Vec<f64> = report.decoupling.iter().filter(|d| !d.bulk).map(|d| d.distance).collect();
        if let Some(dir) = &out {
            std::fs::write(format!("{dir}/{name}-before.electura"), serde_json::to_string(&project).unwrap()).unwrap();
            std::fs::write(format!("{dir}/{name}-after.electura"), serde_json::to_string(&proposal.project).unwrap()).unwrap();
        }
        let mut text = format!(
            "{name:10} {:4} placed {:2} unplaced  length {:6.0} -> {:5.0}  crossings {:4} -> {:3}  drc {:2}  caps {}/{} within 3 mm, worst {:.2}  {took:.1} s",
            report.placed,
            report.unplaced.len(),
            report.before.length,
            report.after.length,
            report.before.crossings,
            report.after.crossings,
            issues(&drc, &PLACEMENT).len(),
            d.iter().filter(|d| **d <= 3.0).count(),
            d.len(),
            d.iter().copied().fold(0.0, f64::max),
        );
        for m in issues(&drc, &PLACEMENT) {
            text += &format!("\n           ! {m}");
        }
        text
    };
    // Side by side: they have nothing to do with each other.
    std::thread::scope(|s| {
        let one = &one;
        let work: Vec<_> = boards().into_iter().filter(|(n, _)| n.contains(&only)).map(|b| s.spawn(move || one(b))).collect();
        work.into_iter().for_each(|w| println!("{}", w.join().unwrap()));
    });
}

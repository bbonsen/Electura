//! The finish line of package C2: the example and five boards of different kinds are routed completely,
//! and the design rule check finds nothing it did not find before. `kicad.rs` asks KiCad the same.

mod common;

use common::*;
use electura_autoroute::{route, Options};
use electura_core::drc::check;
use electura_core::Project;

fn reaches_the_finish_line(before: &Project) {
    let r = route(before, &Options::default()).unwrap();
    let after = &r.proposal.project;
    assert_eq!(r.report.open, [], "{}", r.proposal.summary);
    assert_eq!(open(after), 0);
    let known = faults(before);
    let new: Vec<String> = faults(after).into_iter().filter(|f| !known.contains(f)).collect();
    assert!(new.is_empty(), "{new:#?}");
    // Nothing but tracks and vias has changed, and those carry the mark of the router.
    assert!(board(after).tracks.iter().all(|t| t.auto && !t.locked) && board(after).vias.iter().all(|v| v.auto && !v.locked));
    let mut bare = after.clone();
    (board_mut(&mut bare).tracks, board_mut(&mut bare).vias) = Default::default();
    assert_eq!(bare, *before);
}

#[test]
fn the_example() {
    reaches_the_finish_line(&board_of("blinky"));
}

/// Fine pitch: an LQFP-48 and a QFN-24 with 0.5 mm between the pins, and ground on the back.
#[test]
fn fine_pitch() {
    reaches_the_finish_line(&with_plane(board_of("sensor"), 1));
}

/// The same board without ground on the back cannot be completed as it is placed: a capacitor stands
/// 0.9 mm in front of the pins GND, REG and GND of U3, and between its pads there are 0.64 mm where a
/// track needs 0.65. One of the three pins stays open, and the report says between what it is caught.
/// With that capacitor half a millimetre further away everything is routed.
#[test]
#[cfg_attr(debug_assertions, ignore = "takes long without optimisation")]
fn fine_pitch_without_a_plane() {
    let before = board_of("sensor");
    let r = route(&before, &Options::default()).unwrap();
    assert_eq!(r.report.open.len(), 1, "{:#?}", r.report.open);
    let left = &r.report.open[0];
    assert!(["GND", "REG", "+3V3"].contains(&left.net.as_str()) && left.why.starts_with("In the way: "), "{left:?}");
    assert_eq!(faults(&r.proposal.project), faults(&before));

    let mut moved = before;
    designs::component(&mut moved, "C12").y -= 0.5;
    reaches_the_finish_line(&moved);
}

/// One sheet used eight times, power parts, connectors around the edge.
#[test]
fn channels() {
    reaches_the_finish_line(&board_of("channels"));
}

/// Through-hole parts on an L-shaped board.
#[test]
fn amplifier() {
    reaches_the_finish_line(&board_of("amplifier"));
}

/// Four layers with a plane inside, parts on both sides, a cut-out, a keep-out and mounting holes.
#[test]
fn four_layers() {
    reaches_the_finish_line(&board_of("carrier"));
}

/// Crowded: 147 components close together, with wide tracks and clearances.
#[test]
fn crowded() {
    reaches_the_finish_line(&with_rules(board_of("logic"), 0.4, 0.35));
}

/// Write a table of all boards, and the routed projects to the folder in `ROUTE_OUT`.
#[test]
#[ignore]
fn table() {
    let out = std::env::var("ROUTE_OUT").ok();
    let only = std::env::var("ROUTE_ONLY").unwrap_or_default();
    let one = |name: &str| {
        let project = board_of(name);
        let clock = std::time::Instant::now();
        let r = route(&project, &Options::default()).unwrap();
        let took = clock.elapsed().as_secs_f64();
        let (before, after) = (check(&project), check(&r.proposal.project));
        if let Some(dir) = &out {
            std::fs::write(format!("{dir}/{name}.electura"), serde_json::to_string(&r.proposal.project).unwrap()).unwrap();
        }
        let warnings = after.warnings as i64 - before.warnings as i64;
        let mut text = format!("{name:10} {:3} routed {:2} open  {:6.0} mm {:3} vias  {} new errors, {warnings:+} warnings  {took:.1} s", r.report.routed, r.report.open.len(), r.report.length, r.report.vias, errors(&after).len() as i64 - errors(&before).len() as i64);
        for l in &r.report.open {
            text += &format!("\n           ! {}: {} - {}: {}", l.net, l.from_item, l.to_item, l.why);
        }
        text
    };
    // Four at a time, the longest first.
    let mut names: Vec<&str> = NAMES.into_iter().filter(|n| only.split(',').any(|o| n.contains(o))).collect();
    names.reverse();
    for some in names.chunks(4) {
        std::thread::scope(|s| {
            let work: Vec<_> = some.iter().map(|n| s.spawn(move || one(n))).collect();
            work.into_iter().for_each(|w| println!("{}", w.join().unwrap()));
        });
    }
}

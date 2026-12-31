//! Boards placed and routed together, judged by KiCad: nothing it did not find before, nothing open.
//!
//! ```text
//! cargo test --release -p electura-api --test autoboard_kicad -- --ignored --nocapture
//! ```

#[path = "../../electura-autoroute/tests/common/mod.rs"]
mod common;
#[path = "../../electura-autoroute/tests/common/judge.rs"]
mod judge;

use common::*;
use electura_core::Project;
use judge::judge;
use serde_json::{json, Value};

/// `before` is the board to compare with; a parked board tells KiCad nothing.
fn agrees(name: &str, p: Project, options: Value) {
    let mut args = options;
    args["project"] = serde_json::to_value(&p).unwrap();
    let result = electura_api::run_job("autoboard.run", &args, |_| {}).unwrap();
    let after: Project = serde_json::from_value(result["project"].clone()).unwrap();
    // The same components in the same places without the tracks: what is found there is not of the routing.
    let mut bare = after.clone();
    let b = board_mut(&mut bare);
    b.tracks.clear();
    b.vias.clear();
    let (before, _) = judge(&bare, &format!("together-{name}-bare"));
    let (found, open) = judge(&after, &format!("together-{name}"));
    let new: Vec<&String> = found.iter().filter(|f| !before.contains(f)).collect();
    println!("{name}: {} | {} found without tracks, {} with, {open} open\n  {}", result["summary"].as_str().unwrap(), before.len(), found.len(), before.join("\n  "));
    assert_eq!((new, open), (Vec::new(), 0), "{name}");
}

#[test]
#[ignore = "needs KiCad"]
fn the_sensor_board_with_tracks_of_full_width() {
    let mut p = board_of("sensor");
    let rules = &mut board_mut(&mut p).rules;
    rules.min_track_width = rules.track_width;
    agrees("sensor", p, json!({}));
}

#[test]
#[ignore = "needs KiCad"]
fn the_amplifier_with_one_copper_layer() {
    let mut p = board_of("amplifier");
    board_mut(&mut p).stackup.copper.truncate(1);
    agrees("amplifier", p, json!({ "within": 5 }));
}

#[test]
#[ignore = "needs KiCad"]
fn a_parked_board() {
    agrees("carrier", designs::carrier(), json!({}));
}

//! Routed boards judged by KiCad: exported, poured and checked by `kicad-cli`, before and after.
//!
//! ```text
//! cargo test --release -p electura-autoroute --test kicad -- --ignored --nocapture
//! ```

mod common;
#[path = "common/judge.rs"]
mod judge;

use common::*;
use electura_autoroute::{route, Options};
use electura_core::Project;
use judge::judge;

/// Route a board and compare what KiCad finds after with what it found before. `left` connections are
/// known to stay open.
fn agrees(name: &str, project: Project, left: usize) {
    let r = route(&project, &Options::default()).unwrap();
    assert_eq!(r.report.open.len(), left, "{name}: {:?}", r.report.open);
    let ((before, _), (after, open)) = std::thread::scope(|s| {
        let a = s.spawn(|| judge(&project, &format!("{name}-before")));
        (a.join().unwrap(), judge(&r.proposal.project, name))
    });
    let new: Vec<&String> = after.iter().filter(|f| !before.contains(f)).collect();
    println!("{name}: {} found before, {} after, {open} open, {} new", before.len(), after.len(), new.len());
    assert!(new.is_empty(), "{name}: KiCad finds\n{}", new.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n"));
    assert_eq!(open, left, "{name}: open connections in KiCad");
}

#[test]
#[ignore = "needs KiCad"]
fn the_example() {
    agrees("blinky", board_of("blinky"), 0);
}

#[test]
#[ignore = "needs KiCad"]
fn fine_pitch_with_a_plane() {
    agrees("sensor-plane", with_plane(board_of("sensor"), 1), 0);
}

/// One pin of three stays open here, see `boards.rs`.
#[test]
#[ignore = "needs KiCad"]
fn fine_pitch_without_a_plane() {
    agrees("sensor", board_of("sensor"), 1);
}

#[test]
#[ignore = "needs KiCad"]
fn eight_channels() {
    agrees("channels", board_of("channels"), 0);
    agrees("channels-planes", with_plane(with_plane(board_of("channels"), 0), 1), 0);
}

#[test]
#[ignore = "needs KiCad"]
fn wired_parts_on_an_angled_board() {
    agrees("amplifier", board_of("amplifier"), 0);
    agrees("amplifier-wide", with_rules(board_of("amplifier"), 0.8, 0.4), 0);
}

#[test]
#[ignore = "needs KiCad"]
fn four_layers() {
    agrees("carrier", board_of("carrier"), 0);
    agrees("carrier-wide", with_rules(board_of("carrier"), 0.3, 0.25), 0);
}

#[test]
#[ignore = "needs KiCad"]
fn crowded() {
    agrees("logic", board_of("logic"), 0);
    agrees("logic-wide", with_rules(board_of("logic"), 0.4, 0.35), 0);
    agrees("logic-plane", with_plane(board_of("logic"), 1), 0);
}

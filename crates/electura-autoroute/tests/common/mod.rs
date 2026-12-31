//! Boards to route: the example and the five boards of the placer's tests, each with its components at
//! places the placer once found (`placements.json`), so that these tests do not change with the placer.
#![allow(dead_code)]

#[path = "../../../electura-place/tests/common/mod.rs"]
pub mod designs;

use electura_core::connectivity::ratsnest;
use electura_core::drc::{check, DrcReport};
use electura_core::netlist::Severity;
use electura_core::*;
use std::collections::BTreeMap;

/// The example with a board of 60 by 40 mm.
fn blinky() -> Project {
    let mut p: Project = serde_json::from_str(include_str!("../../../../ui/examples/blinky.electura")).unwrap();
    p.board = Some(Board { outline: designs::rect(60.0, 40.0), ..Default::default() });
    board::sync(&mut p, &electura_footprints::generate);
    p
}

fn placed(name: &str, mut project: Project) -> Project {
    let all: BTreeMap<String, BTreeMap<String, [f64; 3]>> = serde_json::from_str(include_str!("../placements.json")).unwrap();
    for c in &mut project.board.as_mut().unwrap().components {
        [c.x, c.y, c.rot] = all[name][&c.reference];
    }
    project
}

pub const NAMES: [&str; 6] = ["blinky", "sensor", "channels", "amplifier", "carrier", "logic"];

pub fn board_of(name: &str) -> Project {
    let project = match name {
        "blinky" => blinky(),
        "sensor" => designs::sensor(),
        "channels" => designs::channels(),
        "amplifier" => designs::amplifier(),
        "carrier" => designs::carrier(),
        _ => designs::logic(),
    };
    placed(name, project)
}

/// The same with copper of GND over a whole layer.
pub fn with_plane(mut project: Project, layer: usize) -> Project {
    let b = board_mut(&mut project);
    let outline = b.outline.clone();
    b.zones.push(Zone { id: format!("plane{layer}"), net: "GND".into(), layer, outline, ..Default::default() });
    project
}

/// The same with other widths and distances for everything.
pub fn with_rules(mut project: Project, track_width: f64, clearance: f64) -> Project {
    let rules = &mut board_mut(&mut project).rules;
    (rules.track_width, rules.clearance) = (track_width, clearance);
    project
}

pub fn board(p: &Project) -> &Board {
    p.board.as_ref().unwrap()
}

pub fn board_mut(p: &mut Project) -> &mut Board {
    p.board.as_mut().unwrap()
}

/// Open connections of the whole board.
pub fn open(p: &Project) -> usize {
    ratsnest(p, &netlist::netlist(p)).unrouted
}

/// Errors of the design rule check but those about open connections.
pub fn errors(report: &DrcReport) -> Vec<String> {
    report.issues.iter().filter(|i| i.severity == Severity::Error && i.code != "unrouted").map(|i| i.message.clone()).collect()
}

pub fn faults(p: &Project) -> Vec<String> {
    errors(&check(p))
}

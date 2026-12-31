//! Routed boards judged by KiCad: exported, poured and checked by `kicad-cli`, before and after.
//!
//! ```text
//! cargo test --release -p electura-autoroute --test kicad -- --ignored --nocapture
//! ```

mod common;

use common::*;
use electura_autoroute::{route, Options};
use electura_core::Project;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Command;

fn cli() -> PathBuf {
    std::env::var_os("KICAD_CLI").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli"))
}

/// What KiCad finds: the violations, and how many connections are open.
fn judge(project: &Project, name: &str) -> (Vec<String>, usize) {
    let dir = std::env::temp_dir().join("electura-kicad-tests").join("autoroute");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.kicad_pcb"));
    std::fs::write(&path, electura_kicad::export_board(project).expect("export")).unwrap();
    // The rules are not in the board file.
    let r = &board(project).rules;
    let class = |name: &str, clearance: f64, width: f64, priority: u32| json!({ "name": name, "clearance": clearance, "track_width": width, "via_diameter": r.via_diameter, "via_drill": r.via_drill, "priority": priority });
    // The exported board has KiCad's names for the nets.
    let names = electura_kicad::net_names::net_names(project);
    let mut classes = vec![class("Default", r.clearance, r.track_width, i32::MAX as u32)];
    let mut patterns = Vec::new();
    for (i, (name, c)) in r.classes.iter().enumerate() {
        classes.push(class(name, c.clearance.unwrap_or(r.clearance), c.track_width.unwrap_or(r.track_width), i as u32));
        patterns.extend(c.nets.iter().map(|net| json!({ "netclass": name, "pattern": names.get(net).unwrap_or(net) })));
    }
    let holes = r.hole_clearance.unwrap_or(0.25);
    let pro = json!({
        "board": { "design_settings": { "rules": {
            "min_clearance": 0.0, "min_copper_edge_clearance": r.edge_clearance, "min_hole_clearance": holes, "min_hole_to_hole": holes,
            "min_track_width": r.min_track_width, "min_through_hole_diameter": r.min_drill, "min_via_annular_width": r.min_annular_ring,
            "min_via_diameter": 0.4, "min_resolved_spokes": 1, "min_silk_clearance": 0.0
        } } },
        "net_settings": { "classes": classes, "netclass_patterns": patterns, "meta": { "version": 4 } },
        "meta": { "filename": format!("{name}.kicad_pro"), "version": 3 }
    });
    std::fs::write(dir.join(format!("{name}.kicad_pro")), pro.to_string()).unwrap();
    let report = dir.join(format!("{name}.json"));
    let out = Command::new(cli()).args(["pcb", "drc", "--severity-all", "--format", "json", "--refill-zones", "--save-board", "-o"]).arg(&report).arg(&path).output().expect("run kicad-cli");
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let found: Value = serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    // The footprints are generated, not from KiCad's library.
    let own = |v: &&Value| !v["type"].as_str().unwrap_or("").starts_with("lib_footprint");
    let text = |v: &Value| {
        let items: Vec<String> = v["items"].as_array().into_iter().flatten().map(|i| format!("{} @ {:.2},{:.2}", i["description"].as_str().unwrap_or(""), i["pos"]["x"].as_f64().unwrap_or(0.0), i["pos"]["y"].as_f64().unwrap_or(0.0))).collect();
        format!("{} {}: {} | {}", v["severity"].as_str().unwrap_or(""), v["type"].as_str().unwrap_or(""), v["description"].as_str().unwrap_or(""), items.join(" | "))
    };
    (found["violations"].as_array().into_iter().flatten().filter(own).map(text).collect(), found["unconnected_items"].as_array().map_or(0, Vec::len))
}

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

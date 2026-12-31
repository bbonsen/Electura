//! Keeping the board in step with the schematic.

mod board_common;

use board_common::*;
use electura_core::board::sync;
use electura_core::*;

fn none(_: &str) -> Option<Footprint> {
    None
}

fn refs(project: &Project) -> Vec<&str> {
    project.board.as_ref().expect("board").components.iter().map(|c| c.reference.as_str()).collect()
}

fn comp<'a>(project: &'a Project, reference: &str) -> &'a BoardComponent {
    project.board.as_ref().expect("board").components.iter().find(|c| c.reference == reference).expect("component on the board")
}

/// A schematic of three parts and no board at all.
fn schematic() -> Design {
    let mut d = Design::new();
    d.project.board = None;
    d.part("R1", "R", &[("1", "A"), ("2", "B")]);
    d.part("R2", "R", &[("1", "B"), ("2", "GND")]);
    d.part("J1", "TH", &[("1", "A"), ("2", "GND")]);
    d
}

#[test]
fn first_sync_creates_the_board() {
    let mut d = schematic();
    let report = sync(&mut d.project, &none);
    assert_eq!(report.added, ["J1", "R1", "R2"]);
    assert!(report.removed.is_empty() && report.changed.is_empty());
    let board = d.project.board.as_ref().expect("a board is created");
    assert_eq!(board.outline.len(), 4, "a first rectangular outline");
    assert_eq!(board.stackup.copper.len(), 2);
    // New components wait below the outline, clear of each other.
    let bottom = board.outline.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
    for c in &board.components {
        assert!(c.y > bottom, "{} is parked below the board", c.reference);
        assert!(!c.source.is_empty(), "{} remembers its schematic part", c.reference);
    }
    let report = d.drc();
    assert!(of(&report, "component-overlap").is_empty(), "parked components do not overlap");
}

#[test]
fn second_sync_changes_nothing() {
    let mut d = schematic();
    sync(&mut d.project, &none);
    let before = d.project.clone();
    let report = sync(&mut d.project, &none);
    assert_eq!(report, Default::default());
    assert_eq!(d.project, before);
}

#[test]
fn parts_without_a_usable_footprint_are_reported_not_placed() {
    let mut d = schematic();
    d.part("C1", "", &[("1", "A"), ("2", "GND")]);
    d.part("U1", "Nowhere:Unknown", &[("1", "A")]);
    d.part("R?", "R", &[("1", "A"), ("2", "B")]);
    let report = sync(&mut d.project, &none);
    assert_eq!(report.without_footprint, ["C1"]);
    assert_eq!(report.unknown_footprint, [["U1".to_string(), "Nowhere:Unknown".to_string()]]);
    assert_eq!(report.unannotated, 1);
    assert_eq!(refs(&d.project), ["J1", "R1", "R2"]);
}

#[test]
fn the_resolver_supplies_missing_footprints() {
    let mut d = schematic();
    d.part("U1", "Std:Thing", &[("1", "A")]);
    let resolve = |name: &str| (name == "Std:Thing").then(|| Footprint { id: "other".into(), pads: vec![smd("1", 0.0, 0.0, 1.0, 1.0)], ..Default::default() });
    let report = sync(&mut d.project, &resolve);
    assert!(report.unknown_footprint.is_empty());
    assert!(report.added.contains(&"U1".to_string()));
    let fp = d.project.footprints.get("Std:Thing").expect("the footprint is now part of the project");
    assert_eq!(fp.id, "Std:Thing", "stored under the name the schematic uses");
}

#[test]
fn placement_tracks_and_locks_survive() {
    let mut d = schematic();
    sync(&mut d.project, &none);
    {
        let board = d.board();
        let r1 = board.components.iter_mut().find(|c| c.reference == "R1").expect("R1");
        (r1.x, r1.y, r1.rot, r1.locked) = (12.0, 9.0, 90.0, true);
    }
    d.track("A", 0, 0.25, &[[12.0, 8.2], [20.0, 8.2]]);
    d.part("R3", "R", &[("1", "A"), ("2", "B")]);
    let report = sync(&mut d.project, &none);
    assert_eq!(report.added, ["R3"]);
    let r1 = comp(&d.project, "R1");
    assert_eq!((r1.x, r1.y, r1.rot, r1.locked), (12.0, 9.0, 90.0, true));
    assert_eq!(d.board().tracks.len(), 1);
}

#[test]
fn renumbering_keeps_the_place() {
    let mut d = schematic();
    sync(&mut d.project, &none);
    {
        let r2 = d.board().components.iter_mut().find(|c| c.reference == "R2").expect("R2");
        (r2.x, r2.y) = (30.0, 20.0);
    }
    // R2 becomes R7 in the schematic: the same part, another number.
    let part = d.project.sheets[0].parts.iter_mut().find(|p| p.reference == "R2").expect("part");
    part.reference = "R7".into();
    let report = sync(&mut d.project, &none);
    assert_eq!(report.changed, ["R7"]);
    assert!(report.added.is_empty() && report.removed.is_empty());
    let r7 = comp(&d.project, "R7");
    assert_eq!((r7.x, r7.y), (30.0, 20.0));
}

#[test]
fn removed_parts_leave_and_footprint_changes_follow() {
    let mut d = schematic();
    sync(&mut d.project, &none);
    d.project.sheets[0].parts.retain(|p| p.reference != "R2");
    let j1 = d.project.sheets[0].parts.iter_mut().find(|p| p.reference == "J1").expect("part");
    j1.props.insert("footprint".into(), "R".into());
    let report = sync(&mut d.project, &none);
    assert_eq!(report.removed, ["R2"]);
    assert_eq!(report.changed, ["J1"]);
    assert_eq!(comp(&d.project, "J1").footprint, "R");
    assert_eq!(refs(&d.project).len(), 2);
}

#[test]
fn what_a_layout_leaves_out_stays_out_and_is_no_finding() {
    let mut d = schematic();
    sync(&mut d.project, &none);
    let source = comp(&d.project, "R2").source.clone();
    let codes = |d: &Design, code: &str| d.drc().issues.iter().filter(|i| i.code == code).map(|i| i.message.clone()).collect::<Vec<_>>();
    let open = codes(&d, "unrouted").len();

    // Gone without having been left out: that is reported.
    d.board().components.retain(|c| c.reference != "R2");
    assert_eq!(codes(&d, "not-placed").len(), 1);

    d.board().omitted = vec![source];
    assert!(codes(&d, "not-placed").is_empty());
    assert_eq!(sync(&mut d.project, &none), Default::default(), "it does not come back");
    assert!(codes(&d, "unrouted").len() < open && codes(&d, "unrouted").iter().all(|m| !m.contains("R2")));
    let fitted: Vec<_> = netlist::netlist(&d.project).components.into_iter().filter(|c| !c.dnp).map(|c| c.reference).collect();
    assert_eq!(fitted, ["J1", "R1"], "nor is it on the parts list");

    d.board().omitted.clear();
    assert_eq!(sync(&mut d.project, &none).added, ["R2"]);
    // Left out while it is still there: the next update takes it off.
    d.board().omitted = vec![comp(&d.project, "R2").source.clone()];
    assert_eq!(sync(&mut d.project, &none).removed, ["R2"]);
}

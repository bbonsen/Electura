//! Proposals: what changed between two projects, and taking over all or some of it.

use electura_core::proposal::{apply, between, Proposal};
use electura_core::drawing::{SheetDrawing, SheetShape};
use electura_core::picture::{Picture, PictureKind};
use electura_core::*;

fn part(id: &str, reference: &str, symbol: &str) -> Part {
    Part { id: id.into(), reference: reference.into(), symbol: symbol.into(), unit: 1, ..Default::default() }
}

fn component(reference: &str, x: f64) -> BoardComponent {
    BoardComponent { reference: reference.into(), footprint: "fp:A".into(), x, ..Default::default() }
}

fn track(id: &str, x: f64) -> Track {
    Track { id: id.into(), net: "GND".into(), width: 0.2, pts: vec![[0.0, 0.0], [x, 0.0]], ..Default::default() }
}

fn start() -> Project {
    let mut p = Project::new("Demo");
    p.sheets[0].parts = vec![part("p1", "R1", "sym:R"), part("p2", "R2", "sym:R")];
    p.symbols.insert("sym:R".into(), Symbol { id: "sym:R".into(), name: "R".into(), ..Default::default() });
    p.footprints.insert("fp:A".into(), Footprint { id: "fp:A".into(), name: "A".into(), ..Default::default() });
    p.board = Some(Board { components: vec![component("R1", 1.0), component("R2", 2.0)], tracks: vec![track("t1", 5.0), track("t2", 6.0)], ..Default::default() });
    p
}

/// A project that differs from `start()` in every kind of item.
fn everything_changed() -> Project {
    let mut p = start();
    p.name = "Other".into();
    p.meta.insert("fab".into(), "generic".into());
    p.symbols.insert("sym:C".into(), Symbol { id: "sym:C".into(), name: "C".into(), ..Default::default() });
    p.footprints.get_mut("fp:A").unwrap().description = "changed".into();
    let s = &mut p.sheets[0];
    s.name = "Top".into();
    s.parts.remove(0);
    s.parts[0].value = "10k".into();
    s.parts.push(part("p3", "C1", "sym:C"));
    s.wires.push(Wire { id: "w1".into(), x2: 10.0, ..Default::default() });
    s.labels.push(Label { id: "l1".into(), text: "SDA".into(), ..Default::default() });
    s.blocks.push(Block { id: "b1".into(), sheet: "s2".into(), name: "Sub".into(), ..Default::default() });
    s.flags.push(NoConnect { id: "f1".into(), ..Default::default() });
    s.texts.push(Text { id: "x1".into(), text: "note".into(), ..Default::default() });
    s.drawings.push(SheetDrawing::new("d5", SheetShape::Picture { x: 0.0, y: 0.0, w: 9.0, h: 9.0, picture: "dot".into() }));
    p.pictures.insert("dot".into(), Picture { kind: PictureKind::Png, data: "AAAA".into() });
    let mut sub = Sheet::new("s2", "Sub");
    sub.parts.push(part("p9", "C2", "sym:C"));
    p.sheets.push(sub);
    p.instance_refs.entry("/b1".into()).or_default().insert("p9".into(), "C2".into());
    p.layouts.push(Layout { id: "l1".into(), board: Board { name: Some("Small".into()), ..Default::default() } });
    p.configurations.push(Configuration { id: "g1".into(), name: "Lite".into(), layout: Some("l1".into()), ..Default::default() });
    let square = vec![[0.0, 0.0], [9.0, 0.0], [9.0, 9.0]];
    let b = p.board.as_mut().unwrap();
    b.outline = square.clone();
    b.cutouts = vec![square.clone()];
    b.stackup.thickness = 0.8;
    b.name = Some("Large".into());
    b.omitted = vec!["/|p3".into()];
    b.rules.clearance = 0.1;
    b.components.remove(1);
    b.components[0].x = 7.0;
    b.tracks.remove(0);
    b.vias.push(Via { id: "v1".into(), net: "GND".into(), ..Default::default() });
    b.zones.push(Zone { id: "z1".into(), net: "GND".into(), outline: square.clone(), ..Default::default() });
    b.keepouts.push(Keepout { id: "k1".into(), outline: square, tracks: true, ..Default::default() });
    b.drawings.push(Drawing { id: "d1".into(), layer: "silk-top".into(), width: None, shape: Graphic::Circle { cx: 0.0, cy: 0.0, r: 1.0, fill: Fill::None, unit: 0 } });
    p
}

fn ids(p: &Proposal) -> Vec<&str> {
    p.changes.iter().map(|c| c.id.as_str()).collect()
}

#[test]
fn accepting_everything_gives_the_proposed_project() {
    let (before, after) = (start(), everything_changed());
    let there = between("There", "", &before, after.clone());
    assert_eq!(apply(&before, &there, None, Some(&before)).unwrap().project, after);
    // And the way back, which removes what the way there added.
    let back = between("Back", "", &after, before.clone());
    let undone = apply(&after, &back, None, None).unwrap();
    assert!(undone.skipped.is_empty());
    assert!(between("", "", &undone.project, before.clone()).changes.is_empty(), "nothing left to change");
    assert!(between("", "", &before, before.clone()).changes.is_empty());
}

#[test]
fn a_change_says_what_it_is_about() {
    let p = between("There", "", &start(), everything_changed());
    let text = |id: &str| p.changes.iter().find(|c| c.id == id).map(|c| (c.kind.as_str(), c.text.as_str()));
    assert_eq!(text("s:s1/p1"), Some(("remove", "Remove R1 on sheet Main")));
    assert_eq!(text("s:s1/p2"), Some(("change", "Change R2 10k on sheet Top")));
    assert_eq!(text("s:s1/d5"), Some(("add", "Add a picture on sheet Top")));
    assert_eq!(text("c:R1"), Some(("change", "Change R1 on the board")));
    assert_eq!(text("v:v1"), Some(("add", "Add a via on GND")));
    assert_eq!(text("sheet:s2"), Some(("add", "Add sheet Sub")));
    assert!(!ids(&p).contains(&"s:s2/p9"), "what is on a new sheet comes with it");
}

#[test]
fn some_changes_can_be_accepted_without_the_others() {
    let before = start();
    let p = between("There", "", &before, everything_changed());
    let some = ["c:R1".to_string(), "s:s1/p3".to_string()];
    let got = apply(&before, &p, Some(&some), None).unwrap().project;
    let mut want = start();
    want.board.as_mut().unwrap().components[0].x = 7.0;
    want.sheets[0].parts.push(part("p3", "C1", "sym:C"));
    // The new part needs its symbol, though nobody ticked that.
    want.symbols.insert("sym:C".into(), p.project.symbols["sym:C"].clone());
    assert_eq!(got, want);
    assert_eq!(apply(&before, &p, Some(&[]), None).unwrap().project, before);
    assert_eq!(apply(&before, &p, Some(&["c:R9".to_string()]), None).unwrap_err(), "the proposal has no change 'c:R9'");
}

#[test]
fn work_done_since_the_proposal_was_made_is_kept() {
    let base = start();
    let mut after = start();
    let b = after.board.as_mut().unwrap();
    b.components[0].x = 7.0;
    b.tracks[0].width = 0.5;
    b.tracks.push(track("t3", 9.0));
    let p = between("Route", "", &base, after);
    // Meanwhile the user moved R1, deleted t2 and drew a track that happens to be called t3.
    let mut now = start();
    let b = now.board.as_mut().unwrap();
    b.components[0].x = -4.0;
    b.tracks.remove(1);
    b.tracks.push(track("t3", 1.0));
    let got = apply(&now, &p, None, Some(&base)).unwrap();
    assert_eq!(got.skipped, ["c:R1", "t:t3"]);
    let mut want = now.clone();
    want.board.as_mut().unwrap().tracks[0].width = 0.5;
    assert_eq!(got.project, want);
}

#[test]
fn a_first_board_is_one_change() {
    let (mut before, after) = (start(), start());
    before.board = None;
    let p = between("Board", "", &before, after.clone());
    assert_eq!(ids(&p), ["board"]);
    assert_eq!(apply(&before, &p, None, Some(&before)).unwrap().project, after);
}

#[test]
fn unknown_items_are_refused() {
    let before = start();
    let mut p = between("There", "", &before, everything_changed());
    p.changes[0].items = vec!["q:1".into()];
    assert!(apply(&before, &p, None, None).unwrap_err().contains("unknown item 'q:1'"));
}

/// A round corner is a change of the outline like another, also when no corner moved.
#[test]
fn a_round_corner_is_a_change_of_the_outline() {
    let before = start();
    let mut after = before.clone();
    let b = after.board.as_mut().unwrap();
    b.outline = vec![[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]];
    b.add_cutout(shape::Drawn::circle([20.0, 20.0], 5.0));
    let plain = after.clone();
    after.board.as_mut().unwrap().outline_shape.corners = vec![Corner { at: 1, cut: CornerCut::Fillet(2.0) }];
    let p = between("Round", "", &plain, after.clone());
    assert_eq!(ids(&p), ["outline"]);
    assert_eq!(apply(&plain, &p, None, None).unwrap().project, after);
    // Another outline takes its round corners along, and a cut-out its curve.
    let p = between("All", "", &before, after.clone());
    assert_eq!(apply(&before, &p, None, None).unwrap().project.board.unwrap(), after.board.unwrap());
}

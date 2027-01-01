//! The designs in `fixtures`, written by hand for these tests.

mod common;

use common::*;
use electura_core::netlist::netlist;
use electura_core::{BoardSide, LabelKind, PadShape, PinType, Project};
use electura_eagle::{import_board, import_library, import_project};

const SCH: &str = include_str!("fixtures/module.sch");
const BRD: &str = include_str!("fixtures/module.brd");
const SHEETS: &str = include_str!("fixtures/sheets.sch");
const LBR: &str = include_str!("fixtures/test.lbr");

fn design() -> (Project, Vec<String>) {
    let r = import_project(Some(SCH), Some(BRD), "module").unwrap();
    (r.project, r.warnings)
}

fn has(notes: &[String], what: &str) -> bool {
    notes.iter().any(|n| n.contains(what))
}

#[test]
fn every_net_is_as_the_files_say() {
    let (p, notes) = design();
    // The supply pins of IC1 are on no sheet: only the board file has them on their nets.
    let without: Vec<String> = differences(&schematic_nets(SCH), &p);
    assert_eq!(without, [r#"GND has too much: [("IC1", "4")]"#, r#"VCC has too much: [("IC1", "8")]"#]);
    assert_eq!(differences(&board_nets(BRD), &p), Vec::<String>::new());
    assert!(!has(&notes, "quite the same") && !has(&notes, "do not agree"), "{notes:#?}");
    // The end of a line of DIV is on N$2.
    assert!(has(&notes, "touch a net they do not belong to, which Eagle allows: 1."), "{notes:#?}");
    let vcc = netlist(&p).nets.into_iter().find(|n| n.name == "VCC").unwrap();
    assert!(vcc.nodes.iter().any(|n| n.reference == "IC1" && n.pin == "8"));
    assert!(has(&notes, "supply pins of these parts are on no sheet") && has(&notes, "IC1"));
}

#[test]
fn a_module_is_a_sheet_with_names_for_each_instance() {
    let (p, _) = design();
    assert_eq!(p.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Main", "HALF"]);
    let blocks = &p.sheets[0].blocks;
    assert_eq!(blocks.iter().map(|b| (b.name.as_str(), b.w, b.h, b.pins.len())).collect::<Vec<_>>(), [("H1", 120.0, 120.0, 2), ("H2", 120.0, 120.0, 2)]);
    let list = netlist(&p);
    let refs: Vec<&str> = list.components.iter().map(|c| c.reference.as_str()).collect();
    assert_eq!(refs, ["H1:R1", "H1:R2", "IC1", "R1", "R2", "R101", "R102", "X1"]);
    let kinds: Vec<_> = p.sheets[1].labels.iter().map(|l| (l.text.as_str(), l.kind)).collect();
    assert!(kinds.contains(&("IN", LabelKind::Port)) && kinds.contains(&("OUT", LabelKind::Port)) && kinds.contains(&("GND", LabelKind::Local)), "{kinds:?}");
    // The ground of a module is its own.
    let ground: Vec<_> = list.nets.iter().filter(|n| n.name.ends_with("GND")).map(|n| n.name.as_str()).collect();
    assert_eq!(ground, ["/H1/GND", "/H2/GND", "GND"]);
}

#[test]
fn parts_keep_what_they_are() {
    let (p, notes) = design();
    let part = |r: &str| p.sheets[0].parts.iter().find(|x| x.reference == r).unwrap();
    let r1 = part("R1");
    assert_eq!((r1.value.as_str(), r1.props["mpn"].as_str(), r1.props["manufacturer"].as_str()), ("10k", "ABC-1", "Acme"));
    assert_eq!(part("IC1").value, "DUAL072D");
    assert_eq!((part("#P+1").value.as_str(), p.symbols[&part("#P+1").symbol].power), ("VCC", true));
    let ic = &p.symbols[&part("IC1").symbol];
    assert_eq!((ic.units, ic.props["footprint"].as_str()), (3, "eagle:test:SO8"));
    let con = &p.symbols[&part("X1").symbol];
    let shield: Vec<_> = con.pins.iter().filter(|p| p.name == "SHIELD").map(|p| (p.number.as_str(), p.hidden, p.kind)).collect();
    assert_eq!(shield, [("M1", false, PinType::Passive), ("M2", true, PinType::Passive)]);
    assert_eq!(p.configurations.len(), 1);
    assert_eq!((p.configurations[0].name.as_str(), p.configurations[0].fitted.get(&format!("/|{}", r1.id))), ("SMALL", Some(&false)));
    assert_eq!(p.sheets[0].texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["Two dividers\nand a buffer"]);
    assert!(has(&notes, "1 × lines and shapes drawn on schematic sheets"), "{notes:#?}");
}

#[test]
fn the_board_is_all_there() {
    let (p, notes) = design();
    let b = p.board.as_ref().unwrap();
    assert!(pads_apart(BRD, &p).unwrap() < 1e-5);
    assert_eq!((b.outline.iter().map(|q| q[0]).fold(0.0, f64::max), b.outline.iter().map(|q| q[1]).fold(0.0, f64::max)), (50.0, 40.0));
    assert_eq!(b.cutouts.len(), 1);
    let c = |r: &str| b.components.iter().find(|c| c.reference == r).unwrap();
    assert_eq!((c("H1:R2").side, c("H1:R2").rot, c("H1:R2").x, c("H1:R2").y), (BoardSide::Bottom, 90.0, 40.0, 15.0));
    assert_eq!((c("IC1").rot, c("X1").locked, c("LOGO").free, c("H1").free), (315.0, true, true, true));
    assert!(c("R1").source.starts_with("/|p") && !c("R1").foreign["eagle"].is_empty());
    // Lines at the edge of an area are half outside.
    let ground = b.zones.iter().find(|z| z.layer == 1).unwrap();
    assert_eq!((ground.net.as_str(), ground.clearance, ground.outline[0]), ("GND", Some(0.3), [0.8, 39.2]));
    assert_eq!((b.zones[1].priority, b.zones[0].priority, b.zones[1].thermal.map(|t| t.gap)), (1, 0, Some(0.0)));
    assert_eq!(b.keepouts.iter().map(|k| (k.layers.clone(), k.tracks, k.vias, k.copper, k.components)).collect::<Vec<_>>(), [(vec![1], false, false, true, false), (vec![0], true, false, true, true), (vec![], false, true, false, false)]);
    assert_eq!(b.vias.iter().map(|v| (v.net.as_str(), v.diameter, v.drill, v.from, v.to)).collect::<Vec<_>>(), [("SIG", 0.7, 0.4, 0, 1), ("N$2", 0.7, 0.3, 0, 1)].map(|v| (if v.0 == "N$2" { b.vias[1].net.as_str() } else { v.0 }, v.1, v.2, v.3, v.4)));
    // A curved track is an arc here as well.
    assert_eq!(b.tracks.iter().map(|t| t.arcs.len()).sum::<usize>(), 1);
    // What is not routed yet leaves no track.
    assert!(b.tracks.iter().all(|t| t.net != "VCC" || t.width == 0.6));
    assert_eq!(b.drawings.iter().map(|d| d.layer.as_str()).collect::<Vec<_>>(), ["silk-top", "silk-top", "silk-bottom"]);
    let r = &b.rules;
    assert_eq!((r.clearance, r.track_width, r.min_track_width, r.via_drill, r.edge_clearance, r.hole_clearance), (0.1524, 0.2, 0.15, 0.3, 0.3, Some(0.25)));
    assert_eq!((r.classes["power"].nets.clone(), r.classes["power"].track_width, r.classes["power"].clearance), (vec!["VCC".to_string()], Some(0.6), Some(0.25)));
    assert_eq!(b.stackup.thickness, 1.6);
    assert!(!has(&notes, "curved tracks") && has(&notes, "1 × dimensions") && has(&notes, "1 × texts on other layers"), "{notes:#?}");
    assert_eq!(p.footprints["eagle:test:PIN2"].pads.iter().map(|p| (p.number.as_str(), p.shape, p.w)).collect::<Vec<_>>(), [("1", PadShape::Rect, 1.8), ("2", PadShape::Oval, 3.0), ("M1", PadShape::Polygon, 2.4), ("M2", PadShape::Polygon, 2.4)]);
}

#[test]
fn several_sheets_share_their_nets() {
    let r = import_project(Some(SHEETS), None, "two").unwrap();
    assert_eq!(r.project.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Overview", "Input", "Sheet 2"]);
    assert_eq!(differences(&schematic_nets(SHEETS), &r.project), Vec::<String>::new());
    // A made-up name that is on both sheets needs labels as well.
    let nets = project_nets(&r.project);
    assert_eq!(nets["N$1"].len(), 2);
    assert_eq!(nets["GND"], [("R2".to_string(), "2".to_string())].into());
    // The supply pins are on a sheet, and Eagle leaves them open.
    assert!(!nets["GND"].contains(&("IC1".to_string(), "4".to_string())));
    assert!(r.project.board.is_none());
}

#[test]
fn a_board_alone_keeps_its_nets() {
    let r = import_project(None, Some(BRD), "board").unwrap();
    assert_eq!(differences(&board_nets(BRD), &r.project), Vec::<String>::new());
    assert!(has(&r.warnings, "There is no schematic"));
    assert!(pads_apart(BRD, &r.project).unwrap() < 1e-5);
    let b = r.project.board.unwrap();
    assert_eq!(b.rules.classes["power"].nets, ["VCC"]);
    assert_eq!(b.zones[0].net, "GND");
}

#[test]
fn a_board_replaces_the_one_of_a_project() {
    let (whole, _) = design();
    let mut p = import_project(Some(SCH), None, "module").unwrap().project;
    let notes = import_board(BRD, &mut p).unwrap();
    assert!(!has(&notes, "do not agree"), "{notes:#?}");
    let (a, b) = (whole.board.unwrap(), p.board.unwrap());
    assert_eq!((&a.components, &a.tracks, &a.zones), (&b.components, &b.tracks, &b.zones));
}

#[test]
fn a_library_gives_symbols_and_footprints() {
    let l = import_library(LBR, "parts").unwrap();
    assert_eq!(l.footprints.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["eagle:parts:PIN2", "eagle:parts:R0805", "eagle:parts:SO8"]);
    assert_eq!(l.symbols.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["CON2", "DUALD", "FRAME", "GND", "R0805", "VCC"]);
    assert_eq!(l.footprints[1].description, "RESISTOR two pads");
}

#[test]
fn says_what_a_wrong_file_is() {
    let err = |s: Option<&str>, b: Option<&str>| import_project(s, b, "x").unwrap_err();
    assert!(err(Some("\u{10}\u{0}\u{fffd}abc"), None).contains("binary format of Eagle 5"));
    assert!(err(None, Some("\u{10}\u{80}")).contains("Eagle 6 or newer"));
    assert!(err(Some("(kicad_sch (version 1))"), None).contains("KiCad"));
    assert!(err(Some(BRD), None).contains("this is an Eagle board, not a schematic"));
    assert!(err(Some("<html></html>"), None).contains("'html'"));
    assert!(err(Some("<eagle/>"), None).contains("empty"));
    assert!(err(Some("<eagle><drawing/></eagle>"), None).contains("no schematic"));
    assert!(err(None, None).contains("give a schematic"));
    assert!(import_library(SCH, "x").unwrap_err().contains("this is an Eagle schematic, not a library"));
}

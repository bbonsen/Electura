//! Files for Altium, read back by the importer here. No Altium has seen them.

mod common;
#[path = "../../electura-kicad/tests/common/mod.rs"]
mod kicad;

use common::pads::{difference, pads};
use electura_altium::{export_project, import_project, File, ImportResult};
use electura_core::{Project, Thermal};
use kicad::board_fixture::{asym3, free_form, odd, routed_project};

fn there_and_back(p: &Project) -> (Vec<String>, ImportResult) {
    let out = export_project(p, &|_| None);
    let files: Vec<File> = out.files.iter().map(|(n, d)| File { name: n, data: d }).collect();
    (out.warnings, import_project(&files, None).unwrap_or_else(|e| panic!("{e}")))
}

/// A board with every part on it: it says what the parts of sheets are called that are shown several times.
fn with_board(mut p: Project) -> Project {
    let fp = asym3();
    for part in p.sheets.iter_mut().flat_map(|s| &mut s.parts) {
        part.props.insert("footprint".into(), fp.id.clone());
    }
    p.footprints.insert(fp.id.clone(), fp);
    electura_core::board::sync(&mut p, &|_| None);
    p
}

#[test]
fn sheets_come_back_with_the_same_nets() {
    let (project, expected) = kicad::handmade_project();
    let (_, back) = there_and_back(&with_board(project));
    let got = kicad::electura_groups(&back.project, 1);
    assert_eq!(kicad::group_difference(&expected, &got), "", "{:#?}", back.warnings);
    assert_eq!(back.project.sheets.len(), 2);
}

#[test]
fn examples_come_back_with_the_same_nets() {
    for name in ["blinky", "configurations"] {
        let path = format!("{}/../../ui/examples/{name}.electura", env!("CARGO_MANIFEST_DIR"));
        let project: Project = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let project = with_board(project);
        let (_, back) = there_and_back(&project);
        let (a, b) = (kicad::electura_groups(&project, 1), kicad::electura_groups(&back.project, 1));
        assert_eq!(kicad::group_difference(&a, &b), "", "{name}: {:#?}", back.warnings);
        assert_eq!(difference(&pads(&project), &pads(&back.project), 1e-3, true), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn boards_come_back() {
    for layers in [2, 4] {
        let mut project = routed_project("Board", &[asym3(), odd(), free_form()], layers);
        let b = project.board.as_mut().unwrap();
        if let Some(z) = b.zones.first_mut() {
            (z.clearance, z.thermal) = (Some(0.35), Some(Thermal { gap: 0.4, bridge: 0.6 }));
        }
        let (_, back) = there_and_back(&project);
        assert_eq!(difference(&pads(&project), &pads(&back.project), 1e-3, true), Vec::<String>::new(), "{:#?}", back.warnings);
        let (a, b) = (project.board.as_ref().unwrap(), back.project.board.as_ref().unwrap());
        assert_eq!((a.vias.len(), a.zones.len(), a.stackup.copper.len()), (b.vias.len(), b.zones.len(), b.stackup.copper.len()));
        assert!((a.stackup.thickness - b.stackup.thickness).abs() < 1e-3);
        assert!((a.rules.clearance - b.rules.clearance).abs() < 1e-4 && (a.rules.via_diameter - b.rules.via_diameter).abs() < 1e-4);
        for (x, y) in a.components.iter().zip(&b.components) {
            assert_eq!((&x.reference, x.side, x.locked), (&y.reference, y.side, y.locked));
            assert!((x.rot - y.rot).rem_euclid(360.0) < 1e-3, "{}: {} {}", x.reference, x.rot, y.rot);
        }
        let mut length = [0.0; 2];
        for (n, b) in [a, b].iter().enumerate() {
            length[n] = b.tracks.iter().flat_map(|t| t.pts.windows(2)).map(|w| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1])).sum();
        }
        assert!((length[0] - length[1]).abs() < 1e-2, "{length:?}");
        if !a.zones.is_empty() {
            let special = b.zones.iter().find(|z| z.clearance.is_some()).expect("the zone with rules of its own");
            assert!((special.clearance.unwrap() - 0.35).abs() < 1e-3 && (special.thermal.unwrap().bridge - 0.6).abs() < 1e-3);
        }
        // As many footprints as before: turning and mirroring did not make new ones.
        assert_eq!(back.project.footprints.len(), project.footprints.len(), "{:?}", back.project.footprints.keys());
    }
}

#[test]
fn further_boards_are_further_layouts() {
    let path = format!("{}/../../ui/examples/configurations.electura", env!("CARGO_MANIFEST_DIR"));
    let project: Project = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let (told, back) = there_and_back(&project);
    let show = |p: &Project| p.configurations.iter().map(|c| (c.name.clone(), c.layout.clone(), c.fitted.values().filter(|f| !**f).count())).collect::<Vec<_>>();
    assert_eq!(show(&project)[..2], show(&back.project)[..2]);
    assert_eq!(show(&back.project)[2].2, show(&project)[2].2, "what is not fitted");
    // The third uses the second board too, which Altium cannot say: both ways this is told.
    assert!(told.iter().any(|w| w.contains("Small, no lights")) && back.warnings.iter().any(|w| w.contains("2 boards")), "{told:?} {:?}", back.warnings);
}

//! A project that goes to Eagle and comes back is the same project.

mod common;

use common::*;
use electura_core::Project;
use electura_eagle::{export_library, export_project, import_library, import_project};

const SCH: &str = include_str!("fixtures/module.sch");
const BRD: &str = include_str!("fixtures/module.brd");
const SHEETS: &str = include_str!("fixtures/sheets.sch");
const LBR: &str = include_str!("fixtures/test.lbr");

fn there_and_back(p: &Project) -> (Project, Vec<String>, Vec<String>) {
    let out = export_project(p, &electura_footprints::generate);
    let text = |end: &str| out.files.iter().find(|(n, _)| n.ends_with(end)).map(|(_, t)| t.as_str());
    let back = import_project(text(".sch"), text(".brd"), &p.name).unwrap();
    (back.project, out.warnings, back.warnings)
}

#[test]
fn a_project_with_modules_comes_back_the_same() {
    let p = import_project(Some(SCH), Some(BRD), "module").unwrap().project;
    let (q, _, notes) = there_and_back(&p);
    assert_eq!(changes(&p, &q), Vec::<String>::new());
    assert!(!notes.iter().any(|n| n.contains("do not agree") || n.contains("quite the same")), "{notes:#?}");
}

#[test]
fn what_is_written_does_not_change_the_second_time() {
    let p = import_project(Some(SCH), Some(BRD), "module").unwrap().project;
    let first = export_project(&p, &|_| None).files;
    let (q, ..) = there_and_back(&p);
    let second = export_project(&q, &|_| None).files;
    for ((name, a), (_, b)) in first.iter().zip(&second) {
        let other: Vec<_> = a.lines().zip(b.lines()).filter(|(a, b)| a != b).take(5).collect();
        assert!(other.is_empty() && a.lines().count() == b.lines().count(), "{name}: {other:#?}");
    }
}

#[test]
fn several_sheets_come_back_the_same() {
    let p = import_project(Some(SHEETS), None, "sheets").unwrap().project;
    let (q, ..) = there_and_back(&p);
    assert_eq!(changes(&p, &q), Vec::<String>::new());
    assert_eq!(p.sheets.iter().map(|s| &s.name).collect::<Vec<_>>(), q.sheets.iter().map(|s| &s.name).collect::<Vec<_>>());
}

#[test]
fn a_library_comes_back_the_same() {
    let l = import_library(LBR, "parts").unwrap();
    let (text, notes) = export_library(&l.symbols, &l.footprints);
    let back = import_library(&text, "parts").unwrap();
    // A package without them got texts for its name and value: those are only for Eagle.
    let without = |l: &[electura_core::Footprint]| l.iter().cloned().map(|f| electura_core::Footprint { foreign: Default::default(), ..f }).collect::<Vec<_>>();
    assert_eq!(without(&l.footprints), without(&back.footprints));
    assert_eq!(l.symbols, back.symbols);
    assert_eq!(export_library(&back.symbols, &back.footprints).0, text);
    assert!(notes.is_empty(), "{notes:#?}");
}

/// Eagle makes pads and vias larger when their ring is smaller than its rules say.
#[test]
fn small_rings_stay_small() {
    let mut p = import_project(Some(SCH), Some(BRD), "module").unwrap().project;
    p.board.as_mut().unwrap().foreign.clear();
    p.board.as_mut().unwrap().vias[0].diameter = 0.5;
    p.footprints.get_mut("eagle:test:PIN2").unwrap().pads[0].w = 1.2;
    p.footprints.get_mut("eagle:test:PIN2").unwrap().pads[0].h = 1.2;
    let (q, ..) = there_and_back(&p);
    assert!(q.board.as_ref().unwrap().vias.iter().any(|v| v.diameter == 0.5 && v.drill == 0.4));
    assert_eq!(q.footprints["eagle:test:PIN2"].pads, p.footprints["eagle:test:PIN2"].pads);
}

/// The designs that come with Electura, whose names, symbols and footprints are not from Eagle.
#[test]
fn projects_of_electura_come_back_the_same() {
    for (name, text) in [("blinky", include_str!("../../../ui/examples/blinky.electura")), ("configurations", include_str!("../../../ui/examples/configurations.electura"))] {
        let p: Project = serde_json::from_str(text).unwrap();
        let (q, said, notes) = there_and_back(&p);
        println!("{name}: {said:#?} {notes:#?}");
        assert_eq!(changes(&p, &q), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn order_numbers_get_the_names_eagle_users_know() {
    let mut p: Project = serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap();
    let part = p.sheets[0].parts.iter_mut().find(|q| !q.reference.starts_with('#')).unwrap();
    let (id, all) = (part.reference.clone(), [("mouser", "999-TEST"), ("digikey", "TEST-ND"), ("lcsc", "C1"), ("mpn", "TEST"), ("height", "1.75")]);
    part.props.extend(all.map(|(k, v)| (k.to_string(), v.to_string())));
    let sch = export_project(&p, &electura_footprints::generate).files.into_iter().find(|(n, _)| n.ends_with(".sch")).unwrap().1;
    assert!(sch.contains(r#"name="MOUSER" value="999-TEST""#) && sch.contains(r#"name="DIGIKEY" value="TEST-ND""#));
    // The names others give them mean the same.
    for text in [sch.clone(), sch.replace(r#""MOUSER""#, r#""Mouser_Part_Number""#).replace(r#""DIGIKEY""#, r#""DIGI-KEY_PN""#)] {
        let back = import_project(Some(&text), None, "blinky").unwrap().project;
        let part = back.sheets.iter().flat_map(|s| &s.parts).find(|q| q.reference == id).unwrap();
        for (k, v) in all {
            assert_eq!(part.props.get(k).map(String::as_str), Some(v), "{k}");
        }
    }
}

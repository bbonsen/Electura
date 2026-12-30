//! Configurations: seeing a project as one of them, and putting a changed layout back.

use electura_core::config::{resolve, store};
use electura_core::netlist::netlist;
use electura_core::*;
use std::collections::BTreeMap;

fn part(id: &str, reference: &str, dnp: bool) -> Part {
    Part { id: id.into(), reference: reference.into(), symbol: "sym:R".into(), unit: 1, dnp, ..Default::default() }
}

fn board(name: &str, x: f64) -> Board {
    let on = |reference: &str, source: &str| BoardComponent { reference: reference.into(), footprint: "fp:A".into(), x, source: source.into(), ..Default::default() };
    Board { name: Some(name.into()), components: vec![on("R1", "/|p1"), on("R2", "/|p2")], ..Default::default() }
}

fn config(id: &str, layout: Option<&str>, fitted: &[(&str, bool)]) -> Configuration {
    let fitted = fitted.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    Configuration { id: id.into(), name: id.to_uppercase(), layout: layout.map(Into::into), fitted }
}

/// R1 is fitted and R2 is not; sheet `s2` with one part is used twice, as R10 and R20.
fn project() -> Project {
    let mut p = Project::new("Two boards");
    p.symbols.insert("sym:R".into(), Symbol { id: "sym:R".into(), name: "R".into(), prefix: "R".into(), units: 1, ..Default::default() });
    p.sheets[0].parts = vec![part("p1", "R1", false), part("p2", "R2", true)];
    let block = |id: &str| Block { id: id.into(), sheet: "s2".into(), name: id.into(), ..Default::default() };
    p.sheets[0].blocks = vec![block("b1"), block("b2")];
    let mut sub = Sheet::new("s2", "Sub");
    sub.parts.push(part("p9", "R10", false));
    p.sheets.push(sub);
    p.instance_refs.insert("/b2".into(), BTreeMap::from([("p9".to_string(), "R20".to_string())]));
    p.board = Some(board("Large", 1.0));
    p.layouts = vec![Layout { id: "l1".into(), board: board("Small", 2.0) }, Layout { id: "l2".into(), board: board("Round", 3.0) }];
    p.configurations = vec![config("full", None, &[("/|p2", true)]), config("small", Some("l1"), &[("/b2|p9", false)]), config("lost", Some("l7"), &[])];
    p
}

fn fitted(p: &Project) -> Vec<String> {
    netlist(p).components.into_iter().filter(|c| !c.dnp).map(|c| c.reference).collect()
}

#[test]
fn a_configuration_brings_its_layout_and_its_fitting() {
    let p = project();
    assert_eq!(fitted(&p), ["R1", "R10", "R20"], "without a configuration the parts' own mark counts");

    let full = resolve(&p, "full").unwrap();
    assert_eq!(full.board, p.board);
    assert_eq!(fitted(&full), ["R1", "R2", "R10", "R20"]);

    let small = resolve(&p, "small").unwrap();
    assert_eq!(small.board.as_ref(), Some(&p.layouts[0].board));
    assert_eq!(fitted(&small), ["R1", "R10"], "only one use of the sheet goes without its part");
    assert_eq!(small.sheets, p.sheets, "the schematic is the same in all of them");
    let (a, b) = (netlist(&p), netlist(&small));
    assert_eq!(a.nets, b.nets);
    assert_eq!(a.components.len(), b.components.len(), "not fitted is not the same as gone");
}

#[test]
fn a_changed_layout_goes_back_to_its_place() {
    let p = project();
    for (id, at) in [("full", None), ("small", Some(0))] {
        let mut seen = resolve(&p, id).unwrap();
        assert_eq!(store(&p, id, seen.clone()).unwrap(), p, "nothing changed, nothing changes");
        seen.board.as_mut().unwrap().components[0].x = 42.0;
        seen.name = "Renamed".into();
        let mut expected = p.clone();
        expected.name = "Renamed".into();
        let board = at.map_or(expected.board.as_mut(), |i: usize| Some(&mut expected.layouts[i].board));
        board.unwrap().components[0].x = 42.0;
        assert_eq!(store(&p, id, seen).unwrap(), expected);
    }
}

#[test]
fn a_further_layout_does_not_need_a_first_one() {
    let mut p = project();
    p.board = None;
    let seen = resolve(&p, "small").unwrap();
    assert!(seen.board.is_some());
    assert_eq!(store(&p, "small", seen).unwrap(), p);
    assert!(resolve(&p, "full").unwrap().board.is_none());
}

#[test]
fn a_component_of_several_units_may_be_named_by_any_of_them() {
    let mut p = project();
    p.symbols.get_mut("sym:R").unwrap().units = 2;
    let mut second = part("p3", "R1", false);
    second.unit = 2;
    p.sheets[0].parts.push(second);
    for source in ["/|p1", "/|p3"] {
        p.configurations = vec![config("c", None, &[(source, false)])];
        assert_eq!(fitted(&resolve(&p, "c").unwrap()), ["R10", "R20"], "{source}");
    }
}

#[test]
fn what_does_not_exist_is_an_error_and_not_the_first_layout() {
    let p = project();
    assert_eq!(resolve(&p, "nope").unwrap_err(), "the project has no configuration 'nope'");
    assert_eq!(resolve(&p, "lost").unwrap_err(), "configuration 'LOST' uses layout 'l7', which the project does not have");
    let mut seen = resolve(&p, "small").unwrap();
    seen.board = None;
    assert!(store(&p, "small", seen).is_err());
}

#[test]
fn the_fitting_never_gets_into_a_file() {
    let seen = resolve(&project(), "small").unwrap();
    assert!(!seen.fitting.is_empty());
    assert!(serde_json::to_value(&seen).unwrap().get("fitting").is_none());
}

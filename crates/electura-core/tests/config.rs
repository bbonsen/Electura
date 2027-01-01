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
    Configuration { id: id.into(), name: id.to_uppercase(), layout: layout.map(Into::into), fitted, ..Default::default() }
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

// ---------------------------------------------------------------------------------------------
// Changing which configurations and layouts there are

mod changing {
    use super::*;
    use electura_core::config::*;

    fn nothing(_: &str) -> Option<Footprint> {
        None
    }

    /// Three parts with footprints, one board in step with them, no configurations.
    fn plain() -> Project {
        let mut p = project();
        (p.layouts, p.configurations, p.board) = (vec![], vec![], None);
        for s in &mut p.sheets {
            s.parts.iter_mut().for_each(|x| drop(x.props.insert("footprint".into(), "fp:A".into())));
        }
        p.footprints.insert("fp:A".into(), Footprint { id: "fp:A".into(), pads: vec![Pad { number: "1".into(), w: 1.0, h: 1.0, ..Default::default() }], ..Default::default() });
        electura_core::board::sync(&mut p, &nothing);
        p
    }

    fn on(p: &Project, layout: usize) -> Vec<String> {
        let b = if layout == 0 { p.board.as_ref().unwrap() } else { &p.layouts[layout - 1].board };
        b.components.iter().map(|c| c.reference.clone()).collect()
    }

    fn uses(p: &Project, reference: &str) -> Vec<Use> {
        overview(p, &nothing).components.into_iter().find(|c| c.reference == reference).unwrap().uses
    }

    #[test]
    fn the_first_one_added_keeps_what_there_was_as_a_configuration() {
        let mut p = plain();
        let id = add(&mut p, " Lite ", None, None).unwrap();
        assert_eq!(p.configurations.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Standard", "Lite"]);
        fit(&mut p, &id, &["R1".into(), "R20".into()], false).unwrap();
        assert_eq!(fitted(&resolve(&p, "c1").unwrap()), fitted(&p), "it is as the project was");
        assert_eq!(fitted(&resolve(&p, &id).unwrap()), ["R10"]);
        let more = add(&mut p, "More", None, Some(&id)).unwrap();
        assert_eq!(fitted(&resolve(&p, &more).unwrap()), ["R10"], "like the other");
        assert!(add(&mut p, "LITE", None, None).unwrap_err().contains("already"));
        assert!(add(&mut p, "  ", None, None).is_err());
        assert!(add(&mut p, "X", Some("l9"), None).is_err());
        remove(&mut p, &more).unwrap();
        assert_eq!(p.configurations.len(), 2);
    }

    #[test]
    fn only_what_differs_from_the_part_is_kept() {
        let mut p = plain();
        let id = add(&mut p, "Lite", None, None).unwrap();
        let of = |p: &Project| p.configurations[1].fitted.clone();
        fit(&mut p, &id, &["/|p1".into(), "R2".into()], false).unwrap();
        assert_eq!(of(&p), BTreeMap::from([("/|p1".to_string(), false)]), "R2 is not fitted anyway");
        fit(&mut p, &id, &["R1".into(), "R2".into()], true).unwrap();
        assert_eq!(of(&p), BTreeMap::from([("/|p2".to_string(), true)]));
        assert!(fit(&mut p, &id, &["R99".into()], true).unwrap_err().contains("R99"));
    }

    #[test]
    fn a_layout_is_a_copy_or_starts_empty() {
        let mut p = plain();
        p.board.as_mut().unwrap().components[0].x = 77.0;
        p.board.as_mut().unwrap().rules.clearance = 0.123;
        let copy = add_layout(&mut p, "Small", Some(FIRST), &nothing).unwrap();
        let empty = add_layout(&mut p, "Round", None, &nothing).unwrap();
        assert_eq!(p.layouts[0].board, Board { name: Some("Small".into()), ..p.board.clone().unwrap() });
        assert_eq!((on(&p, 2), p.layouts[1].board.rules.clearance), (vec!["R1".into(), "R2".into(), "R10".into(), "R20".into()], 0.123));
        assert!(p.layouts[1].board.components.iter().all(|c| c.x != 77.0));
        assert!(add_layout(&mut p, "main", None, &nothing).is_err(), "the first one is called that");
        rename_layout(&mut p, FIRST, "Large").unwrap();
        assert_eq!(p.board.as_ref().unwrap().name.as_deref(), Some("Large"));

        let id = add(&mut p, "Tiny", Some(&copy), None).unwrap();
        assert!(remove_layout(&mut p, &copy).unwrap_err().contains("Tiny"));
        change(&mut p, &id, Some("Ball"), Some(&empty)).unwrap();
        remove_layout(&mut p, &copy).unwrap();
        // Without the first layout the next one is the first.
        remove(&mut p, "c1").unwrap();
        let round = p.layouts[0].board.clone();
        remove_layout(&mut p, FIRST).unwrap();
        assert_eq!((p.board.as_ref(), p.layouts.len(), &p.configurations[0].layout), (Some(&round), 0, &None));
        assert_eq!(p.configurations[0].name, "Ball");
        remove(&mut p, &id).unwrap();
        assert!(remove_layout(&mut p, FIRST).is_err(), "one stays");
        p.board = None;
        assert!(add_layout(&mut p, "X", None, &nothing).unwrap_err().contains("no board yet"));
    }

    #[test]
    fn leaving_out_is_for_one_layout_and_not_fitting_for_one_configuration() {
        let mut p = plain();
        let small = add_layout(&mut p, "Small", Some(FIRST), &nothing).unwrap();
        let a = add(&mut p, "A", Some(&small), None).unwrap();
        let b = add(&mut p, "B", Some(&small), None).unwrap();
        fit(&mut p, &b, &["R1".into()], false).unwrap();
        leave_out(&mut p, &small, &["R20".into()], true, &nothing).unwrap();
        assert_eq!((on(&p, 0).len(), on(&p, 1)), (4, vec!["R1".into(), "R2".into(), "R10".into()]));
        assert_eq!(uses(&p, "R20"), [Use::Fitted, Use::LeftOut, Use::LeftOut], "R10 on the same sheet is not concerned");
        assert_eq!(uses(&p, "R1"), [Use::Fitted, Use::Fitted, Use::NotFitted]);
        assert_eq!(uses(&p, "R10"), [Use::Fitted; 3]);
        let o = overview(&p, &nothing);
        assert!(o.layouts.iter().all(|l| l.behind.is_none()), "left out is in step");
        assert_eq!((o.configurations[2].fitted, o.configurations[2].not_fitted, o.configurations[2].left_out), (1, 2, 1));
        assert_eq!(fitted(&resolve(&p, &a).unwrap()), ["R1", "R10"]);
        assert!(fit(&mut p, &a, &["R20".into()], true).unwrap_err().contains("leaves R20 out"));
        leave_out(&mut p, &small, &["R20".into()], false, &nothing).unwrap();
        assert_eq!(on(&p, 1).len(), 4);
        assert!(p.layouts[0].board.omitted.is_empty());
    }

    #[test]
    fn every_layout_follows_the_schematic_on_its_own() {
        let mut p = plain();
        let small = add_layout(&mut p, "Small", Some(FIRST), &nothing).unwrap();
        let a = add(&mut p, "A", Some(&small), None).unwrap();
        fit(&mut p, &a, &["R1".into()], false).unwrap();
        leave_out(&mut p, &small, &["R2".into()], true, &nothing).unwrap();
        p.layouts[0].board.components[0].x = 55.0;
        // R1 goes and R3 comes.
        p.sheets[0].parts.remove(0);
        p.sheets[0].parts.push(Part { props: BTreeMap::from([("footprint".to_string(), "fp:A".to_string())]), ..part("p7", "R3", false) });
        let behind: Vec<_> = overview(&p, &nothing).layouts.into_iter().map(|l| l.behind.unwrap()).collect();
        assert!(behind.iter().all(|r| r.added == ["R3"] && r.removed == ["R1"]));
        assert_eq!(overview(&p, &nothing), overview(&p, &nothing));

        let first_only = { let mut q = p.clone(); electura_core::board::sync(&mut q, &nothing); q };
        assert_eq!(overview(&first_only, &nothing).layouts.iter().map(|l| l.behind.is_some()).collect::<Vec<_>>(), [false, true]);

        let done = sync_all(&mut p, &nothing);
        assert_eq!(done.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["", "l1"]);
        assert!(on(&p, 0).contains(&"R3".into()) && on(&p, 1).contains(&"R3".into()) && !on(&p, 1).contains(&"R2".into()));
        assert!(p.configurations[1].fitted.is_empty(), "nothing is remembered of a part that is gone");
        assert_eq!(p.layouts[0].board.omitted, ["/|p2"]);
        let again = p.clone();
        sync_all(&mut p, &nothing);
        assert_eq!(p, again);
    }

    #[test]
    fn a_layout_that_is_gone_is_told_and_can_be_put_right() {
        let mut p = plain();
        p.configurations = vec![config("lost", Some("l7"), &[])];
        let o = overview(&p, &nothing);
        assert!(o.configurations[0].lost && o.layouts[0].used_by.is_empty());
        change(&mut p, "lost", None, Some(FIRST)).unwrap();
        assert!(!overview(&p, &nothing).configurations[0].lost);
    }
}

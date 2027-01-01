//! Comparing versions and merging copies, mostly on the example with two layouts.

use electura_core::diff::{compare, findings, merge, Merged, Side, Unit};
use electura_core::netlist::netlist;
use electura_core::safety::*;
use electura_core::model::Side as Edge;
use electura_core::drawing::{SheetDrawing, SheetShape, Words};
use electura_core::picture::Picture;
use electura_core::*;
use std::collections::BTreeMap;

fn example() -> Project {
    serde_json::from_str(include_str!("../../../ui/examples/configurations.electura")).unwrap()
}

/// The example with safety data: two goals, a mechanism, and an entry for R1 and U1.
fn with_safety() -> Project {
    let mut p = example();
    let effect = |kind, suggested| judged(kind, None, suggested);
    let entry = |value: &str| SafetyPart {
        class: "resistor".into(),
        rate: Some(2.0),
        checked: PartIdentity { value: value.into(), ..Default::default() },
        modes: vec![
            FailureMode { name: "Open".into(), share: 60.0, effects: BTreeMap::from([("goal1".to_string(), effect(EffectKind::Violates, true))]) },
            FailureMode { name: "Short".into(), share: 40.0, effects: BTreeMap::new() },
        ],
        ..Default::default()
    };
    p.safety = Some(Safety {
        goals: vec![SafetyGoal { id: "goal1".into(), name: "No fire".into(), target: "B".into(), ..Default::default() }],
        mechanisms: vec![SafetyMechanism { id: "mechanism2".into(), name: "Watchdog".into(), coverage: Some(90.0), ..Default::default() }],
        parts: BTreeMap::from([("/|p2".to_string(), entry("1k")), ("/|p1".to_string(), entry("NE555"))]),
        ..Default::default()
    });
    p
}

fn part<'a>(p: &'a mut Project, reference: &str) -> &'a mut Part {
    p.sheets.iter_mut().flat_map(|s| &mut s.parts).find(|x| x.reference == reference).unwrap()
}

fn value<'a>(p: &'a Project, reference: &str) -> &'a str {
    &p.sheets.iter().flat_map(|s| &s.parts).find(|x| x.reference == reference).unwrap().value
}

/// The entry of R1 in the safety data.
fn entry(p: &mut Project) -> &mut SafetyPart {
    p.safety.as_mut().unwrap().parts.get_mut("/|p2").unwrap()
}

fn judged(kind: EffectKind, mechanism: Option<&str>, suggested: bool) -> FailureEffect {
    FailureEffect { kind, mechanism: mechanism.map(String::from), reported_by: None, note: String::new(), suggested }
}

fn on<'a>(b: &'a mut Board, reference: &str) -> &'a mut BoardComponent {
    b.components.iter_mut().find(|c| c.reference == reference).unwrap()
}

/// A new resistor with two short wires, as somebody would draw it, on every layout too.
fn add_resistor(p: &mut Project, id: u32, reference: &str, value: &str, x: f64) {
    let props = BTreeMap::from([("footprint".to_string(), "Resistor_SMD:R_0603_1608Metric".to_string())]);
    p.sheets[0].parts.push(Part { id: format!("p{id}"), symbol: "builtin:R".into(), reference: reference.into(), value: value.into(), unit: 1, x, y: 300.0, props, ..Default::default() });
    let pins: Vec<(f64, f64)> = p.symbols["builtin:R"].pins.iter().map(|q| p.sheets[0].parts.last().unwrap().transform(q.x, q.y)).collect();
    for (i, (px, py)) in pins.iter().enumerate() {
        p.sheets[0].wires.push(Wire { id: format!("w{}", id as usize + 1 + i), x1: *px, y1: *py, x2: *px, y2: py + 20.0 + i as f64 * 5.0, ..Default::default() });
        p.sheets[0].labels.push(Label { id: format!("l{}", id as usize + 3 + i), x: *px, y: py + 20.0 + i as f64 * 5.0, text: if i == 0 { "GND".into() } else { reference.into() }, kind: if i == 0 { LabelKind::Global } else { LabelKind::Local }, ..Default::default() });
    }
    for b in p.board.iter_mut().chain(p.layouts.iter_mut().map(|l| &mut l.board)) {
        b.components.push(BoardComponent { reference: reference.into(), footprint: "Resistor_SMD:R_0603_1608Metric".into(), x: x / 20.0, y: 40.0, source: format!("/|p{id}"), ..Default::default() });
    }
}

fn merged(base: &Project, mine: &Project, theirs: &Project, choose: &[(&str, Side)]) -> Merged {
    let first = merge(Some(base.clone()), mine.clone(), theirs.clone(), &BTreeMap::new()).unwrap();
    let ids = choose.iter().map(|(text, side)| {
        let unit = first.changes.iter().find(|u| u.by != Side::Mine && (u.text.contains(text) || u.id.contains(text)));
        (unit.unwrap_or_else(|| panic!("no change '{text}' in {:#?}", texts(&first.changes))).id.clone(), *side)
    });
    merge(Some(base.clone()), mine.clone(), theirs.clone(), &ids.collect()).unwrap()
}

fn texts(units: &[Unit]) -> Vec<String> {
    units.iter().map(|u| format!("{:?} {}: {}", u.by, u.place.name, u.text)).collect()
}

fn asked(m: &Merged) -> Vec<&Unit> {
    m.changes.iter().filter(|u| u.by == Side::Both).collect()
}

/// Projects are equal but for the order of their lists.
fn assert_same(a: &Project, b: &Project) {
    let d = compare(a.clone(), b.clone());
    assert!(d.changes.is_empty(), "{:#?}", texts(&d.changes));
}

#[test]
fn a_copy_that_was_not_changed_changes_nothing() {
    let base = with_safety();
    let mut other = with_safety();
    part(&mut other, "R1").value = "2k2".into();
    other.layouts[0].board.tracks.pop();
    // To the letter: what one copy has comes out as it went in.
    assert_eq!(merged(&base, &other, &base, &[]).project, other);
    assert_eq!(merged(&base, &base, &other, &[]).project, other);
    assert_eq!(merged(&base, &other, &other, &[]).project, other);
    assert_eq!(merged(&base, &base, &base, &[]).changes.len(), 0);
}

#[test]
fn properties_are_called_what_the_interface_calls_them() {
    let base = example();
    let mut now = base.clone();
    let props = &mut part(&mut now, "R1").props;
    props.insert("digikey".into(), "X-1".into());
    props.insert("power".into(), "0.5".into());
    let d = compare(base, now);
    let all = format!("{:?}", d.changes);
    assert!(all.contains("Digi-Key number X-1") && all.contains("power in W 0.5"), "{all}");
}

#[test]
fn different_facets_of_one_part_go_together() {
    let base = example();
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    part(&mut mine, "R1").value = "2k2".into();
    part(&mut mine, "R1").props.insert("mpn".into(), "A".into());
    part(&mut theirs, "R1").y -= 50.0;
    part(&mut theirs, "R1").props.insert("lcsc".into(), "C1".into());
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!((m.open, m.changes.len()), (0, 2));
    let mut p = m.project;
    let r = part(&mut p, "R1").clone();
    assert_eq!((r.value.as_str(), r.y, r.props["mpn"].as_str(), r.props["lcsc"].as_str()), ("2k2", part(&mut theirs, "R1").y, "A", "C1"));
}

#[test]
fn who_changed_the_same_value_is_asked() {
    let base = example();
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    part(&mut mine, "R1").value = "2k2".into();
    part(&mut theirs, "R1").value = "4k7".into();
    part(&mut theirs, "R2").value = "33k".into();
    let m = merged(&base, &mine, &theirs, &[]);
    let q = asked(&m);
    assert_eq!((m.open, q.len(), q[0].text.as_str(), q[0].choice), (1, 1, "R1", None));
    assert_eq!(q[0].mine.as_ref().unwrap().text, "R1: value 1k → 2k2");
    assert_eq!(q[0].theirs.as_ref().unwrap().text, "R1: value 1k → 4k7");
    // While it is open the result has what is mine, and the rest is there already.
    assert_eq!((value(&m.project, "R1"), value(&m.project, "R2")), ("2k2", "33k"));
    let p = merged(&base, &mine, &theirs, &[("R1", Side::Theirs), ("R2", Side::Mine)]).project;
    assert_eq!((value(&p, "R1"), value(&p, "R2")), ("4k7", value(&base, "R2")));
    assert!(merge(Some(base), mine, theirs, &BTreeMap::from([("nothing".to_string(), Side::Mine)])).unwrap_err().contains("no change 'nothing'"));
}

#[test]
fn new_parts_with_the_same_id_and_number_are_two_parts() {
    let base = with_safety();
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    add_resistor(&mut mine, 60, "R9", "1k", 0.0);
    add_resistor(&mut theirs, 60, "R9", "9k1", 200.0);
    // Their board has a track on the net that is called after the new part, and they judged it.
    theirs.sheets[0].labels.retain(|l| l.text != "R9");
    let net = netlist(&theirs).nets.iter().find(|n| n.name.contains("(R9-")).unwrap().name.clone();
    theirs.layouts[0].board.tracks.push(Track { id: "t70".into(), net, width: 0.2, pts: vec![[1.0, 1.0], [2.0, 1.0]], ..Default::default() });
    theirs.configurations[1].fitted.insert("/|p60".into(), false);
    let entry = theirs.safety.as_ref().unwrap().parts["/|p2"].clone();
    theirs.safety.as_mut().unwrap().parts.insert("/|p60".into(), entry);

    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!(m.open, 0, "{:#?}", texts(&m.changes));
    let mut p = m.project;
    assert_eq!((value(&p, "R9"), value(&p, "R5")), ("1k", "9k1"));
    let id = part(&mut p, "R5").id.clone();
    assert_ne!(id, "p60");
    let source = format!("/|{id}");
    for b in [p.board.as_ref().unwrap(), &p.layouts[0].board] {
        let found: Vec<(&str, &str)> = b.components.iter().filter(|c| ["R9", "R5"].contains(&c.reference.as_str())).map(|c| (c.reference.as_str(), c.source.as_str())).collect();
        assert_eq!(found, [("R9", "/|p60"), ("R5", source.as_str())]);
    }
    assert_eq!(p.configurations[1].fitted.get(&source), Some(&false));
    assert!(!p.configurations[1].fitted.contains_key("/|p60"));
    assert!(p.safety.as_ref().unwrap().parts.contains_key(&source) && !p.safety.as_ref().unwrap().parts.contains_key("/|p60"));
    assert!(p.layouts[0].board.tracks.last().unwrap().net.contains("(R5-"), "{:?}", p.layouts[0].board.tracks.last());
    assert_eq!(m.notes, ["Both copies had a new R9. The other one's is R5 now."]);
    assert_eq!(erc::check(&p).issues.iter().filter(|i| i.code.contains("duplicate")).count(), 0);
    // Ids are unique.
    let mut ids: Vec<&String> = p.sheets.iter().flat_map(|s| s.parts.iter().map(|x| &x.id).chain(s.wires.iter().map(|x| &x.id)).chain(s.labels.iter().map(|x| &x.id))).collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), n);
}

#[test]
fn both_layouts_are_merged_each_on_its_own() {
    let base = example();
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    on(mine.board.as_mut().unwrap(), "C1").x += 1.0;
    on(&mut mine.layouts[0].board, "C2").x += 1.0;
    on(&mut theirs.layouts[0].board, "C1").x += 2.0;
    on(&mut theirs.layouts[0].board, "C2").x += 3.0;
    theirs.layouts[0].board.outline[1][0] += 5.0;
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!(asked(&m).iter().map(|u| (u.place.name.as_str(), u.text.as_str())).collect::<Vec<_>>(), [("Small", "C2 on the board")]);
    let mut p = merged(&base, &mine, &theirs, &[("C2 on the board", Side::Theirs)]).project;
    assert_eq!(on(p.board.as_mut().unwrap(), "C1").x, on(mine.board.as_mut().unwrap(), "C1").x);
    assert_eq!(p.layouts[0].board, theirs.layouts[0].board);
}

#[test]
fn two_routes_for_one_net_are_a_question() {
    let base = example();
    let net = base.layouts[0].board.tracks[0].net.clone();
    let track = |id: &str, y: f64| Track { id: id.into(), net: net.clone(), width: 0.25, pts: vec![[0.0, y], [9.0, y]], ..Default::default() };
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine.layouts[0].board.tracks.push(track("t90", 1.0));
    theirs.layouts[0].board.tracks.push(track("t90", 2.0));
    theirs.board.as_mut().unwrap().tracks.push(track("t90", 2.0));
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!((asked(&m).len(), asked(&m)[0].text.clone(), asked(&m)[0].options.len()), (1, format!("routing of {net}"), 3));
    assert_eq!(asked(&m)[0].theirs.as_ref().unwrap().text, format!("Routing of {net}: 1 track added"));
    let id = asked(&m)[0].id.clone();
    let with = |side| merge(Some(base.clone()), mine.clone(), theirs.clone(), &BTreeMap::from([(id.clone(), side)])).unwrap().project;
    let ys = |p: &Project| p.layouts[0].board.tracks[base.layouts[0].board.tracks.len()..].iter().map(|t| t.pts[0][1]).collect::<Vec<_>>();
    assert_eq!((ys(&with(Side::Mine)), ys(&with(Side::Theirs)), ys(&with(Side::Both))), (vec![1.0], vec![2.0], vec![1.0, 2.0]));
    let ids: Vec<String> = with(Side::Both).layouts[0].board.tracks.iter().map(|t| t.id.clone()).collect();
    assert_eq!(ids.iter().filter(|i| *i == "t90").count(), 1);
    // On the first layout only one of them did anything.
    assert_eq!(with(Side::Mine).board.unwrap().tracks.len(), base.board.unwrap().tracks.len() + 1);
}

#[test]
fn a_part_that_one_removed_and_the_other_changed() {
    let base = with_safety();
    let remove = |p: &mut Project| {
        let id = part(p, "R1").id.clone();
        p.sheets[0].parts.retain(|x| x.id != id);
        for b in p.board.iter_mut().chain(p.layouts.iter_mut().map(|l| &mut l.board)) {
            b.components.retain(|c| c.reference != "R1");
        }
        p.safety.as_mut().unwrap().parts.remove(&format!("/|{id}"));
    };
    let mut theirs = base.clone();
    remove(&mut theirs);
    // Only moved on the board: that goes with the part, without a question.
    let mut mine = base.clone();
    on(&mut mine.layouts[0].board, "R1").x += 1.0;
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!(m.open, 0, "{:#?}", texts(&m.changes));
    assert_same(&m.project, &theirs);
    // Changed on the sheet: one question for the part, its place on both boards and its safety data.
    part(&mut mine, "R1").value = "2k2".into();
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!((m.open, asked(&m)[0].theirs.as_ref().unwrap().text.as_str()), (1, "Remove R1 (1k)"));
    assert_eq!(asked(&m)[0].mine.as_ref().unwrap().text, "R1: value 1k → 2k2; R1 on the board: moved 1 mm to the right");
    assert_same(&m.project, &mine);
    assert_same(&merged(&base, &mine, &theirs, &[("R1", Side::Theirs)]).project, &theirs);
}

#[test]
fn a_suggestion_never_becomes_a_decision() {
    let base = with_safety();
    let set = |p: &mut Project, e: FailureEffect| drop(p.safety.as_mut().unwrap().parts.get_mut("/|p2").unwrap().modes[0].effects.insert("goal1".into(), e));
    let get = |p: &Project| p.safety.as_ref().unwrap().parts["/|p2"].modes[0].effects["goal1"].clone();
    let effect = |kind, suggested| judged(kind, None, suggested);
    // I accepted what was suggested; meanwhile somebody's program suggests something else.
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    set(&mut mine, effect(EffectKind::Violates, false));
    set(&mut theirs, effect(EffectKind::Safe, true));
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!(m.open, 1);
    assert_eq!(asked(&m)[0].theirs.as_ref().unwrap().text, "Failures of R1: \"Open\" for \"No fire\": violates the goal (suggested, not accepted) → safe (suggested, not accepted)");
    assert_eq!(get(&m.project), effect(EffectKind::Violates, false));
    assert_eq!(get(&merged(&base, &mine, &theirs, &[("failures", Side::Theirs)]).project), effect(EffectKind::Safe, true));
    // Whatever is chosen, an accepted judgement in the result was accepted in one of the copies.
    for (a, b) in [(true, true), (true, false), (false, true)] {
        for (k, l) in [(EffectKind::Safe, EffectKind::Contributes), (EffectKind::Violates, EffectKind::Safe)] {
            set(&mut mine, effect(k, a));
            set(&mut theirs, effect(l, b));
            for side in [Side::Mine, Side::Theirs] {
                let m = merged(&base, &mine, &theirs, &[]);
                let all = m.changes.iter().map(|u| (u.id.clone(), side)).collect();
                let e = get(&merge(Some(base.clone()), mine.clone(), theirs.clone(), &all).unwrap().project);
                assert!(e.suggested || e == get(&mine) || e == get(&theirs), "{e:?}");
            }
        }
    }
}

#[test]
fn a_judgement_is_about_the_part_and_the_modes_it_was_made_for() {
    let base = with_safety();
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    // Mine judges the resistor of 1k; theirs made it another part and checked the entry for that.
    entry(&mut mine).modes[1].effects.insert("goal1".into(), judged(EffectKind::Safe, None, false));
    part(&mut theirs, "R1").value = "10M".into();
    entry(&mut theirs).checked.value = "10M".into();
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!((m.open, asked(&m)[0].place.kind), (1, "safety"));
    // Goals and mechanisms that both added are different ones, and judgements stay with their own.
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    for (p, name) in [(&mut mine, "Fuse"), (&mut theirs, "CRC")] {
        let s = p.safety.as_mut().unwrap();
        s.mechanisms.push(SafetyMechanism { id: "mechanism60".into(), name: name.into(), ..Default::default() });
        let at = if name == "Fuse" { "/|p2" } else { "/|p1" };
        s.parts.get_mut(at).unwrap().modes[0].effects.insert("goal1".into(), judged(EffectKind::Violates, Some("mechanism60"), false));
    }
    let s = merged(&base, &mine, &theirs, &[]).project.safety.unwrap();
    let covered = |source: &str| { let id = s.parts[source].modes[0].effects["goal1"].mechanism.clone().unwrap(); s.mechanisms.iter().find(|m| m.id == id).unwrap().name.clone() };
    assert_eq!((covered("/|p2"), covered("/|p1"), s.mechanisms.len()), ("Fuse".into(), "CRC".into(), 3));
    // A mechanism that one removed takes the acceptance with it that the other built on it.
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine.safety.as_mut().unwrap().mechanisms.clear();
    entry(&mut theirs).modes[0].effects.insert("goal1".into(), judged(EffectKind::Violates, Some("mechanism2"), false));
    let m = merged(&base, &mine, &theirs, &[]);
    let e = &m.project.safety.unwrap().parts["/|p2"].modes[0].effects["goal1"];
    assert_eq!((e.suggested, &e.mechanism), (true, &None));
    assert_eq!(m.notes, ["1 failure relied on a safety mechanism that was removed: accept it again."]);
}

#[test]
fn a_part_that_both_moved_takes_its_wires_along() {
    let mut base = example();
    add_resistor(&mut base, 60, "R9", "1k", 0.0);
    let shift = |p: &mut Project, dx: f64| {
        part(p, "R9").x += dx;
        for w in p.sheets[0].wires.iter_mut().filter(|w| ["w61", "w62"].contains(&w.id.as_str())) {
            w.x1 += dx;
        }
    };
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    shift(&mut mine, 20.0);
    shift(&mut theirs, -30.0);
    part(&mut theirs, "R9").value = "5k".into();
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!(m.open, 1, "{:#?}", texts(&m.changes));
    let mut p = merged(&base, &mine, &theirs, &[("R9", Side::Theirs)]).project;
    assert_same(&p, &theirs);
    // With my place their value still comes.
    p = merged(&base, &mine, &theirs, &[("R9", Side::Mine)]).project;
    assert_eq!((part(&mut p, "R9").x, part(&mut p, "R9").value.as_str()), (20.0, "5k"));
    assert_eq!(p.sheets[0].wires, mine.sheets[0].wires);
}

#[test]
fn sheets_come_and_go_as_a_whole() {
    let base = example();
    let add = |p: &mut Project, name: &str| {
        let mut s = Sheet::new("s60", name);
        s.parts.push(Part { id: "p61".into(), symbol: "builtin:R".into(), reference: "R9".into(), unit: 1, ..Default::default() });
        p.sheets.push(s);
        p.sheets[0].blocks.push(Block { id: "b62".into(), name: name.into(), sheet: "s60".into(), x: 500.0, w: 50.0, h: 50.0, ..Default::default() });
        p.board.as_mut().unwrap().components.push(BoardComponent { reference: "R9".into(), source: "/b62|p61".into(), footprint: "Resistor_SMD:R_0603_1608Metric".into(), ..Default::default() });
    };
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    add(&mut mine, "Power");
    add(&mut theirs, "Radio");
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!(m.changes.len(), 2, "{:#?}", texts(&m.changes));
    let p = &m.project;
    assert_eq!((p.sheets.len(), p.sheets[3].name.as_str(), p.sheets[0].blocks[3].sheet == p.sheets[3].id), (4, "Radio", true));
    let list = netlist(p);
    let mut sources: Vec<String> = list.components.iter().filter(|c| c.reference == "R9" || c.reference == "R5").flat_map(|c| c.sources()).collect();
    let board: Vec<String> = p.board.as_ref().unwrap().components.iter().filter(|c| c.reference == "R9" || c.reference == "R5").map(|c| c.source.clone()).collect();
    sources.sort();
    assert_eq!((sources.len(), &sources), (2, &board));
    // One removes a sheet the other works on: a question about the sheet.
    let mut mine = m.project.clone();
    let mut theirs = m.project.clone();
    let base = m.project.clone();
    mine.sheets[3].parts[0].value = "7k".into();
    theirs.sheets.remove(3);
    theirs.sheets[0].blocks.remove(3);
    theirs.board.as_mut().unwrap().components.pop();
    let q = merged(&base, &mine, &theirs, &[]);
    assert_eq!((q.open, q.changes.len()), (1, 1), "{:#?}", texts(&q.changes));
    assert_same(&q.project, &mine);
    assert_same(&merged(&base, &mine, &theirs, &[("sheet Radio", Side::Theirs)]).project, &theirs);
    // One removes it, the other uses it once more: that is a question too, nobody's block just goes.
    let mut mine = base.clone();
    mine.sheets[0].blocks.push(Block { id: "b90".into(), name: "Again".into(), sheet: base.sheets[3].id.clone(), x: 900.0, w: 50.0, h: 50.0, ..Default::default() });
    let q = merged(&base, &mine, &theirs, &[]);
    assert_eq!((q.open, q.project.sheets.len(), asked(&q)[0].mine.as_ref().unwrap().text.as_str()), (1, 4, "Add block Again"));
    assert_same(&merged(&base, &mine, &theirs, &[("sheet Radio", Side::Theirs)]).project, &theirs);
}

#[test]
fn ports_added_by_both_do_not_meet() {
    let base = example();
    let add = |p: &mut Project, name: &str| {
        let s = p.sheets.iter_mut().find(|s| s.id == "ind").unwrap();
        s.labels.push(Label { id: "l70".into(), text: name.into(), kind: LabelKind::Port, x: -60.0, y: 50.0, ..Default::default() });
        for b in &mut p.sheets[0].blocks {
            b.pins.push(BlockPin { name: name.into(), side: Edge::Left, pos: 20.0 });
        }
        let (x, y) = p.sheets[0].blocks[0].pin_point(&p.sheets[0].blocks[0].pins[1]);
        p.sheets[0].wires.push(Wire { id: "w71".into(), x1: x, y1: y, x2: x - 20.0, y2: y, ..Default::default() });
        p.sheets[0].labels.push(Label { id: "l72".into(), text: format!("{name}_NET"), x: x - 20.0, y, ..Default::default() });
    };
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    add(&mut mine, "EN");
    add(&mut theirs, "FAULT");
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!(m.open, 0);
    let b = &m.project.sheets[0].blocks[0];
    assert_eq!(b.pins.iter().map(|p| (p.name.as_str(), p.pos)).collect::<Vec<_>>(), [("IN", 10.0), ("EN", 20.0), ("FAULT", 30.0)]);
    assert!(b.h >= 40.0);
    // Their wire followed its connection.
    assert!(m.project.sheets[0].wires.iter().any(|w| (w.x1, w.y1) == b.pin_point(&b.pins[2])));
}

#[test]
fn inner_layers_do_not_move_what_is_on_the_bottom() {
    let base = example();
    let bottom = |b: &Board| b.tracks.iter().filter(|t| t.layer == b.stackup.copper.len() - 1).count();
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    let b = &mut mine.layouts[0].board;
    let was = bottom(b);
    assert!(was > 0);
    for name in ["Inner 1", "Inner 2"] {
        b.stackup.copper.insert(1, CopperLayer { name: name.into(), thickness_um: 35.0 });
    }
    b.tracks.iter_mut().filter(|t| t.layer == 1).for_each(|t| t.layer = 3);
    b.vias.iter_mut().for_each(|v| v.to = 3);
    theirs.layouts[0].board.tracks.push(Track { id: "t99".into(), net: "GND".into(), layer: 1, width: 0.2, pts: vec![[1.0, 1.0], [2.0, 1.0]], ..Default::default() });
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!((m.open, m.changes.len()), (0, 2), "{:#?}", texts(&m.changes));
    let b = &m.project.layouts[0].board;
    assert_eq!((b.stackup.copper.len(), bottom(b), b.tracks.last().unwrap().layer), (4, was + 1, 3));
}

#[test]
fn copper_follows_a_net_that_is_renamed() {
    let base = example();
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    // Mine calls DIS something else, on the sheet and on the boards.
    mine.sheets[0].labels.iter_mut().filter(|l| l.text == "DIS").for_each(|l| l.text = "DISCHARGE".into());
    for b in mine.board.iter_mut().chain(mine.layouts.iter_mut().map(|l| &mut l.board)) {
        b.tracks.iter_mut().filter(|t| t.net == "DIS").for_each(|t| t.net = "DISCHARGE".into());
    }
    theirs.board.as_mut().unwrap().tracks.push(Track { id: "t99".into(), net: "DIS".into(), width: 0.2, pts: vec![[1.0, 1.0], [2.0, 1.0]], ..Default::default() });
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!(m.open, 0, "{:#?}", texts(&m.changes));
    assert_eq!(m.project.board.as_ref().unwrap().tracks.last().unwrap().net, "DISCHARGE");
    assert!(m.notes.is_empty(), "{:?}", m.notes);
    // The other way round, and both at once.
    assert_eq!(merged(&base, &theirs, &mine, &[]).project.board.unwrap().tracks.last().unwrap().net, "DISCHARGE");
    let d = compare(base, mine);
    assert_eq!(d.connections, ["The net DIS is now called DISCHARGE"]);
    assert!(d.changes.iter().all(|c| c.place.kind == "sheet"), "{:#?}", texts(&d.changes));
}

#[test]
fn rules_configurations_and_project_facts() {
    let base = example();
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    let class = |nets: &[&str]| NetClass { nets: nets.iter().map(|n| n.to_string()).collect(), track_width: Some(0.5), ..Default::default() };
    mine.board.as_mut().unwrap().rules.classes.insert("Power".into(), class(&["+5V"]));
    theirs.board.as_mut().unwrap().rules.classes.insert("Power".into(), class(&["GND"]));
    theirs.board.as_mut().unwrap().rules.clearance = 0.15;
    mine.board.as_mut().unwrap().rules.via_drill = 0.35;
    mine.configurations[1].fitted.insert("/|p2".into(), false);
    theirs.configurations[1].fitted.insert("/|p5".into(), false);
    theirs.configurations.push(Configuration { id: "c60".into(), name: "Test".into(), layout: Some("l1".into()), ..Default::default() });
    mine.meta.insert("fab".into(), "generic".into());
    theirs.name = "Blinker".into();
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!(m.open, 0, "{:#?}", texts(&m.changes));
    let r = &m.project.board.as_ref().unwrap().rules;
    assert_eq!((r.clearance, r.via_drill, r.classes["Power"].nets.clone()), (0.15, 0.35, vec!["+5V".to_string(), "GND".into()]));
    let c = &m.project.configurations;
    assert_eq!((c.len(), c[1].fitted.len(), m.project.name.as_str(), m.project.meta.len()), (4, 2, "Blinker", 1));
}

#[test]
fn without_a_common_version_every_difference_is_a_choice() {
    let (mut mine, mut theirs) = (example(), example());
    part(&mut mine, "R1").value = "2k2".into();
    theirs.sheets[0].parts.retain(|p| p.reference != "R2");
    let m = merge(None, mine.clone(), theirs.clone(), &BTreeMap::new()).unwrap();
    assert_eq!((m.open, m.changes.len()), (2, 2), "{:#?}", texts(&m.changes));
    assert_eq!(m.project, mine);
    let all = m.changes.iter().map(|c| (c.id.clone(), Side::Theirs)).collect();
    assert_same(&merge(None, mine, theirs.clone(), &all).unwrap().project, &theirs);
}

#[test]
fn a_comparison_says_what_changed() {
    let base = example();
    let mut p = base.clone();
    part(&mut p, "R1").value = "2k2".into();
    part(&mut p, "R1").x += 10.0;
    add_resistor(&mut p, 60, "R9", "1k", 0.0);
    let board = p.board.as_mut().unwrap();
    board.outline = vec![[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]];
    board.tracks.remove(0);
    let label = p.sheets[0].labels.iter_mut().find(|l| l.text == "DIS").unwrap();
    label.text = "OTHER".into();
    let d = compare(base, p);
    let all = texts(&d.changes).join("\n");
    for expected in ["Main: R1: moved, value 1k → 2k2", "Add R9 (1k)", "Large: Layout Large: outline 60 × 40 mm", "Routing of +5V: 1 track removed", "Label DIS: text DIS → OTHER"] {
        assert!(all.contains(expected), "{expected}\n{all}");
    }
    assert_eq!(d.connections, ["R1 pin 1 is no longer connected to +5V", "R1 pin 2 and R2 pin 1 are no longer connected to DIS"]);
}

#[test]
fn new_findings_are_those_of_neither_copy() {
    let base = example();
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    let at = |x: f64, net: &str, id: &str| Track { id: id.into(), net: net.into(), width: 0.25, pts: vec![[x, 1.0], [x, 3.0]], ..Default::default() };
    mine.board.as_mut().unwrap().tracks.push(at(45.0, "GND", "t90"));
    theirs.board.as_mut().unwrap().tracks.push(at(45.1, "+5V", "t90"));
    let m = merged(&base, &mine, &theirs, &[]);
    let found = findings([&mine, &m.theirs], &m.project);
    assert!(!found.is_empty() && found.iter().all(|f| f.starts_with("Large: ")), "{found:?}");
    assert!(findings([&base, &base], &base).is_empty());
    // A part that got another number is not a new finding.
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    add_resistor(&mut mine, 60, "R9", "1k", 0.0);
    add_resistor(&mut theirs, 60, "R9", "2k", 200.0);
    let m = merged(&base, &mine, &theirs, &[]);
    let found = findings([&mine, &m.theirs], &m.project);
    assert!(!found.iter().any(|f| f.contains("R5") && f.contains("Wire it")), "{found:?}");
}

// ---- at random -----------------------------------------------------------------------------------------

struct Random(u64);
impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

/// A few edits somebody might make.
fn edit(p: &mut Project, r: &mut Random) {
    for _ in 0..2 + r.below(6) {
        let s = r.below(p.sheets.len());
        let next = 60 + r.below(6) as u32 * 10;
        match r.below(13) {
            0 | 1 => { let n = p.sheets[s].parts.len(); if n > 0 { let i = r.below(n); p.sheets[s].parts[i].value = format!("{}k", r.below(3)); } }
            2 => { let n = p.sheets[s].parts.len(); if n > 0 { let i = r.below(n); p.sheets[s].parts[i].x += 10.0 * r.below(4) as f64; } }
            3 => { let n = p.sheets[s].parts.len(); if n > 1 { let i = r.below(n); let id = p.sheets[s].parts.remove(i).id; if r.below(2) == 0 { for b in p.board.iter_mut().chain(p.layouts.iter_mut().map(|l| &mut l.board)) { b.components.retain(|c| !c.source.ends_with(&format!("|{id}"))); } } } }
            4 => if !p.sheets[0].parts.iter().any(|x| x.id == format!("p{next}")) { add_resistor(p, next, &format!("R{}", 5 + next / 10), "1k", 40.0 * r.below(5) as f64) },
            5 => { let n = p.sheets[s].wires.len(); if n > 0 { let i = r.below(n); p.sheets[s].wires[i].x2 += 10.0; } }
            6 => { let n = p.sheets[s].wires.len(); if n > 0 { let i = r.below(n); p.sheets[s].wires.remove(i); } }
            7 => { let n = p.sheets[s].labels.len(); if n > 0 { let i = r.below(n); p.sheets[s].labels[i].text = format!("N{}", r.below(3)); } }
            8 => { let b = &mut p.layouts[0].board; let n = b.tracks.len(); if n > 0 { let i = r.below(n); if r.below(2) == 0 { b.tracks.remove(i); } else { b.tracks[i].pts[0][0] += 0.5; } } }
            9 => { let b = p.board.as_mut().unwrap(); let n = b.components.len(); if n > 0 { let i = r.below(n); b.components[i].x += 1.0; } }
            10 => { let i = r.below(p.configurations.len()); p.configurations[i].fitted.insert(format!("/|p{}", 1 + r.below(5)), r.below(2) == 0); }
            11 => { let s = p.safety.as_mut().unwrap(); if let Some(e) = s.parts.values_mut().nth(r.below(2)) { e.modes[r.below(2)].effects.insert("goal1".into(), judged([EffectKind::Safe, EffectKind::Violates][r.below(2)], None, r.below(2) == 0)); } }
            _ => p.board.as_mut().unwrap().rules.clearance = 0.1 + r.below(3) as f64 / 10.0,
        }
    }
}

fn all_of_one_side_is_that_side(seed: u64) {
    let base = with_safety();
    let mut r = Random(seed);
    for round in 0..10 {
        let (mut mine, mut theirs) = (base.clone(), base.clone());
        edit(&mut mine, &mut r);
        edit(&mut theirs, &mut r);
        let m = merge(Some(base.clone()), mine.clone(), theirs.clone(), &BTreeMap::new()).unwrap();
        let all = |side| merge(Some(base.clone()), mine.clone(), theirs.clone(), &m.changes.iter().map(|c| (c.id.clone(), side)).collect()).unwrap();
        let (a, b) = (all(Side::Mine), all(Side::Theirs));
        assert_eq!((a.open, b.open), (0, 0));
        assert_eq!(a.project, mine, "round {round}");
        let d = [compare(mine.clone(), a.project), compare(m.theirs.clone(), b.project)];
        assert!(d.iter().all(|d| d.changes.is_empty()), "round {round}: {:#?}", d.iter().map(|d| texts(&d.changes)).collect::<Vec<_>>());
        // Nothing was lost: once merged, neither copy has anything to add that is not a question. The
        // boards here are never brought in step, so copper may only have got the name its net has now.
        for copy in [&mine, &m.theirs] {
            let rest = merge(Some(base.clone()), m.project.clone(), copy.clone(), &BTreeMap::new()).unwrap();
            let new: Vec<_> = rest.changes.iter().filter(|c| c.by == Side::Theirs && !(c.text.starts_with("Routing of") && c.kind == "change")).cloned().collect();
            assert!(new.is_empty(), "round {round}: {:#?}\nafter {:#?}\n{:?}", texts(&new), texts(&m.changes), m.notes);
        }
        // Ids of changes are unique, nothing is said without words, and merging is repeatable.
        let mut ids: Vec<&String> = m.changes.iter().map(|c| &c.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), m.changes.len(), "round {round}");
        assert!(m.changes.iter().all(|c| !c.text.is_empty()), "round {round}: {:#?}", m.changes);
        let again = merge(Some(base.clone()), mine.clone(), theirs, &BTreeMap::new()).unwrap();
        assert_eq!(serde_json::to_string(&again).unwrap(), serde_json::to_string(&m).unwrap(), "round {round}");
        // Nobody is accepted who was only suggested.
        for (source, e) in &m.project.safety.as_ref().unwrap().parts {
            for (i, mode) in e.modes.iter().enumerate() {
                for (goal, e) in mode.effects.iter().filter(|(_, e)| !e.suggested) {
                    let had = |p: &Project| p.safety.as_ref().unwrap().parts.get(source).is_some_and(|x| x.modes[i].effects.get(goal) == Some(e));
                    assert!(had(&again.theirs) || had(&mine), "round {round}");
                }
            }
        }
    }
}

// Six tests, so that they run next to each other.
#[test]
fn at_random_1() { all_of_one_side_is_that_side(1) }
#[test]
fn at_random_2() { all_of_one_side_is_that_side(22) }
#[test]
fn at_random_3() { all_of_one_side_is_that_side(333) }
#[test]
fn at_random_4() { all_of_one_side_is_that_side(4444) }
#[test]
fn at_random_5() { all_of_one_side_is_that_side(55555) }
#[test]
fn at_random_6() { all_of_one_side_is_that_side(666666) }

/// The example with a source on R1, a probe on U1 and a model.
fn with_simulation() -> Project {
    use electura_core::simulation::*;
    let mut p = example();
    p.simulation = Some(Simulation {
        sources: vec![SimSource { id: "sim1".into(), name: "V1".into(), at: "/|p2|1".into(), wave: SimWave::Steady { value: 5.0 }, ..Default::default() }],
        probes: vec![SimProbe { id: "sim2".into(), at: "/|p1|3".into(), ..Default::default() }],
        models: BTreeMap::from([("X".to_string(), SimModel { file: "x.lib".into(), text: ".model X NPN".into() })]),
        run: SimRun { time: Some(SimTime { length: 1.0, ..Default::default() }), ..Default::default() },
    });
    p
}

#[test]
fn the_simulation_is_compared_and_merged() {
    use electura_core::simulation::*;
    let base = with_simulation();
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    let sim = |p: &mut Project| p.simulation.take().unwrap();
    let mut s = sim(&mut mine);
    s.sources[0].wave = SimWave::Steady { value: 9.0 };
    s.run.temperature = Some(60.0);
    mine.simulation = Some(s);
    // Theirs has a new resistor with a source on it; mine has another new part with the same id.
    add_resistor(&mut mine, 60, "R9", "1k", 0.0);
    add_resistor(&mut theirs, 60, "R9", "9k1", 200.0);
    let mut s = sim(&mut theirs);
    s.sources.push(SimSource { id: "sim3".into(), name: "V2".into(), at: "/|p60|1".into(), to: Some("/|p60|2".into()), ..Default::default() });
    s.models.clear();
    theirs.simulation = Some(s);

    let words = format!("{:?}", compare(base.clone(), mine.clone()).changes);
    assert!(words.contains("source V1 changed") && words.contains("temperature 60"), "{words}");
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!(m.open, 0, "{:#?}", texts(&m.changes));
    let mut p = m.project;
    let id = part(&mut p, "R5").id.clone();
    let s = p.simulation.unwrap();
    assert_eq!(s.sources[0].wave, SimWave::Steady { value: 9.0 });
    assert_eq!((s.sources[1].at.clone(), s.sources[1].to.clone()), (format!("/|{id}|1"), Some(format!("/|{id}|2"))), "the source goes with its part");
    assert!(s.models.is_empty() && s.run.temperature == Some(60.0) && s.probes.len() == 1);

    // One copy has a simulation and the other none.
    let m = merged(&example(), &base, &example(), &[]);
    assert_eq!(m.project, base);
}

/// The example with a frame, a text box and a picture on its first sheet.
fn with_drawings() -> Project {
    let mut p = example();
    let (key, picture, _) = Picture::new(&dot(1)).unwrap();
    p.pictures.insert(key.clone(), picture);
    p.sheets[0].drawings = vec![
        SheetDrawing::new("d901", SheetShape::Picture { x: 0.0, y: 0.0, w: 20.0, h: 20.0, picture: key }),
        SheetDrawing::new("d902", SheetShape::Rect { x: 0.0, y: 0.0, w: 50.0, h: 40.0, r: 0.0 }),
        SheetDrawing::new("d903", SheetShape::Box { x: 10.0, y: 10.0, w: 50.0, h: 40.0, words: Words { text: "Inputs".into(), size: 5.0, ..Default::default() } }),
    ];
    p
}

/// A picture of one grey dot.
fn dot(grey: u8) -> Vec<u8> {
    let chunk = |name: &[u8; 4], data: &[u8]| [&(data.len() as u32).to_be_bytes()[..], name, data, &[0; 4]].concat();
    let raw = [0, grey];
    let packed = [&[0x78, 1, 1, 2, 0, 0xfd, 0xff][..], &raw, &[0; 4]].concat();
    [b"\x89PNG\r\n\x1a\n".to_vec(), chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0]), chunk(b"IDAT", &packed), chunk(b"IEND", b"")].concat()
}

fn drawing<'a>(p: &'a mut Project, id: &str) -> &'a mut SheetDrawing {
    p.sheets[0].drawings.iter_mut().find(|d| d.id == id).unwrap()
}

#[test]
fn drawings_are_compared_and_merged() {
    let base = with_drawings();
    assert!(compare(base.clone(), base.clone()).changes.is_empty());
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    // One writes in the box and removes the picture, the other moves the box and makes the frame red.
    if let SheetShape::Box { words, .. } = &mut drawing(&mut mine, "d903").shape {
        words.text = "Outputs".into();
    }
    mine.sheets[0].drawings.remove(0);
    mine.pictures.clear();
    if let SheetShape::Box { x, .. } = &mut drawing(&mut theirs, "d903").shape {
        *x = 200.0;
    }
    drawing(&mut theirs, "d902").color = Some("#ff0000".into());
    // And another picture, which comes along with what shows it.
    let (key, picture, _) = Picture::new(&dot(2)).unwrap();
    theirs.pictures.insert(key.clone(), picture);
    theirs.sheets[0].drawings.push(SheetDrawing::new("d904", SheetShape::Picture { x: 90.0, y: 0.0, w: 20.0, h: 20.0, picture: key.clone() }));

    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!(m.open, 0);
    let said = texts(&m.changes);
    for text in ["Text box \"Inputs\": moved", "Text box \"Inputs\": text \"Outputs\"", "Remove a picture", "Add a picture", "Rectangle: looks different"] {
        assert!(said.iter().any(|s| s.ends_with(&format!(": {text}"))), "{text}: {said:#?}");
    }
    let mut p = m.project;
    assert!(matches!(&drawing(&mut p, "d903").shape, SheetShape::Box { x, words, .. } if *x == 200.0 && words.text == "Outputs"));
    assert_eq!(drawing(&mut p, "d902").color.as_deref(), Some("#ff0000"));
    assert_eq!(p.pictures.keys().collect::<Vec<_>>(), [&key], "the picture that went is gone from the file");
    assert_eq!(p.sheets[0].drawings.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["d902", "d903", "d904"]);
    // Drawings connect nothing.
    assert_eq!(netlist(&p).nets, netlist(&example()).nets);
}

#[test]
fn new_drawings_of_both_with_the_same_id_are_two() {
    let base = with_drawings();
    let line = |x: f64| SheetDrawing::new("d950", SheetShape::Line { pts: vec![[x, 0.0], [x, 50.0]], closed: false });
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine.sheets[0].drawings.push(line(1.0));
    theirs.sheets[0].drawings.push(line(2.0));
    let m = merged(&base, &mine, &theirs, &[]);
    assert_eq!((m.open, m.project.sheets[0].drawings.len()), (0, 5));
    assert_eq!(texts(&m.changes).iter().filter(|t| t.ends_with(": Add a line")).count(), 2);
}

#[test]
fn what_is_kept_for_another_program_follows_the_part() {
    let base = example();
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    add_resistor(&mut mine, 90, "R9", "1k", 0.0);
    add_resistor(&mut theirs, 90, "R9", "22k", 80.0);
    theirs.configurations[0].foreign.entry("kicad".into()).or_default().insert("/|p90".into(), vec!["(in_bom no)".into()]);
    let m = merged(&base, &mine, &theirs, &[]);
    let source = m.project.configurations[0].foreign["kicad"].keys().next().unwrap();
    let id = source.strip_prefix("/|").unwrap();
    assert_eq!(m.project.sheets[0].parts.iter().find(|p| p.id == id).unwrap().value, "22k");
}

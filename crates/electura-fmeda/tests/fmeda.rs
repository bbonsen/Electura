//! The calculation against published examples, and the checks.
//!
//! The four steps of the example with ISO 26262 are from the training slides "Functional safety:
//! FMEDA" of Texas Instruments (SLYP685): sensor, microcontroller and fan, then a watchdog, then a
//! warning light, then better coverage and a second fan. For IEC 61508 no complete example with
//! numbers was found in public, so its formulas are worked out by hand below, step by step.

use electura_core::netlist::Severity;
use electura_core::safety::*;
use electura_core::{Part, Project};
use electura_fmeda::{calculate, confirm, draft, import, judge, DraftOptions, Fmeda, GoalResult, Judgement, Verdict};
use std::collections::BTreeMap;

fn close(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

/// A project with one part of the built-in library for each `(reference, symbol, value)`.
fn project(parts: &[(&str, &str, &str)]) -> Project {
    let library = electura_library::builtin();
    let mut p = Project::new("Test");
    for (i, (reference, symbol, value)) in parts.iter().enumerate() {
        let id = format!("builtin:{symbol}");
        let s = library.iter().find(|s| s.id == id).unwrap_or_else(|| panic!("no {id}"));
        p.symbols.insert(id.clone(), s.clone());
        let part = Part { id: format!("p{i}"), symbol: id, unit: 1, reference: reference.to_string(), value: value.to_string(), ..Part::default() };
        p.sheets[0].parts.push(part);
    }
    p
}

fn effect(kind: EffectKind, mechanism: Option<&str>, reported_by: Option<&str>) -> FailureEffect {
    FailureEffect { kind, mechanism: mechanism.map(Into::into), reported_by: reported_by.map(Into::into), note: String::new(), suggested: false }
}

fn goal(target: &str) -> SafetyGoal {
    SafetyGoal { id: "g".into(), name: "Goal".into(), target: target.into(), ..SafetyGoal::default() }
}

/// Give a part its rate and failure modes.
fn enter(p: &mut Project, i: usize, rate: f64, modes: &[(f64, FailureEffect)]) {
    let part = p.sheets[0].parts[i].clone();
    // Some symbols of the library bring a footprint along.
    let footprint = p.symbols[&part.symbol].props.get("footprint").cloned().unwrap_or_default();
    let entry = SafetyPart {
        class: "other".into(),
        rate: Some(rate),
        basis: RateBasis::Own,
        source: "example".into(),
        modes: modes.iter().enumerate().map(|(n, (share, e))| FailureMode { name: format!("m{n}"), share: *share, effects: [("g".to_string(), e.clone())].into() }).collect(),
        checked: PartIdentity { value: part.value, footprint, ..PartIdentity::default() },
    };
    p.safety.get_or_insert_default().parts.insert(format!("/|{}", part.id), entry);
}

fn value(g: &GoalResult, id: &str) -> f64 {
    g.metrics.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("no {id}")).value.unwrap()
}

fn codes(f: &Fmeda) -> Vec<&'static str> {
    f.issues.iter().filter(|i| i.severity == Severity::Error).map(|i| i.code).collect()
}

/// Step 1 to 4 of the example.
fn example(step: usize) -> Project {
    use EffectKind::*;
    let mut parts = vec![("U1", "LM75", "sensor"), ("U2", "ATmega328P-AU", "MCU"), ("M1", "Motor_DC", "fan")];
    if step >= 2 {
        parts.push(("U3", "NE555", "watchdog"));
    }
    if step >= 3 {
        parts.push(("D1", "LED", "light"));
    }
    if step >= 4 {
        parts.push(("M2", "Motor_DC", "fan"));
    }
    let mut p = project(&parts);
    let coverage = if step >= 4 { 99.0 } else { 90.0 };
    let reported = if step >= 3 { 100.0 } else { 0.0 };
    p.safety = Some(Safety {
        goals: vec![goal("B")],
        mechanisms: vec![SafetyMechanism { id: "sm1".into(), name: "Watchdog".into(), coverage: Some(coverage), latent_coverage: Some(reported) }],
        ..Safety::default()
    });
    enter(&mut p, 0, 1.0, &[(100.0, effect(Violates, None, None))]);
    let sm1 = (step >= 2).then_some("sm1");
    enter(&mut p, 1, 100.0, &[(50.0, effect(Violates, sm1, None)), (50.0, effect(Safe, None, None))]);
    let fan = effect(if step >= 4 { Contributes } else { Violates }, None, None);
    enter(&mut p, 2, 10.0, &[(50.0, fan.clone()), (50.0, effect(Safe, None, None))]);
    if step >= 2 {
        enter(&mut p, 3, 10.0, &[(100.0, effect(Contributes, None, None))]);
    }
    if step >= 3 {
        enter(&mut p, 4, 1.0, &[(100.0, effect(Unrelated, None, None))]);
    }
    if step >= 4 {
        enter(&mut p, 5, 10.0, &[(50.0, fan), (50.0, effect(Safe, None, None))]);
    }
    p
}

#[test]
fn the_published_example_for_iso_26262() {
    // Total, single-point and residual, latent, SPFM, LFM, PMHF.
    let published = [
        (1, 111.0, 56.0, 0.0, 49.5, 100.0, 56.0),
        (2, 121.0, 11.0, 55.0, 90.9, 50.0, 66.0),
        (3, 121.0, 11.0, 10.0, 90.9, 90.9, 21.0),
        (4, 131.0, 1.5, 20.0, 98.8, 84.5, 21.5),
    ];
    for (step, total, harm, latent, spfm, lfm, pmhf) in published {
        let f = calculate(&example(step));
        assert_eq!(codes(&f), Vec::<&str>::new(), "step {step}");
        let g = &f.goals[0];
        close(g.total, total, 1e-9);
        close(g.sums.single + g.sums.residual, harm, 1e-9);
        close(g.sums.latent, latent, 1e-9);
        close(value(g, "spfm"), spfm, 0.06);
        close(value(g, "lfm"), lfm, 0.06);
        close(value(g, "pmhf"), pmhf, 1e-9);
    }
}

#[test]
fn a_target_is_reached_or_missed_and_the_failures_in_the_way_are_named() {
    let f = calculate(&example(1));
    let g = &f.goals[0];
    assert_eq!((g.verdict, g.met), (Verdict::Missed, Some(false)));
    // 50 of the 56 FIT are the microcontroller's; without them 6 of 111 are left, 94.6 %.
    assert_eq!((g.contributors[0].reference.as_str(), g.in_the_way), ("U2", Some(1)));
    close(g.contributors[0].percent, 100.0 * 50.0 / 56.0, 1e-9);
    close(g.contributors[0].if_covered.unwrap(), 100.0 * (1.0 - 6.5 / 111.0), 1e-9);

    assert_eq!(calculate(&example(3)).goals[0].verdict, Verdict::Reached);
    let mut d = example(4);
    d.safety.as_mut().unwrap().goals[0].target = "D".into();
    assert_eq!(calculate(&d).goals[0].verdict, Verdict::Missed);
    d.safety.as_mut().unwrap().goals[0].target = "A".into();
    let a = &calculate(&d).goals[0];
    assert_eq!((a.verdict, a.met, a.in_the_way), (Verdict::NoLimit, None, None));
}

#[test]
fn pairs_of_faults_need_the_lifetime() {
    // Step 2: 11 left over, 55 latent, none detected, in 10 000 h: ½ · 55² · 10⁻⁹ · 10⁴.
    let f = calculate(&example(2));
    close(value(&f.goals[0], "pairs"), 11.0 + 0.5 * 55.0 * 55.0 * 1e-5, 1e-9);
}

/// One channel with 100 FIT dangerous, 90 % of it detected, and 100 FIT safe.
fn iec(target: &str, architecture: &str, low_demand: bool) -> Project {
    let mut p = project(&[("U1", "LM75", "x")]);
    p.safety = Some(Safety {
        standard: SafetyStandard::Iec61508,
        goals: vec![SafetyGoal { architecture: architecture.into(), low_demand, beta: 10.0, beta_detected: 5.0, ..goal(target) }],
        mechanisms: vec![SafetyMechanism { id: "t".into(), name: "Test".into(), coverage: Some(90.0), latent_coverage: None }],
        ..Safety::default()
    });
    enter(&mut p, 0, 200.0, &[(50.0, effect(EffectKind::Violates, Some("t"), None)), (50.0, effect(EffectKind::Safe, None, None))]);
    p
}

#[test]
fn iec_61508_by_hand() {
    let one = calculate(&iec("2", "1oo1", false));
    assert_eq!(codes(&one), Vec::<&str>::new());
    let g = &one.goals[0];
    // (100 + 90) / 200 and 90 / 100.
    close(value(g, "sff"), 95.0, 1e-9);
    close(value(g, "dc"), 90.0, 1e-9);
    close(value(g, "pfh"), 10e-9, 1e-18);
    // Type B, 90 to 99 %, no fault tolerance: SIL 2.
    assert_eq!((value(g, "architecture"), g.verdict), (2.0, Verdict::Reached));
    assert_eq!(calculate(&iec("3", "1oo1", false)).goals[0].verdict, Verdict::Missed);

    // Down time of a channel: 0.1 · (4380 + 8) + 0.9 · 8 = 446 h; of two: 0.1 · (2920 + 8) + 7.2 = 300 h.
    let pfd = |a: &str| value(&calculate(&iec("2", a, true)).goals[0], "pfd");
    close(pfd("1oo1"), 1e-7 * 446.0, 1e-15);
    close(pfd("2oo2"), 2e-7 * 446.0, 1e-15);
    // Independent part: 0.95 · 90 + 0.9 · 10 = 94.5 FIT. Common: 0.05 · 90 FIT · 8 h + 0.1 · 10 FIT · 4388 h.
    let common = 4.5e-9 * 8.0 + 1e-9 * 4388.0;
    close(pfd("1oo2"), 2.0 * 94.5e-9 * 94.5e-9 * 446.0 * 300.0 + common, 1e-15);
    close(pfd("2oo3"), 6.0 * 94.5e-9 * 94.5e-9 * 446.0 * 300.0 + common, 1e-15);
    let pfh = |a: &str| value(&calculate(&iec("2", a, false)).goals[0], "pfh");
    close(pfh("2oo2"), 20e-9, 1e-18);
    close(pfh("1oo2"), 2.0 * 94.5e-9 * 9e-9 * 446.0 + 1e-9, 1e-18);
    close(pfh("2oo3"), 6.0 * 94.5e-9 * 9e-9 * 446.0 + 1e-9, 1e-18);
}

#[test]
fn the_architecture_limits_the_level() {
    // The example of a smart sensor in the slides of NTNU: type B with a safe failure fraction of
    // 85 % reaches SIL 1 alone and SIL 2 with one more channel.
    let with = |architecture: &str, element| {
        let mut p = iec("2", architecture, false);
        let s = p.safety.as_mut().unwrap();
        s.mechanisms[0].coverage = Some(70.0);
        s.goals[0].element = element;
        let f = calculate(&p);
        close(value(&f.goals[0], "sff"), 85.0, 1e-9);
        (value(&f.goals[0], "architecture"), f.goals[0].verdict)
    };
    assert_eq!(with("1oo1", ElementType::B), (1.0, Verdict::Missed));
    assert_eq!(with("1oo2", ElementType::B), (2.0, Verdict::Reached));
    assert_eq!(with("1oo1", ElementType::A), (2.0, Verdict::Reached));
}

#[test]
fn what_is_open_makes_it_incomplete_whatever_the_numbers_say() {
    let good = example(3);
    assert_eq!(calculate(&good).goals[0].verdict, Verdict::Reached);
    let with = |change: &dyn Fn(&mut Project)| {
        let mut p = good.clone();
        change(&mut p);
        let f = calculate(&p);
        assert_eq!(f.goals[0].verdict, Verdict::Incomplete);
        codes(&f)
    };
    let part = |p: &mut Project, i: usize, f: &dyn Fn(&mut SafetyPart)| f(p.safety.as_mut().unwrap().parts.get_mut(&format!("/|p{i}")).unwrap());
    assert_eq!(with(&|p| part(p, 0, &|x| x.rate = None)), ["no-rate"]);
    assert_eq!(with(&|p| part(p, 0, &|x| x.modes[0].share = 90.0)), ["shares"]);
    assert_eq!(with(&|p| part(p, 0, &|x| x.modes.clear())), ["no-modes"]);
    assert_eq!(with(&|p| part(p, 0, &|x| x.modes[0].effects.clear())), ["not-judged"]);
    assert_eq!(with(&|p| part(p, 0, &|x| x.modes[0].effects.get_mut("g").unwrap().suggested = true)), ["not-accepted"]);
    assert_eq!(with(&|p| p.safety.as_mut().unwrap().mechanisms[0].coverage = None), ["mechanism-coverage"]);
    assert_eq!(with(&|p| p.safety.as_mut().unwrap().mechanisms.clear()), ["mechanism-gone"]);
    assert_eq!(with(&|p| p.safety.as_mut().unwrap().goals[0].target = "3".into()), ["no-target"]);
    assert_eq!(with(&|p| p.sheets[0].parts[1].value = "other MCU".into()), ["part-changed"]);
    assert_eq!(with(&|p| drop(p.sheets[0].parts.remove(4))), ["part-gone"]);
    assert_eq!(with(&|p| drop(p.safety.as_mut().unwrap().parts.remove("/|p0"))), ["no-entry"]);
    // A coverage that is no number of percent covers nothing.
    let mut p = good.clone();
    p.safety.as_mut().unwrap().mechanisms[0].coverage = Some(900.0);
    let f = calculate(&p);
    assert_eq!((codes(&f), f.goals[0].sums.residual), (vec!["mechanism-coverage"], 50.0));

    // Effects that only the other standard knows have not been judged for this one.
    let mut p = good.clone();
    p.safety.as_mut().unwrap().standard = SafetyStandard::Iec61508;
    p.safety.as_mut().unwrap().goals[0].target = "2".into();
    assert_eq!(codes(&calculate(&p)), ["not-judged"]);
}

#[test]
fn a_part_that_is_not_fitted_does_not_count_and_is_not_gone() {
    let mut p = example(1);
    p.sheets[0].parts[1].dnp = true;
    let f = calculate(&p);
    assert_eq!((codes(&f), f.parts.len()), (vec![], 2));
    close(f.goals[0].total, 11.0, 1e-9);
    // Tidying up keeps it for the configuration that fits it.
    let kept = draft(&mut p, &DraftOptions { tidy: true, ..DraftOptions::default() }).unwrap();
    assert_eq!((kept.removed, p.safety.unwrap().parts.len()), (0, 3));
}

#[test]
fn nothing_is_judged_by_itself() {
    let mut p = project(&[("R1", "R", "1k"), ("C1", "C", "100n"), ("U1", "NE555", "NE555"), ("U2", "MAX7219", "MAX7219"), ("H1", "MountingHole", ""), ("Q1", "2N7002", "2N7002")]);
    p.sheets[0].parts[1].props.insert("footprint".into(), "kicad:Capacitor_SMD:C_0603_1608Metric".into());
    let d = draft(&mut p, &DraftOptions::default()).unwrap();
    assert_eq!(d.filled.len(), 6);
    assert_eq!(d.unknown, ["U2"]);
    let f = calculate(&p);
    let names: BTreeMap<&str, &str> = f.parts.iter().map(|x| (x.reference.as_str(), x.class_name.as_str())).collect();
    assert_eq!(names["R1"], "Film resistor");
    assert_eq!(names["C1"], "Ceramic chip capacitor");
    assert_eq!(names["U1"], "Linear, up to 100 transistors");
    assert_eq!(names["Q1"], "MOSFET or JFET");
    assert_eq!(codes(&f), ["no-goals", "no-rate", "no-modes"]);
    assert_eq!(f.parts.iter().find(|x| x.reference == "R1").unwrap().rate, Some(700.0));

    let safety = p.safety.as_mut().unwrap();
    safety.goals.push(goal("B"));
    assert!(safety.parts.values().flat_map(|x| &x.modes).all(|m| m.effects.is_empty()));
    let f = calculate(&p);
    let open = f.issues.iter().find(|i| i.code == "not-judged").unwrap();
    assert_eq!(open.refs, ["C1", "Q1", "R1", "U1"]);
    assert_eq!(f.goals[0].verdict, Verdict::Incomplete);

    // The rate follows the place of use, but not when somebody entered it.
    let safety = p.safety.as_mut().unwrap();
    safety.mission.environment = Environment::Benign;
    safety.parts.get_mut("/|p1").unwrap().basis = RateBasis::Own;
    draft(&mut p, &DraftOptions { refresh: true, ..DraftOptions::default() }).unwrap();
    let rate = |i: usize| p.safety.as_ref().unwrap().parts[&format!("/|p{i}")].rate;
    assert_eq!((rate(0), rate(1)), (Some(37.0), Some(1300.0)));
}

#[test]
fn judging_and_confirming() {
    let mut p = project(&[("R1", "R", "1k"), ("R2", "R", "2k")]);
    let ask = |refs: &[&str], mode: Option<&str>, kind, mechanism: Option<&str>| Judgement {
        refs: refs.iter().map(|r| r.to_string()).collect(),
        goal: "g".into(),
        mode: mode.map(Into::into),
        kind,
        mechanism: mechanism.map(Into::into),
        reported_by: None,
        note: String::new(),
        suggested: false,
    };
    assert!(judge(&mut p, &ask(&["R1"], None, Some(EffectKind::Safe), None)).is_err());
    draft(&mut p, &DraftOptions::default()).unwrap();
    p.safety.as_mut().unwrap().goals.push(goal("B"));
    assert_eq!(judge(&mut p, &ask(&["R1", "R2"], None, Some(EffectKind::Violates), None)), Ok(6));
    assert_eq!(judge(&mut p, &ask(&["R2"], Some("Short"), Some(EffectKind::Safe), None)), Ok(1));
    assert_eq!(codes(&calculate(&p)), Vec::<&str>::new());
    assert!(judge(&mut p, &ask(&["R3"], None, Some(EffectKind::Safe), None)).unwrap_err().contains("R3"));
    assert!(judge(&mut p, &ask(&["R1"], None, Some(EffectKind::Violates), Some("no"))).is_err());
    assert_eq!(judge(&mut p, &ask(&["R1"], Some("Open"), None, None)), Ok(1));
    assert_eq!(codes(&calculate(&p)), ["not-judged"]);

    // Another kind of component: what was said about failures of the same name stays.
    judge(&mut p, &ask(&["R1"], Some("Open"), Some(EffectKind::Violates), None)).unwrap();
    draft(&mut p, &DraftOptions { refs: Some(vec!["R1".into()]), class: Some("resistor-network".into()), ..DraftOptions::default() }).unwrap();
    assert_eq!(codes(&calculate(&p)), Vec::<&str>::new());

    p.sheets[0].parts[0].value = "1k1".into();
    assert_eq!(codes(&calculate(&p)), ["part-changed"]);
    confirm(&mut p, &["R1".into()]).unwrap();
    assert_eq!(codes(&calculate(&p)), Vec::<&str>::new());
}

#[test]
fn rates_from_a_table() {
    let mut p = project(&[("R1", "R", "1k"), ("R2", "R", "2k"), ("U1", "MAX7219", "MAX7219"), ("C1", "C", "100n")]);
    p.sheets[0].parts[1].props.insert("mpn".into(), "RC0603-2K".into());
    let text = "ref;part;class;rate (FIT);mode;share (%);source\n\
                ;;resistor-film;0,2;Open;60;Maker A\n;;;;Drift;40;\n\
                ;rc0603-2k;;0,1;;;\n\
                U1;;;12,5;No output;50 %;Maker B\nU1;;;12,5;Wrong output;50;\n\
                ;LM358;;9;;;\n";
    let r = import(&mut p, text, "rates.csv").unwrap();
    assert_eq!((r.filled, r.unused), (vec!["R1".to_string(), "R2".into(), "U1".into()], vec!["LM358".to_string()]));
    let part = |i: usize| &p.safety.as_ref().unwrap().parts[&format!("/|p{i}")];
    assert_eq!((part(0).rate, part(0).source.as_str(), part(0).modes.len()), (Some(0.2), "Maker A", 2));
    assert_eq!((part(1).rate, part(1).modes.len(), part(1).basis), (Some(0.1), 3, RateBasis::Table));
    assert!(part(1).source.starts_with("rates.csv; failure modes: MIL-HDBK-338B"), "{}", part(1).source);
    assert_eq!((part(2).rate, part(2).modes[1].name.as_str(), part(2).modes[1].share), (Some(12.5), "Wrong output", 50.0));
    assert_eq!(part(3).basis, RateBasis::Handbook);

    for (bad, why) in [
        ("", "empty"),
        ("a,b\n1,2\n", "needs a column"),
        ("ref,rate\nR1,abc\n", "'abc'"),
        ("ref,rate\nR1,-1\n", "'-1'"),
        ("ref,rate\nR1,1\nR1,2\n", "second"),
        ("class,rate\nwheel,1\n", "wheel"),
        ("ref,rate,mode\nR1,1,Open\n", "belong together"),
        ("ref,rate,mode,share\nR1,1,Open,50\nR1,1,open,50\n", "twice"),
    ] {
        let e = import(&mut p.clone(), bad, "x").unwrap_err();
        assert!(e.contains(why), "{bad:?}: {e}");
    }
}

#[test]
fn a_component_that_cannot_hurt_is_pointed_out() {
    let mut p = example(1);
    enter(&mut p, 0, 1000.0, &[(100.0, effect(EffectKind::Safe, None, None))]);
    let f = calculate(&p);
    let w = f.issues.iter().find(|i| i.code == "all-safe").unwrap();
    assert_eq!((w.severity, w.refs.as_slice()), (Severity::Warning, ["U1".to_string()].as_slice()));
    // Nothing related at all is no way to reach a target.
    for i in 0..3 {
        enter(&mut p, i, 1.0, &[(100.0, effect(EffectKind::Unrelated, None, None))]);
    }
    let f = calculate(&p);
    assert_eq!((codes(&f), f.goals[0].verdict), (vec!["nothing-related"], Verdict::Incomplete));
}

#[test]
fn a_missing_effect_is_an_error_and_not_a_safe_failure() {
    assert!(serde_json::from_str::<FailureEffect>("{}").is_err());
    let m: FailureMode = serde_json::from_str(r#"{"name":"Open","share":100}"#).unwrap();
    assert!(m.effects.is_empty());
}

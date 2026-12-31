//! The FMEDA as a workbook that calculates by itself, and as CSV.
//!
//! The workbook has formulas from the failure rate of a component to the metrics, so that a reader
//! can follow and check every number. Coverages are kept in one place, the sheet "Mechanisms".

use crate::calc::{coverages, digits, fault_tolerance, split, Fmeda, GoalResult, Metric, PartResult, Split, Verdict};
use crate::xlsx::{cell, column, formula, number, sheet_names, text, write, Look, Sheet, Value};
use electura_core::bom;
use electura_core::netlist::Severity;
use electura_core::safety::*;
use electura_core::Project;

fn standard(s: SafetyStandard) -> &'static str {
    match s {
        SafetyStandard::Iso26262 => "ISO 26262",
        SafetyStandard::Iec61508 => "IEC 61508",
    }
}

fn level(s: SafetyStandard, target: &str) -> String {
    format!("{} {target}", if s == SafetyStandard::Iso26262 { "ASIL" } else { "SIL" })
}

fn effect_name(s: SafetyStandard, kind: EffectKind) -> &'static str {
    match (kind, s) {
        (EffectKind::Violates, SafetyStandard::Iso26262) => "Violates",
        (EffectKind::Violates, SafetyStandard::Iec61508) => "Dangerous",
        (EffectKind::Contributes, _) => "With another",
        (EffectKind::Safe, _) => "Safe",
        (EffectKind::Unrelated, _) => "Not related",
    }
}

fn verdict(v: Verdict) -> (&'static str, Look) {
    match v {
        Verdict::Reached => ("Reached", Look::Good),
        Verdict::Missed => ("Missed", Look::Bad),
        Verdict::Incomplete => ("Incomplete", Look::Open),
        Verdict::NoLimit => ("No limits for this target", Look::Bold),
    }
}

fn basis(part: &SafetyPart) -> &'static str {
    match part.basis {
        RateBasis::Handbook => "Handbook",
        RateBasis::Table => "Table",
        RateBasis::Own => "Entered",
    }
}

fn effect<'a>(safety: &'a Safety, part: &PartResult, mode: usize, goal: &str) -> Option<&'a FailureEffect> {
    safety.parts.get(part.entry.as_ref()?)?.modes.get(mode)?.effects.get(goal)
}

/// The note of an effect. A suggestion nobody has accepted is told from a decision.
fn note(e: &FailureEffect) -> String {
    match (e.suggested, e.note.is_empty()) {
        (false, _) => e.note.clone(),
        (true, true) => "Suggested, not accepted".into(),
        (true, false) => format!("Suggested, not accepted: {}", e.note),
    }
}

fn mechanism<'a>(safety: &'a Safety, id: &Option<String>) -> Option<(usize, &'a SafetyMechanism)> {
    safety.mechanisms.iter().enumerate().find(|m| Some(&m.1.id) == id.as_ref())
}

/// The part of the split a column shows.
type Pick = fn(&Split) -> f64;

/// Every failure mode with its split for every goal, one below the other.
pub fn csv(project: &Project, result: &Fmeda) -> String {
    let empty = Safety::default();
    let safety = project.safety.as_ref().unwrap_or(&empty);
    let iso = safety.standard == SafetyStandard::Iso26262;
    let columns: &[(&str, Pick)] = if iso {
        &[("Single-point (FIT)", |s| s.single), ("Residual (FIT)", |s| s.residual), ("Latent (FIT)", |s| s.latent), ("Detected (FIT)", |s| s.detected), ("Safe (FIT)", |s| s.safe)]
    } else {
        &[("Dangerous undetected (FIT)", |s| s.undetected), ("Dangerous detected (FIT)", |s| s.detected), ("Safe (FIT)", |s| s.safe)]
    };
    let mut head: Vec<String> =
        ["Goal", "Target", "Reference", "Value", "Part number", "Kind", "Rate (FIT)", "Source", "Failure mode", "Share (%)", "Rate of the mode (FIT)", "Effect", "Mechanism", "Coverage (%)", "Reported by", "Reported (%)", "Note"].map(String::from).to_vec();
    head.extend(columns.iter().map(|c| c.0.to_string()));
    let mut lines = vec![head];
    // Shortest text that reads back as the same number.
    let plain = |x: Option<f64>| x.map_or(String::new(), |x| x.to_string());
    for g in &result.goals {
        for p in &result.parts {
            let entry = p.entry.as_ref().and_then(|e| safety.parts.get(e));
            let start = vec![g.name.clone(), level(safety.standard, &g.target), p.reference.clone(), p.value.clone(), p.mpn.clone(), p.class_name.clone(), plain(p.rate), entry.map_or(String::new(), |e| e.source.clone())];
            if p.modes.is_empty() {
                lines.push([start.clone(), vec![String::new(); 9 + columns.len()]].concat());
            }
            for (i, m) in p.modes.iter().enumerate() {
                let e = effect(safety, p, i, &g.id);
                let (covered, reported) = e.map_or((0.0, 0.0), |e| coverages(safety, e));
                let named = |id: &Option<String>| mechanism(safety, id).map_or(String::new(), |m| m.1.name.clone());
                let mut line = start.clone();
                line.extend([
                    m.name.clone(),
                    plain(Some(m.share)),
                    plain(m.rate),
                    e.map_or("Not judged".into(), |e| effect_name(safety.standard, e.kind).to_string()),
                    e.map_or(String::new(), |e| named(&e.mechanism)),
                    e.filter(|e| e.mechanism.is_some()).map_or(String::new(), |_| plain(Some(covered * 100.0))),
                    e.map_or(String::new(), |e| named(&e.reported_by)),
                    e.filter(|e| e.reported_by.is_some() || e.mechanism.is_some()).map_or(String::new(), |_| plain(Some(reported * 100.0))),
                    e.map_or(String::new(), note),
                ]);
                let s = m.splits.get(&g.id);
                line.extend(columns.iter().map(|c| plain(s.map(c.1))));
                lines.push(line);
            }
        }
    }
    bom::csv(lines)
}

/// Cells of the sheet "Mechanisms": the first mechanism stands in this row.
const FIRST_MECHANISM: usize = 4;

/// Columns of the sheet of a goal.
const RATE: usize = 5;
const SHARE: usize = 8;
const MODE_RATE: usize = 9;
const EFFECT: usize = 10;
const MECHANISM: usize = 11;
const COVERED: usize = 12;
const REPORTED: usize = 14;
const FIRST_SPLIT: usize = 15;
const FIRST_ROW: usize = 5;

struct Metrics {
    /// Row of each metric on the sheet of its goal, by id.
    rows: Vec<(&'static str, usize)>,
    sheet: String,
}

fn labelled(sheet: &mut Sheet, label: &str, value: Option<(Value, Look)>, note: &str) -> usize {
    sheet.row(vec![text(label, Look::Plain), None, None, None, value, text(note, Look::Plain)])
}

fn goal_sheet(name: &str, safety: &Safety, result: &Fmeda, goal: &SafetyGoal, r: &GoalResult) -> (Sheet, Metrics) {
    let iso = safety.standard == SafetyStandard::Iso26262;
    let splits: &[(&str, Pick)] = if iso {
        &[("Single-point, FIT", |s| s.single), ("Residual, FIT", |s| s.residual), ("Latent, FIT", |s| s.latent), ("Detected, FIT", |s| s.detected), ("Safe, FIT", |s| s.safe)]
    } else {
        &[("Dangerous undetected, FIT", |s| s.undetected), ("Dangerous detected, FIT", |s| s.detected), ("Safe, FIT", |s| s.safe)]
    };
    let mut s = Sheet::new(name, &[9.0, 16.0, 20.0, 26.0, 11.0, 32.0, 24.0, 9.0, 11.0, 13.0, 20.0, 11.0, 20.0, 11.0, 12.0, 12.0, 12.0, 12.0, 12.0, 40.0]);
    s.texts(&[&goal.name], Look::Title);
    s.texts(&[&format!("{}, target {}", standard(safety.standard), level(safety.standard, &goal.target))], Look::Plain);
    s.row(vec![]);
    let mut head = vec!["Reference", "Value", "Part number", "Kind", "Rate, FIT", "Source of rate and shares", "Failure mode", "Share, %", "Rate of the mode, FIT", "Effect", "Mechanism", "Covered, %", "Reported by", "Reported, %"];
    head.extend(splits.iter().map(|x| x.0));
    if !iso {
        head.extend(["", ""]);
    }
    head.push("Note");
    s.texts(&head, Look::Head);
    s.freeze = FIRST_ROW - 1;

    for p in &result.parts {
        let entry = p.entry.as_ref().and_then(|e| safety.parts.get(e));
        let first = s.next();
        let last = first + p.modes.len().max(1) - 1;
        let source = entry.map_or(String::new(), |e| if e.source.is_empty() { basis(e).to_string() } else { e.source.clone() });
        let start = |row: usize| {
            let rate = if row == first { p.rate.and_then(|r| number(r, Look::Number)) } else { formula(cell(RATE, first), p.rate.unwrap_or(0.0), Look::Number) };
            let once = |t: &str| if row == first { text(t, Look::Plain) } else { None };
            vec![text(&p.reference, Look::Plain), text(&p.value, Look::Plain), once(&p.mpn), once(&p.class_name), rate, once(&source)]
        };
        if p.modes.is_empty() {
            let row = s.next();
            s.row(start(row));
        }
        for (i, m) in p.modes.iter().enumerate() {
            let row = s.next();
            let at = |c: usize| cell(c, row);
            let mut cells = start(row);
            cells.push(text(&m.name, Look::Plain));
            cells.push(number(m.share, Look::Number));
            let shares = format!("SUM({}${first}:{}${last})", column(SHARE), column(SHARE));
            cells.push(formula(format!("IF({shares}>0,{}*{}/{shares},0)", at(RATE), at(SHARE)), m.rate.unwrap_or(0.0), Look::Number));
            let e = effect(safety, p, i, &goal.id);
            let Some(e) = e else {
                cells.push(text("Not judged", Look::Open));
                s.row(cells);
                continue;
            };
            let (covered, reported) = coverages(safety, e);
            let (by, reporter) = (mechanism(safety, &e.mechanism), mechanism(safety, &e.reported_by));
            let of = |m: Option<(usize, &SafetyMechanism)>, col: &str, value: f64| m.and_then(|(i, _)| formula(format!("Mechanisms!${col}${}", FIRST_MECHANISM + i), value * 100.0, Look::Number));
            cells.push(text(effect_name(safety.standard, e.kind), Look::Plain));
            cells.push(by.and_then(|m| text(&m.1.name, Look::Plain)));
            cells.push(of(by, "B", covered));
            cells.push(reporter.and_then(|m| text(&m.1.name, Look::Plain)));
            cells.push(if reporter.is_some() { of(reporter, "B", reported) } else if iso { of(by, "C", reported) } else { None });
            let (rate, kind, c, l) = (at(MODE_RATE), at(EFFECT), format!("{}/100", at(COVERED)), format!("{}/100", at(REPORTED)));
            let formulas: Vec<String> = if iso {
                vec![
                    format!("IF(AND({kind}=\"Violates\",{}=\"\"),{rate},0)", at(MECHANISM)),
                    format!("IF(AND({kind}=\"Violates\",{}<>\"\"),{rate}*(1-{c}),0)", at(MECHANISM)),
                    format!("IF({kind}=\"Violates\",{rate}*{c}*(1-{l}),IF({kind}=\"With another\",{rate}*(1-{l}),0))"),
                    format!("IF({kind}=\"Violates\",{rate}*{c}*{l},IF({kind}=\"With another\",{rate}*{l},0))"),
                    format!("IF({kind}=\"Safe\",{rate},0)"),
                ]
            } else {
                vec![format!("IF({kind}=\"Dangerous\",{rate}*(1-{c}),0)"), format!("IF({kind}=\"Dangerous\",{rate}*{c},0)"), format!("IF({kind}=\"Safe\",{rate},0)")]
            };
            let value = split(safety, e, m.rate.unwrap_or(0.0));
            cells.extend(formulas.into_iter().zip(splits).map(|(f, x)| formula(f, (x.1)(&value), Look::Number)));
            if !iso {
                cells.extend([None, None]);
            }
            cells.push(text(&note(e), Look::Plain));
            s.row(cells);
        }
    }
    let last = s.next().max(FIRST_ROW + 1) - 1;
    let sum_row = s.next();
    let mut sums = vec![text("Sum", Look::Bold)];
    sums.resize(FIRST_SPLIT - 1, None);
    for (i, x) in splits.iter().enumerate() {
        let c = column(FIRST_SPLIT + i);
        sums.push(formula(format!("SUM({c}{FIRST_ROW}:{c}{last})"), (x.1)(&r.sums), Look::Number));
    }
    s.row(sums);
    s.row(vec![]);

    let sum = |i: usize| cell(FIRST_SPLIT + i, sum_row);
    s.texts(&["Result", "", "", "", "Value", "Unit"], Look::Head);
    let m = &safety.mission;
    let value = |id: &str| r.metrics.iter().find(|m| m.id == id).and_then(|m| m.value).unwrap_or(0.0);
    let name = |id: &str| r.metrics.iter().find(|m| m.id == id).map_or("", |m| m.name);
    let mut rows = vec![];
    if iso {
        let total = labelled(&mut s, "All failures", formula(format!("SUM({}:{})", sum(0), sum(4)), r.total, Look::Number), "FIT");
        let harm = labelled(&mut s, "Single-point and residual", formula(format!("{}+{}", sum(0), sum(1)), r.sums.single + r.sums.residual, Look::Number), "FIT");
        let (total, harm) = (cell(RATE, total), cell(RATE, harm));
        let life = cell(RATE, labelled(&mut s, "Hours of operation", number(m.lifetime, Look::Number), "h"));
        let mut say = |id: &'static str, f: String, unit: &str| rows.push((id, labelled(&mut s, name(id), formula(f, value(id), Look::Number), unit)));
        say("spfm", format!("IF({total}>0,100*(1-{harm}/{total}),0)"), "%");
        say("lfm", format!("IF({total}-{harm}>0,100*(1-{}/({total}-{harm})),0)", sum(2)), "%");
        say("pmhf", format!("{harm}+{}", sum(2)), "FIT");
        say("pairs", format!("{harm}+0.5*{0}*({0}+{1})*{life}*1E-9", sum(2), sum(3)), "FIT");
    } else {
        let (du, dd, safe) = (sum(0), sum(1), sum(2));
        let total = cell(RATE, labelled(&mut s, "All failures", formula(format!("SUM({du}:{safe})"), r.total, Look::Number), "FIT"));
        let entered = |s: &mut Sheet, label: &str, x: f64, unit: &str| cell(RATE, labelled(s, label, number(x, Look::Number), unit));
        let test = entered(&mut s, "Hours between tests", m.proof_test, "h");
        let repair = entered(&mut s, "Repair after a test", m.repair, "h");
        let restore = entered(&mut s, "Repair after a detected failure", m.restoration, "h");
        let beta = entered(&mut s, "Common cause, undetected (β)", goal.beta, "%");
        let beta_d = entered(&mut s, "Common cause, detected (βD)", goal.beta_detected, "%");
        let (l_du, l_dd) = (r.sums.undetected * 1e-9, r.sums.detected * 1e-9);
        let l_d = l_du + l_dd;
        let down = |n: f64| if l_d > 0.0 { l_du / l_d * (m.proof_test / n + m.repair) + l_dd / l_d * m.restoration } else { 0.0 };
        let mut down_row = |label: &str, n: f64| {
            let f = format!("IF({du}+{dd}>0,({du}*({test}/{n}+{repair})+{dd}*{restore})/({du}+{dd}),0)");
            cell(RATE, labelled(&mut s, label, formula(f, down(n), Look::Number), "h"))
        };
        let (channel, both) = (down_row("Mean down time of a channel", 2.0), down_row("Mean down time of two channels", 3.0));
        let (u, d) = (format!("{du}*1E-9"), format!("({du}+{dd})*1E-9"));
        let alone = format!("((1-{beta_d}/100)*{dd}+(1-{beta}/100)*{du})*1E-9");
        let pairs = if goal.architecture == "2oo3" { 6 } else { 2 };
        let id = if goal.low_demand { "pfd" } else { "pfh" };
        let f = match (goal.architecture.as_str(), goal.low_demand) {
            ("2oo2", false) => format!("2*{u}"),
            ("2oo2", true) => format!("2*{d}*{channel}"),
            ("1oo2" | "2oo3", false) => format!("{pairs}*{alone}*(1-{beta}/100)*{u}*{channel}+{beta}/100*{u}"),
            ("1oo2" | "2oo3", true) => format!("{pairs}*({alone})^2*{channel}*{both}+{beta_d}/100*{dd}*1E-9*{restore}+{beta}/100*{u}*({test}/2+{repair})"),
            (_, false) => u.clone(),
            (_, true) => format!("{d}*{channel}"),
        };
        rows.push((id, labelled(&mut s, name(id), formula(f, value(id), Look::Exponent), if goal.low_demand { "" } else { "1/h" })));
        let sff_row = labelled(&mut s, name("sff"), formula(format!("IF({total}>0,100*({safe}+{dd})/{total},0)"), value("sff"), Look::Number), "%");
        rows.push(("sff", sff_row));
        rows.push(("dc", labelled(&mut s, name("dc"), formula(format!("IF({du}+{dd}>0,100*{dd}/({du}+{dd}),0)"), value("dc"), Look::Number), "%")));
        let at = |sff: f64| crate::calc::route_1h(goal.element, sff, fault_tolerance(&goal.architecture).unwrap_or(0));
        let sff = cell(RATE, sff_row);
        let f = format!("IF({sff}<60,{},IF({sff}<90,{},IF({sff}<99,{},{})))", at(0.0), at(60.0), at(90.0), at(99.0));
        rows.push(("architecture", labelled(&mut s, name("architecture"), formula(f, value("architecture"), Look::Number), "SIL")));
    }
    let sheet = s.quoted();
    (s, Metrics { rows, sheet })
}

fn limit(m: &Metric) -> String {
    let Some(l) = m.limit else { return String::new() };
    let number = if m.unit == "1/h" || m.unit.is_empty() { format!("{l:e}").replace("e-", " · 10^-").replace("1 · ", "") } else { digits(l) };
    format!("{} {number}", if m.at_least { "at least" } else { "below" })
}

/// The workbook. The host tells the date.
pub fn workbook(project: &Project, result: &Fmeda, configuration: Option<&str>, date: Option<&str>) -> Vec<u8> {
    let empty = Safety::default();
    let safety = project.safety.as_ref().unwrap_or(&empty);
    let mut wanted = vec!["Summary", "Mechanisms", "Assumptions", "Open points"];
    wanted.extend(safety.goals.iter().map(|g| g.name.as_str()));
    let names = sheet_names(wanted);

    let goals: Vec<(Sheet, Metrics)> = safety.goals.iter().zip(&result.goals).zip(&names[4..]).map(|((g, r), name)| goal_sheet(name, safety, result, g, r)).collect();

    let mut summary = Sheet::new(&names[0], &[48.0, 16.0, 16.0, 18.0, 12.0, 60.0]);
    summary.texts(&[&format!("FMEDA of {}", project.name)], Look::Title);
    summary.texts(&[&format!("According to {}", standard(safety.standard))], Look::Plain);
    if let Some(c) = configuration {
        summary.texts(&[&format!("Configuration: {c}")], Look::Plain);
    }
    if let Some(day) = date.and_then(|d| d.get(..10)) {
        summary.texts(&[&format!("Made on {day} with Electura")], Look::Plain);
    }
    summary.texts(&[&format!("{} components, {} open points", result.parts.len(), result.errors)], Look::Plain);
    summary.row(vec![]);
    for (r, (_, m)) in result.goals.iter().zip(&goals) {
        let (words, look) = verdict(r.verdict);
        summary.row(vec![text(&r.name, Look::Head), text(&level(safety.standard, &r.target), Look::Head), text(words, look)]);
        for x in &r.metrics {
            let Some(row) = m.rows.iter().find(|p| p.0 == x.id).map(|p| p.1) else { continue };
            let look = if x.unit == "1/h" || x.unit.is_empty() { Look::Exponent } else { Look::Number };
            let value = match x.value {
                Some(v) => formula(format!("{}!{}", m.sheet, cell(RATE, row)), v, look),
                None => text("nothing counts", Look::Plain),
            };
            let met = x.met.map(|ok| if ok { ("kept", Look::Good) } else { ("missed", Look::Bad) });
            summary.row(vec![text(x.name, Look::Plain), value, text(x.unit, Look::Plain), text(&limit(x), Look::Plain), met.and_then(|m| text(m.0, m.1)), text(&x.formula, Look::Plain)]);
        }
        if !r.contributors.is_empty() {
            summary.texts(&["Largest contributions", "FIT", "% of what is left"], Look::Bold);
            for c in r.contributors.iter().take(10) {
                summary.row(vec![text(&format!("{}: {}", c.reference, c.mode), Look::Plain), number(c.harm, Look::Number), number(c.percent, Look::Number)]);
            }
        }
        summary.row(vec![]);
    }

    let mut mechanisms = Sheet::new(&names[1], &[40.0, 14.0, 24.0]);
    mechanisms.texts(&["Safety mechanisms"], Look::Title);
    mechanisms.row(vec![]);
    mechanisms.texts(&["Mechanism", "Covers, %", "Reports of these, %"], Look::Head);
    for m in &safety.mechanisms {
        let part = |x: Option<f64>| x.and_then(|x| number(x, Look::Number));
        let row = mechanisms.row(vec![text(&m.name, Look::Plain), part(m.coverage), part(m.latent_coverage)]);
        debug_assert!(row >= FIRST_MECHANISM);
    }

    let mut assumptions = Sheet::new(&names[2], &[120.0]);
    assumptions.texts(&["What this rests on"], Look::Title);
    for a in &result.assumptions {
        assumptions.texts(&[a], Look::Wrap);
    }

    let mut open = Sheet::new(&names[3], &[12.0, 18.0, 100.0]);
    open.texts(&["Open points"], Look::Title);
    open.texts(&["Weight", "Kind", "What"], Look::Head);
    for i in &result.issues {
        let weight = match i.severity {
            Severity::Error => "Open",
            Severity::Warning => "Warning",
            Severity::Info => "Note",
        };
        open.texts(&[weight, i.code, &i.message], Look::Wrap);
    }
    if result.issues.is_empty() {
        open.texts(&["None"], Look::Plain);
    }

    let mut sheets = vec![summary];
    sheets.extend(goals.into_iter().map(|g| g.0));
    sheets.extend([mechanisms, assumptions, open]);
    write(&sheets, date)
}

//! What is still open. As long as there is an error among the findings, no target counts as reached.

use crate::calc::{applies, cannot_fail, fault_tolerance, known_target};
use crate::draft::{entry, fitted, identity};
use electura_core::netlist::{natural_cmp, Component, Severity};
use electura_core::safety::*;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
    /// The parts it is about.
    pub refs: Vec<String>,
    /// The goal it is about; all when left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
}

/// Shares may miss 100 % by this much, as handbooks round them.
const ROUNDING: f64 = 1.0 + 1e-6;

/// `R1, R2, R3 and 7 more`.
fn names(refs: &[String]) -> String {
    const SHOWN: usize = 5;
    match refs {
        [] => String::new(),
        [one] => one.clone(),
        _ if refs.len() <= SHOWN => format!("{} and {}", refs[..refs.len() - 1].join(", "), refs[refs.len() - 1]),
        _ => format!("{} and {} more", refs[..SHOWN].join(", "), refs.len() - SHOWN),
    }
}

struct Report(Vec<Issue>);

impl Report {
    fn say(&mut self, severity: Severity, code: &'static str, message: String) {
        self.0.push(Issue { severity, code, message, refs: vec![], goal: None });
    }

    /// One finding for all parts it is about. `one` and `many` come after their names.
    fn parts(&mut self, severity: Severity, code: &'static str, mut refs: Vec<String>, goal: Option<&SafetyGoal>, one: &str, many: &str) {
        if refs.is_empty() {
            return;
        }
        refs.sort_by(|a, b| natural_cmp(a, b));
        refs.dedup();
        let message = format!("{} {}", names(&refs), if refs.len() == 1 { one } else { many });
        self.0.push(Issue { severity, code, message, refs, goal: goal.map(|g| g.id.clone()) });
    }
}

pub fn issues(safety: &Safety, components: &[Component]) -> Vec<Issue> {
    use Severity::*;
    let mut out = Report(vec![]);
    let parts: Vec<(&Component, Option<&SafetyPart>)> = fitted(components).map(|c| (c, entry(safety, c).map(|e| e.1))).collect();
    let which = |test: &dyn Fn(&Component, &SafetyPart) -> bool| -> Vec<String> {
        parts.iter().filter_map(|(c, p)| p.filter(|p| test(c, p)).map(|_| c.reference.clone())).collect()
    };

    if safety.goals.is_empty() {
        let what = if safety.standard == SafetyStandard::Iso26262 { "safety goal" } else { "safety function" };
        out.say(Error, "no-goals", format!("There is no {what} yet. Add one to say what may not happen."));
    }
    for g in &safety.goals {
        let mut about = |code, message: String| out.0.push(Issue { severity: Error, code, message, refs: vec![], goal: Some(g.id.clone()) });
        if !known_target(safety.standard, &g.target) {
            about("no-target", format!("\"{}\" has no target of this standard.", g.name));
        }
        if safety.standard == SafetyStandard::Iec61508 {
            if fault_tolerance(&g.architecture).is_none() {
                about("architecture", format!("\"{}\" has an unknown architecture: {}.", g.name, g.architecture));
            }
            if ![g.beta, g.beta_detected].iter().all(|b| (0.0..=100.0).contains(b)) {
                about("architecture", format!("The common causes of \"{}\" must be between 0 and 100 %.", g.name));
            }
        }
    }
    let m = &safety.mission;
    if !(m.lifetime > 0.0 && m.proof_test > 0.0 && m.repair >= 0.0 && m.restoration >= 0.0 && [m.lifetime, m.proof_test, m.repair, m.restoration].iter().all(|x| x.is_finite())) {
        out.say(Error, "mission", "The times of the mission must be positive numbers.".into());
    }

    let missing = parts.iter().filter(|p| p.1.is_none()).map(|p| p.0.reference.clone()).collect();
    out.parts(Error, "no-entry", missing, None, "is not in the table yet.", "are not in the table yet.");
    out.parts(Error, "no-rate", which(&|_, p| !cannot_fail(p) && !p.rate.is_some_and(|r| r.is_finite() && r >= 0.0)), None, "has no failure rate.", "have no failure rate.");
    out.parts(Error, "no-modes", which(&|_, p| !cannot_fail(p) && p.modes.is_empty()), None, "has no failure modes.", "have no failure modes.");
    let uneven = |p: &SafetyPart| !p.modes.is_empty() && ((p.modes.iter().map(|m| m.share).sum::<f64>() - 100.0).abs() > ROUNDING || p.modes.iter().any(|m| m.share.is_nan() || m.share < 0.0));
    out.parts(Error, "shares", which(&|_, p| uneven(p)), None, "has failure modes that do not add up to 100 %.", "have failure modes that do not add up to 100 %.");
    out.parts(
        Error,
        "part-changed",
        which(&|c, p| p.checked != identity(c)),
        None,
        "has another value, part number or footprint than when it was entered.",
        "have another value, part number or footprint than when they were entered.",
    );

    // Entries whose part is not on any sheet any more. What is only not fitted keeps its entry.
    let there: BTreeSet<String> = components.iter().flat_map(Component::sources).collect();
    let gone: Vec<&SafetyPart> = safety.parts.iter().filter(|(source, _)| !there.contains(*source)).map(|p| p.1).collect();
    if let Some(first) = gone.first() {
        let which = if first.checked.value.is_empty() { String::new() } else { format!(" ({}{})", first.checked.value, if gone.len() > 1 { ", …" } else { "" }) };
        let message = if gone.len() == 1 { format!("One entry{which} belongs to a part that is gone.") } else { format!("{} entries{which} belong to parts that are gone.", gone.len()) };
        out.say(Error, "part-gone", message);
    }

    // Mechanisms: only those that something relies on have to be complete.
    let effects = |p: &SafetyPart| p.modes.iter().flat_map(|m| m.effects.iter()).filter(|(g, _)| safety.goals.iter().any(|x| x.id == **g)).map(|e| e.1.clone()).collect::<Vec<_>>();
    let used: Vec<FailureEffect> = parts.iter().filter_map(|p| p.1).flat_map(effects).collect();
    let valid = |p: Option<f64>| p.is_some_and(|p| (0.0..=100.0).contains(&p));
    for m in &safety.mechanisms {
        let covers = used.iter().any(|e| e.mechanism.as_ref() == Some(&m.id) && e.kind == EffectKind::Violates);
        let reports = used.iter().any(|e| e.reported_by.as_ref() == Some(&m.id));
        if (covers || reports || m.coverage.is_some()) && !valid(m.coverage) {
            out.say(Error, "mechanism-coverage", format!("The mechanism \"{}\" is used, but says not how much it covers (0 to 100 %).", m.name));
        }
        if m.latent_coverage.is_some() && !valid(m.latent_coverage) {
            out.say(Error, "mechanism-coverage", format!("What \"{}\" reports must be between 0 and 100 %.", m.name));
        }
    }
    let known = |id: &Option<String>| id.as_ref().is_none_or(|id| safety.mechanisms.iter().any(|m| m.id == *id));
    out.parts(Error, "mechanism-gone", which(&|_, p| effects(p).iter().any(|e| !known(&e.mechanism) || !known(&e.reported_by))), None, "relies on a mechanism that is gone.", "rely on a mechanism that is gone.");

    for g in &safety.goals {
        let effect = |p: &SafetyPart, test: &dyn Fn(Option<&FailureEffect>) -> bool| p.modes.iter().any(|m| test(m.effects.get(&g.id)));
        let open = which(&|_, p| effect(p, &|e| e.is_none_or(|e| !e.suggested && !applies(safety.standard, e.kind))));
        out.parts(Error, "not-judged", open, Some(g), &format!("has failures that are not judged for \"{}\".", g.name), &format!("have failures that are not judged for \"{}\".", g.name));
        let suggested = which(&|_, p| effect(p, &|e| e.is_some_and(|e| e.suggested)));
        out.parts(Error, "not-accepted", suggested, Some(g), &format!("has suggestions for \"{}\" that nobody has accepted yet.", g.name), &format!("have suggestions for \"{}\" that nobody has accepted yet.", g.name));
        let kinds = |p: &SafetyPart| p.modes.iter().filter_map(|m| m.effects.get(&g.id)).map(|e| e.kind).collect::<Vec<_>>();
        let related = parts.iter().filter_map(|p| p.1).any(|p| kinds(p).iter().any(|k| *k != EffectKind::Unrelated));
        if !related && !parts.is_empty() && parts.iter().all(|p| p.1.is_some_and(|p| kinds(p).len() == p.modes.len())) {
            out.0.push(Issue { severity: Error, code: "nothing-related", message: format!("No failure at all counts for \"{}\".", g.name), refs: vec![], goal: Some(g.id.clone()) });
        }
        if safety.standard == SafetyStandard::Iso26262 {
            let harmless = which(&|_, p| !p.modes.is_empty() && kinds(p).len() == p.modes.len() && kinds(p).iter().all(|k| *k == EffectKind::Safe));
            out.parts(
                Warning,
                "all-safe",
                harmless,
                Some(g),
                &format!("cannot harm \"{}\" in any way, but makes its metrics look better. If it has nothing to do with the goal, mark it as not related.", g.name),
                &format!("cannot harm \"{}\" in any way, but make its metrics look better. If they have nothing to do with the goal, mark them as not related.", g.name),
            );
        }
    }
    let old = which(&|_, p| p.basis == RateBasis::Handbook && p.rate.is_some_and(|r| r > 0.0));
    if !old.is_empty() {
        let what = if old.len() == 1 { "1 part has a failure rate".to_string() } else { format!("{} parts have failure rates", old.len()) };
        out.0.push(Issue { severity: Info, code: "handbook-rates", message: format!("{what} from a handbook of 1995. Replace the largest with data of the manufacturer or of a current table."), refs: old, goal: None });
    }
    out.0.sort_by_key(|i| i.severity);
    out.0
}

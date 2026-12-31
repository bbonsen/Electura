//! From what was entered to the numbers of the two standards.
//!
//! The rate of a failure mode is the rate of its component times its share. For every goal it is
//! divided over the classes of failure (see [`Split`]), and from the sums of these follow the
//! metrics.

use crate::check::{self, Issue};
use crate::classes::{class, PASSIVE_THING};
use crate::draft::{entry, fitted, identity};
use electura_core::netlist::{netlist, natural_cmp, Component, Severity};
use electura_core::safety::*;
use electura_core::Project;
use serde::Serialize;
use std::collections::BTreeMap;

/// Failure rates in FIT by what the failure does.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Split {
    /// ISO 26262: violates the goal, and no mechanism is there (single-point fault).
    pub single: f64,
    /// ISO 26262: violates the goal, as the mechanism does not cover it (residual fault).
    pub residual: f64,
    /// ISO 26262: harmful together with another fault, and nobody notices it (latent).
    pub latent: f64,
    /// IEC 61508: dangerous and not detected.
    pub undetected: f64,
    /// ISO 26262: harmful together with another fault, but noticed. IEC 61508: dangerous, detected.
    pub detected: f64,
    pub safe: f64,
}

impl Split {
    pub fn total(&self) -> f64 {
        self.single + self.residual + self.latent + self.undetected + self.detected + self.safe
    }

    fn add(&mut self, o: &Split) {
        self.single += o.single;
        self.residual += o.residual;
        self.latent += o.latent;
        self.undetected += o.undetected;
        self.detected += o.detected;
        self.safe += o.safe;
    }

    /// The same failures with `part` of the harmful ones noticed and controlled.
    fn covered(&self, by: &Split, part: f64) -> Split {
        let harm = by.single + by.residual + by.latent + by.undetected;
        Split {
            single: self.single - by.single * part,
            residual: self.residual - by.residual * part,
            latent: self.latent - by.latent * part,
            undetected: self.undetected - by.undetected * part,
            detected: self.detected + harm * part,
            safe: self.safe,
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Metric {
    /// `spfm`, `lfm`, `pmhf`, `pairs`, `dc`, `sff`, `pfh`, `pfd` or `architecture`.
    pub id: &'static str,
    pub name: &'static str,
    pub value: Option<f64>,
    /// `%`, `FIT`, `1/h`, `SIL` or empty.
    pub unit: &'static str,
    pub limit: Option<f64>,
    /// The value must be at least the limit; else it must stay below it.
    pub at_least: bool,
    pub met: Option<bool>,
    /// How the value comes about, with the numbers in it.
    pub formula: String,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Reached,
    Missed,
    /// Something is still open, whatever the numbers say.
    Incomplete,
    /// The standard sets no number for this target.
    NoLimit,
}

/// A failure mode that does harm, and what covering it would change.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Contributor {
    #[serde(rename = "ref")]
    pub reference: String,
    pub mode: String,
    /// What is left of it, in FIT.
    pub harm: f64,
    /// Its part of all that is left, in percent.
    pub percent: f64,
    pub split: Split,
    /// The metric it weighs on most, and the value that would have with 99 % of it covered.
    pub metric: &'static str,
    pub if_covered: Option<f64>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GoalResult {
    pub id: String,
    pub name: String,
    pub target: String,
    pub sums: Split,
    /// All failures that count for the goal.
    pub total: f64,
    pub metrics: Vec<Metric>,
    pub verdict: Verdict,
    /// What the numbers alone say; nothing when there is no limit.
    pub met: Option<bool>,
    /// Largest first.
    pub contributors: Vec<Contributor>,
    /// How many of the contributors, from the first on, have to be covered to reach the target.
    /// Nothing when it is reached, or when that would not be enough.
    pub in_the_way: Option<usize>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModeResult {
    pub name: String,
    pub share: f64,
    pub rate: Option<f64>,
    /// By goal.
    pub splits: BTreeMap<String, Split>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PartResult {
    #[serde(rename = "ref")]
    pub reference: String,
    pub value: String,
    pub mpn: String,
    /// Where it is on the sheets: [`electura_core::BoardComponent::source`].
    pub source: String,
    /// The key of its entry in `Project::safety`; nothing when there is none.
    pub entry: Option<String>,
    pub class_name: String,
    pub rate: Option<f64>,
    pub modes: Vec<ModeResult>,
    /// Codes of the findings about it.
    pub open: Vec<&'static str>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Fmeda {
    pub standard: SafetyStandard,
    pub parts: Vec<PartResult>,
    pub goals: Vec<GoalResult>,
    pub issues: Vec<Issue>,
    pub errors: usize,
    pub warnings: usize,
    pub assumptions: Vec<String>,
}

/// A coverage as a fraction; what is missing or makes no sense covers nothing.
fn fraction(percent: Option<f64>) -> f64 {
    percent.filter(|p| (0.0..=100.0).contains(p)).unwrap_or(0.0) / 100.0
}

/// Whether the standard knows this effect.
pub fn applies(standard: SafetyStandard, kind: EffectKind) -> bool {
    standard == SafetyStandard::Iso26262 || kind != EffectKind::Contributes
}

/// Part of the harmful failures that is covered, and part of these that is reported.
pub fn coverages(safety: &Safety, effect: &FailureEffect) -> (f64, f64) {
    let find = |id: &Option<String>| id.as_ref().and_then(|id| safety.mechanisms.iter().find(|m| m.id == *id));
    let mechanism = find(&effect.mechanism);
    let covered = fraction(mechanism.and_then(|m| m.coverage));
    let reported = match &effect.reported_by {
        Some(_) => fraction(find(&effect.reported_by).and_then(|m| m.coverage)),
        None => fraction(mechanism.and_then(|m| m.latent_coverage)),
    };
    (covered, reported)
}

pub fn split(safety: &Safety, effect: &FailureEffect, rate: f64) -> Split {
    let (covered, reported) = coverages(safety, effect);
    let mut s = Split::default();
    match (safety.standard, effect.kind) {
        (_, EffectKind::Safe) => s.safe = rate,
        (_, EffectKind::Unrelated) | (SafetyStandard::Iec61508, EffectKind::Contributes) => {}
        (SafetyStandard::Iec61508, EffectKind::Violates) => {
            s.detected = rate * covered;
            s.undetected = rate - s.detected;
        }
        (SafetyStandard::Iso26262, EffectKind::Violates) => {
            let left = rate * (1.0 - covered);
            if effect.mechanism.is_some() {
                s.residual = left;
            } else {
                s.single = left;
            }
            s.detected = rate * covered * reported;
            s.latent = rate * covered - s.detected;
        }
        (SafetyStandard::Iso26262, EffectKind::Contributes) => {
            s.detected = rate * reported;
            s.latent = rate - s.detected;
        }
    }
    s
}

/// Failure rate of a mode: the shares are taken relative to their sum, as handbooks round them.
pub fn mode_rate(part: &SafetyPart, mode: &FailureMode) -> Option<f64> {
    let sum: f64 = part.modes.iter().map(|m| m.share).sum();
    let rate = part.rate.filter(|r| r.is_finite() && *r >= 0.0)?;
    (sum > 0.0 && mode.share >= 0.0).then_some(rate * mode.share / sum)
}

/// ISO 26262-5: smallest SPFM and LFM in percent, and the PMHF in FIT to stay below.
fn asil(target: &str) -> Option<(f64, f64, f64)> {
    match target {
        "B" => Some((90.0, 60.0, 100.0)),
        "C" => Some((97.0, 80.0, 100.0)),
        "D" => Some((99.0, 90.0, 10.0)),
        _ => None,
    }
}

pub fn known_target(standard: SafetyStandard, target: &str) -> bool {
    match standard {
        SafetyStandard::Iso26262 => matches!(target, "A" | "B" | "C" | "D"),
        SafetyStandard::Iec61508 => matches!(target, "1" | "2" | "3" | "4"),
    }
}

/// Number of channels that may fail.
pub fn fault_tolerance(architecture: &str) -> Option<usize> {
    match architecture {
        "1oo1" | "2oo2" => Some(0),
        "1oo2" | "2oo3" => Some(1),
        _ => None,
    }
}

/// IEC 61508-2, route 1H: the highest SIL that a safe failure fraction and a hardware fault
/// tolerance allow; 0 when none.
pub fn route_1h(element: ElementType, sff: f64, tolerance: usize) -> usize {
    let band = match sff {
        x if x < 60.0 => 0,
        x if x < 90.0 => 1,
        x if x < 99.0 => 2,
        _ => 3,
    };
    let table = match element {
        ElementType::A => [[1, 2, 3], [2, 3, 4], [3, 4, 4], [3, 4, 4]],
        ElementType::B => [[0, 1, 2], [1, 2, 3], [2, 3, 4], [3, 4, 4]],
    };
    table[band][tolerance.min(2)]
}

/// Number for a formula: three digits that count, without trailing zeros.
pub fn digits(x: f64) -> String {
    if x == 0.0 || !x.is_finite() {
        return "0".into();
    }
    let places = (3 - 1 - x.abs().log10().floor() as i32).clamp(0, 9) as usize;
    let text = format!("{x:.places$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

const TOLERANCE: f64 = 1e-9;

fn metric(id: &'static str, name: &'static str, value: Option<f64>, unit: &'static str, formula: String) -> Metric {
    Metric { id, name, value, unit, limit: None, at_least: false, met: None, formula }
}

impl Metric {
    fn at_least(mut self, limit: Option<f64>) -> Metric {
        self.limit = limit;
        self.at_least = true;
        self.met = self.value.zip(limit).map(|(v, l)| v >= l - TOLERANCE);
        self
    }

    fn below(mut self, limit: Option<f64>) -> Metric {
        self.limit = limit;
        self.met = self.value.zip(limit).map(|(v, l)| v < l);
        self
    }
}

fn iso_metrics(s: &Split, target: &str, mission: &Mission) -> Vec<Metric> {
    let limits = asil(target);
    let harm = s.single + s.residual;
    let total = s.total();
    let rest = total - harm;
    let share = |part: f64, of: f64| (of > TOLERANCE).then_some(100.0 * (1.0 - part / of));
    // A latent fault and any second one within the lifetime: at most this often, on average.
    let pairs = harm + 0.5 * s.latent * (s.latent + s.detected) * mission.lifetime * 1e-9;
    vec![
        metric("spfm", "Single-point fault metric", share(harm, total), "%", format!("1 − ({} + {}) / {}", digits(s.single), digits(s.residual), digits(total)))
            .at_least(limits.map(|l| l.0)),
        metric("lfm", "Latent fault metric", share(s.latent, rest), "%", format!("1 − {} / ({} − {})", digits(s.latent), digits(total), digits(harm)))
            .at_least(limits.map(|l| l.1)),
        metric("pmhf", "Probabilistic metric for random hardware failures", Some(harm + s.latent), "FIT", format!("{} + {} + {}", digits(s.single), digits(s.residual), digits(s.latent)))
            .below(limits.map(|l| l.2)),
        metric(
            "pairs",
            "The same, with pairs of faults within the lifetime",
            Some(pairs),
            "FIT",
            format!("{} + ½ · {} · {} · 10⁻⁹ · {} h", digits(harm), digits(s.latent), digits(s.latent + s.detected), digits(mission.lifetime)),
        ),
    ]
}

/// PFH in 1/h and PFDavg of a group of equal channels: IEC 61508-6, annex B.3. Rates in 1/h.
fn group(architecture: &str, dd: f64, du: f64, beta: f64, beta_d: f64, m: &Mission) -> (f64, f64) {
    let d = dd + du;
    if d <= 0.0 {
        return (0.0, 0.0);
    }
    // Mean time a channel, and a group of two, is down.
    let down = |n: f64| du / d * (m.proof_test / n + m.repair) + dd / d * m.restoration;
    let (channel, both) = (down(2.0), down(3.0));
    let alone = (1.0 - beta_d) * dd + (1.0 - beta) * du;
    let common = beta_d * dd * m.restoration + beta * du * (m.proof_test / 2.0 + m.repair);
    match architecture {
        "2oo2" => (2.0 * du, 2.0 * d * channel),
        "1oo2" => (2.0 * alone * (1.0 - beta) * du * channel + beta * du, 2.0 * alone * alone * channel * both + common),
        "2oo3" => (6.0 * alone * (1.0 - beta) * du * channel + beta * du, 6.0 * alone * alone * channel * both + common),
        _ => (du, d * channel),
    }
}

fn iec_metrics(s: &Split, goal: &SafetyGoal, mission: &Mission) -> Vec<Metric> {
    let level = goal.target.parse::<usize>().ok().filter(|n| (1..=4).contains(n));
    let (dd, du) = (s.detected, s.undetected);
    let part = |x: f64, of: f64| (of > TOLERANCE).then_some(100.0 * x / of);
    let sff = part(s.safe + dd, s.total());
    let (pfh, pfd) = group(&goal.architecture, dd * 1e-9, du * 1e-9, goal.beta / 100.0, goal.beta_detected / 100.0, mission);
    let counted = s.total() > TOLERANCE;
    let given = format!("{} with λDU {} FIT, λDD {} FIT", goal.architecture, digits(du), digits(dd));
    let more = if goal.architecture == "1oo2" || goal.architecture == "2oo3" { format!(", β {} %, βD {} %", digits(goal.beta), digits(goal.beta_detected)) } else { String::new() };
    let probability = if goal.low_demand {
        let how = format!("{given}{more}, test every {} h", digits(mission.proof_test));
        metric("pfd", "Average probability of failure on demand", counted.then_some(pfd), "", how).below(level.map(|n| 10f64.powi(-(n as i32))))
    } else {
        metric("pfh", "Dangerous failures per hour", counted.then_some(pfh), "1/h", format!("{given}{more}")).below(level.map(|n| 10f64.powi(-(n as i32) - 4)))
    };
    let tolerance = fault_tolerance(&goal.architecture).unwrap_or(0);
    let allowed = sff.map(|x| route_1h(goal.element, x + TOLERANCE, tolerance) as f64);
    vec![
        probability,
        metric("architecture", "Highest SIL for the architecture", allowed, "SIL", format!("Route 1H, type {:?}, hardware fault tolerance {tolerance}", goal.element))
            .at_least(level.map(|n| n as f64)),
        metric("sff", "Safe failure fraction", sff, "%", format!("({} + {}) / ({} + {} + {})", digits(s.safe), digits(dd), digits(s.safe), digits(dd), digits(du))),
        metric("dc", "Diagnostic coverage", part(dd, dd + du), "%", format!("{} / ({} + {})", digits(dd), digits(dd), digits(du))),
    ]
}

pub fn metrics(safety: &Safety, goal: &SafetyGoal, sums: &Split) -> Vec<Metric> {
    match safety.standard {
        SafetyStandard::Iso26262 => iso_metrics(sums, &goal.target, &safety.mission),
        SafetyStandard::Iec61508 => iec_metrics(sums, goal, &safety.mission),
    }
}

/// Whether all limits are kept; nothing when there are none. A metric without a value has nothing
/// to be measured by and does not count.
fn all_met(metrics: &[Metric]) -> Option<bool> {
    metrics.iter().filter_map(|m| m.met).reduce(|a, b| a && b)
}

fn goal_result(safety: &Safety, goal: &SafetyGoal, parts: &[PartResult], issues: &[Issue]) -> GoalResult {
    let mut sums = Split::default();
    let mut harmful: Vec<(&PartResult, &ModeResult, Split, f64)> = Vec::new();
    for part in parts {
        for mode in &part.modes {
            let Some(s) = mode.splits.get(&goal.id) else { continue };
            sums.add(s);
            let harm = s.single + s.residual + s.latent + s.undetected;
            if harm > 0.0 {
                harmful.push((part, mode, *s, harm));
            }
        }
    }
    harmful.sort_by(|a, b| b.3.total_cmp(&a.3).then_with(|| natural_cmp(&a.0.reference, &b.0.reference)));
    let metrics = metrics(safety, goal, &sums);
    let met = all_met(&metrics);
    let all: f64 = harmful.iter().map(|h| h.3).sum();

    let mut in_the_way = None;
    if met == Some(false) {
        let mut left = sums;
        for (i, (.., s, _)) in harmful.iter().enumerate() {
            left = left.covered(s, 1.0);
            if all_met(&self::metrics(safety, goal, &left)) == Some(true) {
                in_the_way = Some(i + 1);
                break;
            }
        }
    }
    let contributors = harmful
        .iter()
        .map(|(part, mode, s, harm)| {
            let id = match safety.standard {
                SafetyStandard::Iec61508 => "sff",
                _ if s.single + s.residual >= s.latent => "spfm",
                _ => "lfm",
            };
            let better = self::metrics(safety, goal, &sums.covered(s, 0.99));
            Contributor {
                reference: part.reference.clone(),
                mode: mode.name.clone(),
                harm: *harm,
                percent: 100.0 * harm / all,
                split: *s,
                metric: id,
                if_covered: better.iter().find(|m| m.id == id).and_then(|m| m.value),
            }
        })
        .collect();
    let open = issues.iter().any(|i| i.severity == Severity::Error && i.goal.as_ref().is_none_or(|g| *g == goal.id));
    let verdict = match met {
        _ if open => Verdict::Incomplete,
        None => Verdict::NoLimit,
        Some(true) => Verdict::Reached,
        Some(false) => Verdict::Missed,
    };
    GoalResult { id: goal.id.clone(), name: goal.name.clone(), target: goal.target.clone(), sums, total: sums.total(), metrics, verdict, met, contributors, in_the_way }
}

fn part_result(safety: &Safety, c: &Component) -> PartResult {
    let found = entry(safety, c);
    let part = found.as_ref().map(|f| f.1);
    let modes = part.map_or(vec![], |p| {
        p.modes
            .iter()
            .map(|m| {
                let rate = mode_rate(p, m);
                let splits = safety.goals.iter().filter_map(|g| Some((g.id.clone(), split(safety, m.effects.get(&g.id)?, rate.unwrap_or(0.0))))).collect();
                ModeResult { name: m.name.clone(), share: m.share, rate, splits }
            })
            .collect()
    });
    PartResult {
        reference: c.reference.clone(),
        value: c.value.clone(),
        mpn: identity(c).mpn,
        source: c.sources().into_iter().next().unwrap_or_default(),
        entry: found.as_ref().map(|f| f.0.clone()),
        class_name: part.and_then(|p| class(&p.class)).map_or(String::new(), |c| c.name.to_string()),
        rate: part.and_then(|p| p.rate),
        modes,
        open: vec![],
    }
}

/// Whether a part has nothing that can fail, by a person's word or the program's.
pub fn cannot_fail(part: &SafetyPart) -> bool {
    part.class == PASSIVE_THING && part.modes.is_empty() && part.rate.unwrap_or(0.0) == 0.0
}

/// The whole FMEDA of the fitted parts of a project.
pub fn calculate(project: &Project) -> Fmeda {
    let components = netlist(project).components;
    let empty = Safety::default();
    let safety = project.safety.as_ref().unwrap_or(&empty);
    let mut parts: Vec<PartResult> = fitted(&components).map(|c| part_result(safety, c)).collect();
    parts.sort_by(|a, b| natural_cmp(&a.reference, &b.reference));
    let issues = check::issues(safety, &components);
    for p in &mut parts {
        for i in issues.iter().filter(|i| i.severity != Severity::Info && i.refs.contains(&p.reference)) {
            if !p.open.contains(&i.code) {
                p.open.push(i.code);
            }
        }
    }
    let count = |s: Severity| issues.iter().filter(|i| i.severity == s).count();
    Fmeda {
        standard: safety.standard,
        goals: safety.goals.iter().map(|g| goal_result(safety, g, &parts, &issues)).collect(),
        errors: count(Severity::Error),
        warnings: count(Severity::Warning),
        assumptions: assumptions(safety),
        parts,
        issues,
    }
}

fn assumptions(safety: &Safety) -> Vec<String> {
    let m = &safety.mission;
    let mut all = vec!["Failure rates are constant in time, and components fail independently of each other.".to_string()];
    if safety.parts.values().any(|p| p.basis == RateBasis::Handbook && p.rate.is_some_and(|r| r > 0.0)) {
        let place = match m.environment {
            Environment::Benign => "ground benign (parts at 30 °C, semiconductors at 50 °C)",
            Environment::Fixed => "ground fixed (parts at 40 °C, semiconductors at 60 °C)",
            Environment::Mobile => "ground mobile (parts at 45 °C, semiconductors at 65 °C)",
        };
        let quality = if m.quality == Quality::Commercial { "commercial" } else { "military" };
        all.push(format!("Rates from the handbook hold for the environment {place} and {quality} quality. They are from 1995 and often far too high for today's parts."));
    }
    match safety.standard {
        SafetyStandard::Iso26262 => {
            all.push("The PMHF counts every latent failure in full, as if a second failure always followed. The line below it counts pairs within the lifetime instead, as if any two of these failures did harm together; it is there to compare with and decides nothing.".into());
            all.push(format!("The device works {} h in its life.", digits(m.lifetime)));
        }
        SafetyStandard::Iec61508 => {
            all.push("A detected dangerous failure brings the equipment into a safe state in time. A failure without any effect on the function is in none of the sums.".into());
            all.push(format!("The schematic is one channel. A test every {} h finds every failure; the repair takes {} h after a test and {} h after a detected failure.", digits(m.proof_test), digits(m.repair), digits(m.restoration)));
        }
    }
    all.push("Only random failures of the components on the schematic are in it: no software, no systematic faults, no solder joints and tracks, and no common causes other than those entered.".into());
    all.push("Formulas and limits are from public descriptions of the standard, not checked against its text. Electura is not a qualified tool.".into());
    all
}

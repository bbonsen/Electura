//! What a person has decided for the FMEDA (failure modes, effects and diagnostic analysis) of a
//! project: goals, mechanisms, failure rates and what each failure does. What follows from it is
//! calculated by `electura-fmeda` and never stored.
//!
//! Rates are in FIT (failures in 10⁹ hours); shares and coverages in percent.

use crate::model::Id;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SafetyStandard {
    #[default]
    Iso26262,
    Iec61508,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Safety {
    pub standard: SafetyStandard,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub goals: Vec<SafetyGoal>,
    pub mission: Mission,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mechanisms: Vec<SafetyMechanism>,
    /// By [`crate::BoardComponent::source`] of the component's first unit.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<String, SafetyPart>,
}

/// A safety goal (ISO 26262) or safety function (IEC 61508).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SafetyGoal {
    pub id: Id,
    pub name: String,
    /// `A` to `D` (ASIL) or `1` to `4` (SIL).
    pub target: String,
    /// IEC 61508: demanded at most once a year, so that the probability of failure on demand counts;
    /// otherwise the frequency of dangerous failures per hour does.
    #[serde(skip_serializing_if = "is_false")]
    pub low_demand: bool,
    /// IEC 61508: a type B element has parts whose failures are not all known, such as a
    /// microcontroller; type A has none.
    pub element: ElementType,
    /// IEC 61508: how many channels like the one on the schematic there are, and how many of them
    /// must work: `1oo1`, `1oo2`, `2oo2` or `2oo3`.
    pub architecture: String,
    /// IEC 61508, more than one channel: part of the undetected and of the detected dangerous
    /// failures that hits all channels at once, in percent.
    pub beta: f64,
    pub beta_detected: f64,
}

impl Default for SafetyGoal {
    fn default() -> Self {
        SafetyGoal {
            id: String::new(),
            name: String::new(),
            target: String::new(),
            low_demand: false,
            element: ElementType::B,
            architecture: "1oo1".into(),
            beta: 10.0,
            beta_detected: 5.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ElementType {
    A,
    #[default]
    B,
}

/// Where and how long the device is used. All times in hours.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Mission {
    pub environment: Environment,
    pub quality: Quality,
    /// Hours of operation in the life of the device.
    pub lifetime: f64,
    /// Between two tests that find every failure.
    pub proof_test: f64,
    /// From finding a failure in such a test to the repair.
    pub repair: f64,
    /// From a failure that is detected on its own to the repair.
    pub restoration: f64,
}

impl Default for Mission {
    fn default() -> Self {
        Mission { environment: Environment::Mobile, quality: Quality::Commercial, lifetime: 10_000.0, proof_test: 8760.0, repair: 8.0, restoration: 8.0 }
    }
}

/// Environments of MIL-HDBK-217F: ground benign, ground fixed, ground mobile.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Environment {
    Benign,
    Fixed,
    Mobile,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Commercial,
    Military,
}

/// Something that notices or controls failures.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SafetyMechanism {
    pub id: Id,
    pub name: String,
    /// Part of the failures it covers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage: Option<f64>,
    /// Part of the failures it covers that it also reports, so that they do not stay hidden.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latent_coverage: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SafetyPart {
    /// Kind of component, a class of `electura-fmeda`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub class: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate: Option<f64>,
    pub basis: RateBasis,
    /// Where rate and shares come from, in words.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<FailureMode>,
    /// The part this was made for: when it differs from the part on the sheet, a person has to look.
    pub checked: PartIdentity,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RateBasis {
    /// Proposed from a handbook; follows the mission.
    #[default]
    Handbook,
    /// From a table the user loaded.
    Table,
    /// Entered by hand.
    Own,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PartIdentity {
    pub value: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mpn: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub footprint: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct FailureMode {
    pub name: String,
    /// Part of the component's failures.
    pub share: f64,
    /// What it does to each goal, by goal id. A goal that is missing has not been judged.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub effects: BTreeMap<Id, FailureEffect>,
}

/// `kind` has no default on purpose: an effect nobody stated must not turn into a safe one.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FailureEffect {
    pub kind: EffectKind,
    /// The mechanism that keeps the failure from doing harm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mechanism: Option<Id>,
    /// The mechanism that reports the failure, when it is another one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reported_by: Option<Id>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Proposed by a program or an assistant; counts as open until a person accepts it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub suggested: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum EffectKind {
    /// Violates the goal on its own; "dangerous" in IEC 61508.
    Violates,
    /// Violates it only together with another failure (ISO 26262 only).
    Contributes,
    /// Leads to a safe state, or leaves the goal reached.
    Safe,
    /// Has nothing to do with the goal: left out of all sums.
    Unrelated,
}

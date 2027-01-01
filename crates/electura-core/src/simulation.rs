//! What a person has set up for the simulation of the circuit: sources, probes, models and the
//! settings of a run. What follows from it is calculated by `electura-spice` and never stored.
//!
//! Sources and probes are not parts: they are in no netlist, on no parts list and on no board. Each
//! holds on to a pin, so it moves with the part and keeps its place when nets get other names. A pin
//! is written `<path>|<part id>|<pin number>`, as in [`crate::netlist::Netlist::item_nets`], so that a
//! sheet that is used twice can have a source in one use and not in the other.
//!
//! Volts, amperes, ohms, hertz, seconds and °C.

use crate::model::Id;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Simulation {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<SimSource>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub probes: Vec<SimProbe>,
    /// Models loaded from files, by name. A part names the one it uses in its property `model`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<String, SimModel>,
    pub run: SimRun,
}

/// A voltage or current from outside the drawing, between two pins.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SimSource {
    pub id: Id,
    pub name: String,
    /// The pin its plus side is on. A current source gives its current into the net there.
    pub at: String,
    /// The pin its minus side is on; ground when left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// Where it is drawn, from the pin in `at`, in schematic units.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f64; 2]>,
    /// It gives a current instead of a voltage.
    #[serde(skip_serializing_if = "is_false")]
    pub current: bool,
    pub wave: SimWave,
    /// Resistance within a voltage source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resistance: Option<f64>,
    /// Switched off: as if it were not there.
    #[serde(skip_serializing_if = "is_false")]
    pub off: bool,
}

/// How a source goes over time.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SimWave {
    Steady { value: f64 },
    /// `phase` in degrees; before `delay` the value at its start holds.
    Sine {
        #[serde(default)]
        offset: f64,
        amplitude: f64,
        frequency: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        phase: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        delay: f64,
    },
    /// Between `low` and `high`, `duty` percent of the time `high`. `edge` is how long a change takes;
    /// a hundredth of the period at most when left out.
    Square {
        #[serde(default)]
        low: f64,
        high: f64,
        frequency: f64,
        #[serde(default = "half")]
        duty: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        delay: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edge: Option<f64>,
    },
    /// Once from one value to another, at the time `at`.
    Step {
        #[serde(default)]
        from: f64,
        to: f64,
        #[serde(default)]
        at: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edge: Option<f64>,
    },
    /// Straight lines between points of time and value.
    Points { points: Vec<[f64; 2]> },
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}
fn half() -> f64 {
    50.0
}

impl Default for SimWave {
    fn default() -> Self {
        SimWave::Steady { value: 0.0 }
    }
}

/// What a graph shows: the voltage at a pin, against ground or another pin, or the current into it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SimProbe {
    pub id: Id,
    /// A name of its own; otherwise it is called after what it measures.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f64; 2]>,
    /// The current that flows from the net into the pin `at`.
    #[serde(skip_serializing_if = "is_false")]
    pub current: bool,
}

/// A model from a maker's file: what is needed of the file, as text.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SimModel {
    /// Name of the file it came from.
    pub file: String,
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SimKind {
    /// Where everything settles.
    #[default]
    Point,
    Time,
    Sweep,
    Frequency,
}

/// The settings of a run. Those of the kinds that are not chosen are kept.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SimRun {
    pub kind: SimKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<SimTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sweep: Option<SimSweep>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frequency: Option<SimFrequency>,
    /// 27 °C, for which models are made, when left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    /// The net all voltages are measured against, when it is not the one called GND.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ground: Option<String>,
}

/// Signals over time.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SimTime {
    pub length: f64,
    /// The longest step; a thousandth of the length when left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// Begin with all capacitors empty, as when the power is switched on, and not with the circuit
    /// settled.
    #[serde(skip_serializing_if = "is_false")]
    pub from_off: bool,
}

/// The settled circuit for a row of values of a source or part.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SimSweep {
    /// Id of a source, or `<path>|<part id>` of a part whose value changes.
    pub what: String,
    pub from: f64,
    pub to: f64,
    pub points: u32,
    /// Each value so many times the one before, instead of so much more.
    #[serde(skip_serializing_if = "is_false")]
    pub log: bool,
}

/// How the circuit, once settled, answers small signals of different frequency.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SimFrequency {
    pub from: f64,
    pub to: f64,
    /// Points for every tenfold of the frequency.
    pub per_decade: u32,
    /// Id of the source that gives the signal. All results are for 1 V or 1 A from it.
    pub input: String,
}

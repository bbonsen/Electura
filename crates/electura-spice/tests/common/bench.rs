//! Schematics for the tests: parts of the library, joined by labels on their pins.
#![allow(dead_code)]

use electura_core::job::{Budget, Job};
use electura_core::model::{Label, LabelKind, Part, Sheet, Symbol};
use electura_core::simulation::*;
use electura_core::{netlist, Project};
use electura_spice::{Run, Supply};
use serde_json::Value;

pub struct Bench {
    pub project: Project,
    pub supplies: Vec<Supply>,
    column: f64,
}

/// Our library; making it takes a while, so it is made once.
pub fn library() -> &'static [Symbol] {
    static LIBRARY: std::sync::OnceLock<Vec<Symbol>> = std::sync::OnceLock::new();
    LIBRARY.get_or_init(electura_library::builtin)
}

impl Bench {
    /// A part a line: reference, name in the library, value, and the nets of its pins in the order of
    /// their numbers; `-` leaves a pin open.
    pub fn new(parts: &str) -> Bench {
        let mut b = Bench { project: Project::new("Bench"), supplies: vec![], column: 0.0 };
        b.project.simulation = Some(Simulation::default());
        for l in parts.lines().filter(|l| !l.trim().is_empty()) {
            let w: Vec<&str> = l.split_whitespace().collect();
            b.part(w[0], w[1], w[2], &w[3..]);
        }
        b
    }

    pub fn part(&mut self, reference: &str, symbol: &str, value: &str, nets: &[&str]) {
        let s = library().iter().find(|s| s.name == symbol).unwrap_or_else(|| panic!("no symbol {symbol}"));
        assert_eq!(s.pins.len(), nets.len(), "{reference}: {symbol} has {} pins", s.pins.len());
        let mut order: Vec<&electura_core::model::Pin> = s.pins.iter().collect();
        order.sort_by(|a, b| netlist::natural_cmp(&a.number, &b.number));
        let units = s.pins.iter().map(|p| p.unit).max().unwrap_or(1).max(1);
        for u in 1..=units {
            self.column += 200.0;
            let id = if u == 1 { reference.to_string() } else { format!("{reference}.{u}") };
            for (p, n) in order.iter().zip(nets).filter(|(p, n)| (p.unit == u || p.unit == 0 && u == 1) && **n != "-") {
                let l = Label { id: format!("l-{id}-{}", p.number), x: self.column + p.x, y: p.y, rot: 0, text: n.to_string(), kind: LabelKind::Global, dir: Default::default() };
                self.sheet().labels.push(l);
            }
            let part = Part { id, symbol: s.id.clone(), x: self.column, y: 0.0, unit: u, reference: reference.into(), value: value.into(), ..Default::default() };
            self.sheet().parts.push(part);
        }
        self.project.symbols.insert(s.id.clone(), s.clone());
    }

    pub fn sheet(&mut self) -> &mut Sheet {
        &mut self.project.sheets[0]
    }

    pub fn sim(&mut self) -> &mut Simulation {
        self.project.simulation.as_mut().unwrap()
    }

    pub fn prop(&mut self, reference: &str, key: &str, value: &str) -> &mut Self {
        for p in self.sheet().parts.iter_mut().filter(|p| p.reference == reference) {
            p.props.insert(key.into(), value.into());
        }
        self
    }

    /// A voltage source on a pin, written `R1.1`, against ground.
    pub fn source(&mut self, name: &str, at: &str, wave: SimWave) -> &mut Self {
        let at = pin(at);
        self.sim().sources.push(SimSource { id: name.to_lowercase(), name: name.into(), at, wave, ..Default::default() });
        self
    }

    pub fn steady(&mut self, name: &str, at: &str, value: f64) -> &mut Self {
        self.source(name, at, SimWave::Steady { value })
    }

    pub fn probe(&mut self, id: &str, at: &str, current: bool) -> &mut Self {
        let at = pin(at);
        self.sim().probes.push(SimProbe { id: id.into(), at, current, ..Default::default() });
        self
    }

    pub fn time(&mut self, length: f64, from_off: bool) -> &mut Self {
        self.sim().run = SimRun { kind: SimKind::Time, time: Some(SimTime { length, step: None, from_off }), ..Default::default() };
        self
    }

    pub fn start(&self) -> Run {
        Run::new(&self.project, &netlist::netlist(&self.project), &self.supplies)
    }

    /// Without what only a run needs.
    pub fn plain(&self) -> Run {
        Run::plain(&self.project, &netlist::netlist(&self.project), &self.supplies)
    }

    pub fn run(&self) -> Value {
        finish(&mut self.start(), &Budget::pieces(u64::MAX))
    }
}

pub fn finish(r: &mut Run, budget: &Budget) -> Value {
    loop {
        let p = r.step(budget);
        if p.done {
            return p.result.unwrap();
        }
    }
}

/// `R1.2` as the key of a pin; units of a part are `U1:2.5`.
pub fn pin(at: &str) -> String {
    let (part, number) = at.split_once('.').unwrap();
    format!("/|{}|{number}", part.replace(':', "."))
}

pub fn signal<'a>(result: &'a Value, id: &str) -> &'a Value {
    result["signals"].as_array().unwrap_or_else(|| panic!("no signals: {result}")).iter().find(|s| s["id"] == id).unwrap_or_else(|| panic!("no signal {id}"))
}

pub fn measure(result: &Value, id: &str, what: &str) -> f64 {
    let s = signal(result, id);
    s["measures"][what].as_f64().unwrap_or_else(|| panic!("no {what} of {id}: {}", s["measures"]))
}

pub fn volts(result: &Value, net: &str) -> f64 {
    result["point"]["nets"][net].as_f64().unwrap_or_else(|| panic!("no {net} in {} {}", result["point"]["nets"], result["findings"]))
}

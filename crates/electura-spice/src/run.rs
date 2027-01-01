//! Running a simulation: the job, and what comes out of it.

use crate::circuit::Circuit;
use crate::deck::Deck;
use crate::kinds::Kind;
use crate::matrix::Complex;
use crate::plan::{self, Finding, Measure, Plan, Supply};
use crate::solve::{March, Small, Solver, Trouble};
use crate::value::{plain, show};
use electura_core::job::{Budget, Job, Progress};
use electura_core::netlist::{Issue, Netlist, Severity};
use electura_core::simulation::{SimKind, SimRun, SimWave, Simulation};
use electura_core::Project;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Numbers kept of a run. With more, every second moment is dropped.
const MOST: usize = 6_000_000;
/// What may be lost when a graph is made of fewer points: this part of the height of its curve.
const SMOOTH: f64 = 5e-4;
/// Points of a sweep or of a frequency response.
const POINTS: u32 = 20_000;

/// One curve of the result.
#[derive(Clone, Debug)]
struct Signal {
    id: String,
    name: String,
    unit: &'static str,
    /// The unknown it is, less another one, times a sign.
    of: usize,
    less: usize,
    sign: f64,
    probe: bool,
}

enum Phase {
    Start,
    Time(Box<March>),
    Sweep { part: usize, at: Vec<f64>, next: usize },
    Frequency { small: Box<Small>, at: Vec<f64>, next: usize },
    Done,
}

pub struct Run {
    plan: Plan,
    run: SimRun,
    project: String,
    solver: Option<Solver>,
    signals: Vec<Signal>,
    /// Time, swept value or frequency of each row.
    x: Vec<f64>,
    /// One number for each signal; for the frequency response two.
    rows: Vec<f64>,
    /// Only every so many-th moment is kept.
    stride: usize,
    seen: usize,
    phase: Phase,
    findings: Vec<Finding>,
    /// The sweep goes over this, in this unit.
    swept: Option<(String, &'static str)>,
    longest: f64,
}

fn finding(severity: Severity, code: &str, message: String) -> Finding {
    Finding { issue: Issue { severity, code: code.into(), message, path: "/".into(), sheet: String::new(), x: None, y: None, items: vec![] }, fix: None }
}

/// The longest step that still shows the signals of the sources, and how many periods the run has.
fn longest_step(sim: &Simulation, length: f64, step: Option<f64>) -> (f64, f64) {
    let fastest = sim.sources.iter().filter(|s| !s.off).map(|s| match &s.wave {
        SimWave::Sine { frequency, .. } | SimWave::Square { frequency, .. } => *frequency,
        _ => 0.0,
    }).fold(0.0, f64::max);
    let most = step.filter(|s| *s > 0.0).unwrap_or(length / 1000.0).min(length / 50.0);
    (if fastest > 0.0 { most.min(1.0 / (40.0 * fastest)) } else { most }, fastest * length)
}

impl Run {
    /// Set a run up. What is wrong with the settings is an error of the run, not of the command.
    pub fn new(project: &Project, net: &Netlist, supplies: &[Supply]) -> Run {
        let point = project.simulation.as_ref().is_none_or(|s| s.run.kind == SimKind::Point);
        Run::measuring(project, net, supplies, if point { Measure::Everywhere } else { Measure::Probes })
    }

    /// The same without the meters that only a run of our own needs: to check it and to export it.
    pub fn plain(project: &Project, net: &Netlist, supplies: &[Supply]) -> Run {
        Run::measuring(project, net, supplies, Measure::Probes)
    }

    fn measuring(project: &Project, net: &Netlist, supplies: &[Supply], measure: Measure) -> Run {
        let none = Simulation::default();
        let sim = project.simulation.as_ref().unwrap_or(&none);
        let run = sim.run.clone();
        let mut plan = plan::plan(project, net, supplies, measure);
        let mut findings = std::mem::take(&mut plan.findings);
        let mut r = Run { plan, run, project: project.name.clone(), solver: None, signals: vec![], x: vec![], rows: vec![], stride: 1, seen: 0, phase: Phase::Start, findings: vec![], swept: None, longest: 0.0 };
        if let Err(e) = r.settings(sim, net) {
            findings.push(finding(Severity::Error, "sim-settings", e));
        }
        if r.run.kind == SimKind::Time {
            let length = r.run.time.as_ref().map_or(0.0, |t| t.length);
            let (most, periods) = longest_step(sim, length, r.run.time.as_ref().and_then(|t| t.step));
            r.longest = most;
            if periods > 20_000.0 {
                findings.push(finding(Severity::Warning, "sim-long", format!("The run lasts {} periods of the fastest source, so it takes long. A shorter run shows the same.", plain(periods.round()))));
            }
        }
        r.findings = findings;
        if !r.stops() {
            let t = r.run.temperature.unwrap_or(crate::device::USUAL);
            match Deck::parse(&r.plan.text).and_then(|d| Circuit::new(&d, t)) {
                Ok(c) => {
                    r.signals = r.signals(sim, net, &c);
                    r.solver = Some(Solver::new(c));
                }
                Err(e) => {
                    let (element, rest) = e.split_once(": ").unwrap_or(("", &e));
                    let message = match r.plan.owner(element) {
                        Some(who) => format!("{who} cannot be calculated: {rest}."),
                        None => format!("The circuit cannot be calculated: {e}."),
                    };
                    r.findings.push(finding(Severity::Error, "sim-circuit", message));
                }
            }
        }
        r
    }

    fn stops(&self) -> bool {
        self.findings.iter().any(|f| f.issue.severity == Severity::Error)
    }

    fn settings(&mut self, sim: &Simulation, net: &Netlist) -> Result<(), String> {
        if let Some(t) = self.run.temperature {
            if !(-200.0..=500.0).contains(&t) {
                return Err("The temperature has to be between -200 and 500 °C.".into());
            }
        }
        match self.run.kind {
            SimKind::Point => {}
            SimKind::Time => {
                let t = self.run.time.as_ref().filter(|t| t.length > 0.0 && t.length.is_finite()).ok_or("Say how long the run has to be.")?;
                if t.step.is_some_and(|s| s < t.length * 1e-7) {
                    return Err("The longest step is so short that the run would never end. Leave it out, or take a shorter run.".into());
                }
            }
            SimKind::Sweep => {
                let s = self.run.sweep.as_ref().filter(|s| !s.what.is_empty()).ok_or("Choose the source or part whose value has to change.")?;
                if s.from == s.to || !s.from.is_finite() || !s.to.is_finite() {
                    return Err("The sweep needs two different values to go between.".into());
                }
                if s.log && (s.from <= 0.0 || s.to <= 0.0) {
                    return Err("A sweep with equal factors needs both its ends above 0.".into());
                }
                if !(2..=POINTS).contains(&s.points) {
                    return Err(format!("A sweep has 2 to {POINTS} points."));
                }
                let source = sim.sources.iter().find(|x| x.id == s.what);
                let element = self.plan.sources.get(&s.what).or_else(|| self.plan.sweeps.get(&s.what));
                if element.is_none() {
                    return Err(match source {
                        Some(x) => format!("The sweep changes {}, which is switched off.", x.name),
                        None => "What the sweep changes is not there, or has no single value. Choose a source, a resistor or a battery.".into(),
                    });
                }
                self.swept = Some(match source {
                    Some(x) => (x.name.clone(), if x.current { "A" } else { "V" }),
                    None => {
                        let who = net.components.iter().find(|c| c.sources().contains(&s.what)).map_or(String::new(), |c| c.reference.clone());
                        let volts = element.is_some_and(|e| e.starts_with(['V', 'v']));
                        if !volts && s.from.min(s.to) <= 0.0 {
                            return Err("A resistance has to stay above 0.".into());
                        }
                        (who, if volts { "V" } else { "Ω" })
                    }
                });
            }
            SimKind::Frequency => {
                let f = self.run.frequency.as_ref().ok_or("Say from which frequency to which the run has to go.")?;
                if f.from <= 0.0 || f.from >= f.to || !f.to.is_finite() {
                    return Err("The frequencies have to be above 0, the first below the last.".into());
                }
                if f64::from(f.per_decade.max(1)) * (f.to / f.from).log10() > f64::from(POINTS) {
                    return Err(format!("That is more than {POINTS} points. Take fewer for every tenfold."));
                }
                if !self.plan.sources.contains_key(&f.input) {
                    return Err("Choose the source that gives the signal. All results are for 1 V or 1 A from it.".into());
                }
            }
        }
        Ok(())
    }

    fn signals(&self, sim: &Simulation, net: &Netlist, c: &Circuit) -> Vec<Signal> {
        let node = |i: usize| c.node.get(&self.plan.nodes[i].to_lowercase()).copied();
        let current = |e: &str| c.current.get(&e.to_lowercase()).copied();
        let pin = |key: &str| net.item_nets.get(key).copied();
        let mut out = Vec::new();
        let who = |key: &str| {
            let mut s = key.split('|');
            let (path, part, number) = (s.next().unwrap_or(""), s.next().unwrap_or(""), s.next().unwrap_or(""));
            let c = net.components.iter().find(|c| c.units.iter().any(|u| u.path == path && u.part == part));
            c.map_or(String::new(), |c| format!("{} pin {number}", c.reference))
        };
        // A net that nobody gave a name is better known by the pin.
        let called = |i: usize, key: &str| if net.nets[i].named { net.nets[i].name.clone() } else { who(key) };
        for p in &sim.probes {
            let own = p.name.clone().filter(|n| !n.trim().is_empty());
            if p.current {
                let Some(i) = self.plan.meters.iter().find(|m| m.pin == p.at).and_then(|m| current(&m.element)) else { continue };
                out.push(Signal { id: p.id.clone(), name: own.unwrap_or_else(|| format!("Current into {}", who(&p.at))), unit: "A", of: i, less: 0, sign: 1.0, probe: true });
                continue;
            }
            let Some(a) = pin(&p.at) else { continue };
            let b = p.to.as_deref().and_then(pin);
            let (Some(of), Some(less)) = (node(a), b.map_or(Some(0), node)) else { continue };
            let usual = match b {
                Some(b) => format!("{} to {}", called(a, &p.at), called(b, p.to.as_deref().unwrap_or(""))),
                None => called(a, &p.at),
            };
            out.push(Signal { id: p.id.clone(), name: own.unwrap_or(usual), unit: "V", of, less, sign: 1.0, probe: true });
        }
        for (i, n) in net.nets.iter().enumerate() {
            if let Some(of) = node(i).filter(|n| *n != 0) {
                out.push(Signal { id: format!("net:{}", n.name), name: n.name.clone(), unit: "V", of, less: 0, sign: 1.0, probe: false });
            }
        }
        for s in &sim.sources {
            if let Some(of) = self.plan.sources.get(&s.id).and_then(|e| current(e)) {
                // What the source gives flows out of its plus side.
                out.push(Signal { id: format!("source:{}", s.id), name: format!("Current from {}", s.name), unit: "A", of, less: 0, sign: -1.0, probe: false });
            }
        }
        out
    }

    /// Keep the solution there is now.
    fn keep(&mut self, x: f64, last: bool) {
        self.seen += 1;
        if !last && !(self.seen - 1).is_multiple_of(self.stride) {
            return;
        }
        let Some(s) = &self.solver else { return };
        self.x.push(x);
        self.rows.extend(self.signals.iter().map(|g| g.sign * (s.x[g.of] - s.x[g.less])));
        if self.rows.len() > MOST && self.x.len() > 2000 {
            let n = self.signals.len();
            let half = |v: &[f64], n: usize| v.chunks(n).step_by(2).flatten().copied().collect::<Vec<_>>();
            self.rows = half(&self.rows, n);
            self.x = half(&self.x, 1);
            self.stride *= 2;
        }
    }

    /// An unknown in words: the net it is, or the part it is inside of.
    fn word(&self, net: &str) -> String {
        let n = net.to_lowercase();
        if let Some(i) = self.plan.nodes.iter().position(|x| x.to_lowercase() == n).or_else(|| self.plan.behind.get(&n).copied()) {
            return format!("the voltage on {}", self.net_name(i));
        }
        match self.plan.owner(&n).or_else(|| n.split_once('_').and_then(|x| self.plan.owner(x.0))) {
            Some(o) => format!("a voltage or current inside {o}"),
            None => format!("the voltage on {net}"),
        }
    }

    fn net_name(&self, i: usize) -> String {
        self.signals.iter().find(|s| s.id.starts_with("net:") && self.solver.as_ref().is_some_and(|c| c.c.node.get(&self.plan.nodes[i].to_lowercase()) == Some(&s.of))).map_or_else(|| self.plan.ground.clone().unwrap_or_default(), |s| s.name.clone())
    }

    /// Why there is no solution, where, and what may help.
    fn why(&self, t: &Trouble, when: Option<String>) -> String {
        let Some(s) = &self.solver else { return "There is no solution.".into() };
        let (Trouble::Stuck(i) | Trouble::Restless(i)) = t;
        let mut who: Vec<String> = s.around(*i).iter().filter_map(|e| self.plan.owner(e).map(str::to_string)).collect();
        who.dedup();
        let none = when.map_or("There is no solution".into(), |w| format!("{w} there is no solution"));
        let word = self.word(&s.c.unknowns[*i]);
        let around = match &who[..] {
            [] => String::new(),
            // It is in the words already.
            [one] if word.ends_with(&format!(" {one}")) => String::new(),
            [one] => format!(" The part there is {one}."),
            more => format!(" The parts there are {}.", plan::list(more)),
        };
        match t {
            Trouble::Stuck(_) => format!("{none}: nothing says what {word} is, or two things say something different.{around} Look for two sources, or a source and an inductor, between the same nets."),
            Trouble::Restless(_) if self.run.kind != SimKind::Time => format!("{none}: {word} keeps jumping.{around} A circuit that oscillates never settles: look at it over time instead. If it should settle, a value may be wrong by a factor of a thousand, or a part may be the wrong way round."),
            Trouble::Restless(_) => format!("{none}: {word} keeps jumping.{around} Often a value there is wrong by a factor of a thousand, or a part is the wrong way round. A little resistance in series with a capacitor or source there can help as well."),
        }
    }

    fn fail(&mut self, t: &Trouble, when: Option<String>) {
        let message = self.why(t, when);
        self.findings.insert(0, finding(Severity::Error, "sim-no-solution", message));
        self.phase = Phase::Done;
    }

    /// One piece of work.
    fn piece(&mut self) {
        let Some(s) = &mut self.solver else {
            self.phase = Phase::Done;
            return;
        };
        match &mut self.phase {
            Phase::Start => {
                let mut march = March::new(self.run.time.as_ref().map_or(1.0, |t| t.length), if self.longest > 0.0 { self.longest } else { 1.0 });
                let timed = self.run.kind == SimKind::Time;
                let off = timed && self.run.time.as_ref().is_some_and(|t| t.from_off);
                if self.run.kind == SimKind::Sweep {
                    let Some(w) = &self.run.sweep else { return };
                    let (n, what) = (w.points.max(2), w.what.clone());
                    let at: Vec<f64> = (0..n).map(|i| {
                        let k = f64::from(i) / f64::from(n - 1);
                        if w.log { w.from * (w.to / w.from).powf(k) } else { w.from + (w.to - w.from) * k }
                    }).collect();
                    let element = self.plan.sources.get(&what).or_else(|| self.plan.sweeps.get(&what)).map(|e| e.to_lowercase()).unwrap_or_default();
                    let Some(part) = s.c.find(&element) else {
                        self.phase = Phase::Done;
                        return;
                    };
                    self.phase = Phase::Sweep { part, at, next: 0 };
                    return;
                }
                let mut began = if off { s.off(march.moment()) } else { s.point() };
                if timed && !off && matches!(began, Err(Trouble::Restless(_))) {
                    // An oscillator may have no state in which it rests.
                    began = s.off(march.moment());
                    if began.is_ok() {
                        self.findings.push(finding(Severity::Info, "sim-from-off", "The circuit has no state in which it rests, so the run begins with the power switched on at 0 s and all capacitors empty.".into()));
                    }
                }
                if let Err(t) = began {
                    let when = Some(if timed { "At the start" } else { "For the settled state" }.to_string());
                    self.fail(&t, when);
                    return;
                }
                match self.run.kind {
                    SimKind::Time => {
                        self.keep(0.0, true);
                        march.time = 0.0;
                        self.phase = Phase::Time(Box::new(march));
                    }
                    SimKind::Frequency => {
                        let Some(f) = &self.run.frequency else { return };
                        let n = (f64::from(f.per_decade.clamp(1, 1000)) * (f.to / f.from).log10()).ceil().max(1.0);
                        let at = (0..=n as usize).map(|i| f.from * (f.to / f.from).powf(i as f64 / n)).collect();
                        self.phase = Phase::Frequency { small: Box::new(s.small()), at, next: 0 };
                    }
                    _ => {
                        self.keep(0.0, true);
                        self.phase = Phase::Done;
                    }
                }
            }
            Phase::Time(m) => {
                if let Err(t) = m.step(s) {
                    let when = Some(format!("At {}", show(m.time, "s")));
                    self.fail(&t, when);
                    return;
                }
                let (time, done) = (m.time, m.done());
                self.keep(time, done);
                if done {
                    self.phase = Phase::Done;
                }
            }
            Phase::Sweep { part, at, next } => {
                let v = at[*next];
                s.c.parts[*part].device.set(v);
                let found = if *next == 0 { s.point() } else { s.next_point() };
                *next += 1;
                let done = *next == at.len();
                if let Err(t) = found {
                    let unit = self.swept.as_ref().map_or("", |s| s.1);
                    self.fail(&t, Some(format!("With {}", show(v, unit))));
                    return;
                }
                self.keep(v, true);
                if done {
                    self.phase = Phase::Done;
                }
            }
            Phase::Frequency { small, at, next } => {
                let f = at[*next];
                let mut x = vec![Complex::default(); s.x.len()];
                let found = small.at(f, &mut x);
                *next += 1;
                let done = *next == at.len();
                if let Err(t) = found {
                    self.fail(&t, Some(format!("At {}", show(f, "Hz"))));
                    return;
                }
                self.x.push(f);
                for g in &self.signals {
                    let v = x[g.of] - x[g.less];
                    self.rows.extend([g.sign * v.re, g.sign * v.im]);
                }
                if done {
                    self.phase = Phase::Done;
                }
            }
            Phase::Done => {}
        }
    }

    fn progress(&self) -> (f64, String) {
        match &self.phase {
            Phase::Start => (0.0, "Finding where the circuit settles".into()),
            Phase::Time(m) => (m.time / m.end, format!("{} of {}", show(m.time, "s"), show(m.end, "s"))),
            Phase::Sweep { at, next, .. } | Phase::Frequency { at, next, .. } => (*next as f64 / at.len() as f64, format!("Point {next} of {}", at.len())),
            Phase::Done => (1.0, String::new()),
        }
    }

    fn result(&self, stopped: bool) -> Value {
        let common = json!({
            "kind": self.run.kind,
            "findings": self.findings,
            "parts": self.plan.parts.len(),
            "assumptions": self.plan.assumptions(),
            "leftOut": self.plan.left_out(),
            "ground": self.plan.ground,
            "temperature": self.run.temperature.unwrap_or(crate::device::USUAL),
        });
        let mut out = common.as_object().cloned().unwrap_or_default();
        if let Some(f) = self.findings.iter().find(|f| f.issue.severity == Severity::Error) {
            out.insert("failed".into(), json!(f.issue.message));
        }
        if stopped {
            out.insert("stopped".into(), json!(true));
        }
        let n = self.signals.len();
        if self.x.is_empty() || n == 0 {
            return Value::Object(out);
        }
        match self.run.kind {
            SimKind::Point => {
                out.insert("point".into(), self.point());
            }
            SimKind::Frequency => {
                out.insert("x".into(), json!({ "label": "Frequency", "unit": "Hz", "log": true, "values": self.x }));
                let signals: Vec<Value> = self.signals.iter().enumerate().map(|(k, g)| {
                    let v: Vec<Complex> = self.rows.chunks(2 * n).map(|r| Complex::new(r[2 * k], r[2 * k + 1])).collect();
                    let db: Vec<f64> = v.iter().map(|v| 20.0 * v.re.hypot(v.im).max(1e-15).log10()).collect();
                    let mut turns = 0.0;
                    let mut last = 0.0;
                    let phase: Vec<Value> = v.iter().enumerate().map(|(i, v)| {
                        let p = v.im.atan2(v.re).to_degrees();
                        if i > 0 && p - last > 180.0 { turns -= 360.0 } else if i > 0 && p - last < -180.0 { turns += 360.0 }
                        last = p;
                        round(p + turns)
                    }).collect();
                    let mut j = head(g);
                    j.insert("measures".into(), response(&self.x, &db));
                    j.insert("values".into(), db.into_iter().map(round).collect());
                    j.insert("phase".into(), json!(phase));
                    Value::Object(j)
                }).collect();
                out.insert("signals".into(), json!(signals));
            }
            kind => {
                let columns: Vec<Vec<f64>> = (0..n).map(|k| {
                    let mut c: Vec<f64> = self.rows.iter().skip(k).step_by(n).copied().collect();
                    // What is left of rounding is nothing.
                    let least = c.iter().fold(0.0, |a: f64, v| a.max(v.abs())) * 1e-9;
                    c.iter_mut().filter(|v| v.abs() < least).for_each(|v| *v = 0.0);
                    c
                }).collect();
                // The values of a sweep were asked for, so they are all in the table.
                let kept = if self.run.kind == SimKind::Sweep { (0..self.x.len()).collect() } else { thin(&self.x, &columns) };
                let (label, unit) = match &self.swept {
                    Some((name, unit)) if kind == SimKind::Sweep => (name.clone(), *unit),
                    _ => ("Time".to_string(), "s"),
                };
                let log = kind == SimKind::Sweep && self.run.sweep.as_ref().is_some_and(|s| s.log);
                out.insert("x".into(), json!({ "label": label, "unit": unit, "log": log, "values": kept.iter().map(|i| self.x[*i]).collect::<Vec<_>>() }));
                out.insert("steps".into(), json!(self.seen));
                let signals: Vec<Value> = self.signals.iter().zip(&columns).map(|(g, c)| {
                    let mut j = head(g);
                    j.insert("values".into(), kept.iter().map(|i| round(c[*i])).collect());
                    j.insert("measures".into(), if kind == SimKind::Time { measures(&self.x, c) } else { extremes(c) });
                    Value::Object(j)
                }).collect();
                out.insert("signals".into(), json!(signals));
            }
        }
        Value::Object(out)
    }

    /// The settled circuit: volts of nets, amperes into pins, watts in parts.
    fn point(&self) -> Value {
        let Some(s) = &self.solver else { return Value::Null };
        let value = |g: &Signal| {
            let v = g.sign * (s.x[g.of] - s.x[g.less]);
            if v.abs() < if g.unit == "V" { 1e-9 } else { 1e-13 } { 0.0 } else { v }
        };
        let mut nets: Map<String, Value> = self.signals.iter().filter_map(|g| Some((g.id.strip_prefix("net:")?.to_string(), json!(round(value(g)))))).collect();
        if let Some(g) = &self.plan.ground {
            nets.insert(g.clone(), json!(0.0));
        }
        let mut pins = Map::new();
        let mut watts: BTreeMap<&str, f64> = BTreeMap::new();
        for m in &self.plan.meters {
            let e = m.element.to_lowercase();
            let (Some(i), Some(part)) = (s.c.current.get(&e), s.c.find(&e)) else { continue };
            pins.insert(m.pin.clone(), json!(round(s.x[*i])));
            if let (Some(who), Some(node)) = (self.plan.owners.get(&e), s.c.parts[part].nodes.first()) {
                *watts.entry(who).or_default() += s.x[*i] * s.x[*node];
            }
        }
        let probes: Vec<Value> = self.signals.iter().filter(|g| !g.id.starts_with("net:")).map(|g| {
            let mut j = head(g);
            j.insert("value".into(), json!(round(value(g))));
            Value::Object(j)
        }).collect();
        json!({ "nets": nets, "pins": pins, "power": watts.into_iter().map(|(k, v)| (k.to_string(), json!(round(v)))).collect::<Map<_, _>>(), "probes": probes })
    }

    /// The circuit for another simulator.
    pub fn netlist(&self) -> String {
        let n = plain;
        let run = match (self.run.kind, &self.run.time, &self.run.sweep, &self.run.frequency) {
            (SimKind::Time, Some(t), _, _) => {
                let most = if self.longest > 0.0 { self.longest } else { t.length / 1000.0 };
                format!(".tran {} {} 0 {}{}", n(most), n(t.length), n(most), if t.from_off { " uic" } else { "" })
            }
            (SimKind::Sweep, _, Some(s), _) if s.points > 1 => {
                let e = self.plan.sources.get(&s.what).or_else(|| self.plan.sweeps.get(&s.what)).cloned().unwrap_or_default();
                let note = if s.log { "* Electura sweeps this with equal factors; here the steps are equal.\n" } else { "" };
                format!("{note}.dc {e} {} {} {}", n(s.from), n(s.to), n((s.to - s.from) / f64::from(s.points - 1)))
            }
            (SimKind::Frequency, _, _, Some(f)) => format!(".ac dec {} {} {}", f.per_decade.max(1), n(f.from), n(f.to)),
            _ => ".op".into(),
        };
        let temperature = self.run.temperature.map_or(String::new(), |t| format!(".temp {}\n", n(t)));
        let left = self.plan.left_out();
        let left = if left.is_empty() { String::new() } else { format!("* Left out, as they have no model: {}\n", left.join(" ")) };
        format!("* {}: made by Electura\n{left}{}{temperature}{run}\n.end\n", self.project.replace(['\n', '\r'], " "), self.plan.text)
    }

    /// What every part is calculated as, and what has to be done before a run says something.
    pub fn check(&self) -> Value {
        json!({
            "parts": self.plan.parts,
            "findings": self.findings,
            "ground": self.plan.ground,
            "assumptions": self.plan.assumptions(),
            "leftOut": self.plan.left_out(),
            "sweeps": self.plan.sweeps.keys().collect::<Vec<_>>(),
            "kinds": Kind::ALL.iter().filter(|k| k.0 != Kind::Open).map(|k| json!({ "id": k.1, "words": k.2 })).collect::<Vec<_>>(),
        })
    }

    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }
}

impl Job for Run {
    fn step(&mut self, budget: &Budget) -> Progress {
        while !matches!(self.phase, Phase::Done) {
            self.piece();
            if budget.spent() {
                break;
            }
        }
        let (progress, message) = self.progress();
        let done = matches!(self.phase, Phase::Done);
        Progress { done, progress, message, preview: None, result: done.then(|| self.result(false)) }
    }

    fn cancel(&mut self, keep: bool) -> Option<Value> {
        (keep && self.x.len() > 1).then(|| self.result(true))
    }
}

fn head(g: &Signal) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("id".into(), json!(g.id));
    m.insert("name".into(), json!(g.name));
    m.insert("unit".into(), json!(g.unit));
    if g.probe {
        m.insert("probe".into(), json!(true));
    }
    m
}

/// Six digits say more than a simulation knows, and keep the result small.
fn round(v: f64) -> Value {
    if v.abs() < 1e-15 {
        return json!(0.0);
    }
    let v: f64 = format!("{v:.6e}").parse().unwrap_or(v);
    json!(v)
}

/// The points that are needed to draw all curves: one is left out while a straight line passes close
/// enough to it in each of them.
fn thin(x: &[f64], columns: &[Vec<f64>]) -> Vec<usize> {
    let n = x.len();
    if n < 3 {
        return (0..n).collect();
    }
    let slack: Vec<f64> = columns.iter().map(|c| {
        let (a, b) = c.iter().fold((f64::MAX, f64::MIN), |r, v| (r.0.min(*v), r.1.max(*v)));
        ((b - a) * SMOOTH).max(1e-12)
    }).collect();
    let mut kept = vec![0];
    let mut doors = vec![(f64::MIN, f64::MAX); columns.len()];
    let mut from = 0;
    let mut i = 1;
    while i < n {
        let dx = x[i] - x[from];
        let mut open = true;
        for (k, c) in columns.iter().enumerate() {
            let s = (c[i] - c[from]) / dx;
            open &= dx != 0.0 && s >= doors[k].0 && s <= doors[k].1;
        }
        if !open && i - 1 > from {
            from = i - 1;
            kept.push(from);
            doors.fill((f64::MIN, f64::MAX));
            continue;
        }
        if dx != 0.0 {
            for (k, c) in columns.iter().enumerate() {
                let d = c[i] - c[from];
                doors[k] = (doors[k].0.max((d - slack[k]) / dx), doors[k].1.min((d + slack[k]) / dx));
            }
        }
        i += 1;
    }
    kept.push(n - 1);
    kept
}

fn extremes(c: &[f64]) -> Value {
    json!({ "min": round(c.iter().copied().fold(f64::MAX, f64::min)), "max": round(c.iter().copied().fold(f64::MIN, f64::max)) })
}

/// What a meter and an oscilloscope would show of a signal.
fn measures(t: &[f64], v: &[f64]) -> Value {
    let mut out = extremes(v);
    let (min, max) = (v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(f64::MIN, f64::max));
    // Its middle once it is under way: at the start it may come from further.
    let late = &v[t.partition_point(|x| *x < (t[0] + t[t.len() - 1]) / 2.0).min(v.len() - 1)..];
    let (low_end, high_end) = (late.iter().copied().fold(f64::MAX, f64::min), late.iter().copied().fold(f64::MIN, f64::max));
    let (middle, gap) = ((low_end + high_end) / 2.0, (high_end - low_end) * 0.1);
    // Where it goes up through the middle, having been well below it.
    let mut ups = Vec::new();
    let mut low = false;
    for i in 1..v.len() {
        low |= v[i] < middle - gap;
        if low && v[i - 1] < middle && v[i] >= middle {
            ups.push(t[i - 1] + (t[i] - t[i - 1]) * (middle - v[i - 1]) / (v[i] - v[i - 1]));
            low = false;
        }
    }
    let mut span = (t[0], t[t.len() - 1]);
    // The last periods that are alike: the first after switching on is often longer.
    let all: Vec<f64> = ups.windows(2).map(|w| w[1] - w[0]).rev().take(10).collect();
    let alike = all.iter().take_while(|p| (*p - all[0]).abs() < 0.01 * all[0]).count();
    let periods = &all[..alike];
    if periods.len() >= 2 && high_end - low_end > (max - min) * 1e-3 + 1e-9 {
        out["frequency"] = round(periods.len() as f64 / periods.iter().sum::<f64>());
        // Over whole periods, or the average depends on where the run ends.
        span = (ups[ups.len() - 1 - periods.len()], ups[ups.len() - 1]);
        let above: f64 = (1..v.len()).filter(|i| t[*i] > span.0 && t[*i] <= span.1 && v[*i] + v[*i - 1] > 2.0 * middle).map(|i| t[i] - t[i - 1]).sum();
        out["duty"] = round(100.0 * above / (span.1 - span.0));
    }
    let (mut sum, mut square, mut time) = (0.0, 0.0, 0.0);
    for i in 1..v.len() {
        if t[i - 1] >= span.0 * (1.0 - 1e-12) && t[i] <= span.1 * (1.0 + 1e-12) {
            let (a, b, dt) = (v[i - 1], v[i], t[i] - t[i - 1]);
            sum += dt * (a + b) / 2.0;
            square += dt * (a * a + a * b + b * b) / 3.0;
            time += dt;
        }
    }
    if time > 0.0 {
        out["mean"] = round(sum / time);
        out["rms"] = round((square / time).sqrt());
    }
    out
}

/// Largest gain, and where it is 3 dB less.
fn response(f: &[f64], db: &[f64]) -> Value {
    let top = db.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |x| x.0);
    let mut out = json!({ "max": round(db[top]), "at": round(f[top]) });
    let level = db[top] - 20.0 * std::f64::consts::SQRT_2.log10();
    let between = |a: usize, b: usize| round(f[a] * (f[b] / f[a]).powf((level - db[a]) / (db[b] - db[a])));
    if let Some(i) = (top + 1..db.len()).find(|i| db[*i] < level) {
        out["upper"] = between(i - 1, i);
    }
    if let Some(i) = (0..top).rev().find(|i| db[*i] < level) {
        out["lower"] = between(i, i + 1);
    }
    out
}

/// A result as a table: the first column what the curves are over, then one or two for each signal.
pub fn csv(result: &Value, only: Option<&[String]>) -> Result<String, String> {
    let quote = |t: &str| if t.contains([',', '"', '\n']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t.to_string() };
    let number = |v: &Value| v.as_f64().map_or(String::new(), plain);
    if let Some(p) = result.get("point") {
        let mut out = String::from("Net,Voltage (V)\n");
        for (n, v) in p["nets"].as_object().into_iter().flatten() {
            out += &format!("{},{}\n", quote(n), number(v));
        }
        return Ok(out);
    }
    let (Some(x), Some(signals)) = (result["x"]["values"].as_array(), result["signals"].as_array()) else { return Err("This result has no curves.".into()) };
    let chosen: Vec<&Value> = signals.iter().filter(|s| only.is_none_or(|o| o.iter().any(|i| Some(i.as_str()) == s["id"].as_str()))).collect();
    let mut head = vec![quote(&format!("{} ({})", result["x"]["label"].as_str().unwrap_or(""), result["x"]["unit"].as_str().unwrap_or("")))];
    for s in &chosen {
        let name = s["name"].as_str().unwrap_or("");
        if s.get("phase").is_some() {
            head.push(quote(&format!("{name} (dB)")));
            head.push(quote(&format!("{name} (°)")));
        } else {
            head.push(quote(&format!("{name} ({})", s["unit"].as_str().unwrap_or(""))));
        }
    }
    let mut out = head.join(",") + "\n";
    for (i, x) in x.iter().enumerate() {
        out += &number(x);
        for s in &chosen {
            for key in ["values", "phase"] {
                if let Some(v) = s.get(key) {
                    out.push(',');
                    out += &number(&v[i]);
                }
            }
        }
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measuring_a_signal() {
        let t: Vec<f64> = (0..=5000).map(|i| f64::from(i) * 1e-5).collect();
        let v: Vec<f64> = t.iter().map(|t| 2.0 + 3.0 * (std::f64::consts::TAU * 220.0 * t).sin()).collect();
        let m = measures(&t, &v);
        let near = |k: &str, want: f64| assert!((m[k].as_f64().unwrap() - want).abs() < 2e-3 * want, "{k}: {}", m[k]);
        near("frequency", 220.0);
        near("mean", 2.0);
        near("rms", (4.0f64 + 4.5).sqrt());
        near("max", 5.0);
        near("duty", 50.0);
        // Fewer points draw the same curve.
        let kept = thin(&t, std::slice::from_ref(&v));
        assert!(kept.len() < t.len() / 3, "{}", kept.len());
        for i in 0..t.len() {
            let k = kept.partition_point(|x| *x <= i).clamp(1, kept.len() - 1);
            let (a, b) = (kept[k - 1], kept[k]);
            let line = v[a] + (v[b] - v[a]) * (t[i] - t[a]) / (t[b] - t[a]);
            assert!((line - v[i]).abs() < 0.01, "{i}: {line} and not {}", v[i]);
        }
    }

    #[test]
    fn a_band_has_two_ends() {
        let f: Vec<f64> = (0..=600).map(|i| 10f64.powf(f64::from(i) / 100.0)).collect();
        let db: Vec<f64> = f.iter().map(|f| -10.0 * (1.0 + (100.0 / f).powi(2)).log10() - 10.0 * (1.0 + (f / 1e4).powi(2)).log10()).collect();
        let r = response(&f, &db);
        assert!((r["lower"].as_f64().unwrap() - 100.0).abs() < 2.0 && (r["upper"].as_f64().unwrap() - 1e4).abs() < 200.0, "{r}");
    }

    #[test]
    fn a_table_for_a_spreadsheet() {
        let r = json!({ "x": { "label": "Time", "unit": "s", "values": [0.0, 0.001] }, "signals": [{ "id": "a", "name": "A, \"b\"", "unit": "V", "values": [1.0, 2.5] }, { "id": "c", "name": "C", "unit": "V", "values": [0.0, 1e-9] }] });
        assert_eq!(csv(&r, None).unwrap(), "Time (s),\"A, \"\"b\"\" (V)\",C (V)\n0,1,0\n0.001,2.5,1e-9\n");
        assert_eq!(csv(&r, Some(&["c".into()])).unwrap(), "Time (s),C (V)\n0,0\n0.001,1e-9\n");
        assert!(csv(&json!({}), None).is_err());
    }
}

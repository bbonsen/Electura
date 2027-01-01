//! From the schematic to a circuit in the language of SPICE.
//!
//! The text made here is what is calculated and what is exported, so both are the same circuit. Every
//! part is accounted for: it is exact, calculated as something typical, has a maker's model, conducts
//! nothing by its nature, or is named as left out.

use crate::builtin;
use crate::circuit::Circuit;
use crate::deck::Deck;
use crate::kinds::{self, Kind};
use crate::models::{self, Node, Offer, Role};
use crate::value::{plain, schematic, show, spice};
use electura_core::model::{Pin, Symbol};
use electura_core::netlist::{Component, Issue, Netlist, Severity};
use electura_core::simulation::{SimSource, SimWave, Simulation};
use electura_core::Project;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

/// A part that the analysis of the board says supplies a net: a connector with 5 V on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Supply {
    pub reference: String,
    pub net: String,
    pub value: f64,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    #[serde(flatten)]
    pub issue: Issue,
    /// What can be done about it with one click.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<Value>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// Its value says it all.
    Exact,
    /// As a typical part of its kind.
    Typical,
    /// With a model from a file.
    Model,
    /// A connector or test point: it conducts nothing by itself.
    Open,
    /// Left out because nothing is known about it.
    Missing,
    /// Left out because the user said so.
    Out,
    NotFitted,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SettingNow {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub value: Option<f64>,
    /// Set for the simulation, and not from the value of the part or typical.
    pub given: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PinNow {
    pub number: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
    /// The node of its model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
}

/// What a part is in the simulation.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PartPlan {
    #[serde(rename = "ref")]
    pub reference: String,
    pub value: String,
    /// `<path>|<part id>` of each unit.
    pub parts: Vec<String>,
    pub status: Status,
    /// In words: "an NPN transistor with a gain of 200".
    #[serde(rename = "as")]
    pub as_what: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,
    /// Kinds it could be calculated as, going by its pins.
    pub choices: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub settings: Vec<SettingNow>,
    pub pins: Vec<PinNow>,
    /// Nodes of its model, when that is a circuit.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<Node>,
    /// Why it is left out, and what to do.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// Where a current is measured: in series with a pin.
#[derive(Clone, Debug)]
pub struct Meter {
    pub pin: String,
    pub element: String,
}

#[derive(Default)]
pub struct Plan {
    pub parts: Vec<PartPlan>,
    pub findings: Vec<Finding>,
    /// The circuit, without what to calculate.
    pub text: String,
    /// Node of each net.
    pub nodes: Vec<String>,
    /// Who an element belongs to, by its name in small letters: a part, or a source.
    pub owners: HashMap<String, String>,
    pub meters: Vec<Meter>,
    /// Net of each node that is behind a meter.
    pub behind: HashMap<String, usize>,
    /// Element of each source that is switched on, by id.
    pub sources: BTreeMap<String, String>,
    /// Element and property of each part whose value can be swept, by `<path>|<part id>`.
    pub sweeps: BTreeMap<String, String>,
    pub ground: Option<String>,
}

impl Plan {
    pub fn stops(&self) -> bool {
        self.findings.iter().any(|f| f.issue.severity == Severity::Error)
    }

    /// Who is meant by the element of this name.
    pub fn owner(&self, element: &str) -> Option<&str> {
        let first = element.split(['.', '#']).next().unwrap_or(element);
        self.owners.get(&first.to_lowercase()).map(String::as_str)
    }

    /// The calculated parts that are not exact, in words.
    pub fn assumptions(&self) -> Vec<String> {
        let mut by: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for p in &self.parts {
            if p.status == Status::Typical || p.status == Status::Exact && ["switch", "changeover", "fuse", "potentiometer"].contains(&p.kind.unwrap_or("")) {
                by.entry(&p.as_what).or_default().push(&p.reference);
            }
        }
        by.into_iter().map(|(what, refs)| format!("{} {} calculated as {what}.", list(&refs), if refs.len() == 1 { "is" } else { "are" })).collect()
    }

    pub fn left_out(&self) -> Vec<String> {
        self.parts.iter().filter(|p| matches!(p.status, Status::Missing | Status::Out)).map(|p| p.reference.clone()).collect()
    }
}

/// `R1, R2 and R3`, and no more than eight of them.
pub fn list<S: AsRef<str>>(items: &[S]) -> String {
    let items: Vec<&str> = items.iter().map(AsRef::as_ref).collect();
    match items.len() {
        0 => String::new(),
        1 => items[0].into(),
        n if n > 8 => format!("{} and {} more", items[..7].join(", "), n - 7),
        n => format!("{} and {}", items[..n - 1].join(", "), items[n - 1]),
    }
}

/// The name of a net without the sheets it is on.
pub fn is_ground(net: &str) -> bool {
    let n = net.rsplit('/').next().unwrap_or(net).to_uppercase();
    ["GND", "0", "0V", "AGND", "DGND", "GNDA", "GNDD", "GNDPWR", "PGND", "VSS", "EARTH"].contains(&n.as_str())
}

/// The voltage a net has by its name: `+5V`, `3V3`, `-12V`.
fn named_voltage(net: &str) -> Option<f64> {
    let n = net.rsplit('/').next().unwrap_or(net).to_uppercase();
    let (sign, n) = match n.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, n.strip_prefix('+').unwrap_or(&n)),
    };
    let n = n.trim_end_matches('A');
    let i = n.find('V')?;
    let (a, b) = (&n[..i], &n[i + 1..]);
    if a.is_empty() || !a.chars().all(|c| c.is_ascii_digit() || c == '.') || !b.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    format!("{a}{}{b}", if b.is_empty() { "" } else { "." }).parse::<f64>().ok().map(|v| v * sign)
}

/// A name that every simulator can read.
fn clean(t: &str) -> String {
    let t: String = t.trim_start_matches('/').chars().map(|c| match c {
        c if c.is_ascii_alphanumeric() || c == '_' => c,
        '+' => 'p',
        _ => '_',
    }).collect();
    let mut out = String::new();
    for c in t.chars() {
        if c != '_' || !out.ends_with('_') {
            out.push(c);
        }
    }
    out.trim_matches('_').to_string()
}

/// The signal of a source in the language of SPICE. `length`: how long the run is.
fn wave(w: &SimWave, length: f64) -> Result<String, String> {
    let n = plain;
    Ok(match w {
        SimWave::Steady { value } => format!("DC {}", n(*value)),
        SimWave::Sine { offset, amplitude, frequency, phase, delay } => {
            if *frequency <= 0.0 {
                return Err("needs a frequency above 0".into());
            }
            format!("SIN({} {} {} {} 0 {})", n(*offset), n(*amplitude), n(*frequency), n(*delay), n(*phase))
        }
        SimWave::Square { low, high, frequency, duty, delay, edge } => {
            if *frequency <= 0.0 {
                return Err("needs a frequency above 0".into());
            }
            let period = 1.0 / frequency;
            let on = period * (duty / 100.0).clamp(0.0, 1.0);
            if on <= 0.0 || on >= period {
                return Ok(format!("DC {}", n(if on <= 0.0 { *low } else { *high })));
            }
            let edge = edge.filter(|e| *e > 0.0).unwrap_or(period / 500.0).min(on * 0.5).min((period - on) * 0.5);
            format!("PULSE({} {} {} {} {} {} {})", n(*low), n(*high), n(*delay), n(edge), n(edge), n(on - edge), n(period))
        }
        SimWave::Step { from, to, at, edge } => {
            let edge = edge.filter(|e| *e > 0.0).unwrap_or(if length > 0.0 { length * 1e-5 } else { 1e-6 });
            if *at > 0.0 { format!("PWL(0 {} {} {} {} {})", n(*from), n(*at), n(*from), n(at + edge), n(*to)) } else { format!("PWL(0 {} {} {})", n(*from), n(edge), n(*to)) }
        }
        SimWave::Points { points } => {
            if points.is_empty() {
                return Err("has no points".into());
            }
            if points.windows(2).any(|w| w[1][0] <= w[0][0]) {
                return Err("has points that do not go forward in time".into());
            }
            if points.len() == 1 { format!("DC {}", n(points[0][1])) } else { format!("PWL({})", points.iter().map(|p| format!("{} {}", n(p[0]), n(p[1]))).collect::<Vec<_>>().join(" ")) }
        }
    })
}

/// A model from a file, made ready: inside a circuit of its own, so that nothing in it meets another.
struct Ready {
    offer: Offer,
    /// Name of the circuit around it.
    around: String,
    /// What kind of part it is, for a `.model`.
    kind: Option<Kind>,
}

struct Writer<'a> {
    net: &'a Netlist,
    sim: &'a Simulation,
    project: &'a Project,
    plan: Plan,
    lines: String,
    typical: BTreeMap<String, String>,
    circuits: BTreeSet<&'static str>,
    names: HashSet<String>,
    /// Pins at which a current is measured; `None` for all of them.
    meters: Option<HashSet<String>>,
    makers: BTreeMap<String, Result<Ready, String>>,
    maker_text: String,
    /// Two nodes whose voltage is fixed, and by whom.
    fixed: Vec<(String, String, String)>,
    /// Nodes that something drives.
    driven: HashSet<String>,
    /// The part being written: where its pins are.
    here: BTreeMap<String, String>,
    length: f64,
}

/// What to measure the current at.
pub enum Measure {
    /// The probes of the project.
    Probes,
    /// Every pin of every part, for the settled circuit.
    Everywhere,
}

/// Make the circuit. `supplies` comes from the properties of the parts, see [`Supply`].
pub fn plan(project: &Project, net: &Netlist, supplies: &[Supply], measure: Measure) -> Plan {
    let none = Simulation::default();
    let sim = project.simulation.as_ref().unwrap_or(&none);
    let meters = match measure {
        Measure::Everywhere => None,
        Measure::Probes => Some(sim.probes.iter().filter(|p| p.current).map(|p| p.at.clone()).collect()),
    };
    let mut w = Writer {
        net, sim, project, meters, plan: Plan::default(), lines: String::new(), typical: BTreeMap::new(), circuits: BTreeSet::new(), names: HashSet::new(), makers: BTreeMap::new(), maker_text: String::new(), fixed: vec![], driven: HashSet::new(), here: BTreeMap::new(),
        length: sim.run.time.as_ref().map_or(0.0, |t| t.length),
    };
    w.nets();
    for c in &net.components {
        w.part(c, supplies);
    }
    w.sources();
    w.supplies(supplies);
    w.checks();
    w.finish()
}

impl<'a> Writer<'a> {
    fn find(&mut self, severity: Severity, code: &str, message: String, at: Option<&str>, fix: Option<Value>) {
        let (path, id) = at.map(|a| {
            let mut s = a.split('|');
            (s.next().unwrap_or("/").to_string(), s.next().unwrap_or("").to_string())
        }).unwrap_or(("/".into(), String::new()));
        let sheet = self.net.instances.iter().find(|i| i.key == path).map_or_else(|| self.project.root.clone(), |i| i.sheet.clone());
        let part = self.project.sheets.iter().find(|s| s.id == sheet).and_then(|s| s.parts.iter().find(|p| p.id == id));
        let issue = Issue { severity, code: code.into(), message, path, sheet, x: part.map(|p| p.x), y: part.map(|p| p.y), items: if id.is_empty() { vec![] } else { vec![id] } };
        self.plan.findings.push(Finding { issue, fix });
    }

    /// A name for every net; the one all voltages are measured against is 0.
    fn nets(&mut self) {
        let asked = self.sim.run.ground.as_deref().filter(|g| !g.is_empty());
        let ground = match asked {
            Some(g) => self.net.nets.iter().position(|n| n.name == g),
            None => {
                // `GND` before others that are called something like it.
                let plain = self.net.nets.iter().position(|n| n.name.eq_ignore_ascii_case("GND"));
                plain.or_else(|| self.net.nets.iter().position(|n| is_ground(&n.name)))
            }
        };
        if let (Some(g), None) = (asked, ground) {
            self.find(Severity::Error, "sim-no-ground", format!("The simulation measures against the net {g}, which is no longer there. Choose another one under Settings of the run."), None, None);
        } else if ground.is_none() {
            self.find(Severity::Error, "sim-no-ground", "There is no ground. Every voltage is measured against one net: place a GND symbol on it, or choose a net as ground under Settings of the run.".into(), None, None);
        }
        self.plan.ground = ground.map(|g| self.net.nets[g].name.clone());
        let mut used: HashSet<String> = HashSet::from(["0".into()]);
        for (i, n) in self.net.nets.iter().enumerate() {
            if Some(i) == ground {
                self.plan.nodes.push("0".into());
                continue;
            }
            let base = match clean(&n.name) {
                t if t.is_empty() => "net".to_string(),
                t if t.starts_with(|c: char| c.is_ascii_digit()) => format!("n{t}"),
                t => t,
            };
            let mut name = base.clone();
            let mut k = 2;
            while !used.insert(name.to_lowercase()) {
                name = format!("{base}_{k}");
                k += 1;
            }
            self.plan.nodes.push(name);
        }
    }

    fn element(&mut self, letter: char, of: &str, owner: &str) -> String {
        let of = clean(of);
        let base = if of.starts_with(|c: char| c.eq_ignore_ascii_case(&letter)) { of } else { format!("{letter}{of}") };
        let mut name = base.clone();
        let mut k = 2;
        while !self.names.insert(name.to_lowercase()) {
            name = format!("{base}_{k}");
            k += 1;
        }
        self.plan.owners.insert(name.to_lowercase(), owner.to_string());
        name
    }

    fn line(&mut self, text: &str) {
        self.lines.push_str(text);
        self.lines.push('\n');
    }

    /// The node of a pin of the part that is being written, behind a meter when its current is wanted.
    fn pin(&mut self, number: &str) -> Result<String, String> {
        self.here.get(number).cloned().ok_or_else(|| format!("its pin {number} is not on the schematic: one of its units is missing"))
    }

    /// The circuit a maker's model is in, with its pins in the order of the offer or of its kind.
    fn maker(&mut self, name: &str) -> Result<(), String> {
        if !self.makers.contains_key(name) {
            let made = self.wrap(name);
            self.makers.insert(name.to_string(), made);
        }
        match &self.makers[name] {
            Ok(_) => Ok(()),
            Err(e) => Err(e.clone()),
        }
    }

    fn wrap(&mut self, name: &str) -> Result<Ready, String> {
        let m = self.sim.models.get(name).ok_or_else(|| format!("its model {name} is not in the project. Load the file it is in again"))?;
        let offers = models::read(&m.text).map_err(|e| format!("its model {name}: {e}"))?;
        let offer = offers.into_iter().find(|o| o.name.eq_ignore_ascii_case(name)).ok_or_else(|| format!("its model {name} is not in the text that was loaded for it"))?;
        let around = format!("model{}_{}", self.makers.len() + 1, clean(name));
        let (pins, call, kind) = match offer.kind.as_str() {
            "circuit" => {
                let pins: Vec<String> = (1..=offer.nodes.len()).map(|i| format!("p{i}")).collect();
                let call = format!("X1 {} {}", pins.join(" "), offer.name);
                (pins.join(" "), call, None)
            }
            kind => {
                let (pins, letter, tail, kind) = match kind {
                    "diode" => ("a k", "D1", "a k", Kind::Diode),
                    "npn" => ("c b e", "Q1", "c b e", Kind::Npn),
                    "pnp" => ("c b e", "Q1", "c b e", Kind::Pnp),
                    "nmos" => ("d g s", "M1", "d g s s", Kind::Nmos),
                    "pmos" => ("d g s", "M1", "d g s s", Kind::Pmos),
                    "mosfet" => ("d g s", "M1", "d g s", if m.text.to_lowercase().contains("pchan") { Kind::Pmos } else { Kind::Nmos }),
                    "njfet" => ("d g s", "J1", "d g s", Kind::Njfet),
                    "pjfet" => ("d g s", "J1", "d g s", Kind::Pjfet),
                    _ => return Err(format!("its model {name} is a variation of another one that is not in the file")),
                };
                (pins.to_string(), format!("{letter} {tail} {}", offer.name), Some(kind))
            }
        };
        let text: String = m.text.lines().filter(|l| !l.trim().eq_ignore_ascii_case(".end")).map(|l| format!("{}\n", l.trim_end())).collect();
        let text = format!("* From the file {}\n.subckt {around} {pins}\n{text}{call}\n.ends\n", m.file.replace(['\n', '\r'], " "));
        // Try it by itself, so that what is wrong with it is said about this part.
        let alone = format!("{text}X1 {} {around}\n", (1..=pins.split(' ').count()).map(|i| format!("t{i}")).collect::<Vec<_>>().join(" "));
        let c = Deck::parse(&alone).and_then(|d| Circuit::new(&d, crate::device::USUAL)).map_err(|e| format!("its model {name} cannot be calculated: {}", inner(&e)))?;
        for n in &c.notes {
            self.find(Severity::Info, "sim-model-partly", n.clone(), None, None);
        }
        self.maker_text.push_str(&text);
        Ok(Ready { offer, around, kind })
    }

    /// One part: recognise it, write it, and account for it.
    fn part(&mut self, c: &'a Component, supplies: &[Supply]) {
        let Some(s) = self.project.symbols.get(&c.symbol) else { return };
        let mut now = PartPlan { reference: c.reference.clone(), value: c.value.clone(), parts: c.sources(), status: Status::Missing, as_what: String::new(), kind: None, choices: vec![], model: None, settings: vec![], pins: vec![], nodes: vec![], why: None };
        let at: BTreeMap<String, (String, usize)> = s.pins.iter().filter_map(|p| {
            let unit = c.units.iter().find(|u| p.unit == 0 || u.unit == p.unit)?;
            let key = format!("{}|{}|{}", unit.path, unit.part, p.number);
            let net = *self.net.item_nets.get(&key)?;
            Some((p.number.clone(), (key, net)))
        }).collect();
        now.pins = s.pins.iter().map(|p| PinNow { number: p.number.clone(), name: p.name.clone(), net: at.get(&p.number).map(|a| self.net.nets[a.1].name.clone()), node: None }).collect();
        now.choices = Kind::ALL.iter().filter(|k| k.0 != Kind::Open && roles(k.0, s).is_ok()).map(|k| k.1).collect();
        let asked = c.props.get("model").map(|m| m.trim()).unwrap_or("");
        let supplied = supplies.iter().any(|x| x.reference == c.reference);
        if c.dnp {
            now.status = Status::NotFitted;
            now.as_what = "not fitted".into();
            self.plan.parts.push(now);
            return;
        }
        if asked == "none" {
            now.status = Status::Out;
            now.as_what = "left out, as you chose".into();
            self.plan.parts.push(now);
            return;
        }
        let known = kinds::recognise(c, s);
        // A model of the same name as the part is meant for it.
        let maker = match asked {
            "" => self.sim.models.keys().find(|m| m.eq_ignore_ascii_case(c.value.trim())).cloned(),
            m if m.starts_with("builtin:") => None,
            m => Some(m.to_string()),
        };
        let kind = match asked.strip_prefix("builtin:") {
            Some(id) => Kind::from_id(id),
            None => known,
        };
        // Write it aside, so that nothing is left of a part that fails halfway.
        let before = (self.lines.len(), self.plan.meters.len(), self.fixed.len());
        self.here.clear();
        for (number, (key, net)) in &at {
            let node = self.plan.nodes[*net].clone();
            let wanted = self.meters.as_ref().is_none_or(|m| m.contains(key));
            let node = if wanted && kind != Some(Kind::Open) {
                let element = self.element('V', &format!("i_{}_{number}", c.reference), &c.reference);
                let behind = format!("{}#{}", clean(&c.reference), clean(number)).replace('#', "_pin_");
                self.line(&format!("{element} {node} {behind} 0"));
                self.plan.meters.push(Meter { pin: key.clone(), element });
                self.plan.behind.insert(behind.to_lowercase(), *net);
                behind
            } else {
                node
            };
            self.here.insert(number.clone(), node);
        }
        let written = match maker {
            Some(m) => self.with_maker(c, s, kind, &m, &mut now),
            None => self.with_kind(c, s, kind, &mut now),
        };
        if let Err(why) = written {
            self.lines.truncate(before.0);
            self.plan.meters.truncate(before.1);
            self.fixed.truncate(before.2);
            now.status = Status::Missing;
            now.as_what = "left out".into();
            let part = now.parts.first().cloned();
            if supplied {
                now.status = Status::Open;
                now.as_what = "the source that its property supply makes it".into();
            } else {
                let message = format!("{} is left out of the simulation: {why}.", named(c));
                self.find(Severity::Warning, "sim-no-model", message, part.as_deref(), None);
                now.why = Some(capital(&why));
            }
        }
        self.plan.parts.push(now);
    }

    fn with_maker(&mut self, c: &Component, s: &Symbol, kind: Option<Kind>, name: &str, now: &mut PartPlan) -> Result<(), String> {
        now.model = Some(name.to_string());
        self.maker(name)?;
        let Some(Ok(ready)) = self.makers.get(name) else { return Err("its model is not there".into()) };
        let (offer, around, of) = (ready.offer.clone(), ready.around.clone(), ready.kind);
        now.status = Status::Model;
        now.as_what = format!("the model {name}");
        if let Some(of) = of {
            // The pins are those of its kind. A diode is a diode, whatever sort the symbol shows.
            let fits = match (of, kind) {
                (Kind::Diode, Some(Kind::Schottky | Kind::Led | Kind::Zener | Kind::Bridge | Kind::TwoWay)) => kind.unwrap_or(of),
                _ => of,
            };
            now.kind = Some(fits.id());
            let groups = roles(fits, s).map_err(|e| format!("its model {name} is that of a part of another kind: {e}"))?;
            return self.devices(c, fits, &groups, Some(&around), "");
        }
        now.kind = kind.map(Kind::id);
        now.nodes = offer.nodes.clone();
        let given = models::parse_pins(c.props.get("modelPins").map_or("", String::as_str));
        let (found, open) = models::fit(&offer, s, kind);
        let groups = if given.is_empty() { found } else { given.clone() };
        for (pin, node) in groups.iter().flatten() {
            if let Some(p) = now.pins.iter_mut().find(|p| p.number == *pin) {
                p.node = Some(node.clone());
            }
        }
        if given.is_empty() && !open.is_empty() {
            return Err(format!("its model {name} does not say which pin {} is. Choose the pins under Models of the parts", list(&open)));
        }
        for group in &groups {
            let mut nodes = Vec::new();
            for n in &offer.nodes {
                let (pin, _) = group.iter().find(|g| g.1 == n.name.to_lowercase()).ok_or_else(|| format!("no pin is chosen for {} of its model {name}. Choose the pins under Models of the parts", n.name))?;
                nodes.push(self.pin(pin)?);
            }
            let element = self.element('X', &c.reference, &c.reference);
            self.line(&format!("{element} {} {around}", nodes.join(" ")));
        }
        Ok(())
    }

    fn with_kind(&mut self, c: &Component, s: &Symbol, kind: Option<Kind>, now: &mut PartPlan) -> Result<(), String> {
        let Some(kind) = kind else { return Err("nothing says how it behaves. Load a model from its maker, or choose what to calculate it as, under Models of the parts".into()) };
        now.kind = Some(kind.id());
        if kind == Kind::Open {
            now.status = Status::Open;
            now.as_what = "open: it conducts nothing by itself".into();
            return Ok(());
        }
        now.status = if kind.exact() { Status::Exact } else { Status::Typical };
        let values = settings(c, s, kind)?;
        now.settings = values.clone();
        let of = |key: &str| values.iter().find(|v| v.key == key).and_then(|v| v.value);
        if let Some(v) = values.iter().find(|v| v.value.is_none()) {
            return Err(format!("its value '{}' does not say the {}. Write it as the value, or under Models of the parts", c.value, lower(v.label)));
        }
        let v = |key: &str| of(key).unwrap_or(0.0);
        for x in &values {
            let most = ["resistance", "capacitance", "inductance", "frequency", "ron", "gate", "gain", "threshold", "bandwidth", "slew", "current", "idss", "pinch", "ratio", "delay", "vf", "vz"];
            if most.contains(&x.key) && x.value.is_some_and(|v| v < 0.0 || v == 0.0 && !["resistance", "capacitance", "delay", "gate"].contains(&x.key)) {
                return Err(format!("its {} is not above 0", lower(x.label)));
            }
        }
        let groups = roles(kind, s)?;
        now.as_what = words(kind, &values, &groups);
        let r = c.reference.clone();
        let part = c.sources().first().cloned().unwrap_or_default();
        let two = |w: &mut Self, g: &[String]| Ok::<_, String>((w.pin(&g[0])?, w.pin(&g[1])?));
        match kind {
            Kind::Resistor | Kind::Resistors | Kind::Ferrite | Kind::Fuse => {
                for g in &groups {
                    let (a, b) = two(self, g)?;
                    let e = self.element('R', &r, &r);
                    self.line(&format!("{e} {a} {b} {}", plain(v("resistance"))));
                    if groups.len() == 1 {
                        self.plan.sweeps.insert(part.clone(), e);
                    }
                }
            }
            Kind::Network => {
                for pin in &groups[0][1..] {
                    let (a, b) = (self.pin(&groups[0][0])?, self.pin(pin)?);
                    let e = self.element('R', &r, &r);
                    self.line(&format!("{e} {a} {b} {}", plain(v("resistance"))));
                }
            }
            Kind::Shunt => {
                let p = groups[0].iter().map(|p| self.pin(p)).collect::<Result<Vec<_>, _>>()?;
                for (a, b, x) in [(0, 1, v("resistance")), (0, 2, 1e-3), (1, 3, 1e-3)] {
                    let e = self.element('R', &r, &r);
                    self.line(&format!("{e} {} {} {}", p[a], p[b], plain(x)));
                }
            }
            Kind::Potentiometer => {
                let p = groups[0].iter().map(|p| self.pin(p)).collect::<Result<Vec<_>, _>>()?;
                let part = (v("position") / 100.0).clamp(0.0, 1.0);
                // The wiper has a little resistance of its own, so its ends are never quite 0.
                for (a, b, x) in [(0, 1, part), (1, 2, 1.0 - part)] {
                    let e = self.element('R', &r, &r);
                    self.line(&format!("{e} {} {} {}", p[a], p[b], plain((v("resistance") * x).max(v("resistance") * 1e-4).max(1e-3))));
                }
            }
            Kind::Capacitor => {
                let (a, mut b) = two(self, &groups[0])?;
                if v("esr") > 0.0 {
                    let e = self.element('R', &format!("{r}_esr"), &r);
                    let inside = format!("{}_inside", clean(&r));
                    self.line(&format!("{e} {inside} {b} {}", plain(v("esr"))));
                    b = inside;
                }
                let e = self.element('C', &r, &r);
                let start = if v("start") == 0.0 { String::new() } else { format!(" IC={}", plain(v("start"))) };
                self.line(&format!("{e} {a} {b} {}{start}", plain(v("capacitance"))));
            }
            Kind::Inductor => {
                let (a, mut b) = two(self, &groups[0])?;
                if v("resistance") > 0.0 {
                    let e = self.element('R', &format!("{r}_wire"), &r);
                    let inside = format!("{}_inside", clean(&r));
                    self.line(&format!("{e} {inside} {b} {}", plain(v("resistance"))));
                    b = inside;
                }
                let e = self.element('L', &r, &r);
                self.line(&format!("{e} {a} {b} {}", plain(v("inductance"))));
            }
            Kind::Crystal => {
                let (a, b) = two(self, &groups[0])?;
                let c1 = 10e-15;
                let l = 1.0 / ((std::f64::consts::TAU * v("frequency")).powi(2) * c1);
                let n = clean(&r);
                let (er, el, ec, eo) = (self.element('R', &r, &r), self.element('L', &r, &r), self.element('C', &r, &r), self.element('C', &format!("{r}_case"), &r));
                self.line(&format!("{er} {a} {n}_x {}\n{el} {n}_x {n}_y {}\n{ec} {n}_y {b} {}\n{eo} {a} {b} 3e-12", plain(v("resistance")), plain(l), plain(c1)));
            }
            Kind::Transformer => {
                let p = groups[0].iter().map(|p| self.pin(p)).collect::<Result<Vec<_>, _>>()?;
                let (e1, e2, k) = (self.element('L', &format!("{r}_primary"), &r), self.element('L', &format!("{r}_secondary"), &r), self.element('K', &r, &r));
                self.line(&format!("{e1} {} {} {}\n{e2} {} {} {}\n{k} {e1} {e2} {}", p[0], p[1], plain(v("inductance")), p[2], p[3], plain(v("inductance") / v("ratio").powi(2)), plain((v("coupling") / 100.0).clamp(0.0, 1.0))));
            }
            Kind::Switch => {
                for g in &groups {
                    let (a, b) = two(self, g)?;
                    let e = self.element('R', &r, &r);
                    self.line(&format!("{e} {a} {b} {}", if v("closed") > 0.5 { "0.01" } else { "1e9" }));
                }
            }
            Kind::Changeover => {
                for g in &groups {
                    for (k, pin) in g[1..].iter().enumerate() {
                        let (a, b) = (self.pin(&g[0])?, self.pin(pin)?);
                        let e = self.element('R', &r, &r);
                        self.line(&format!("{e} {a} {b} {}", if v("position") == (k + 1) as f64 { "0.01" } else { "1e9" }));
                    }
                }
            }
            Kind::Battery => {
                let (a, b) = two(self, &groups[0])?;
                let e = self.element('V', &r, &r);
                let mut plus = a.clone();
                if v("resistance") > 0.0 {
                    plus = format!("{}_inside", clean(&r));
                    let x = self.element('R', &format!("{r}_inside"), &r);
                    self.line(&format!("{x} {plus} {a} {}", plain(v("resistance"))));
                } else {
                    self.fixed.push((a.clone(), b.clone(), r.clone()));
                }
                self.line(&format!("{e} {plus} {b} {}", plain(v("voltage"))));
                self.plan.sweeps.insert(part, e);
            }
            Kind::OpAmp | Kind::Comparator | Kind::Regulator | Kind::Reference | Kind::Timer => {
                let (text, call) = match kind {
                    Kind::OpAmp => (builtin::OPAMP, format!("electura_opamp PARAMS: GAIN={} GBW={} SLEW={} HEAD={} IMAX={}", plain(v("gain")), plain(v("bandwidth")), plain(v("slew") * 1e6), plain(v("headroom")), plain(v("current")))),
                    Kind::Comparator => (builtin::COMPARATOR, format!("electura_comparator PARAMS: DELAY={} RON={}", plain(v("delay").max(1e-9)), plain(v("ron")))),
                    Kind::Regulator => (builtin::REGULATOR, format!("electura_regulator{} PARAMS: VREG={} DROP={} IMAX={}", if v("voltage") < 0.0 { "_negative" } else { "" }, plain(v("voltage").abs()), plain(v("drop")), plain(v("current")))),
                    Kind::Reference => (builtin::REFERENCE, format!("electura_reference PARAMS: VREF={}", plain(v("voltage")))),
                    _ => (builtin::TIMER, "electura_555".into()),
                };
                self.circuits.insert(text);
                for g in &groups {
                    let nodes = g.iter().map(|p| self.pin(p)).collect::<Result<Vec<_>, _>>()?;
                    if kind == Kind::Regulator {
                        self.driven.insert(nodes[1].clone());
                    }
                    let e = self.element('X', &r, &r);
                    self.line(&format!("{e} {} {call}", nodes.join(" ")));
                }
            }
            _ => {
                let usual = kind.settings().iter().zip(&values).all(|(s, v)| v.value == Some(s.usual));
                let name = if usual { format!("typical_{}", kind.id()) } else { format!("typical_{}", clean(&r)) };
                let p_type = matches!(kind, Kind::Pnp | Kind::DarlingtonP | Kind::Pmos | Kind::Pjfet);
                let card = match kind {
                    Kind::Diode | Kind::Bridge => builtin::diode(&name, v("vf")),
                    Kind::Schottky => builtin::schottky(&name, v("vf")),
                    Kind::Led => builtin::led(&name, v("vf")),
                    Kind::Zener => builtin::zener(&name, v("vz")),
                    // The one behind it conducts forward and adds its voltage.
                    Kind::TwoWay => builtin::zener(&name, (v("vz") - 0.75).max(0.5)),
                    Kind::Npn | Kind::Pnp => builtin::bipolar(&name, p_type, v("gain")),
                    Kind::DarlingtonN | Kind::DarlingtonP => builtin::bipolar(&name, p_type, v("gain").max(1.0).sqrt()),
                    Kind::Nmos | Kind::Pmos => builtin::mosfet(&name, p_type, v("threshold"), v("ron"), v("gate")),
                    Kind::Njfet | Kind::Pjfet => builtin::jfet(&name, p_type, v("idss"), v("pinch")),
                    _ => format!("{}\n{}", builtin::led(&format!("{name}_led"), v("vf")), builtin::bipolar(&name, false, 200.0)),
                };
                self.typical.insert(name.clone(), card);
                if kind == Kind::Optocoupler {
                    let p = groups[0].iter().map(|p| self.pin(p)).collect::<Result<Vec<_>, _>>()?;
                    let n = clean(&r);
                    let (m, d, q, f) = (self.element('V', &format!("{r}_led"), &r), self.element('D', &r, &r), self.element('Q', &r, &r), self.element('F', &r, &r));
                    // The light makes a current in the base.
                    self.line(&format!("{m} {} {n}_led 0\n{d} {n}_led {} {name}_led\n{q} {} {n}_base {} {name}\n{f} {} {n}_base {m} {}", p[0], p[1], p[2], p[3], p[2], plain(v("ratio") / 100.0 / 200.0)));
                    return Ok(());
                }
                self.devices(c, kind, &groups, None, &name)?;
            }
        }
        Ok(())
    }

    /// Diodes and transistors: with a typical model, or within the circuit of a maker's.
    fn devices(&mut self, c: &Component, kind: Kind, groups: &[Vec<String>], around: Option<&str>, model: &str) -> Result<(), String> {
        let r = c.reference.as_str();
        let letter = match (around, kind) {
            (Some(_), _) => 'X',
            (_, Kind::Npn | Kind::Pnp | Kind::DarlingtonN | Kind::DarlingtonP) => 'Q',
            (_, Kind::Nmos | Kind::Pmos) => 'M',
            (_, Kind::Njfet | Kind::Pjfet) => 'J',
            _ => 'D',
        };
        let model = around.unwrap_or(model);
        for (i, g) in groups.iter().enumerate() {
            let mut nodes = g.iter().map(|p| self.pin(p)).collect::<Result<Vec<_>, _>>()?;
            if kind == Kind::TwoWay {
                let middle = format!("{}_middle", clean(r));
                for end in &nodes {
                    let e = self.element(letter, r, r);
                    self.lines.push_str(&format!("{e} {middle} {end} {model}\n"));
                }
                return Ok(());
            }
            if matches!(kind, Kind::DarlingtonN | Kind::DarlingtonP) {
                let n = format!("{}_second{}", clean(r), i + 1);
                let (q1, q2, r1, r2) = (self.element(letter, r, r), self.element(letter, r, r), self.element('R', &format!("{r}_a"), r), self.element('R', &format!("{r}_b"), r));
                self.line(&format!("{q1} {} {} {n} {model}\n{q2} {} {n} {} {model}\n{r1} {} {n} 1e4\n{r2} {n} {} 200", nodes[0], nodes[1], nodes[0], nodes[2], nodes[1], nodes[2]));
                continue;
            }
            // A MOSFET of the typical kind has its bulk at its source already.
            nodes.truncate(if letter == 'D' || kind == Kind::Diode { 2 } else { 3 });
            let e = self.element(letter, r, r);
            self.line(&format!("{e} {} {model}", nodes.join(" ")));
        }
        Ok(())
    }

    fn sources(&mut self) {
        let sim = self.sim;
        for s in sim.sources.iter().filter(|s| !s.off) {
            if let Err(why) = self.source(s) {
                self.find(Severity::Error, "sim-source", format!("The source {} {why}.", s.name), Some(&s.at), None);
            }
        }
        for p in &sim.probes {
            for at in [Some(&p.at), p.to.as_ref()].into_iter().flatten() {
                if !self.net.item_nets.contains_key(at) {
                    self.find(Severity::Warning, "sim-probe", "A probe sits on a pin that is no longer there. Place it again or take it away.".into(), Some(at), Some(json!({ "kind": "removeProbe", "id": p.id })));
                }
            }
        }
    }

    fn source(&mut self, s: &SimSource) -> Result<(), String> {
        let node = |w: &Self, key: &str| w.net.item_nets.get(key).map(|n| w.plan.nodes[*n].clone()).ok_or("sits on a pin that is no longer there. Place it again or take it away".to_string());
        let plus = node(self, &s.at)?;
        let minus = match &s.to {
            Some(t) => node(self, t)?,
            None => "0".into(),
        };
        if plus == minus {
            return Err("has both ends on the same net, so it does nothing".into());
        }
        let w = wave(&s.wave, self.length)?;
        // The source of the signal for a frequency response gives 1 V or 1 A.
        let input = self.sim.run.kind == electura_core::simulation::SimKind::Frequency && self.sim.run.frequency.as_ref().is_some_and(|f| f.input == s.id);
        let w = if input { format!("{w} AC 1") } else { w };
        let name = if s.name.trim().is_empty() { &s.id } else { &s.name };
        if s.current {
            let e = self.element('I', name, name);
            // In SPICE a current flows through the source from its first node to its second.
            self.line(&format!("{e} {minus} {plus} {w}"));
            self.plan.sources.insert(s.id.clone(), e);
        } else {
            let e = self.element('V', name, name);
            let r = s.resistance.unwrap_or(0.0);
            let mut inside = plus.clone();
            if r > 0.0 {
                inside = format!("{}_inside", clean(&e));
                let x = self.element('R', &format!("{e}_inside"), name);
                self.line(&format!("{x} {inside} {plus} {}", plain(r)));
            } else {
                self.fixed.push((plus.clone(), minus.clone(), name.to_string()));
            }
            self.line(&format!("{e} {inside} {minus} {w}"));
            self.plan.sources.insert(s.id.clone(), e);
        }
        self.driven.extend([plus, minus]);
        Ok(())
    }

    /// Parts that supply a net by their property, where nothing else does.
    fn supplies(&mut self, supplies: &[Supply]) {
        for f in self.fixed.clone() {
            self.driven.extend([f.0, f.1]);
        }
        for s in supplies {
            let Some(net) = self.net.nets.iter().position(|n| n.name == s.net) else { continue };
            let node = self.plan.nodes[net].clone();
            let dead = self.net.components.iter().any(|c| c.reference == s.reference && c.dnp);
            if node == "0" || dead || self.driven.contains(&node) {
                continue;
            }
            let e = self.element('V', &format!("supply_{}", s.reference), &s.reference);
            self.line(&format!("{e} {node} 0 DC {}", plain(s.value)));
            self.fixed.push((node.clone(), "0".into(), s.reference.clone()));
            self.driven.insert(node);
            if let Some(p) = self.plan.parts.iter_mut().find(|p| p.reference == s.reference && p.status == Status::Open) {
                p.as_what = format!("a source of {} on {}, from its property supply", show(s.value, "V"), s.net);
                p.why = None;
            }
        }
    }

    fn checks(&mut self) {
        if self.net.components.is_empty() {
            self.find(Severity::Error, "sim-empty", "There is nothing on the schematic to calculate.".into(), None, None);
            return;
        }
        // Two things that fix the same voltage.
        let mut groups: HashMap<String, String> = HashMap::new();
        fn root(g: &HashMap<String, String>, n: &str) -> String {
            let mut n = n.to_string();
            while let Some(up) = g.get(&n) {
                n.clone_from(up);
            }
            n
        }
        let fixed = self.fixed.clone();
        for (i, (a, b, who)) in fixed.iter().enumerate() {
            let (ra, rb) = (root(&groups, a), root(&groups, b));
            if ra == rb {
                let same = fixed[..i].iter().find(|f| (&f.0, &f.1) == (a, b) || (&f.1, &f.0) == (a, b));
                let message = match same {
                    Some(f) => format!("{} and {who} both fix the voltage between the same two nets. Take one away, or give one of them a resistance within.", f.2),
                    None => format!("{who} closes a ring of sources that each fix a voltage. Take one away, or give one of them a resistance within."),
                };
                self.find(Severity::Error, "sim-source-conflict", message, None, None);
            } else {
                groups.insert(ra, rb);
            }
        }
        // A supply net with nothing behind it.
        for (i, n) in self.net.nets.iter().enumerate() {
            let node = self.plan.nodes[i].clone();
            let Some(v) = named_voltage(&n.name).filter(|_| n.global && node != "0" && !self.driven.contains(&node)) else { continue };
            let Some(first) = n.nodes.first() else { continue };
            // On a connector first: that is where the power comes in.
            let at = n.nodes.iter().find(|x| x.reference.starts_with('J')).unwrap_or(first);
            let key = format!("{}|{}|{}", at.path, at.part, at.pin);
            let fix = json!({ "kind": "source", "at": key, "value": v, "label": format!("Place a source of {}", show(v, "V")) });
            self.find(Severity::Warning, "sim-no-supply", format!("Nothing supplies {}. Place a source of {} on it, or it has no voltage.", n.name, show(v, "V")), Some(&key), Some(fix));
        }
        let drives = self.sim.sources.iter().any(|s| !s.off) || !self.fixed.is_empty() || self.plan.parts.iter().any(|p| p.kind == Some("battery") && p.status == Status::Exact);
        if !drives {
            self.find(Severity::Error, "sim-no-source", "Nothing drives the circuit. Place a source where the power comes in: choose Place a source, and click on a pin or wire.".into(), None, None);
        }
    }

    fn finish(mut self) -> Plan {
        let mut text = String::new();
        let _ = writeln!(text, "{}", self.lines.trim_end());
        for card in self.typical.values() {
            let _ = writeln!(text, "{card}");
        }
        for c in &self.circuits {
            let _ = writeln!(text, "{c}");
        }
        text.push_str(&self.maker_text);
        self.plan.text = text;
        self.plan.findings.sort_by_key(|f| f.issue.severity);
        self.plan
    }
}

/// The message of an error without the names of the circuits we put around a model.
fn inner(e: &str) -> String {
    let mut e = e;
    while let Some((head, rest)) = e.split_once(": ") {
        if !(head.starts_with("x1") && !head.contains(' ')) {
            break;
        }
        if head.matches('.').count() >= 2 {
            break;
        }
        e = rest;
    }
    e.replace("x1.x1.", "").replace("x1.", "")
}

fn named(c: &Component) -> String {
    if c.value.is_empty() || c.value == c.reference { c.reference.clone() } else { format!("{} ({})", c.reference, c.value) }
}

fn capital(t: &str) -> String {
    let mut c = t.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) + "."
}

fn lower(t: &str) -> String {
    let mut c = t.chars();
    c.next().map_or(String::new(), |f| f.to_lowercase().collect::<String>() + c.as_str())
}

/// A part with the values that matter, in words.
fn words(kind: Kind, values: &[SettingNow], groups: &[Vec<String>]) -> String {
    let v = |k: &str| values.iter().find(|s| s.key == k).and_then(|s| s.value).unwrap_or(0.0);
    let many = if groups.len() > 1 { format!("{} times ", groups.len()) } else { String::new() };
    let a = |t: &str| if t.starts_with(|c: char| "aeioAEIOLN".contains(c)) && !t.starts_with("linear") { format!("an {t}") } else { format!("a {t}") };
    let typical = |t: &str| format!("{many}a typical {t}");
    match kind {
        Kind::Resistor | Kind::Resistors | Kind::Network | Kind::Shunt | Kind::Ferrite => format!("{many}{} of {}", a(kind.words()), show(v("resistance"), "Ω")),
        Kind::Fuse => "a fuse that is whole".into(),
        Kind::Potentiometer => format!("a potentiometer of {} at {} %", show(v("resistance"), "Ω"), plain(v("position"))),
        Kind::Capacitor => format!("a capacitor of {}", show(v("capacitance"), "F")),
        Kind::Inductor => format!("an inductor of {}", show(v("inductance"), "H")),
        Kind::Crystal => format!("a typical crystal of {}", show(v("frequency"), "Hz")),
        Kind::Transformer => format!("a typical transformer of {} to 1", plain(v("ratio"))),
        Kind::Diode | Kind::Schottky | Kind::Led | Kind::Bridge => typical(&format!("{} with {} at 10 mA", kind.words(), show(v("vf"), "V"))),
        Kind::Zener | Kind::TwoWay => typical(&format!("{} of {}", kind.words(), show(v("vz"), "V"))),
        Kind::Npn | Kind::Pnp | Kind::DarlingtonN | Kind::DarlingtonP => typical(&format!("{} with a gain of {}", kind.words(), plain(v("gain")))),
        Kind::Nmos | Kind::Pmos => typical(&format!("{} with a threshold of {} and {} when on", kind.words(), show(v("threshold"), "V"), show(v("ron"), "Ω"))),
        Kind::Njfet | Kind::Pjfet => typical(&format!("{} with {} at most", kind.words(), show(v("idss"), "A"))),
        Kind::Optocoupler => typical(&format!("optocoupler that passes on {} %", plain(v("ratio")))),
        Kind::OpAmp => typical(&format!("operational amplifier with {} bandwidth", show(v("bandwidth"), "Hz"))),
        Kind::Regulator => typical(&format!("{} of {}", kind.words(), show(v("voltage"), "V"))),
        Kind::Reference => typical(&format!("{} of {}", kind.words(), show(v("voltage"), "V"))),
        Kind::Comparator | Kind::Timer => typical(kind.words()),
        Kind::Switch => format!("a switch that is {}", if v("closed") > 0.5 { "closed" } else { "open" }),
        Kind::Changeover => match v("position") as i64 {
            0 => "a changeover switch that is open".into(),
            n => format!("a changeover switch in position {n}"),
        },
        Kind::Battery => format!("a battery of {}", show(v("voltage"), "V")),
        Kind::Open => "open".into(),
    }
}

/// The values of a part: set for the simulation, read from its value, or typical.
fn settings(c: &Component, s: &Symbol, kind: Kind) -> Result<Vec<SettingNow>, String> {
    let mut given: BTreeMap<String, f64> = BTreeMap::new();
    for pair in c.props.get("modelValues").map_or("", String::as_str).split(',').filter(|p| !p.trim().is_empty()) {
        let (k, v) = pair.split_once('=').and_then(|(k, v)| Some((k.trim().to_string(), spice(v.trim())?))).ok_or_else(|| format!("its property modelValues has '{}', which is not a name with a number", pair.trim()))?;
        given.insert(k, v);
    }
    let text = c.value.trim();
    let about = format!("{} {} {}", c.value, c.description, s.name);
    let name = s.name.to_uppercase();
    Ok(kind.settings().iter().map(|x| {
        let from_part = match (kind, x.key) {
            (Kind::Resistor | Kind::Resistors | Kind::Network | Kind::Shunt | Kind::Potentiometer, "resistance") => schematic(text, "R"),
            (Kind::Capacitor, "capacitance") => schematic(text, "F"),
            (Kind::Inductor, "inductance") => schematic(text, "H"),
            (Kind::Crystal, "frequency") => schematic(text, "Hz"),
            (Kind::Battery, "voltage") => schematic(text, "V"),
            (Kind::Led, "vf") => Some(kinds::led_voltage(&about).unwrap_or(2.0)),
            (Kind::Zener | Kind::TwoWay, "vz") => kinds::zener_voltage(text),
            (Kind::Regulator, "voltage") => if s.pins.iter().any(|p| models::role(&p.name) == Some(Role::Adjust)) { Some(1.25) } else { kinds::fixed_voltage(text).or_else(|| kinds::fixed_voltage(&s.name)) },
            (Kind::Switch, "closed") => name.contains("BRIDGED").then_some(1.0),
            (Kind::Changeover, "position") => (name.contains("JUMPER") && !name.contains("BRIDGED")).then_some(0.0),
            _ => None,
        };
        let own = given.get(x.key).copied();
        SettingNow { key: x.key, label: x.label, unit: x.unit, value: own.or(from_part).or((!x.usual.is_nan()).then_some(x.usual)), given: own.is_some() }
    }).collect())
}

/// The pins of a symbol in the order its kind needs them, once for each copy of it in the housing.
pub fn roles(kind: Kind, s: &Symbol) -> Result<Vec<Vec<String>>, String> {
    let pins: Vec<&Pin> = s.pins.iter().collect();
    let name = |p: &Pin| kinds::pin_name(&p.name);
    let number = |p: &&Pin| p.number.clone();
    let wrong = || format!("the pins of its symbol are not those of {}", kind.words());
    let called = |n: &str| pins.iter().find(|p| name(p) == n).map(number);
    let all = |list: &[&str]| list.iter().map(|n| called(n)).collect::<Option<Vec<_>>>();
    let two = || (pins.len() == 2).then(|| pins.iter().map(number).collect::<Vec<_>>());
    match kind {
        Kind::Resistor | Kind::Inductor | Kind::Ferrite | Kind::Fuse | Kind::TwoWay => two().map(|p| vec![p]),
        Kind::Capacitor | Kind::Battery => all(&["+", "-"]).or_else(two).map(|p| vec![p]),
        Kind::Crystal => {
            let ends: Vec<String> = pins.iter().filter(|p| !kinds::GND.contains(&name(p).as_str()) && name(p) != "NC").map(number).collect();
            (ends.len() == 2).then_some(vec![ends])
        }
        Kind::Resistors | Kind::Switch => (!pins.is_empty() && pins.len().is_multiple_of(2)).then(|| pins.chunks(2).map(|p| p.iter().map(number).collect()).collect()),
        Kind::Network => {
            let com = pins.iter().position(|p| name(p).starts_with("COM"));
            com.filter(|_| pins.len() > 2).map(|c| vec![std::iter::once(&pins[c]).chain(pins.iter().enumerate().filter(|(i, _)| *i != c).map(|x| x.1)).map(number).collect()])
        }
        Kind::Shunt => (pins.len() == 4).then(|| vec![pins.iter().map(number).collect()]),
        Kind::Potentiometer => {
            let w = (pins.len() == 3).then(|| pins.iter().position(|p| ["W", "WIPER"].contains(&name(p).as_str())).or_else(|| pins.iter().position(|p| p.number == "2"))).flatten();
            w.map(|w| {
                let ends: Vec<String> = pins.iter().enumerate().filter(|(i, _)| *i != w).map(|x| number(x.1)).collect();
                vec![vec![ends[0].clone(), pins[w].number.clone(), ends[1].clone()]]
            })
        }
        Kind::Transformer => all(&["P1", "P2", "S1", "S2"]).map(|p| vec![p]),
        Kind::Diode | Kind::Schottky | Kind::Led | Kind::Zener => {
            let ends = |c: char| pins.iter().filter(|p| {
                let n = name(p);
                n == c.to_string() || n.len() == 2 && (n.starts_with(c) && n.ends_with(|d: char| d.is_ascii_digit()) || n.ends_with(c) && "RGBWY".contains(&n[..1]))
            }).map(number).collect::<Vec<_>>();
            let (a, k, com) = (ends('A'), ends('K'), called("COM"));
            match (a.len(), k.len(), com) {
                (1, 1, Some(m)) => Some(vec![vec![a[0].clone(), m.clone()], vec![m, k[0].clone()]]),
                (n, 1, None) if n > 0 => Some(a.iter().map(|a| vec![a.clone(), k[0].clone()]).collect()),
                (1, n, None) if n > 0 => Some(k.iter().map(|k| vec![a[0].clone(), k.clone()]).collect()),
                // Without names: pin 1 is the cathode, as on every diode.
                (0, 0, None) => two().map(|p| vec![vec![p[1].clone(), p[0].clone()]]),
                _ => None,
            }
        }
        Kind::Bridge => {
            let ac: Vec<String> = pins.iter().filter(|p| ["~", "AC", "AC1", "AC2", ""].contains(&name(p).as_str())).map(number).collect();
            all(&["+", "-"]).filter(|_| ac.len() == 2).map(|p| vec![vec![ac[0].clone(), p[0].clone()], vec![ac[1].clone(), p[0].clone()], vec![p[1].clone(), ac[0].clone()], vec![p[1].clone(), ac[1].clone()]])
        }
        Kind::Npn | Kind::Pnp | Kind::DarlingtonN | Kind::DarlingtonP => all(&["C", "B", "E"]).map(|p| vec![p]),
        Kind::Nmos | Kind::Pmos | Kind::Njfet | Kind::Pjfet => all(&["D", "G", "S"]).map(|p| vec![p]).or_else(|| Some(vec![all(&["D1", "G1", "S1"])?, all(&["D2", "G2", "S2"])?])),
        Kind::Optocoupler => all(&["A", "K", "C", "E"]).map(|p| vec![p]),
        Kind::Changeover => {
            let com: Vec<usize> = pins.iter().enumerate().filter(|(_, p)| name(p).starts_with("COM")).map(|x| x.0).collect();
            if com.is_empty() {
                // A jumper with three pads: the middle one is in the middle of its name.
                all(&["C", "A", "B"]).filter(|_| pins.len() == 3).map(|p| vec![p])
            } else {
                // Each common pin stands before the two it can touch.
                let each = com.iter().enumerate().map(|(k, c)| {
                    let to = com.get(k + 1).copied().unwrap_or(pins.len());
                    pins[*c..to].iter().map(number).collect::<Vec<_>>()
                }).collect::<Vec<_>>();
                each.iter().all(|g| g.len() == 3).then_some(each)
            }
        }
        Kind::OpAmp | Kind::Comparator | Kind::Regulator | Kind::Reference | Kind::Timer => return circuits(kind, s).ok_or_else(wrong),
        Kind::Open => Some(vec![]),
    }.ok_or_else(wrong)
}

/// The same for what is more than a few pins: by what each pin does.
fn circuits(kind: Kind, s: &Symbol) -> Option<Vec<Vec<String>>> {
    use Role::*;
    let want: &[&[Role]] = match kind {
        Kind::OpAmp => &[&[Plus], &[Minus], &[High], &[Low, Ground], &[Out]],
        // The output of an LM311 goes to its ground pin and not to its lower supply.
        Kind::Comparator => &[&[Plus], &[Minus], &[High], &[Ground, Low], &[Out]],
        Kind::Regulator => &[&[In], &[Out], &[Ground, Adjust, Low]],
        Kind::Reference => &[&[Cathode], &[Anode], &[Reference]],
        _ => &[&[Ground], &[Trigger], &[Out], &[Reset], &[Control], &[Threshold], &[Discharge], &[High]],
    };
    let role = |p: &Pin| models::role(&kinds::pin_name(&p.name));
    let mut units: Vec<u32> = s.pins.iter().filter(|p| role(p) == Some(want[if kind == Kind::OpAmp || kind == Kind::Comparator { 4 } else { 0 }][0])).map(|p| p.unit).collect();
    units.dedup();
    let out: Option<Vec<Vec<String>>> = units.iter().map(|u| {
        want.iter().map(|any| {
            any.iter().find_map(|r| s.pins.iter().find(|p| (p.unit == *u) && role(p) == Some(*r)).or_else(|| s.pins.iter().find(|p| !units.contains(&p.unit) && role(p) == Some(*r)))).map(|p| p.number.clone())
        }).collect()
    }).collect();
    out.filter(|o| !o.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_of_every_recognised_symbol() {
        for s in electura_library::builtin() {
            let c = Component { reference: format!("{}1", s.prefix), value: s.name.clone(), footprint: String::new(), symbol: s.id.clone(), description: String::new(), props: Default::default(), dnp: false, units: vec![] };
            if let Some(k) = kinds::recognise(&c, &s) {
                roles(k, &s).unwrap_or_else(|e| panic!("{}: {k:?}: {e}", s.name));
            }
        }
        let of = |n: &str, k: Kind| {
            let s = electura_library::builtin().into_iter().find(|s| s.name == n).unwrap();
            roles(k, &s).unwrap().iter().map(|g| g.join(" ")).collect::<Vec<_>>().join("; ")
        };
        assert_eq!(of("LM358", Kind::OpAmp), "3 2 8 4 1; 5 6 8 4 7");
        assert_eq!(of("LM311", Kind::Comparator), "2 3 8 1 7");
        assert_eq!(of("NE555", Kind::Timer), "1 2 3 4 5 6 7 8");
        assert_eq!(of("BAT54S", Kind::Schottky), "1 3; 3 2");
        assert_eq!(of("LED_RGBA", Kind::Led), "4 1; 4 2; 4 3");
        assert_eq!(of("SW_DPDT", Kind::Changeover), "2 1 3; 5 4 6");
        assert_eq!(of("Jumper_3", Kind::Changeover), "2 1 3");
        assert_eq!(of("R_Shunt", Kind::Shunt), "1 4 2 3");
        assert_eq!(of("LM317_TO-220", Kind::Regulator), "3 2 1");
    }

    #[test]
    fn names_of_nets() {
        for (n, v) in [("+5V", Some(5.0)), ("3V3", Some(3.3)), ("-12V", Some(-12.0)), ("+3.3VA", Some(3.3)), ("VCC", None), ("OUT", None), ("/Power/+12V", Some(12.0))] {
            assert_eq!(named_voltage(n), v, "{n}");
        }
        assert_eq!(clean("/Net-(R1-1)"), "Net_R1_1");
        assert_eq!(list(&["a", "b", "c"]), "a, b and c");
        assert_eq!(inner("x1: x1.x1.q1: it has no value"), "x1.x1.q1: it has no value".replace("x1.x1.", ""));
    }
}

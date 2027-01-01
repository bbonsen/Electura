//! From text to equations: circuits within circuits are put in, parameters get their values, and every
//! element becomes a device with its places in the matrix.

use crate::deck::{Card, Deck, Element, Shape, Subckt, What};
use crate::device::{self, Device, Params, States, Wave};
use crate::expr::{Expr, Input, Program, Scope};
use crate::matrix::Pattern;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

/// Circuits within circuits, one in the other.
const DEEP: usize = 20;
/// Elements of all of them together. Two models that each use the other ten times would fill any memory.
const MOST: usize = 50_000;
/// Names copied from one circuit to the next, for the same reason.
const WORK: usize = 5_000_000;

pub struct Part {
    /// As in the text, with the circuits it is in before it: `x1.r3`.
    pub name: String,
    /// Unknowns it is on, for messages.
    pub nodes: Vec<usize>,
    pub device: Box<dyn Device>,
}

pub struct Circuit {
    /// Names of the unknowns; number 0 is ground. First the nodes, then currents.
    pub unknowns: Vec<String>,
    /// How many of them are nodes, with ground.
    pub nodes: usize,
    pub parts: Vec<Part>,
    pub pattern: Pattern,
    pub states: States,
    /// Place of each node on the diagonal.
    pub diagonal: Vec<usize>,
    /// By name: nodes, and the currents of voltage sources and inductors.
    pub node: HashMap<String, usize>,
    pub current: HashMap<String, usize>,
    /// What was not taken into account, for the user.
    pub notes: BTreeSet<String>,
}

/// A circuit while it is put in: what names mean there.
struct Frame<'a> {
    deck: &'a Deck,
    scope: Scope,
    /// `x1.`, or nothing for the outermost one.
    prefix: String,
    /// What the nodes of its `.subckt` line are outside.
    pins: HashMap<&'a str, String>,
    outer: Option<Rc<Frame<'a>>>,
}

impl<'a> Frame<'a> {
    fn node(&self, name: &str) -> String {
        match self.pins.get(name) {
            Some(outside) => outside.clone(),
            None if crate::deck::is_ground(name) => "0".into(),
            None if name.starts_with("$g_") => name.to_string(),
            None => format!("{}{name}", self.prefix),
        }
    }

    fn model(self: &Rc<Self>, name: &str) -> Option<(&'a Card, Rc<Frame<'a>>)> {
        match self.deck.models.get(name) {
            Some(c) => Some((c, self.clone())),
            None => self.outer.as_ref()?.model(name),
        }
    }

    fn subckt(self: &Rc<Self>, name: &str) -> Option<(&'a Subckt, Rc<Frame<'a>>)> {
        match self.deck.subckts.get(name) {
            Some(s) => Some((s, self.clone())),
            None => self.outer.as_ref()?.subckt(name),
        }
    }

    fn number(&self, e: &Expr) -> Result<f64, String> {
        let v = e.bind(&self.scope)?.number().ok_or("a value depends on voltages or time where a number has to be")?;
        if v.is_finite() { Ok(v) } else { Err("a value is no number".into()) }
    }

    fn maybe(&self, e: &Option<Expr>) -> Result<Option<f64>, String> {
        e.as_ref().map(|e| self.number(e)).transpose()
    }
}

/// An element in its place.
struct Flat<'a> {
    name: String,
    nodes: Vec<String>,
    what: &'a What,
    frame: Rc<Frame<'a>>,
}

/// Parameters may use each other in any order.
fn settle(scope: &mut Scope, params: &[(String, Expr)]) -> Result<(), String> {
    let mut left: Vec<&(String, Expr)> = params.iter().collect();
    while !left.is_empty() {
        let before = left.len();
        let mut why = String::new();
        left.retain(|(name, e)| match e.bind(scope).map(|e| e.number()) {
            Ok(Some(v)) => {
                scope.values.insert(name.clone(), v);
                false
            }
            Ok(None) => {
                why = format!("the parameter {name} is not a number");
                true
            }
            Err(e) => {
                why = format!("parameter {name}: {e}");
                true
            }
        });
        if left.len() == before {
            return Err(why);
        }
    }
    Ok(())
}

struct Opener<'a> {
    flat: Vec<Flat<'a>>,
    work: usize,
}

impl<'a> Opener<'a> {
    fn open(&mut self, frame: Rc<Frame<'a>>, deep: usize) -> Result<(), String> {
        for e in &frame.deck.elements {
            let Element { name, nodes, what } = e;
            let name = format!("{}{}", frame.prefix, name.to_lowercase());
            let nodes: Vec<String> = nodes.iter().map(|n| frame.node(n)).collect();
            let What::Call { name: of, params } = what else {
                self.flat.push(Flat { name, nodes, what, frame: frame.clone() });
                if self.flat.len() > MOST {
                    return Err(format!("the circuit has more than {MOST} elements"));
                }
                continue;
            };
            let (s, home) = frame.subckt(of).ok_or_else(|| format!("{name}: nothing says what the circuit '{of}' is"))?;
            if deep >= DEEP {
                return Err(format!("{name}: circuits are within each other too deeply"));
            }
            if s.pins.len() != nodes.len() {
                return Err(format!("{name}: {} has {} pins and {} nets are given", s.name, s.pins.len(), nodes.len()));
            }
            let given = params.iter().map(|(n, e)| Ok((n.clone(), Expr::Num(frame.number(e).map_err(|e| format!("{name}: {e}"))?)))).collect::<Result<Vec<_>, String>>()?;
            if given.iter().any(|p| p.0 == "m") && !s.params.iter().any(|p| p.0 == "m") {
                return Err(format!("{name}: M= for a whole circuit cannot be calculated"));
            }
            self.work += 1 + home.scope.values.len() + home.scope.funcs.len() + s.body.funcs.len();
            if self.work > WORK {
                return Err("the circuit is too large".into());
            }
            let mut scope = home.scope.clone();
            scope.funcs.extend(s.body.funcs.iter().map(|(k, v)| (k.clone(), v.clone())));
            // What the call gives goes before what the circuit itself says.
            let mut all: BTreeMap<&String, &Expr> = s.params.iter().chain(&s.body.params).map(|(k, v)| (k, v)).collect();
            all.extend(given.iter().map(|(k, v)| (k, v)));
            for k in all.keys() {
                scope.values.remove(*k);
            }
            let all: Vec<(String, Expr)> = all.into_iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            settle(&mut scope, &all).map_err(|e| format!("{name}: {e}"))?;
            let pins = s.pins.iter().map(String::as_str).zip(nodes).collect();
            self.open(Rc::new(Frame { deck: &s.body, scope, prefix: format!("{name}."), pins, outer: Some(home) }), deep + 1)?;
        }
        Ok(())
    }
}

/// The parameters of a model as numbers, with those of the model it is like.
fn card(name: &str, frame: &Rc<Frame>) -> Result<(String, Params), String> {
    let mut values = BTreeMap::new();
    let mut at = Some((name.to_string(), frame.clone()));
    let mut kind = String::new();
    let mut shown = None;
    for _ in 0..DEEP {
        let Some((name, frame)) = at.take() else { break };
        let (c, home) = frame.model(&name).ok_or_else(|| format!("nothing says what the model '{name}' is"))?;
        for (k, e) in &c.params {
            if !values.contains_key(k) {
                // In a model a parameter of the same name as a parameter of the file means the latter.
                values.insert(k.clone(), home.number(e).map_err(|e| format!("model {}: {k}: {e}", c.name))?);
            }
        }
        shown.get_or_insert_with(|| c.name.clone());
        if kind.is_empty() {
            kind = c.kind.clone();
        }
        at = c.like.as_ref().map(|l| (l.clone(), home));
    }
    if at.is_some() {
        return Err(format!("model {name}: it is a variation of itself"));
    }
    Ok((kind, Params::new(&shown.unwrap_or_default(), values)))
}

impl Circuit {
    /// `celsius`: how warm everything is.
    pub fn new(deck: &Deck, celsius: f64) -> Result<Circuit, String> {
        let mut scope = Scope { funcs: deck.funcs.clone(), ..Default::default() };
        scope.values.extend([("temp".to_string(), celsius), ("temper".to_string(), celsius), ("vt".to_string(), (celsius + device::ZERO) * device::KQ), ("gmin".to_string(), device::GMIN)]);
        settle(&mut scope, &deck.params)?;
        let mut o = Opener { flat: Vec::new(), work: 0 };
        o.open(Rc::new(Frame { deck, scope, prefix: String::new(), pins: HashMap::new(), outer: None }), 0)?;
        Builder::new(celsius).build(&o.flat)
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.parts.iter().position(|p| p.name == name)
    }

    /// An unknown in words.
    pub fn word(&self, unknown: usize) -> String {
        if unknown < self.nodes { format!("the voltage at {}", self.unknowns[unknown]) } else { format!("the current through {}", self.unknowns[unknown]) }
    }
}

struct Builder {
    c: Circuit,
    celsius: f64,
    names: HashSet<String>,
}

impl Builder {
    fn new(celsius: f64) -> Builder {
        let c = Circuit { unknowns: vec!["0".into()], nodes: 1, parts: vec![], pattern: Pattern::new(), states: States::default(), diagonal: vec![0], node: HashMap::from([("0".into(), 0)]), current: HashMap::new(), notes: BTreeSet::new() };
        Builder { c, celsius, names: HashSet::new() }
    }

    fn node(&mut self, name: &str) -> usize {
        if let Some(i) = self.c.node.get(name) {
            return *i;
        }
        self.c.unknowns.push(name.to_string());
        self.c.node.insert(name.to_string(), self.c.unknowns.len() - 1);
        self.c.unknowns.len() - 1
    }

    fn build(mut self, flat: &[Flat]) -> Result<Circuit, String> {
        for f in flat {
            if !self.names.insert(f.name.clone()) {
                return Err(format!("two elements are called {}", f.name));
            }
            for n in &f.nodes {
                self.node(n);
            }
        }
        // Nodes inside of devices come before the currents, so count them first.
        let inner = self.inner(flat)?;
        self.c.nodes = self.c.unknowns.len();
        for i in 1..self.c.nodes {
            let p = self.c.pattern.place(i, i);
            self.c.diagonal.push(p);
        }
        for f in flat {
            let has = matches!(f.what, What::Source { current: false, .. } | What::Formula { current: false, .. } | What::Inductor { .. });
            if has {
                self.c.unknowns.push(f.name.clone());
                self.c.current.insert(f.name.clone(), self.c.unknowns.len() - 1);
            }
        }
        let coupled = self.coupled(flat)?;
        for (f, inner) in flat.iter().zip(inner) {
            self.add(f, inner, &coupled).map_err(|e| format!("{}: {e}", f.name))?;
        }
        Ok(self.c)
    }

    fn inner(&mut self, flat: &[Flat]) -> Result<Vec<Option<Ready>>, String> {
        flat.iter().map(|f| {
            let What::Device { letter, model, area, params, .. } = f.what else { return Ok(None) };
            self.ready(f, *letter, model, area, params).map(Some).map_err(|e| format!("{}: {e}", f.name))
        }).collect()
    }

    /// Inductance that each inductor shares with others: the other, and how much.
    fn coupled(&self, flat: &[Flat]) -> Result<HashMap<String, Vec<(usize, f64)>>, String> {
        let mut out: HashMap<String, Vec<(usize, f64)>> = HashMap::new();
        let value: HashMap<&str, &Flat> = flat.iter().filter(|f| matches!(f.what, What::Inductor { .. })).map(|f| (f.name.as_str(), f)).collect();
        for f in flat {
            let What::Coupling { of, k } = f.what else { continue };
            let here = |e: String| format!("{}: {e}", f.name);
            let k = f.frame.number(k).map_err(here)?;
            if !(-1.0..=1.0).contains(&k) {
                return Err(here("its coupling is not between 0 and 1".into()));
            }
            let mut list = Vec::new();
            for l in of {
                let name = format!("{}{l}", f.frame.prefix);
                let of = value.get(name.as_str()).ok_or_else(|| here(format!("there is no inductor {l}")))?;
                let What::Inductor { value, .. } = of.what else { continue };
                list.push((name, of.frame.number(value).map_err(here)?));
            }
            for (i, a) in list.iter().enumerate() {
                for (j, b) in list.iter().enumerate() {
                    if i != j {
                        out.entry(a.0.clone()).or_default().push((self.c.current[&b.0], k * (a.1 * b.1).max(0.0).sqrt()));
                    }
                }
            }
        }
        Ok(out)
    }

    fn push(&mut self, f: &Flat, nodes: Vec<usize>, device: Box<dyn Device>) {
        self.c.parts.push(Part { name: f.name.clone(), nodes, device });
    }

    fn add(&mut self, f: &Flat, ready: Option<Ready>, coupled: &HashMap<String, Vec<(usize, f64)>>) -> Result<(), String> {
        let at: Vec<usize> = f.nodes.iter().map(|n| self.c.node[n]).collect();
        let warm = |tc: &[Option<f64>; 2], celsius: f64| {
            let d = celsius - device::USUAL;
            1.0 + tc[0].unwrap_or(0.0) * d + tc[1].unwrap_or(0.0) * d * d
        };
        let fr = &f.frame;
        match f.what {
            What::Resistor { value, model, tc } => {
                let mut scale = warm(&[fr.maybe(&tc[0])?, fr.maybe(&tc[1])?], self.celsius);
                if let Some(m) = model {
                    let (kind, p) = card(m, fr)?;
                    if !["r", "res"].contains(&kind.as_str()) {
                        return Err(format!("{m} is not the model of a resistor"));
                    }
                    scale *= p.get("r", 1.0) * warm(&[p.opt("tc1"), p.opt("tc2")], self.celsius);
                }
                let value = value.as_ref().ok_or("it has no value")?.bind(&fr.scope)?;
                let device: Box<dyn Device> = match value.number() {
                    Some(v) => Box::new(device::Resistor::new(&mut self.c.pattern, at[0], at[1], v, scale)),
                    None => {
                        // Its value changes with a voltage: the current follows from both.
                        let volts = Expr::Volts(f.nodes[0].clone(), Some(f.nodes[1].clone()));
                        let value = self.placed(&value, fr);
                        let formula = Expr::Call(crate::expr::Func::Div, vec![volts, value]);
                        self.formula(&formula, &at, None)?
                    }
                };
                self.push(f, at, device);
            }
            What::Capacitor { value, model, start } => {
                let mut scale = 1.0;
                if let Some(m) = model {
                    let (kind, p) = card(m, fr)?;
                    if !["c", "cap"].contains(&kind.as_str()) {
                        return Err(format!("{m} is not the model of a capacitor"));
                    }
                    scale = p.get("c", 1.0) * warm(&[p.opt("tc1"), p.opt("tc2")], self.celsius);
                    self.note(&p);
                }
                let v = fr.number(value.as_ref().ok_or("it has no value")?)? * scale;
                let d = device::Capacitor::new(&mut self.c.pattern, &mut self.c.states, at[0], at[1], v, fr.maybe(start)?);
                self.push(f, at, Box::new(d));
            }
            What::Inductor { value, start } => {
                let v = fr.number(value)?;
                if v == 0.0 {
                    return Err("its inductance is 0".into());
                }
                let none = vec![];
                let others = coupled.get(&f.name).unwrap_or(&none);
                let d = device::Inductor::new(&mut self.c.pattern, &mut self.c.states, [at[0], at[1], self.c.current[&f.name]], v, fr.maybe(start)?, others);
                self.push(f, at, Box::new(d));
            }
            What::Coupling { .. } => {}
            What::Source { current, dc, ac, wave } => {
                let w = match wave {
                    None => Wave::Steady,
                    Some((shape, v)) => wave_of(*shape, &v.iter().map(|e| fr.number(e)).collect::<Result<Vec<_>, _>>()?)?,
                };
                let dc = fr.maybe(dc)?.unwrap_or(0.0);
                let ac = ac.as_ref().map(|(a, p)| Ok::<_, String>((fr.number(a)?, fr.number(p)?))).transpose()?;
                let d = match self.c.current.get(&f.name) {
                    Some(i) if !current => device::Source::volts(&mut self.c.pattern, at[0], at[1], *i, dc, w, ac),
                    _ => device::Source::amps(&mut self.c.pattern, at[0], at[1], dc, w, ac),
                };
                self.push(f, at, Box::new(d));
            }
            What::Formula { current, formula } => {
                let e = self.placed(&formula.bind(&fr.scope)?, fr);
                let branch = if *current { None } else { Some(self.c.current[&f.name]) };
                let d = self.formula(&e, &at, branch)?;
                self.push(f, at, d);
            }
            What::Device { .. } => {
                let ready = ready.ok_or("it was not prepared")?;
                self.device(f, at, ready)?;
            }
            What::Call { .. } => {}
        }
        Ok(())
    }

    /// A formula with the names of nodes and sources as they are in the whole circuit.
    #[allow(clippy::only_used_in_recursion)]
    fn placed(&self, e: &Expr, f: &Frame) -> Expr {
        match e {
            Expr::Volts(a, b) => Expr::Volts(f.node(&crate::deck::node_name(a)), b.as_ref().map(|b| f.node(&crate::deck::node_name(b)))),
            Expr::Amps(a) => Expr::Amps(format!("{}{a}", f.prefix)),
            Expr::Call(g, list) => Expr::Call(*g, list.iter().map(|e| self.placed(e, f)).collect()),
            other => other.clone(),
        }
    }

    fn formula(&mut self, e: &Expr, at: &[usize], branch: Option<usize>) -> Result<Box<dyn Device>, String> {
        let p = Program::new(e)?;
        let inputs = p.inputs.iter().map(|i| match i {
            Input::Node(n) => self.c.node.get(n).copied().ok_or_else(|| format!("its formula uses V({n}), and there is no such node")),
            Input::Source(s) => self.c.current.get(s).copied().ok_or_else(|| format!("its formula uses I({s}), which is not a voltage source or inductor")),
        }).collect::<Result<Vec<_>, _>>()?;
        Ok(Box::new(device::Formula::new(&mut self.c.pattern, at[0], at[1], branch, p, &inputs)))
    }

    /// What a model says that was not used.
    fn note(&mut self, p: &Params) {
        let unused = p.unused();
        if !unused.is_empty() {
            self.c.notes.insert(format!("Model {}: {} {} not taken into account.", p.name, unused.join(", ").to_uppercase(), if unused.len() == 1 { "is" } else { "are" }));
        }
    }

    /// The node behind a resistance, or the same one when there is none.
    fn behind(&mut self, links: &mut Vec<(usize, usize, f64)>, name: &str, node: usize, r: f64, what: &str) -> usize {
        if r <= 0.0 {
            return node;
        }
        let inside = self.node(&format!("{name}#{what}"));
        links.push((node, inside, r));
        inside
    }

    /// Work out the model of a transistor, and make the nodes behind its resistances.
    fn ready(&mut self, f: &Flat, letter: char, model: &str, area: &Option<Expr>, params: &[(String, Expr)]) -> Result<Ready, String> {
        let (kind, p) = card(model, &f.frame)?;
        let own: BTreeMap<String, f64> = params.iter().filter(|x| !["ic", "temp", "dtemp"].contains(&x.0.as_str())).map(|(k, e)| Ok((k.clone(), f.frame.number(e)?))).collect::<Result<_, String>>()?;
        let own = Params::new(&f.name, own);
        let many = own.get("m", 1.0) * f.frame.maybe(area)?.unwrap_or_else(|| own.get("area", 1.0));
        if many.is_nan() || many <= 0.0 {
            return Err("its area is not above 0".into());
        }
        let fits = match letter {
            'd' => kind == "d",
            'q' => ["npn", "pnp", "lpnp"].contains(&kind.as_str()),
            'm' => ["nmos", "pmos", "vdmos", "vdmosn", "vdmosp"].contains(&kind.as_str()),
            'j' => ["njf", "pjf"].contains(&kind.as_str()),
            's' => ["sw", "vswitch"].contains(&kind.as_str()),
            'w' => ["csw", "iswitch", "sw"].contains(&kind.as_str()),
            _ => return Err(format!("its model {} is of a kind Electura cannot calculate", p.name)),
        };
        if !fits {
            return Err(format!("its model {} is {}, which does not fit this element", p.name, if kind.is_empty() { "of no kind" } else { &kind }));
        }
        let c = self.celsius;
        let at: Vec<usize> = f.nodes.iter().map(|n| self.c.node[n]).collect();
        // A resistance needs a node between it and the rest.
        let mut links = Vec::new();
        let mut behind = |b: &mut Builder, node: usize, r: f64, what: &str| b.behind(&mut links, &f.name, node, r, what);
        let model = match letter {
            'd' => {
                let m = device::DiodeModel::new(&p, c)?;
                let a = behind(self, at[0], m.rs / many, "anode");
                Kind::Diode(m, [a, at[1]])
            }
            'q' => {
                let m = device::BjtModel::new(&p, &kind, c)?;
                let collector = behind(self, at[0], m.rc / many, "collector");
                let base = if m.has_base_resistance() { self.node(&format!("{}#base", f.name)) } else { at[1] };
                let emitter = behind(self, at[2], m.re / many, "emitter");
                Kind::Bjt(m, [collector, base, emitter, at[1], at.get(3).copied().unwrap_or(0)])
            }
            'j' => {
                let m = device::JfetModel::new(&p, &kind, c)?;
                let (d, s) = (behind(self, at[0], m.rd / many, "drain"), behind(self, at[2], m.rs / many, "source"));
                Kind::Jfet(m, [d, at[1], s])
            }
            'm' if kind.starts_with("vdmos") => {
                let m = device::VdmosModel::new(&p, c)?;
                let body = device::DiodeModel::new(&device::VdmosModel::body(&p), c)?;
                let (d, g, s) = (behind(self, at[0], m.rd / many, "drain"), behind(self, at[1], m.rg / many, "gate"), behind(self, at[2], m.rs / many, "source"));
                // The diode between source and drain, with a resistance of its own.
                let inside = behind(self, at[0], m.rb / many, "body");
                if m.rds > 0.0 {
                    links.push((at[0], at[2], m.rds / many));
                }
                Kind::Vdmos(m, [d, g, s], body, [at[2], inside])
            }
            'm' => {
                if at.len() < 4 {
                    return Err("it needs four pins: drain, gate, source and bulk".into());
                }
                let m = device::MosModel::new(&p, &own, &kind, c)?;
                let (d, g, s) = (behind(self, at[0], m.rd / many, "drain"), behind(self, at[1], m.rg / many, "gate"), behind(self, at[2], m.rs / many, "source"));
                if m.rds > 0.0 {
                    links.push((at[0], at[2], m.rds / many));
                }
                Kind::Mos(m, [d, g, s, at[3]])
            }
            _ => Kind::Switch(kind.clone(), at.clone()),
        };
        if !matches!(model, Kind::Switch(..)) {
            self.note(&p);
        }
        Ok(Ready { model, links, many, params: p })
    }

    fn device(&mut self, f: &Flat, at: Vec<usize>, r: Ready) -> Result<(), String> {
        let c = &mut self.c;
        let (p, s) = (&mut c.pattern, &mut c.states);
        let mut made: Vec<Box<dyn Device>> = Vec::new();
        for (a, b, r) in &r.links {
            made.push(Box::new(device::Resistor::new(p, *a, *b, *r, 1.0)));
        }
        // Several side by side are one with so much more of everything.
        let times = r.many;
        match r.model {
            Kind::Diode(m, n) => made.push(Box::new(device::Diode::new(m, times, p, s, n[0], n[1]))),
            Kind::Bjt(m, n) => made.push(Box::new(device::Bjt::new(m, times, p, s, n))),
            Kind::Jfet(m, n) => made.push(Box::new(device::Jfet::new(m, times, p, s, n))),
            Kind::Mos(m, n) => made.push(Box::new(device::Mos::new(m.times(times), p, s, n))),
            Kind::Vdmos(m, n, body, d) => {
                // Anode at the source in an N channel, at the drain in a P channel.
                let (a, k) = if m.sign() > 0.0 { (d[0], d[1]) } else { (d[1], d[0]) };
                made.push(Box::new(device::Diode::new(body, times, p, s, a, k)));
                made.push(Box::new(device::Vdmos::new(m.times(times), p, s, n)));
            }
            Kind::Switch(kind, mut n) => {
                if let What::Device { by: Some(by), .. } = f.what {
                    let i = c.current.get(&format!("{}{by}", f.frame.prefix)).ok_or_else(|| format!("{by} is not a voltage source"))?;
                    n.extend([*i, 0]);
                }
                let n: [usize; 4] = n.try_into().map_err(|_| "it needs two pins and two that control it".to_string())?;
                made.push(Box::new(device::Switch::new(&r.params, &kind, p, n)?));
                self.note(&r.params);
            }
        }
        for d in made {
            self.push(f, at.clone(), d);
        }
        Ok(())
    }
}

/// A transistor whose model has been worked out.
struct Ready {
    model: Kind,
    links: Vec<(usize, usize, f64)>,
    many: f64,
    params: Params,
}

enum Kind {
    Diode(device::DiodeModel, [usize; 2]),
    Bjt(device::BjtModel, [usize; 5]),
    Jfet(device::JfetModel, [usize; 3]),
    Mos(device::MosModel, [usize; 4]),
    Vdmos(device::VdmosModel, [usize; 3], device::DiodeModel, [usize; 2]),
    Switch(String, Vec<usize>),
}

fn wave_of(shape: Shape, v: &[f64]) -> Result<Wave, String> {
    let at = |i: usize| v.get(i).copied().unwrap_or(0.0);
    // Left out or 0: as soon as can be.
    let or = |i: usize, or: f64| v.get(i).copied().filter(|x| *x > 0.0).unwrap_or(or);
    if v.len() < 2 {
        return Err("its signal needs at least two values".into());
    }
    Ok(match shape {
        Shape::Pulse => {
            let (rise, fall) = (or(3, 1e-9), or(4, 1e-9));
            let width = or(5, 1e30);
            Wave::Pulse([at(0), at(1), at(2), rise, fall, width, or(6, 1e30).max(rise + fall + if width > 1e29 { 0.0 } else { width }), at(7)])
        }
        Shape::Sine => Wave::Sine([at(0), at(1), at(2), at(3), at(4), at(5)]),
        Shape::Exp => {
            let up = at(2);
            Wave::Exp([at(0), at(1), up, or(3, 1e-9), v.get(4).copied().unwrap_or(1e30), or(5, 1e-9)])
        }
        Shape::Points => {
            if v.len() % 2 == 1 {
                return Err("its points have a time without a value".into());
            }
            let p: Vec<[f64; 2]> = v.chunks(2).map(|c| [c[0], c[1]]).collect();
            if p.windows(2).any(|w| w[1][0] < w[0][0]) {
                return Err("its points go back in time".into());
            }
            Wave::Points(p)
        }
    })
}

//! What a circuit is made of, as the solver sees it.
//!
//! Every device puts its currents, and how they change with each voltage, into the equations. It does
//! so for a guess of all voltages; the solver improves the guess until nothing moves any more.

mod bjt;
mod diode;
mod fet;
mod linear;
mod switch;

pub use bjt::{Bjt, Model as BjtModel};
pub use diode::{Diode, Model as DiodeModel};
pub use fet::{Jfet, JfetModel, Mos, MosModel, Vdmos, VdmosModel};
pub use linear::{Capacitor, Formula, Inductor, Resistor, Source, Wave};
pub use switch::Switch;

use crate::dual::D;
use crate::matrix::{Pattern, System};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// Boltzmann's constant over the charge of an electron.
pub const KQ: f64 = 1.380649e-23 / 1.602176634e-19;
/// 0 °C.
pub const ZERO: f64 = 273.15;
/// Models are made for 27 °C unless they say otherwise.
pub const USUAL: f64 = 27.0;
/// Conductance across every junction, so that nothing is ever quite open.
pub const GMIN: f64 = 1e-12;

pub trait Device: Send {
    fn load(&mut self, cx: &mut Load);

    /// The next moment after `time` at which its signal has a corner.
    fn corner(&self, _time: f64) -> Option<f64> {
        None
    }

    /// Where between two solutions it switches: from 0 to 1.
    fn crossing(&self, _before: &[f64], _after: &[f64]) -> Option<f64> {
        None
    }

    /// Take over the state that belongs to this solution. True when something switched.
    fn settle(&mut self, _x: &[f64]) -> bool {
        false
    }

    /// What its charges were before the time began, when that was given.
    fn begin(&self, _states: &mut [f64]) {}

    /// Set the value of a source or resistor, for a sweep.
    fn set(&mut self, _value: f64) -> bool {
        false
    }

    /// Size and phase (degrees) of the signal it gives for a frequency response, and its row.
    fn signal(&self) -> Option<(usize, usize, f64, f64)> {
        None
    }
}

/// How the charges are treated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// Everything has settled: no current flows into a capacitor.
    Settled,
    /// A step of `h` seconds, of first order (backward Euler) or second (trapezoid).
    Step { h: f64, second: bool },
}

/// The equations while they are being filled.
pub struct Load<'a> {
    pub x: &'a [f64],
    pub system: &'a mut System<f64>,
    pub mode: Mode,
    pub time: f64,
    /// States of this guess and of the last solution.
    pub now: &'a mut [f64],
    pub last: &'a [f64],
    /// Extra conductance across junctions while a first solution is looked for.
    pub gmin: f64,
    /// Part of their value that the sources have.
    pub part: f64,
    /// The very first guess, in which all voltages are 0.
    pub first: bool,
    /// A device held a voltage back, so this is not the solution yet.
    pub held: bool,
    /// How charges change with voltages, when that is asked for.
    pub charges: Option<&'a mut [f64]>,
}

/// The places of a device in the equations.
#[derive(Clone, Debug)]
pub struct Block {
    rows: Vec<usize>,
    columns: Vec<usize>,
    places: Vec<usize>,
}

impl Block {
    pub fn new(p: &mut Pattern, unknowns: &[usize]) -> Block {
        Block::of(p, unknowns, unknowns)
    }

    pub fn of(p: &mut Pattern, rows: &[usize], columns: &[usize]) -> Block {
        let places = rows.iter().flat_map(|r| columns.iter().map(|c| (*r, *c))).map(|(r, c)| p.place(r, c)).collect();
        Block { rows: rows.to_vec(), columns: columns.to_vec(), places }
    }

    fn place(&self, row: usize, column: usize) -> usize {
        self.places[row * self.columns.len() + column]
    }
}

impl Load<'_> {
    /// The voltage between two unknowns of a block.
    pub fn volts(&self, b: &Block, plus: usize, minus: usize) -> f64 {
        self.x[b.columns[plus]] - self.x[b.columns[minus]]
    }

    /// A current from one row to another that follows from voltages `v`, each between two columns.
    pub fn flow<const N: usize>(&mut self, b: &Block, from: usize, to: usize, i: D<N>, of: [(usize, usize); N], v: [f64; N]) {
        let mut rest = i.v;
        for ((g, (plus, minus)), v) in i.d.iter().zip(of).zip(v) {
            rest -= g * v;
            self.add(b, from, to, plus, minus, *g);
        }
        self.system.right[b.rows[from]] -= rest;
        self.system.right[b.rows[to]] += rest;
    }

    /// A conductance between rows, driven by the voltage between columns.
    pub fn add(&mut self, b: &Block, from: usize, to: usize, plus: usize, minus: usize, g: f64) {
        let values = &mut self.system.values;
        values[b.place(from, plus)] += g;
        values[b.place(from, minus)] -= g;
        values[b.place(to, plus)] -= g;
        values[b.place(to, minus)] += g;
    }

    /// One entry, and a number on the right side.
    pub fn entry(&mut self, b: &Block, row: usize, column: usize, v: f64) {
        self.system.values[b.place(row, column)] += v;
    }

    pub fn right(&mut self, b: &Block, row: usize, v: f64) {
        self.system.right[b.rows[row]] += v;
    }

    /// A charge between two rows: the current is how fast it changes. It takes two states.
    #[allow(clippy::too_many_arguments)]
    pub fn store<const N: usize>(&mut self, b: &Block, from: usize, to: usize, state: usize, q: D<N>, of: [(usize, usize); N], v: [f64; N]) {
        if let Some((i, slope)) = self.charge(b, from, to, state, q, of) {
            self.flow(b, from, to, D { v: i, d: q.d.map(|d| d * slope) }, of, v);
        }
    }

    /// The same without the equations: the current, and how it changes with the charge.
    fn charge<const N: usize>(&mut self, b: &Block, from: usize, to: usize, state: usize, q: D<N>, of: [(usize, usize); N]) -> Option<(f64, f64)> {
        self.now[state] = q.v;
        if let Some(c) = self.charges.as_deref_mut() {
            for (q, (plus, minus)) in q.d.iter().zip(of) {
                c[b.place(from, plus)] += q;
                c[b.place(from, minus)] -= q;
                c[b.place(to, plus)] -= q;
                c[b.place(to, minus)] += q;
            }
        }
        let Mode::Step { h, second } = self.mode else {
            self.now[state + 1] = 0.0;
            return None;
        };
        let change = q.v - self.last[state];
        let (i, slope) = if second { (2.0 * change / h - self.last[state + 1], 2.0 / h) } else { (change / h, 1.0 / h) };
        self.now[state + 1] = i;
        Some((i, slope))
    }
}

/// States of a circuit: two for each charge, and what devices remember between guesses.
#[derive(Debug, Default)]
pub struct States {
    pub count: usize,
    /// The charges among them, which set the length of the steps.
    pub charges: Vec<usize>,
}

impl States {
    pub fn charge(&mut self) -> usize {
        self.charges.push(self.count);
        self.count += 2;
        self.count - 2
    }

    pub fn other(&mut self) -> usize {
        self.count += 1;
        self.count - 1
    }
}

/// The parameters of a model, with a memory of which were used.
pub struct Params {
    pub name: String,
    values: BTreeMap<String, f64>,
    used: RefCell<BTreeSet<String>>,
}

/// Parameters that say nothing about what is calculated: noise, limits, where it came from.
const NO_MATTER: &[&str] = &["kf", "af", "mfg", "type", "vpk", "iave", "irms", "vceo", "icrating", "vds", "ron", "qg", "level", "tnom", "t_measured", "tref", "gdsnoi", "ef", "fv_max", "id_max", "te_max", "rth0", "version", "vbd", "nlev", "nk", "iss", "ffe", "pvdsmax", "pidmax", "idmax", "vdsmax", "subs", "gmin", "pd_max", "bv_max", "ic_max", "ibrated", "vcevbe", "vbr", "vdd", "vcbo", "vebo", "thermal"];

impl Params {
    pub fn new(name: &str, values: BTreeMap<String, f64>) -> Params {
        Params { name: name.to_string(), values, used: RefCell::default() }
    }

    pub fn opt(&self, name: &str) -> Option<f64> {
        self.used.borrow_mut().insert(name.to_string());
        self.values.get(name).copied()
    }

    pub fn get(&self, name: &str, or: f64) -> f64 {
        self.opt(name).unwrap_or(or)
    }

    /// The first of several names that is there.
    pub fn any(&self, names: &[&str], or: f64) -> f64 {
        names.iter().filter_map(|n| self.opt(n)).next_back().unwrap_or(or)
    }

    /// Another model with some of these parameters, under the names they have there.
    pub fn with(&self, names: &[(&str, &str)]) -> Params {
        Params::new(&self.name, names.iter().filter_map(|(here, there)| Some((there.to_string(), self.opt(here)?))).collect())
    }

    /// A number above zero, or nothing: 0 often stands for "without end".
    pub fn above(&self, name: &str) -> Option<f64> {
        self.opt(name).filter(|v| *v > 0.0 && v.is_finite())
    }

    /// Those nothing asked for, without those that do not matter.
    pub fn unused(&self) -> Vec<&str> {
        let used = self.used.borrow();
        self.values.iter().filter(|(k, v)| !used.contains(*k) && !NO_MATTER.contains(&k.as_str()) && **v != 0.0).map(|(k, _)| k.as_str()).collect()
    }
}

// ---------------------------------------------------------------------------------------------
// Junctions

/// A change of the voltage across a junction that its current can follow. True when it was held back.
pub fn hold_junction(new: f64, old: f64, vt: f64, critical: f64) -> (f64, bool) {
    if new > critical && (new - old).abs() > vt + vt {
        let v = if old > 0.0 {
            let arg = 1.0 + (new - old) / vt;
            if arg > 0.0 { old + vt * arg.ln() } else { critical }
        } else {
            vt * (new / vt).ln()
        };
        (v, true)
    } else if new < 0.0 {
        let least = if old > 0.0 { -old - 1.0 } else { 2.0 * old - 1.0 };
        if new < least { (least, true) } else { (new, false) }
    } else {
        (new, false)
    }
}

/// The same for the gate of a transistor.
pub fn hold_gate(new: f64, old: f64, threshold: f64) -> f64 {
    let high = (2.0 * (old - threshold)).abs() + 2.0;
    let low = high / 2.0 + 2.0;
    let far = threshold + 3.5;
    let change = new - old;
    if old >= threshold {
        if old >= far {
            if change <= 0.0 {
                if new >= far { if -change > low { old - low } else { new } } else { new.max(threshold + 2.0) }
            } else if change >= high { old + high } else { new }
        } else if change <= 0.0 { new.max(threshold - 0.5) } else { new.min(threshold + 4.0) }
    } else if change <= 0.0 {
        if -change > high { old - high } else { new }
    } else if new <= threshold + 0.5 {
        if change > low { old + low } else { new }
    } else {
        threshold + 0.5
    }
}

/// And for the voltage from drain to source.
pub fn hold_drain(new: f64, old: f64) -> f64 {
    if old >= 3.5 {
        if new > old { new.min(3.0 * old + 2.0) } else if new < 3.5 { new.max(2.0) } else { new }
    } else if new > old { new.min(4.0) } else { new.max(-0.5) }
}

/// The voltage above which the current through a junction takes off.
pub fn critical(vt: f64, is: f64) -> f64 {
    vt * (vt / (std::f64::consts::SQRT_2 * is.max(1e-300))).ln()
}

/// Current through a junction with the saturation current `is`.
pub fn junction<const N: usize>(v: D<N>, is: f64, vt: f64) -> D<N> {
    if is == 0.0 {
        return crate::dual::num(0.0);
    }
    if v.v >= -3.0 * vt {
        return ((v / vt).exp() - 1.0) * is;
    }
    // Far in reverse it goes to `-is` gently instead of with no slope at all.
    let arg = 3.0 * vt / std::f64::consts::E / v;
    (arg * arg * arg + 1.0) * -is
}

/// The charge where a junction keeps its two sides apart: capacitance `cj` at 0 V, falling in reverse.
#[derive(Clone, Copy, Debug, Default)]
pub struct Depletion {
    cj: f64,
    vj: f64,
    m: f64,
    /// Where the curve goes over into a straight line, and the numbers of that line.
    from: f64,
    f: [f64; 3],
}

impl Depletion {
    pub fn new(cj: f64, vj: f64, m: f64, fc: f64) -> Depletion {
        let (vj, m, fc) = (vj.max(0.01), m.clamp(0.0, 0.99), fc.clamp(0.0, 0.95));
        let open = 1.0 - fc;
        Depletion { cj, vj, m, from: fc * vj, f: [vj * (1.0 - open.powf(1.0 - m)) / (1.0 - m), open.powf(1.0 + m), 1.0 - fc * (1.0 + m)] }
    }

    pub fn times(mut self, n: f64) -> Depletion {
        self.cj *= n;
        self
    }

    pub fn charge<const N: usize>(&self, v: D<N>) -> D<N> {
        let Depletion { cj, vj, m, from, f } = *self;
        if cj == 0.0 {
            return crate::dual::num(0.0);
        }
        if v.v < from {
            return (1.0 - (1.0 - v / vj).pow(1.0 - m)) * (cj * vj / (1.0 - m));
        }
        ((v - from) * f[2] + (v * v - from * from) * (m / (2.0 * vj))) * (cj / f[1]) + cj * f[0]
    }
}

/// How the numbers of a model change with temperature.
#[derive(Clone, Copy, Debug)]
pub struct Heat {
    /// Kelvin, and those at which the model was made.
    pub t: f64,
    pub tnom: f64,
    pub vt: f64,
}

impl Heat {
    pub fn new(celsius: f64, p: &Params) -> Heat {
        let t = (celsius + ZERO).max(1.0);
        Heat { t, tnom: p.any(&["tnom", "t_measured", "tref"], USUAL) + ZERO, vt: t * KQ }
    }

    pub fn ratio(&self) -> f64 {
        self.t / self.tnom
    }

    /// What a saturation current is multiplied by, as a power of e.
    pub fn current(&self, eg: f64, xti: f64) -> f64 {
        (self.ratio() - 1.0) * eg / self.vt + xti * self.ratio().ln()
    }

    fn gap(t: f64) -> f64 {
        1.16 - 7.02e-4 * t * t / (t + 1108.0)
    }

    /// The voltage within a junction, and what its capacitance is multiplied by.
    pub fn junction(&self, vj: f64, m: f64) -> (f64, f64) {
        if self.t == self.tnom {
            return (vj, 1.0);
        }
        const ROOM: f64 = 300.15;
        let shift = |t: f64| {
            let vt = t * KQ;
            let arg = -Self::gap(t) / (2.0 * vt) + 1.1150877 / (2.0 * KQ * ROOM);
            -2.0 * vt * (1.5 * (t / ROOM).ln() + arg)
        };
        let at_room = (vj - shift(self.tnom)) / (self.tnom / ROOM);
        let now = self.t / ROOM * at_room + shift(self.t);
        let gap = |v: f64| (v - at_room) / at_room;
        let c = (1.0 + m * (4e-4 * (self.t - ROOM) - gap(now))) / (1.0 + m * (4e-4 * (self.tnom - ROOM) - gap(vj)));
        (now.max(0.01), c)
    }
}

//! Resistors, capacitors, inductors, sources and formulas.

use super::*;
use crate::expr::{Program, Scratch};

pub struct Resistor {
    b: Block,
    /// Ohms; its temperature factor is in `scale`.
    value: f64,
    scale: f64,
}

/// The smallest resistance that is calculated with, either sign.
const LEAST: f64 = 1e-6;

impl Resistor {
    pub fn new(p: &mut Pattern, a: usize, c: usize, value: f64, scale: f64) -> Resistor {
        Resistor { b: Block::new(p, &[a, c]), value, scale }
    }
}

impl Device for Resistor {
    fn load(&mut self, cx: &mut Load) {
        let r = self.value * self.scale;
        cx.add(&self.b, 0, 1, 0, 1, 1.0 / if r.abs() < LEAST { LEAST } else { r });
    }

    fn set(&mut self, value: f64) -> bool {
        self.value = value;
        true
    }
}

pub struct Capacitor {
    b: Block,
    value: f64,
    start: Option<f64>,
    state: usize,
}

impl Capacitor {
    pub fn new(p: &mut Pattern, s: &mut States, a: usize, c: usize, value: f64, start: Option<f64>) -> Capacitor {
        Capacitor { b: Block::new(p, &[a, c]), value, start, state: s.charge() }
    }
}

impl Device for Capacitor {
    fn load(&mut self, cx: &mut Load) {
        let v = cx.volts(&self.b, 0, 1);
        cx.store(&self.b, 0, 1, self.state, D { v: self.value * v, d: [self.value] }, [(0, 1)], [v]);
    }

    fn begin(&self, states: &mut [f64]) {
        states[self.state] = self.value * self.start.unwrap_or(0.0);
    }

    fn set(&mut self, value: f64) -> bool {
        self.value = value;
        true
    }
}

/// An inductor, with those on the same core. Unknowns: its two ends, its current, the currents of the
/// others.
pub struct Inductor {
    b: Block,
    value: f64,
    start: Option<f64>,
    state: usize,
    /// Coupled inductance, by column of `b`.
    others: Vec<f64>,
}

/// Resistance of an inductor: two of them side by side would otherwise have no single answer.
const WIRE: f64 = 1e-9;

impl Inductor {
    /// `ends` are its two ends and its current.
    pub fn new(p: &mut Pattern, s: &mut States, ends: [usize; 3], value: f64, start: Option<f64>, others: &[(usize, f64)]) -> Inductor {
        let [a, c, current] = ends;
        let mut at = ends.to_vec();
        at.extend(others.iter().map(|o| o.0));
        at.push(0);
        Inductor { b: Block::of(p, &[a, c, current, 0], &at), value, start, state: s.charge(), others: others.iter().map(|o| o.1).collect() }
    }
}

impl Device for Inductor {
    fn load(&mut self, cx: &mut Load) {
        let b = &self.b;
        cx.entry(b, 0, 2, 1.0);
        cx.entry(b, 1, 2, -1.0);
        cx.entry(b, 2, 0, -1.0);
        cx.entry(b, 2, 1, 1.0);
        cx.entry(b, 2, 2, WIRE);
        let ground = 3 + self.others.len();
        let mut flux = self.value * cx.x[b.columns[2]];
        for (k, m) in self.others.iter().enumerate() {
            flux += m * cx.x[b.columns[3 + k]];
        }
        let of = [(2, ground)];
        if let Some((v, slope)) = cx.charge(b, 2, 3, self.state, D { v: flux, d: [self.value] }, of) {
            let mut rest = v - self.value * slope * cx.x[b.columns[2]];
            cx.entry(b, 2, 2, self.value * slope);
            for (k, m) in self.others.iter().enumerate() {
                rest -= m * slope * cx.x[b.columns[3 + k]];
                cx.entry(b, 2, 3 + k, m * slope);
            }
            cx.right(b, 2, -rest);
        }
        if let Some(c) = cx.charges.as_deref_mut() {
            for (k, m) in self.others.iter().enumerate() {
                c[b.place(2, 3 + k)] += m;
            }
        }
    }

    fn begin(&self, states: &mut [f64]) {
        states[self.state] = self.value * self.start.unwrap_or(0.0);
    }

    fn set(&mut self, value: f64) -> bool {
        // The core stays as it is: what is shared goes with the root.
        let more = (value / self.value).max(0.0).sqrt();
        self.others.iter_mut().for_each(|m| *m *= more);
        self.value = value;
        true
    }
}

/// How a source goes over time.
#[derive(Clone, Debug, PartialEq)]
pub enum Wave {
    Steady,
    /// From, to, delay, rise, fall, width, period, and how often (0: without end).
    Pulse([f64; 8]),
    /// Offset, size, frequency, delay, damping, phase in degrees.
    Sine([f64; 6]),
    /// From, to, and for both ways when it begins and how fast.
    Exp([f64; 6]),
    Points(Vec<[f64; 2]>),
}

impl Wave {
    fn at(&self, t: f64, steady: f64) -> f64 {
        match self {
            Wave::Steady => steady,
            Wave::Pulse([from, to, delay, rise, fall, width, period, often]) => {
                let mut t = t - delay;
                if t <= 0.0 {
                    return *from;
                }
                if *often > 0.0 && t > period * often {
                    return *from;
                }
                if t > *period {
                    t -= period * (t / period).floor();
                }
                if t < *rise { from + (to - from) * t / rise } else if t <= rise + width { *to } else if t < rise + width + fall { to + (from - to) * (t - rise - width) / fall } else { *from }
            }
            Wave::Sine([offset, size, frequency, delay, damping, phase]) => {
                let t = (t - delay).max(0.0);
                offset + size * (std::f64::consts::TAU * frequency * t + phase.to_radians()).sin() * (-t * damping).exp()
            }
            Wave::Exp([from, to, up, rise, down, fall]) => {
                let part = |since: f64, tau: f64| if t > since { 1.0 - (-(t - since) / tau).exp() } else { 0.0 };
                from + (to - from) * part(*up, *rise) + (from - to) * part(*down, *fall)
            }
            Wave::Points(p) => {
                let i = p.partition_point(|x| x[0] <= t);
                match (i.checked_sub(1).map(|k| p[k]), p.get(i)) {
                    (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0]),
                    (Some(a), None) => a[1],
                    (None, Some(b)) => b[1],
                    (None, None) => 0.0,
                }
            }
        }
    }

    fn corner(&self, t: f64) -> Option<f64> {
        let after = |list: &[f64]| list.iter().copied().filter(|x| *x > t * (1.0 + 1e-12) + 1e-18).min_by(f64::total_cmp);
        match self {
            Wave::Steady => None,
            Wave::Pulse([_, _, delay, rise, fall, width, period, often]) => {
                let n = ((t - delay) / period).floor().max(0.0);
                let of = |n: f64| {
                    let s = delay + n * period;
                    [s, s + rise, s + rise + width, s + rise + width + fall]
                };
                if *often > 0.0 && n > *often {
                    return None;
                }
                after(&[of(n), of(n + 1.0)].concat())
            }
            Wave::Sine(p) => after(&[p[3]]),
            Wave::Exp(p) => after(&[p[2], p[4]]),
            Wave::Points(p) => p.get(p.partition_point(|x| x[0] <= t * (1.0 + 1e-12) + 1e-18)).map(|x| x[0]),
        }
    }
}

/// A source of voltage or current.
pub struct Source {
    /// For a voltage: the two ends and its current. For a current: the two ends.
    b: Block,
    /// Without a wave, and while everything settles.
    pub value: f64,
    pub wave: Wave,
    current: bool,
    ac: Option<(f64, f64)>,
}

impl Source {
    pub fn volts(p: &mut Pattern, plus: usize, minus: usize, current: usize, value: f64, wave: Wave, ac: Option<(f64, f64)>) -> Source {
        Source { b: Block::new(p, &[plus, minus, current]), value, wave, current: false, ac }
    }

    pub fn amps(p: &mut Pattern, plus: usize, minus: usize, value: f64, wave: Wave, ac: Option<(f64, f64)>) -> Source {
        Source { b: Block::new(p, &[plus, minus]), value, wave, current: true, ac }
    }
}

impl Device for Source {
    fn load(&mut self, cx: &mut Load) {
        let b = &self.b;
        let v = cx.part * self.wave.at(cx.time, self.value);
        if self.current {
            cx.right(b, 0, -v);
            cx.right(b, 1, v);
            return;
        }
        for (row, column, s) in [(0, 2, 1.0), (1, 2, -1.0), (2, 0, 1.0), (2, 1, -1.0)] {
            cx.entry(b, row, column, s);
        }
        cx.right(b, 2, v);
    }

    fn corner(&self, time: f64) -> Option<f64> {
        self.wave.corner(time)
    }

    fn set(&mut self, value: f64) -> bool {
        self.value = value;
        self.wave = Wave::Steady;
        true
    }

    fn signal(&self) -> Option<(usize, usize, f64, f64)> {
        let (size, phase) = self.ac?;
        // A current leaves the first row and comes into the second.
        Some(if self.current { (self.b.rows[1], self.b.rows[0], size, phase) } else { (self.b.rows[2], 0, size, phase) })
    }
}

/// A voltage or current given by a formula.
pub struct Formula {
    b: Block,
    program: Program,
    scratch: Scratch,
    inputs: Vec<f64>,
    current: bool,
}

impl Formula {
    /// `inputs`: the unknown each input of the program is. `branch`: the current, for a voltage.
    pub fn new(p: &mut Pattern, plus: usize, minus: usize, branch: Option<usize>, program: Program, inputs: &[usize]) -> Formula {
        let b = match branch {
            Some(i) => {
                let mut columns = vec![plus, minus, i];
                columns.extend(inputs);
                Block::of(p, &[plus, minus, i], &columns)
            }
            None => Block::of(p, &[plus, minus], inputs),
        };
        Formula { b, program, scratch: Scratch::default(), inputs: vec![0.0; inputs.len()], current: branch.is_none() }
    }
}

impl Device for Formula {
    fn load(&mut self, cx: &mut Load) {
        let b = &self.b;
        let skip = if self.current { 0 } else { 3 };
        for (v, c) in self.inputs.iter_mut().zip(&b.columns[skip..]) {
            *v = cx.x[*c];
        }
        let mut v = self.program.run(&self.inputs, cx.time, &mut self.scratch);
        // A formula may leave what can be calculated on the way to the solution.
        if !v.is_finite() {
            v = 0.0;
            cx.held = true;
        }
        let v = v.clamp(-1e30, 1e30);
        let mut rest = v;
        for (k, slope) in self.scratch.partials.iter().enumerate() {
            let g = if slope.is_finite() { slope.clamp(-1e15, 1e15) } else { 0.0 };
            rest -= g * self.inputs[k];
            if self.current {
                cx.entry(b, 0, k, g);
                cx.entry(b, 1, k, -g);
            } else {
                cx.entry(b, 2, skip + k, -g);
            }
        }
        if self.current {
            cx.right(b, 0, -rest);
            cx.right(b, 1, rest);
            return;
        }
        for (row, column, s) in [(0, 2, 1.0), (1, 2, -1.0), (2, 0, 1.0), (2, 1, -1.0)] {
            cx.entry(b, row, column, s);
        }
        cx.right(b, 2, rest);
    }
}

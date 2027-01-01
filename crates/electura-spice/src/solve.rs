//! Finding the voltages: settled, over time, and for small signals of any frequency.

use crate::circuit::Circuit;
use crate::device::{Load, Mode, GMIN};
use crate::matrix::{Complex, Stuck, System};
use std::collections::BTreeMap;

/// How close two guesses in a row are at the end: part of the value, and for voltages and currents near 0.
const CLOSE: f64 = 1e-4;
const VOLTS: f64 = 1e-6;
const AMPS: f64 = 1e-12;
/// The smallest charge whose change matters.
const CHARGE: f64 = 1e-14;
/// Each step of the time may be this many times as wrong as a guess: what is estimated is the worst case.
const TRUST: f64 = 7.0;
/// From every node to ground, so that one that hangs in the air has a voltage.
const AIR: f64 = 1e-12;

/// Why there is no solution.
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// Nothing says what this unknown is, or two things do.
    Stuck(usize),
    /// The guesses did not come to rest; this unknown moved most.
    Restless(usize),
}

pub struct Solver {
    pub c: Circuit,
    system: System<f64>,
    /// The last solution, and the one being looked for.
    pub x: Vec<f64>,
    guess: Vec<f64>,
    now: Vec<f64>,
    /// States of the last solutions, the newest first.
    past: [Vec<f64>; 3],
    /// Lengths of the last steps.
    steps: [f64; 2],
    /// A pull towards earlier voltages, used to find the settled state.
    pull: Option<(f64, Vec<f64>)>,
    gmin: f64,
    part: f64,
    /// Guesses made so far, for tests and to know how hard it was.
    pub guesses: u64,
}

impl Solver {
    pub fn new(c: Circuit) -> Solver {
        let n = c.unknowns.len() - 1;
        let states = vec![0.0; c.states.count];
        Solver {
            system: System::new(&c.pattern, n),
            x: vec![0.0; n + 1],
            guess: vec![0.0; n + 1],
            now: states.clone(),
            past: std::array::from_fn(|_| states.clone()),
            steps: [0.0; 2],
            pull: None,
            gmin: 0.0,
            part: 1.0,
            guesses: 0,
            c,
        }
    }

    fn load(&mut self, mode: Mode, time: f64, first: bool, charges: Option<&mut [f64]>) -> bool {
        self.system.clear();
        let mut cx = Load { x: &self.guess, system: &mut self.system, mode, time, now: &mut self.now, last: &self.past[0], gmin: self.gmin, part: self.part, first, held: false, charges };
        for p in &mut self.c.parts {
            p.device.load(&mut cx);
        }
        let held = cx.held;
        for p in &self.c.diagonal[1..] {
            self.system.values[*p] += AIR + self.gmin;
        }
        if let Some((g, to)) = &self.pull {
            for (i, p) in self.c.diagonal.iter().enumerate().skip(1) {
                self.system.values[*p] += g;
                self.system.right[i] += g * to[i];
            }
        }
        held
    }

    /// Improve the guess until it stays where it is. It begins at `self.x`, or at nothing when `first`.
    fn settle(&mut self, mode: Mode, time: f64, mut first: bool, most: usize) -> Result<usize, Trouble> {
        if first {
            self.guess.fill(0.0);
        } else {
            self.guess.copy_from_slice(&self.x);
        }
        let n = self.guess.len();
        let mut next = vec![0.0; n];
        let mut worst = 0;
        let mut calm = 0;
        for round in 1..=most {
            self.guesses += 1;
            let held = self.load(mode, time, first, None);
            self.system.solve(&mut next).map_err(|Stuck { row }| Trouble::Stuck(row))?;
            let mut far = 0.0;
            for i in 1..n {
                let (a, b) = (self.guess[i], next[i]);
                if !b.is_finite() {
                    return Err(Trouble::Restless(i));
                }
                let near = CLOSE * a.abs().max(b.abs()) + if i < self.c.nodes { VOLTS } else { AMPS };
                let d = (a - b).abs() / near;
                if d > far {
                    (far, worst) = (d, i);
                }
            }
            // A node that hardly anything holds cannot be known better than the sums of its currents are. It
            // gets time to come down from a first guess, as a diode gives way by 50 mV a round.
            if round >= if matches!(mode, Mode::Settled) { 30 } else { 6 } && !held && !first && far < 1e4 && self.system.met(&self.guess, AMPS, 1e-12) {
                return Ok(round);
            }
            // Guesses that go back and forth are made to meet in the middle.
            let back_and_forth = round > 30 && far > 1.0;
            if back_and_forth {
                for (x, g) in next.iter_mut().zip(&self.guess) {
                    *x = g + (*x - g) * if round % 7 == 0 { 1.0 } else { 0.4 };
                }
            }
            std::mem::swap(&mut self.guess, &mut next);
            calm = if far <= 1.0 && !held && !first { calm + 1 } else { 0 };
            if calm > 0 && round > 1 {
                return Ok(round);
            }
            first = false;
        }
        Err(Trouble::Restless(worst.max(1)))
    }

    fn keep(&mut self) {
        self.x.copy_from_slice(&self.guess);
    }

    /// Take a settled solution as what the time begins with.
    fn begin(&mut self) {
        for p in &mut self.past {
            p.copy_from_slice(&self.now);
        }
        for p in &mut self.c.parts {
            p.device.settle(&self.x);
        }
    }

    /// Find the voltages for a moment, by one way after the other.
    fn find(&mut self, mode: Mode, time: f64) -> Result<(), Trouble> {
        let first = self.settle(mode, time, true, 100);
        let Err(trouble) = first else {
            self.keep();
            return Ok(());
        };
        if let Trouble::Stuck(_) = trouble {
            return Err(trouble);
        }
        let done = self.by_leaks(mode, time).or_else(|_| self.by_sources(mode, time)).or_else(|_| self.by_time(mode, time));
        (self.gmin, self.part, self.pull) = (0.0, 1.0, None);
        done.map(|()| self.keep())
    }

    /// With much leakage everything is easy; take it away little by little.
    fn by_leaks(&mut self, mode: Mode, time: f64) -> Result<(), Trouble> {
        self.part = 1.0;
        self.x.fill(0.0);
        self.now.fill(0.0);
        let (mut g, mut factor) = (1e-2, 10.0);
        self.gmin = g;
        self.settle(mode, time, true, 100)?;
        let mut good = (self.guess.clone(), self.now.clone());
        self.keep();
        for _ in 0..200 {
            if g <= GMIN * 1.01 {
                self.gmin = 0.0;
                return self.settle(mode, time, false, 100).map(|_| ());
            }
            self.gmin = (g / factor).max(GMIN);
            match self.settle(mode, time, false, 50) {
                Ok(rounds) => {
                    g = self.gmin;
                    good = (self.guess.clone(), self.now.clone());
                    self.keep();
                    factor = if rounds < 15 { (factor * f64::sqrt(factor)).min(10.0) } else { f64::sqrt(factor).max(1.005) };
                }
                Err(t) => {
                    factor = f64::sqrt(f64::sqrt(factor));
                    if factor < 1.0005 {
                        return Err(t);
                    }
                    self.x.copy_from_slice(&good.0);
                    self.now.copy_from_slice(&good.1);
                }
            }
        }
        Err(Trouble::Restless(1))
    }

    /// Turn the sources up from nothing.
    fn by_sources(&mut self, mode: Mode, time: f64) -> Result<(), Trouble> {
        self.gmin = 0.0;
        self.part = 0.0;
        self.x.fill(0.0);
        self.now.fill(0.0);
        self.settle(mode, time, true, 100)?;
        self.keep();
        let mut good = (self.guess.clone(), self.now.clone());
        let (mut at, mut step) = (0.0f64, 0.001f64);
        for _ in 0..300 {
            self.part = (at + step).min(1.0);
            match self.settle(mode, time, false, 50) {
                Ok(rounds) => {
                    at = self.part;
                    self.keep();
                    good = (self.guess.clone(), self.now.clone());
                    if at >= 1.0 {
                        return Ok(());
                    }
                    if rounds < 15 {
                        step *= 2.0;
                    }
                }
                Err(t) => {
                    step /= 4.0;
                    if step < 1e-7 {
                        return Err(t);
                    }
                    self.x.copy_from_slice(&good.0);
                    self.now.copy_from_slice(&good.1);
                }
            }
        }
        Err(Trouble::Restless(1))
    }

    /// Put something heavy on every node and wait until nothing moves any more.
    fn by_time(&mut self, mode: Mode, time: f64) -> Result<(), Trouble> {
        self.gmin = 0.0;
        self.part = 1.0;
        self.x.fill(0.0);
        self.now.fill(0.0);
        let mut g = 1.0;
        let mut good = (self.x.clone(), self.now.clone());
        let mut trouble = Trouble::Restless(1);
        for _ in 0..600 {
            self.pull = Some((g, self.x.clone()));
            match self.settle(mode, time, false, 40) {
                Ok(rounds) => {
                    good = (self.guess.clone(), self.now.clone());
                    self.keep();
                    g /= if rounds < 10 { 4.0 } else { 1.5 };
                    if g < 1e-12 {
                        self.pull = None;
                        return self.settle(mode, time, false, 200).map(|_| ());
                    }
                }
                Err(t) => {
                    trouble = t;
                    g *= 8.0;
                    if g > 1e9 {
                        break;
                    }
                    self.x.copy_from_slice(&good.0);
                    self.now.copy_from_slice(&good.1);
                }
            }
        }
        Err(trouble)
    }

    /// The state in which nothing changes any more.
    pub fn point(&mut self) -> Result<(), Trouble> {
        self.find(Mode::Settled, 0.0)?;
        self.begin();
        Ok(())
    }

    /// The next point of a sweep: from the last solution when that works, else from the start.
    pub fn next_point(&mut self) -> Result<(), Trouble> {
        if self.settle(Mode::Settled, 0.0, false, 50).is_ok() {
            self.keep();
            self.begin();
            return Ok(());
        }
        self.point()
    }

    /// The first moment after the power is switched on: capacitors are empty, or as full as they were
    /// said to be.
    pub fn off(&mut self, moment: f64) -> Result<(), Trouble> {
        self.past[0].fill(0.0);
        for p in &self.c.parts {
            p.device.begin(&mut self.past[0]);
        }
        self.find(Mode::Step { h: moment, second: false }, 0.0)?;
        self.begin();
        // What flowed in that moment says nothing about what flows next.
        for s in &self.c.states.charges {
            for p in &mut self.past {
                p[s + 1] = 0.0;
            }
        }
        Ok(())
    }

    /// The answer to small signals around the settled state, for one frequency after the other.
    pub fn small(&mut self) -> Small {
        let mut charges = vec![0.0; self.system.values.len()];
        self.guess.copy_from_slice(&self.x);
        self.load(Mode::Settled, 0.0, false, Some(&mut charges));
        let signals = self.c.parts.iter().filter_map(|p| p.device.signal()).collect();
        Small { still: self.system.values.clone(), charges, system: System::new(&self.c.pattern, self.x.len() - 1), signals }
    }

    /// The elements on an unknown, for messages: those of the outermost circuit, once each.
    pub fn around(&self, unknown: usize) -> Vec<String> {
        let mut out: BTreeMap<String, ()> = BTreeMap::new();
        for p in &self.c.parts {
            if p.nodes.contains(&unknown) || self.c.current.get(&p.name) == Some(&unknown) {
                out.insert(p.name.split('.').next().unwrap_or("").to_string(), ());
            }
        }
        out.into_keys().collect()
    }
}

pub struct Small {
    still: Vec<f64>,
    charges: Vec<f64>,
    system: System<Complex>,
    signals: Vec<(usize, usize, f64, f64)>,
}

impl Small {
    pub fn at(&mut self, hertz: f64, x: &mut [Complex]) -> Result<(), Trouble> {
        let w = std::f64::consts::TAU * hertz;
        self.system.clear();
        for ((v, g), c) in self.system.values.iter_mut().zip(&self.still).zip(&self.charges) {
            *v = Complex::new(*g, w * c);
        }
        for (plus, minus, size, phase) in &self.signals {
            let (sin, cos) = phase.to_radians().sin_cos();
            let v = Complex::new(size * cos, size * sin);
            self.system.right[*plus] += v;
            self.system.right[*minus] -= v;
        }
        self.system.solve(x).map_err(|Stuck { row }| Trouble::Stuck(row))
    }
}

/// A run over time, one step after the other.
pub struct March {
    pub time: f64,
    pub end: f64,
    /// The longest step.
    most: f64,
    least: f64,
    h: f64,
    second: bool,
    /// The last solution was at a corner: what came before says nothing about what follows.
    fresh: u8,
}

impl March {
    pub fn new(end: f64, most: f64) -> March {
        let most = most.min(end);
        March { time: 0.0, end, most, least: most * 1e-10, h: most * 1e-3, second: false, fresh: 2 }
    }

    /// The shortest moment that counts.
    pub fn moment(&self) -> f64 {
        self.most * 1e-7
    }

    pub fn done(&self) -> bool {
        self.time >= self.end * (1.0 - 1e-12)
    }

    /// Go on to the next solution.
    pub fn step(&mut self, s: &mut Solver) -> Result<(), Trouble> {
        let corner = s.c.parts.iter().filter_map(|p| p.device.corner(self.time)).chain([self.end]).filter(|t| *t > self.time + self.least).min_by(f64::total_cmp).unwrap_or(self.end).min(self.end);
        let mut h = self.h.min(self.most);
        loop {
            let left = corner - self.time;
            // Two even steps to a corner are better than a long and a tiny one.
            let to_corner = h >= left * (1.0 - 1e-9);
            if to_corner {
                h = left;
            } else if h > left * 0.5 {
                h = left * 0.5;
            }
            let time = if to_corner { corner } else { self.time + h };
            s.now.copy_from_slice(&s.past[0]);
            let found = s.settle(Mode::Step { h, second: self.second }, time, false, 25);
            let rounds = match found {
                Ok(r) => r,
                Err(t) => {
                    h /= 8.0;
                    self.second = false;
                    if h < self.least {
                        return Err(t);
                    }
                    continue;
                }
            };
            // A switch that moves does so at a moment of its own.
            let cross = s.c.parts.iter().filter_map(|p| p.device.crossing(&s.x, &s.guess)).min_by(f64::total_cmp);
            if let Some(part) = cross {
                if h * (1.0 - part) > self.most * 1e-4 && h > self.most * 1e-4 {
                    h = (h * part + self.most * 2e-5).min(h * 0.9);
                    self.second = false;
                    continue;
                }
            }
            let (mut next, mut second) = (h * 2.0, self.second);
            if self.fresh == 0 {
                let fits = s.fitting(h, self.second);
                if fits < 0.9 * h {
                    h = fits.max(h * 0.1);
                    if h < self.least {
                        return Err(Trouble::Restless(s.restless()));
                    }
                    self.second = false;
                    continue;
                }
                next = next.min(fits);
                if !self.second {
                    let better = s.fitting(h, true);
                    second = better > 1.05 * h;
                    if second {
                        next = (h * 2.0).min(better);
                    }
                }
            } else {
                self.fresh -= 1;
            }
            if rounds > 12 {
                next = next.min(h);
            }
            // It holds: take it over.
            self.time = time;
            s.keep();
            s.past.rotate_right(1);
            s.past[0].copy_from_slice(&s.now);
            s.steps = [h, s.steps[0]];
            let mut moved = false;
            for p in &mut s.c.parts {
                moved |= p.device.settle(&s.x);
            }
            self.second = second;
            self.h = next.min(self.most);
            if moved || to_corner {
                self.second = false;
                self.fresh = 2;
                self.h = (h * 0.1).min(self.most * 1e-2).max(self.least * 10.0);
            }
            return Ok(());
        }
    }
}

impl Solver {
    /// How long a step could have been for what it leaves out to stay small.
    fn fitting(&self, h: f64, second: bool) -> f64 {
        let [h1, h2] = self.steps;
        let mut out = f64::INFINITY;
        for &q in &self.c.states.charges {
            let i = q + 1;
            let amps = AMPS + CLOSE * self.now[i].abs().max(self.past[0][i].abs());
            let charge = CLOSE * self.now[q].abs().max(self.past[0][q].abs()).max(CHARGE) / h;
            let allowed = TRUST * amps.max(charge);
            // The bend of the charge over the last steps, from differences of differences.
            let d0 = (self.now[q] - self.past[0][q]) / h;
            let d1 = (self.past[0][q] - self.past[1][q]) / h1;
            let e0 = (d0 - d1) / (h + h1);
            let fits = if second {
                let d2 = (self.past[1][q] - self.past[2][q]) / h2;
                let e1 = (d1 - d2) / (h1 + h2);
                let bend = ((e0 - e1) / (h + h1 + h2)).abs();
                (allowed / (bend / 12.0 * 6.0).max(AMPS)).sqrt()
            } else {
                allowed / (0.5 * 2.0 * e0.abs()).max(AMPS)
            };
            out = out.min(fits);
        }
        out
    }

    /// The node that moved most in the step that was not good enough.
    fn restless(&self) -> usize {
        (1..self.c.nodes).max_by(|a, b| (self.guess[*a] - self.x[*a]).abs().total_cmp(&(self.guess[*b] - self.x[*b]).abs())).unwrap_or(1)
    }
}

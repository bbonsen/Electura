//! Switches that a voltage or a current moves.

use super::*;
use crate::dual::{num, var};

pub struct Switch {
    /// Unknowns: the two contacts, and the two between which the voltage is, or the current and ground.
    b: Block,
    on: f64,
    off: f64,
    /// Where it goes on and off.
    close: f64,
    open: f64,
    /// It changes gradually between the two, instead of at once.
    gradual: bool,
    is_on: bool,
}

impl Switch {
    pub fn new(p: &Params, kind: &str, pattern: &mut Pattern, nodes: [usize; 4]) -> Result<Switch, String> {
        let gradual = matches!(kind, "vswitch" | "iswitch");
        let (close, open) = if gradual {
            let usual = if kind == "vswitch" { 1.0 } else { 1e-3 };
            (p.any(&["von", "ion"], usual), p.any(&["voff", "ioff"], 0.0))
        } else {
            let (at, half) = (p.any(&["vt", "it"], 0.0), p.any(&["vh", "ih"], 0.0));
            if half < 0.0 {
                return Err(format!("the model {} has a negative hysteresis, which only LTspice knows", p.name));
            }
            (at + half, at - half)
        };
        let (on, off) = (p.get("ron", 1.0), p.get("roff", if gradual { 1e6 } else { 1e12 }));
        if on <= 0.0 || off <= 0.0 {
            return Err(format!("the model {} needs RON and ROFF above 0", p.name));
        }
        if gradual && close == open {
            return Err(format!("the model {} goes on and off at the same value", p.name));
        }
        Ok(Switch { b: Block::new(pattern, &nodes), on, off, close, open, gradual, is_on: false })
    }

    fn control(&self, x: &[f64]) -> f64 {
        x[self.b.columns[2]] - x[self.b.columns[3]]
    }

    fn next(&self, v: f64) -> bool {
        if self.is_on { v >= self.open } else { v > self.close }
    }
}

impl Device for Switch {
    fn load(&mut self, cx: &mut Load) {
        let b = &self.b;
        if !self.gradual {
            // While a settled state is looked for it may move with every guess; later only between steps.
            if cx.mode == Mode::Settled && !cx.first {
                let next = self.next(self.control(cx.x));
                cx.held |= next != self.is_on;
                self.is_on = next;
            }
            let g = 1.0 / if self.is_on { self.on } else { self.off };
            cx.add(&self.b, 0, 1, 0, 1, g);
            return;
        }
        let v = [cx.volts(b, 0, 1), cx.volts(b, 2, 3)];
        // From 0 to 1, and smooth at both ends.
        let t = (var::<2>(v[1], 1) - self.open) / (self.close - self.open);
        let t = if t.v <= 0.0 { num(0.0) } else if t.v >= 1.0 { num(1.0) } else { t * t * (3.0 - t * 2.0) };
        let g = (t * (self.off / self.on).ln() - self.off.ln()).exp();
        cx.flow(b, 0, 1, g * var::<2>(v[0], 0), [(0, 1), (2, 3)], v);
    }

    fn crossing(&self, before: &[f64], after: &[f64]) -> Option<f64> {
        let (a, b) = (self.control(before), self.control(after));
        if self.gradual || self.next(b) == self.is_on {
            return None;
        }
        let edge = if self.is_on { self.open } else { self.close };
        Some(if a == b { 0.0 } else { ((edge - a) / (b - a)).clamp(0.0, 1.0) })
    }

    fn settle(&mut self, x: &[f64]) -> bool {
        let next = !self.gradual && self.next(self.control(x));
        let moved = !self.gradual && next != self.is_on;
        self.is_on = next;
        moved
    }
}

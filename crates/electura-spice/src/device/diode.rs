//! A diode: ordinary, Schottky, Zener, LED.

use super::*;
use crate::dual::var;

/// What a model says, at the temperature of the run and for an area of 1.
#[derive(Clone, Debug)]
pub struct Model {
    is: f64,
    nvt: f64,
    pub rs: f64,
    tt: f64,
    cj: Depletion,
    isr: f64,
    nrvt: f64,
    vj: f64,
    m: f64,
    ikf: Option<f64>,
    /// Breakdown voltage, moved so that the curve goes through the given current, and its slope.
    bv: Option<(f64, f64)>,
}

impl Model {
    pub fn new(p: &Params, celsius: f64) -> Result<Model, String> {
        let heat = Heat::new(celsius, p);
        for bad in ["ron", "vfwd", "vrev", "ilimit"] {
            if p.opt(bad).is_some() {
                return Err(format!("the model {} is one of LTspice's ideal diodes ({bad}), which Electura cannot calculate", p.name));
            }
        }
        let n = p.get("n", 1.0).max(0.01);
        let (eg, xti) = (p.get("eg", 1.11), p.get("xti", 3.0));
        let is = p.any(&["is", "js"], 1e-14).max(0.0) * (heat.current(eg, xti) / n).exp();
        let nr = p.get("nr", 2.0).max(0.01);
        let isr = p.get("isr", 0.0).max(0.0) * (heat.current(eg, xti) / nr).exp();
        let m = p.any(&["m", "mj"], 0.5);
        let (vj, c) = heat.junction(p.any(&["vj", "pb"], 1.0), m);
        let dt = heat.t - heat.tnom;
        let nbv = p.get("nbv", n).max(0.01) * heat.vt;
        let bv = p.any(&["bv", "vb", "var", "vrb"], 0.0);
        let bv = (bv > 0.0).then(|| {
            let v = bv * (1.0 + p.get("tbv1", 0.0) * dt + p.get("tbv2", 0.0) * dt * dt);
            let i = p.get("ibv", 1e-3).abs().max(is * 1.01);
            (v - nbv * (i / is.max(1e-30)).ln(), nbv)
        });
        Ok(Model {
            is, nvt: n * heat.vt, isr, nrvt: nr * heat.vt, vj, m, bv,
            rs: p.get("rs", 0.0).max(0.0) * (1.0 + p.any(&["trs1", "trs"], 0.0) * dt + p.get("trs2", 0.0) * dt * dt),
            tt: p.get("tt", 0.0),
            cj: Depletion::new(p.any(&["cjo", "cj0", "cj"], 0.0).max(0.0) * c, vj, m, p.get("fc", 0.5)),
            ikf: p.above("ikf").or_else(|| p.above("ik")),
        })
    }

    fn current(&self, v: D<1>) -> D<1> {
        let mut i = match self.bv {
            Some((bv, slope)) if v.v < -bv => ((-v - bv) / slope).exp() * -self.is,
            _ => junction(v, self.is, self.nvt),
        };
        if let (Some(ikf), true) = (self.ikf, i.v > 0.0) {
            i = i / ((i / ikf).sqrt() + 1.0);
        }
        if self.isr > 0.0 {
            let open = 1.0 - v / self.vj;
            i = i + junction(v, self.isr, self.nrvt) * (open * open + 0.005).pow(self.m / 2.0);
        }
        i
    }
}

pub struct Diode {
    m: Model,
    area: f64,
    /// Unknowns 0 and 1: the junction itself.
    b: Block,
    volts: usize,
    charge: usize,
    critical: f64,
}

impl Diode {
    pub fn new(m: Model, area: f64, p: &mut Pattern, s: &mut States, plus: usize, minus: usize) -> Diode {
        let critical = critical(m.nvt, m.is * area);
        Diode { m, area, b: Block::new(p, &[plus, minus]), volts: s.other(), charge: s.charge(), critical }
    }
}

impl Device for Diode {
    fn load(&mut self, cx: &mut Load) {
        let m = &self.m;
        let old = cx.now[self.volts];
        let mut v = cx.volts(&self.b, 0, 1);
        if cx.first {
            v = self.critical;
        } else {
            let (to, held) = match m.bv {
                // Breakdown is a junction too, the other way round.
                Some((bv, slope)) if v < (10.0 * m.nvt - bv).min(0.0) => {
                    let (x, held) = hold_junction(-(v + bv), -(old + bv), slope, self.critical);
                    (-(x + bv), held)
                }
                _ => hold_junction(v, old, m.nvt, self.critical),
            };
            cx.held |= held;
            v = to;
        }
        cx.now[self.volts] = v;
        let d = var::<1>(v, 0);
        let i = m.current(d);
        let flow = i * self.area + d * (GMIN + cx.gmin);
        cx.flow(&self.b, 0, 1, flow, [(0, 1)], [v]);
        let q = (i * m.tt + m.cj.charge(d)) * self.area;
        cx.store(&self.b, 0, 1, self.charge, q, [(0, 1)], [v]);
    }
}

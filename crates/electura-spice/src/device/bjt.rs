//! Bipolar transistors, by Gummel and Poon.

use super::*;
use crate::dual::{num, var};

#[derive(Clone, Debug)]
pub struct Model {
    /// 1 for NPN, -1 for PNP.
    pub sign: f64,
    vt: f64,
    is: f64,
    bf: f64,
    br: f64,
    nf: f64,
    nr: f64,
    ise: f64,
    ne: f64,
    isc: f64,
    nc: f64,
    vaf: f64,
    var: f64,
    ikf: f64,
    ikr: f64,
    nkf: f64,
    rb: f64,
    rbm: f64,
    irb: f64,
    pub re: f64,
    pub rc: f64,
    cje: Depletion,
    cjc: Depletion,
    cjx: Depletion,
    cjs: Depletion,
    tf: f64,
    xtf: f64,
    vtf: f64,
    itf: f64,
    tr: f64,
    lateral: bool,
}

impl Model {
    pub fn new(p: &Params, kind: &str, celsius: f64) -> Result<Model, String> {
        let heat = Heat::new(celsius, p);
        if p.get("level", 1.0) != 1.0 {
            return Err(format!("the model {} has LEVEL={}, which Electura cannot calculate", p.name, p.get("level", 1.0)));
        }
        let over = |n: &str| p.above(n).map_or(0.0, |v| 1.0 / v);
        let (eg, xti) = (p.get("eg", 1.11), p.any(&["xti", "pt"], 3.0));
        let factor = heat.current(eg, xti);
        let gain = heat.ratio().powf(p.any(&["xtb", "tb"], 0.0));
        let (ne, nc) = (p.get("ne", 1.5), p.get("nc", 2.0));
        let fc = p.get("fc", 0.5);
        let junction = |c: &[&str], v: &[&str], m: &[&str], share: f64, m0: f64| {
            let m = p.any(m, m0);
            let (vj, scale) = heat.junction(p.any(v, 0.75), m);
            Depletion::new(p.any(c, 0.0).max(0.0) * scale * share, vj, m, fc)
        };
        let inside = p.get("xcjc", 1.0).clamp(0.0, 1.0);
        let cjc = |share| junction(&["cjc"], &["vjc", "pc"], &["mjc", "mc"], share, 0.33);
        let rb = p.get("rb", 0.0).max(0.0);
        let is = p.get("is", 1e-16);
        let given = |names: [&str; 2], c: &str| p.opt(names[0]).or_else(|| p.opt(names[1])).or_else(|| p.opt(c).map(|c| c * is)).unwrap_or(0.0).max(0.0);
        Ok(Model {
            sign: if kind.ends_with("pnp") { -1.0 } else { 1.0 },
            lateral: kind == "lpnp" || p.get("subs", 1.0) < 0.0,
            vt: heat.vt,
            is: is * factor.exp(),
            bf: p.any(&["bf", "bfm"], 100.0).max(1e-6) * gain,
            br: p.any(&["br", "brm"], 1.0).max(1e-6) * gain,
            nf: p.get("nf", 1.0),
            nr: p.get("nr", 1.0),
            ise: given(["ise", "jle"], "c2") * (factor / ne).exp() / gain,
            ne,
            isc: given(["isc", "jlc"], "c4") * (factor / nc).exp() / gain,
            nc,
            vaf: over("vaf").max(over("va")).max(over("vbf")),
            var: over("var").max(over("vb")),
            ikf: over("ikf").max(over("ik")).max(over("jbf")),
            ikr: over("ikr").max(over("jbr")),
            nkf: p.any(&["nkf", "nk"], 0.5).clamp(0.05, 1.0),
            rb,
            rbm: p.opt("rbm").filter(|r| *r > 0.0).unwrap_or(rb).min(rb),
            irb: p.any(&["irb", "jrb"], 0.0).max(0.0),
            re: p.get("re", 0.0).max(0.0),
            rc: p.get("rc", 0.0).max(0.0),
            cje: junction(&["cje"], &["vje", "pe"], &["mje", "me"], 1.0, 0.33),
            cjc: cjc(inside),
            cjx: cjc(1.0 - inside),
            cjs: {
                let m = p.any(&["mjs", "ms"], 0.0);
                let (vj, c) = heat.junction(p.any(&["vjs", "ps"], 0.75), m);
                Depletion::new(p.any(&["cjs", "ccs", "csub"], 0.0).max(0.0) * c, vj, m, 0.0)
            },
            tf: p.get("tf", 0.0),
            xtf: p.get("xtf", 0.0),
            vtf: over("vtf") / 1.44,
            itf: p.any(&["itf", "jtf"], 0.0).max(0.0),
            tr: p.get("tr", 0.0),
        })
    }

    pub fn has_base_resistance(&self) -> bool {
        self.rb > 0.0
    }
}

/// Unknowns: collector, base and emitter within the transistor, base outside, substrate.
const C: usize = 0;
const B: usize = 1;
const E: usize = 2;
const OUT: usize = 3;
const S: usize = 4;

pub struct Bjt {
    m: Model,
    area: f64,
    b: Block,
    vbe: usize,
    vbc: usize,
    charges: [usize; 4],
    critical: f64,
    base: bool,
}

impl Bjt {
    /// `nodes`: collector, base and emitter inside, base outside, substrate.
    pub fn new(m: Model, area: f64, p: &mut Pattern, s: &mut States, nodes: [usize; 5]) -> Bjt {
        let critical = critical(m.vt, m.is * area);
        Bjt { base: nodes[B] != nodes[OUT], b: Block::new(p, &nodes), vbe: s.other(), vbc: s.other(), charges: std::array::from_fn(|_| s.charge()), critical, area, m }
    }
}

impl Device for Bjt {
    fn load(&mut self, cx: &mut Load) {
        let m = &self.m;
        let (b, sign, area) = (&self.b, m.sign, self.area);
        let (mut vbe, mut vbc) = (sign * cx.volts(b, B, E), sign * cx.volts(b, B, C));
        if cx.first {
            (vbe, vbc) = (self.critical, 0.0);
        } else {
            let (a, held) = hold_junction(vbe, cx.now[self.vbe], m.vt, self.critical);
            let (c, held2) = hold_junction(vbc, cx.now[self.vbc], m.vt, self.critical);
            cx.held |= held || held2;
            (vbe, vbc) = (a, c);
        }
        cx.now[self.vbe] = vbe;
        cx.now[self.vbc] = vbc;
        let (be, bc) = (var::<2>(vbe, 0), var::<2>(vbc, 1));
        let (is, gmin) = (m.is * area, GMIN + cx.gmin);
        let cbe = junction(be, is, m.nf * m.vt) + be * gmin;
        let cbc = junction(bc, is, m.nr * m.vt) + bc * gmin;
        let leak_e = junction(be, m.ise * area, m.ne * m.vt);
        let leak_c = junction(bc, m.isc * area, m.nc * m.vt);
        // The charge in the base: less of it between wide junctions, more with much current.
        let q1 = 1.0 / (1.0 - bc * m.vaf - be * m.var).at_least(1e-4);
        let qb = if m.ikf == 0.0 && m.ikr == 0.0 {
            q1
        } else {
            let q2 = (cbe * m.ikf + cbc * m.ikr) / area;
            let arg = (q2 * 4.0 + 1.0).at_least(1e-9);
            q1 * (1.0 + if m.nkf == 0.5 { arg.sqrt() } else { arg.pow(m.nkf) }) / 2.0
        };
        let ib = cbe / m.bf + leak_e + cbc / m.br + leak_c;
        let ic = (cbe - cbc) / qb - cbc / m.br - leak_c;
        let of = [(B, E), (B, C)];
        let v = [sign * vbe, sign * vbc];
        cx.flow(b, B, E, ib.signed(sign), of, v);
        cx.flow(b, C, E, ic.signed(sign), of, v);
        if self.base {
            let wide = m.rb - m.rbm;
            let r = if m.irb > 0.0 {
                let a = (ib.v / (m.irb * area)).max(1e-9);
                let z = (-1.0 + (1.0 + 14.59025 * a).sqrt()) / 2.4317 / a.sqrt();
                let t = z.tan();
                m.rbm + 3.0 * wide * (t - z) / z / t / t
            } else {
                m.rbm + wide / qb.v
            };
            cx.add(b, OUT, B, OUT, B, area / r.max(1e-6));
        }
        // Charges: what is on its way through the base, and the junctions.
        let mut through = cbe;
        if m.tf != 0.0 && vbe > 0.0 {
            let mut more = num::<2>(m.xtf);
            if m.xtf != 0.0 {
                if m.vtf != 0.0 {
                    more = more * (bc * m.vtf).exp();
                }
                if m.itf != 0.0 {
                    let part = cbe / (cbe + m.itf * area);
                    more = more * part * part;
                }
            }
            through = cbe * (more + 1.0) / qb;
        }
        let qbe = through * m.tf + m.cje.charge(be) * area;
        let qbc = cbc * m.tr + m.cjc.charge(bc) * area;
        cx.store(b, B, E, self.charges[0], qbe.signed(sign), of, v);
        cx.store(b, B, C, self.charges[1], qbc.signed(sign), of, v);
        let vbx = sign * cx.volts(b, OUT, C);
        cx.store(b, OUT, C, self.charges[2], (m.cjx.charge(var::<1>(vbx, 0)) * area).signed(sign), [(OUT, C)], [sign * vbx]);
        // The substrate is below the collector, or below the base in a transistor that lies flat.
        let top = if m.lateral { B } else { C };
        let vs = sign * cx.volts(b, S, top);
        let vs = if m.lateral { -vs } else { vs };
        let q = m.cjs.charge(var::<1>(vs, 0)) * area;
        let (from, to) = if m.lateral { (top, S) } else { (S, top) };
        cx.store(b, from, to, self.charges[3], q.signed(sign), [(from, to)], [sign * vs]);
    }
}

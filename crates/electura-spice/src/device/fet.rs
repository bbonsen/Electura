//! Transistors with a gate: MOS (levels 1 and 3), power MOS, and junction FETs.

use super::*;
use crate::dual::{num, var};

/// Permittivity of silicon and its oxide, charge of an electron, and electrons in pure silicon at room
/// temperature, per cm³.
const SILICON: f64 = 11.7 * 8.854214871e-12;
const OXIDE: f64 = 3.9 * 8.854214871e-12;
const ELECTRON: f64 = 1.602176634e-19;
const PURE: f64 = 1.45e10;

/// Drain, gate, source and bulk within the transistor.
const DR: usize = 0;
const G: usize = 1;
const SO: usize = 2;
const BU: usize = 3;

/// Guess for the voltages of a transistor with a gate, held to what its current can follow.
/// `old`: states with the last ones, gate to source and drain to source.
fn hold(cx: &mut Load, old: [usize; 2], threshold: f64, mut vgs: f64, mut vds: f64) -> (f64, f64) {
    if cx.first {
        (vgs, vds) = (threshold, 0.0);
    } else {
        let (gs, ds) = (cx.now[old[0]], cx.now[old[1]]);
        let (new_gs, new_ds) = (vgs, vds);
        if ds >= 0.0 {
            let vgd = vgs - vds;
            vgs = hold_gate(vgs, gs, threshold);
            vds = vgs - vgd;
            vds = hold_drain(vds, ds);
        } else {
            let vgd = hold_gate(vgs - vds, gs - ds, threshold);
            vds = vgs - vgd;
            vds = -hold_drain(-vds, -ds);
            vgs = vgd + vds;
        }
        cx.held |= (vgs - new_gs).abs() > 1e-6 * new_gs.abs() + 1e-6 || (vds - new_ds).abs() > 1e-6 * new_ds.abs() + 1e-6;
    }
    cx.now[old[0]] = vgs;
    cx.now[old[1]] = vds;
    (vgs, vds)
}

/// Junction from bulk to source or drain.
#[derive(Clone, Copy, Debug, Default)]
struct Side {
    is: f64,
    c: Depletion,
    wall: Depletion,
}

#[derive(Clone, Debug)]
pub struct MosModel {
    sign: f64,
    level: u8,
    vt: f64,
    pub rd: f64,
    pub rs: f64,
    pub rg: f64,
    pub rds: f64,
    kp: f64,
    vto: f64,
    gamma: f64,
    phi: f64,
    lambda: f64,
    /// Capacitance of the gate, farad for each m².
    cox: Option<f64>,
    u0: f64,
    theta: f64,
    vmax: f64,
    eta: f64,
    kappa: f64,
    /// Effect of a narrow channel, and electrons that leak below the threshold.
    delta: f64,
    nfs: f64,
    xj: f64,
    ld: f64,
    /// How far the field reaches into the silicon for a volt.
    alpha: f64,
    depth: f64,
    width: f64,
    length: f64,
    overlap: [f64; 3],
    drain: Side,
    source: Side,
}

impl MosModel {
    /// For one transistor: `own` has what its own line says (`w`, `l`, `ad`, …).
    pub fn new(p: &Params, own: &Params, kind: &str, celsius: f64) -> Result<MosModel, String> {
        let heat = Heat::new(celsius, p);
        let level = p.get("level", 1.0);
        if level != 1.0 && level != 3.0 {
            return Err(format!("the model {} has LEVEL={level}. Electura calculates MOS transistors of level 1 and 3, and VDMOS", p.name));
        }
        let size = |n: &str| own.opt(n).or_else(|| p.opt(n)).filter(|v| *v > 0.0).unwrap_or(1e-4);
        let (w, l) = (size("w"), size("l"));
        let length = l - 2.0 * p.get("ld", 0.0);
        let width = w - 2.0 * p.get("wd", 0.0);
        if length <= 0.0 || width <= 0.0 {
            return Err(format!("the model {} leaves the channel no length or width", p.name));
        }
        let ratio = heat.ratio();
        let tox = p.above("tox").or((level == 3.0).then_some(1e-7));
        let cox = tox.map(|t| OXIDE / t);
        let u0 = p.any(&["uo", "u0"], 600.0) * 1e-4;
        let kp = p.opt("kp").unwrap_or_else(|| cox.map_or(2e-5, |c| u0 * c));
        let nsub = p.above("nsub").map(|n| n * 1e6);
        let phi = p.above("phi").or(nsub.map(|n| (2.0 * heat.tnom * KQ * (n / (PURE * 1e6)).ln()).max(0.1))).unwrap_or(0.6);
        let gamma = p.opt("gamma").or(nsub.zip(cox).map(|(n, c)| (2.0 * SILICON * ELECTRON * n).sqrt() / c)).unwrap_or(0.0);
        let sign = if kind == "pmos" { -1.0 } else { 1.0 };
        let vto = p.any(&["vto", "vt0", "vth0"], f64::NAN);
        let vto = if vto.is_nan() {
            match (nsub, cox) {
                (Some(_), Some(c)) => {
                    // From the materials: the gate against the silicon, and the charge that sits in between.
                    let gap = Heat::gap(heat.tnom);
                    let gate = match p.get("tpg", 1.0) {
                        0.0 => 3.2,
                        t => 3.25 + 0.5 * gap - sign * t * 0.5 * gap,
                    };
                    let silicon = 3.25 + 0.5 * gap + sign * 0.5 * phi;
                    gate - silicon - p.get("nss", 0.0) * 1e4 * ELECTRON / c + sign * (gamma * phi.sqrt() + phi)
                }
                _ => 0.0,
            }
        } else {
            vto
        } * sign;
        // Temperature, as SPICE moves the threshold and the mobility.
        let (phi_t, _) = heat.junction(phi, 0.5);
        let vto = if heat.t == heat.tnom { vto } else {
            let flat = vto - gamma * phi.sqrt() + 0.5 * (Heat::gap(heat.tnom) - Heat::gap(heat.t)) + 0.5 * (phi_t - phi);
            flat + gamma * phi_t.sqrt()
        };
        let (pb, mj) = (p.get("pb", 0.8), p.get("mj", 0.5));
        let (pbt, scale) = heat.junction(pb, mj);
        let mjsw = p.get("mjsw", if level == 3.0 { 0.33 } else { 0.5 });
        let fc = p.get("fc", 0.5);
        let (cj, cjsw) = (p.get("cj", 0.0), p.get("cjsw", 0.0));
        let side = |c: &str, area: &str, around: &str| {
            let (a, per) = (own.get(area, 0.0), own.get(around, 0.0));
            let js = p.get("js", 0.0);
            Side {
                is: if js > 0.0 && a > 0.0 { js * a } else { p.get("is", 1e-14) } * ((Heat::gap(heat.tnom) / (heat.tnom * KQ)) - Heat::gap(heat.t) / heat.vt).exp(),
                c: Depletion::new(p.opt(c).filter(|c| *c > 0.0).unwrap_or(cj * a) * scale, pbt, mj, fc),
                wall: Depletion::new(cjsw * per * scale, pbt, mjsw, fc),
            }
        };
        let rsh = p.get("rsh", 0.0);
        let resistance = |r: &str, squares: &str| p.opt(r).filter(|r| *r > 0.0).unwrap_or(rsh * own.get(squares, if level == 3.0 || rsh > 0.0 { 1.0 } else { 0.0 }));
        let alpha = nsub.map_or(0.0, |n| 2.0 * SILICON / (ELECTRON * n));
        Ok(MosModel {
            sign,
            level: level as u8,
            vt: heat.vt,
            rd: resistance("rd", "nrd"),
            rs: resistance("rs", "nrs"),
            rg: p.get("rg", 0.0).max(0.0),
            rds: p.get("rds", 0.0).max(0.0),
            kp: kp / ratio.powf(1.5),
            vto,
            gamma,
            phi: phi_t,
            lambda: p.get("lambda", 0.0),
            cox,
            u0: u0 / ratio.powf(1.5),
            theta: p.get("theta", 0.0),
            vmax: p.get("vmax", 0.0),
            eta: p.get("eta", 0.0),
            kappa: p.get("kappa", 0.2),
            delta: p.get("delta", 0.0),
            nfs: p.get("nfs", 0.0) * 1e4,
            xj: p.get("xj", 0.0),
            ld: p.get("ld", 0.0),
            alpha,
            depth: alpha.sqrt(),
            width,
            length,
            overlap: [p.get("cgso", 0.0) * width, p.get("cgdo", 0.0) * width, p.get("cgbo", 0.0) * length],
            drain: side("cbd", "ad", "pd"),
            source: side("cbs", "as", "ps"),
        })
    }

    /// So many of them side by side.
    pub fn times(mut self, n: f64) -> MosModel {
        if n != 1.0 {
            self.width *= n;
            self.overlap[0] *= n;
            self.overlap[1] *= n;
            self.overlap[2] *= n;
            for s in [&mut self.drain, &mut self.source] {
                s.is *= n;
                s.c = s.c.times(n);
                s.wall = s.wall.times(n);
            }
        }
        self
    }

    /// Current from drain to source for voltages against the source, all as in an N channel, and where
    /// it starts and saturates. `vds` is not below 0.
    fn current(&self, vgs: D<3>, vds: D<3>, vbs: D<3>) -> (D<3>, f64, f64) {
        if self.level == 3 {
            return self.level3(vgs, vds, vbs);
        }
        let root = self.bulk(vbs);
        let von = self.vto - self.gamma * self.phi.sqrt() + root * self.gamma;
        let over = vgs - von;
        if over.v <= 0.0 {
            return (num(0.0), von.v, 0.0);
        }
        let beta = (vds * self.lambda + 1.0) * (self.kp * self.width / self.length);
        let i = if over.v <= vds.v { beta * over * over * 0.5 } else { beta * vds * (over - vds * 0.5) };
        (i, von.v, over.v)
    }

    /// √(phi − vbs), and a straight line where the bulk is above the source.
    fn bulk(&self, vbs: D<3>) -> D<3> {
        let root = self.phi.sqrt();
        if vbs.v <= 0.0 { (self.phi - vbs).sqrt() } else if self.level == 3 { num::<3>(root) / (1.0 + vbs / (2.0 * self.phi)) } else { (root - vbs / (2.0 * root)).at_least(0.0) }
    }

    fn level3(&self, vgs: D<3>, vds: D<3>, vbs: D<3>) -> (D<3>, f64, f64) {
        let cox = self.cox.unwrap_or(OXIDE / 1e-7);
        let (w, l) = (self.width, self.length);
        let root = self.bulk(vbs);
        let phibs = root * root;
        // A short channel: part of the charge below the gate belongs to drain and source.
        let short = if self.xj > 0.0 && self.depth > 0.0 {
            let wps = root * self.depth;
            let r = wps / self.xj;
            let wc = r * 0.8013292 + 0.0631353 - r * r * 0.01110777;
            let part = r / (r + 1.0);
            1.0 - ((wc + self.ld / self.xj) * (1.0 - part * part).sqrt() - self.ld / self.xj) * (self.xj / l)
        } else {
            num(1.0)
        };
        let gammas = short * self.gamma;
        let narrow = self.delta * 0.5 * std::f64::consts::PI * SILICON / cox / w;
        let fbody = gammas * 0.5 / (root * 2.0) + narrow;
        let onfb = 1.0 / (fbody + 1.0);
        let qbonco = gammas * root + phibs * narrow;
        let vbi = self.vto - self.gamma * self.phi.sqrt();
        let eta = self.eta * 8.15e-22 / (cox * l * l * l);
        let vth = vbi - vds * eta + qbonco;
        let mut von = vth;
        let mut leak = num::<3>(1.0);
        if self.nfs > 0.0 {
            leak = ELECTRON * self.nfs / cox + 1.0 + qbonco / phibs / 2.0;
            von = vth + leak * self.vt;
            if vgs.v <= von.v && vgs.v < vth.v - 40.0 * leak.v * self.vt {
                return (num(0.0), von.v, 0.0);
            }
        } else if vgs.v <= vth.v {
            return (num(0.0), von.v, 0.0);
        }
        let vgsx = if vgs.v < von.v { von } else { vgs };
        // Mobility falls with the field from the gate and along the channel.
        let onfg = (vgsx - vth) * self.theta + 1.0;
        let fgate = 1.0 / onfg;
        let us = fgate * self.u0;
        let vsat = (vgsx - vth) * onfb;
        let vdsat = if self.vmax <= 0.0 { vsat } else {
            let vdsc = self.vmax * l / us;
            vsat + vdsc - (vsat * vsat + vdsc * vdsc).sqrt()
        };
        let vdsx = if vds.v < vdsat.v { vds } else { vdsat };
        if vdsx.v == 0.0 && self.nfs == 0.0 {
            // The slope at 0 V still counts.
            let g = (vgsx - vth) * fgate * (self.kp * w / l);
            return (vds * g, von.v, vdsat.v);
        }
        let mut i = (vgsx - vth - (fbody + 1.0) * vdsx * 0.5) * vdsx * fgate * (self.kp * w / l);
        let fdrain = if self.vmax > 0.0 { 1.0 / (vdsx * us / (l * self.vmax) + 1.0) } else { num(1.0) };
        i = i * fdrain;
        // Beyond saturation the channel gets shorter, and a little before it as well, so that there is no
        // kink.
        let gap = if self.alpha == 0.0 {
            None
        } else if self.vmax > 0.0 {
            (vds.v > vdsat.v).then(|| {
                let field = self.vmax * l / us / (1.0 - fdrain).at_least(1e-9) * (self.kappa / l);
                let a = field * self.alpha * 0.5;
                (a * a + (vds - vdsat) * self.kappa * self.alpha).sqrt() - a
            })
        } else {
            let over = if vds.v > vdsat.v { vds - vdsat * 0.875 } else { (vds / vdsat).pow(8.0) * vdsat * 0.125 };
            Some((over * self.kappa * self.alpha).sqrt())
        };
        if let Some(gap) = gap {
            let gap = if gap.v > 0.5 * l { l - 0.25 * l * l / gap } else { gap };
            i = i / (1.0 - gap / l);
        }
        if vgs.v < von.v {
            i = i * ((vgs - von) / (leak * self.vt)).exp();
        }
        (i, von.v, vdsat.v)
    }

    /// Half the capacitance from gate to source, drain and bulk, by Meyer.
    fn meyer(&self, vgs: f64, vds: f64, von: f64, vdsat: f64) -> [f64; 3] {
        let Some(cox) = self.cox else { return [0.0; 3] };
        let c = cox * self.width * self.length;
        let over = vgs - von;
        let vdsat = vdsat.max(0.025);
        let phi = self.phi;
        let far = 2.0 * vdsat - vds;
        let part = (vdsat - vds) / far;
        let bulk = if over <= -phi { c / 2.0 } else { -over * c / (2.0 * phi) };
        if over <= -phi / 2.0 {
            return [0.0, 0.0, bulk];
        }
        let (mut gs, mut gd) = if over <= 0.0 { (over * c / (1.5 * phi) + c / 3.0, 0.0) } else { (c / 3.0, 0.0) };
        if vds < vdsat {
            let share = if over <= 0.0 { gs } else { c / 3.0 };
            gd = share * (1.0 - (vdsat / far).powi(2));
            gs = share * (1.0 - part * part);
        }
        [gs, gd, if over <= 0.0 { bulk } else { 0.0 }]
    }
}

pub struct Mos {
    m: MosModel,
    b: Block,
    old: [usize; 2],
    junctions: [usize; 2],
    /// For gate to source, drain and bulk: the charge, and the voltage and capacitance it was made with.
    gate: [[usize; 3]; 3],
    sides: [usize; 2],
}

impl Mos {
    /// `nodes`: drain, gate, source, bulk, all behind their resistances.
    pub fn new(m: MosModel, p: &mut Pattern, s: &mut States, nodes: [usize; 4]) -> Mos {
        Mos { m, b: Block::new(p, &nodes), old: [s.other(), s.other()], junctions: [s.other(), s.other()], gate: std::array::from_fn(|_| [s.charge(), s.other(), s.other()]), sides: [s.charge(), s.charge()] }
    }
}

impl Device for Mos {
    fn load(&mut self, cx: &mut Load) {
        let m = &self.m;
        let (b, sign) = (&self.b, m.sign);
        let (vgs, vds) = (sign * cx.volts(b, G, SO), sign * cx.volts(b, DR, SO));
        let vbs = sign * cx.volts(b, BU, SO);
        let threshold = m.vto;
        let (vgs, vds) = hold(cx, self.old, threshold, vgs, vds);
        // Junctions of the bulk: to the side that is lower first, as the other follows from it.
        let hold_side = |cx: &mut Load, state: usize, v: f64, is: f64| {
            let critical = critical(m.vt, is);
            let (v, held) = if cx.first { (0.0, false) } else { hold_junction(v, cx.now[state], m.vt, critical) };
            cx.held |= held;
            cx.now[state] = v;
            v
        };
        let (vbs, vbd) = if vds >= 0.0 {
            let s = hold_side(cx, self.junctions[0], vbs, m.source.is);
            cx.now[self.junctions[1]] = s - vds;
            (s, s - vds)
        } else {
            let d = hold_side(cx, self.junctions[1], vbs - vds, m.drain.is);
            cx.now[self.junctions[0]] = d + vds;
            (d + vds, d)
        };
        for (k, (v, to, side)) in [(vbs, SO, &m.source), (vbd, DR, &m.drain)].into_iter().enumerate() {
            let d = var::<1>(v, 0);
            let i = junction(d, side.is, m.vt) + d * (GMIN + cx.gmin);
            cx.flow(b, BU, to, i.signed(sign), [(BU, to)], [sign * v]);
            let q = side.c.charge(d) + side.wall.charge(d);
            cx.store(b, BU, to, self.sides[k], q.signed(sign), [(BU, to)], [sign * v]);
        }
        // With the drain below the source, the two change places.
        let back = vds < 0.0;
        let (d, s) = if back { (SO, DR) } else { (DR, SO) };
        let (gs, ds, bs) = if back { (vgs - vds, -vds, vbd) } else { (vgs, vds, vbs) };
        let (i, von, vdsat) = m.current(var(gs, 0), var(ds, 1), var(bs, 2));
        cx.flow(b, d, s, i.signed(sign), [(G, s), (d, s), (BU, s)], [sign * gs, sign * ds, sign * bs]);
        let [c_s, c_d, c_b] = m.meyer(gs, ds, von, vdsat);
        let ends = if back { [(SO, c_d, 0), (DR, c_s, 1), (BU, c_b, 2)] } else { [(SO, c_s, 0), (DR, c_d, 1), (BU, c_b, 2)] };
        let to_gate = [vgs, vgs - vds, vgs - vbs];
        for (to, half, k) in ends {
            let [charge, volts, cap] = self.gate[k];
            let v = to_gate[k];
            let (q, c) = match cx.mode {
                Mode::Settled => (v * (2.0 * half + m.overlap[k]), 2.0 * half + m.overlap[k]),
                Mode::Step { .. } => {
                    let c = half + cx.last[cap] + m.overlap[k];
                    (sign * cx.last[charge] + c * (v - cx.last[volts]), c)
                }
            };
            cx.now[volts] = v;
            cx.now[cap] = half;
            cx.store(b, G, to, charge, D { v: q * sign, d: [c] }, [(G, to)], [sign * v]);
        }
    }
}

// ---------------------------------------------------------------------------------------------

/// A power transistor with the channel straight down: how makers of MOSFETs write most of their models.
#[derive(Clone, Debug)]
pub struct VdmosModel {
    sign: f64,
    pub rg: f64,
    pub rd: f64,
    pub rs: f64,
    pub rds: f64,
    pub rb: f64,
    vto: f64,
    kp: f64,
    lambda: f64,
    triode: f64,
    /// How softly it starts below the threshold.
    soft: f64,
    cgs: f64,
    cgd: [f64; 2],
    a: f64,
}

impl VdmosModel {
    pub fn new(p: &Params, celsius: f64) -> Result<VdmosModel, String> {
        let heat = Heat::new(celsius, p);
        let sign = if p.opt("pchan").is_some() { -1.0 } else { 1.0 };
        let _ = p.opt("nchan");
        let dt = heat.t - heat.tnom;
        let most = p.get("cgdmax", 0.0);
        Ok(VdmosModel {
            sign,
            rg: p.get("rg", 0.0).max(0.0),
            rd: p.get("rd", 0.0).max(0.0) * heat.ratio().powf(p.get("texp0", 0.0)),
            rs: p.get("rs", 0.0).max(0.0) * (1.0 + p.get("trs1", 0.0) * dt + p.get("trs2", 0.0) * dt * dt),
            rds: p.get("rds", 0.0).max(0.0),
            rb: p.get("rb", 0.0).max(0.0),
            vto: p.any(&["vto", "vth0", "vt0"], 0.0) * sign - p.get("tcvth", 0.0) * dt,
            kp: p.get("kp", 1.0) * heat.ratio().powf(p.any(&["bex", "mu"], -1.5)),
            lambda: p.get("lambda", 0.0),
            triode: p.get("mtriode", 1.0),
            soft: p.any(&["subslope", "ksubthres"], 0.0).max(0.0) * (1.0 + p.get("tksubthres1", 0.0) * dt + p.get("tksubthres2", 0.0) * dt * dt),
            cgs: p.get("cgs", 0.0),
            cgd: [p.get("cgdmin", 0.0).min(most), most],
            a: p.get("a", 1.0).max(1e-3),
        })
    }

    /// Its diode from source to drain, which has names of its own.
    pub fn body(p: &Params) -> Params {
        p.with(&[("is", "is"), ("n", "n"), ("bv", "bv"), ("ibv", "ibv"), ("nbv", "nbv"), ("cjo", "cjo"), ("cj0", "cj0"), ("vj", "vj"), ("m", "m"), ("fc", "fc"), ("tt", "tt"), ("eg", "eg"), ("xti", "xti"), ("tnom", "tnom")])
    }

    /// 1 for an N channel, -1 for a P channel.
    pub fn sign(&self) -> f64 {
        self.sign
    }

    /// So many of them side by side.
    pub fn times(mut self, n: f64) -> VdmosModel {
        self.kp *= n;
        self.cgs *= n;
        self.cgd = self.cgd.map(|c| c * n);
        self
    }

    fn current(&self, vgs: D<2>, vds: D<2>) -> D<2> {
        let mut over = vgs - self.vto;
        if self.soft > 0.0 {
            over = if over.v > 40.0 * self.soft { over } else { ((over / self.soft).exp() + 1.0).ln() * self.soft };
        }
        if over.v <= 0.0 {
            return num(0.0);
        }
        let beta = (vds * self.lambda + 1.0) * self.kp;
        let x = vds * self.triode;
        if over.v <= x.v { beta * over * over * 0.5 } else { beta * x * (over - x * 0.5) }
    }

    /// Gate to drain: much when the gate is above the drain, and little when far below.
    fn charge(&self, v: D<1>) -> D<1> {
        let s = (self.cgd[1] - self.cgd[0]) / (1.0 + std::f64::consts::FRAC_PI_2);
        let y = self.cgd[1] - s;
        let x = v * self.a;
        let bent = if v.v > 0.0 { x.with(x.v + (-2.0 * x.v).exp().ln_1p() - std::f64::consts::LN_2, x.v.tanh()) } else { x * x.atan() - (x * x + 1.0).ln() * 0.5 };
        bent * (s / self.a) + v * y
    }
}

pub struct Vdmos {
    m: VdmosModel,
    b: Block,
    old: [usize; 2],
    charges: [usize; 2],
}

impl Vdmos {
    /// `nodes`: drain, gate and source behind their resistances.
    pub fn new(m: VdmosModel, p: &mut Pattern, s: &mut States, nodes: [usize; 3]) -> Vdmos {
        Vdmos { m, b: Block::new(p, &nodes), old: [s.other(), s.other()], charges: [s.charge(), s.charge()] }
    }
}

impl Device for Vdmos {
    fn load(&mut self, cx: &mut Load) {
        let (b, m) = (&self.b, &self.m);
        let (vgs, vds) = (m.sign * cx.volts(b, G, SO), m.sign * cx.volts(b, DR, SO));
        let (vgs, vds) = hold(cx, self.old, m.vto, vgs, vds);
        let back = vds < 0.0;
        let (d, s, gs, ds) = if back { (SO, DR, vgs - vds, -vds) } else { (DR, SO, vgs, vds) };
        let i = m.current(var(gs, 0), var(ds, 1)) + var::<2>(ds, 1) * (GMIN + cx.gmin);
        cx.flow(b, d, s, i.signed(m.sign), [(G, s), (d, s)], [m.sign * gs, m.sign * ds]);
        let vgd = vgs - vds;
        cx.store(b, G, SO, self.charges[0], D { v: m.sign * m.cgs * vgs, d: [m.cgs] }, [(G, SO)], [m.sign * vgs]);
        cx.store(b, G, DR, self.charges[1], m.charge(var(vgd, 0)).signed(m.sign), [(G, DR)], [m.sign * vgd]);
    }
}

// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct JfetModel {
    sign: f64,
    pub rd: f64,
    pub rs: f64,
    vto: f64,
    beta: f64,
    lambda: f64,
    is: f64,
    nvt: f64,
    isr: f64,
    nrvt: f64,
    pb: f64,
    m: f64,
    cgs: Depletion,
    cgd: Depletion,
}

impl JfetModel {
    pub fn new(p: &Params, kind: &str, celsius: f64) -> Result<JfetModel, String> {
        let heat = Heat::new(celsius, p);
        if p.get("level", 1.0) != 1.0 {
            return Err(format!("the model {} has LEVEL={}. Electura calculates junction FETs of level 1", p.name, p.get("level", 1.0)));
        }
        let dt = heat.t - heat.tnom;
        let m = p.get("m", 0.5);
        let (pb, c) = heat.junction(p.get("pb", 1.0), m);
        let fc = p.get("fc", 0.5);
        let (eg, xti) = (1.11, p.get("xti", 0.0));
        let (n, nr) = (p.get("n", 1.0), p.get("nr", 2.0));
        Ok(JfetModel {
            sign: if kind == "pjf" { -1.0 } else { 1.0 },
            rd: p.get("rd", 0.0).max(0.0),
            rs: p.get("rs", 0.0).max(0.0),
            vto: p.any(&["vto", "vt0"], -2.0) + p.get("vtotc", 0.0) * dt,
            beta: p.get("beta", 1e-4) * 1.01f64.powf(p.get("betatce", 0.0) * dt),
            lambda: p.get("lambda", 0.0),
            is: p.get("is", 1e-14) * heat.current(eg, xti).exp(),
            nvt: n * heat.vt,
            isr: p.get("isr", 0.0) * (heat.current(eg, xti) / nr).exp(),
            nrvt: nr * heat.vt,
            pb,
            m,
            cgs: Depletion::new(p.get("cgs", 0.0) * c, pb, m, fc),
            cgd: Depletion::new(p.get("cgd", 0.0) * c, pb, m, fc),
        })
    }
}

pub struct Jfet {
    m: JfetModel,
    area: f64,
    b: Block,
    charges: [usize; 2],
    junctions: [usize; 2],
}

impl Jfet {
    /// `nodes`: drain, gate and source behind their resistances.
    pub fn new(m: JfetModel, area: f64, p: &mut Pattern, s: &mut States, nodes: [usize; 3]) -> Jfet {
        Jfet { m, area, b: Block::new(p, &nodes), charges: [s.charge(), s.charge()], junctions: [s.other(), s.other()] }
    }
}

impl Device for Jfet {
    fn load(&mut self, cx: &mut Load) {
        let (b, m, area) = (&self.b, &self.m, self.area);
        let (mut vgs, mut vgd) = (m.sign * cx.volts(b, G, SO), m.sign * cx.volts(b, G, DR));
        if cx.first {
            (vgs, vgd) = (-1.0, -1.0);
        } else {
            let critical = critical(m.nvt, m.is * area);
            let (a, held) = hold_junction(vgs, cx.now[self.junctions[0]], m.nvt, critical);
            let (d, held2) = hold_junction(vgd, cx.now[self.junctions[1]], m.nvt, critical);
            let (new_a, new_d) = (hold_gate(a, cx.now[self.junctions[0]], m.vto), hold_gate(d, cx.now[self.junctions[1]], m.vto));
            cx.held |= held || held2 || (new_a - a).abs() > 1e-6 || (new_d - d).abs() > 1e-6;
            (vgs, vgd) = (new_a, new_d);
        }
        cx.now[self.junctions[0]] = vgs;
        cx.now[self.junctions[1]] = vgd;
        for (k, (v, to, c)) in [(vgs, SO, &m.cgs), (vgd, DR, &m.cgd)].into_iter().enumerate() {
            let d = var::<1>(v, 0);
            let mut i = junction(d, m.is * area, m.nvt) + d * (GMIN + cx.gmin);
            if m.isr > 0.0 {
                let open = 1.0 - d / m.pb;
                i = i + junction(d, m.isr * area, m.nrvt) * (open * open + 0.005).pow(m.m / 2.0);
            }
            cx.flow(b, G, to, i.signed(m.sign), [(G, to)], [m.sign * v]);
            cx.store(b, G, to, self.charges[k], (c.charge(d) * area).signed(m.sign), [(G, to)], [m.sign * v]);
        }
        let vds = vgs - vgd;
        let (d, s, gs, ds) = if vds < 0.0 { (SO, DR, vgd, -vds) } else { (DR, SO, vgs, vds) };
        let (over, x) = (var::<2>(gs, 0) - m.vto, var::<2>(ds, 1));
        let i = if over.v <= 0.0 { num(0.0) } else {
            let beta = (x * m.lambda + 1.0) * (m.beta * area);
            if over.v <= ds { beta * over * over } else { beta * x * (over * 2.0 - x) }
        };
        cx.flow(b, d, s, i.signed(m.sign), [(G, s), (d, s)], [m.sign * gs, m.sign * ds]);
    }
}

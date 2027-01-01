//! Circuits whose answer is known from a formula.

mod common;
use common::*;
use electura_spice::matrix::Complex;
use std::f64::consts::TAU;

#[test]
fn a_divider_and_a_bridge() {
    let mut s = solver("V1 in 0 10\nR1 in out 1k\nR2 out 0 3k\nI1 0 x 2m\nR3 x 0 1k");
    s.point().unwrap();
    near(read(&s, "out"), 7.5, 1e-6, "divider");
    near(read(&s, "i(v1)"), -0.0025, 1e-6, "its current");
    near(read(&s, "x"), 2.0, 1e-6, "a current into a resistor");
}

#[test]
fn rc_charges_as_it_should() {
    let (t, v) = over_time("V1 in 0 5\nR1 in out 10k\nC1 out 0 1u", 50e-3, 50e-6, true, &["out"]);
    for k in 1..10 {
        let when = f64::from(k) * 5e-3;
        near(at(&t, &v[0], when), 5.0 * (1.0 - (-when / 10e-3f64).exp()), 1e-3, "RC");
    }
    assert!(v[0][0].abs() < 1e-3);
}

#[test]
fn rlc_rings_at_its_frequency() {
    // 10 Ω, 1 mH, 100 nF: 15.9 kHz, each swing smaller by the same factor.
    let (r, l, c) = (10.0, 1e-3, 100e-9f64);
    let (t, v) = over_time(&format!("V1 in 0 PULSE(0 1 0 1n 1n 1 2)\nR1 in a {r}\nL1 a out {l}\nC1 out 0 {c}"), 400e-6, 0.4e-6, false, &["out"]);
    let (damp, w) = (r / 2.0 / l, (1.0 / l / c - (r / 2.0 / l).powi(2)).sqrt());
    for k in 1..40 {
        let when = f64::from(k) * 10e-6;
        let truth = 1.0 - (-damp * when).exp() * ((w * when).cos() + damp / w * (w * when).sin());
        assert!((at(&t, &v[0], when) - truth).abs() < 0.01, "at {when}: {} and not {truth}", at(&t, &v[0], when));
    }
    let up = rises(&t, &v[0], 1.0);
    near(1.0 / (up[3] - up[2]), w / TAU, 2e-3, "its frequency");
}

#[test]
fn rc_falls_off_in_the_frequency_response() {
    let mut s = solver("V1 in 0 0 AC 1\nR1 in out 1k\nC1 out 0 100n\nL1 in b 1m\nR2 b 0 50");
    s.point().unwrap();
    let (out, b) = (place(&s, "out"), place(&s, "b"));
    let mut small = s.small();
    let mut x = vec![Complex::default(); s.x.len()];
    for f in [10.0, 1591.549, 1e5] {
        small.at(f, &mut x).unwrap();
        let wrc = TAU * f * 1e3 * 100e-9;
        near(x[out].re.hypot(x[out].im), 1.0 / (1.0 + wrc * wrc).sqrt(), 1e-5, "RC");
        near(x[out].im.atan2(x[out].re), -wrc.atan(), 1e-5, "its phase");
        let wl = TAU * f * 1e-3 / 50.0;
        near(x[b].re.hypot(x[b].im), 1.0 / (1.0 + wl * wl).sqrt(), 1e-5, "LR");
    }
}

#[test]
fn a_diode_follows_its_formula() {
    let mut s = solver("I1 0 a 1m\nD1 a 0 DX\n.model DX D(IS=1e-14 N=1)");
    s.point().unwrap();
    near(read(&s, "a"), 0.025865 * (1e-3f64 / 1e-14 + 1.0).ln(), 1e-4, "its voltage");
    let mut s = solver("V1 in 0 12\nR1 in a 1k\nD1 0 a DZ\n.model DZ D(IS=1e-14 BV=5.1 IBV=5m)");
    s.point().unwrap();
    near(read(&s, "a"), 5.1, 0.01, "a Zener diode");
}

#[test]
fn a_rectifier_gives_the_peak_less_two_diodes() {
    let text = "V1 a b SIN(0 10 50)\nD1 a p DX\nD2 b p DX\nD3 0 a DX\nD4 0 b DX\nC1 p 0 1000u\nR1 p 0 1k\n.model DX D(IS=1e-9 N=1.5 RS=0.05)";
    let (t, v) = over_time(text, 0.1, 50e-6, true, &["p"]);
    let last: Vec<f64> = t.iter().zip(&v[0]).filter(|(t, _)| **t > 0.08).map(|x| *x.1).collect();
    let (low, high) = (last.iter().copied().fold(f64::MAX, f64::min), last.iter().copied().fold(0.0, f64::max));
    assert!(high < 9.0 && high > 8.2, "{high}");
    // What the load takes between two peaks; the diodes fill up again a little before the next one.
    let most = high / 1e3 * 0.01 / 1000e-6;
    assert!((0.75 * most..most).contains(&(high - low)), "the ripple: {}", high - low);
}

#[test]
fn an_amplifier_stage_amplifies() {
    let text = "VCC cc 0 12\nVIN in 0 0 AC 1\nC1 in b 10u\nR1 cc b 82k\nR2 b 0 15k\nRC cc c 3.9k\nRE e 0 1k\nCE e 0 1000u\nQ1 c b e NX\n.model NX NPN(IS=1e-14 BF=200)";
    let mut s = solver(text);
    s.point().unwrap();
    let ic = (12.0 - read(&s, "c")) / 3900.0;
    // By hand: 1.86 V at the base behind 12.7 kΩ.
    let vbe = 0.025865 * (ic / 1e-14f64).ln();
    near(ic, (12.0 * 15.0 / 97.0 - vbe) / (1000.0 * 201.0 / 200.0 + 12680.0 / 200.0), 5e-3, "its current");
    let c = place(&s, "c");
    let mut small = s.small();
    let mut x = vec![Complex::default(); s.x.len()];
    small.at(1000.0, &mut x).unwrap();
    near(-x[c].re, ic / 0.025865 * 3900.0, 0.01, "its gain");
}

#[test]
fn an_operational_amplifier_of_formulas() {
    // Ten times, turned over.
    let text = "VIN in 0 0.1\nR1 in n 1k\nR2 n out 10k\nE1 out 0 VALUE={LIMIT(1e5*V(0,n),-12,12)}";
    let mut s = solver(text);
    s.point().unwrap();
    near(read(&s, "out"), -1.0, 1e-3, "ten times");
}

#[test]
fn oscillators_keep_time() {
    // A comparator with hysteresis and RC: T = 2RC ln(3) with two equal resistors.
    let text = "E1 out 0 VALUE={5*tanh(1e4*V(p,n))}\nR1 out p 10k\nR2 p 0 10k\nCP p 0 1p\nR3 out n 10k\nC1 n 0 100n IC=0.1";
    let (t, v) = over_time(text, 20e-3, 20e-6, true, &["n"]);
    let up = rises(&t, &v[0], 0.0);
    near(up[up.len() - 1] - up[up.len() - 2], 2.0 * 1e-3 * 3f64.ln(), 5e-3, "an RC oscillator");
    // And two transistors that switch each other: T = 2 · 0.69 · RC.
    let text = "VCC cc 0 5\nRC1 cc c1 1k\nRC2 cc c2 1k\nRB1 cc b1 47k\nRB2 cc b2 48k\nC1 c1 b2 100n\nC2 c2 b1 100n\nQ1 c1 b1 0 NX\nQ2 c2 b2 0 NX\n.model NX NPN(IS=1e-14 BF=200 CJE=10p CJC=5p TF=0.3n)";
    let (t, v) = over_time(text, 60e-3, 60e-6, true, &["c1"]);
    let up = rises(&t, &v[0], 2.5);
    let period = up[up.len() - 1] - up[up.len() - 2];
    near(period, 0.69 * 95e3 * 100e-9 * ((5.0 - 0.05 + 4.3) / (5.0 - 0.65) / 2.0f64).ln().mul_add(1.0 / 2f64.ln(), 1.0), 0.05, "two transistors");
}

#[test]
fn a_transformer_and_a_switch() {
    let text = "V1 in 0 SIN(0 10 1k)\nR1 in a 0.1\nL1 a 0 100m\nL2 b 0 1m\nK1 L1 L2 0.9999\nR2 b 0 100";
    let (_, v) = over_time(text, 5e-3, 5e-6, false, &["b"]);
    near(v[0].iter().copied().fold(0.0, f64::max), 1.0, 0.01, "ten to one");
    let text = "V1 in 0 5\nR1 in a 1k\nS1 a 0 c 0 SX\nVC c 0 PULSE(0 2 1m 1m 1m 1m 4m)\n.model SX SW(VT=1 VH=0.2 RON=1 ROFF=1G)";
    let (t, v) = over_time(text, 4e-3, 10e-6, false, &["a"]);
    let falls: Vec<f64> = v[0].iter().map(|x| -x).collect();
    near(rises(&t, &falls, -2.5)[0], 1.6e-3, 1e-3, "it closes at 1.2 V");
    near(rises(&t, &v[0], 2.5)[0], 3.6e-3, 1e-3, "and opens at 0.8 V");
}

#[test]
fn what_has_no_answer_says_where() {
    use electura_spice::solve::Trouble;
    let mut s = solver("V1 a 0 5\nV2 a 0 6\nR1 a 0 1k");
    let Err(Trouble::Stuck(i)) = s.point() else { panic!() };
    assert!(["v1", "v2", "a"].contains(&s.c.unknowns[i].as_str()));
    // A net in the air and two coils side by side do have one.
    let mut s = solver("V1 a 0 5\nR1 a b 1k\nL1 b 0 1m\nL2 b 0 1m\nC1 x a 1n");
    s.point().unwrap();
    near(read(&s, "i(l1)") + read(&s, "i(l2)"), 5e-3, 1e-6, "two coils");
}

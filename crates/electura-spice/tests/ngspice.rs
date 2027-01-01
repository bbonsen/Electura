//! The same circuits in Electura and in ngspice. They need KiCad on this machine:
//! `cargo test -p electura-spice --test ngspice -- --ignored`.

#![cfg(unix)]

mod common;
#[path = "common/ngspice.rs"]
mod ngspice;
#[path = "common/bench.rs"]
mod bench;

use common::*;
use electura_spice::matrix::Complex;
use ngspice::judge;

/// Models that differ from each other, with every effect that is calculated.
const MODELS: &str = "
.model D1 D(IS=2.5n N=1.75 RS=0.57 BV=75 IBV=1u CJO=4p M=0.33 VJ=0.75 TT=6n)
.model D2 D(IS=1e-7 N=1.05 RS=0.04 EG=0.69 XTI=2 CJO=110p M=0.4 VJ=0.35 BV=40 IBV=100u)
.model D3 D(IS=1e-12 N=1.3 ISR=1n NR=2 IKF=20m RS=0.3 CJO=20p)
.model Q1 NPN(IS=1.4e-14 BF=255 VAF=74 IKF=0.28 ISE=1.4e-14 NE=1.3 BR=6 NR=1 VAR=15 IKR=0.5 ISC=1e-12 NC=1.8 RB=10 RC=1 RE=0.2 CJE=22p VJE=0.75 MJE=0.38 CJC=7.3p VJC=0.75 MJC=0.34 XCJC=0.6 TF=0.41n XTF=3 VTF=1.7 ITF=0.6 TR=47n XTB=1.5)
.model Q2 PNP(IS=6.5e-16 BF=230 VAF=115 IKF=1.1 ISE=5e-14 NE=1.8 BR=3 RB=12 RBM=2 IRB=1m RC=0.7 RE=0.1 CJE=20p CJC=15p TF=0.6n TR=20n CJS=3p SUBS=1)
.model M1 NMOS(LEVEL=1 VTO=1.2 KP=40u GAMMA=0.5 PHI=0.65 LAMBDA=0.02 TOX=50n CGSO=0.3n CGDO=0.3n CGBO=0.2n CBD=20f CBS=20f RD=5 RS=5)
.model M2 PMOS(LEVEL=1 VTO=-1.1 KP=15u GAMMA=0.6 PHI=0.6 LAMBDA=0.03 TOX=50n CGSO=0.3n CGDO=0.3n CBD=25f CBS=25f)
.model M3 NMOS(LEVEL=3 VTO=3.2 TOX=100n UO=600 THETA=0.05 PHI=0.6 GAMMA=0.2 KP=20u ETA=0.01 KAPPA=0.3 VMAX=2e5 NSUB=1e15 XJ=0.3u RD=0.01 RS=0.02 IS=1e-12 CGSO=1n CGDO=0.4n CBD=500p)
.model M4 NMOS(LEVEL=3 VTO=2 TOX=80n UO=500 THETA=0.1 KAPPA=0.2 NSUB=5e15 NFS=1e11 DELTA=0.1)
.model V1 VDMOS(NCHAN RG=3 VTO=3 KP=20 LAMBDA=0.01 RD=10m RS=8m CGDMAX=1.2n CGDMIN=40p A=0.4 CGS=0.9n CJO=0.6n M=0.5 VJ=0.8 IS=1p N=1.1 RB=12m BV=60 IBV=250u TT=50n MTRIODE=1.2)
.model V2 VDMOS(PCHAN RG=5 VTO=-2.5 KP=9 LAMBDA=0.02 RD=30m RS=20m CGDMAX=0.8n CGDMIN=50p A=0.5 CGS=0.7n CJO=0.4n IS=2p RB=20m KSUBTHRES=0.1 RDS=10Meg)
.model J1 NJF(BETA=1.3m VTO=-3 LAMBDA=2m RD=1 RS=1 CGS=4p CGD=1.6p PB=1 IS=34f)
.model J2 PJF(BETA=1m VTO=2 LAMBDA=5m CGS=5p CGD=3p)
.model SX SW(VT=1 VH=0.2 RON=1 ROFF=1Meg)
";

/// The circuit without its models.
fn first(text: &str) -> &str {
    text.split(MODELS).next().unwrap_or(text)
}

/// Compare two rows of values: each within a part of the largest of them all, or of itself.
fn alike(what: &str, ours: &[f64], theirs: &[f64], part: f64) {
    let largest = theirs.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    for (i, (a, b)) in ours.iter().zip(theirs).enumerate() {
        assert!((a - b).abs() <= part * largest.max(1e-15), "{what}, value {i}: {a} and not {b} (largest {largest})");
    }
}

/// Settled values of several circuits. Each value within 1 % of itself, or of a thousandth of a volt.
#[test]
#[ignore = "needs the ngspice of KiCad"]
fn settled() {
    let circuits: &[(&str, &[&str])] = &[
        ("V1 in 0 5\nR1 in a 1k\nD1 a 0 D1\nR2 in b 100\nD2 b 0 D2\nR3 in c 10k\nD3 c 0 D3\nR4 in d 47\nD4 d 0 D3", &["a", "b", "c", "d"]),
        ("V1 in 0 90\nR1 in a 10k\nD1 0 a D1\nR2 in b 10k\nD2 0 b D2", &["a", "b"]),
        ("V1 cc 0 12\nR1 cc b 100k\nR2 b 0 22k\nR3 cc c 2.2k\nR4 e 0 1k\nQ1 c b e Q1", &["b", "c", "e"]),
        ("V1 cc 0 5\nR1 cc b 2k\nR3 cc c 47\nQ1 c b 0 Q1\nR5 e 0 100\nQ2 0 b2 e2 Q2\nR6 b2 0 10k\nR7 cc e2 100", &["b", "c", "e2", "b2"]),
        ("V1 cc 0 9\nR1 cc c 1k\nR2 c b 100k\nQ1 c b 0 Q1\nQ2 x c cc Q2\nR3 x 0 150", &["b", "c", "x"]),
        ("V1 b 0 0.7\nV2 c 0 -1\nR1 c d 100\nQ1 d b 0 Q1", &["d", "i(v1)", "i(v2)"]),
        ("V1 d 0 5\nV2 g 0 3\nR1 d x 10k\nM1 x g 0 0 M1 W=20u L=2u\nR2 d y 10k\nM2 y g d d M2 W=20u L=2u\nR3 y 0 20k", &["x", "y"]),
        ("V1 d 0 5\nR1 d o 100k\nM1 o o s 0 M1 W=10u L=5u\nR2 s 0 20k", &["o", "s"]),
        ("V1 d 0 12\nV2 g 0 6\nR1 d x 10\nM1 x g 0 0 M3 W=0.5 L=2u", &["x", "i(v1)"]),
        ("V1 d 0 12\nV2 g 0 4\nR1 d x 10k\nM1 x g s 0 M3 W=100u L=3u\nR2 s 0 100\nV3 g2 0 1.9\nR3 d y 100k\nM2 y g2 0 0 M4 W=100u L=10u\nR4 d z 10k\nM3 z g 0 0 M4 W=100u L=10u", &["x", "s", "y", "z"]),
        ("V1 d 0 12\nV2 g 0 4.5\nR1 d x 1\nM1 x g 0 V1\nR2 d y 100\nV3 g3 0 9\nM2 y2 g3 d V2\nR3 y2 0 10\nM3 0 0 z V1\nR4 d z 10", &["x", "y2", "z"]),
        ("V1 d 0 12\nV2 g 0 2.3\nR1 d x 100\nM1 x g2 d V2\nV3 g2 0 9.6\nR9 x 0 1k", &["x"]),
        ("V1 d 0 15\nR1 d x 1k\nJ1 x 0 s J1\nR2 s 0 470\nJ2 y g2 d J2\nV2 g2 0 15.5\nR3 y 0 1k", &["x", "s", "y"]),
        ("V1 a 0 3\nE1 b 0 a 0 2\nG1 0 c a 0 1m\nR1 c 0 1k\nF1 0 d V1 2\nR2 a 0 1k\nR3 d 0 1k\nH1 e 0 V1 100\nB1 f 0 V={V(a)*V(b)+sin(V(c))}\nR4 f 0 1k", &["b", "c", "d", "e", "f"]),
    ];
    let j = judge();
    for (text, names) in circuits {
        let text = format!("{text}{MODELS}");
        let mut s = solver(&text);
        s.point().unwrap_or_else(|e| panic!("{e:?} in {}", first(&text)));
        let theirs = j.run(&text, "op", names).unwrap();
        for (n, t) in names.iter().zip(theirs) {
            let (a, b) = (read(&s, n), t[0][0]);
            let least = if n.starts_with("i(") { 1e-9 } else { 1e-3 };
            println!("{n}: {a:.6} {b:.6} ({:+.3} %)", 100.0 * (a - b) / b.abs().max(least));
            assert!((a - b).abs() <= 0.01 * b.abs().max(least), "{n}: {a} and not {b} in {}", first(&text));
        }
    }
}

/// The gain over the frequency.
#[test]
#[ignore = "needs the ngspice of KiCad"]
fn frequency_response() {
    let circuits: &[(&str, &[&str])] = &[
        ("V1 in 0 1 AC 1\nR1 in a 1k\nC1 a 0 10n\nL1 a b 10m\nR2 b 0 50", &["a", "b"]),
        ("V1 cc 0 12\nVIN in 0 0 AC 1\nC1 in b 1u\nR1 cc b 100k\nR2 b 0 22k\nR3 cc c 2.2k\nR4 e 0 1k\nC2 e 0 100u\nQ1 c b e Q1", &["c", "e"]),
        ("V1 cc 0 12\nVIN in 0 11.3 AC 1\nR1 in b 1k\nQ1 c b cc Q2\nR3 c 0 100", &["c", "b"]),
        ("V1 d 0 12\nV2 g 0 3.6 AC 1\nR0 g g1 50\nR1 d x 10\nM1 x g1 0 V1", &["x", "g1"]),
        ("V1 d 0 5\nV2 g 0 2 AC 1\nR0 g g1 10k\nR1 d x 20k\nM1 x g1 0 0 M1 W=20u L=2u\nM2 y g1 d d M2 W=20u L=2u\nR2 y 0 20k", &["x", "y"]),
        ("V1 d 0 15\nV2 g 0 0 AC 1\nR0 g g1 100k\nR1 d x 1k\nJ1 x g1 s J1\nR2 s 0 470", &["x", "s"]),
        ("V1 in 0 0.6 AC 1\nR1 in a 100\nD1 a 0 D3\nV2 in2 0 -5 AC 1\nR2 in2 b 10k\nD2 b 0 D2", &["a", "b"]),
        ("V1 in 0 0 AC 1\nR1 in a 10\nL1 a 0 1m\nL2 b 0 4m\nK1 L1 L2 0.95\nR2 b 0 1k\nC2 b 0 1n", &["a", "b"]),
    ];
    let j = judge();
    for (text, names) in circuits {
        let text = format!("{text}{MODELS}");
        let mut s = solver(&text);
        s.point().unwrap();
        let mut all = names.to_vec();
        all.push("frequency");
        let theirs = j.run(&text, "ac dec 5 10 100meg", &all).unwrap();
        let mut small = s.small();
        let mut x = vec![Complex::default(); s.x.len()];
        for (k, f) in theirs[names.len()].iter().enumerate() {
            small.at(f[0], &mut x).unwrap();
            for (n, t) in names.iter().zip(&theirs) {
                let (a, [re, im]) = (x[place(&s, n)], t[k]);
                let (off, size) = ((a.re - re).hypot(a.im - im), re.hypot(im));
                assert!(off <= 0.01 * size.max(1e-5), "{n} at {} Hz: {a:?} and not {re} {im} in {}", f[0], first(&text));
            }
        }
    }
}

/// Signals over time, compared at many moments.
#[test]
#[ignore = "needs the ngspice of KiCad"]
fn over_time_too() {
    // Circuit, length, longest step, signals, and how far off they may be, as a part of the largest value.
    let circuits: &[(&str, f64, f64, &[&str], f64)] = &[
        ("V1 in 0 SIN(0 10 50)\nR1 in a 1\nD1 a b D1\nC1 b 0 100u\nR2 b 0 1k", 60e-3, 50e-6, &["b"], 0.01),
        ("V1 a b SIN(0 10 50)\nD1 a p D2\nD2 b p D2\nD3 0 a D2\nD4 0 b D2\nC1 p 0 470u\nR1 p 0 100\nRX a 0 1Meg", 60e-3, 50e-6, &["p"], 0.01),
        ("V1 cc 0 5\nV2 in 0 PULSE(0 5 1u 10n 10n 2u 5u)\nR1 in b 1k\nR2 cc c 1k\nQ1 c b 0 Q1\nCL c 0 10p", 10e-6, 10e-9, &["c", "b"], 0.01),
        ("V1 d 0 12\nV2 in 0 PULSE(0 10 1u 10n 10n 2u 5u)\nR1 in g 47\nL1 d y 10u\nR2 y x 10\nM1 x g 0 V1\nD1 x d D2", 10e-6, 5e-9, &["g"], 0.01),
        ("V1 d 0 5\nV2 in 0 PULSE(0 5 10n 1n 1n 50n 100n)\nM1 o in 0 0 M1 W=10u L=2u\nM2 o in d d M2 W=25u L=2u\nC1 o 0 0.2p", 200e-9, 0.2e-9, &["o"], 0.015),
        ("V1 cc 0 9\nVIN in 0 SIN(0 0.02 1k)\nC1 in b 1u\nR1 cc b 100k\nR2 b 0 22k\nR3 cc c 2.2k\nR4 e 0 1k\nC2 e 0 100u\nQ1 c b e Q1", 5e-3, 5e-6, &["c", "e"], 0.01),
        ("V1 in 0 EXP(0 5 1u 2u 10u 1u)\nR1 in a 100\nL1 a b 100u\nC1 b 0 10n\nR2 b 0 1k", 30e-6, 30e-9, &["a", "b"], 0.01),
        ("V1 in 0 PWL(0 0 1m 5 2m 5 3m -5)\nR1 in a 1k\nJ1 a 0 s J1\nR2 s 0 1k\nC1 a 0 10n", 4e-3, 4e-6, &["a", "s"], 0.01),
        ("V1 in 0 SIN(0 5 1k)\nR1 in a 10\nL1 a 0 10m\nL2 b 0 40m\nK1 L1 L2 0.98\nD1 b c D1\nC2 c 0 1u\nR2 c 0 10k\nR3 b 0 500", 5e-3, 5e-6, &["c", "b"], 0.01),
    ];
    let j = judge();
    for (text, end, most, names, part) in circuits {
        let text = format!("{text}{MODELS}.options reltol=1e-5\n");
        let (t, ours) = over_time(&text.replace(".options reltol=1e-5\n", ""), *end, *most, false, names);
        let mut all = names.to_vec();
        all.push("time");
        let theirs = j.run(&text, &format!("tran {most} {end} 0 {most}"), &all).unwrap();
        let time: Vec<f64> = theirs[names.len()].iter().map(|v| v[0]).collect();
        for (k, n) in names.iter().enumerate() {
            let v: Vec<f64> = theirs[k].iter().map(|v| v[0]).collect();
            let (mut a, mut b) = (vec![], vec![]);
            for i in 1..400 {
                let when = end * f64::from(i) / 400.0;
                a.push(at(&t, &ours[k], when));
                b.push(at(&time, &v, when));
            }
            let worst = a.iter().zip(&b).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max) / b.iter().fold(0.0f64, |a, v| a.max(v.abs()));
            println!("{n}: {} steps, ngspice {}; worst {:.3} %  ({})", t.len(), time.len(), worst * 100.0, text.lines().next().unwrap());
            alike(&format!("{n} in {}", first(&text)), &a, &b, *part);
        }
    }
}

/// What is exported is calculated by ngspice as well, with the same result: schematics with typical
/// parts, and a maker's model.
#[test]
#[ignore = "needs the ngspice of KiCad"]
fn exported_circuits() {
    use bench::Bench;
    let j = judge();
    let export = |b: &Bench| {
        let n = b.plain().netlist();
        n.lines().filter(|l| ![".op", ".tran", ".dc", ".ac", ".end", ".temp"].contains(&l.split(' ').next().unwrap_or(""))).skip(1).collect::<Vec<_>>().join("\n")
    };
    let settled: &[(&str, &[(&str, f64)])] = &[
        ("R1 R 1k VCC OUT\nR2 R 2k OUT GND\nD1 LED LED GND A\nR3 R 330 VCC A\nD2 BZX84Cxx BZX84C5V1 GND - Z\nR4 R 1k HV Z\nD3 D 1N4148 GND B\nR5 R 1k VCC B", &[("R1.1", 5.0), ("R4.1", 15.0)]),
        ("Q1 2N3904 2N3904 E B C\nR1 R 100k VCC B\nR2 R 22k B GND\nR3 R 2.2k VCC C\nR4 R 1k E GND\nQ2 2N7002 2N7002 G GND D\nR5 R 100 VCC D\nR6 R 1k G GND", &[("R1.1", 12.0), ("R6.1", 3.0)]),
        ("U1 LM7805 LM7805 IN GND OUT\nR1 R 100 OUT GND\nU2 LM317_TO-220 LM317 ADJ O2 IN\nR2 R 240 O2 ADJ\nR3 R 720 ADJ GND\nU3 TL431_SOT-23 TL431 K REF GND\nR4 R 1k IN K\nR5 R 10k K REF\nR6 R 10k REF GND", &[("U1.1", 12.0)]),
        ("U1 LM358 LM358 OUT A GND VEE GND B B VCC\nR1 R 1k IN A\nR2 R 10k A OUT\nR3 R 10k OUT GND", &[("U1:3.8", 12.0), ("U1:3.4", -12.0), ("R1.1", 0.5)]),
    ];
    for (parts, sources) in settled {
        let mut b = Bench::new(parts);
        for (i, (at, v)) in sources.iter().enumerate() {
            b.steady(&format!("V{}", i + 1), at, *v);
        }
        let r = b.run();
        let run = b.plain();
        let nets = r["point"]["nets"].as_object().unwrap_or_else(|| panic!("{}", r["findings"]));
        let ours: Vec<(String, f64)> = nets.iter().filter(|n| *n.0 != "GND" && !n.0.starts_with("unconnected")).map(|(n, v)| {
            let i = electura_core::netlist::netlist(&b.project).nets.iter().position(|x| x.name == *n).unwrap();
            (format!("v({})", run.plan().nodes[i].to_lowercase()), v.as_f64().unwrap())
        }).collect();
        let names: Vec<&str> = ours.iter().map(|o| o.0.as_str()).collect();
        let theirs = j.run(&export(&b), "op", &names).unwrap_or_else(|e| panic!("{e}\n{}", run.netlist()));
        assert!(theirs.iter().all(|t| !t.is_empty()), "{}", j.said());
        for ((n, a), t) in ours.iter().zip(theirs) {
            println!("{n}: {a:.6} {:.6}", t[0][0]);
            assert!((a - t[0][0]).abs() <= 0.01 * t[0][0].abs().max(1e-2), "{n}: {a} and not {} in {parts}", t[0][0]);
        }
    }
    // The 555 over time: its frequency.
    let mut b = Bench::new("U1 NE555 NE555 GND CAP OUT VCC CV CAP DIS VCC\nR1 R 10k VCC DIS\nR2 R 10k DIS CAP\nC1 C 10n CAP GND\nC2 C 1n CV GND\nR3 R 1k OUT GND");
    b.steady("V1", "U1.8", 5.0).probe("p", "U1.3", false).time(2e-3, true);
    let ours = bench::measure(&b.run(), "p", "frequency");
    let v = j.run(&export(&b), "tran 1u 2m 0 1u uic", &["time", "v(out)"]).unwrap_or_else(|e| panic!("{e}"));
    let (t, v): (Vec<f64>, Vec<f64>) = (v[0].iter().map(|x| x[0]).collect(), v[1].iter().map(|x| x[0]).collect());
    let up = rises(&t, &v, 2.0);
    let theirs = (up.len() - 2) as f64 / (up[up.len() - 1] - up[1]);
    println!("555: {ours} Hz and {theirs} Hz");
    near(ours, theirs, 0.01, "555");
}

/// The same at other temperatures.
#[test]
#[ignore = "needs the ngspice of KiCad"]
fn hot_and_cold() {
    let circuit = "V1 cc 0 12\nR1 cc b 100k\nR2 b 0 22k\nR3 cc c 2.2k\nR4 e 0 1k\nQ1 c b e Q1\nR5 cc d 1k\nD1 d 0 D1\nR6 cc f 1k\nD2 f 0 D2\nV2 g 0 3\nR7 cc x 10k\nM1 x g 0 0 M1 W=20u L=2u\nR8 cc y 100\nV3 g3 0 3.6\nM2 y g3 0 V1\nR9 cc z 1k\nJ1 z 0 s J1\nR10 s 0 470\nQ2 0 b2 e2 Q2\nR11 b2 0 10k\nR12 cc e2 1k";
    let j = judge();
    for celsius in [-40.0, 85.0, 150.0] {
        let text = format!("{circuit}{MODELS}");
        let mut s = electura_spice::solve::Solver::new(electura_spice::Circuit::new(&electura_spice::deck::Deck::parse(&text).unwrap(), celsius).unwrap());
        s.point().unwrap();
        let names = ["b", "c", "e", "d", "f", "x", "y", "z", "s", "b2", "e2"];
        let theirs = j.run(&format!("{text}.options temp={celsius}\n"), "op", &names).unwrap();
        for (n, t) in names.iter().zip(theirs) {
            let (a, b) = (read(&s, n), t[0][0]);
            println!("{celsius} °C {n}: {a:.6} {b:.6}");
            assert!((a - b).abs() <= 0.01 * b.abs().max(1e-3), "{celsius} °C, {n}: {a} and not {b}");
        }
    }
}

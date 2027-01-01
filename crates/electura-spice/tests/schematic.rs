//! From a schematic to a result.

mod common;
#[path = "common/bench.rs"]
mod bench;

use bench::*;
use common::near;
use electura_core::job::Budget;
use electura_core::simulation::*;
use electura_spice::plan::Status;
use electura_spice::Supply;

const ASTABLE: &str = "
U1 NE555 NE555 GND CAP OUT VCC CV CAP DIS VCC
R1 R 1k VCC DIS
R2 R 47k DIS CAP
C1 C 10u CAP GND
C2 C 10n CV GND
R3 R 330 OUT LED
D1 LED LED GND LED";

fn codes(r: &serde_json::Value) -> Vec<String> {
    r["findings"].as_array().unwrap().iter().map(|f| f["code"].as_str().unwrap().to_string()).collect()
}

/// f = 1.44 / ((R1 + 2 R2) C1), and high for (R1 + R2) / (R1 + 2 R2) of the time.
#[test]
fn a_555_blinks_as_its_formula_says() {
    for (r1, r2, c, hz, length) in [("1k", "47k", "10u", 1.0 / (2f64.ln() * 95e3 * 10e-6), 5.0), ("10k", "10k", "10n", 1.0 / (2f64.ln() * 30e3 * 10e-9), 2e-3)] {
        let mut b = Bench::new(&ASTABLE.replace("1k", r1).replace("47k", r2).replace("10u", c));
        b.steady("V1", "U1.8", 5.0).probe("p", "U1.3", false).probe("i", "D1.2", true).time(length, true);
        let r = b.run();
        assert_eq!(codes(&r), Vec::<String>::new());
        near(measure(&r, "p", "frequency"), hz, 0.01, "frequency");
        let max = measure(&r, "p", "max");
        assert!(max > 3.0 && max < 4.2, "{max}");
        assert!(measure(&r, "i", "max") > 2e-3, "the LED is on");
    }
}

#[test]
fn a_divider_shows_volts_amperes_and_watts() {
    let mut b = Bench::new("R1 R 1k +9V OUT\nR2 R 2k OUT GND");
    b.steady("V1", "R1.1", 9.0);
    let r = b.run();
    near(volts(&r, "OUT"), 6.0, 1e-6, "volts");
    near(r["point"]["pins"]["/|R1|1"].as_f64().unwrap(), 3e-3, 1e-5, "into pin 1");
    near(r["point"]["pins"]["/|R1|2"].as_f64().unwrap(), -3e-3, 1e-5, "out of pin 2");
    near(r["point"]["power"]["R2"].as_f64().unwrap(), 18e-3, 1e-5, "power");
    near(r["point"]["probes"][0]["value"].as_f64().unwrap(), 3e-3, 1e-5, "from the source");
    assert_eq!(volts(&r, "GND"), 0.0);
}

#[test]
fn typical_circuits_work() {
    // An inverting amplifier of ten times.
    let mut b = Bench::new("U1 LM358 LM358 OUT A GND VEE GND B B VCC\nR1 R 1k IN A\nR2 R 10k A OUT\nR3 R 10k OUT GND");
    b.steady("V1", "U1:3.8", 12.0).steady("V2", "U1:3.4", -12.0).steady("V3", "R1.1", 0.5);
    near(volts(&b.run(), "OUT"), -5.0, 1e-3, "ten times");
    // More than the supply allows.
    b.sim().sources[2].wave = SimWave::Steady { value: -2.0 };
    let v = volts(&b.run(), "OUT");
    assert!(v > 9.0 && v < 12.0, "{v}");
    // Its bandwidth: 1 MHz over eleven.
    b.sim().run = SimRun { kind: SimKind::Frequency, frequency: Some(SimFrequency { from: 10.0, to: 1e7, per_decade: 20, input: "v3".into() }), ..Default::default() };
    b.sim().sources[2].wave = SimWave::Steady { value: 0.0 };
    let r = b.run();
    near(measure(&r, "net:OUT", "max"), 20.0, 1e-3, "20 dB");
    let gbw = b.start().plan().parts.iter().find(|p| p.reference == "U1").unwrap().settings.iter().find(|s| s.key == "bandwidth").unwrap().value.unwrap();
    near(measure(&r, "net:OUT", "upper"), gbw / 11.0, 0.03, "bandwidth");

    // A regulator, and an adjustable one: 1.25 (1 + 720/240) = 5.
    let mut b = Bench::new("U1 LM7805 LM7805 IN GND OUT\nR1 R 100 OUT GND\nU2 LM317_TO-220 LM317 ADJ O2 IN\nR2 R 240 O2 ADJ\nR3 R 720 ADJ GND");
    b.steady("V1", "U1.1", 12.0);
    let r = b.run();
    near(volts(&r, "OUT"), 5.0, 0.01, "7805");
    near(volts(&r, "O2"), 5.0, 0.01, "LM317");
    b.sim().sources[0].wave = SimWave::Steady { value: 5.0 };
    let v = volts(&b.run(), "OUT");
    assert!(v > 2.5 && v < 4.0, "too little to regulate: {v}");

    // A transistor that switches a lamp, and one MOSFET.
    let mut b = Bench::new("Q1 2N3904 2N3904 GND B C\nR1 R 1k ON B\nR2 R 470 VCC C\nQ2 2N7002 2N7002 ON GND D\nR3 R 470 VCC D");
    b.steady("V1", "R2.1", 5.0).steady("V2", "R1.1", 5.0);
    let r = b.run();
    assert!(volts(&r, "C") < 0.2 && volts(&r, "D") < 0.1, "{} {}", volts(&r, "C"), volts(&r, "D"));
}

#[test]
fn what_is_missing_is_said() {
    // Nothing but a part without a model.
    let mut b = Bench::new("U1 ATmega328P-P ATmega328P \nR1 R 1k VCC GND".lines().last().unwrap());
    b.part("K1", "R", "what", &["VCC", "GND"]);
    let r = b.run();
    assert_eq!(codes(&r), ["sim-no-source", "sim-no-model"]);
    assert!(r["failed"].as_str().unwrap().contains("Place a source"));
    assert_eq!(r["leftOut"], serde_json::json!(["K1"]));
    assert!(r["findings"][1]["message"].as_str().unwrap().contains("K1 (what)"), "{}", r["findings"]);
    // No ground.
    let mut b = Bench::new("R1 R 1k VCC OUT\nR2 R 1k OUT LOW");
    b.steady("V1", "R1.1", 5.0);
    let r = b.run();
    assert_eq!(codes(&r), ["sim-no-ground"]);
    assert!(r["failed"].as_str().unwrap().contains("GND symbol"));
    b.sim().run.ground = Some("LOW".into());
    near(volts(&b.run(), "OUT"), 2.5, 1e-6, "another net as ground");
    // A net called +5V that nothing supplies.
    let b = {
        let mut b = Bench::new("R1 R 1k +5V GND\nR2 R 1k IN GND");
        b.steady("V1", "R2.1", 1.0);
        b
    };
    let r = b.run();
    assert_eq!(codes(&r), ["sim-no-supply"]);
    assert_eq!(r["findings"][0]["fix"]["at"], "/|R1|1");
    assert_eq!(r["findings"][0]["fix"]["value"], 5.0);
    // Two sources on one net.
    let mut b = Bench::new("R1 R 1k A GND");
    b.steady("V1", "R1.1", 1.0).steady("V2", "R1.1", 2.0);
    let r = b.run();
    assert_eq!(codes(&r), ["sim-source-conflict"]);
    assert!(r["failed"].as_str().unwrap().contains("V1 and V2"));
    // A source on a pin that is gone.
    let mut b = Bench::new("R1 R 1k A GND");
    b.steady("V1", "R9.1", 1.0);
    assert!(codes(&b.run()).contains(&"sim-source".to_string()));
}

#[test]
fn a_property_can_be_the_source() {
    let mut b = Bench::new("J1 Conn_01x02 Power +5V GND\nR1 R 1k +5V GND");
    b.supplies.push(Supply { reference: "J1".into(), net: "+5V".into(), value: 5.0 });
    let r = b.run();
    assert_eq!(codes(&r), Vec::<String>::new());
    near(volts(&r, "+5V"), 5.0, 1e-9, "supply");
    // A source in its place wins.
    b.steady("V1", "R1.1", 3.0);
    near(volts(&b.run(), "+5V"), 3.0, 1e-9, "source");
}

#[test]
fn a_sweep_changes_one_thing() {
    let mut b = Bench::new("R1 R 1k IN OUT\nR2 R 1k OUT GND\nD1 D 1N4148 GND OUT");
    b.steady("V1", "R1.1", 0.0);
    b.sim().run = SimRun { kind: SimKind::Sweep, sweep: Some(SimSweep { what: "v1".into(), from: -5.0, to: 5.0, points: 101, log: false }), ..Default::default() };
    let r = b.run();
    near(measure(&r, "net:OUT", "min"), -2.5, 1e-3, "half of it");
    assert_eq!(r["x"]["values"].as_array().unwrap().len(), 101, "every value that was asked for");
    assert!(measure(&r, "net:OUT", "max") < 0.9);
    b.sim().run.sweep = Some(SimSweep { what: "/|R1".into(), from: 10.0, to: 1e6, points: 61, log: true });
    b.sim().sources[0].wave = SimWave::Steady { value: 0.4 };
    let r = b.run();
    assert_eq!(r["x"]["label"], "R1");
    assert_eq!(r["x"]["unit"], "Ω");
    near(measure(&r, "net:OUT", "min"), 0.4 / 1001.0, 1e-3, "1 MΩ");
}

/// Nothing drives the LED: what is left of the search is no voltage.
#[test]
fn a_net_that_nothing_drives_rests_at_nothing() {
    let mut b = Bench::new("R1 R 330 OUT A\nD1 LED red GND A\nR2 R 1k IN GND");
    b.steady("V1", "R2.1", 5.0);
    let r = b.run();
    assert!(volts(&r, "OUT").abs() < 1e-3, "{}", volts(&r, "OUT"));
}

/// A model of a maker, in the two forms it comes in.
#[test]
fn models_from_files() {
    let amp = "* Made for the tests\n* connections: non-inverting input\n*   | inverting input\n*   | | positive supply\n*   | | | negative supply\n*   | | | | output\n.subckt AMP 1 2 3 4 5\nE1 5 0 1 2 1e5\nR1 1 2 1meg\nR2 3 4 10k\n.ends\n";
    let mut b = Bench::new("U1 LM358 AMP OUT OUT IN GND IN2 O2 O2 VCC\nR1 R 1k IN GND\nR2 R 1k IN2 GND");
    b.sim().models.insert("AMP".into(), SimModel { file: "amp.lib".into(), text: amp.into() });
    b.steady("V1", "U1:3.8", 5.0).steady("V2", "R1.1", 1.0).steady("V3", "R2.1", 2.0);
    let run = b.start();
    let u1 = run.plan().parts.iter().find(|p| p.reference == "U1").unwrap();
    assert_eq!(u1.status, Status::Model, "{:?}", u1.why);
    let r = b.run();
    near(volts(&r, "OUT"), 1.0, 1e-4, "first amplifier");
    near(volts(&r, "O2"), 2.0, 1e-4, "second amplifier");
    // Pins that the file does not name are asked for; then they are given.
    let fet = ".subckt F 1 2 3\nS1 1 3 2 3 SX\n.model SX SW(VT=2 VH=0 RON=10 ROFF=1e9)\n.ends";
    let mut b = Bench::new("Q1 2N7002 X G GND D\nR1 R 990 VCC D\nR2 R 1k G GND");
    b.sim().models.insert("F".into(), SimModel { file: "f.lib".into(), text: fet.into() });
    b.prop("Q1", "model", "F").steady("V1", "R1.1", 5.0).steady("V2", "R2.1", 5.0);
    let r = b.run();
    assert_eq!(codes(&r), ["sim-no-model"]);
    assert!(r["findings"][0]["message"].as_str().unwrap().contains("which pin 1, 2 and 3 is"), "{}", r["findings"][0]["message"]);
    b.prop("Q1", "modelPins", "3=1, 1=2, 2=3");
    let r = b.run();
    assert_eq!(codes(&r), Vec::<String>::new());
    near(volts(&r, "D"), 0.05, 1e-3, "10 Ω");
    // A model that is a single device, and two files with the same names within.
    let mut b = Bench::new("D1 D DX GND A\nD2 D DY GND B\nR1 R 1k VCC A\nR2 R 1k VCC B");
    b.sim().models.insert("DX".into(), SimModel { file: "x.lib".into(), text: ".model DX D(IS=1e-14)".into() });
    b.sim().models.insert("DY".into(), SimModel { file: "y.lib".into(), text: ".model DX D(IS=1e-7)\n.subckt DY A K\nD1 A K DX\n.ends".into() });
    b.steady("V1", "R1.1", 5.0);
    let r = b.run();
    assert_eq!(codes(&r), Vec::<String>::new());
    assert!(volts(&r, "A") - volts(&r, "B") > 0.3);
    // One that is broken names the part and says why.
    b.sim().models.get_mut("DY").unwrap().text = ".subckt DY A K\nD1 A K NOWHERE\n.ends".into();
    let r = b.run();
    let m = r["findings"][0]["message"].as_str().unwrap();
    assert!(m.starts_with("D2 (DY) is left out") && m.contains("nowhere"), "{m}");
    assert!(volts(&r, "A") > 0.5, "the rest is calculated");
}

/// The result does not depend on how the work is cut up, and a stopped run keeps what it has.
#[test]
fn a_job_in_pieces() {
    use electura_core::job::Job;
    let mut b = Bench::new(ASTABLE);
    b.steady("V1", "U1.8", 5.0).probe("p", "U1.3", false).time(3.0, true);
    let whole = b.run();
    let mut r = b.start();
    assert_eq!(finish(&mut r, &Budget::pieces(1)), whole);
    let mut r = b.start();
    for _ in 0..200 {
        assert!(!r.step(&Budget::pieces(1)).done);
    }
    let kept = r.cancel(true).unwrap();
    assert_eq!(kept["stopped"], true);
    assert!(signal(&kept, "p")["values"].as_array().unwrap().len() > 5);
    assert!(b.start().cancel(false).is_none());
}

/// Every recognised part of our library can be calculated by itself.
#[test]
fn every_part_of_the_library() {
    let (mut counted, mut open) = (0, 0);
    for s in library() {
        if s.pins.is_empty() || s.pins.len() > 16 || s.prefix.starts_with('#') {
            continue;
        }
        let mut b = Bench::new("R1 R 1k VCC GND");
        let nets: Vec<String> = s.pins.iter().enumerate().map(|(i, _)| format!("N{i}")).collect();
        let value = match s.prefix.as_str() {
            "R" | "RN" | "RV" => "10k",
            "C" => "100n",
            "L" => "10u",
            "Y" => "8MHz",
            "BT" => "9V",
            _ => s.name.as_str(),
        };
        b.part("X1", &s.name, value, &nets.iter().map(String::as_str).collect::<Vec<_>>());
        b.steady("V1", "R1.1", 5.0);
        // Each pin hangs on a resistor to one of the supplies.
        for (i, n) in nets.iter().enumerate() {
            b.part(&format!("R{}", i + 2), "R", "10k", &[n, if i % 2 == 0 { "VCC" } else { "GND" }]);
        }
        let run = b.start();
        let p = run.plan().parts.iter().find(|p| p.reference == "X1").unwrap_or_else(|| panic!("{}", s.name)).clone();
        if !matches!(p.status, Status::Exact | Status::Typical) {
            open += 1;
            continue;
        }
        counted += 1;
        let r = b.run();
        assert!(r.get("failed").is_none(), "{} as {}: {}", s.name, p.as_what, r["failed"]);
    }
    println!("{counted} calculated, {open} not");
    assert!(counted > 100, "{counted}");
}

/// As in imported designs: references with the name of the block before them, pins that have only a number.
#[test]
fn parts_of_other_libraries() {
    let mut b = Bench::new("R1 R 1k VCC C\nR2 R 100k VCC B\nT1 MMBT3904 X B GND C\nC1 C 100n C GND");
    for s in b.project.symbols.values_mut() {
        for p in &mut s.pins {
            if s.name == "MMBT3904" {
                p.number.clone_from(&p.name);
            }
            p.name.clear();
        }
    }
    for p in &mut b.sheet().parts {
        p.reference = format!("OUT1:{}", p.reference);
    }
    b.steady("V1", "R1.1", 5.0);
    let run = b.start();
    let missing: Vec<_> = run.plan().parts.iter().filter(|p| p.status == Status::Missing).map(|p| (&p.reference, &p.why)).collect();
    assert!(missing.is_empty(), "{missing:?}");
    let r = b.run();
    let (vb, vc) = (volts(&r, "B"), volts(&r, "C"));
    assert!((0.6..0.8).contains(&vb) && vc < 0.3, "{vb} {vc}");
}

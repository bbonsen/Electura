//! Boards whose temperature is known from a formula, and one that was published; more of those are in `measured.rs`.

mod common;

use common::*;
use electura_core::{Pad, PinType};
use electura_sim::*;
use std::f64::consts::PI;

/// What the interface states with every result.
const ACCURACY: f64 = 0.05;
const COPPER: f64 = 390.0;

/// Both faces give off the same, whatever their temperature: what the formulas below assume.
fn fixed(coefficient: f64) -> HeatOptions {
    HeatOptions { air: 20.0, cooling: Cooling::Fixed, coefficient, ..Default::default() }
}

/// A board that is one with its copper from top to bottom, so that only the way along it counts.
fn thin(coefficient: f64) -> HeatOptions {
    HeatOptions { through: 400.0, ..fixed(coefficient) }
}

fn hot(b: &mut Bench, reference: &str, at: [f64; 2], pad: Pad, watts: f64) {
    b.part(reference, at, vec![pad], &[("1", "V", PinType::Passive)], &[("power", &watts.to_string())]);
}

fn rise(a: &HeatAnalysis) -> f64 {
    a.parts[0].board - a.options.air
}

fn balanced(a: &HeatAnalysis) {
    within(a.power.top + a.power.bottom + a.power.aside, a.power.parts + a.power.copper, 1e-3, "what goes in comes out");
    let causes: f64 = a.hottest.causes.iter().map(|c| c.rise).sum();
    within(causes, a.hottest.temperature - a.options.air, 2e-3, "the causes are all of the rise");
}

/// All of a board equally warm: `P = 2 A h ΔT`, with `h` from a formula worked out here on its own.
#[test]
fn a_board_that_is_equally_warm_all_over() {
    let mut b = Bench::new(50.0, 40.0);
    b.board().stackup.copper.iter_mut().for_each(|l| l.thickness_um = 400.0);
    hot(&mut b, "U1", [25.0, 20.0], smd("1", 0.0, 0.0, 49.9, 39.9), 1.5);
    let a = heat(&b.project, &thin(12.0)).unwrap();
    within(rise(&a), 1.5 / (2.0 * 12.0 * 20e-4), 0.01, "a given number");
    balanced(&a);

    // Upright in still air of 25 °C, air at the mean of 70 and 25 °C from a table: 320.6 K, ν 17.96e-6,
    // α 25.5e-6, k 0.0278. L = 50 mm, Ra = 9.81 / 320.6 · 45 · L³ / (ν α), Nu = 0.68 + 0.513 Ra^¼.
    let a = heat(&b.project, &HeatOptions { cooling: Cooling::Upright, through: 400.0, ..Default::default() }).unwrap();
    let t = a.mean + 273.15;
    let film = (t + 298.15) / 2.0;
    let ra: f64 = 9.81 / film * (t - 298.15) * 1.25e-4 / (17.96e-6 * 25.5e-6);
    let given_off = (0.68 + 0.513 * ra.powf(0.25)) * 0.0278 / 0.05 * (t - 298.15) + 0.9 * 5.67e-8 * (t.powi(4) - 298.15f64.powi(4));
    within(given_off * 2.0 * 20e-4, 1.5, 0.02, &format!("upright at {} °C", a.mean));
    balanced(&a);
}

/// A cooling fin warmed at one end: `ΔT = P / (K b m tanh m L)`, `m² = 2 h / K`, where `K` is conductivity
/// times thickness of all layers together.
#[test]
fn a_strip_warmed_at_one_end() {
    let mut b = Bench::new(100.0, 10.0);
    hot(&mut b, "U1", [0.25, 5.0], smd("1", 0.0, 0.0, 0.5, 10.0), 0.5);
    b.zone(0, rect(0.0, 0.0, 100.0, 10.0));
    b.zone(1, rect(0.0, 0.0, 100.0, 10.0));
    // Without it the lower zone is an island, and no copper.
    b.via(50.0, 5.0, 0.3);
    let k = 2.0 * COPPER * 35e-6 + LAMINATE_ALONG * 1.6e-3;
    for h in [10.0, 40.0] {
        let m = (2.0 * h / k).sqrt();
        let a = heat(&b.project, &thin(h)).unwrap();
        within(rise(&a), 0.5 / (k * 0.01 * m * (m * 0.1).tanh()), ACCURACY / 2.0, &format!("fin with h = {h}"));
        // cosh m (L - x) along it.
        let half = 0.5 / (k * 0.01 * m * (m * 0.1).sinh());
        assert!(a.mean - 20.0 > half && a.mean - 20.0 < rise(&a));
        balanced(&a);
    }
}
const LAMINATE_ALONG: f64 = 0.81;

/// Modified Bessel functions from their integrals.
fn bessel(n: f64, x: f64) -> (f64, f64) {
    let steps = 200_000;
    let (mut i, mut k) = (0.0, 0.0);
    for s in 0..steps {
        let t = (s as f64 + 0.5) / steps as f64 * PI;
        i += (x * t.cos()).exp() * (n * t).cos() / steps as f64;
        let u = (s as f64 + 0.5) / steps as f64 * 20.0;
        k += (-x * u.cosh()).exp() * (n * u).cosh() * 20.0 / steps as f64;
    }
    (i, k)
}

/// A round pad in a large plane. Heat that enters evenly within radius `a` of a sheet that gives off heat
/// everywhere: mean within `a` of `ΔT = P / (2 h π a²) · (1 - 2 I₁(m a) K₁(m a))`.
#[test]
fn a_round_pad_in_a_plane() {
    for (radius, h) in [(1.5, 20.0), (5.0, 15.0)] {
        let mut b = Bench::new(160.0, 160.0);
        hot(&mut b, "U1", [80.3, 79.8], Pad { shape: electura_core::PadShape::Round, ..smd("1", 0.0, 0.0, 2.0 * radius, 2.0 * radius) }, 1.0);
        b.zone(0, rect(0.0, 0.0, 160.0, 160.0));
        let m = (2.0 * h / (COPPER * 35e-6 + LAMINATE_ALONG * 1.6e-3)).sqrt();
        let x = m * radius * 1e-3;
        let by_hand = 1.0 / (2.0 * h * PI * radius * radius * 1e-6) * (1.0 - 2.0 * bessel(1.0, x).0 * bessel(1.0, x).1);
        let a = heat(&b.project, &thin(h)).unwrap();
        within(rise(&a), by_hand, ACCURACY / 2.0, &format!("pad of {radius} mm radius"));
        balanced(&a);
    }
}

/// Through the board: what the lower side gives off has gone through the laminate, `R = d / (k A)`.
#[test]
fn from_one_side_to_the_other() {
    let mut b = Bench::new(20.0, 20.0);
    hot(&mut b, "U1", [10.0, 10.0], smd("1", 0.0, 0.0, 20.0, 20.0), 0.4);
    b.zone(1, rect(0.0, 0.0, 20.0, 20.0));
    let a = heat(&b.project, &fixed(30.0)).unwrap();
    let (up, through) = (30.0 * 4e-4, 1.0 / (1.0 / (30.0 * 4e-4) + 1.6e-3 / (0.29 * 4e-4)));
    within(rise(&a), 0.4 / (up + through), 0.01, "through the laminate");
    within(a.power.bottom / a.power.top, through / up, 0.01, "shared between the sides");
}

/// Plated holes instead of laminate, which here hardly conducts: `G = n k A / d` with the ring of plating
/// `A = π (D - s) s`. The copper is thick, so that the way to the holes costs little.
#[test]
fn through_plated_holes() {
    let mut b = Bench::new(20.0, 20.0);
    b.board().stackup.copper.iter_mut().for_each(|l| l.thickness_um = 500.0);
    hot(&mut b, "U1", [10.0, 10.0], smd("1", 0.0, 0.0, 20.0, 20.0), 0.4);
    b.zone(1, rect(0.0, 0.0, 20.0, 20.0));
    for i in 0..16 {
        b.via(2.5 + 5.0 * (i % 4) as f64, 2.5 + 5.0 * (i / 4) as f64, 0.3);
    }
    let a = heat(&b.project, &HeatOptions { along: 0.05, through: 0.05, ..fixed(30.0) }).unwrap();
    let holes = 16.0 * COPPER * PI * 0.28 * 0.02e-6 / 1.6e-3 + 0.05 * 4e-4 / 1.6e-3;
    let (up, through) = (30.0 * 4e-4, 1.0 / (1.0 / (30.0 * 4e-4) + 1.0 / holes));
    within(rise(&a), 0.4 / (up + through), ACCURACY / 2.0, "through the holes");
    within(a.power.bottom / a.power.top, through / up, ACCURACY, "shared between the sides");
}

/// Bessel function of the first kind, from its integral.
fn bessel_j0(x: f64) -> f64 {
    let steps = 200 + (2.0 * x) as usize;
    (0..steps).map(|s| (x * ((s as f64 + 0.5) / steps as f64 * PI).sin()).cos()).sum::<f64>() / steps as f64
}

/// Rise of a strip `w` wide per watt and metre on a slab `d` thick and `wide` wide that is cooled on both
/// sides: a Fourier series across it, the two conductivities of the laminate included. Copper is equally
/// warm across, so the heat leaves it as from a strip at one potential: more at the edges,
/// `1 / sqrt(1 - (2 x / w)²)`, whose transform is `J₀(k w / 2)`.
fn strip(w: f64, wide: f64, d: f64, h: f64, along: f64, through: f64) -> f64 {
    let mut sum = (1.0 + h * d / through) / (2.0 * h + h * h * d / through) / wide;
    for n in 1..20_000 {
        let k = 2.0 * PI * n as f64 / wide;
        let g = (along * through).sqrt() * k;
        let t = ((along / through).sqrt() * k * d).tanh();
        let answer = (g + h * t) / (g * g * t + 2.0 * g * h + h * h * t);
        let share = bessel_j0(k * w / 2.0);
        sum += 2.0 / wide * share * share * answer;
    }
    sum
}

/// A track from edge to edge. Its loss `I² ρ / (w t)` rises with the temperature it causes itself, so the
/// temperature is `ΔT = Z P₀ (1 + α (air - 20)) / (1 - Z P₀ α)`.
#[test]
fn a_track_warms_itself_and_loses_more_by_it() {
    for (width, current, wide) in [(0.25, 2.5, 30.0), (1.0, 6.0, 60.0), (3.0, 10.0, 60.0)] {
        let mut b = Bench::new(150.0, wide);
        b.source("J1", [0.5, wide / 2.0], smd("1", 0.0, 0.0, 1.0, width));
        b.load("U1", [149.5, wide / 2.0], smd("1", 0.0, 0.0, 1.0, width), current);
        b.track(0, width, &[[0.5, wide / 2.0], [149.5, wide / 2.0]]);
        let o = HeatOptions { air: 40.0, ..fixed(12.0) };
        let a = heat(&b.project, &o).unwrap();
        let cold = current * current / (58e6 * width * 1e-3 * 35e-6);
        let z = strip(width * 1e-3, wide * 1e-3, 1.6e-3, 12.0, 0.81, 0.29);
        let by_hand = z * cold * (1.0 + 0.00393 * 20.0) / (1.0 - z * cold * 0.00393);
        let track = a.carriers.iter().find(|c| c.carrier.kind == "track").unwrap();
        within(track.temperature, a.hottest.temperature, 1e-3, "the track is the hottest place");
        within(a.hottest.temperature - 40.0, by_hand, ACCURACY, &format!("{width} mm with {current} A"));
        // Voltage drop and heat agree: the drop is that of the warm copper, and the loss is drop times current.
        let drop = a.nets[0].drop.as_ref().unwrap().volts;
        within(drop * current, a.nets[0].power, 0.01, "drop and loss");
        within(drop / a.nets[0].cold_drop.unwrap(), (1.0 + 0.00393 * (20.0 + by_hand)) / (1.0 + 0.00393 * 20.0), 0.02, "warm against cold");
        balanced(&a);
    }
}

fn loaded() -> Bench {
    let mut b = everything();
    b.part("Q1", [14.0, 12.0], vec![smd("1", 0.0, 0.0, 5.0, 6.0), smd("2", 6.0, 0.0, 1.0, 1.5)], &[("1", "V", PinType::Passive), ("2", "S", PinType::Passive)], &[("power", "0.8"), ("rth", "3")]);
    b.part("R1", [40.0, 20.0], vec![smd("1", -1.0, 0.0, 0.9, 1.0), smd("2", 1.0, 0.0, 0.9, 1.0)], &[("1", "A", PinType::Passive), ("2", "B", PinType::Passive)], &[("power", "250m")]);
    b
}

/// A heat sink on a board that is equally warm all over. By hand, two resistors beside each other: from the
/// chip through `rth` and the board, `1 / (2 A h)`, and through the heat sink.
#[test]
fn a_heat_sink_takes_its_share() {
    for (rth, rair) in [(Some(5.0), 20.0), (Some(2.0), 300.0), (None, 40.0)] {
        let mut b = Bench::new(50.0, 40.0);
        b.board().stackup.copper.iter_mut().for_each(|l| l.thickness_um = 400.0);
        let (first, second) = (rair.to_string(), rth.map(|r: f64| r.to_string()));
        let mut props = vec![("power", "1.5"), ("rair", first.as_str())];
        props.extend(second.as_deref().map(|r| ("rth", r)));
        b.part("U1", [25.0, 20.0], vec![smd("1", 0.0, 0.0, 49.9, 39.9)], &[("1", "V", PinType::Passive)], &props);
        let a = heat(&b.project, &thin(12.0)).unwrap();
        let (r, board) = (rth.unwrap_or(0.0), 1.0 / (2.0 * 12.0 * 20e-4));
        let chip = 1.5 / (1.0 / rair + 1.0 / (r + board));
        within(rise(&a), chip * board / (r + board), 0.01, &format!("board beside {rair} K/W"));
        within(a.parts[0].aside.unwrap(), chip / rair, 0.01, "through the heat sink");
        assert_eq!(a.parts[0].inside.is_some(), rth.is_some());
        a.parts[0].inside.into_iter().for_each(|t| within(t - 20.0, chip, 0.01, "chip"));
        balanced(&a);
    }
}

/// Several pads, each as warm as it is, and a part that gives no heat itself but has a heat sink: it cools.
#[test]
fn heat_sinks_among_other_parts() {
    let with = |power: &str, sink: Option<&str>| {
        let mut b = loaded();
        let mut props = vec![("power", power), ("rth", "4")];
        props.extend(sink.map(|s| ("rair", s)));
        b.part("Q9", [20.0, 22.0], vec![smd("1", -3.0, 0.0, 2.0, 2.0), smd("2", 3.0, 0.0, 2.0, 2.0)], &[("1", "V", PinType::Passive), ("2", "S", PinType::Passive)], &props);
        let a = heat(&b.project, &HeatOptions::default()).unwrap();
        balanced(&a);
        a
    };
    let of = |a: &HeatAnalysis| a.parts.iter().find(|p| p.reference == "Q9").unwrap().clone();
    let (bare, sink) = (with("1", None), with("1", Some("30")));
    assert!(of(&bare).aside.is_none() && of(&sink).board < of(&bare).board - 5.0);
    let (idle, cooler) = (with("0", None), with("0", Some("30")));
    let q = of(&cooler);
    within(q.aside.unwrap(), (q.board - 25.0) / 34.0, 1e-6, "from the board through the part to the air");
    assert!(cooler.hottest.temperature < idle.hottest.temperature && q.inside.unwrap() < q.board);
    let said = |a: &HeatAnalysis, what: &str| a.assumptions.iter().any(|t| t.contains(what));
    assert!(said(&sink, "Q9 also gives heat to the air past the board, through 30 K/W") && !said(&bare, "also gives heat"));
    let without = |a: &HeatAnalysis| a.assumptions.iter().find(|t| t.starts_with("No other way out is given for")).unwrap().contains("Q9");
    assert!(without(&bare) && !without(&sink));
}

/// A flat part on a board that is equally warm all over: the chip with its housing and the board are two
/// nodes, and both temperatures follow by hand.
#[test]
fn a_housing_is_a_second_way() {
    let build = |props: &[(&str, &str)], bottom: bool| {
        let mut b = Bench::new(40.0, 30.0);
        b.board().stackup.copper.iter_mut().for_each(|l| l.thickness_um = 2000.0);
        // The tab, and a lead the chip does not sit on. All of the board is copper on both sides.
        b.part("U1", [20.0, 15.0], vec![smd("1", 3.0, 0.0, 2.0, 3.0), smd("2", -3.0, 0.0, 1.5, 1.0)], &[("1", "V", PinType::Passive), ("2", "V2", PinType::Passive)], props);
        b.body("U1", "X_H1.5mm", [0.0, 0.0], [4.0, 6.0]);
        b.zone(0, rect(0.0, 0.0, 40.0, 30.0));
        b.zone(1, rect(0.0, 0.0, 40.0, 30.0));
        b.board().rules.clearance = 0.01;
        if bottom {
            b.board().components[0].side = electura_core::BoardSide::Bottom;
        }
        b
    };
    let (h, rth, watts) = (20.0, 30.0, 2.0);
    // Gap of 0.1 mm of air and 0.6 mm of plastic under 4 x 6 mm; the pads are not under it. The lead: twice its
    // width of plastic.
    let under = 24e-6 / (0.1e-3 / 0.03 + 0.6e-3 / 0.8);
    let way = 1.0 / rth + under + 2.0 * 0.8 * 1.0e-3;
    for (rair, top) in [(None, h * 24e-6), (Some(50.0), 1.0 / 50.0)] {
        // P = way (chip - board) + top chip, and way (chip - board) = rest board.
        let rest = h * (2.0 * 1200e-6 - 24e-6);
        let chip = watts / (top + way * rest / (way + rest));
        let board = chip * way / (way + rest);
        let sink = rair.map(|r: f64| r.to_string());
        let mut props = vec![("power", "2"), ("rth", "30")];
        props.extend(sink.as_deref().map(|s| ("rair", s)));
        for bottom in [false, true] {
            let a = heat(&build(&props, bottom).project, &thin(h)).unwrap();
            balanced(&a);
            within(a.mean - 20.0, board, 0.01, "board");
            // The copper is a little warmer where the heat comes in.
            within(rise(&a), board, 0.03, "board at the pads");
            within(a.parts[0].inside.unwrap() - 20.0, chip, 0.01, "chip");
            assert_eq!(a.parts[0].aside.is_some(), rair.is_some());
            if rair.is_some() {
                within(a.parts[0].aside.unwrap(), chip * top, 0.01, "through the heat sink");
            }
        }
    }
    // A chip that sits well on its pads is hardly warmer than they are.
    let good = &heat(&build(&[("power", "2"), ("rth", "0.3")], false).project, &thin(h)).unwrap().parts[0];
    within(good.inside.unwrap() - good.board, 0.6, 0.05, "through 0.3 K/W");
    // Without a drawing of its body, and with what goes through each pin given, all goes through the pads.
    let mut plain = build(&[("power", "2"), ("rth", "30")], false);
    plain.project.footprints.values_mut().for_each(|f| f.graphics.clear());
    let split = build(&[("power", "1=1.5; 2=0.5"), ("rth", "30")], false);
    for b in [plain, split] {
        let p = &heat(&b.project, &thin(h)).unwrap().parts[0];
        within(p.inside.unwrap() - p.board, 60.0, 1e-6, "all through the pads");
    }
}

/// What would help depends on the copper the part has.
#[test]
fn the_advice_looks_at_the_copper_of_the_part() {
    let said = |wide: f64, vias: usize, plane_at_one_pin: bool| {
        let mut b = Bench::new(120.0, 80.0);
        if plane_at_one_pin {
            let pins: Vec<(String, f64)> = (1..=8).map(|i| (i.to_string(), 2.54 * i as f64)).collect();
            let nets: Vec<(&str, &str, PinType)> = pins.iter().map(|(n, _)| (n.as_str(), if n == "1" { "V" } else { "" }, PinType::Passive)).collect();
            b.part("U1", [50.0, 40.0], pins.iter().map(|(n, x)| through(n, *x, 0.0, 1.6, 0.8)).collect(), &nets, &[("power", "1")]);
        } else {
            hot(&mut b, "U1", [60.0, 40.0], smd("1", 0.0, 0.0, 5.0, 5.0), 1.0);
        }
        b.zone(0, rect(60.0 - wide / 2.0, 40.0 - wide / 2.0, wide, wide));
        (0..vias).for_each(|i| drop(b.via(58.0 + (i % 4) as f64, 38.0 + (i / 4) as f64, 0.3)));
        heat(&b.project, &fixed(10.0)).unwrap().findings.into_iter().find(|f| f.code == "hottest").unwrap().message
    };
    assert!(said(10.0, 0, false).contains("has 100 mm² to spread the heat"), "{}", said(10.0, 0, false));
    assert!(said(40.0, 0, false).contains("hardly any vias"), "{}", said(40.0, 0, false));
    assert!(said(40.0, 9, false).contains("large areas of copper at its pads already"));
    assert!(said(40.0, 0, true).contains("Only some of its pads"), "{}", said(40.0, 0, true));
}

/// Half the size of the blocks, the same answer: slits in planes, pads on thermal bridges, vias, small parts.
#[test]
fn finer_blocks_change_less_than_the_stated_accuracy() {
    let b = loaded();
    for cooling in [Cooling::Flat, Cooling::Flow] {
        let run = |fineness: f64| heat(&b.project, &HeatOptions { fineness, cooling, ..Default::default() }).unwrap();
        let (rough, fine) = std::thread::scope(|s| {
            let fine = s.spawn(|| run(2.0));
            (run(1.0), fine.join().unwrap())
        });
        assert!(fine.columns > 2 * rough.columns, "{} and {}", rough.columns, fine.columns);
        for (r, f) in rough.parts.iter().zip(&fine.parts) {
            assert_eq!(r.reference, f.reference);
            within(r.board - 25.0, f.board - 25.0, ACCURACY, &r.reference);
        }
        within(rough.mean - 25.0, fine.mean - 25.0, 0.02, "mean");
        balanced(&rough);
    }
}

/// The same track on boards so large that the squares under it cannot be as small as it needs: how far off
/// that is, which [`HeatAnalysis::assumptions`] tells. Takes a while.
#[test]
#[ignore]
fn narrow_tracks_on_large_boards() {
    std::thread::scope(|s| {
        for (long, wide) in [(100.0, 80.0), (160.0, 100.0), (250.0, 200.0)] {
            s.spawn(move || {
                let mut b = Bench::new(long, wide);
                b.source("J1", [0.5, wide / 2.0], smd("1", 0.0, 0.0, 1.0, 0.25));
                b.load("U1", [long - 0.5, wide / 2.0], smd("1", 0.0, 0.0, 1.0, 0.25), 1.0);
                b.track(0, 0.25, &[[0.5, wide / 2.0], [long - 0.5, wide / 2.0]]);
                let start = std::time::Instant::now();
                let a = heat(&b.project, &fixed(12.0)).unwrap();
                let (z, cold) = (strip(0.25e-3, wide * 1e-3, 1.6e-3, 12.0, 0.81, 0.29), 1.0 / (58e6 * 0.25e-3 * 35e-6));
                let by_hand = z * cold / (1.0 - z * cold * 0.00393);
                println!("{long} x {wide} mm: {:+.1} %, squares of {:.3} mm, {} columns, {:?}", ((a.hottest.temperature - 20.0) / by_hand - 1.0) * 100.0, a.smallest, a.columns, start.elapsed());
            });
        }
    });
}

/// Rise per watt of every case with what was published, all at the same time.
fn compare<T: Sync + std::fmt::Debug>(cases: &[T], run: impl Fn(&T) -> (f64, f64) + Sync) -> Vec<f64> {
    std::thread::scope(|s| {
        let run = &run;
        let all: Vec<_> = cases.iter().map(|c| s.spawn(move || run(c))).collect();
        cases.iter().zip(all).map(|(c, t)| {
            let (got, given) = t.join().unwrap();
            println!("{c:?}: {got:.1} K/W, published {given}, {:+.0} %", (got / given - 1.0) * 100.0);
            got / given - 1.0
        }).collect()
    })
}

/// ROHM, application note 64AN140E, "TO252 Package Thermal Resistance Information", April 2022,
/// <https://fscdn.rohm.com/en/products/databook/applinote/ic/power/linear_regulator/to252_thermal_resistance_information_an-e.pdf>:
/// the chip above still air per watt, for copper of different size around the part.
///
/// Described there: board of 76.2 by 114.3 by 1.57 or 1.6 mm, FR-4, copper of 70 µm on one or both sides,
/// drawings of every copper area, of the footprint and of its 36 vias of 0.3 mm; surroundings as in
/// JESD51-2A, which is a board lying in a closed box of still air. The note calls the numbers "values under a
/// measurement environment in accordance with the JEDEC standard"; it does not say for each point of its
/// curves that it was measured. Not described: the power (1 W here, the middle of what is usual), the air
/// (25 °C here) and what lies between chip and pad: 1.3 K/W here, the least that was found for a regulator in
/// this housing (LM1117, datasheet SNOS412Q), so rather too cool has to come out.
/// Values other than 131 are read from curves and good to about 1 K/W.
///
/// The grid, the air and the copper were finished before the note was read. When the way through the housing
/// was added, these boards were looked at: they are why its sides do not count (`thermal/housing.rs`). With it
/// the smallest copper comes out 13 % too cool instead of 3 %, all others 1 to 7 % cooler than before.
#[test]
fn a_published_board() {
    let own = (7.0, 7.0);
    // Layers, copper on the upper side (w, h), on the lower side, K/W.
    let cases = [
        (1, own, own, 131.0),
        (1, (20.0, 15.0), own, 62.0),
        (1, (30.0, 20.0), own, 47.0),
        (1, (40.0, 30.0), own, 35.0),
        (2, own, own, 97.0),
        (2, (20.0, 15.0), (20.0, 15.0), 51.0),
        (2, (30.0, 20.0), (30.0, 20.0), 40.0),
        (2, (40.0, 30.0), (40.0, 30.0), 31.0),
        (2, own, (10.0, 10.0), 90.5),
        (2, own, (24.5, 24.5), 53.0),
        (2, own, (34.6, 34.6), 42.0),
        (2, own, (74.2, 74.2), 30.0),
    ];
    let off = compare(&cases, |&(layers, top, bottom, given)| (heat(&standard_board(layers, top, bottom).project, &HeatOptions::default()).unwrap().parts[0].inside.unwrap() - 25.0, given));
    assert!(off.iter().all(|o| o.abs() <= 0.2), "{off:?}");
}

/// The boards of figures 3-1-1-4, 3-1-2-4, 3-1-2-5, 3-1-3-4 and 3-1-3-5.
fn standard_board(layers: usize, top: (f64, f64), bottom: (f64, f64)) -> Bench {
    let mut b = Bench::new(76.2, 114.3);
    b.board().stackup.thickness = if layers == 1 { 1.57 } else { 1.6 };
    b.board().stackup.copper.truncate(layers);
    b.board().stackup.copper.iter_mut().for_each(|l| l.thickness_um = 70.0);
    let at = [38.1, 36.4];
    b.part(
        "U1",
        at,
        vec![smd("2", 0.0, 0.0, 7.0, 7.0), smd("1", -2.3, 6.25, 1.5, 2.5), smd("3", 2.3, 6.25, 1.5, 2.5)],
        &[("2", "V", PinType::Passive), ("1", "A", PinType::Passive), ("3", "B", PinType::Passive)],
        &[("power", "1"), ("rth", "1.3")],
    );
    b.body("U1", "TO-252-2", [0.0, 0.6], [6.6, 6.1]);
    // As drawn: the copper reaches up from the lower edge of the tab, below it is around the tab.
    let around = |(w, h): (f64, f64), low: bool| if low { rect(at[0] - w / 2.0, at[1] + 3.5 - h, w, h) } else { rect(at[0] - w / 2.0, at[1] - h / 2.0, w, h) };
    let mut zone = |layer: usize, outline: Vec<[f64; 2]>| b.board().zones.push(electura_core::Zone { id: format!("m{layer}"), net: "V".into(), layer, outline, thermal: Some(electura_core::Thermal { gap: 0.0, bridge: 0.0 }), ..Default::default() });
    zone(0, around(top, true));
    if layers > 1 {
        zone(1, around(bottom, top == bottom));
        for i in 0..36 {
            b.via(at[0] - 3.0 + 1.2 * (i % 6) as f64, at[1] - 3.0 + 1.2 * (i / 6) as f64, 0.3);
        }
    }
    b.track(0, 0.254, &[[41.4, 39.7], [48.0, 43.0], [48.0, 104.0]]);
    b
}

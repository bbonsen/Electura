//! Boards whose resistance is known from a formula, and what a finer mesh changes.
//!
//! Sheet resistance is that of copper at 20 °C, 58 MS/m (International Annealed Copper Standard).

mod common;

use common::*;
use electura_sim::{barrel_resistance, sheet_resistance};
use std::f64::consts::PI;

/// What the interface states with every result.
const ACCURACY: f64 = 0.02;

fn square() -> f64 {
    // R = ρ / t for a square of any size: 1 / (58e6 S/m · 35 µm).
    let by_hand = 1.0 / (58e6 * 35e-6);
    within(sheet_resistance(35.0, 20.0), by_hand, 1e-12, "sheet resistance");
    by_hand
}

/// `R = ρ L / (w t)`, Pouillet's law, for the length between the two pads.
#[test]
fn a_straight_track() {
    for (width, degrees, fineness) in [(0.25, 0.0f64, 1.0), (0.15, 30.0, 1.0), (1.0, 45.0, 1.0), (3.0, 10.0, 1.0), (0.5, 17.0, 0.5)] {
        let mut b = Bench::new(80.0, 80.0);
        let (s, c) = degrees.to_radians().sin_cos();
        let at = |d: f64| [10.0 + d * c, 10.0 + d * s];
        let pad = || electura_core::Pad { rot: degrees, ..smd("1", 0.0, 0.0, 1.0, width) };
        b.source("J1", at(0.0), pad());
        b.load("U1", at(41.0), pad(), 2.0);
        b.track(0, width, &[at(0.0), at(41.0)]);
        let a = b.run(fineness);
        within(resistance(&a), square() * 40.0 / width, ACCURACY / 2.0, &format!("{width} mm at {degrees}°"));
        within(a.carriers[0].current.unwrap(), 2.0, 1e-3, "current in the track");
        // P = I² R, all of it in the track.
        within(a.power, 4.0 * resistance(&a), 5e-3, "loss");
    }
}

/// Two round contacts of radius `a` on a sheet: the voltage of a point source is `-I R□ / 2π ln r`,
/// and insulated edges act like mirrors (method of images; F. M. Smits, "Measurement of Sheet
/// Resistivities with the Four-Point Probe", Bell System Technical Journal 37, 1958).
fn between_contacts(w: f64, h: f64, a: f64, p: [f64; 2], q: [f64; 2]) -> f64 {
    let volts = |at: [f64; 2]| {
        let mut sum = 0.0;
        for (m, n) in (-60..=60).flat_map(|m| (-60..=60).map(move |n| (m as f64, n as f64))) {
            for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                let far = |c: [f64; 2]| (at[0] - sx * c[0] - 2.0 * m * w).hypot(at[1] - sy * c[1] - 2.0 * n * h).max(a).ln();
                sum += far(q) - far(p);
            }
        }
        sum
    };
    square() * (volts(p) - volts(q)) / (2.0 * PI)
}

#[test]
fn a_plane_between_two_contacts() {
    for (a, p, q) in [(0.5, [30.0, 40.0], [70.0, 40.0]), (1.5, [20.0, 20.0], [80.0, 55.0]), (0.2, [5.0, 5.0], [95.0, 75.0])] {
        let mut b = Bench::new(100.0, 80.0);
        let pad = || through("1", 0.0, 0.0, a * 2.0 + 0.2, a * 2.0);
        b.source("J1", p, pad());
        b.load("U1", q, pad(), 1.0);
        b.zone(0, rect(0.0, 0.0, 100.0, 80.0));
        within(resistance(&b.run(1.0)), between_contacts(100.0, 80.0, a, p, q), ACCURACY, &format!("contacts of {a} mm"));
    }
}

/// `R = R□ / π · arcosh(d / 2a)` for a sheet without edges: from the capacitance of two parallel
/// wires, `π ε / arcosh(d / 2a)` per length, and `R C = ρ ε`. The edges here are 20 times as far as
/// the contacts are apart.
#[test]
fn a_plane_without_edges() {
    let (a, d) = (0.5, 6.0);
    let mut b = Bench::new(120.0, 120.0);
    let pad = || through("1", 0.0, 0.0, 1.2, 1.0);
    b.source("J1", [57.0, 60.0], pad());
    b.load("U1", [57.0 + d, 60.0], pad(), 1.0);
    b.zone(0, rect(0.0, 0.0, 120.0, 120.0));
    let x: f64 = d / (2.0 * a);
    within(resistance(&b.run(1.0)), square() / PI * (x + (x * x - 1.0).sqrt()).ln(), ACCURACY, "two contacts close together");
}

/// A via is a tube, `R = ρ h / (π (D - s) s)` with drill `D` and wall `s`. Only the height of the board
/// differs between two of these, so the tracks and the way into the via fall out of the difference.
#[test]
fn a_via() {
    let of = |height: f64, drill: f64, vias: usize| {
        let mut b = Bench::new(50.0, 20.0);
        b.board().stackup.thickness = height;
        b.source("J1", [5.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0));
        b.load("U1", [25.0, 10.0], electura_core::Pad { side: electura_core::BoardSide::Bottom, ..smd("1", 0.0, 0.0, 1.0, 1.0) }, 1.0);
        b.track(0, 1.0, &[[5.0, 10.0], [15.0, 10.0]]);
        b.track(1, 1.0, &[[15.0, 10.0], [25.0, 10.0]]);
        // Side by side across the track, each the same way from both ends.
        for i in 0..vias {
            b.via(15.0, 10.0 + (i as f64 - (vias - 1) as f64 / 2.0) * 0.7, drill);
        }
        b.run(1.0)
    };
    for (drill, wall) in [(0.3, 0.02), (0.6, 0.02)] {
        let by_hand = 1.6e-3 / 58e6 / (PI * (drill - wall) * wall * 1e-6);
        within(barrel_resistance(drill, wall * 1e3, 1.6, 20.0), by_hand, 1e-12, "tube");
        let (tall, flat) = (of(1.6, drill, 1), of(0.4, drill, 1));
        within((resistance(&tall) - resistance(&flat)) / 0.75, by_hand, ACCURACY, &format!("via of {drill} mm"));
        // And with the tracks: 19 squares up to the middle of the via.
        within(resistance(&tall), by_hand + 19.0 * square(), ACCURACY, "via with tracks");
        let via = tall.carriers.iter().find(|c| c.kind == "via").unwrap();
        within(via.drop, by_hand, ACCURACY, "voltage over the via");
    }
    let pair = of(1.6, 0.3, 2);
    for via in pair.carriers.iter().filter(|c| c.kind == "via") {
        within(via.current.unwrap(), 0.5, 1e-3, "half the current each");
    }
}

/// Copper 0.393 % per kelvin above its resistance at 20 °C, and in proportion to its thickness.
#[test]
fn temperature_and_thickness() {
    let mut b = Bench::new(60.0, 20.0);
    b.source("J1", [5.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0));
    b.load("U1", [45.0, 10.0], smd("1", 0.0, 0.0, 1.0, 1.0), 1.0);
    b.track(0, 0.5, &[[5.0, 10.0], [45.0, 10.0]]);
    let cold = resistance(&b.run(1.0));
    let warm = electura_sim::analyse(&b.project, &electura_sim::Options { temperature: 70.0, ..options(1.0) }).unwrap();
    within(resistance(&warm) / cold, 1.1965, 1e-6, "at 70 °C");
    b.board().stackup.copper[0].thickness_um = 70.0;
    within(resistance(&b.run(1.0)) / cold, 0.5, 1e-6, "twice as thick");
}

/// Half the size of the triangles, the same answer: a net with everything a net can have.
#[test]
fn a_finer_mesh_changes_less_than_the_stated_accuracy() {
    let b = everything();
    let (rough, fine) = (b.run(1.0), b.run(2.0));
    assert!(fine.triangles > 2 * rough.triangles);
    for (r, f) in rough.loads.iter().zip(&fine.loads) {
        within(r.drop.unwrap(), f.drop.unwrap(), ACCURACY, &format!("drop at {}", r.reference));
    }
    within(rough.power, fine.power, ACCURACY, "loss");
    for (r, f) in rough.carriers.iter().zip(&fine.carriers) {
        if let (Some(i), Some(j)) = (r.current, f.current) {
            assert!((i - j).abs() < ACCURACY * 4.0, "{}: {i} and {j} A of 4 A", r.item);
        }
    }
}

/// A track in three quarters of a circle: as long as its middle, `R = ρ 2π r · 3/4 / (w t)`.
#[test]
fn a_track_in_an_arc() {
    for (width, r) in [(0.25, 12.0), (1.0, 12.0), (0.5, 3.0)] {
        let mut b = Bench::new(80.0, 80.0);
        let pad = |rot: f64| electura_core::Pad { rot, ..smd("1", 0.0, 0.0, 0.2, width) };
        b.source("J1", [40.0, 40.0 - r], pad(0.0));
        b.load("U1", [40.0 - r, 40.0], pad(90.0), 1.0);
        b.track(0, width, &[[40.0, 40.0 - r], [40.0 - r, 40.0]]);
        b.board().tracks[0].arcs = vec![electura_core::ArcSide { at: 0, angle: 270.0 }];
        let long = 1.5 * PI * r;
        within(resistance(&b.run(1.0)), square() * (long - 0.2) / width, ACCURACY, &format!("{width} mm around {r} mm"));
    }
}

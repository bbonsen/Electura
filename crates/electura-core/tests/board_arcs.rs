//! Tracks with arcs: whatever measures them follows the curve, within 0.01 mm.

mod board_common;

use board_common::{codes, of, Design};
use electura_core::shape::{self, Piece};
use electura_core::*;
use std::f64::consts::PI;

/// A track on a net of its own that goes round a quarter of a circle with the centre at (50, 40).
fn quarter(d: &mut Design, net: &str, radius: f64, width: f64) -> String {
    let id = d.track(net, 0, width, &[[50.0, 40.0 - radius], [50.0 + radius, 40.0]]);
    d.board().tracks.last_mut().unwrap().arcs = vec![ArcSide { at: 0, angle: 90.0 }];
    id
}

#[test]
fn the_points_of_a_track_lie_on_its_arcs() {
    let mut d = Design::new();
    quarter(&mut d, "A", 20.0, 0.25);
    let t = &d.board().tracks[0];
    let pts = t.points();
    assert!(pts.len() > 10 && matches!(t.path()[..], [Piece::Arc(_)]));
    for w in pts.windows(2) {
        for p in [w[0], [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0]] {
            assert!(((p[0] - 50.0).hypot(p[1] - 40.0) - 20.0).abs() <= shape::ERROR + 1e-9);
        }
    }
    assert!((t.length() - 10.0 * PI).abs() < 1e-9);
    // Without arcs they are the corners themselves.
    let straight = Track { pts: vec![[0.0, 0.0], [3.0, 4.0]], ..Default::default() };
    assert!(matches!(straight.points(), std::borrow::Cow::Borrowed(_)));
    assert_eq!(straight.length(), 5.0);
}

#[test]
fn the_check_measures_to_the_curve() {
    // The default clearance is 0.2. Two arcs around one centre, 0.25 wide.
    for (gap, fine) in [(0.205, true), (0.195, false)] {
        let mut d = Design::new();
        quarter(&mut d, "A", 20.0, 0.25);
        quarter(&mut d, "B", 20.0 + 0.25 + gap, 0.25);
        let clearance = d.board().rules.clearance;
        assert_eq!(clearance, 0.2);
        let report = d.drc();
        assert_eq!(of(&report, "clearance").is_empty(), fine, "{gap}: {:?}", codes(&report));
    }
    // The chord of the arc would run through this via; the arc is far from it.
    let mut d = Design::new();
    quarter(&mut d, "A", 20.0, 0.25);
    d.via("B", 60.0, 30.0);
    let report = d.drc();
    assert!(of(&report, "clearance").is_empty() && of(&report, "short").is_empty(), "{:?}", codes(&report));
}

#[test]
fn a_zone_keeps_its_distance_from_the_curve() {
    let mut d = Design::new();
    quarter(&mut d, "A", 20.0, 0.25);
    d.add("TH1", "TH", 20.0, 20.0, &[("1", "GND"), ("2", "GND")]);
    d.zone("GND", 0, &[[1.0, 1.0], [99.0, 1.0], [99.0, 79.0], [1.0, 79.0]]);
    let clearance = d.board().rules.clearance;
    let zones = pour::pour(&d.project);
    let mut nearest = f64::INFINITY;
    let mut seen = 0;
    for ring in zones.iter().flat_map(|z| &z.areas).flat_map(|a| std::iter::once(&a.outline).chain(&a.holes)) {
        for p in ring.iter().filter(|p| p[0] > 50.5 && p[1] < 39.5) {
            let off = ((p[0] - 50.0).hypot(p[1] - 40.0) - 20.0).abs() - 0.125;
            if off < 1.0 {
                seen += 1;
                nearest = nearest.min(off);
                assert!(off < clearance + 0.03, "{p:?} is {off} away");
            }
        }
    }
    assert!(seen > 20 && nearest > clearance - 0.001, "{seen} points, the nearest {nearest}");
}

#[test]
fn lengths_of_nets_count_the_curve() {
    let mut d = Design::new();
    quarter(&mut d, "A", 20.0, 0.25);
    let board = d.project.board.as_ref().unwrap();
    assert!((lengths::of_net(board, &[], "A") - 10.0 * PI).abs() < 1e-9);
}

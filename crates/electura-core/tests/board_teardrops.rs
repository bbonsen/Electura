//! Teardrops: where they come, how large they are, and that they never make a finding.

mod board_common;

use board_common::{codes, of, Design};
use electura_core::board::{copper_items, Shape};
use electura_core::netlist::netlist;
use electura_core::teardrop::{is_teardrop, teardrops, Teardrop};
use electura_core::*;

fn with(d: &mut Design, t: Teardrops) {
    d.board().rules.teardrops = Some(t);
}

fn made(d: &Design) -> Vec<Teardrop> {
    teardrops(&d.project, &netlist(&d.project))
}

fn inside(t: &Teardrop, p: [f64; 2]) -> bool {
    geom::point_in_polygon(p, &t.outline)
}

fn area(ring: &[[f64; 2]]) -> f64 {
    geom::signed_area2(ring).abs() / 2.0
}

/// A via at (40, 40) with a track of 0.2 to the right.
fn via_and_track() -> Design {
    let mut d = Design::new();
    d.add("R1", "R", 20.0, 20.0, &[("1", "A"), ("2", "B")]);
    d.via("A", 40.0, 40.0);
    d.track("A", 0, 0.2, &[[40.0, 40.0], [45.0, 40.0]]);
    with(&mut d, Teardrops::default());
    d
}

#[test]
fn without_a_setting_nothing_changes() {
    let mut d = via_and_track();
    let items = copper_items(&d.project, &netlist(&d.project));
    d.board().rules.teardrops = None;
    let plain = copper_items(&d.project, &netlist(&d.project));
    assert!(made(&d).is_empty() && plain.iter().all(|i| !is_teardrop(i)));
    assert_eq!(items.len(), plain.len() + 1);
    with(&mut d, Teardrops { off: true, ..Default::default() });
    assert_eq!(copper_items(&d.project, &netlist(&d.project)).len(), plain.len());
}

#[test]
fn a_track_gets_wider_towards_a_via() {
    let d = via_and_track();
    let [t] = &made(&d)[..] else { panic!("{:?}", made(&d)) };
    // The via is 0.6 across: 0.3 long from its edge at 40.3, and as wide as the via in its middle.
    assert!((t.at[0] - 40.3).abs() < 1e-6 && (t.at[1] - 40.0).abs() < 1e-9);
    let b = geom::points_box(&t.outline);
    assert!((b[2] - 40.6).abs() < 1e-6 && (b[3] - b[1] - 0.6).abs() < 0.01, "{b:?}");
    // As wide as the track where it ends.
    let end: Vec<_> = t.outline.iter().filter(|p| p[0] > 40.59).collect();
    assert!(end.len() == 2 && ((end[0][1] - end[1][1]).abs() - 0.2).abs() < 1e-6, "{end:?}");
    assert!(inside(t, [40.35, 40.15]) && !inside(t, [40.55, 40.15]));
}

#[test]
fn the_largest_sizes_count_for_large_pads() {
    let mut d = Design::new();
    d.footprint("BIG", vec![board_common::smd("1", 0.0, 0.0, 6.0, 5.0)]);
    d.add("J1", "BIG", 30.0, 30.0, &[("1", "A")]);
    d.add("R1", "R", 60.0, 30.0, &[("1", "A"), ("2", "")]);
    d.track("A", 0, 0.3, &[[30.0, 30.0], [59.2, 30.0]]);
    with(&mut d, Teardrops::default());
    let drops = made(&d);
    assert_eq!(drops.len(), 2);
    let b = geom::points_box(&drops[0].outline);
    assert!((b[2] - 34.0).abs() < 1e-6 && (b[3] - b[1] - 2.0).abs() < 1e-6, "{b:?}");
}

#[test]
fn hollow_sides_take_less_copper() {
    let mut d = via_and_track();
    let straight = made(&d)[0].clone();
    with(&mut d, Teardrops { curved: true, ..Default::default() });
    let hollow = made(&d)[0].clone();
    assert!(hollow.outline.len() > 10 && area(&hollow.outline) < area(&straight.outline));
    let (a, b) = (geom::points_box(&straight.outline), geom::points_box(&hollow.outline));
    assert!((a[2] - b[2]).abs() < 1e-6);
    // The pieces are the outline, no more and no less.
    for t in [&straight, &hollow] {
        let sum: f64 = t.pieces.iter().map(|p| area(p)).sum();
        assert!((sum - area(&t.outline)).abs() < 1e-5, "{sum} {}", area(&t.outline));
    }
}

#[test]
fn a_class_decides_for_its_nets() {
    let mut d = via_and_track();
    d.via("B", 40.0, 60.0);
    d.track("B", 0, 0.2, &[[40.0, 60.0], [45.0, 60.0]]);
    assert_eq!(made(&d).len(), 2);
    let mut class = NetClass { nets: vec!["B".into()], teardrops: Some(Teardrops { off: true, ..Default::default() }), ..Default::default() };
    d.board().rules.classes.insert("quiet".into(), class.clone());
    assert!(made(&d).iter().all(|t| t.net == "A"));
    class.teardrops = Some(Teardrops { length: 1.0, ..Default::default() });
    d.board().rules.classes.insert("quiet".into(), class);
    d.board().rules.teardrops = None;
    let [t] = &made(&d)[..] else { panic!() };
    assert!(t.net == "B" && (geom::points_box(&t.outline)[2] - 40.9).abs() < 1e-6);
}

#[test]
fn they_follow_bends_and_stop_at_sharp_corners() {
    let mut d = Design::new();
    d.add("TH1", "TH", 42.54, 40.0, &[("1", "A"), ("2", "")]);
    let long = Teardrops { length: 1.0, max_length: 3.0, ..Default::default() };
    // 0.4 outside the pad it turns 45 degrees.
    d.track("A", 0, 0.25, &[[40.0, 40.0], [40.0, 41.2], [43.0, 44.2]]);
    with(&mut d, long);
    let t = made(&d)[0].clone();
    let b = geom::points_box(&t.outline);
    assert!(b[3] > 41.9 && b[2] > 40.8, "{b:?}");
    assert!(inside(&t, [40.3, 41.5]));
    // At a right corner it stops.
    d.board().tracks[0].pts[2] = [45.0, 41.2];
    let b = geom::points_box(&made(&d)[0].outline);
    assert!((b[3] - 41.2).abs() < 1e-6, "{b:?}");
    // Round an arc it goes on.
    d.board().tracks[0].pts = vec![[40.0, 40.0], [42.0, 42.0]];
    d.board().tracks[0].arcs = vec![ArcSide { at: 0, angle: -90.0 }];
    let t = made(&d)[0].clone();
    assert!(t.pieces.len() > 2, "{t:?}");
    for p in d.board().tracks[0].points().iter().take_while(|p| (p[0] - 40.0).hypot(p[1] - 40.0) < 1.9) {
        let shape = |r: &Vec<[f64; 2]>| Shape { pts: r.clone(), r: 0.0 };
        let on_pad = (p[0] - 40.0).hypot(p[1] - 40.0) < 0.8;
        assert!(on_pad || t.pieces.iter().any(|r| geom::point_shape_distance(*p, &shape(r)) < 1e-6), "{p:?}");
    }
}

#[test]
fn a_track_that_passes_gets_one_on_both_sides() {
    let mut d = Design::new();
    d.add("R1", "R", 20.0, 20.0, &[("1", "A"), ("2", "")]);
    d.via("A", 40.0, 40.0);
    d.track("A", 0, 0.2, &[[35.0, 40.0], [45.0, 40.0]]);
    with(&mut d, Teardrops::default());
    let drops = made(&d);
    assert_eq!(drops.len(), 2);
    assert!(drops[0].at[0] < 40.0 && drops[1].at[0] > 40.0);
    // None on a layer the pad is not on, and none for a track as wide as the pad.
    d.board().tracks[0].layer = 1;
    d.board().vias[0].to = 0;
    assert!(made(&d).is_empty());
    d.board().vias[0].to = 1;
    d.board().tracks[0].width = 0.58;
    assert!(made(&d).is_empty());
}

#[test]
fn one_that_has_no_room_is_smaller_or_left_out() {
    // A track of another net beside the one of the via, ever closer. The clearance is 0.2.
    let full = made(&via_and_track())[0].clone();
    let mut sizes = Vec::new();
    for y in [39.2, 39.62, 39.64] {
        let mut d = via_and_track();
        d.track("B", 0, 0.1, &[[40.5, y], [45.0, y]]);
        let drops = made(&d);
        sizes.push(drops.first().map_or(0.0, |t| area(&t.outline)));
        d.board().rules.teardrops = None;
        let before = d.drc();
        with(&mut d, Teardrops::default());
        let after = d.drc();
        assert_eq!(codes(&before), codes(&after), "{y}");
        assert!(of(&after, "clearance").is_empty());
    }
    assert!((sizes[0] - area(&full.outline)).abs() < 1e-9, "{sizes:?}");
    assert!(sizes[1] < sizes[0] && sizes[2] <= sizes[1] && sizes[1] > 0.0, "{sizes:?}");
}

#[test]
fn they_stay_off_edges_holes_and_areas_that_are_kept_free() {
    let size = |d: &Design| made(d).first().map_or(0.0, |t| area(&t.outline));
    let full = size(&via_and_track());
    let mut d = via_and_track();
    d.board().keepouts.push(Keepout { id: "k".into(), outline: vec![[40.45, 40.12], [42.0, 40.12], [42.0, 42.0], [40.45, 42.0]], tracks: true, ..Default::default() });
    assert!(size(&d) < full);
    d.board().keepouts[0].tracks = false;
    assert_eq!(size(&d), full);
    let mut d = via_and_track();
    let edge = d.board().rules.edge_clearance;
    d.board().outline = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 40.0 + edge + 0.15], [0.0, 40.0 + edge + 0.15]];
    assert!(size(&d) < full);
}

#[test]
fn zones_keep_their_distance_from_them() {
    let mut d = via_and_track();
    d.add("TH1", "TH", 70.0, 60.0, &[("1", "GND"), ("2", "GND")]);
    d.zone("GND", 0, &[[30.0, 30.0], [80.0, 30.0], [80.0, 70.0], [30.0, 70.0]]);
    let t = made(&d)[0].clone();
    let whole = Shape { pts: geom::convex_hull(&t.outline), r: 0.0 };
    let zones = pour::pour(&d.project);
    let edges = zones.iter().flat_map(|z| &z.areas).flat_map(|a| std::iter::once(&a.outline).chain(&a.holes)).flat_map(|r| (0..r.len()).map(|i| [r[i], r[(i + 1) % r.len()]]));
    let nearest = edges.map(|e| geom::clearance(&Shape { pts: e.to_vec(), r: 0.0 }, &whole)).fold(f64::INFINITY, f64::min);
    assert!((0.1999..0.21).contains(&nearest), "{nearest}");
    assert!(!codes(&d.drc()).contains(&"clearance"));
}

#[test]
fn loose_ends_are_still_found() {
    let d = via_and_track();
    let report = d.drc();
    assert_eq!(of(&report, "track-dangling").len(), 1, "{:?}", codes(&report));
}

#[test]
fn a_bend_tighter_than_the_teardrop_is_wide_leaves_no_notch() {
    for curved in [false, true] {
        let mut d = Design::new();
        d.add("R1", "R", 20.0, 20.0, &[("1", "A"), ("2", "B")]);
        d.via("A", 40.0, 40.0);
        d.board().vias[0].diameter = 1.6;
        // A small step to the side just outside the via, rounded with 0.07.
        let pts = [[0.0, 0.0], [0.0, -0.723377], [0.021088, -0.774288], [0.021312, -0.774512], [0.0424, -0.825423], [0.0424, -0.908548], [0.121774, -1.100174], [1.897107, -2.875507]];
        d.track("A", 0, 0.25, &pts.map(|p| [40.0 + p[0], 40.0 + p[1]]));
        d.board().tracks[0].arcs = [(1, 45.0), (3, -45.0), (5, 45.0)].map(|(at, angle)| ArcSide { at, angle }).to_vec();
        with(&mut d, Teardrops { curved, ..Default::default() });
        let [t] = &made(&d)[..] else { panic!("{:?}", made(&d)) };
        // Away from the via along one side, and back along the other.
        let far: Vec<f64> = t.outline.iter().map(|p| (p[0] - 40.0).hypot(p[1] - 40.0)).collect();
        let top = (0..far.len()).max_by(|&a, &b| far[a].total_cmp(&far[b])).unwrap();
        assert!(far[..=top].windows(2).all(|w| w[1] > w[0] - 0.05), "{curved}: {:?}", t.outline);
        assert!(far[top..].windows(2).all(|w| w[1] < w[0] + 0.05), "{curved}: {:?}", t.outline);
    }
}

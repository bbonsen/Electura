//! Copper connectivity and the ratsnest on small hand-built boards.

mod board_common;

use board_common::*;
use electura_core::connectivity::{ratsnest, Airwire, NetStatus, Ratsnest};
use electura_core::netlist::netlist;
use electura_core::*;

fn rats(d: &Design) -> Ratsnest {
    ratsnest(&d.project, &netlist(&d.project))
}

/// `(pads, islands)` of a net.
fn status(r: &Ratsnest, net: &str) -> (usize, usize) {
    let s = r.nets.iter().find(|n| n.name == net).unwrap_or_else(|| panic!("no status for {net} in {:?}", r.nets));
    (s.pads, s.islands)
}

fn at(p: [f64; 2], x: f64, y: f64) -> bool {
    near(p[0], x) && near(p[1], y)
}

/// R1 pad 2 at (20.8, 20) and R2 pad 1 at (29.2, 20) on MID, nothing routed.
fn pair() -> Design {
    let mut d = Design::new();
    d.add("R1", "R", 20.0, 20.0, &[("1", "IN"), ("2", "MID")]);
    d.add("R2", "R", 30.0, 20.0, &[("1", "MID"), ("2", "OUT")]);
    d
}

#[test]
fn an_unrouted_pair_gets_one_airwire() {
    let r = rats(&pair());
    assert_eq!(
        r.airwires,
        [Airwire {
            net: "MID".into(),
            from: [20.8, 20.0],
            to: [29.2, 20.0],
            from_item: "R1 pad 2".into(),
            to_item: "R2 pad 1".into(),
            from_layer: 0,
            to_layer: 0,
        }]
    );
    assert_eq!(r.unrouted, 1);
    // Nets with a single pad (IN, OUT) have nothing to route and are not listed.
    assert_eq!(r.nets, [NetStatus { name: "MID".into(), pads: 2, islands: 2 }]);
}

#[test]
fn a_track_between_the_pads_routes_the_net() {
    let r = rats(&clean());
    assert!(r.airwires.is_empty());
    assert_eq!(r.unrouted, 0);
    assert_eq!(status(&r, "MID"), (2, 1));
}

#[test]
fn a_track_that_stops_short_leaves_an_airwire_from_its_end() {
    let mut d = pair();
    d.track("MID", 0, 0.25, &[[20.8, 20.0], [25.0, 20.0]]);
    let r = rats(&d);
    assert_eq!(r.airwires.len(), 1);
    let w = &r.airwires[0];
    assert!(at(w.from, 25.0, 20.0) && at(w.to, 29.2, 20.0), "{w:?}");
    assert_eq!((w.from_item.as_str(), w.to_item.as_str()), ("a track", "R2 pad 1"));
    assert_eq!(status(&r, "MID"), (2, 2));
}

#[test]
fn a_third_pad_links_to_the_nearest_point_of_the_routed_part() {
    let mut d = clean();
    // R3 pad 1 at (24.2, 26), below the middle of the track along y = 20.
    d.add("R3", "R", 25.0, 26.0, &[("1", "MID"), ("2", "")]);
    let r = rats(&d);
    assert_eq!(status(&r, "MID"), (3, 2));
    assert_eq!(r.airwires.len(), 1);
    let w = &r.airwires[0];
    assert!(at(w.from, 24.2, 20.0) && at(w.to, 24.2, 26.0), "{w:?}");
    assert_eq!((w.from_item.as_str(), w.to_item.as_str()), ("a track", "R3 pad 1"));
}

#[test]
fn a_t_junction_connects() {
    let mut d = clean();
    d.add("R3", "R", 25.0, 26.0, &[("1", "MID"), ("2", "")]);
    // From R3 pad 1 straight up onto the middle of the track between R1 and R2.
    let t = d.track("MID", 0, 0.25, &[[24.2, 26.0], [24.2, 20.0]]);
    assert_eq!(status(&rats(&d), "MID"), (3, 1));
    // Ending where the two tracks just touch still connects: copper to copper.
    d.board().tracks.iter_mut().find(|x| x.id == t).unwrap().pts[1] = [24.2, 20.25];
    assert_eq!(status(&rats(&d), "MID"), (3, 1));
    // A quarter of a millimetre of air does not.
    d.board().tracks.iter_mut().find(|x| x.id == t).unwrap().pts[1] = [24.2, 20.5];
    let r = rats(&d);
    assert_eq!(status(&r, "MID"), (3, 2));
    assert!(at(r.airwires[0].from, 24.2, 20.0) && at(r.airwires[0].to, 24.2, 20.5), "{:?}", r.airwires);
    assert_eq!((r.airwires[0].from_item.as_str(), r.airwires[0].to_item.as_str()), ("a track", "a track"));
}

#[test]
fn routed_over_a_via_to_the_other_layer() {
    let mut d = Design::new();
    d.add("R1", "R", 20.0, 20.0, &[("1", "IN"), ("2", "MID")]);
    // On the bottom the footprint is mirrored: R2 pad 1 is at (30.8, 20).
    d.add("R2", "R", 30.0, 20.0, &[("1", "MID"), ("2", "OUT")]).side = BoardSide::Bottom;
    d.track("MID", 0, 0.25, &[[20.8, 20.0], [25.0, 20.0]]);
    d.track("MID", 1, 0.25, &[[25.0, 20.0], [25.0, 22.0], [30.8, 22.0], [30.8, 20.0]]);

    // The two tracks meet at (25, 20) but on different layers: not connected.
    let r = rats(&d);
    assert_eq!(status(&r, "MID"), (2, 2));
    let w = &r.airwires[0];
    assert!(at(w.from, 25.0, 20.0) && at(w.to, 25.0, 20.0), "{w:?}");
    assert_eq!((w.from_layer, w.to_layer), (0, 1), "the airwire says a layer change is missing");

    d.via("MID", 25.0, 20.0);
    let r = rats(&d);
    assert_eq!(status(&r, "MID"), (2, 1));
    assert!(r.airwires.is_empty());
}

#[test]
fn a_via_connects_only_the_layers_it_spans() {
    let mut d = Design::new();
    let layer = |name: &str| CopperLayer { name: name.into(), thickness_um: 35.0 };
    d.board().stackup.copper = vec![layer("Top"), layer("In1"), layer("In2"), layer("Bottom")];
    d.add("R1", "R", 20.0, 20.0, &[("1", "IN"), ("2", "MID")]);
    d.add("R2", "R", 30.0, 20.0, &[("1", "MID"), ("2", "OUT")]).side = BoardSide::Bottom;
    d.track("MID", 0, 0.25, &[[20.8, 20.0], [25.0, 20.0]]);
    d.track("MID", 3, 0.25, &[[25.0, 20.0], [25.0, 22.0], [30.8, 22.0], [30.8, 20.0]]);
    let v = d.via("MID", 25.0, 20.0);
    assert_eq!(status(&rats(&d), "MID"), (2, 2), "a via from layer 0 to 1 does not reach the bottom");
    d.board().vias.iter_mut().find(|x| x.id == v).unwrap().to = 3;
    assert_eq!(status(&rats(&d), "MID"), (2, 1));
    // The order of `from` and `to` does not matter.
    let via = d.board().vias.iter_mut().find(|x| x.id == v).unwrap();
    (via.from, via.to) = (3, 0);
    assert_eq!(status(&rats(&d), "MID"), (2, 1));
}

#[test]
fn through_hole_pads_connect_both_sides() {
    let mut d = Design::new();
    // J1 pad 1 at (37.46, 40) goes through the board.
    d.add("J1", "TH", 40.0, 40.0, &[("1", "N"), ("2", "")]);
    d.add("R1", "R", 30.0, 40.0, &[("1", ""), ("2", "N")]);
    d.add("R2", "R", 37.46, 50.0, &[("1", "N"), ("2", "")]).side = BoardSide::Bottom;
    let r = rats(&d);
    assert_eq!(status(&r, "N"), (3, 3));
    assert_eq!(r.airwires.len(), 2);
    // An airwire between a through pad and a bottom pad stays on the layer they share.
    let down = r.airwires.iter().find(|w| w.to_item == "R2 pad 1" || w.from_item == "R2 pad 1").unwrap();
    assert_eq!((down.from_layer, down.to_layer), (1, 1), "{down:?}");
    let up = r.airwires.iter().find(|w| w.to_item == "R1 pad 2" || w.from_item == "R1 pad 2").unwrap();
    assert_eq!((up.from_layer, up.to_layer), (0, 0), "{up:?}");

    d.track("N", 0, 0.25, &[[30.8, 40.0], [37.46, 40.0]]);
    // R2 on the bottom: pad 1 is at (38.26, 50).
    d.track("N", 1, 0.25, &[[37.46, 40.0], [38.26, 50.0]]);
    assert_eq!(status(&rats(&d), "N"), (3, 1));
}

#[test]
fn a_zone_connects_what_lies_in_it() {
    let around = [[15.0, 15.0], [35.0, 15.0], [35.0, 25.0], [15.0, 25.0]];
    let mut d = pair();
    let z = d.zone("MID", 0, &around);
    assert_eq!(status(&rats(&d), "MID"), (2, 1));

    // On the bottom layer it does not reach surface pads on the top.
    d.board().zones[0].layer = 1;
    assert_eq!(status(&rats(&d), "MID"), (2, 2));
    // A zone of another net connects nothing of this one.
    d.board().zones[0].layer = 0;
    d.board().zones[0].net = "IN".into();
    assert_eq!(status(&rats(&d), "MID"), (2, 2));
    // Around one of the pads only.
    d.board().zones[0].net = "MID".into();
    d.board().zones[0].outline = vec![[15.0, 15.0], [25.0, 15.0], [25.0, 25.0], [15.0, 25.0]];
    assert_eq!(status(&rats(&d), "MID"), (2, 2));
    // A pad that lies half in the zone is in it.
    d.board().zones[0].outline = vec![[15.0, 15.0], [29.2, 15.0], [29.2, 25.0], [15.0, 25.0]];
    assert_eq!(status(&rats(&d), "MID"), (2, 1));
    // A track from the far pad into the zone joins it too.
    d.board().zones[0].outline = vec![[15.0, 15.0], [25.0, 15.0], [25.0, 25.0], [15.0, 25.0]];
    d.track("MID", 0, 0.25, &[[29.2, 20.0], [24.0, 20.0]]);
    assert_eq!(status(&rats(&d), "MID"), (2, 1));
    assert_eq!(d.board().zones[0].id, z);
}

#[test]
fn a_zone_reaches_through_hole_pads_on_its_layer() {
    let mut d = Design::new();
    d.add("J1", "TH", 20.0, 40.0, &[("1", "GND"), ("2", "")]);
    d.add("J2", "TH", 40.0, 40.0, &[("1", "GND"), ("2", "")]);
    d.add("R1", "R", 30.0, 40.0, &[("1", "GND"), ("2", "")]);
    d.zone("GND", 1, &[[10.0, 30.0], [50.0, 30.0], [50.0, 50.0], [10.0, 50.0]]);
    let r = rats(&d);
    // The two through pads are in the bottom zone; the surface pad on top still needs a via.
    assert_eq!(status(&r, "GND"), (3, 2));
    assert_eq!(r.airwires.len(), 1);
    assert!(r.airwires[0].from_item == "R1 pad 1" || r.airwires[0].to_item == "R1 pad 1");
    d.track("GND", 0, 0.25, &[[29.2, 40.0], [29.2, 44.0]]);
    d.via("GND", 29.2, 44.0);
    assert_eq!(status(&rats(&d), "GND"), (3, 1));
}

#[test]
fn overlapping_zones_of_one_net_are_one_conductor() {
    let mut d = pair();
    d.zone("MID", 0, &[[15.0, 15.0], [24.0, 15.0], [24.0, 25.0], [15.0, 25.0]]);
    d.zone("MID", 0, &[[26.0, 15.0], [35.0, 15.0], [35.0, 25.0], [26.0, 25.0]]);
    assert_eq!(status(&rats(&d), "MID"), (2, 2), "two zones with a gap between them");
    d.board().zones[1].outline[0] = [23.0, 15.0];
    d.board().zones[1].outline[3] = [23.0, 25.0];
    assert_eq!(status(&rats(&d), "MID"), (2, 1));
}

#[test]
fn stray_copper_is_not_an_island() {
    let mut d = pair();
    // A piece of track of the net far away, and one between the pads that touches neither.
    d.track("MID", 0, 0.25, &[[50.0, 50.0], [60.0, 50.0]]);
    d.track("MID", 0, 0.25, &[[23.0, 20.0], [27.0, 20.0]]);
    d.via("MID", 70.0, 70.0);
    let r = rats(&d);
    assert_eq!(status(&r, "MID"), (2, 2));
    assert_eq!(r.airwires.len(), 1);
    assert_eq!((r.airwires[0].from_item.as_str(), r.airwires[0].to_item.as_str()), ("R1 pad 2", "R2 pad 1"));
}

#[test]
fn copper_of_another_net_connects_nothing() {
    let mut d = pair();
    // A track of IN lying across both MID pads is a short, not a connection.
    d.track("IN", 0, 0.25, &[[20.8, 20.0], [29.2, 20.0]]);
    assert_eq!(status(&rats(&d), "MID"), (2, 2));
    // Neither is a track without a net.
    d.board().tracks[0].net = String::new();
    assert_eq!(status(&rats(&d), "MID"), (2, 2));
}

#[test]
fn pads_of_one_net_that_overlap_are_connected() {
    let mut d = Design::new();
    d.add("R1", "R", 20.0, 20.0, &[("1", "IN"), ("2", "MID")]);
    // R2 pad 1 lands exactly on R1 pad 2.
    d.add("R2", "R", 21.6, 20.0, &[("1", "MID"), ("2", "OUT")]);
    assert_eq!(status(&rats(&d), "MID"), (2, 1));
}

#[test]
fn rotated_and_flipped_components() {
    let mut d = Design::new();
    // Turned a quarter clockwise, pad 2 points down: (20, 20.8).
    d.add("R1", "R", 20.0, 20.0, &[("1", "IN"), ("2", "MID")]).rot = 90.0;
    // On the bottom, pad 1 is on the right: (30.8, 20).
    d.add("R2", "R", 30.0, 20.0, &[("1", "MID"), ("2", "OUT")]).side = BoardSide::Bottom;
    let r = rats(&d);
    let w = &r.airwires[0];
    assert!(at(w.from, 20.0, 20.8) && at(w.to, 30.8, 20.0), "{w:?}");
    assert_eq!((w.from_item.as_str(), w.from_layer, w.to_item.as_str(), w.to_layer), ("R1 pad 2", 0, "R2 pad 1", 1));

    // A track to where the pads really are routes it; one to where they would be unturned does not.
    d.track("MID", 0, 0.25, &[[20.0, 20.8], [30.8, 20.8]]);
    d.via("MID", 30.8, 20.8);
    d.track("MID", 1, 0.25, &[[30.8, 20.8], [30.8, 20.0]]);
    assert_eq!(status(&rats(&d), "MID"), (2, 1));
    d.board().tracks[0].pts[0] = [22.0, 20.8];
    assert_eq!(status(&rats(&d), "MID"), (2, 2));
}

#[test]
fn airwires_form_a_minimum_spanning_tree() {
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
        }
    }
    let mut rng = Lcg(42);
    for round in 0..8 {
        let n = 3 + round * 3;
        let mut d = Design::new();
        d.footprint("DOT", vec![smd("1", 0.0, 0.0, 1.0, 1.0)]);
        let mut pts = Vec::new();
        for i in 0..n {
            // One pad per 10 mm cell, so that no two touch.
            let (x, y) = (5.0 + 10.0 * (i % 8) as f64 + 6.0 * rng.next(), 5.0 + 10.0 * (i / 8) as f64 + 6.0 * rng.next());
            d.add(&format!("X{}", i + 1), "DOT", x, y, &[("1", "N")]);
            pts.push([x, y]);
        }
        let r = rats(&d);
        assert_eq!(status(&r, "N"), (n, n));
        assert_eq!(r.airwires.len(), n - 1);
        assert_eq!(r.unrouted, n - 1);

        // The airwires join everything...
        let find = |p: [f64; 2]| pts.iter().position(|q| at(p, q[0], q[1])).unwrap_or_else(|| panic!("{p:?} is not a pad centre"));
        let mut group: Vec<usize> = (0..n).collect();
        for w in &r.airwires {
            let (a, b) = (group[find(w.from)], group[find(w.to)]);
            assert_ne!(a, b, "an airwire that closes a loop: {w:?}");
            group.iter_mut().filter(|g| **g == b).for_each(|g| *g = a);
        }
        assert!(group.iter().all(|g| *g == group[0]));
        // ...and no shorter set of links does (Prim's algorithm, written out here).
        let dist = |a: usize, b: usize| (pts[a][0] - pts[b][0]).hypot(pts[a][1] - pts[b][1]);
        let mut reach: Vec<f64> = (0..n).map(|i| dist(0, i)).collect();
        let mut done = vec![false; n];
        done[0] = true;
        let mut shortest = 0.0;
        for _ in 1..n {
            let next = (0..n).filter(|&i| !done[i]).min_by(|&a, &b| reach[a].total_cmp(&reach[b])).unwrap();
            shortest += reach[next];
            done[next] = true;
            for (i, r) in reach.iter_mut().enumerate() {
                *r = r.min(dist(next, i));
            }
        }
        let total: f64 = r.airwires.iter().map(|w| (w.from[0] - w.to[0]).hypot(w.from[1] - w.to[1])).sum();
        assert!((total - shortest).abs() < 1e-9, "{n} pads: {total} vs {shortest}");
    }
}

#[test]
fn output_is_ordered_by_net_name_then_position() {
    let mut d = Design::new();
    d.add("R1", "R", 60.0, 20.0, &[("1", "N10"), ("2", "N2")]);
    d.add("R2", "R", 50.0, 20.0, &[("1", "N10"), ("2", "N2")]);
    d.add("R3", "R", 40.0, 20.0, &[("1", "N10"), ("2", "N2")]);
    let r = rats(&d);
    let names: Vec<&str> = r.nets.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["N2", "N10"], "N2 sorts before N10");
    let wires: Vec<(&str, f64, f64)> = r.airwires.iter().map(|w| (w.net.as_str(), w.from[0], w.to[0])).collect();
    assert_eq!(wires, [("N2", 40.8, 50.8), ("N2", 50.8, 60.8), ("N10", 39.2, 49.2), ("N10", 49.2, 59.2)]);
    // The same board with its components listed the other way round gives the same answer.
    d.board().components.reverse();
    assert_eq!(rats(&d), r);
}

#[test]
fn no_board_no_ratsnest() {
    let mut d = pair();
    d.project.board = None;
    assert_eq!(rats(&d), Ratsnest::default());
    // An empty board has nothing to route either.
    d.project.board = Some(Board::default());
    assert_eq!(rats(&d), Ratsnest::default());
}

#[test]
fn serializes_with_camel_case_names() {
    let json = serde_json::to_value(rats(&pair())).unwrap();
    assert_eq!(json["unrouted"], 1);
    assert_eq!(json["nets"][0], serde_json::json!({ "name": "MID", "pads": 2, "islands": 2 }));
    assert_eq!(
        json["airwires"][0],
        serde_json::json!({ "net": "MID", "from": [20.8, 20.0], "to": [29.2, 20.0], "fromItem": "R1 pad 2", "toItem": "R2 pad 1", "fromLayer": 0, "toLayer": 0 })
    );
}

/// A U-shaped pad, open to the top, with its position on the left leg.
fn u_pad(number: &str) -> Pad {
    let mut pad = Pad {
        number: number.into(),
        shape: PadShape::Polygon,
        polygons: vec![vec![[-0.5, -2.0], [0.5, -2.0], [0.5, 1.0], [3.5, 1.0], [3.5, -2.0], [4.5, -2.0], [4.5, 2.0], [-0.5, 2.0]]],
        ..Default::default()
    };
    pad.fit_polygons();
    pad
}

#[test]
fn a_free_form_pad_is_one_pad() {
    let mut d = Design::new();
    d.footprint("U", vec![u_pad("1")]);
    d.footprint("DOT", vec![smd("1", 0.0, 0.0, 0.5, 0.5)]);
    d.add("U1", "U", 40.0, 40.0, &[("1", "A")]);
    d.add("TP1", "DOT", 60.0, 40.0, &[("1", "A")]);
    let r = rats(&d);
    assert_eq!(status(&r, "A"), (2, 2), "its pieces are not pads of their own");
    // The airwire starts at the pad's position, not at the middle of one of its pieces.
    assert!(at(r.airwires[0].from, 40.0, 40.0) || at(r.airwires[0].to, 40.0, 40.0), "{:?}", r.airwires);
    // A track that reaches the other leg connects it.
    d.track("A", 0, 0.25, &[[60.0, 40.0], [44.0, 40.0]]);
    assert_eq!(status(&rats(&d), "A"), (2, 1));
}

#[test]
fn the_notch_of_a_free_form_pad_is_free() {
    let mut d = Design::new();
    d.footprint("U", vec![u_pad("1")]);
    d.footprint("DOT", vec![smd("1", 0.0, 0.0, 0.5, 0.5)]);
    d.add("U1", "U", 40.0, 40.0, &[("1", "A")]);
    d.add("TP1", "DOT", 60.0, 60.0, &[("1", "A")]);
    d.add("TP2", "DOT", 42.0, 39.0, &[("1", "B")]);
    d.board().rules.component_clearance = 0.0;
    let shorts = |d: &Design| of(&d.drc(), "short").len() + of(&d.drc(), "clearance").len();
    assert_eq!(shorts(&d), 0, "inside the U, clear of its legs: {:#?}", d.drc().issues);
    // On the bottom the U is mirrored: the same place is now outside it, and its leg is elsewhere.
    d.board().components.iter_mut().find(|c| c.reference == "TP2").unwrap().x = 43.9;
    assert_eq!(shorts(&d), 1, "on the right leg");
    for c in d.board().components.iter_mut().filter(|c| c.reference != "TP1") {
        c.side = BoardSide::Bottom;
    }
    assert_eq!(shorts(&d), 0, "mirrored away from it");
    d.board().components.iter_mut().find(|c| c.reference == "TP2").unwrap().x = 36.1;
    assert_eq!(shorts(&d), 1, "the leg is on the left now");
}

#[test]
fn paste_windows_share_out_the_coverage() {
    let pad = Pad { paste: Some(Paste { coverage: 0.64, cols: 2, rows: 1 }), ..smd("1", 0.0, 0.0, 4.0, 1.0) };
    let w = pad.paste_windows();
    assert_eq!(w.len(), 2);
    assert!(near(w[0][0], -1.0) && near(w[1][0], 1.0) && near(w[0][2], 1.6) && near(w[0][3], 0.8), "{w:?}");
    assert_eq!(smd("1", 0.0, 0.0, 4.0, 1.0).paste_windows(), [[0.0, 0.0, 4.0, 1.0]]);
    assert!(Pad { paste: Some(Paste::NONE), ..pad }.paste_windows().is_empty());
    assert!(through("1", 0.0, 0.0, 1.6, 0.8).paste_windows().is_empty());
}

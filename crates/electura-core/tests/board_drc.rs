//! The design rule check on small hand-built boards: every rule with a board that breaks it and
//! one that does not.

mod board_common;

use board_common::*;
use electura_core::board::copper_items;
use electura_core::drc::{check, DrcReport};
use electura_core::netlist::{netlist, Severity};
use electura_core::*;

fn class(d: &mut Design, name: &str, nets: &[&str], clearance: Option<f64>, track_width: Option<f64>) {
    let nets = nets.iter().map(|n| n.to_string()).collect();
    d.board().rules.classes.insert(name.into(), NetClass { nets, clearance, track_width, ..Default::default() });
}

fn track_mut<'a>(d: &'a mut Design, id: &str) -> &'a mut Track {
    d.board().tracks.iter_mut().find(|t| t.id == id).expect("track")
}

fn via_mut<'a>(d: &'a mut Design, id: &str) -> &'a mut Via {
    d.board().vias.iter_mut().find(|v| v.id == id).expect("via")
}

fn component<'a>(d: &'a mut Design, reference: &str) -> &'a mut BoardComponent {
    d.board().components.iter_mut().find(|c| c.reference == reference).expect("component")
}

// ---------------------------------------------------------------------------------------------
// The report as a whole

#[test]
fn a_clean_board_has_no_findings() {
    let r = clean().drc();
    assert!(r.issues.is_empty(), "{:#?}", r.issues);
    assert_eq!((r.errors, r.warnings, r.ratsnest.unrouted), (0, 0, 0));
    assert_eq!(r.ratsnest.nets.len(), 1);
}

#[test]
fn no_board_gives_an_empty_report() {
    let mut d = clean();
    d.project.board = None;
    assert_eq!(d.drc(), DrcReport::default());
    // A board with nothing on it has nothing wrong either, outline or not.
    d.project.board = Some(Board::default());
    d.project.sheets[0].parts.clear();
    d.project.sheets[0].labels.clear();
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
}

#[test]
fn the_report_serializes_like_the_other_reports() {
    let mut d = clean();
    d.board().tracks.clear();
    let json = serde_json::to_value(d.drc()).unwrap();
    assert_eq!(json["errors"], 1);
    assert_eq!(json["warnings"], 0);
    assert_eq!(json["ratsnest"]["unrouted"], 1);
    assert_eq!(
        json["issues"][0],
        serde_json::json!({
            "severity": "error",
            "code": "unrouted",
            "message": "MID: R1 pad 2 and R2 pad 1 are not connected yet.",
            "x": 25.0,
            "y": 20.0,
            "layer": 0,
            "items": ["R1", "R2"],
        })
    );
}

#[test]
fn findings_are_sorted_errors_first_then_by_code_and_place() {
    let mut d = clean();
    d.board().tracks.clear();
    d.add("R3", "R", 60.0, 20.0, &[("1", "MID"), ("2", "")]);
    d.place("R9", "R", 80.0, 60.0);
    d.place("R8", "R", 70.0, 60.0);
    d.track("MID", 0, 0.1, &[[50.0, 50.0], [55.0, 50.0]]);
    d.track("MID", 0, 0.1, &[[40.0, 50.0], [45.0, 50.0]]);
    let r = d.drc();
    let got: Vec<(&str, f64)> = r.issues.iter().map(|i| (i.code.as_str(), i.x.unwrap_or(-1.0))).collect();
    assert_eq!(
        got,
        [
            ("track-width", 42.5),
            ("track-width", 52.5),
            ("unrouted", 25.0),
            ("unrouted", 44.2),
            ("not-in-schematic", 70.0),
            ("not-in-schematic", 80.0),
            ("track-dangling", 40.0),
            ("track-dangling", 45.0),
            ("track-dangling", 50.0),
            ("track-dangling", 55.0),
        ]
    );
    assert_eq!((r.errors, r.warnings), (4, 6));
    assert!(r.issues.iter().take(4).all(|i| i.severity == Severity::Error));
    // The same board gives the same report, and so does the board with its lists reversed.
    assert_eq!(d.drc(), r);
    d.board().components.reverse();
    d.board().tracks.reverse();
    assert_eq!(d.drc().issues, r.issues);
}

// ---------------------------------------------------------------------------------------------
// Shorts

#[test]
fn short_between_a_track_and_a_pad_of_another_net() {
    let mut d = clean();
    // From R1 pad 1 (IN) around to R2 pad 1 (MID).
    let t = d.track("IN", 0, 0.25, &[[19.2, 20.0], [19.2, 22.0], [29.2, 22.0], [29.2, 20.5]]);
    let r = d.drc();
    let short = one(&r, "short");
    assert_eq!(short.severity, Severity::Error);
    assert_eq!(short.message, "Track on IN touches R2 pad 1: nets IN and MID are shorted. Move them apart.");
    assert_eq!(short.items, [t, "R2".to_string()]);
    assert_eq!(short.layer, Some(0));
    let (x, y) = (short.x.unwrap(), short.y.unwrap());
    assert!((28.8..=29.6).contains(&x) && (19.55..=20.5).contains(&y), "the marker is on the pad: {x}, {y}");
    assert!(of(&r, "clearance").is_empty(), "a short is not also a clearance problem");
}

#[test]
fn a_pair_is_reported_once_however_often_it_touches() {
    let mut d = clean();
    // A track of IN that crosses the MID track three times.
    d.track("IN", 0, 0.25, &[[19.2, 20.0], [19.2, 18.0], [23.0, 18.0], [23.0, 22.0], [25.0, 22.0], [25.0, 18.0], [27.0, 18.0], [27.0, 22.0]]);
    let r = d.drc();
    let short = one(&r, "short");
    assert_eq!(short.message, "Track on MID touches a track on IN: nets MID and IN are shorted. Move them apart.");
    assert!(of(&r, "clearance").is_empty());
}

#[test]
fn short_with_a_pad_that_is_not_in_the_schematic() {
    let mut d = clean();
    // A footprint with a third pad the symbol has no pin for.
    d.footprint("RM", vec![smd("1", -0.8, 0.0, 0.8, 0.9), smd("2", 0.8, 0.0, 0.8, 0.9), smd("MP", 0.0, 1.5, 0.5, 0.5)]);
    d.add("R3", "RM", 50.0, 50.0, &[("1", "IN"), ("2", "")]);
    d.track("IN", 0, 0.25, &[[19.2, 20.0], [19.2, 50.0], [49.2, 50.0]]);
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
    d.track("IN", 0, 0.25, &[[49.2, 50.0], [49.2, 51.5], [50.0, 51.5]]);
    let r = d.drc();
    // (The end on the mounting pad reaches nothing of its own net, which is reported as well.)
    assert_eq!(codes(&r), ["short", "track-dangling"]);
    assert_eq!(
        r.issues[0].message,
        "Track on IN touches R3 pad MP, which is not connected in the schematic. Move them apart, or connect the pad to IN in the schematic."
    );
}

#[test]
fn short_between_pads_and_with_a_via() {
    let mut d = clean();
    // R3 pad 1 lands on R1 pad 1: two nets, one piece of copper.
    d.add("R3", "R", 20.0 - 1.6, 20.0, &[("1", ""), ("2", "OTHER")]);
    let r = d.drc();
    assert_eq!(one(&r, "short").message, "R1 pad 1 touches R3 pad 2: nets IN and OTHER are shorted. Move them apart.");
    assert_eq!(one(&r, "short").items, ["R1", "R3"]);

    let mut d = clean();
    d.via("IN", 25.0, 20.0);
    let r = d.drc();
    assert_eq!(one(&r, "short").message, "Track on MID touches a via on IN: nets MID and IN are shorted. Move them apart.");

    // A pin that nothing is wired to has a net of its own in the netlist; the message does not
    // bother the reader with its made-up name.
    let mut d = clean();
    d.add("R3", "R", 25.0, 20.5, &[("1", ""), ("2", "")]);
    let r = d.drc();
    let shorts: Vec<&str> = of(&r, "short").iter().map(|i| i.message.as_str()).collect();
    assert_eq!(
        shorts,
        [
            "Track on MID touches R3 pad 1, which is not connected in the schematic. Move them apart, or connect the pad to MID in the schematic.",
            "Track on MID touches R3 pad 2, which is not connected in the schematic. Move them apart, or connect the pad to MID in the schematic.",
        ]
    );
}

#[test]
fn shorts_and_clearance_match_comparing_everything() {
    // Tracks and vias scattered at random over two layers and five nets, checked against a
    // comparison of every copper item with every other one.
    use electura_core::board::Owner;
    use electura_core::geom::clearance;
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
        }
    }
    let mut rng = Lcg(2026);
    let mut d = Design::new();
    d.board().outline = vec![[-10.0, -10.0], [70.0, -10.0], [70.0, 70.0], [-10.0, 70.0]];
    class(&mut d, "Wide", &["N3"], Some(0.6), None);
    let nets = ["N1", "N2", "N3", "N4", "N5"];
    for (i, net) in nets.iter().enumerate() {
        d.add(&format!("R{}", i + 1), "R", -5.0, 5.0 * i as f64, &[("1", net), ("2", "")]);
    }
    for i in 0..400 {
        let net = nets[i % nets.len()];
        let (x, y) = (60.0 * rng.next(), 60.0 * rng.next());
        if i % 4 == 0 {
            d.via(net, x, y);
        } else {
            let mid = [x + 6.0 * rng.next() - 3.0, y + 6.0 * rng.next() - 3.0];
            let end = [mid[0] + 6.0 * rng.next() - 3.0, mid[1] + 6.0 * rng.next() - 3.0];
            d.track(net, i % 2, 0.1 + 0.4 * rng.next(), &[[x, y], mid, end]);
        }
    }
    let r = d.drc();
    let mut got: Vec<(String, String, &str)> = r
        .issues
        .iter()
        .filter(|i| i.code == "short" || i.code == "clearance")
        .map(|i| {
            let (a, b) = (i.items[0].clone(), i.items[1].clone());
            if a < b { (a, b, i.code.as_str()) } else { (b, a, i.code.as_str()) }
        })
        .collect();
    got.sort();

    let items = copper_items(&d.project, &netlist(&d.project));
    let rule = |net: &str| -> f64 { if net == "N3" { 0.6 } else { 0.2 } };
    let mut worst: std::collections::BTreeMap<(String, String), (f64, f64)> = std::collections::BTreeMap::new();
    for (i, a) in items.iter().enumerate() {
        for b in &items[i + 1..] {
            let (ia, ib) = (a.owner.item().to_string(), b.owner.item().to_string());
            if a.net == b.net || !a.shares_layer(b) || ia == ib || matches!((&a.owner, &b.owner), (Owner::Pad { .. }, Owner::Pad { .. })) {
                continue;
            }
            let gap = clearance(&a.shape, &b.shape);
            let key = if ia < ib { (ia, ib) } else { (ib, ia) };
            let entry = worst.entry(key).or_insert((f64::INFINITY, 0.0));
            if gap < entry.0 {
                *entry = (gap, rule(&a.net).max(rule(&b.net)));
            }
        }
    }
    let mut expected: Vec<(String, String, &str)> = worst
        .into_iter()
        .filter(|(_, (gap, rule))| *gap < rule - 1e-6)
        .map(|((a, b), (gap, _))| (a, b, if gap <= 1e-6 { "short" } else { "clearance" }))
        .collect();
    expected.sort();
    assert!(expected.iter().filter(|e| e.2 == "short").count() > 20 && expected.iter().filter(|e| e.2 == "clearance").count() > 20, "{}", expected.len());
    assert_eq!(got, expected);
}

#[test]
fn copper_on_different_layers_does_not_short() {
    let mut d = clean();
    // Under the pads of R2, on the bottom.
    d.add("R3", "R", 40.0, 30.0, &[("1", "IN"), ("2", "")]).side = BoardSide::Bottom;
    d.via("IN", 19.2, 20.0);
    d.track("IN", 1, 0.25, &[[19.2, 20.0], [19.2, 30.0], [29.2, 30.0], [29.2, 15.0], [40.8, 15.0], [40.8, 30.0]]);
    let r = d.drc();
    assert!(r.issues.is_empty(), "{:#?}", r.issues);
    // The same track on the top layer runs through R2 pad 1 and the track that ends there.
    d.board().tracks[1].layer = 0;
    assert_eq!(of(&d.drc(), "short").len(), 2, "{:#?}", d.drc().issues);
}

#[test]
fn through_hole_pads_are_on_every_layer() {
    let mut d = clean();
    d.add("J1", "TH", 50.0, 50.0, &[("1", "A"), ("2", "B")]);
    // Through J1 pad 2 on the bottom layer, with a track of the net of pad 1.
    let t = d.track("A", 1, 0.25, &[[47.46, 50.0], [47.46, 52.0], [52.54, 52.0], [52.54, 50.8]]);
    let r = d.drc();
    let short = one(&r, "short");
    assert_eq!(short.message, "Track on A touches J1 pad 2: nets A and B are shorted. Move them apart.");
    assert_eq!(short.layer, Some(1));
    // Kept away from the pad, but less than the clearance.
    track_mut(&mut d, &t).pts[3] = [52.54, 51.025];
    let r = d.drc();
    assert!(of(&r, "short").is_empty());
    let c = one(&r, "clearance");
    assert_eq!(c.message, "Track on A is 0.10 mm from J1 pad 2; the rule is 0.20 mm.");
    assert_eq!(c.layer, Some(1));
}

// ---------------------------------------------------------------------------------------------
// Clearance

/// The clean board plus a GND track along y = `y` that passes above the pads of R1 and R2
/// (their top edge is at y = 19.55).
fn with_gnd_track(y: f64) -> (Design, String) {
    let mut d = clean();
    d.add("R8", "R", 10.0, y, &[("1", ""), ("2", "GND")]);
    d.add("R9", "R", 40.0, y, &[("1", "GND"), ("2", "")]);
    let t = d.track("GND", 0, 0.25, &[[10.8, y], [39.2, y]]);
    (d, t)
}

#[test]
fn clearance_between_a_track_and_pads() {
    // 0.12 mm of air between the track's edge and the pads.
    let (d, t) = with_gnd_track(19.55 - 0.12 - 0.125);
    let r = d.drc();
    assert_eq!(codes(&r), ["clearance"; 4], "{:#?}", r.issues);
    let messages: Vec<&str> = r.issues.iter().map(|i| i.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "Track on GND is 0.12 mm from R1 pad 1; the rule is 0.20 mm.",
            "Track on GND is 0.12 mm from R1 pad 2; the rule is 0.20 mm.",
            "Track on GND is 0.12 mm from R2 pad 1; the rule is 0.20 mm.",
            "Track on GND is 0.12 mm from R2 pad 2; the rule is 0.20 mm.",
        ]
    );
    let c = &r.issues[1];
    assert_eq!(c.severity, Severity::Error);
    assert_eq!(c.items, [t, "R1".to_string()]);
    assert_eq!(c.layer, Some(0));
    // The marker sits in the gap, above the pad.
    assert!((20.4..=21.2).contains(&c.x.unwrap()) && near(c.y.unwrap(), 19.55 - 0.06), "{c:?}");
    assert_eq!(r.errors, 4);
}

#[test]
fn clearance_at_the_rule_is_fine() {
    for gap in [0.2, 0.25, 1.0] {
        let (d, _) = with_gnd_track(19.55 - gap - 0.125);
        assert!(d.drc().issues.is_empty(), "gap {gap}: {:#?}", d.drc().issues);
    }
    // Just under it is not, and the numbers in the message still tell the two apart.
    let (d, _) = with_gnd_track(19.55 - 0.196 - 0.125);
    let r = d.drc();
    assert_eq!(r.issues[1].message, "Track on GND is 0.196 mm from R1 pad 2; the rule is 0.200 mm.");
    // A board that asks for less is content with 0.12 mm.
    let (mut d, _) = with_gnd_track(19.55 - 0.12 - 0.125);
    d.board().rules.clearance = 0.1;
    assert!(d.drc().issues.is_empty());
}

#[test]
fn a_net_class_can_ask_for_more_clearance() {
    let (mut d, _) = with_gnd_track(19.55 - 0.3 - 0.125);
    assert!(d.drc().issues.is_empty());
    class(&mut d, "HV", &["GN*"], Some(0.5), None);
    let r = d.drc();
    assert_eq!(codes(&r), ["clearance"; 4]);
    assert_eq!(r.issues[0].message, "Track on GND is 0.30 mm from R1 pad 1; net class HV asks for 0.50 mm.");
    // The larger of the two nets' rules counts, whichever side it is on.
    class(&mut d, "HV", &["MID", "IN"], Some(0.5), None);
    let r = d.drc();
    let pads: Vec<&str> = r.issues.iter().map(|i| i.message.split(" from ").nth(1).unwrap().split(';').next().unwrap()).collect();
    assert_eq!(pads, ["R1 pad 1", "R1 pad 2", "R2 pad 1"], "R2 pad 2 is on OUT, which is not in the class");
    // A class without a clearance of its own changes nothing.
    class(&mut d, "HV", &["*"], None, None);
    assert!(d.drc().issues.is_empty());
}

#[test]
fn two_long_tracks_side_by_side_are_one_finding() {
    let mut d = clean();
    d.add("R8", "R", 10.0, 30.0, &[("1", ""), ("2", "A")]);
    d.add("R9", "R", 60.0, 30.0, &[("1", "A"), ("2", "")]);
    d.add("R6", "R", 10.0, 34.0, &[("1", ""), ("2", "B")]);
    d.add("R7", "R", 60.0, 34.0, &[("1", "B"), ("2", "")]);
    let a = d.track("A", 0, 0.25, &[[10.8, 30.0], [20.0, 31.0], [30.0, 31.0], [40.0, 31.0], [50.0, 31.0], [59.2, 30.0]]);
    let b = d.track("B", 0, 0.25, &[[10.8, 34.0], [20.0, 31.4], [30.0, 31.4], [40.0, 31.35], [50.0, 31.4], [59.2, 34.0]]);
    let r = d.drc();
    let c = one(&r, "clearance");
    // The closest place is reported: 0.35 mm between the centre lines at x = 40.
    assert_eq!(c.message, "Track on A is 0.10 mm from a track on B; the rule is 0.20 mm.");
    assert_eq!(c.items, [a, b]);
    assert!(near(c.x.unwrap(), 40.0), "{c:?}");
    assert_eq!(codes(&r), ["clearance"]);
}

#[test]
fn an_unconnected_pad_needs_clearance_too() {
    let mut d = clean();
    d.footprint("RM", vec![smd("1", -0.8, 0.0, 0.8, 0.9), smd("2", 0.8, 0.0, 0.8, 0.9), smd("MP", 0.0, 1.5, 0.5, 0.5)]);
    d.add("R3", "RM", 50.0, 50.0, &[("1", "IN"), ("2", "")]);
    d.add("R4", "R", 54.0, 51.975, &[("1", "IN"), ("2", "")]);
    // On to R4, past the mounting pad (its lower edge is at y = 51.75) at 0.1 mm.
    d.track("IN", 0, 0.25, &[[19.2, 20.0], [19.2, 50.0], [49.2, 50.0], [49.2, 51.975], [53.2, 51.975]]);
    let r = d.drc();
    assert_eq!(codes(&r), ["clearance"]);
    assert_eq!(r.issues[0].message, "Track on IN is 0.10 mm from R3 pad MP; the rule is 0.20 mm.");
}

#[test]
fn clearance_follows_rotated_pads() {
    // Above R1 at y = 18.575: far from the pads as they are (top edge 19.55)...
    let mut d = clean();
    d.board().tracks.clear();
    d.add("R8", "R", 10.0, 18.575, &[("1", ""), ("2", "GND")]);
    d.add("R9", "R", 25.0, 18.575, &[("1", "GND"), ("2", "")]);
    d.track("GND", 0, 0.25, &[[10.8, 18.575], [24.2, 18.575]]);
    assert_eq!(codes(&d.drc()), ["unrouted"]);
    // ...but with R1 turned a quarter, its pad 1 reaches up to y = 18.8: 0.1 mm from the track.
    component(&mut d, "R1").rot = 90.0;
    let r = d.drc();
    assert_eq!(one(&r, "clearance").message, "Track on GND is 0.10 mm from R1 pad 1; the rule is 0.20 mm.");
    // Turned the other way it is pad 2 that is up there.
    component(&mut d, "R1").rot = 270.0;
    assert_eq!(one(&d.drc(), "clearance").message, "Track on GND is 0.10 mm from R1 pad 2; the rule is 0.20 mm.");
    // At 45 degrees a corner of each pad points up; pad 1 (upper left) comes within reach.
    component(&mut d, "R1").rot = 45.0;
    let corner = 20.0 - (0.8 + 0.4 + 0.45) * 45f64.to_radians().sin();
    let c = d.drc();
    let c = one(&c, "clearance");
    assert!(c.message.starts_with("Track on GND is ") && c.message.contains(" from R1 pad 1;"), "{c:?}");
    assert!(near(c.y.unwrap(), (corner + 18.7) / 2.0), "{c:?}, corner at {corner}");
}

#[test]
fn bottom_side_components_keep_their_distance_on_the_bottom() {
    let mut d = clean();
    d.add("R3", "R", 50.0, 50.0, &[("1", "A"), ("2", "")]).side = BoardSide::Bottom;
    d.add("R4", "R", 60.0, 50.0, &[("1", ""), ("2", "A")]).side = BoardSide::Bottom;
    // Mirrored: R3 pad 1 at (50.8, 50), R4 pad 2 at (59.2, 50). A straight track between them.
    d.track("A", 1, 0.25, &[[50.8, 50.0], [59.2, 50.0]]);
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
    // A track of another net on the top, right over the bottom pads: fine.
    d.add("R5", "R", 45.0, 50.0, &[("1", ""), ("2", "B")]);
    d.add("R6", "R", 65.0, 50.0, &[("1", "B"), ("2", "")]);
    let t = d.track("B", 0, 0.25, &[[45.8, 50.0], [64.2, 50.0]]);
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
    // Moved to the bottom it runs through R3, R4 and the track between them.
    track_mut(&mut d, &t).layer = 1;
    let r = d.drc();
    assert_eq!(of(&r, "short").len(), 5, "{:#?}", r.issues);
    assert!(of(&r, "short").iter().all(|i| i.layer == Some(1)));
}

#[test]
fn fine_pitch_footprints_get_one_warning() {
    let mut d = clean();
    // Four pads of 0.25 mm at a pitch of 0.4 mm: 0.15 mm between neighbours.
    let pads = (0..4).map(|i| smd(&(i + 1).to_string(), -0.6 + 0.4 * i as f64, 0.0, 0.25, 1.0)).collect();
    d.footprint("FINE", pads);
    d.add("U1", "FINE", 50.0, 50.0, &[("1", "A"), ("2", "B"), ("3", "C"), ("4", "D")]);
    let r = d.drc();
    assert_eq!(codes(&r), ["clearance-footprint"]);
    let w = &r.issues[0];
    assert_eq!(w.severity, Severity::Warning);
    assert_eq!(
        w.message,
        "U1: pads 1 and 2 are 0.15 mm apart; the rule is 0.20 mm (so are 2 more pairs of its pads). The footprint is finer than the rule allows: lower the clearance or choose another footprint."
    );
    assert_eq!(w.items, ["U1"]);
    assert!(near(w.x.unwrap(), 49.6) && w.layer == Some(0), "{w:?}");
    assert_eq!((r.errors, r.warnings), (0, 1));
    // A rule the footprint meets, and the warning is gone.
    d.board().rules.clearance = 0.15;
    assert!(d.drc().issues.is_empty());
}

// ---------------------------------------------------------------------------------------------
// Widths, drills, rings

#[test]
fn track_width() {
    let mut d = clean();
    d.board().tracks[0].width = 0.1;
    let r = d.drc();
    assert_eq!(codes(&r), ["track-width"]);
    assert_eq!(r.issues[0].message, "A track on MID is 0.10 mm wide; the minimum is 0.15 mm.");
    assert_eq!((r.issues[0].severity, r.issues[0].layer), (Severity::Error, Some(0)));
    assert_eq!(r.issues[0].items, [d.project.board.as_ref().unwrap().tracks[0].id.clone()]);
    d.board().tracks[0].width = 0.15;
    assert!(d.drc().issues.is_empty());
}

#[test]
fn track_width_of_a_net_class() {
    let mut d = clean();
    class(&mut d, "Power", &["MID", "+*"], None, Some(0.5));
    let r = d.drc();
    assert_eq!(codes(&r), ["track-width-class"]);
    assert_eq!(r.issues[0].message, "A track on MID is 0.25 mm wide; net class Power asks for 0.50 mm.");
    assert_eq!(r.issues[0].severity, Severity::Warning);
    d.board().tracks[0].width = 0.5;
    assert!(d.drc().issues.is_empty());
    // Below the board minimum is the error, and only that.
    d.board().tracks[0].width = 0.1;
    assert_eq!(codes(&d.drc()), ["track-width"]);
    // A class that sets no width, or a net outside the class, asks for nothing: the board's
    // default width is where new tracks start, not a rule.
    d.board().tracks[0].width = 0.2;
    class(&mut d, "Power", &["MID"], Some(0.2), None);
    assert!(d.drc().issues.is_empty());
    class(&mut d, "Power", &["+*"], None, Some(0.5));
    assert!(d.drc().issues.is_empty());
}

#[test]
fn via_size_drill_and_ring() {
    let mut d = clean();
    let v = d.via("MID", 25.0, 20.0);
    assert!(d.drc().issues.is_empty(), "a 0.6 mm via with a 0.3 mm drill is fine: {:#?}", d.drc().issues);

    (via_mut(&mut d, &v).diameter, via_mut(&mut d, &v).drill) = (0.3, 0.3);
    let r = d.drc();
    assert_eq!(codes(&r), ["via-size"], "no ring finding on top of it");
    assert_eq!(
        r.issues[0].message,
        "A via on MID is 0.30 mm across with a 0.30 mm drill: no copper is left around the hole. Make it larger than its drill."
    );
    assert_eq!((r.issues[0].severity, r.issues[0].x, r.issues[0].y), (Severity::Error, Some(25.0), Some(20.0)));
    assert_eq!(r.issues[0].items, std::slice::from_ref(&v));

    (via_mut(&mut d, &v).diameter, via_mut(&mut d, &v).drill) = (0.6, 0.2);
    let r = d.drc();
    assert_eq!(codes(&r), ["drill-size"]);
    assert_eq!(r.issues[0].message, "A via on MID has a 0.20 mm drill; the minimum is 0.30 mm.");

    (via_mut(&mut d, &v).diameter, via_mut(&mut d, &v).drill) = (0.5, 0.3);
    let r = d.drc();
    assert_eq!(codes(&r), ["annular-ring"]);
    assert_eq!(r.issues[0].message, "A via on MID has a copper ring of 0.10 mm around its drill; the minimum is 0.13 mm.");

    // A ring of exactly the minimum passes.
    (via_mut(&mut d, &v).diameter, via_mut(&mut d, &v).drill) = (0.56, 0.3);
    assert!(d.drc().issues.is_empty());
}

#[test]
fn pad_drill_and_ring() {
    let mut d = clean();
    d.add("J1", "TH", 50.0, 50.0, &[("1", ""), ("2", "")]);
    assert!(d.drc().issues.is_empty(), "1.6 mm pads with a 0.8 mm drill are fine");

    // 1.0 mm pads with a 0.8 mm drill: 0.1 mm of copper around the hole.
    d.footprint("THIN", vec![through("1", -2.54, 0.0, 1.0, 0.8), through("2", 2.54, 0.0, 1.0, 0.8)]);
    d.add("J2", "THIN", 50.0, 60.0, &[("1", ""), ("2", "")]);
    let r = d.drc();
    assert_eq!(codes(&r), ["annular-ring"], "one finding for the component, not one per pad");
    assert_eq!(
        r.issues[0].message,
        "J2 pad 1 has a copper ring of 0.10 mm around its drill; the minimum is 0.13 mm (1 more pad of it likewise)."
    );
    assert_eq!((r.issues[0].x, r.issues[0].y, r.issues[0].layer), (Some(47.46), Some(60.0), None));
    assert_eq!(r.issues[0].items, ["J2"]);

    // A drill the factory cannot make, in a plated pad and in a plain hole.
    let mut d = clean();
    let hole = Pad { number: String::new(), shape: PadShape::Round, kind: PadKind::Npth, x: 0.0, y: 3.0, w: 0.2, h: 0.2, drill: Some(0.2), ..Default::default() };
    d.footprint("TINY", vec![through("1", -2.54, 0.0, 1.6, 0.25), through("2", 2.54, 0.0, 1.6, 0.8), hole]);
    d.add("J3", "TINY", 50.0, 50.0, &[("1", ""), ("2", "")]);
    let r = d.drc();
    assert_eq!(codes(&r), ["drill-size"]);
    assert_eq!(r.issues[0].message, "J3 pad  has a 0.20 mm drill; the minimum is 0.30 mm (1 more pad of it likewise).");

    // An oval pad with a slot: the ring at the ends of the slot counts as well.
    let mut d = clean();
    let slotted = |slot: f64| Pad { shape: PadShape::Oval, h: 2.6, slot: Some(slot), ..through("1", 0.0, 0.0, 1.6, 0.8) };
    d.footprint("SLOT", vec![slotted(1.8)]);
    d.add("J4", "SLOT", 50.0, 50.0, &[("1", "")]);
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
    d.footprint("SLOT", vec![slotted(2.4)]);
    let r = d.drc();
    assert_eq!(codes(&r), ["annular-ring"]);
    assert!(r.issues[0].message.starts_with("J4 pad 1 has a copper ring of 0.10 mm"), "{}", r.issues[0].message);
}

// ---------------------------------------------------------------------------------------------
// Board edge

#[test]
fn copper_near_the_board_edge() {
    let mut d = clean();
    // A branch of the MID track up to 0.2 mm from the top edge (its end cap reaches y = 0.2).
    let t = d.track("MID", 0, 0.25, &[[25.0, 20.0], [25.0, 0.325]]);
    let r = d.drc();
    let e = one(&r, "edge-clearance");
    assert_eq!(e.message, "Track on MID is 0.20 mm from the board edge; the rule is 0.30 mm.");
    assert_eq!((e.severity, e.layer), (Severity::Error, Some(0)));
    assert_eq!(e.items, std::slice::from_ref(&t));
    assert_eq!(e.y, Some(0.0), "the marker is on the edge: {e:?}");

    // At the rule it is fine.
    track_mut(&mut d, &t).pts[1] = [25.0, 0.425];
    assert!(of(&d.drc(), "edge-clearance").is_empty());
    // Across the edge.
    track_mut(&mut d, &t).pts[1] = [25.0, -2.0];
    assert_eq!(one(&d.drc(), "edge-clearance").message, "Track on MID crosses the board edge. Keep it 0.30 mm inside the outline.");
    // A via beyond it.
    d.board().tracks.pop();
    d.via("MID", -5.0, 20.0);
    let r = d.drc();
    let e = one(&r, "edge-clearance");
    assert_eq!(e.message, "Via on MID is outside the board outline.");
    assert_eq!((e.x, e.y), (Some(-5.0), Some(20.0)));
}

#[test]
fn pads_near_the_board_edge() {
    let mut d = Design::new();
    // The pads' top edge is 0.2 mm from the top edge of the board.
    d.add("R1", "R", 20.0, 0.65, &[("1", ""), ("2", "")]);
    let r = d.drc();
    assert_eq!(codes(&r), ["edge-clearance", "edge-clearance"], "{:#?}", r.issues);
    assert_eq!(r.issues[0].message, "R1 pad 1 is 0.20 mm from the board edge; the rule is 0.30 mm.");
    assert_eq!(r.issues[1].message, "R1 pad 2 is 0.20 mm from the board edge; the rule is 0.30 mm.");
    assert_eq!(r.issues[0].items, ["R1"]);
    component(&mut d, "R1").y = 0.75;
    assert!(d.drc().issues.is_empty());
}

#[test]
fn a_notch_in_the_outline_counts() {
    let mut d = Design::new();
    // An L-shaped board: the upper right quarter is cut away.
    d.board().outline = vec![[0.0, 0.0], [50.0, 0.0], [50.0, 40.0], [100.0, 40.0], [100.0, 80.0], [0.0, 80.0]];
    d.add("R1", "R", 40.0, 30.0, &[("1", ""), ("2", "N")]);
    d.add("R2", "R", 60.0, 50.0, &[("1", "N"), ("2", "")]);
    // Around the inner corner, inside the board.
    let t = d.track("N", 0, 0.25, &[[40.8, 30.0], [40.8, 50.0], [59.2, 50.0]]);
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
    // Straight across: both ends are on the board, the middle is not.
    track_mut(&mut d, &t).pts = vec![[40.8, 30.0], [59.2, 50.0]];
    let r = d.drc();
    assert_eq!(codes(&r), ["edge-clearance"]);
    assert_eq!(r.issues[0].message, "Track on N crosses the board edge. Keep it 0.30 mm inside the outline.");
}

#[test]
fn components_off_the_board() {
    let mut d = clean();
    // Over the right edge: the box reaches to x = 100.7, pad 2 hangs over the edge.
    d.add("R3", "R", 99.5, 40.0, &[("1", ""), ("2", "")]);
    let r = d.drc();
    assert_eq!(codes(&r), ["outside-board"], "the pad over the edge is part of the same finding: {:#?}", r.issues);
    let o = &r.issues[0];
    assert_eq!(o.message, "R3 reaches 0.70 mm over the board edge. Move it fully onto the board.");
    assert_eq!((o.severity, o.x, o.y, o.layer), (Severity::Error, Some(100.0), Some(40.0), Some(0)));
    assert_eq!(o.items, ["R3"]);

    // Where new components wait: below the board.
    component(&mut d, "R3").y = 90.0;
    component(&mut d, "R3").side = BoardSide::Bottom;
    let r = d.drc();
    assert_eq!(codes(&r), ["outside-board"]);
    assert_eq!(r.issues[0].message, "R3 is outside the board outline. Move it onto the board.");
    assert_eq!((r.issues[0].x, r.issues[0].y, r.issues[0].layer), (Some(99.5), Some(90.0), Some(1)));

    // On the board, but with its copper too close to the edge: that is the copper's finding.
    component(&mut d, "R3").y = 40.0;
    component(&mut d, "R3").x = 98.6;
    let r = d.drc();
    assert_eq!(codes(&r), ["edge-clearance"]);
    assert_eq!(r.issues[0].message, "R3 pad 1 is 0.20 mm from the board edge; the rule is 0.30 mm.");
    // Touching the edge with the box is still on the board.
    d.board().rules.edge_clearance = 0.0;
    component(&mut d, "R3").x = 98.75;
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
}

#[test]
fn a_board_without_an_outline() {
    let mut d = clean();
    d.board().outline.clear();
    let r = d.drc();
    assert_eq!(codes(&r), ["no-outline"]);
    assert_eq!(r.issues[0].severity, Severity::Warning);
    assert_eq!((r.issues[0].x, r.issues[0].layer), (None, None));
    // Two points are no outline either.
    d.board().outline = vec![[0.0, 0.0], [100.0, 80.0]];
    assert_eq!(codes(&d.drc()), ["no-outline"]);
}

// ---------------------------------------------------------------------------------------------
// Components

#[test]
fn components_that_overlap() {
    let mut d = clean();
    d.add("R3", "R", 20.0, 20.7, &[("1", ""), ("2", "")]);
    let r = d.drc();
    let o = one(&r, "component-overlap");
    assert_eq!(o.message, "R1 and R3 overlap. Move one of them.");
    assert_eq!((o.severity, o.layer), (Severity::Error, Some(0)));
    assert_eq!(o.items, ["R1", "R3"]);
    assert!(near(o.x.unwrap(), 20.0) && near(o.y.unwrap(), 20.35), "the middle of the overlap: {o:?}");
    assert!(of(&r, "component-clearance").is_empty());

    // On the other side of the board there is room.
    component(&mut d, "R3").side = BoardSide::Bottom;
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
}

#[test]
fn through_hole_parts_occupy_both_sides() {
    let mut d = clean();
    // J1's pads are at x = 47.46 and 52.54; R3 sits between them without touching copper.
    d.add("J1", "TH", 50.0, 50.0, &[("1", ""), ("2", "")]);
    d.add("R3", "R", 50.0, 50.0, &[("1", ""), ("2", "")]);
    for side in [BoardSide::Top, BoardSide::Bottom] {
        component(&mut d, "R3").side = side;
        let r = d.drc();
        assert_eq!(codes(&r), ["component-overlap"], "{side:?}: {:#?}", r.issues);
        assert_eq!(r.issues[0].message, "J1 and R3 overlap. Move one of them.");
        assert_eq!(r.issues[0].layer, Some(if side == BoardSide::Top { 0 } else { 1 }));
    }
    // Two through-hole parts in each other's way, whatever side they are mounted on.
    component(&mut d, "R3").x = 70.0;
    d.add("J2", "TH", 50.0, 51.0, &[("1", ""), ("2", "")]).side = BoardSide::Bottom;
    let r = d.drc();
    let o = one(&r, "component-overlap");
    assert_eq!((o.message.as_str(), o.layer), ("J1 and J2 overlap. Move one of them.", None));
}

#[test]
fn components_too_close_together() {
    let mut d = clean();
    // R1's box starts at x = 18.8; R3's ends 0.22 mm before it.
    d.add("R3", "R", 17.38, 20.0, &[("1", ""), ("2", "")]);
    let r = d.drc();
    assert_eq!(codes(&r), ["component-clearance"], "{:#?}", r.issues);
    let c = &r.issues[0];
    assert_eq!(c.message, "R1 and R3 are 0.22 mm apart; the rule is 0.25 mm.");
    assert_eq!((c.severity, c.layer), (Severity::Warning, Some(0)));
    assert!(near(c.x.unwrap(), 18.69) && near(c.y.unwrap(), 20.0), "the middle of the gap: {c:?}");
    assert_eq!(c.items, ["R1", "R3"]);
    // At the rule, and with a smaller rule.
    component(&mut d, "R3").x = 17.35;
    assert!(d.drc().issues.is_empty());
    component(&mut d, "R3").x = 17.4;
    d.board().rules.component_clearance = 0.1;
    assert!(d.drc().issues.is_empty());
    // On the other side nothing is close.
    d.board().rules.component_clearance = 0.25;
    component(&mut d, "R3").side = BoardSide::Bottom;
    assert!(d.drc().issues.is_empty());
    // Diagonally the gap is measured corner to corner: 0.3 and 0.4 mm make 0.5 mm.
    component(&mut d, "R3").side = BoardSide::Top;
    d.board().rules.component_clearance = 0.6;
    (component(&mut d, "R3").x, component(&mut d, "R3").y) = (17.3, 21.3);
    assert_eq!(one(&d.drc(), "component-clearance").message, "R1 and R3 are 0.50 mm apart; the rule is 0.60 mm.");
}

// ---------------------------------------------------------------------------------------------
// Routing state

#[test]
fn unrouted_connections() {
    let mut d = clean();
    d.board().tracks.clear();
    let r = d.drc();
    assert_eq!(codes(&r), ["unrouted"]);
    let u = &r.issues[0];
    assert_eq!(u.message, "MID: R1 pad 2 and R2 pad 1 are not connected yet.");
    assert_eq!((u.severity, u.x, u.y, u.layer), (Severity::Error, Some(25.0), Some(20.0), Some(0)));
    assert_eq!(u.items, ["R1", "R2"]);
    assert_eq!(r.ratsnest.unrouted, 1);
    assert_eq!(r.ratsnest.airwires[0].from, [20.8, 20.0]);
    assert_eq!(r.ratsnest, electura_core::connectivity::ratsnest(&d.project, &netlist(&d.project)), "the report carries the ratsnest");

    // Half routed: the airwire starts at the end of the track, and the end is flagged as loose.
    let t = d.track("MID", 0, 0.25, &[[20.8, 20.0], [24.0, 20.0]]);
    let r = d.drc();
    assert_eq!(codes(&r), ["unrouted", "track-dangling"]);
    assert_eq!(r.issues[0].message, "MID: a track and R2 pad 1 are not connected yet.");
    assert_eq!(r.issues[0].items, [t, "R2".to_string()]);

    // An airwire between layers has no layer of its own.
    let mut d = clean();
    d.board().tracks.clear();
    component(&mut d, "R2").side = BoardSide::Bottom;
    assert_eq!(one(&d.drc(), "unrouted").layer, None);
}

#[test]
fn nets_the_schematic_does_not_have() {
    let mut d = clean();
    let t = d.track("NOPE", 0, 0.25, &[[50.0, 50.0], [60.0, 50.0]]);
    let v = d.via("NOPE", 60.0, 50.0);
    let z = d.zone("NOPE", 1, &[[40.0, 40.0], [70.0, 40.0], [70.0, 60.0], [40.0, 60.0]]);
    let r = d.drc();
    let found = of(&r, "net-unknown");
    assert_eq!(found.len(), 3, "{:#?}", r.issues);
    assert!(found.iter().all(|i| i.severity == Severity::Warning));
    let by_item = |id: &str| found.iter().find(|i| i.items == [id.to_string()]).unwrap_or_else(|| panic!("nothing for {id}"));
    assert_eq!(by_item(&t).message, "A track is on net 'NOPE', which is not in the schematic. Give it an existing net or delete it.");
    assert_eq!(by_item(&v).message, "A via is on net 'NOPE', which is not in the schematic. Give it an existing net or delete it.");
    assert_eq!(by_item(&z).message, "A zone is on net 'NOPE', which is not in the schematic. Give it an existing net or delete it.");
    assert_eq!((by_item(&t).x, by_item(&t).y, by_item(&t).layer), (Some(50.0), Some(50.0), Some(0)));
    assert_eq!((by_item(&z).x, by_item(&z).y, by_item(&z).layer), (Some(55.0), Some(50.0), Some(1)));

    // No net at all.
    track_mut(&mut d, &t).net = String::new();
    let r = d.drc();
    assert!(of(&r, "net-unknown").iter().any(|i| i.message == "A track has no net. Give it a net or delete it."), "{:#?}", r.issues);

    // Nets the schematic has, also ones with a single pin, are fine.
    let mut d = clean();
    d.track("IN", 0, 0.25, &[[19.2, 20.0], [19.2, 25.0]]);
    d.via("IN", 19.2, 25.0);
    d.zone("OUT", 1, &[[40.0, 40.0], [70.0, 40.0], [70.0, 60.0], [40.0, 60.0]]);
    d.via("OUT", 45.0, 45.0);
    d.track("OUT", 0, 0.25, &[[30.8, 20.0], [45.0, 45.0]]);
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
}

#[test]
fn track_ends_that_reach_nothing() {
    let mut d = clean();
    // A branch off the middle of the MID track that just stops.
    let t = d.track("MID", 0, 0.25, &[[25.0, 20.0], [25.0, 30.0]]);
    let r = d.drc();
    assert_eq!(codes(&r), ["track-dangling"]);
    let w = &r.issues[0];
    assert_eq!(w.message, "A track on MID ends without reaching anything. Connect the end to a pad, a via or another track of MID, or delete it.");
    assert_eq!((w.severity, w.x, w.y, w.layer), (Severity::Warning, Some(25.0), Some(30.0), Some(0)));
    assert_eq!(w.items, std::slice::from_ref(&t));

    // Ending in a via is an end.
    let v = d.via("MID", 25.0, 30.0);
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
    // A via of another net is not (and is a short besides).
    via_mut(&mut d, &v).net = "IN".into();
    assert_eq!(codes(&d.drc()), ["short", "track-dangling"]);
    d.board().vias.clear();
    // Ending in a zone of the net is.
    d.zone("MID", 0, &[[22.0, 28.0], [28.0, 28.0], [28.0, 32.0], [22.0, 32.0]]);
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);
    d.board().zones[0].layer = 1;
    assert_eq!(codes(&d.drc()), ["track-dangling", "zone-empty"]);
    d.board().zones.clear();
    // Ending on another track, or on a pad.
    let other = d.track("MID", 0, 0.25, &[[25.0, 30.0], [35.0, 30.0]]);
    assert_eq!(codes(&d.drc()), ["track-dangling"]);
    assert_eq!(d.drc().issues[0].x, Some(35.0));
    track_mut(&mut d, &other).pts = vec![[25.0, 30.0], [29.2, 30.0], [29.2, 20.0]];
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);

    // A piece of track on its own has two loose ends; one under a track on another layer too.
    let mut d = clean();
    d.track("MID", 1, 0.25, &[[25.0, 20.0], [25.0, 30.0]]);
    let r = d.drc();
    assert_eq!(codes(&r), ["track-dangling", "track-dangling"]);
    assert_eq!((r.issues[0].y, r.issues[1].y), (Some(20.0), Some(30.0)));
}

// ---------------------------------------------------------------------------------------------
// Board against schematic

#[test]
fn footprint_that_is_not_in_the_project() {
    let mut d = clean();
    d.add("R3", "0805-ish", 50.0, 50.0, &[("1", ""), ("2", "")]);
    let r = d.drc();
    assert_eq!(codes(&r), ["footprint-missing"]);
    let f = &r.issues[0];
    assert_eq!(f.message, "R3 uses footprint '0805-ish', which is not in the project. Assign a footprint and update the board.");
    assert_eq!((f.severity, f.x, f.y), (Severity::Error, Some(50.0), Some(50.0)));
    assert_eq!(f.items, ["R3"]);
}

#[test]
fn schematic_pin_without_a_pad() {
    let mut d = clean();
    // Three pins, a footprint with pads 1 and 2.
    d.add("Q1", "R", 50.0, 50.0, &[("1", ""), ("2", ""), ("3", "")]);
    let r = d.drc();
    assert_eq!(codes(&r), ["pad-missing"]);
    let m = &r.issues[0];
    assert_eq!(m.message, "Q1 pin 3 has no pad 3 in footprint 'R'. Pick a footprint that matches the symbol, or correct the pin numbers.");
    assert_eq!((m.severity, m.x, m.y), (Severity::Error, Some(50.0), Some(50.0)));
    assert_eq!(m.items, ["Q1"]);
    // A pad without a pin is fine: mounting tabs, shields.
    let mut d = clean();
    d.add("Q2", "R", 50.0, 50.0, &[("1", "")]);
    assert!(d.drc().issues.is_empty());
}

#[test]
fn schematic_and_board_out_of_step() {
    let mut d = clean();
    d.part("R3", "R", &[("1", ""), ("2", "")]);
    let r = d.drc();
    assert_eq!(codes(&r), ["not-placed"]);
    assert_eq!(r.issues[0].message, "R3 is in the schematic but not on the board. Update the board from the schematic.");
    assert_eq!((r.issues[0].severity, r.issues[0].x, &r.issues[0].items), (Severity::Warning, None, &vec!["R3".to_string()]));

    // Parts that cannot be placed yet are not asked for: no footprint, or no number.
    let mut d = clean();
    d.part("R4", "", &[("1", ""), ("2", "")]);
    d.part("R?", "R", &[("1", ""), ("2", "")]);
    assert!(d.drc().issues.is_empty(), "{:#?}", d.drc().issues);

    // On the board but gone from the schematic.
    d.place("R7", "R", 50.0, 50.0);
    let r = d.drc();
    assert_eq!(codes(&r), ["not-in-schematic"]);
    assert_eq!(r.issues[0].message, "R7 is on the board but not in the schematic. Update the board from the schematic, or remove it.");
    assert_eq!((r.issues[0].severity, r.issues[0].x, r.issues[0].y), (Severity::Warning, Some(50.0), Some(50.0)));
}

#[test]
fn layers_the_stackup_does_not_have() {
    let mut d = clean();
    let t = d.track("MID", 5, 0.25, &[[25.0, 20.0], [25.0, 30.0]]);
    let v = d.via("MID", 24.0, 20.0);
    via_mut(&mut d, &v).to = 3;
    let z = d.zone("MID", 2, &[[40.0, 40.0], [70.0, 40.0], [70.0, 60.0], [40.0, 60.0]]);
    let r = d.drc();
    let found = of(&r, "layer-unknown");
    assert_eq!(found.len(), 3, "{:#?}", r.issues);
    assert!(found.iter().all(|i| i.severity == Severity::Error && i.layer.is_none()));
    let by_item = |id: &str| found.iter().find(|i| i.items == [id.to_string()]).unwrap_or_else(|| panic!("nothing for {id}"));
    assert_eq!(by_item(&t).message, "A track on MID is on copper layer 6, but the board has 2 copper layers. Move it to an existing layer.");
    assert_eq!(by_item(&v).message, "A via on MID is on copper layer 4, but the board has 2 copper layers. Move it to an existing layer.");
    assert_eq!(by_item(&z).message, "A zone on MID is on copper layer 3, but the board has 2 copper layers. Move it to an existing layer.");

    // With four layers in the stackup only the track is still off.
    let layer = |name: &str| CopperLayer { name: name.into(), thickness_um: 35.0 };
    d.board().stackup.copper = vec![layer("Top"), layer("In1"), layer("In2"), layer("Bottom")];
    assert_eq!(of(&d.drc(), "layer-unknown").len(), 1);
}

// ---------------------------------------------------------------------------------------------
// Everything at once

const RULES: [(&str, Severity); 21] = [
    ("annular-ring", Severity::Error),
    ("clearance", Severity::Error),
    ("component-overlap", Severity::Error),
    ("drill-size", Severity::Error),
    ("edge-clearance", Severity::Error),
    ("footprint-missing", Severity::Error),
    ("layer-unknown", Severity::Error),
    ("outside-board", Severity::Error),
    ("pad-missing", Severity::Error),
    ("short", Severity::Error),
    ("track-width", Severity::Error),
    ("unrouted", Severity::Error),
    ("via-size", Severity::Error),
    ("clearance-footprint", Severity::Warning),
    ("component-clearance", Severity::Warning),
    ("net-unknown", Severity::Warning),
    ("not-in-schematic", Severity::Warning),
    ("not-placed", Severity::Warning),
    ("track-dangling", Severity::Warning),
    ("track-width-class", Severity::Warning),
    ("no-outline", Severity::Warning),
];

#[test]
fn every_rule_fires_with_its_severity() {
    let mut d = clean();
    class(&mut d, "Signal", &["MID"], None, Some(0.4));
    d.footprint("FINE", (0..4).map(|i| smd(&(i + 1).to_string(), -0.6 + 0.4 * i as f64, 0.0, 0.25, 1.0)).collect());
    d.footprint("THIN", vec![through("1", -2.54, 0.0, 1.0, 0.2), through("2", 2.54, 0.0, 1.0, 0.8)]);
    d.add("U1", "FINE", 50.0, 50.0, &[("1", "A"), ("2", "B"), ("3", "C"), ("4", "D"), ("5", "E")]);
    d.add("J1", "THIN", 60.0, 60.0, &[("1", ""), ("2", "")]);
    d.add("R3", "R", 20.0, 20.7, &[("1", ""), ("2", "")]);
    d.add("R4", "R", 32.6, 20.0, &[("1", "MID"), ("2", "")]);
    d.add("R5", "R", 120.0, 40.0, &[("1", ""), ("2", "")]);
    d.add("R6", "NOPE", 70.0, 70.0, &[("1", ""), ("2", "")]);
    d.part("R7", "R", &[("1", ""), ("2", "")]);
    d.place("R8", "R", 80.0, 70.0);
    d.track("IN", 0, 0.1, &[[19.2, 20.0], [19.2, 19.0], [20.8, 19.0], [20.8, 19.3]]);
    d.track("NOPE", 0, 0.25, &[[40.0, 0.3], [45.0, 0.3]]);
    d.track("MID", 7, 0.25, &[[25.0, 20.0], [25.0, 25.0]]);
    let v = d.via("MID", 24.0, 20.0);
    (via_mut(&mut d, &v).diameter, via_mut(&mut d, &v).drill) = (0.3, 0.3);
    let with_outline = d.drc();
    d.board().outline.clear();
    let without = d.drc();

    let mut seen: Vec<(&str, Severity)> = with_outline.issues.iter().chain(&without.issues).map(|i| (i.code.as_str(), i.severity)).collect();
    seen.sort();
    seen.dedup();
    let mut expected = RULES.to_vec();
    expected.sort();
    assert_eq!(seen, expected, "{:#?}", with_outline.issues);
    assert_eq!(with_outline.errors + with_outline.warnings, with_outline.issues.len());
    assert_eq!(with_outline.errors, with_outline.issues.iter().filter(|i| i.severity == Severity::Error).count());
    // Every finding says something and points at something.
    for i in with_outline.issues.iter().chain(&without.issues) {
        assert!(i.message.ends_with('.') && i.message.len() > 20, "{i:?}");
        assert!(!i.items.is_empty() || i.code == "no-outline", "{i:?}");
        assert!(i.x.is_some() == i.y.is_some(), "{i:?}");
        assert!(i.x.is_some() || matches!(i.code.as_str(), "no-outline" | "not-placed"), "{i:?}");
        assert!(i.layer.is_none_or(|l| l < 2), "{i:?}");
    }
}

// ---------------------------------------------------------------------------------------------
// Size

/// A board of `cols` x `rows` resistors, each row daisy-chained with zigzag tracks of four
/// segments. Every `skip`-th link is left out, and the ends of the rows share one net.
fn large_board(cols: usize, rows: usize, skip: usize) -> (Design, usize) {
    let mut d = Design::new();
    let (px, py) = (4.0, 3.0);
    d.board().outline = vec![[-5.0, -5.0], [px * cols as f64 + 5.0, -5.0], [px * cols as f64 + 5.0, py * rows as f64 + 5.0], [-5.0, py * rows as f64 + 5.0]];
    let mut left_out = 0;
    for row in 0..rows {
        for col in 0..cols {
            let (x, y) = (px * col as f64, py * row as f64);
            let n = row * cols + col;
            let before = if col == 0 { "RAIL".to_string() } else { format!("N{}", n - 1) };
            let after = if col == cols - 1 { "RAIL".to_string() } else { format!("N{n}") };
            d.add(&format!("R{}", n + 1), "R", x, y, &[("1", before.as_str()), ("2", after.as_str())]);
            if col == cols - 1 {
                continue;
            }
            if n % skip == skip - 1 {
                left_out += 1;
                continue;
            }
            d.track(&after, 0, 0.25, &[[x + 0.8, y], [x + 1.4, y + 0.6], [x + 2.0, y], [x + 2.6, y + 0.6], [x + 3.2, y]]);
        }
    }
    (d, left_out)
}

#[test]
fn a_small_copy_of_the_large_board_checks_out() {
    let (d, left_out) = large_board(8, 5, 7);
    let r = d.drc();
    // One airwire per link left out, and the ten row ends on RAIL need nine.
    assert_eq!(r.ratsnest.unrouted, left_out + 9);
    assert_eq!(codes(&r), vec!["unrouted"; left_out + 9], "{:#?}", r.issues);
    assert_eq!(r.warnings, 0);
}

#[test]
fn twenty_thousand_copper_items_finish() {
    let (cols, rows) = (72, 52);
    let (d, left_out) = large_board(cols, rows, 10);
    let started = std::time::Instant::now();
    let nets = netlist(&d.project);
    let netlist_time = started.elapsed();
    let items = copper_items(&d.project, &nets).len();
    assert!(items >= 20_000, "{items} copper items");

    let started = std::time::Instant::now();
    let r = electura_core::drc::check_with(&d.project, &nets);
    let check_time = started.elapsed();
    // Shown with `cargo test -- --nocapture`; nothing is asserted about the time.
    eprintln!("{items} copper items: netlist {netlist_time:.2?}, design rule check {check_time:.2?}");

    // One airwire per link left out, and the two ends of every row share the net RAIL.
    assert_eq!(r.ratsnest.unrouted, left_out + 2 * rows - 1);
    assert_eq!(r.errors, r.ratsnest.unrouted, "only unrouted connections");
    assert_eq!(r.warnings, 0);
    assert_eq!(r.ratsnest.nets.len(), (cols - 1) * rows + 1);
    // And through the front door, netlist included.
    assert_eq!(check(&d.project), r);
}

#[test]
fn a_large_net_with_nothing_routed_finishes() {
    // 3000 pads on one net, 3000 islands: the spanning tree has to look at every pair.
    let mut d = Design::new();
    d.board().outline = vec![[-5.0, -5.0], [305.0, -5.0], [305.0, 205.0], [-5.0, 205.0]];
    d.footprint("DOT", vec![smd("1", 0.0, 0.0, 1.0, 1.0)]);
    for i in 0..3000 {
        d.add(&format!("X{}", i + 1), "DOT", 5.0 * (i % 60) as f64, 4.0 * (i / 60) as f64, &[("1", "GND")]);
    }
    let nets = netlist(&d.project);
    let started = std::time::Instant::now();
    let r = electura_core::drc::check_with(&d.project, &nets);
    eprintln!("3000 unrouted pads on one net: design rule check {:.2?}", started.elapsed());
    assert_eq!(r.ratsnest.unrouted, 2999);
    // On a 5 x 4 mm grid the tree is 2999 links of 4 mm, or 5 mm where a row has to be left.
    let total: f64 = r.ratsnest.airwires.iter().map(|w| (w.from[0] - w.to[0]).hypot(w.from[1] - w.to[1])).sum();
    assert!(near(total, 4.0 * 2940.0 + 5.0 * 59.0), "{total}");
}

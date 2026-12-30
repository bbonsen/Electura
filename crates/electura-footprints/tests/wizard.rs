//! The package wizard against the generators, and the library checks on everything that ships.

use electura_core::libcheck::{check_footprint, check_symbol, LibIssue};
use electura_core::netlist::Severity;
use electura_core::*;
use electura_footprints::wizard::{build, row_name, Kind, Spec};
use electura_footprints::{catalog, generate};

fn codes(issues: &[LibIssue]) -> Vec<&str> {
    issues.iter().map(|i| i.code).collect()
}

fn assert_same_pads(a: &Footprint, b: &Footprint) {
    assert_eq!(a.pads.len(), b.pads.len());
    for (p, q) in a.pads.iter().zip(&b.pads) {
        assert_eq!(p, q);
    }
}

/// Given the numbers of a package the generators know, the wizard draws the same footprint.
#[test]
fn the_wizard_agrees_with_the_generators() {
    let soic = build(&Spec::default()).unwrap();
    assert_same_pads(&soic, &generate("SOIC-8_3.9x4.9mm_P1.27mm").unwrap());

    let qfn = generate("QFN-28-1EP_5x5mm_P0.5mm_EP3.35x3.35mm").unwrap();
    let first = &qfn.pads[0];
    let spec = Spec { kind: Kind::Quad, pins: 28, pitch: 0.5, body_w: 5.0, body_l: 5.0, distance: -2.0 * first.x, pad_length: first.w, pad_width: first.h, ep_w: 3.35, ep_l: 3.35, ..Spec::default() };
    let made = build(&spec).unwrap();
    assert_same_pads(&made, &qfn);
    assert_eq!(made.graphics, qfn.graphics);
    assert_eq!(made.id, "user:Quad-28-1EP_5x5mm_P0.5mm_EP3.35x3.35mm");

    let dip = Spec { kind: Kind::Dip, pins: 16, pitch: 2.54, distance: 7.62, pad_width: 1.6, drill: 0.8, body_w: 6.35, body_l: 20.32, ..Spec::default() };
    assert_same_pads(&build(&dip).unwrap(), &generate("DIP-16_W7.62mm").unwrap());

    let header = Spec { kind: Kind::Header, pins: 10, columns: 2, pitch: 2.54, pad_width: 1.7, drill: 1.0, body_w: 5.08, body_l: 12.7, ..Spec::default() };
    assert_same_pads(&build(&header).unwrap(), &generate("PinHeader_2x05_P2.54mm_Vertical").unwrap());
}

#[test]
fn ball_grids_skip_letters_and_the_middle() {
    assert_eq!([0, 7, 8, 13, 19, 20, 21].map(row_name), ["A", "H", "J", "P", "Y", "AA", "AB"]);
    let spec = Spec { kind: Kind::Grid, name: "My BGA".into(), columns: 6, rows: 5, empty_middle: 2, pitch: 0.8, pad_width: 0.4, body_w: 6.0, body_l: 5.0, ..Spec::default() };
    let fp = build(&spec).unwrap();
    assert_eq!((fp.name.as_str(), fp.pads.len()), ("My BGA", 26));
    assert_eq!((fp.pads[0].number.as_str(), fp.pads[0].x, fp.pads[0].y), ("A1", -2.0, -1.6));
    assert!(!fp.pads.iter().any(|p| ["B3", "B4", "C3", "C4"].contains(&p.number.as_str())), "the middle is empty");
    assert_eq!(codes(&check_footprint(&fp, None)), [""; 0]);
}

#[test]
fn rectangular_quads_have_their_own_pins_per_side() {
    // 14 on each long side, 5 on top and bottom; 38 in all.
    let spec = Spec { kind: Kind::Quad, pins: 38, side_pins: 14, pitch: 0.5, body_w: 5.0, body_l: 9.0, distance: 4.8, distance_y: 8.8, pad_length: 0.8, pad_width: 0.25, ..Spec::default() };
    let fp = build(&spec).unwrap();
    assert_eq!(fp.pads.iter().filter(|p| p.x == -2.4).count(), 14);
    assert_eq!(fp.pads.iter().filter(|p| p.y == 4.4).count(), 5);
    assert_eq!(codes(&check_footprint(&fp, None)), [""; 0]);
}

#[test]
fn numbers_that_do_not_fit_are_explained() {
    let message = |s: Spec| build(&s).unwrap_err();
    assert!(message(Spec { pins: 7, ..Spec::default() }).contains("even"));
    assert!(message(Spec { pad_width: 1.3, ..Spec::default() }).contains("touch"));
    assert!(message(Spec { ep_w: 3.2, ep_l: 3.0, ..Spec::default() }).contains("exposed pad"));
    assert!(message(Spec { body_w: 0.0, ..Spec::default() }).contains("width of the body"));
    assert!(message(Spec { pitch: f64::NAN, ..Spec::default() }).contains("pitch"));
    assert!(message(Spec { kind: Kind::Dip, distance: 7.62, pitch: 2.54, pad_width: 1.0, drill: 1.0, ..Spec::default() }).contains("hole"));
    assert!(message(Spec { kind: Kind::Grid, columns: 0, ..Spec::default() }).contains("columns"));
    assert!(message(Spec { kind: Kind::Quad, pins: 8, side_pins: 4, ..Spec::default() }).contains("top"));
}

/// The check has nothing to complain about in what Electura itself offers.
#[test]
fn everything_that_ships_passes_the_check() {
    let mut bad = Vec::new();
    for entry in catalog() {
        let fp = generate(&entry.id).unwrap();
        for i in check_footprint(&fp, None) {
            // The five leads leave 0.0875 mm around their holes, in KiCad's footprint as well.
            if entry.name == "TO-220-5_Vertical" && i.code == "ring" {
                continue;
            }
            bad.push(format!("{}: {}", entry.name, i.message));
        }
    }
    for s in electura_library::builtin() {
        // Mounting holes and fiducials have nothing to connect.
        for i in check_symbol(&s).into_iter().filter(|_| !s.pins.is_empty()) {
            bad.push(format!("{}: {}", s.id, i.message));
        }
    }
    assert!(bad.is_empty(), "{} findings:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn a_footprint_is_checked_against_its_symbol() {
    let fp = generate("SOIC-8_3.9x4.9mm_P1.27mm").unwrap();
    let pins = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(check_footprint(&fp, Some(&pins(&["1", "2", "3", "4", "5", "6", "7", "8"]))).is_empty());
    let found = check_footprint(&fp, Some(&pins(&["1", "2", "3", "4", "5", "6", "7", "A", "B"])));
    assert_eq!(codes(&found), ["pin-without-pad", "pad-without-pin"]);
    assert_eq!(found[0].message, "There is no pad for pins A and B of the symbol.");
    assert_eq!((found[1].message.as_str(), found[1].items.as_slice()), ("The symbol has no pin for pad 8; it stays unconnected.", &[7][..]));
}

#[test]
fn mistakes_in_a_footprint_are_found() {
    let mut fp = generate("SOIC-8_3.9x4.9mm_P1.27mm").unwrap();
    let found = |fp: &Footprint| codes(&check_footprint(fp, None)).join(" ");
    // The first pad up against the second, then almost.
    fp.pads[0].y = fp.pads[1].y - 0.5;
    assert_eq!(found(&fp), "pads-touch");
    fp.pads[0].y = fp.pads[1].y - 0.65;
    let close = check_footprint(&fp, None);
    assert_eq!((close[0].code, close[0].severity, close[0].message.as_str()), ("pads-close", Severity::Warning, "Pad 1 and pad 2 are 0.05 mm apart; less than 0.10 mm is hard to make."));
    // On the other side of the board they are out of each other's way.
    fp.pads[0].side = BoardSide::Bottom;
    assert_eq!(found(&fp), "");
    // Out of the courtyard.
    fp.pads[0].x = -6.0;
    assert_eq!(found(&fp), "courtyard");
    // A line across pad 8, and an arc that only just passes pad 5.
    let mut fp = generate("SOIC-8_3.9x4.9mm_P1.27mm").unwrap();
    fp.graphics.push(FootprintGraphic::new("silk", Graphic::Line { pts: vec![[0.0, -1.905], [3.0, -1.905]], closed: false, fill: Fill::None, unit: 0 }));
    let silk = check_footprint(&fp, None);
    assert_eq!((silk[0].code, silk[0].items.as_slice()), ("silk-on-pad", &[7][..]));
    fp.graphics.pop();
    fp.graphics.push(FootprintGraphic::new("silk", Graphic::Arc { cx: 0.0, cy: 1.905, r: 1.3, a1: 270.0, a2: 90.0, unit: 0 }));
    assert_eq!(found(&fp), "");
    // Holes.
    let mut hole = Pad { number: "9".into(), shape: PadShape::Round, kind: PadKind::Through, w: 1.0, h: 1.0, ..Default::default() };
    for (drill, code) in [(None, "drill"), (Some(1.0), "ring"), (Some(0.9), "ring"), (Some(0.6), "")] {
        hole.drill = drill;
        fp.pads.truncate(8);
        fp.pads.push(hole.clone());
        assert_eq!(found(&fp), code, "drill {drill:?}");
    }
}

#[test]
fn free_form_pads_need_a_proper_outline() {
    let pad = |outline: Vec<[f64; 2]>| {
        let mut p = Pad { number: "A1".into(), shape: PadShape::Polygon, polygons: vec![outline], ..Default::default() };
        p.fit_polygons();
        Footprint { pads: vec![p], graphics: vec![FootprintGraphic::new("courtyard", Graphic::Rect { x: -9.0, y: -9.0, w: 18.0, h: 18.0, fill: Fill::None, unit: 0 })], ..Default::default() }
    };
    let found = |o: Vec<[f64; 2]>| check_footprint(&pad(o), None).into_iter().map(|i| i.message).collect::<Vec<_>>();
    assert!(found(vec![[-1.0, -1.0], [1.0, -1.0], [0.0, 1.0]]).is_empty());
    assert_eq!(found(vec![[-1.0, -1.0], [1.0, 1.0], [1.0, -1.0], [-1.0, 1.0]]), ["The outline of pad A1 crosses itself."]);
    assert_eq!(found(vec![[1.0, 1.0], [2.0, 1.0], [2.0, 2.0]]), ["The position of pad A1 is not on its copper; tracks snap to it."]);
}

#[test]
fn mistakes_in_a_symbol_are_found() {
    let pin = |number: &str, name: &str, x: f64, y: f64| Pin { number: number.into(), name: name.into(), x, y, ..Default::default() };
    let mut s = Symbol { units: 1, pins: vec![pin("1", "A", 0.0, 0.0), pin("2", "B", 0.0, 10.0)], ..Default::default() };
    let found = |s: &Symbol| codes(&check_symbol(s)).join(" ");
    assert_eq!(found(&s), "");
    s.pins.push(pin("2", "C", 0.0, 22.0));
    assert_eq!(found(&s), "pin-duplicate pin-grid");
    // Two ground pins with one number are one pin drawn twice.
    s.pins[2] = pin("2", "B", 0.0, 10.0);
    assert_eq!(found(&s), "pins-stacked");
    s.pins[2].hidden = true;
    assert_eq!(found(&s), "");
    s.units = 2;
    s.pins.iter_mut().for_each(|p| p.unit = 1);
    assert_eq!(found(&s), "unit-empty");
    s.pins.clear();
    assert_eq!(check_symbol(&s)[0].code, "no-pins");
}

#[test]
fn missing_and_extra_numbers_are_listed_in_counting_order() {
    let fp = build(&Spec { kind: Kind::Dual, pins: 12, pitch: 1.27, body_w: 3.9, body_l: 7.5, distance: 4.95, pad_length: 1.95, pad_width: 0.6, ..Default::default() }).unwrap();
    let pins: Vec<String> = ["20", "4", "3", "13"].map(String::from).to_vec();
    let messages: Vec<String> = check_footprint(&fp, Some(&pins)).into_iter().map(|i| i.message).collect();
    assert!(messages.iter().any(|m| m.contains("pins 13 and 20 of")), "{messages:?}");
    assert!(messages.iter().any(|m| m.contains("pads 1, 2, 5, 6, 7, 8 and 4 more")), "{messages:?}");
}

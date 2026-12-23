//! Symbol library import and export, on fixtures written for these tests (no KiCad needed).

mod common;

use electura_core::{Fill, Graphic, PinDir, PinType};
use electura_kicad::{export_symbol_lib, import_symbol_lib};

fn demo() -> Vec<electura_core::Symbol> {
    import_symbol_lib(&common::fixture("demo.kicad_sym"), "demo").expect("import demo library")
}

#[test]
fn imports_a_simple_symbol() {
    let syms = demo();
    assert_eq!(syms.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Res", "Res_1k_0603", "DualGate", "GND", "DrivenFlag"]);
    let r = &syms[0];
    assert_eq!(r.id, "kicad:demo:Res");
    assert_eq!(r.category, "demo");
    assert_eq!(r.prefix, "R");
    assert_eq!(r.description, "Fixture resistor");
    assert_eq!(r.keywords, "r resistor fixture");
    assert_eq!(r.units, 1);
    assert!(r.hide_pin_names && r.hide_pin_numbers && !r.power);
    // Only the value survives: empty Footprint, "~" Datasheet and ki_fp_filters are dropped.
    assert_eq!(r.props.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>(), [("value", "Res")]);
    // KiCad (0, 3.81) with y up is 15 units above the origin; angle 270 points down into the body.
    let p1 = &r.pins[0];
    assert_eq!((p1.number.as_str(), p1.name.as_str(), p1.x, p1.y, p1.length), ("1", "", 0.0, -15.0, 5.0));
    assert_eq!((p1.dir, p1.kind, p1.unit), (PinDir::Down, PinType::Passive, 1));
    let p2 = &r.pins[1];
    assert_eq!((p2.x, p2.y, p2.dir), (0.0, 15.0, PinDir::Up));
    assert_eq!(r.graphics, [Graphic::Rect { x: -4.0, y: -10.0, w: 8.0, h: 20.0, fill: Fill::None, unit: 0 }]);
}

#[test]
fn resolves_derived_symbols() {
    let syms = demo();
    let (base, derived) = (&syms[0], &syms[1]);
    assert_eq!(derived.id, "kicad:demo:Res_1k_0603");
    assert_eq!(derived.pins, base.pins);
    assert_eq!(derived.graphics, base.graphics);
    assert!(derived.hide_pin_names && derived.hide_pin_numbers);
    assert_eq!(derived.description, "1k resistor, 0603");
    // Keywords are inherited from the parent when the child does not override them.
    assert_eq!(derived.keywords, "r resistor fixture");
    let props: Vec<_> = derived.props.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    assert_eq!(
        props,
        [
            ("Tolerance", "1%"),
            ("datasheet", "https://example.com/r.pdf"),
            ("footprint", "Resistor_SMD:R_0603_1608Metric"),
            ("lcsc", "C21190"),
            ("value", "1k"),
        ]
    );
}

#[test]
fn imports_units_pin_styles_and_graphics() {
    let syms = demo();
    let g = &syms[2];
    assert_eq!(g.units, 3);
    assert_eq!(g.description, "Two inverting gates with a shared supply unit (old description key)");
    assert!(!g.hide_pin_names && !g.hide_pin_numbers);
    // The De Morgan body (style 2) of unit 1 is dropped: its pin "2" appears once only.
    assert_eq!(g.pins.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["1", "2", "3", "5", "6", "7", "8", "4"]);
    let pin = |n: &str| g.pins.iter().find(|p| p.number == n).unwrap();
    assert!(pin("1").clock && !pin("1").inverted);
    assert_eq!((pin("1").x, pin("1").y, pin("1").dir, pin("1").length), (-30.0, -10.0, PinDir::Right, 15.0));
    assert!(pin("3").inverted && !pin("3").clock);
    assert_eq!((pin("3").dir, pin("3").kind, pin("3").unit), (PinDir::Left, PinType::Output, 1));
    assert!(pin("5").inverted && pin("5").clock);
    assert_eq!((pin("5").kind, pin("5").unit), (PinType::OpenCollector, 2));
    assert_eq!(pin("6").kind, PinType::TriState);
    assert!(pin("7").hidden);
    assert_eq!((pin("7").kind, pin("7").dir), (PinType::Nc, PinDir::Down));
    assert_eq!((pin("8").kind, pin("8").unit, pin("8").y), (PinType::PowerIn, 3, -30.0));
    assert_eq!(pin("4").dir, PinDir::Up);

    // Text shared by all units (unit 0).
    assert!(matches!(&g.graphics[0], Graphic::Text { text, size, anchor, unit: 0, .. } if text == "G" && *size == 10.0 && anchor == "start"));
    // The arc bulges to the right: from the bottom (90°) over the right (0° ≡ 360°) to the top (270°),
    // which with y down is the increasing-angle sweep from 270° to 450°.
    match &g.graphics[1] {
        Graphic::Arc { cx, cy, r, a1, a2, unit } => {
            assert_eq!((*cx, *cy, *r, *unit), (0.0, 0.0, 15.0, 1));
            assert_eq!((*a1, *a2), (270.0, 450.0));
        }
        other => panic!("expected an arc, got {other:?}"),
    }
    assert!(matches!(&g.graphics[2], Graphic::Line { pts, closed: false, fill: Fill::Body, unit: 1 } if pts.len() == 4 && pts[0] == [0.0, -15.0]));
    // Unit 2: a solid circle and a flattened Bezier curve.
    assert!(matches!(&g.graphics[3], Graphic::Circle { r, fill: Fill::Solid, unit: 2, .. } if *r == 15.0));
    match &g.graphics[4] {
        Graphic::Line { pts, closed, unit, .. } => {
            assert_eq!((pts.len(), *closed, *unit), (17, false, 2));
            assert_eq!((pts[0], pts[16]), ([-10.0, 0.0], [10.0, 0.0]));
            // The curve first rises (KiCad y up → negative y here), then dips.
            assert!(pts[4][1] < 0.0 && pts[12][1] > 0.0);
        }
        other => panic!("expected a polyline, got {other:?}"),
    }
    assert_eq!(g.graphics.len(), 6);
}

#[test]
fn recognises_power_symbols() {
    let syms = demo();
    let gnd = &syms[3];
    assert!(gnd.power && gnd.hide_pin_names && gnd.hide_pin_numbers);
    assert_eq!(gnd.prefix, "#PWR");
    assert_eq!(gnd.props.get("value").map(String::as_str), Some("GND"));
    assert!(gnd.pins[0].hidden);
    assert_eq!((gnd.pins[0].kind, gnd.pins[0].length), (PinType::PowerIn, 0.0));
    // A closed outline: first point repeated at the end in KiCad.
    assert!(matches!(&gnd.graphics[1], Graphic::Line { pts, closed: true, fill: Fill::Solid, .. } if pts.len() == 3));
    // A power-flagged symbol with a power output pin (like KiCad's PWR_FLAG) names no net.
    let flag = &syms[4];
    assert!(!flag.power);
    assert_eq!(flag.prefix, "#FLG");
}

#[test]
fn export_round_trips() {
    let syms = demo();
    let text = export_symbol_lib(&syms);
    assert!(text.starts_with("(kicad_symbol_lib"));
    assert_eq!(text, export_symbol_lib(&syms), "export must be deterministic");
    let back = import_symbol_lib(&text, "demo").expect("re-import");
    assert_eq!(back.len(), syms.len());
    for (a, b) in syms.iter().zip(&back) {
        assert_eq!(a, b, "{} changed in the round trip", a.id);
    }
}

#[test]
fn export_makes_names_unique_and_legal() {
    let mut a = demo().remove(0);
    a.name = "My part: v1/2".to_string();
    let b = a.clone();
    let text = export_symbol_lib(&[a, b]);
    let back = import_symbol_lib(&text, "x").expect("re-import");
    assert_eq!(back.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["My_part__v1_2", "My_part__v1_2_2"]);
    assert_eq!(back[1].pins.len(), 2);
}

#[test]
fn rejects_other_files() {
    assert!(import_symbol_lib("(kicad_sch (version 1))", "x").unwrap_err().contains("not a KiCad symbol library"));
    assert!(import_symbol_lib("(kicad_symbol_lib (symbol \"A\"", "x").is_err());
    let orphan = r#"(kicad_symbol_lib (symbol "A" (extends "Missing")))"#;
    assert!(import_symbol_lib(orphan, "x").unwrap_err().contains("Missing"));
    let cycle = r#"(kicad_symbol_lib (symbol "A" (extends "B")) (symbol "B" (extends "A")))"#;
    assert!(import_symbol_lib(cycle, "x").unwrap_err().contains("circular"));
}

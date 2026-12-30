//! Offline conversion tests on hand-written fixtures in the EasyEDA component format.
//!
//! The fixtures are synthetic: no library data of real parts is stored in the repository.

mod common;

use electura_core::{BoardSide, Fill, Footprint, Graphic, PadKind, PadShape, Pin, PinDir, PinType, Symbol};
use electura_easyeda::{convert_component, Imported};

fn load(name: &str) -> serde_json::Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn import(name: &str) -> Imported {
    convert_component(&load(name)).unwrap()
}

fn pin<'a>(sym: &'a Symbol, number: &str) -> &'a Pin {
    sym.pins.iter().find(|p| p.number == number).unwrap_or_else(|| panic!("no pin {number}"))
}

fn pad<'a>(fp: &'a Footprint, number: &str) -> &'a electura_core::Pad {
    fp.pads.iter().find(|p| p.number == number).unwrap_or_else(|| panic!("no pad {number}"))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn layer<'a>(fp: &'a Footprint, name: &str) -> Vec<&'a Graphic> {
    fp.graphics.iter().filter(|g| g.layer == name).map(|g| &g.shape).collect()
}

// ---------------------------------------------------------------------------------------------
// Two-pin passive
// ---------------------------------------------------------------------------------------------

#[test]
fn passive_symbol_attributes() {
    let imp = import("passive_2pin.json");
    let s = &imp.symbol;
    assert_eq!(s.id, "lcsc:C1000001");
    assert_eq!(s.name, "EX0603-10K");
    assert_eq!(s.prefix, "R");
    assert_eq!(s.category, "LCSC");
    assert_eq!(s.description, "10kΩ ±1% synthetic test resistor");
    assert_eq!(s.units, 1);
    assert!(!s.power);
    for k in ["ex0603-10k", "r0603-ex", "c1000001", "resistors"] {
        assert!(s.keywords.split(' ').any(|w| w == k) || s.keywords.contains(k), "keyword {k} missing in `{}`", s.keywords);
    }
    assert_eq!(s.props["value"], "10kΩ");
    assert_eq!(s.props["lcsc"], "C1000001");
    assert_eq!(s.props["mpn"], "EX0603-10K");
    assert_eq!(s.props["manufacturer"], "Example Devices");
    assert_eq!(s.props["footprint"], "lcsc:R0603-EX");
    assert!(!s.props.contains_key("datasheet"));
    assert!(imp.warnings.is_empty(), "{:?}", imp.warnings);
}

#[test]
fn passive_pins_point_at_the_body_whichever_way_the_path_is_drawn() {
    let imp = import("passive_2pin.json");
    let s = &imp.symbol;
    assert_eq!(s.pins.len(), 2);
    // Pin 1: dot at the left end, path drawn from the body outward (`M 10 0 h -10`).
    let p1 = pin(s, "1");
    assert_eq!((p1.x, p1.y, p1.length, p1.dir), (-20.0, 0.0, 10.0, PinDir::Right));
    // Pin 2: path drawn from the dot toward the body (`M 40 0 h-10`).
    let p2 = pin(s, "2");
    assert_eq!((p2.x, p2.y, p2.length, p2.dir), (20.0, 0.0, 10.0, PinDir::Left));
    // The library marks resistor pins as inputs; passive parts get passive pins.
    assert!(s.pins.iter().all(|p| p.kind == PinType::Passive && !p.hidden && !p.inverted && !p.clock && p.unit == 0));
    // Names and numbers are hidden on every pin.
    assert!(s.hide_pin_names && s.hide_pin_numbers);
    // Body rectangle, centred, filled as a body because the pins end on it.
    assert_eq!(s.graphics, vec![Graphic::Rect { x: -10.0, y: -4.0, w: 20.0, h: 8.0, fill: Fill::Body, unit: 0 }]);
}

#[test]
fn passive_footprint() {
    let imp = import("passive_2pin.json");
    let fp = imp.footprint.as_ref().unwrap();
    assert_eq!(fp.id, "lcsc:R0603-EX");
    assert_eq!(fp.name, "R0603-EX");
    assert_eq!(fp.pads.len(), 2);
    let p1 = pad(fp, "1");
    assert_eq!((p1.shape, p1.kind, p1.side), (PadShape::Rect, PadKind::Smd, BoardSide::Top));
    assert!(close(p1.x, -0.762) && close(p1.y, 0.0) && close(p1.w, 0.762) && close(p1.h, 1.016));
    assert_eq!((p1.rot, p1.drill, p1.slot), (0.0, None, None));
    let p2 = pad(fp, "2");
    assert!(close(p2.x, 0.762) && close(p2.y, 0.0));

    // Silk: the two tracks. Fab: polarity mark and body outline. Lead shapes, paste and the 3D
    // outline are dropped. Courtyard: derived.
    let silk = layer(fp, "silk");
    assert_eq!(silk.len(), 2);
    assert!(matches!(silk[0], Graphic::Line { pts, closed: false, .. } if pts.len() == 4 && close(pts[0][0], 0.381) && close(pts[0][1], 0.762)));
    let fab = layer(fp, "fab");
    assert_eq!(fab.len(), 2);
    assert!(matches!(fab[0], Graphic::Circle { cx, cy, .. } if close(*cx, -0.762) && close(*cy, 0.381)));
    assert!(matches!(fab[1], Graphic::Line { pts, closed: true, fill: Fill::None, .. } if pts.len() == 4));
    let court = layer(fp, "courtyard");
    assert_eq!(court.len(), 1);
    // Pads span +-1.143 x +-0.508; plus 0.25, rounded outward to 0.01.
    assert!(matches!(court[0], Graphic::Rect { x, y, w, h, .. } if close(*x, -1.4) && close(*y, -0.76) && close(*w, 2.8) && close(*h, 1.52)));
    assert_eq!(fp.graphics.len(), 5);
}

// ---------------------------------------------------------------------------------------------
// Eight-pin IC
// ---------------------------------------------------------------------------------------------

#[test]
fn ic_pins() {
    let imp = import("ic_8pin.json");
    let s = &imp.symbol;
    assert_eq!(s.id, "lcsc:C1000002");
    assert_eq!(s.name, "EXLOGIC8-TR"); // the manufacturer part wins over the title
    assert_eq!(s.prefix, "U");
    assert_eq!(s.props["value"], "EXLOGIC8-TR");
    assert_eq!(s.description, "Synthetic Logic, SOIC-8-EX"); // no description: tags and package
    assert!(!s.hide_pin_names && !s.hide_pin_numbers);
    assert_eq!(s.pins.len(), 8);

    let expect = [
        ("1", "CLK", -40.0, -20.0, PinDir::Right, PinType::Input, false, true),
        ("2", "D", -40.0, -10.0, PinDir::Right, PinType::Unspecified, false, false),
        ("3", "OE", -40.0, 0.0, PinDir::Right, PinType::Input, true, false),
        ("4", "GND", 0.0, 50.0, PinDir::Up, PinType::PowerIn, false, false),
        ("5", "Q", 40.0, 0.0, PinDir::Left, PinType::Output, false, false),
        ("6", "QN", 40.0, -10.0, PinDir::Left, PinType::Output, true, false),
        ("7", "IO", 40.0, -20.0, PinDir::Left, PinType::Bidirectional, false, false),
        // The settings segment says SPICE pin 99; the number segment (8) is the pad number.
        ("8", "VCC", 0.0, -50.0, PinDir::Down, PinType::PowerIn, false, false),
    ];
    for (number, name, x, y, dir, kind, inverted, clock) in expect {
        let p = pin(s, number);
        assert_eq!(p.name, name);
        assert_eq!((p.x, p.y, p.length), (x, y, 10.0), "pin {number}");
        assert_eq!(p.dir, dir, "pin {number}");
        assert_eq!(p.kind, kind, "pin {number}");
        assert_eq!((p.inverted, p.clock), (inverted, clock), "pin {number}");
    }
    assert_eq!(imp.warnings, vec!["symbol: skipped a shape (unsupported symbol shape `X`)".to_string()]);
}

#[test]
fn ic_graphics() {
    let imp = import("ic_8pin.json");
    let g = &imp.symbol.graphics;
    assert_eq!(g.len(), 9);
    // The body rectangle is moved to the front and filled.
    assert_eq!(g[0], Graphic::Rect { x: -30.0, y: -40.0, w: 60.0, h: 80.0, fill: Fill::Body, unit: 0 });
    // Text: 11.5 pt -> 11.5 * 5 / 7 units.
    assert!(matches!(&g[1], Graphic::Text { x, y, text, size, anchor, .. }
        if *x == 0.0 && *y == 5.0 && text == "EX8" && close(*size, 8.214) && anchor == "middle"));
    // Pin-1 dot: an ellipse with equal radii, filled with its stroke colour.
    assert_eq!(g[2], Graphic::Circle { cx: -25.0, cy: -35.0, r: 1.5, fill: Fill::Solid, unit: 0 });
    // Notch: `M 395 260 A 5 5 0 0 0 405 260`, sweep 0, so it dips into the body (toward +y):
    // angles 0..180 around (0, -40).
    assert_eq!(g[3], Graphic::Arc { cx: 0.0, cy: -40.0, r: 5.0, a1: 0.0, a2: 180.0, unit: 0 });
    // Closed, filled SVG path.
    assert_eq!(g[4], Graphic::Line { pts: vec![[-20.0, 20.0], [-10.0, 20.0], [-15.0, 30.0]], closed: true, fill: Fill::Solid, unit: 0 });
    assert_eq!(g[5], Graphic::Circle { cx: 20.0, cy: 25.0, r: 3.0, fill: Fill::None, unit: 0 });
    // A real ellipse becomes a closed polyline through its extreme points.
    match &g[6] {
        Graphic::Line { pts, closed: true, fill: Fill::None, .. } => {
            assert_eq!(pts.len(), 36);
            assert_eq!(pts[0], [14.0, 30.0]);
            assert_eq!(pts[9], [10.0, 32.0]);
            assert_eq!(pts[18], [6.0, 30.0]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(g[7], Graphic::Line { pts: vec![[-25.0, 35.0], [-15.0, 35.0], [-15.0, 38.0]], closed: false, fill: Fill::None, unit: 0 });
    // A polygon with a fill different from its stroke takes the body colour.
    assert_eq!(g[8], Graphic::Line { pts: vec![[20.0, 35.0], [26.0, 35.0], [23.0, 38.0]], closed: true, fill: Fill::Body, unit: 0 });
}

#[test]
fn ic_footprint() {
    let imp = import("ic_8pin.json");
    let fp = imp.footprint.as_ref().unwrap();
    assert_eq!(fp.id, "lcsc:SOIC-8-EX");
    assert_eq!(imp.symbol.props["footprint"], "lcsc:SOIC-8-EX");
    assert_eq!(fp.pads.len(), 8);
    let xs = [-1.905, -0.635, 0.635, 1.905];
    for (i, number) in ["1", "2", "3", "4"].iter().enumerate() {
        let p = pad(fp, number);
        assert!(close(p.x, xs[i]) && close(p.y, 2.54), "pad {number}");
    }
    for (i, number) in ["8", "7", "6", "5"].iter().enumerate() {
        let p = pad(fp, number);
        assert!(close(p.x, xs[i]) && close(p.y, -2.54), "pad {number}");
    }
    // Rotations by 90/180/270 are folded into width and height: all pads end up upright.
    for p in &fp.pads {
        assert_eq!((p.shape, p.kind, p.rot), (PadShape::Oval, PadKind::Smd, 0.0), "pad {}", p.number);
        assert!(close(p.w, 0.508) && close(p.h, 2.032), "pad {}: {} x {}", p.number, p.w, p.h);
    }

    let silk = layer(fp, "silk");
    assert_eq!(silk.len(), 4);
    // Pin-1 notch `M3990,3002 A2,2 0 0 0 3990,2998`: sweep 0 from below to above passes through
    // the right (+x), i.e. into the body: 270..450 degrees around (-2.54, 0).
    assert!(matches!(silk[0], Graphic::Arc { cx, cy, r, a1, a2, .. }
        if close(*cx, -2.54) && close(*cy, 0.0) && close(*r, 0.508) && close(*a1, 270.0) && close(*a2, 450.0)));
    assert!(matches!(silk[1], Graphic::Rect { x, y, w, h, fill: Fill::None, .. }
        if close(*x, -2.54) && close(*y, -1.524) && close(*w, 5.08) && close(*h, 3.048)));
    assert!(matches!(silk[2], Graphic::Circle { cx, cy, r, .. } if close(*cx, -1.905) && close(*cy, 1.016) && close(*r, 0.254)));
    // Free text is kept; the designator placeholder (type P) is not.
    assert!(matches!(silk[3], Graphic::Text { x, y, text, size, .. } if close(*x, -1.27) && close(*y, 0.254) && text == "EX8" && close(*size, 1.143)));
    assert_eq!(layer(fp, "fab").len(), 1);
    // Body outline +-2.4638 wide, pads +-3.556 tall; plus 0.25, rounded outward.
    let court = layer(fp, "courtyard");
    assert!(matches!(court[0], Graphic::Rect { x, y, w, h, .. } if close(*x, -2.72) && close(*y, -3.81) && close(*w, 5.44) && close(*h, 7.62)));
}

// ---------------------------------------------------------------------------------------------
// Mixed pad types
// ---------------------------------------------------------------------------------------------

#[test]
fn connector_symbol_is_centred_on_its_pins() {
    let imp = import("connector_mixed_pads.json");
    let s = &imp.symbol;
    assert_eq!(s.prefix, "J");
    assert_eq!(s.pins.len(), 9);
    // Nine pins 10 apart on the left: centred vertically, all on the grid.
    let ys: Vec<f64> = s.pins.iter().map(|p| p.y).collect();
    assert_eq!(ys, vec![-40.0, -30.0, -20.0, -10.0, 0.0, 10.0, 20.0, 30.0, 40.0]);
    assert!(s.pins.iter().all(|p| p.x == -20.0 && p.dir == PinDir::Right && p.kind == PinType::Passive));
    assert_eq!(pin(s, "S1").name, "SHELL");
    assert_eq!(s.graphics[0], Graphic::Rect { x: -10.0, y: -45.0, w: 30.0, h: 95.0, fill: Fill::Body, unit: 0 });
}

#[test]
fn connector_pads() {
    let imp = import("connector_mixed_pads.json");
    let fp = imp.footprint.as_ref().unwrap();
    assert_eq!(fp.pads.len(), 11);

    // EasyEDA rotates counter-clockwise, Electura clockwise: 45 -> 315.
    let p1 = pad(fp, "1");
    assert_eq!((p1.shape, p1.kind), (PadShape::Rect, PadKind::Smd));
    assert!(close(p1.x, -5.08) && close(p1.y, -5.08) && close(p1.w, 1.016) && close(p1.h, 2.032) && close(p1.rot, 315.0));

    // A polygon keeps its outline, relative to the pad's position.
    let p2 = pad(fp, "2");
    assert_eq!((p2.shape, p2.kind, p2.rot), (PadShape::Polygon, PadKind::Smd, 0.0));
    assert!(close(p2.x, -2.54) && close(p2.y, -5.08) && close(p2.w, 1.524) && close(p2.h, 2.54));

    // Round through-hole pad: 1.6 mm with a 1.0 mm drill.
    let p3 = pad(fp, "3");
    assert_eq!((p3.shape, p3.kind), (PadShape::Round, PadKind::Through));
    assert!(close(p3.w, 1.6) && close(p3.h, 1.6) && close(p3.drill.unwrap(), 1.0) && p3.slot.is_none());

    let p4 = pad(fp, "4");
    assert_eq!((p4.shape, p4.kind), (PadShape::Rect, PadKind::Through));
    assert!(close(p4.w, 1.524) && close(p4.drill.unwrap(), 1.016));

    let p5 = pad(fp, "5");
    assert_eq!((p5.shape, p5.kind, p5.side), (PadShape::Oval, PadKind::Smd, BoardSide::Bottom));
    assert!(p5.drill.is_none());

    // An ellipse with unequal axes is the closest to an oval.
    let p6 = pad(fp, "6");
    assert_eq!((p6.shape, p6.kind, p6.side), (PadShape::Oval, PadKind::Smd, BoardSide::Top));
    assert!(close(p6.w, 1.016) && close(p6.h, 2.032));

    // Slotted pads: drill = slot width, slot = overall slot length, along the long side.
    let s1 = pad(fp, "S1");
    assert_eq!((s1.shape, s1.kind, s1.rot), (PadShape::Oval, PadKind::Through, 0.0));
    assert!(close(s1.w, 1.1) && close(s1.h, 1.9) && close(s1.drill.unwrap(), 0.6) && close(s1.slot.unwrap(), 1.3));
    // The same pad turned by 90 degrees lies flat.
    let s2 = pad(fp, "S2");
    assert!(close(s2.w, 1.9) && close(s2.h, 1.1) && close(s2.drill.unwrap(), 0.6) && close(s2.slot.unwrap(), 1.3));
    assert_eq!(s2.rot, 0.0);

    // Non-plated: a pad flagged `N` and a HOLE shape; both unnumbered.
    let npth: Vec<_> = fp.pads.iter().filter(|p| p.kind == PadKind::Npth).collect();
    assert_eq!(npth.len(), 2);
    assert!(npth.iter().all(|p| p.number.is_empty() && p.shape == PadShape::Round));
    assert!(close(npth[0].x, 0.0) && close(npth[0].y, 2.54) && close(npth[0].drill.unwrap(), 1.016));
    assert!(close(npth[1].x, -2.54) && close(npth[1].y, 2.54) && close(npth[1].drill.unwrap(), 0.7) && close(npth[1].w, 0.7));
}

#[test]
fn connector_graphics_and_warnings() {
    let imp = import("connector_mixed_pads.json");
    let fp = imp.footprint.as_ref().unwrap();

    let silk = layer(fp, "silk");
    assert_eq!(silk.len(), 2);
    assert!(matches!(silk[0], Graphic::Line { pts, closed: false, .. } if pts.len() == 2));
    // A solid region made of two half arcs is a filled circle.
    assert!(matches!(silk[1], Graphic::Circle { cx, cy, r, fill: Fill::Solid, .. } if close(*cx, -5.842) && close(*cy, -2.54) && close(*r, 0.508)));
    // Board outline track and the `npth` region (a cut-out) go to the edge layer.
    let edge = layer(fp, "edge");
    assert_eq!(edge.len(), 2);
    assert!(matches!(edge[0], Graphic::Line { closed: false, .. }));
    assert!(matches!(edge[1], Graphic::Line { pts, closed: true, fill: Fill::None, .. } if pts.len() == 4 && close(pts[0][0], 7.62) && close(pts[0][1], 1.27)));
    let fab = layer(fp, "fab");
    assert!(matches!(fab[..], [Graphic::Line { pts, closed: true, fill: Fill::Solid, .. }] if pts.len() == 3));
    assert_eq!(layer(fp, "courtyard").len(), 1);

    let w = &imp.warnings;
    let has = |needle: &str| w.iter().any(|m| m.contains(needle));
    let free = pad(fp, "2");
    assert_eq!((free.shape, free.polygons.len(), free.polygons[0].len()), (PadShape::Polygon, 1, 5));
    assert!(has("ignored 1 via(s)"), "{w:?}");
    assert!(has("ignored 1 copper drawing(s) outside pads"), "{w:?}");
    assert!(has("ignored 1 bottom silkscreen drawing(s)"), "{w:?}");
    assert!(has("ignored 1 shape(s) of an unsupported kind"), "{w:?}");
    assert!(has("pin(s) 9 have no pad in footprint CONN-EX-6"), "{w:?}");
    assert!(has("pad(s) 7 of footprint CONN-EX-6 have no pin in the symbol"), "{w:?}");
    assert_eq!(w.len(), 6, "{w:?}");
}

// ---------------------------------------------------------------------------------------------
// Multi-unit
// ---------------------------------------------------------------------------------------------

#[test]
fn subparts_become_units() {
    let imp = import("dual_unit.json");
    let s = &imp.symbol;
    assert_eq!(s.id, "lcsc:C1000004");
    assert_eq!(s.prefix, "U");
    assert_eq!(s.units, 2);
    assert_eq!(s.pins.len(), 8);
    // Names are hidden on every pin, numbers shown.
    assert!(s.hide_pin_names && !s.hide_pin_numbers);

    let unit_of = |n: &str| pin(s, n).unit;
    assert_eq!(["1", "2", "3", "4", "8"].map(unit_of), [1, 1, 1, 1, 1]);
    assert_eq!(["5", "6", "7"].map(unit_of), [2, 2, 2]);

    // Each unit is centred on its own drawing.
    let p = pin(s, "1");
    assert_eq!((p.x, p.y, p.length, p.dir, p.kind), (40.0, 0.0, 20.0, PinDir::Left, PinType::Output));
    let p = pin(s, "2");
    assert_eq!((p.x, p.y, p.dir, p.kind), (-40.0, -10.0, PinDir::Right, PinType::Unspecified));
    let p = pin(s, "8");
    assert_eq!((p.x, p.y, p.length, p.dir), (0.0, -30.0, 20.0, PinDir::Down));
    let p = pin(s, "4");
    assert_eq!((p.x, p.y, p.dir), (0.0, 30.0, PinDir::Up));
    let p = pin(s, "7");
    assert_eq!((p.x, p.y, p.dir), (40.0, 0.0, PinDir::Left));
    let p = pin(s, "6");
    assert_eq!((p.x, p.y), (-40.0, -10.0));

    assert_eq!(s.graphics.iter().filter(|g| g.unit() == 1).count(), 2);
    assert_eq!(s.graphics.iter().filter(|g| g.unit() == 2).count(), 1);
    assert!(s.graphics.iter().all(|g| g.unit() != 0));
    assert_eq!(
        s.graphics[2],
        Graphic::Line { pts: vec![[-20.0, 20.0], [20.0, 0.0], [-20.0, -20.0], [-20.0, 20.0]], closed: false, fill: Fill::None, unit: 2 }
    );

    // No package in this response: the symbol is still imported.
    assert!(imp.footprint.is_none());
    assert!(!s.props.contains_key("footprint"));
    assert_eq!(imp.warnings, vec!["footprint: the response has no package".to_string()]);
}

// ---------------------------------------------------------------------------------------------
// General
// ---------------------------------------------------------------------------------------------

#[test]
fn accepts_the_bare_result_object() {
    let whole = load("passive_2pin.json");
    let a = convert_component(&whole).unwrap();
    let b = convert_component(&whole["result"]).unwrap();
    assert_eq!(a.symbol, b.symbol);
    assert_eq!(a.footprint, b.footprint);
}

#[test]
fn off_grid_pins_are_lengthened_or_reported() {
    let mut json = load("passive_2pin.json");
    let shapes = json["result"]["dataStr"]["shape"].as_array_mut().unwrap();
    // Pin 2 now starts 3 units further out. A new pin 3 hangs below the body, 4 units below the
    // grid row and 4 units to the right of a grid column.
    shapes[0] = serde_json::json!("P~show~1~2~43~0~0~rep2~0^^43~0^^M 43 0 h-13~#000000^^0~25~3~0~2~end~~~#000000^^0~35~-1~0~2~start~~~#000000^^0~33~0^^0~M 30 -3 L 27 0 L 30 3");
    shapes.push(serde_json::json!("P~show~1~3~24~14~270~rep9~0^^24~14^^M 24 14 v -10~#000000^^0~25~3~0~3~end~~~#000000^^0~35~-1~0~3~start~~~#000000^^0~33~0^^0~M 30 -3 L 27 0 L 30 3"));
    // Pin 4 sits on the grid of pin 1, so that grid is the majority.
    shapes.push(serde_json::json!("P~show~1~4~40~10~0~rep10~0^^40~10^^M 40 10 h -10~#000000^^0~25~3~0~4~end~~~#000000^^0~35~-1~0~4~start~~~#000000^^0~33~0^^0~M 30 -3 L 27 0 L 30 3"));
    let imp = convert_component(&json).unwrap();
    let s = &imp.symbol;
    let (p1, p2, p3) = (pin(s, "1"), pin(s, "2"), pin(s, "3"));
    // Along its own axis an off-grid pin is stretched outward to the next grid line; the body end
    // stays where it was.
    assert_eq!((p1.x.rem_euclid(10.0).abs(), p1.y.rem_euclid(10.0).abs(), p1.length), (0.0, 0.0, 10.0));
    assert_eq!((p2.x.rem_euclid(10.0).abs(), p2.y.rem_euclid(10.0).abs()), (0.0, 0.0));
    assert_eq!(p2.x - p1.x, 50.0);
    assert_eq!(p2.length, 20.0); // 13 + 7
    assert_eq!((p2.x - p2.length) - (p1.x + p1.length), 20.0); // the body is still 20 wide
    assert_eq!(p3.dir, PinDir::Up);
    assert_eq!(p3.y - p1.y, 20.0); // was 14 below, pushed out to 20
    assert_eq!(p3.length, 16.0);
    assert!(imp.warnings.iter().any(|w| w == "symbol: lengthened 2 pin(s) to reach the 10-unit grid"), "{:?}", imp.warnings);
    // Across its axis nothing can be done: pin 3 stays 4 units off a grid column and is reported.
    assert_eq!(p3.x - p1.x, 24.0);
    assert!(imp.warnings.iter().any(|w| w == "symbol: pin(s) 3 are off the 10-unit grid"), "{:?}", imp.warnings);
}

#[test]
fn output_serializes_in_camel_case_and_round_trips() {
    let imp = import("ic_8pin.json");
    let v = serde_json::to_value(&imp).unwrap();
    assert!(v.get("symbol").is_some() && v.get("footprint").is_some() && v.get("warnings").is_some());
    assert_eq!(v["symbol"]["pins"][0]["type"], "input");
    assert_eq!(v["footprint"]["graphics"][0]["layer"], "silk");
    let back: Imported = serde_json::from_value(v).unwrap();
    assert_eq!(back.symbol, imp.symbol);
    assert_eq!(back.footprint, imp.footprint);
}

#[test]
fn fixtures_render_to_svg() {
    // Smoke test for the rendering helper used for visual checks.
    for name in ["passive_2pin.json", "ic_8pin.json", "connector_mixed_pads.json", "dual_unit.json"] {
        let imp = import(name);
        let svg = common::symbol_svg(&imp.symbol);
        assert!(svg.starts_with("<svg") && svg.ends_with("</svg>") && !svg.contains("NaN"), "{name}");
        if let Some(fp) = &imp.footprint {
            let svg = common::footprint_svg(fp);
            assert!(svg.starts_with("<svg") && !svg.contains("NaN") && !svg.contains("inf"), "{name}");
        }
    }
}

#[test]
fn malformed_shapes_never_panic() {
    // The response is untrusted input: cut every shape string short at every position (and feed
    // some junk) and make sure conversion still returns, with finite numbers.
    for name in ["passive_2pin.json", "ic_8pin.json", "connector_mixed_pads.json", "dual_unit.json"] {
        let base = load(name);
        for which in ["dataStr", "packageDetail"] {
            let list = if which == "dataStr" { &base["result"]["dataStr"]["shape"] } else { &base["result"]["packageDetail"]["dataStr"]["shape"] };
            let Some(shapes) = list.as_array() else { continue };
            for (i, shape) in shapes.iter().enumerate() {
                let text = shape.as_str().unwrap();
                let mut variants: Vec<String> = text.char_indices().step_by(3).map(|(n, _)| text[..n].to_string()).collect();
                variants.push(text.replace('~', "~~"));
                variants.push(text.replace(' ', ""));
                variants.push(text.replace("0", "1e999"));
                variants.push(text.replace("0", "-"));
                variants.push(text.replace("^^", "^"));
                for v in variants {
                    let mut json = base.clone();
                    if which == "dataStr" {
                        json["result"]["dataStr"]["shape"][i] = serde_json::Value::String(v);
                    } else {
                        json["result"]["packageDetail"]["dataStr"]["shape"][i] = serde_json::Value::String(v);
                    }
                    if let Ok(imp) = convert_component(&json) {
                        let out = serde_json::to_string(&imp).unwrap();
                        // serde_json writes non-finite floats as null.
                        assert!(!out.contains(":null") || out.contains("\"footprint\":null"), "{name} shape {i}: non-finite number");
                    }
                }
            }
        }
    }
    // Wrong JSON types in the envelope are errors or tolerated, never panics.
    for junk in [
        serde_json::json!(null),
        serde_json::json!([1, 2, 3]),
        serde_json::json!({"result": {"dataStr": 5}}),
        serde_json::json!({"result": {"dataStr": {"shape": "P~"}}}),
        serde_json::json!({"result": {"dataStr": {"shape": [1, null, {}], "head": {"x": [], "c_para": 3}}, "packageDetail": {"dataStr": {"shape": [7]}}}}),
        serde_json::json!({"result": {"title": "X", "dataStr": {"shape": [], "head": {}}, "packageDetail": {"title": "P", "dataStr": {"shape": ["PAD~", "TRACK", "ARC~1~3~~M 0 0 A", "SOLIDREGION~3~~zz"]}}, "subparts": [3, {"dataStr": {"shape": []}}]}}),
    ] {
        let _ = convert_component(&junk);
    }
}

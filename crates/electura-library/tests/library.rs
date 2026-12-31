//! Consistency checks for the built-in library and the box-symbol generator.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use electura_core::{Fill, Graphic, PinDir, PinType, Side, Symbol};
use electura_library::{box_symbol, builtin, BoxPin, BoxSpec, BOX_PIN_LENGTH};

const CATEGORIES: &[&str] = &[
    "Passives",
    "Diodes",
    "Transistors",
    "Analog",
    "Power",
    "Logic",
    "MCU",
    "Memory",
    "Interface",
    "Sensors",
    "Connectors",
    "Switches",
    "Opto",
    "Electromechanical",
    "Power symbols",
    "Misc",
];

/// Symbols that legitimately have no pins.
const PINLESS: &[&str] = &["MountingHole", "Fiducial"];

fn on_grid(v: f64) -> bool {
    (v / 10.0 - (v / 10.0).round()).abs() < 1e-9
}

fn graphic_unit(g: &Graphic) -> u32 {
    match g {
        Graphic::Line { unit, .. }
        | Graphic::Rect { unit, .. }
        | Graphic::Circle { unit, .. }
        | Graphic::Arc { unit, .. }
        | Graphic::Text { unit, .. } => *unit,
    }
}

fn graphic_coords(g: &Graphic) -> Vec<f64> {
    match g {
        Graphic::Line { pts, .. } => pts.iter().flatten().copied().collect(),
        Graphic::Rect { x, y, w, h, .. } => vec![*x, *y, *w, *h],
        Graphic::Circle { cx, cy, r, .. } => vec![*cx, *cy, *r],
        Graphic::Arc { cx, cy, r, a1, a2, .. } => vec![*cx, *cy, *r, *a1, *a2],
        Graphic::Text { x, y, size, .. } => vec![*x, *y, *size],
    }
}

#[test]
fn library_is_large() {
    let n = builtin().len();
    assert!(n >= 300, "only {n} built-in symbols");
}

#[test]
fn ids_are_unique_and_prefixed() {
    let mut seen = HashSet::new();
    for s in builtin() {
        assert_eq!(s.id, format!("builtin:{}", s.name), "id does not match name");
        assert!(!s.name.is_empty() && !s.name.contains(char::is_whitespace), "bad name {:?}", s.name);
        assert!(seen.insert(s.id.clone()), "duplicate id {}", s.id);
    }
}

#[test]
fn order_is_deterministic() {
    let a: Vec<String> = builtin().into_iter().map(|s| s.id).collect();
    let b: Vec<String> = builtin().into_iter().map(|s| s.id).collect();
    assert_eq!(a, b);
}

#[test]
fn pins_are_on_the_grid() {
    for s in builtin() {
        for p in &s.pins {
            assert!(on_grid(p.x) && on_grid(p.y), "{}: pin {} at ({}, {}) is off the 10-unit grid", s.name, p.number, p.x, p.y);
            assert!(p.length >= 0.0 && p.length.is_finite(), "{}: pin {} has length {}", s.name, p.number, p.length);
        }
    }
}

#[test]
fn pins_do_not_share_a_connection_point() {
    // Two visible pins of one unit on the same point would be shorted on placement.
    for s in builtin() {
        let mut seen = HashSet::new();
        for p in &s.pins {
            let key = (p.unit, p.x.round() as i64, p.y.round() as i64);
            assert!(seen.insert(key), "{}: two pins at ({}, {}) in unit {}", s.name, p.x, p.y, p.unit);
        }
    }
}

#[test]
fn pin_numbers_are_unique() {
    for s in builtin() {
        let mut seen = HashSet::new();
        for p in &s.pins {
            assert!(!p.number.is_empty(), "{}: pin without a number", s.name);
            assert!(seen.insert(p.number.clone()), "{}: duplicate pin number {}", s.name, p.number);
        }
    }
}

#[test]
fn metadata_is_complete() {
    for s in builtin() {
        assert!(CATEGORIES.contains(&s.category.as_str()), "{}: unknown category {:?}", s.name, s.category);
        assert!(!s.description.trim().is_empty(), "{}: no description", s.name);
        assert!(!s.keywords.trim().is_empty(), "{}: no keywords", s.name);
        assert_eq!(s.keywords, s.keywords.to_lowercase(), "{}: keywords must be lowercase", s.name);
        assert!(!s.prefix.is_empty(), "{}: no reference prefix", s.name);
        assert!(!s.graphics.is_empty(), "{}: no graphics", s.name);
        assert!(s.props.get("value").is_some_and(|v| !v.is_empty()), "{}: no value property", s.name);
        if PINLESS.contains(&s.name.as_str()) {
            assert!(s.pins.is_empty(), "{}: expected no pins", s.name);
        } else {
            assert!(!s.pins.is_empty(), "{}: no pins", s.name);
        }
        if let Some(fp) = s.props.get("footprint") {
            assert!(fp.contains(':') && !fp.contains(' '), "{}: malformed footprint {fp:?}", s.name);
        }
    }
}

#[test]
fn geometry_is_finite() {
    for s in builtin() {
        for g in &s.graphics {
            for v in graphic_coords(g) {
                assert!(v.is_finite(), "{}: non-finite coordinate in {g:?}", s.name);
            }
            if let Graphic::Line { pts, .. } = g {
                assert!(pts.len() >= 2, "{}: polyline with fewer than two points", s.name);
            }
        }
    }
}

#[test]
fn units_are_populated() {
    for s in builtin() {
        assert!(s.units >= 1, "{}: units must be at least 1", s.name);
        for p in &s.pins {
            assert!(p.unit <= s.units, "{}: pin {} in unit {} of {}", s.name, p.number, p.unit, s.units);
        }
        for g in &s.graphics {
            assert!(graphic_unit(g) <= s.units, "{}: graphic in unit {} of {}", s.name, graphic_unit(g), s.units);
        }
        if s.units > 1 {
            for u in 1..=s.units {
                assert!(s.pins.iter().any(|p| p.unit == u), "{}: unit {u} has no pins", s.name);
                assert!(s.graphics.iter().any(|g| graphic_unit(g) == u || graphic_unit(g) == 0), "{}: unit {u} has no graphics", s.name);
            }
        }
    }
}

#[test]
fn power_symbols_are_well_formed() {
    let all = builtin();
    let power: Vec<&Symbol> = all.iter().filter(|s| s.power).collect();
    assert!(power.len() >= 20);
    for s in &power {
        assert_eq!(s.category, "Power symbols", "{}", s.name);
        assert_eq!(s.prefix, "#PWR", "{}", s.name);
        assert_eq!(s.pins.len(), 1, "{}: power symbols have exactly one pin", s.name);
        let p = &s.pins[0];
        assert_eq!(p.kind, PinType::PowerIn, "{}", s.name);
        assert_eq!((p.x, p.y), (0.0, 0.0), "{}: pin must sit on the origin", s.name);
        assert!(s.hide_pin_names && s.hide_pin_numbers, "{}", s.name);
        assert!(s.props.get("value").is_some_and(|v| !v.is_empty()), "{}: no net name", s.name);
    }
    for s in all.iter().filter(|s| s.category == "Power symbols" && s.name != "Supplied") {
        assert!(s.power, "{}: in the power symbol category but not a power symbol", s.name);
    }
    // The value is the net name; two symbols with the same value would silently join nets.
    let mut nets = BTreeMap::new();
    for s in &power {
        if let Some(other) = nets.insert(s.props["value"].clone(), s.name.clone()) {
            // Different ground styles deliberately get different nets.
            panic!("{} and {other} share the net name {}", s.name, s.props["value"]);
        }
    }
}

#[test]
fn one_flag_marks_a_net_as_supplied() {
    let all = builtin();
    let flags: Vec<&Symbol> = all.iter().filter(|s| electura_core::netlist::marks_supply(s)).collect();
    assert_eq!(flags.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["builtin:Supplied"]);
    let (flag, pin) = (flags[0], &flags[0].pins[0]);
    assert!(!flag.power && flag.prefix == "#FLG" && flag.pins.len() == 1);
    assert_eq!((pin.kind, pin.x, pin.y, pin.length), (PinType::PowerOut, 0.0, 0.0, 0.0));
}

#[test]
fn two_pin_passives_follow_the_convention() {
    let all = builtin();
    for name in ["R", "C", "L", "C_Polarized", "Fuse", "FerriteBead"] {
        let s = all.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("{name} missing"));
        let p1 = s.pins.iter().find(|p| p.number == "1").unwrap();
        let p2 = s.pins.iter().find(|p| p.number == "2").unwrap();
        assert_eq!((p1.x, p1.y, p1.dir), (0.0, -20.0, PinDir::Down), "{name} pin 1");
        assert_eq!((p2.x, p2.y, p2.dir), (0.0, 20.0, PinDir::Up), "{name} pin 2");
        assert!(s.hide_pin_names && s.hide_pin_numbers, "{name}");
    }
    for name in ["D", "LED", "D_Schottky", "D_Zener", "1N4148"] {
        let s = all.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("{name} missing"));
        let k = s.pins.iter().find(|p| p.number == "1").unwrap();
        let a = s.pins.iter().find(|p| p.number == "2").unwrap();
        assert_eq!((k.name.as_str(), k.x, k.y), ("K", 20.0, 0.0), "{name} cathode");
        assert_eq!((a.name.as_str(), a.x, a.y), ("A", -20.0, 0.0), "{name} anode");
    }
}

#[test]
fn builtin_round_trips_through_json() {
    let all = builtin();
    let json = serde_json::to_string(&all).unwrap();
    let back: Vec<Symbol> = serde_json::from_str(&json).unwrap();
    assert_eq!(all, back);
}

// ---- box generator -------------------------------------------------------------------------

fn pin(number: &str, name: &str, side: Side) -> BoxPin {
    BoxPin { number: number.into(), name: name.into(), side, ..Default::default() }
}

fn spec(pins: Vec<BoxPin>) -> BoxSpec {
    BoxSpec { id: "user:test".into(), name: "TEST".into(), pins, ..Default::default() }
}

/// The body rectangle of a box symbol as (x, y, w, h).
fn body(s: &Symbol) -> (f64, f64, f64, f64) {
    let rects: Vec<_> = s
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Rect { x, y, w, h, fill: Fill::Body, .. } => Some((*x, *y, *w, *h)),
            _ => None,
        })
        .collect();
    assert_eq!(rects.len(), 1, "{}: expected one body rectangle", s.name);
    rects[0]
}

/// Checks that hold for every generated box symbol.
fn check_box(s: &Symbol) {
    let (x, y, w, h) = body(s);
    assert!(on_grid(x) && on_grid(y), "{}: body corner off grid", s.name);
    assert!((x + w / 2.0).abs() < 1e-9 && (y + h / 2.0).abs() < 1e-9, "{}: body not centred", s.name);
    assert!(w >= 40.0 && h >= 20.0, "{}: body too small ({w} x {h})", s.name);
    let (hw, hh) = (w / 2.0, h / 2.0);
    let mut points = HashSet::new();
    for p in s.pins.iter().filter(|p| !p.hidden) {
        assert!(on_grid(p.x) && on_grid(p.y), "{}: pin {} off grid", s.name, p.number);
        assert_eq!(p.length, BOX_PIN_LENGTH);
        assert!(points.insert((p.x as i64, p.y as i64)), "{}: pins overlap at ({}, {})", s.name, p.x, p.y);
        match p.dir {
            PinDir::Right => assert!(p.x == -hw - BOX_PIN_LENGTH && p.y.abs() < hh, "{}: left pin {} misplaced", s.name, p.number),
            PinDir::Left => assert!(p.x == hw + BOX_PIN_LENGTH && p.y.abs() < hh, "{}: right pin {} misplaced", s.name, p.number),
            PinDir::Down => assert!(p.y == -hh - BOX_PIN_LENGTH && p.x.abs() < hw, "{}: top pin {} misplaced", s.name, p.number),
            PinDir::Up => assert!(p.y == hh + BOX_PIN_LENGTH && p.x.abs() < hw, "{}: bottom pin {} misplaced", s.name, p.number),
        }
    }
}

#[test]
fn box_with_no_pins() {
    let s = box_symbol(&spec(vec![]));
    assert_eq!(s.id, "user:test");
    assert_eq!(s.name, "TEST");
    assert_eq!(s.prefix, "U");
    assert_eq!(s.units, 1);
    assert!(s.pins.is_empty());
    check_box(&s);
    assert_eq!(body(&s), (-20.0, -10.0, 40.0, 20.0));
}

#[test]
fn box_with_one_pin() {
    for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
        let s = box_symbol(&spec(vec![pin("1", "A", side)]));
        assert_eq!(s.pins.len(), 1);
        check_box(&s);
        let p = &s.pins[0];
        let expect = match side {
            Side::Left => PinDir::Right,
            Side::Right => PinDir::Left,
            Side::Top => PinDir::Down,
            Side::Bottom => PinDir::Up,
        };
        assert_eq!(p.dir, expect, "{side:?}");
    }
}

#[test]
fn box_with_a_hundred_pins() {
    let pins: Vec<BoxPin> = (1..=100)
        .map(|i| pin(&i.to_string(), &format!("P{i}"), if i <= 50 { Side::Left } else { Side::Right }))
        .collect();
    let s = box_symbol(&spec(pins));
    assert_eq!(s.pins.len(), 100);
    check_box(&s);
    let left: Vec<_> = s.pins.iter().filter(|p| p.dir == PinDir::Right).collect();
    assert_eq!(left.len(), 50);
    // Listed order, 10-unit pitch, top to bottom.
    for (i, w) in left.windows(2).enumerate() {
        assert_eq!(w[1].y - w[0].y, 10.0, "pitch after pin {i}");
        assert_eq!(w[0].number, (i + 1).to_string());
    }
    let (_, _, _, h) = body(&s);
    assert!(h >= 500.0);
}

#[test]
fn box_with_all_four_sides() {
    let mut pins = Vec::new();
    for (side, names) in [
        (Side::Left, vec!["IN1", "IN2", "IN3"]),
        (Side::Right, vec!["OUT1", "OUT2"]),
        (Side::Top, vec!["VCC", "VDDA", "VBAT"]),
        (Side::Bottom, vec!["GND", "AGND"]),
    ] {
        for name in names {
            pins.push(pin(&(pins.len() + 1).to_string(), name, side));
        }
    }
    let s = box_symbol(&spec(pins));
    check_box(&s);
    let count = |d: PinDir| s.pins.iter().filter(|p| p.dir == d).count();
    assert_eq!((count(PinDir::Right), count(PinDir::Left), count(PinDir::Down), count(PinDir::Up)), (3, 2, 3, 2));
    // Top and bottom pins are centred horizontally.
    let xs = |d: PinDir| -> Vec<f64> { s.pins.iter().filter(|p| p.dir == d).map(|p| p.x).collect() };
    assert_eq!(xs(PinDir::Down), vec![-10.0, 0.0, 10.0]);
    let bottom = xs(PinDir::Up);
    assert_eq!(bottom[1] - bottom[0], 10.0);
    assert!(bottom.iter().all(|x| x.abs() <= 10.0));
    // Left/right rows start below the vertical names of the top pins.
    let (_, y, _, _) = body(&s);
    let first_row = s.pins.iter().filter(|p| p.dir == PinDir::Right).map(|p| p.y).fold(f64::MAX, f64::min);
    assert!(first_row - y >= 20.0, "rows start {} below the top edge", first_row - y);
}

#[test]
fn box_grows_with_long_names() {
    let short = box_symbol(&spec(vec![pin("1", "A", Side::Left), pin("2", "B", Side::Right)]));
    let long = box_symbol(&spec(vec![
        pin("1", "A_VERY_LONG_PIN_NAME_INDEED", Side::Left),
        pin("2", "ANOTHER_QUITE_LONG_PIN_NAME", Side::Right),
    ]));
    check_box(&short);
    check_box(&long);
    let (_, _, w_short, _) = body(&short);
    let (_, _, w_long, _) = body(&long);
    assert!(w_long > w_short);
    // About 3 units per character on each side.
    assert!(w_long >= (27.0 + 27.0) * 3.0, "width {w_long} too small for the names");
    // A long symbol name alone also widens the body.
    let named = box_symbol(&BoxSpec { name: "STM32F103C8T6".into(), ..spec(vec![]) });
    assert!(body(&named).2 > 40.0);
    // Long names on the top edge make room above the rows.
    let tall = box_symbol(&spec(vec![pin("1", "IN", Side::Left), pin("2", "LONG_SUPPLY_NAME", Side::Top)]));
    check_box(&tall);
    assert!(body(&tall).3 > body(&short).3);
}

#[test]
fn box_gaps_flags_and_types() {
    let s = box_symbol(&BoxSpec {
        id: "user:flags".into(),
        name: "FLAGS".into(),
        prefix: "IC".into(),
        description: "Test part".into(),
        keywords: "test".into(),
        category: "Logic".into(),
        pins: vec![
            BoxPin { number: "1".into(), name: "CLK".into(), kind: PinType::Input, clock: true, ..Default::default() },
            BoxPin { number: "2".into(), name: "RST".into(), kind: PinType::Input, inverted: true, gap: true, ..Default::default() },
            BoxPin { number: "3".into(), name: "Q".into(), kind: PinType::Output, side: Side::Right, ..Default::default() },
        ],
        props: BTreeMap::from([("value".to_string(), "FLAGS".to_string())]),
    });
    check_box(&s);
    assert_eq!(s.prefix, "IC");
    assert_eq!(s.category, "Logic");
    assert_eq!(s.props["value"], "FLAGS");
    let p = |n: &str| s.pins.iter().find(|p| p.number == n).unwrap();
    assert!(p("1").clock && !p("1").inverted);
    assert!(p("2").inverted);
    assert_eq!(p("3").kind, PinType::Output);
    // The gap leaves one empty slot before pin 2.
    assert_eq!(p("2").y - p("1").y, 20.0);
}

#[test]
fn box_spec_reads_camel_case_json() {
    let spec: BoxSpec = serde_json::from_str(
        r#"{"id":"user:x","name":"X","pins":[
            {"number":"1","name":"A","type":"input","side":"left"},
            {"number":"2","name":"Y","type":"output","side":"right","inverted":true},
            {"number":"3","name":"VCC","type":"power_in","side":"top"},
            {"number":"4","type":"power_in","side":"bottom","gap":true},
            {"number":"5"}]}"#,
    )
    .unwrap();
    assert_eq!(spec.pins.len(), 5);
    assert_eq!(spec.pins[2].kind, PinType::PowerIn);
    assert_eq!(spec.pins[4].side, Side::Left);
    let s = box_symbol(&spec);
    check_box(&s);
    let numbers: BTreeSet<&str> = s.pins.iter().map(|p| p.number.as_str()).collect();
    assert_eq!(numbers.len(), 5);
    // The spec itself round-trips.
    let again: BoxSpec = serde_json::from_str(&serde_json::to_string(&spec).unwrap()).unwrap();
    assert_eq!(serde_json::to_value(&again).unwrap(), serde_json::to_value(&spec).unwrap());
}

#[test]
fn builtin_box_symbols_satisfy_the_box_rules() {
    // Every built-in drawn by the generator (one body rectangle, 20-unit pins) obeys the same
    // placement rules as user-made boxes.
    let mut checked = 0;
    for s in builtin() {
        let only_rect = s.graphics.len() == 1 && matches!(s.graphics[0], Graphic::Rect { fill: Fill::Body, .. });
        let visible: Vec<_> = s.pins.iter().filter(|p| !p.hidden).collect();
        if only_rect && s.units == 1 && !visible.is_empty() && visible.iter().all(|p| p.length == BOX_PIN_LENGTH) {
            check_box(&s);
            // Hidden no-connect pins are parked inside the body.
            let (x, y, w, h) = body(&s);
            for p in s.pins.iter().filter(|p| p.hidden) {
                assert!(p.x > x && p.x < x + w && p.y > y && p.y < y + h, "{}: hidden pin {} outside the body", s.name, p.number);
            }
            checked += 1;
        }
    }
    assert!(checked >= 100, "only {checked} box symbols found");
}

//! The symbols of power ports. Altium knows a dozen looks and draws them itself; these are drawn
//! for Electura.

use electura_core::{Fill, Graphic, Pin, PinDir, PinType, Symbol};
use std::collections::BTreeMap;

/// Whether the look hangs down from its wire, as a ground does.
fn hangs(style: i64) -> bool {
    matches!(style, 4..=6 | 8 | 9)
}

/// The turn that makes the symbol point in Altium's direction (0 right, 1 up, 2 left, 3 down).
pub fn rotation(style: i64, orientation: i64) -> i32 {
    let up = [90, 0, 270, 180][orientation.rem_euclid(4) as usize];
    if hangs(style) { (up + 180) % 360 } else { up }
}

/// The symbol of a look; its pin is at the origin.
pub fn symbol(style: i64) -> Symbol {
    let line = |pts: &[(f64, f64)]| Graphic::Line { pts: pts.iter().map(|p| [p.0, p.1]).collect(), closed: false, fill: Fill::None, unit: 0 };
    let shape = |pts: &[(f64, f64)]| Graphic::Line { pts: pts.iter().map(|p| [p.0, p.1]).collect(), closed: true, fill: Fill::None, unit: 0 };
    let bars = |list: &[(f64, f64)]| list.iter().map(|(y, w)| line(&[(-w, *y), (*w, *y)])).collect::<Vec<_>>();
    let (name, description, mut graphics) = match style {
        0 => ("Power circle", "Supply, drawn as a circle", vec![Graphic::Circle { cx: 0.0, cy: -12.0, r: 4.0, fill: Fill::None, unit: 0 }]),
        1 | 7 => ("Power arrow", "Supply, drawn as an arrow", vec![shape(&[(-3.0, -8.0), (3.0, -8.0), (0.0, -15.0)])]),
        3 => ("Power wave", "Supply, drawn as a wave", vec![line(&[(-8.0, -8.0), (-4.0, -11.0), (0.0, -8.0), (4.0, -5.0), (8.0, -8.0)])]),
        4 | 8 => ("Power ground", "Power ground", bars(&[(10.0, 10.0), (13.0, 7.0), (16.0, 4.0), (19.0, 1.0)])),
        5 => ("Signal ground", "Signal ground", vec![shape(&[(-10.0, 10.0), (10.0, 10.0), (0.0, 20.0)])]),
        6 | 9 => ("Earth", "Earth", vec![line(&[(-10.0, 10.0), (10.0, 10.0)]), line(&[(-10.0, 10.0), (-14.0, 17.0)]), line(&[(0.0, 10.0), (-4.0, 17.0)]), line(&[(10.0, 10.0), (6.0, 17.0)])]),
        _ => ("Power bar", "Supply, drawn as a bar", bars(&[(-10.0, 8.0)])),
    };
    let end = if hangs(style) { 10.0 } else { -8.0 };
    let end = if !hangs(style) && name == "Power bar" { -10.0 } else { end };
    graphics.insert(0, line(&[(0.0, 0.0), (0.0, end)]));
    Symbol {
        id: format!("altium-power:{name}"),
        name: name.into(),
        prefix: "#PWR".into(),
        description: description.into(),
        category: "Power symbols".into(),
        units: 1,
        power: true,
        hide_pin_names: true,
        hide_pin_numbers: true,
        pins: vec![Pin { number: "1".into(), name: name.into(), dir: if hangs(style) { PinDir::Down } else { PinDir::Up }, kind: PinType::PowerIn, length: 0.0, ..Default::default() }],
        graphics,
        props: BTreeMap::new(),
        ..Default::default()
    }
}

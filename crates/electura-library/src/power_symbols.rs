//! Power symbols: one `power_in` pin at the origin that joins the global net named by the value.
//! With them the flag that marks a net as supplied, which names no net.

use crate::builder::*;
use electura_core::{Fill, Symbol};

#[derive(Clone, Copy)]
enum Style {
    /// Stub up with a bar on top (positive rails).
    RailUp,
    /// Stub down with a bar below (negative rails).
    RailDown,
    /// Three shrinking lines (signal ground).
    Ground,
    /// Hollow triangle (analog ground).
    GroundTriangle,
    /// Solid bar (digital ground).
    GroundBar,
    /// Bar with slanted hatches (power / chassis ground).
    GroundChassis,
    /// Three-line earth in a circle (protective earth).
    Earth,
}

fn power(name: &str, style: Style, description: &str, keywords: &str) -> Symbol {
    let s = Sym::new(name, "#PWR", "Power symbols", description, keywords).power().hide_pins().value(name);
    let s = match style {
        Style::RailUp => s
            .pin_l("1", name, 0.0, 0.0, Up, 0.0, PWR)
            .line(&[(0.0, 0.0), (0.0, -10.0)])
            .line(&[(-8.0, -10.0), (8.0, -10.0)]),
        Style::RailDown => s
            .pin_l("1", name, 0.0, 0.0, Down, 0.0, PWR)
            .line(&[(0.0, 0.0), (0.0, 10.0)])
            .line(&[(-8.0, 10.0), (8.0, 10.0)]),
        Style::Ground => s
            .pin_l("1", name, 0.0, 0.0, Down, 0.0, PWR)
            .line(&[(0.0, 0.0), (0.0, 10.0)])
            .line(&[(-10.0, 10.0), (10.0, 10.0)])
            .line(&[(-6.0, 14.0), (6.0, 14.0)])
            .line(&[(-2.0, 18.0), (2.0, 18.0)]),
        Style::GroundTriangle => s
            .pin_l("1", name, 0.0, 0.0, Down, 0.0, PWR)
            .line(&[(0.0, 0.0), (0.0, 10.0)])
            .poly(&[(-10.0, 10.0), (10.0, 10.0), (0.0, 20.0)], Fill::None),
        Style::GroundBar => s
            .pin_l("1", name, 0.0, 0.0, Down, 0.0, PWR)
            .line(&[(0.0, 0.0), (0.0, 10.0)])
            .rect(-10.0, 10.0, 20.0, 3.0, Fill::Solid),
        Style::GroundChassis => s
            .pin_l("1", name, 0.0, 0.0, Down, 0.0, PWR)
            .line(&[(0.0, 0.0), (0.0, 10.0)])
            .line(&[(-10.0, 10.0), (10.0, 10.0)])
            .line(&[(-10.0, 10.0), (-14.0, 17.0)])
            .line(&[(0.0, 10.0), (-4.0, 17.0)])
            .line(&[(10.0, 10.0), (6.0, 17.0)]),
        Style::Earth => s
            .pin_l("1", name, 0.0, 0.0, Down, 0.0, PWR)
            .line(&[(0.0, 0.0), (0.0, 12.0)])
            .line(&[(-8.0, 12.0), (8.0, 12.0)])
            .line(&[(-5.0, 16.0), (5.0, 16.0)])
            .line(&[(-2.0, 20.0), (2.0, 20.0)])
            .circle(0.0, 16.0, 11.0, Fill::None),
    };
    s.done()
}

/// The flag that tells the electrical check that the net it is on is supplied, whatever the parts on
/// the net say. It joins nothing and is not a component. KiCad's counterpart is `PWR_FLAG`.
pub fn supplied_flag() -> Symbol {
    Sym::new(
        "Supplied",
        "#FLG",
        "Power symbols",
        "Marks a net as supplied, so that the electrical check does not ask for its source",
        "supplied flag power source net pwr_flag supply mark",
    )
    .hide_pins()
    .value("Supplied")
    .pin_l("1", "", 0.0, 0.0, Up, 0.0, PWO)
    .line(&[(0.0, 0.0), (0.0, -18.0)])
    .poly(&[(0.0, -18.0), (12.0, -14.0), (0.0, -10.0)], Fill::Solid)
    .done()
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = vec![
        power("GND", Style::Ground, "Ground", "gnd ground 0v common return power"),
        power("GNDA", Style::GroundTriangle, "Analog ground", "gnda agnd analog ground power"),
        power("GNDD", Style::GroundBar, "Digital ground", "gndd dgnd digital ground power"),
        power("GNDPWR", Style::GroundChassis, "Power ground", "gndpwr pgnd power ground chassis"),
        power("Earth", Style::Earth, "Protective earth", "earth pe protective ground mains"),
    ];
    let rails: &[(&str, &str)] = &[
        ("+1V2", "1.2v"),
        ("+1V8", "1.8v"),
        ("+2V5", "2.5v"),
        ("+3V3", "3.3v 3v3"),
        ("+3.3VA", "3.3v analog 3v3a avdd"),
        ("+5V", "5v"),
        ("+5VA", "5v analog"),
        ("+9V", "9v"),
        ("+12V", "12v"),
        ("+15V", "15v"),
        ("+24V", "24v"),
        ("+48V", "48v"),
        ("VCC", "vcc supply"),
        ("VDD", "vdd supply"),
        ("VDDA", "vdda analog supply"),
        ("VBAT", "vbat battery"),
        ("VBUS", "vbus usb 5v"),
        ("VIN", "vin input supply"),
        ("VPP", "vpp programming"),
        ("VAA", "vaa analog supply"),
        ("+BATT", "battery positive"),
        ("VDC", "vdc dc supply"),
    ];
    for (name, kw) in rails {
        v.push(power(name, Style::RailUp, &format!("Power rail {name}"), &format!("power rail supply {kw}")));
    }
    let negative: &[(&str, &str)] = &[
        ("-3V3", "-3.3v"),
        ("-5V", "-5v"),
        ("-9V", "-9v"),
        ("-12V", "-12v"),
        ("-15V", "-15v"),
        ("-24V", "-24v"),
        ("VSS", "vss"),
        ("VEE", "vee"),
        ("VSSA", "vssa analog"),
        ("-BATT", "battery negative"),
    ];
    for (name, kw) in negative {
        v.push(power(
            name,
            Style::RailDown,
            &format!("Negative power rail {name}"),
            &format!("power rail supply negative {kw}"),
        ));
    }
    v.push(supplied_flag());
    v
}

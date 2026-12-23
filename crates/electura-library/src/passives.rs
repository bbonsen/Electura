//! Resistors, capacitors, inductors and other passives.
//!
//! Two-pin passives are vertical: pin 1 at (0, -20), pin 2 at (0, 20), body between y = -10..10.
//! Pin numbering of the generic multi-pin parts follows the KiCad `Device` library so that the
//! same footprints fit.

use crate::builder::*;
use electura_core::{Fill, Symbol};

const CAT: &str = "Passives";

/// A vertical two-pin part with hidden pin names and numbers.
fn two_pin(name: &str, prefix: &str, description: &str, keywords: &str, value: &str) -> Sym {
    two_pin_named(name, prefix, description, keywords, value, "", "")
}

fn two_pin_named(
    name: &str,
    prefix: &str,
    description: &str,
    keywords: &str,
    value: &str,
    n1: &str,
    n2: &str,
) -> Sym {
    Sym::new(name, prefix, CAT, description, keywords)
        .value(value)
        .hide_pins()
        .pin("1", n1, 0.0, -20.0, Down, PAS)
        .pin("2", n2, 0.0, 20.0, Up, PAS)
}

/// IEC resistor body.
fn r_body(s: Sym) -> Sym {
    s.rect(-4.0, -10.0, 8.0, 20.0, Fill::None)
}

/// Capacitor plates with their leads.
fn c_plates(s: Sym) -> Sym {
    s.line(&[(0.0, -10.0), (0.0, -2.0)])
        .line(&[(0.0, 2.0), (0.0, 10.0)])
        .line(&[(-8.0, -2.0), (8.0, -2.0)])
        .line(&[(-8.0, 2.0), (8.0, 2.0)])
}

/// Four inductor humps along the vertical axis, bulging to the right.
fn l_coil(mut s: Sym) -> Sym {
    for cy in [-7.5, -2.5, 2.5, 7.5] {
        s = s.arc(0.0, cy, 2.5, -90.0, 90.0);
    }
    s
}

/// Quartz element between the pins: two plates around a rectangle, with leads.
fn crystal_element(s: Sym) -> Sym {
    s.line(&[(0.0, -10.0), (0.0, -4.5)])
        .line(&[(0.0, 4.5), (0.0, 10.0)])
        .line(&[(-7.0, -4.5), (7.0, -4.5)])
        .line(&[(-7.0, 4.5), (7.0, 4.5)])
        .rect(-9.0, -2.5, 18.0, 5.0, Fill::None)
}

/// Potentiometer-style three-pin resistor: 1 and 3 are the ends, 2 is the wiper.
fn pot(name: &str, description: &str, keywords: &str, trimmer: bool, us: bool) -> Symbol {
    let s = Sym::new(name, "RV", CAT, description, keywords)
        .value("10k")
        .hide_names()
        .pin("1", "1", 0.0, -20.0, Down, PAS)
        .pin("3", "3", 0.0, 20.0, Up, PAS)
        .pin("2", "W", 20.0, 0.0, Left, PAS);
    let s = if us { zigzag(s) } else { r_body(s) };
    let s = if trimmer {
        s.line(&[(10.0, 0.0), (6.0, 0.0)]).line(&[(6.0, -4.0), (6.0, 4.0)])
    } else {
        s.arrow(10.0, 0.0, 4.5, 0.0, 4.0)
    };
    s.done()
}

fn zigzag(s: Sym) -> Sym {
    let step = 20.0 / 6.0;
    let mut pts = vec![(0.0, -10.0)];
    for i in 0..6 {
        let x = if i % 2 == 0 { 4.0 } else { -4.0 };
        pts.push((x, -10.0 + step * (i as f64 + 0.5)));
    }
    pts.push((0.0, 10.0));
    s.line(&pts)
}

/// `n` isolated resistors in one package; pin i on the left pairs with pin 2n+1-i on the right.
fn r_pack(n: usize) -> Symbol {
    let name = format!("R_Pack{n:02}");
    let top = -((n / 2) as f64) * PITCH;
    let mut s = Sym::new(
        &name,
        "RN",
        CAT,
        &format!("Resistor array, {n} isolated resistors"),
        "resistor array pack network isolated rn",
    )
    .value("10k")
    .hide_names()
    .rect(-10.0, top - 6.0, 20.0, (n as f64 - 1.0) * PITCH + 12.0, Fill::Body);
    for i in 0..n {
        let y = top + i as f64 * PITCH;
        s = s
            .pin(&(i + 1).to_string(), &format!("R{}.1", i + 1), -20.0, y, Right, PAS)
            .pin(&(2 * n - i).to_string(), &format!("R{}.2", i + 1), 20.0, y, Left, PAS)
            .line(&[(-10.0, y), (-6.0, y)])
            .line(&[(6.0, y), (10.0, y)])
            .rect(-6.0, y - 2.0, 12.0, 4.0, Fill::None);
    }
    s.done()
}

/// `n` resistors bussed to a common pin 1 (SIP network).
fn r_network(n: usize) -> Symbol {
    let name = format!("R_Network{n:02}");
    let rows = n + 1;
    let top = -((rows / 2) as f64) * PITCH;
    let mut s = Sym::new(
        &name,
        "RN",
        CAT,
        &format!("Resistor network, {n} resistors bussed to common pin 1 (SIP-{rows})"),
        "resistor network bussed common sip pull-up pullup rn",
    )
    .value("10k")
    .hide_names()
    .rect(-10.0, top - 6.0, 24.0, n as f64 * PITCH + 12.0, Fill::Body)
    .pin("1", "COM", -20.0, top, Right, PAS)
    .line(&[(-10.0, top), (8.0, top), (8.0, top + n as f64 * PITCH)]);
    for i in 1..=n {
        let y = top + i as f64 * PITCH;
        s = s
            .pin(&(i + 1).to_string(), &format!("R{i}"), -20.0, y, Right, PAS)
            .line(&[(-10.0, y), (-6.0, y)])
            .line(&[(6.0, y), (8.0, y)])
            .rect(-6.0, y - 2.0, 12.0, 4.0, Fill::None);
        if i < n {
            s = s.dot(8.0, y);
        }
    }
    s.done()
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = Vec::new();

    // ---- resistors ---------------------------------------------------------------------------
    v.push(r_body(two_pin("R", "R", "Resistor", "resistor res ohm r", "10k")).done());
    v.push(
        zigzag(two_pin("R_US", "R", "Resistor, US (zigzag) symbol", "resistor res ohm r us zigzag ansi", "10k"))
            .done(),
    );
    v.push(pot(
        "R_Potentiometer",
        "Potentiometer (1 and 3 ends, 2 wiper)",
        "potentiometer pot variable resistor rv wiper",
        false,
        false,
    ));
    v.push(pot(
        "R_Potentiometer_US",
        "Potentiometer, US symbol (1 and 3 ends, 2 wiper)",
        "potentiometer pot variable resistor rv wiper us zigzag",
        false,
        true,
    ));
    v.push(pot(
        "R_Trimmer",
        "Trimmer potentiometer (1 and 3 ends, 2 wiper)",
        "trimmer trimpot preset potentiometer variable resistor rv",
        true,
        false,
    ));
    v.push(
        r_body(two_pin("R_Variable", "R", "Variable resistor (rheostat)", "variable resistor rheostat adjustable", "10k"))
            .arrow(-9.0, 8.0, 9.0, -8.0, 3.5)
            .done(),
    );
    v.push(
        r_body(two_pin(
            "Thermistor_NTC",
            "TH",
            "Thermistor, negative temperature coefficient",
            "thermistor ntc temperature sensor resistor",
            "10k",
        ))
        .line(&[(-11.0, 8.0), (-7.0, 8.0), (7.0, -8.0)])
        .text(-9.0, -4.0, "-t\u{b0}", 5.0, "end")
        .done(),
    );
    v.push(
        r_body(two_pin(
            "Thermistor_PTC",
            "TH",
            "Thermistor, positive temperature coefficient",
            "thermistor ptc temperature sensor resistor",
            "1k",
        ))
        .line(&[(-11.0, 8.0), (-7.0, 8.0), (7.0, -8.0)])
        .text(-9.0, -4.0, "+t\u{b0}", 5.0, "end")
        .done(),
    );
    v.push(
        r_body(two_pin(
            "Varistor",
            "RV",
            "Varistor (voltage dependent resistor, MOV)",
            "varistor mov vdr surge protection",
            "275V",
        ))
        .line(&[(-11.0, 8.0), (-7.0, 8.0), (7.0, -8.0), (11.0, -8.0)])
        .text(-9.0, -4.0, "U", 5.0, "end")
        .done(),
    );
    v.push(
        r_body(two_pin(
            "LDR",
            "R",
            "Light dependent resistor (photoresistor)",
            "ldr photoresistor light dependent resistor photocell cds",
            "LDR",
        ))
        .light(-17.0, -11.0, 35.0)
        .done(),
    );
    v.push(
        Sym::new(
            "R_Shunt",
            "R",
            CAT,
            "Current-sense resistor with Kelvin connections (1 and 4 force, 2 and 3 sense)",
            "shunt current sense resistor kelvin four terminal 4-wire",
        )
        .value("10m")
        .hide_names()
        .pin("1", "", 0.0, -20.0, Down, PAS)
        .pin("4", "", 0.0, 20.0, Up, PAS)
        .pin("2", "", 20.0, -10.0, Left, PAS)
        .pin("3", "", 20.0, 10.0, Left, PAS)
        .rect(-4.0, -6.0, 8.0, 12.0, Fill::None)
        .line(&[(0.0, -10.0), (0.0, -6.0)])
        .line(&[(0.0, 6.0), (0.0, 10.0)])
        .line(&[(10.0, -10.0), (0.0, -10.0)])
        .line(&[(10.0, 10.0), (0.0, 10.0)])
        .dot(0.0, -10.0)
        .dot(0.0, 10.0)
        .done(),
    );
    v.push(r_pack(2));
    v.push(r_pack(4));
    v.push(r_pack(8));
    v.push(r_network(4));
    v.push(r_network(8));

    // ---- capacitors --------------------------------------------------------------------------
    v.push(c_plates(two_pin("C", "C", "Capacitor", "capacitor cap c ceramic film mlcc", "100nF")).done());
    v.push(
        two_pin_named(
            "C_Polarized",
            "C",
            "Polarized capacitor (pin 1 positive)",
            "capacitor cap electrolytic polarized polarised tantalum elko",
            "10uF",
            "+",
            "-",
        )
        .line(&[(0.0, -10.0), (0.0, -4.5)])
        .line(&[(0.0, 4.5), (0.0, 10.0)])
        .rect(-8.0, -4.5, 16.0, 3.0, Fill::None)
        .rect(-8.0, 1.5, 16.0, 3.0, Fill::Solid)
        .plus(-7.0, -8.5, 2.0)
        .done(),
    );
    v.push(
        c_plates(two_pin(
            "C_Variable",
            "C",
            "Variable capacitor (trimmer)",
            "capacitor variable trimmer tuning cap",
            "30pF",
        ))
        .arrow(-9.0, 8.0, 9.0, -8.0, 3.5)
        .done(),
    );

    // ---- inductors ---------------------------------------------------------------------------
    v.push(l_coil(two_pin("L", "L", "Inductor", "inductor coil choke l", "10uH")).done());
    v.push(
        l_coil(two_pin("L_Core", "L", "Inductor with magnetic core", "inductor coil choke core ferrite iron", "100uH"))
            .line(&[(5.0, -10.0), (5.0, 10.0)])
            .line(&[(7.0, -10.0), (7.0, 10.0)])
            .done(),
    );
    v.push({
        let corners: Vec<(f64, f64)> =
            [(-3.5, -8.0), (3.5, -8.0), (3.5, 8.0), (-3.5, 8.0)].iter().map(|&(x, y)| rot(x, y, 25.0)).collect();
        two_pin("FerriteBead", "FB", "Ferrite bead", "ferrite bead emi filter fb choke", "600R@100MHz")
            .line(&[(0.0, -10.0), (0.0, 10.0)])
            .poly(&corners, Fill::Body)
            .done()
    });
    v.push(
        Sym::new(
            "Transformer_1P_1S",
            "T",
            CAT,
            "Transformer, one primary (1-2) and one secondary (4-3) winding",
            "transformer trafo isolation winding mains",
        )
        .value("Transformer")
        .hide_names()
        .pin("1", "P1", -20.0, -20.0, Right, PAS)
        .pin("2", "P2", -20.0, 20.0, Right, PAS)
        .pin("4", "S1", 20.0, -20.0, Left, PAS)
        .pin("3", "S2", 20.0, 20.0, Left, PAS)
        .arc(-10.0, -15.0, 5.0, -90.0, 90.0)
        .arc(-10.0, -5.0, 5.0, -90.0, 90.0)
        .arc(-10.0, 5.0, 5.0, -90.0, 90.0)
        .arc(-10.0, 15.0, 5.0, -90.0, 90.0)
        .arc(10.0, -15.0, 5.0, 90.0, 270.0)
        .arc(10.0, -5.0, 5.0, 90.0, 270.0)
        .arc(10.0, 5.0, 5.0, 90.0, 270.0)
        .arc(10.0, 15.0, 5.0, 90.0, 270.0)
        .line(&[(-1.5, -20.0), (-1.5, 20.0)])
        .line(&[(1.5, -20.0), (1.5, 20.0)])
        .done(),
    );

    // ---- frequency ---------------------------------------------------------------------------
    v.push(crystal_element(two_pin("Crystal", "Y", "Quartz crystal, two pins", "crystal xtal quartz oscillator resonator", "16MHz")).done());
    v.push(
        crystal_element(
            Sym::new(
                "Crystal_GND24",
                "Y",
                CAT,
                "Quartz crystal, four-pad SMD package (1 and 3 crystal, 2 and 4 case ground)",
                "crystal xtal quartz oscillator smd 3225 5032 4-pin ground",
            )
            .value("16MHz")
            .hide_names()
            .pin("1", "1", 0.0, -20.0, Down, PAS)
            .pin("3", "3", 0.0, 20.0, Up, PAS)
            .pin("2", "GND", -20.0, 0.0, Right, PAS)
            .pin("4", "GND", 20.0, 0.0, Left, PAS),
        )
        .line(&[(-10.0, -8.0), (-10.0, 8.0)])
        .line(&[(10.0, -8.0), (10.0, 8.0)])
        .done(),
    );
    v.push(
        crystal_element(
            Sym::new(
                "Resonator",
                "Y",
                CAT,
                "Ceramic resonator with built-in capacitors (1 and 3 resonator, 2 ground)",
                "resonator ceramic oscillator 3-pin",
            )
            .value("16MHz")
            .hide_names()
            .pin("1", "1", 0.0, -20.0, Down, PAS)
            .pin("3", "3", 0.0, 20.0, Up, PAS)
            .pin_l("2", "GND", -30.0, 0.0, Right, 14.0, PAS),
        )
        // The two load capacitors, from each resonator terminal to the ground pin.
        .line(&[(0.0, -10.0), (-16.0, -10.0), (-16.0, -6.0)])
        .line(&[(-20.5, -6.0), (-11.5, -6.0)])
        .line(&[(-20.5, -3.5), (-11.5, -3.5)])
        .line(&[(-16.0, -3.5), (-16.0, 3.5)])
        .line(&[(-20.5, 3.5), (-11.5, 3.5)])
        .line(&[(-20.5, 6.0), (-11.5, 6.0)])
        .line(&[(-16.0, 6.0), (-16.0, 10.0), (0.0, 10.0)])
        .dot(0.0, -10.0)
        .dot(0.0, 10.0)
        .dot(-16.0, 0.0)
        .done(),
    );

    // ---- protection --------------------------------------------------------------------------
    v.push(
        two_pin("Fuse", "F", "Fuse", "fuse protection overcurrent", "1A")
            .rect(-3.5, -10.0, 7.0, 20.0, Fill::None)
            .line(&[(0.0, -10.0), (0.0, 10.0)])
            .done(),
    );
    v.push(
        r_body(two_pin(
            "Polyfuse",
            "F",
            "Resettable fuse (PTC, polyfuse)",
            "polyfuse resettable fuse ptc pptc protection",
            "500mA",
        ))
        .line(&[(-11.0, 8.0), (-7.0, 8.0), (7.0, -8.0)])
        .done(),
    );
    v
}

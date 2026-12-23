//! Diodes and transistors.
//!
//! Diodes are horizontal with the anode on the left; following the KiCad convention pin 1 is the
//! cathode (K) and pin 2 the anode (A). Transistors have base/gate on the left, collector/drain
//! at the top and emitter/source at the bottom. Because pin numbering depends on the package,
//! generic transistors carry the pin order in their name (`Q_NPN_BEC` = pin 1 base, 2 emitter,
//! 3 collector).

use crate::builder::*;
use electura_core::{Fill, PinType, Symbol};

const DIODES: &str = "Diodes";
const TRANSISTORS: &str = "Transistors";

const SOT23: &str = "Package_TO_SOT_SMD:SOT-23";
const TO92: &str = "Package_TO_SOT_THT:TO-92_Inline";
const TO220: &str = "Package_TO_SOT_THT:TO-220-3_Vertical";
const TO126: &str = "Package_TO_SOT_THT:TO-126-3_Vertical";

// ---------------------------------------------------------------------------------------------
// Diodes
// ---------------------------------------------------------------------------------------------

/// Horizontal two-pin diode: pin 1 cathode on the right, pin 2 anode on the left.
fn diode(name: &str, description: &str, keywords: &str, value: &str, kind: DiodeKind) -> Sym {
    Sym::new(name, "D", DIODES, description, keywords)
        .value(value)
        .hide_pins()
        .pin("1", "K", 20.0, 0.0, Left, PAS)
        .pin("2", "A", -20.0, 0.0, Right, PAS)
        .line(&[(-10.0, 0.0), (-5.0, 0.0)])
        .line(&[(5.0, 0.0), (10.0, 0.0)])
        .diode(0.0, 0.0, 0.0, kind)
}

/// Diode drawn between two points (conducting from `a` to `k`) including its leads.
fn diode_between(s: Sym, a: (f64, f64), k: (f64, f64), kind: DiodeKind) -> Sym {
    let (dx, dy) = (k.0 - a.0, k.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    let (ux, uy) = (dx / len, dy / len);
    let (mx, my) = ((a.0 + k.0) / 2.0, (a.1 + k.1) / 2.0);
    s.line(&[a, (mx - 5.0 * ux, my - 5.0 * uy)])
        .line(&[(mx + 5.0 * ux, my + 5.0 * uy), k])
        .diode(mx, my, dy.atan2(dx).to_degrees(), kind)
}

#[derive(Clone, Copy)]
enum Dual {
    /// 1 anode, 2 cathode, 3 centre tap (cathode of the first, anode of the second diode).
    Series,
    /// 1 and 2 anodes, 3 common cathode.
    CommonCathode,
    /// 1 and 2 cathodes, 3 common anode.
    CommonAnode,
}

/// Dual diode in a three-pin package (SOT-23 numbering: 1 left, 2 right, 3 common on top).
fn dual_diode(name: &str, description: &str, keywords: &str, topo: Dual, kind: DiodeKind) -> Symbol {
    let (n1, n2, n3, d1, d2) = match topo {
        Dual::Series => ("A", "K", "COM", 0.0, 0.0),
        Dual::CommonCathode => ("A1", "A2", "K", 0.0, 180.0),
        Dual::CommonAnode => ("K1", "K2", "A", 180.0, 0.0),
    };
    Sym::new(name, "D", DIODES, description, keywords)
        .value(name)
        .fp(SOT23)
        .hide_names()
        .pin("1", n1, -30.0, 0.0, Right, PAS)
        .pin("2", n2, 30.0, 0.0, Left, PAS)
        .pin("3", n3, 0.0, -20.0, Down, PAS)
        .line(&[(-20.0, 0.0), (-15.0, 0.0)])
        .line(&[(-5.0, 0.0), (5.0, 0.0)])
        .line(&[(15.0, 0.0), (20.0, 0.0)])
        .line(&[(0.0, 0.0), (0.0, -10.0)])
        .dot(0.0, 0.0)
        .diode(-10.0, 0.0, d1, kind)
        .diode(10.0, 0.0, d2, kind)
        .done()
}

/// Four-pin RGB LED. `common_anode` selects the polarity; `numbers` are the pad numbers of
/// (red, green, blue, common).
fn rgb_led(name: &str, description: &str, common_anode: bool, numbers: [&str; 4]) -> Symbol {
    let mut s = Sym::new(
        name,
        "D",
        DIODES,
        description,
        if common_anode {
            "led rgb common anode tricolor light emitting diode"
        } else {
            "led rgb common cathode tricolor light emitting diode"
        },
    )
    .value("RGB")
    .hide_names();
    // The LEDs always conduct left to right; the common pin is on the anode or cathode side.
    let (single_x, single_dir, common_x, common_dir, bus_x) =
        if common_anode { (30.0, Left, -30.0, Right, -20.0) } else { (-30.0, Right, 30.0, Left, 20.0) };
    let suffix = if common_anode { "K" } else { "A" };
    for (i, colour) in ["R", "G", "B"].iter().enumerate() {
        let y = (i as f64 - 1.0) * 20.0;
        s = s
            .pin(numbers[i], &format!("{colour}{suffix}"), single_x, y, single_dir, PAS)
            .line(&[(-20.0, y), (-5.0, y)])
            .line(&[(5.0, y), (20.0, y)])
            .diode(0.0, y, 0.0, DiodeKind::Plain)
            .text(-bus_x * 0.65, y - 3.0, colour, 5.0, "middle");
    }
    s.pin(numbers[3], if common_anode { "A" } else { "K" }, common_x, 0.0, common_dir, PAS)
        .line(&[(bus_x, -20.0), (bus_x, 20.0)])
        .dot(bus_x, 0.0)
        .light(1.0, -29.0, -60.0)
        .done()
}

/// Bridge rectifier; `numbers` are the pad numbers of (+, -, AC1, AC2).
fn bridge(name: &str, description: &str, numbers: [&str; 4]) -> Symbol {
    let (l, t, r, b) = ((-20.0, 0.0), (0.0, -20.0), (20.0, 0.0), (0.0, 20.0));
    let s = Sym::new(name, "D", DIODES, description, "bridge rectifier diode full wave ac dc graetz")
        .value(name)
        .pin(numbers[0], "+", 30.0, 0.0, Left, PAS)
        .pin(numbers[1], "-", -30.0, 0.0, Right, PAS)
        .pin(numbers[2], "~", 0.0, -30.0, Down, PAS)
        .pin(numbers[3], "~", 0.0, 30.0, Up, PAS);
    let s = diode_between(s, l, t, DiodeKind::Plain);
    let s = diode_between(s, l, b, DiodeKind::Plain);
    let s = diode_between(s, t, r, DiodeKind::Plain);
    let s = diode_between(s, b, r, DiodeKind::Plain);
    s.hide_names().plus(25.0, -7.5, 2.0).minus(-25.0, -7.5, 2.0).done()
}

fn diodes() -> Vec<Symbol> {
    let mut v = Vec::new();
    v.push(diode("D", "Diode", "diode rectifier d", "D", DiodeKind::Plain).done());
    v.push(diode("D_Schottky", "Schottky diode", "diode schottky rectifier low drop", "D_Schottky", DiodeKind::Schottky).done());
    v.push(diode("D_Zener", "Zener diode", "diode zener voltage reference regulator clamp", "5V1", DiodeKind::Zener).done());
    v.push(
        diode(
            "D_TVS_Unidirectional",
            "TVS diode, unidirectional",
            "diode tvs transient suppressor esd surge protection unidirectional",
            "D_TVS",
            DiodeKind::Zener,
        )
        .done(),
    );
    v.push(
        Sym::new(
            "D_TVS_Bidirectional",
            "D",
            DIODES,
            "TVS diode, bidirectional",
            "diode tvs transient suppressor esd surge protection bidirectional",
        )
        .value("D_TVS")
        .hide_pins()
        .pin("1", "A1", -20.0, 0.0, Right, PAS)
        .pin("2", "A2", 20.0, 0.0, Left, PAS)
        .poly(&[(-10.0, -6.0), (-10.0, 6.0), (0.0, 0.0)], Fill::None)
        .poly(&[(10.0, -6.0), (10.0, 6.0), (0.0, 0.0)], Fill::None)
        .line(&[(2.5, -8.5), (0.0, -7.0), (0.0, 7.0), (-2.5, 8.5)])
        .done(),
    );
    v.push(
        diode("LED", "Light emitting diode", "led light emitting diode indicator lamp", "LED", DiodeKind::Plain)
            .light(1.0, -8.0, -60.0)
            .done(),
    );
    v.push(
        diode("D_Photo", "Photodiode", "photodiode photo diode light sensor detector", "D_Photo", DiodeKind::Plain)
            .light(-4.5, -15.0, 120.0)
            .done(),
    );
    v.push(rgb_led("LED_RGBA", "RGB LED, common anode (1 red, 2 green, 3 blue, 4 anode)", true, ["1", "2", "3", "4"]));
    v.push(rgb_led("LED_RGBK", "RGB LED, common cathode (1 red, 2 green, 3 blue, 4 cathode)", false, ["1", "2", "3", "4"]));
    v.push(rgb_led(
        "LED_RAGB",
        "RGB LED, common anode, through-hole pin order (1 red, 2 anode, 3 green, 4 blue)",
        true,
        ["1", "3", "4", "2"],
    ));
    v.push(rgb_led(
        "LED_RKGB",
        "RGB LED, common cathode, through-hole pin order (1 red, 2 cathode, 3 green, 4 blue)",
        false,
        ["1", "3", "4", "2"],
    ));
    v.push(bridge("D_Bridge_+-AA", "Bridge rectifier (1 +, 2 -, 3 and 4 AC)", ["1", "2", "3", "4"]));
    v.push(bridge("D_Bridge_+AA-", "Bridge rectifier, in-line package (1 +, 2 and 3 AC, 4 -)", ["1", "4", "2", "3"]));
    v.push(bridge("MB6S", "Bridge rectifier 600 V 0.5 A, MBS package (1 and 2 AC, 3 +, 4 -)", ["3", "4", "1", "2"]));

    // Specific two-pin diodes: (name, description, keywords, kind, footprint).
    let do35 = "Diode_THT:D_DO-35_SOD27_P7.62mm_Horizontal";
    let do41 = "Diode_THT:D_DO-41_SOD81_P10.16mm_Horizontal";
    let sma = "Diode_SMD:D_SMA";
    let sod123 = "Diode_SMD:D_SOD-123";
    let parts: &[(&str, &str, &str, DiodeKind, &str)] = &[
        ("1N4148", "Small-signal switching diode 100 V 300 mA, DO-35", "diode signal switching 1n4148 1n914", DiodeKind::Plain, do35),
        ("1N4148W", "Small-signal switching diode 100 V 150 mA, SOD-123", "diode signal switching 1n4148w smd", DiodeKind::Plain, sod123),
        ("1N4001", "Rectifier diode 50 V 1 A, DO-41", "diode rectifier 1n4001", DiodeKind::Plain, do41),
        ("1N4004", "Rectifier diode 400 V 1 A, DO-41", "diode rectifier 1n4004", DiodeKind::Plain, do41),
        ("1N4007", "Rectifier diode 1000 V 1 A, DO-41", "diode rectifier 1n4007 mains", DiodeKind::Plain, do41),
        ("1N5817", "Schottky diode 20 V 1 A, DO-41", "diode schottky 1n5817", DiodeKind::Schottky, do41),
        ("1N5819", "Schottky diode 40 V 1 A, DO-41", "diode schottky 1n5819", DiodeKind::Schottky, do41),
        ("SS14", "Schottky diode 40 V 1 A, SMA", "diode schottky ss14 smd", DiodeKind::Schottky, sma),
        ("SS34", "Schottky diode 40 V 3 A", "diode schottky ss34 smd", DiodeKind::Schottky, ""),
    ];
    for &(name, description, keywords, kind, fp) in parts {
        let s = diode(name, description, keywords, name, kind);
        v.push(if fp.is_empty() { s.done() } else { s.fp(fp).done() });
    }
    v.push(
        Sym::new(
            "BZX84Cxx",
            "D",
            DIODES,
            "Zener diode 300 mW, SOT-23 (1 anode, 2 not connected, 3 cathode)",
            "diode zener bzx84 sot-23 voltage reference clamp",
        )
        .value("BZX84C5V1")
        .fp(SOT23)
        .hide_names()
        .pin("1", "A", -20.0, 0.0, Right, PAS)
        .pin("3", "K", 20.0, 0.0, Left, PAS)
        .pin("2", "NC", 0.0, 20.0, Up, NC)
        .hidden()
        .line(&[(-10.0, 0.0), (-5.0, 0.0)])
        .line(&[(5.0, 0.0), (10.0, 0.0)])
        .diode(0.0, 0.0, 0.0, DiodeKind::Zener)
        .done(),
    );

    v.push(dual_diode(
        "BAT54S",
        "Dual Schottky diode 30 V 200 mA in series, SOT-23 (1 anode, 2 cathode, 3 centre)",
        "diode schottky dual series bat54s sot-23",
        Dual::Series,
        DiodeKind::Schottky,
    ));
    v.push(dual_diode(
        "BAT54C",
        "Dual Schottky diode 30 V 200 mA, common cathode, SOT-23 (1 and 2 anodes, 3 cathode)",
        "diode schottky dual common cathode bat54c sot-23 or-ing",
        Dual::CommonCathode,
        DiodeKind::Schottky,
    ));
    v.push(dual_diode(
        "BAT54A",
        "Dual Schottky diode 30 V 200 mA, common anode, SOT-23 (1 and 2 cathodes, 3 anode)",
        "diode schottky dual common anode bat54a sot-23",
        Dual::CommonAnode,
        DiodeKind::Schottky,
    ));
    v.push(dual_diode(
        "BAV99",
        "Dual switching diode 70 V 215 mA in series, SOT-23 (1 anode, 2 cathode, 3 centre)",
        "diode dual series bav99 sot-23 clamp protection",
        Dual::Series,
        DiodeKind::Plain,
    ));
    v
}

// ---------------------------------------------------------------------------------------------
// Transistors
// ---------------------------------------------------------------------------------------------

/// Pin position of a transistor terminal: gate/base left, drain/collector top, source/emitter
/// bottom.
fn terminal(s: Sym, number: &str, name: &str, role: char) -> Sym {
    match role {
        'B' | 'G' => s.pin(number, name, -20.0, 0.0, Right, IN),
        'C' | 'D' => s.pin(number, name, 10.0, -20.0, Down, PAS),
        'E' | 'S' => s.pin(number, name, 10.0, 20.0, Up, PAS),
        other => panic!("bad transistor terminal `{other}`"),
    }
}

/// Add the three pins in package order, e.g. `"BEC"` = pin 1 base, 2 emitter, 3 collector.
fn terminals(mut s: Sym, order: &str) -> Sym {
    assert_eq!(order.len(), 3, "transistor pin order `{order}`");
    for (i, role) in order.chars().enumerate() {
        s = terminal(s, &(i + 1).to_string(), &role.to_string(), role);
    }
    s
}

fn bjt_body(s: Sym, npn: bool, darlington: bool) -> Sym {
    let s = s.circle(3.5, 0.0, 12.0, Fill::Body).line(&[(0.0, -7.0), (0.0, 7.0)]);
    let s = if darlington {
        s.line(&[(-2.5, -7.0), (-2.5, 7.0)]).line(&[(-10.0, 0.0), (-2.5, 0.0)])
    } else {
        s.line(&[(-10.0, 0.0), (0.0, 0.0)])
    };
    let s = s.line(&[(0.0, -3.0), (10.0, -10.0)]).line(&[(0.0, 3.0), (10.0, 10.0)]);
    let deg = 7f64.atan2(10.0).to_degrees();
    if npn {
        s.head(8.5, 8.95, deg, 4.5)
    } else {
        s.head(1.5, 4.05, deg + 180.0, 4.5)
    }
}

fn bjt(name: &str, npn: bool, darlington: bool, order: &str, description: &str, keywords: &str) -> Sym {
    let s = Sym::new(name, "Q", TRANSISTORS, description, keywords).value(name).hide_names();
    bjt_body(terminals(s, order), npn, darlington)
}

fn mosfet_body(s: Sym, n_channel: bool) -> Sym {
    let s = s
        .circle(4.0, 0.0, 12.0, Fill::Body)
        .line(&[(-10.0, 0.0), (-2.0, 0.0)])
        .line(&[(-2.0, -6.0), (-2.0, 6.0)])
        .line(&[(1.0, -8.5), (1.0, -3.5)])
        .line(&[(1.0, -2.5), (1.0, 2.5)])
        .line(&[(1.0, 3.5), (1.0, 8.5)])
        .line(&[(1.0, -6.0), (10.0, -6.0), (10.0, -10.0)])
        .line(&[(1.0, 6.0), (10.0, 6.0), (10.0, 10.0)])
        .line(&[(1.0, 0.0), (10.0, 0.0), (10.0, 6.0)])
        .dot(10.0, 6.0);
    if n_channel {
        s.head(1.3, 0.0, 180.0, 4.5)
    } else {
        s.head(7.0, 0.0, 0.0, 4.5)
    }
}

fn mosfet(name: &str, n_channel: bool, order: &str, description: &str, keywords: &str) -> Sym {
    let s = Sym::new(name, "Q", TRANSISTORS, description, keywords).value(name).hide_names();
    mosfet_body(terminals(s, order), n_channel)
}

fn jfet(name: &str, n_channel: bool, order: &str, description: &str, keywords: &str) -> Sym {
    let s = terminals(Sym::new(name, "Q", TRANSISTORS, description, keywords).value(name).hide_names(), order)
        .circle(3.5, 0.0, 12.0, Fill::Body)
        .line(&[(0.0, -7.0), (0.0, 7.0)])
        .line(&[(-10.0, 0.0), (0.0, 0.0)])
        .line(&[(0.0, -5.0), (10.0, -5.0), (10.0, -10.0)])
        .line(&[(0.0, 5.0), (10.0, 5.0), (10.0, 10.0)]);
    if n_channel {
        s.head(-0.3, 0.0, 0.0, 4.5)
    } else {
        s.head(-6.5, 0.0, 180.0, 4.5)
    }
}

fn igbt(name: &str, order: &str, description: &str, keywords: &str) -> Sym {
    let deg = 7f64.atan2(9.5).to_degrees();
    terminals(Sym::new(name, "Q", TRANSISTORS, description, keywords).value(name).hide_names(), order)
        .circle(4.0, 0.0, 12.0, Fill::Body)
        .line(&[(-10.0, 0.0), (-2.5, 0.0)])
        .line(&[(-2.5, -6.0), (-2.5, 6.0)])
        .line(&[(0.5, -7.0), (0.5, 7.0)])
        .line(&[(0.5, -3.0), (10.0, -10.0)])
        .line(&[(0.5, 3.0), (10.0, 10.0)])
        .head(8.6, 8.97, deg, 4.5)
}

/// Dual MOSFET as a two-unit symbol; `pins` are (gate, source, drain) numbers per unit.
fn dual_mosfet(name: &str, n_channel: bool, pins: [[&str; 3]; 2], description: &str, keywords: &str) -> Sym {
    let mut s = Sym::new(name, "Q", TRANSISTORS, description, keywords).value(name).hide_names().units(2);
    for (i, [g, src, d]) in pins.iter().enumerate() {
        let n = i + 1;
        s = s.unit(n as u32);
        s = terminal(s, g, &format!("G{n}"), 'G');
        s = terminal(s, src, &format!("S{n}"), 'S');
        s = terminal(s, d, &format!("D{n}"), 'D');
        s = mosfet_body(s, n_channel);
    }
    s
}

fn order_words(order: &str) -> String {
    let word = |c: char| match c {
        'B' => "base",
        'C' => "collector",
        'E' => "emitter",
        'G' => "gate",
        'S' => "source",
        'D' => "drain",
        _ => "?",
    };
    order.chars().enumerate().map(|(i, c)| format!("{} {}", i + 1, word(c))).collect::<Vec<_>>().join(", ")
}

fn transistors() -> Vec<Symbol> {
    let mut v = Vec::new();

    // ---- generic symbols with explicit pin order ---------------------------------------------
    for order in ["BEC", "BCE", "EBC", "ECB", "CBE"] {
        v.push(
            bjt(
                &format!("Q_NPN_{order}"),
                true,
                false,
                order,
                &format!("NPN bipolar transistor ({})", order_words(order)),
                "transistor npn bjt bipolar generic",
            )
            .value("NPN")
            .done(),
        );
    }
    for order in ["BEC", "BCE", "EBC", "ECB", "CBE"] {
        v.push(
            bjt(
                &format!("Q_PNP_{order}"),
                false,
                false,
                order,
                &format!("PNP bipolar transistor ({})", order_words(order)),
                "transistor pnp bjt bipolar generic",
            )
            .value("PNP")
            .done(),
        );
    }
    v.push(
        bjt(
            "Q_NPN_Darlington_BCE",
            true,
            true,
            "BCE",
            "NPN Darlington transistor (1 base, 2 collector, 3 emitter)",
            "transistor npn darlington bjt generic",
        )
        .value("NPN Darlington")
        .done(),
    );
    v.push(
        bjt(
            "Q_PNP_Darlington_BCE",
            false,
            true,
            "BCE",
            "PNP Darlington transistor (1 base, 2 collector, 3 emitter)",
            "transistor pnp darlington bjt generic",
        )
        .value("PNP Darlington")
        .done(),
    );
    for order in ["GSD", "GDS", "SGD", "DGS"] {
        v.push(
            mosfet(
                &format!("Q_NMOS_{order}"),
                true,
                order,
                &format!("N-channel MOSFET ({})", order_words(order)),
                "transistor mosfet nmos n-channel fet generic",
            )
            .value("NMOS")
            .done(),
        );
    }
    for order in ["GSD", "GDS", "SGD", "DGS"] {
        v.push(
            mosfet(
                &format!("Q_PMOS_{order}"),
                false,
                order,
                &format!("P-channel MOSFET ({})", order_words(order)),
                "transistor mosfet pmos p-channel fet generic",
            )
            .value("PMOS")
            .done(),
        );
    }
    for order in ["DGS", "DSG", "GDS", "SGD"] {
        v.push(
            jfet(
                &format!("Q_NJFET_{order}"),
                true,
                order,
                &format!("N-channel JFET ({})", order_words(order)),
                "transistor jfet n-channel fet generic",
            )
            .value("NJFET")
            .done(),
        );
    }
    for order in ["DGS", "DSG", "GDS", "SGD"] {
        v.push(
            jfet(
                &format!("Q_PJFET_{order}"),
                false,
                order,
                &format!("P-channel JFET ({})", order_words(order)),
                "transistor jfet p-channel fet generic",
            )
            .value("PJFET")
            .done(),
        );
    }
    for order in ["GCE", "GEC"] {
        v.push(
            igbt(
                &format!("Q_NIGBT_{order}"),
                order,
                &format!("N-channel IGBT ({})", order_words(order)),
                "transistor igbt insulated gate bipolar generic",
            )
            .value("IGBT")
            .done(),
        );
    }
    v.push(
        dual_mosfet(
            "Q_Dual_NMOS_S1G1D2S2G2D1",
            true,
            [["2", "1", "6"], ["5", "4", "3"]],
            "Dual N-channel MOSFET, SOT-363 order (1 S1, 2 G1, 3 D2, 4 S2, 5 G2, 6 D1)",
            "transistor mosfet dual nmos n-channel sot-363 sc-70-6 generic",
        )
        .value("Dual NMOS")
        .done(),
    );
    v.push(
        dual_mosfet(
            "Q_Dual_PMOS_S1G1D2S2G2D1",
            false,
            [["2", "1", "6"], ["5", "4", "3"]],
            "Dual P-channel MOSFET, SOT-363 order (1 S1, 2 G1, 3 D2, 4 S2, 5 G2, 6 D1)",
            "transistor mosfet dual pmos p-channel sot-363 sc-70-6 generic",
        )
        .value("Dual PMOS")
        .done(),
    );

    // ---- bipolar parts: (name, npn, darlington, order, footprint, description) ------------------
    let bjts: &[(&str, bool, bool, &str, &str, &str)] = &[
        ("2N3904", true, false, "EBC", TO92, "NPN transistor 40 V 200 mA, TO-92"),
        ("2N3906", false, false, "EBC", TO92, "PNP transistor 40 V 200 mA, TO-92"),
        ("PN2222A", true, false, "EBC", TO92, "NPN transistor 40 V 600 mA, TO-92"),
        ("BC547", true, false, "CBE", TO92, "NPN transistor 45 V 100 mA, TO-92"),
        ("BC557", false, false, "CBE", TO92, "PNP transistor 45 V 100 mA, TO-92"),
        ("BC337", true, false, "CBE", TO92, "NPN transistor 45 V 800 mA, TO-92"),
        ("BC327", false, false, "CBE", TO92, "PNP transistor 45 V 800 mA, TO-92"),
        ("S8050", true, false, "EBC", TO92, "NPN transistor, TO-92"),
        ("S8550", false, false, "EBC", TO92, "PNP transistor, TO-92"),
        ("BC817", true, false, "BEC", SOT23, "NPN transistor 45 V 500 mA, SOT-23"),
        ("BC807", false, false, "BEC", SOT23, "PNP transistor 45 V 500 mA, SOT-23"),
        ("BC847", true, false, "BEC", SOT23, "NPN transistor 45 V 100 mA, SOT-23"),
        ("BC857", false, false, "BEC", SOT23, "PNP transistor 45 V 100 mA, SOT-23"),
        ("MMBT3904", true, false, "BEC", SOT23, "NPN transistor 40 V 200 mA, SOT-23"),
        ("MMBT3906", false, false, "BEC", SOT23, "PNP transistor 40 V 200 mA, SOT-23"),
        ("MMBT2222A", true, false, "BEC", SOT23, "NPN transistor 40 V 600 mA, SOT-23"),
        ("SS8050", true, false, "BEC", SOT23, "NPN transistor, SOT-23"),
        ("SS8550", false, false, "BEC", SOT23, "PNP transistor, SOT-23"),
        ("BD139", true, false, "ECB", TO126, "NPN power transistor 80 V 1.5 A, TO-126"),
        ("BD140", false, false, "ECB", TO126, "PNP power transistor 80 V 1.5 A, TO-126"),
        ("TIP41C", true, false, "BCE", TO220, "NPN power transistor 100 V 6 A, TO-220"),
        ("TIP42C", false, false, "BCE", TO220, "PNP power transistor 100 V 6 A, TO-220"),
        ("TIP120", true, true, "BCE", TO220, "NPN Darlington transistor 60 V 5 A, TO-220"),
        ("TIP122", true, true, "BCE", TO220, "NPN Darlington transistor 100 V 5 A, TO-220"),
        ("TIP127", false, true, "BCE", TO220, "PNP Darlington transistor 100 V 5 A, TO-220"),
    ];
    for &(name, npn, darlington, order, fp, description) in bjts {
        let kw = format!(
            "transistor {} bjt bipolar {}{}",
            if npn { "npn" } else { "pnp" },
            if darlington { "darlington " } else { "" },
            name.to_lowercase()
        );
        v.push(
            bjt(name, npn, darlington, order, &format!("{description} ({})", order_words(order)), &kw)
                .fp(fp)
                .done(),
        );
    }

    // ---- MOSFET parts: (name, n-channel, order, footprint, description) ------------------------
    let fets: &[(&str, bool, &str, &str, &str)] = &[
        ("2N7000", true, "SGD", TO92, "N-channel MOSFET 60 V 200 mA, TO-92"),
        ("BS170", true, "DGS", TO92, "N-channel MOSFET 60 V 500 mA, TO-92"),
        ("2N7002", true, "GSD", SOT23, "N-channel MOSFET 60 V, SOT-23"),
        ("BSS138", true, "GSD", SOT23, "N-channel logic-level MOSFET 50 V 220 mA, SOT-23"),
        ("BSS123", true, "GSD", SOT23, "N-channel MOSFET 100 V 170 mA, SOT-23"),
        ("BSS84", false, "GSD", SOT23, "P-channel MOSFET 50 V 130 mA, SOT-23"),
        ("AO3400A", true, "GSD", SOT23, "N-channel logic-level MOSFET 30 V 5.7 A, SOT-23"),
        ("AO3401A", false, "GSD", SOT23, "P-channel logic-level MOSFET 30 V 4 A, SOT-23"),
        ("IRLML6402", false, "GSD", SOT23, "P-channel logic-level MOSFET 20 V 3.7 A, SOT-23"),
        ("IRLZ44N", true, "GDS", TO220, "N-channel logic-level power MOSFET 55 V 47 A, TO-220"),
        ("IRF540N", true, "GDS", TO220, "N-channel power MOSFET 100 V 33 A, TO-220"),
        ("IRF9540N", false, "GDS", TO220, "P-channel power MOSFET 100 V 23 A, TO-220"),
        ("IRF3205", true, "GDS", TO220, "N-channel power MOSFET 55 V 110 A, TO-220"),
        ("IRF4905", false, "GDS", TO220, "P-channel power MOSFET 55 V 74 A, TO-220"),
        ("IRLB8721", true, "GDS", TO220, "N-channel logic-level power MOSFET 30 V 62 A, TO-220"),
    ];
    for &(name, n_channel, order, fp, description) in fets {
        let kw = format!(
            "transistor mosfet fet {} {}",
            if n_channel { "nmos n-channel" } else { "pmos p-channel" },
            name.to_lowercase().trim_end_matches('a')
        );
        v.push(
            mosfet(name, n_channel, order, &format!("{description} ({})", order_words(order)), &kw).fp(fp).done(),
        );
    }
    v.push(
        dual_mosfet(
            "2N7002DW",
            true,
            [["2", "1", "6"], ["5", "4", "3"]],
            "Dual N-channel MOSFET 60 V, SOT-363 (1 S1, 2 G1, 3 D2, 4 S2, 5 G2, 6 D1)",
            "transistor mosfet dual nmos n-channel 2n7002dw sot-363",
        )
        .fp("Package_TO_SOT_SMD:SOT-363_SC-70-6")
        .done(),
    );
    v
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = diodes();
    v.extend(transistors());
    debug_assert!(v.iter().all(|s| s.pins.iter().all(|p| p.kind != PinType::Unspecified)));
    v
}

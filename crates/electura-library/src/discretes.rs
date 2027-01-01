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
const TO247: &str = "Package_TO_SOT_THT:TO-247-3_Vertical";
const TO252: &str = "Package_TO_SOT_SMD:TO-252-2";
const SOT223: &str = "Package_TO_SOT_SMD:SOT-223-3_TabPin2";
const SOT363: &str = "Package_TO_SOT_SMD:SOT-363_SC-70-6";
const SOIC8: &str = "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm";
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

/// Two suppressors back to back: works the same in both directions.
fn bidirectional(name: &str, description: &str, keywords: &str, value: &str) -> Sym {
    Sym::new(name, "D", DIODES, description, keywords)
        .value(value)
        .hide_pins()
        .pin("1", "A1", -20.0, 0.0, Right, PAS)
        .pin("2", "A2", 20.0, 0.0, Left, PAS)
        .poly(&[(-10.0, -6.0), (-10.0, 6.0), (0.0, 0.0)], Fill::None)
        .poly(&[(10.0, -6.0), (10.0, 6.0), (0.0, 0.0)], Fill::None)
        .line(&[(2.5, -8.5), (0.0, -7.0), (0.0, 7.0), (-2.5, 8.5)])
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
        bidirectional(
            "D_TVS_Bidirectional",
            "TVS diode, bidirectional",
            "diode tvs transient suppressor esd surge protection bidirectional",
            "D_TVS",
        )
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

    for (name, description, numbers, footprint) in [
        ("DF10M", "Bridge rectifier 1000 V 1 A, DIP-4 (1 +, 2 -, 3 and 4 AC)", ["1", "2", "3", "4"], "Diode_THT:Diode_Bridge_DIP-4_W7.62mm_P5.08mm"),
        ("ABS10", "Bridge rectifier 1000 V 1 A, ABS package (1 +, 2 -, 3 and 4 AC)", ["1", "2", "3", "4"], ""),
        ("GBU4M", "Bridge rectifier 1000 V 4 A, in-line GBU package (1 +, 2 and 3 AC, 4 -)", ["1", "4", "2", "3"], ""),
        ("KBPC3510", "Bridge rectifier 1000 V 35 A, block with flat plugs (1 +, 2 and 3 AC, 4 -)", ["1", "4", "2", "3"], ""),
    ] {
        let mut s = bridge(name, description, numbers);
        if !footprint.is_empty() {
            s = s.with_fp(footprint);
        }
        v.push(s);
    }

    // Specific two-pin diodes: (name, description, keywords, kind, footprint).
    let do35 = "Diode_THT:D_DO-35_SOD27_P7.62mm_Horizontal";
    let do41 = "Diode_THT:D_DO-41_SOD81_P10.16mm_Horizontal";
    let sma = "Diode_SMD:D_SMA";
    let sod123 = "Diode_SMD:D_SOD-123";
    let sod323 = "Diode_SMD:D_SOD-323";
    let smb = "Diode_SMD:D_SMB";
    let do201 = "Diode_THT:D_DO-201AD_P15.24mm_Horizontal";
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
        ("1N4002", "Rectifier diode 100 V 1 A, DO-41", "diode rectifier 1n4002", DiodeKind::Plain, do41),
        ("1N5408", "Rectifier diode 1000 V 3 A, DO-201AD", "diode rectifier 1n5408 mains", DiodeKind::Plain, do201),
        ("UF4007", "Ultrafast rectifier diode 1000 V 1 A, DO-41", "diode rectifier ultrafast uf4007", DiodeKind::Plain, do41),
        ("1N5818", "Schottky diode 30 V 1 A, DO-41", "diode schottky 1n5818", DiodeKind::Schottky, do41),
        ("1N5822", "Schottky diode 40 V 3 A, DO-201AD", "diode schottky 1n5822", DiodeKind::Schottky, do201),
        ("1N5711", "Schottky signal diode 70 V 15 mA, DO-35", "diode schottky rf detector 1n5711", DiodeKind::Schottky, do35),
        ("BAT85", "Schottky signal diode 30 V 200 mA, DO-35", "diode schottky bat85", DiodeKind::Schottky, do35),
        ("BAT43", "Schottky signal diode 30 V 200 mA, DO-35", "diode schottky bat43", DiodeKind::Schottky, do35),
        ("1N4148WS", "Small-signal switching diode 75 V 150 mA, SOD-323", "diode signal switching 1n4148ws smd", DiodeKind::Plain, sod323),
        ("1N4148WT", "Small-signal switching diode 75 V 125 mA, SOD-523", "diode signal switching 1n4148wt smd", DiodeKind::Plain, "Diode_SMD:D_SOD-523"),
        ("LL4148", "Small-signal switching diode 75 V 150 mA, MiniMELF", "diode signal switching ll4148 1n4148 smd", DiodeKind::Plain, "Diode_SMD:D_MiniMELF"),
        ("S1M", "Rectifier diode 1000 V 1 A, SMA (the 1N4007 for surface mounting, also sold as M7)", "diode rectifier s1m m7 1n4007 smd", DiodeKind::Plain, sma),
        ("US1M", "Ultrafast rectifier diode 1000 V 1 A, SMA", "diode rectifier ultrafast us1m smd", DiodeKind::Plain, sma),
        ("SS12", "Schottky diode 20 V 1 A, SMA", "diode schottky ss12 smd", DiodeKind::Schottky, sma),
        ("SS16", "Schottky diode 60 V 1 A, SMA", "diode schottky ss16 smd", DiodeKind::Schottky, sma),
        ("SS24", "Schottky diode 40 V 2 A", "diode schottky ss24 smd", DiodeKind::Schottky, smb),
        ("SS26", "Schottky diode 60 V 2 A", "diode schottky ss26 smd", DiodeKind::Schottky, smb),
        ("SS54", "Schottky diode 40 V 5 A", "diode schottky ss54 smd", DiodeKind::Schottky, ""),
        ("MBRS340", "Schottky diode 40 V 3 A, SMC", "diode schottky mbrs340 smd", DiodeKind::Schottky, "Diode_SMD:D_SMC"),
        ("MBR0520", "Schottky diode 20 V 500 mA, SOD-123", "diode schottky mbr0520 smd", DiodeKind::Schottky, sod123),
        ("MBR0540", "Schottky diode 40 V 500 mA, SOD-123", "diode schottky mbr0540 smd", DiodeKind::Schottky, sod123),
        ("B5819W", "Schottky diode 40 V 1 A, SOD-123", "diode schottky b5819w 1n5819 smd", DiodeKind::Schottky, sod123),
        ("PMEG4010EJ", "Schottky diode 40 V 1 A, low drop, SOD-323F", "diode schottky pmeg4010ej smd", DiodeKind::Schottky, "Diode_SMD:D_SOD-323F"),
        // Zener diodes: the value says which voltage of the series it is.
        ("1N47xxA", "Zener diode 1 W of the 1N4728A to 1N4764A series, DO-41", "diode zener 1n47xxa 1n4733a 1n4742a voltage reference clamp", DiodeKind::Zener, do41),
        ("BZX55Cxx", "Zener diode 500 mW, DO-35", "diode zener bzx55 bzx55c voltage reference clamp", DiodeKind::Zener, do35),
        ("BZT52Cxx", "Zener diode 500 mW, SOD-123", "diode zener bzt52 bzt52c voltage reference clamp smd", DiodeKind::Zener, sod123),
        ("MM3Zxx", "Zener diode 200 mW, SOD-323", "diode zener mm3z mm3z5v1 voltage reference clamp smd", DiodeKind::Zener, sod323),
        // One-way suppressors: cathode to the line, anode to ground.
        ("SMAJ5.0A", "TVS diode 5 V 400 W, unidirectional, SMA", "diode tvs transient suppressor surge esd smaj5.0a smaj", DiodeKind::Zener, sma),
        ("SMAJ12A", "TVS diode 12 V 400 W, unidirectional, SMA", "diode tvs transient suppressor surge esd smaj12a smaj", DiodeKind::Zener, sma),
        ("SMAJ24A", "TVS diode 24 V 400 W, unidirectional, SMA", "diode tvs transient suppressor surge esd smaj24a smaj", DiodeKind::Zener, sma),
        ("SMAJ33A", "TVS diode 33 V 400 W, unidirectional, SMA", "diode tvs transient suppressor surge esd smaj33a smaj automotive", DiodeKind::Zener, sma),
        ("SMBJ5.0A", "TVS diode 5 V 600 W, unidirectional, SMB", "diode tvs transient suppressor surge esd smbj5.0a smbj", DiodeKind::Zener, smb),
        ("SMBJ12A", "TVS diode 12 V 600 W, unidirectional, SMB", "diode tvs transient suppressor surge esd smbj12a smbj", DiodeKind::Zener, smb),
        ("SMBJ24A", "TVS diode 24 V 600 W, unidirectional, SMB", "diode tvs transient suppressor surge esd smbj24a smbj", DiodeKind::Zener, smb),
        ("1.5KExxA", "TVS diode 1500 W, unidirectional, DO-201AE", "diode tvs transient suppressor surge 1.5ke 1.5ke15a 1.5ke36a", DiodeKind::Zener, ""),
        ("PESD5V0S1UL", "ESD protection diode 5 V, unidirectional, SOD-882", "diode tvs esd protection pesd5v0s1ul smd", DiodeKind::Zener, ""),
    ];
    let value_of = |name: &str| match name {
        "1N47xxA" => "1N4733A".to_string(),
        "BZX55Cxx" => "BZX55C5V1".to_string(),
        "BZT52Cxx" => "BZT52C5V1".to_string(),
        "MM3Zxx" => "MM3Z5V1".to_string(),
        "1.5KExxA" => "1.5KE15A".to_string(),
        other => other.to_string(),
    };
    for &(name, description, keywords, kind, fp) in parts {
        let s = diode(name, description, keywords, &value_of(name), kind);
        v.push(if fp.is_empty() { s.done() } else { s.fp(fp).done() });
    }
    for (name, description, keywords, footprint) in [
        ("SMAJ5.0CA", "TVS diode 5 V 400 W, bidirectional, SMA", "smaj5.0ca smaj", sma),
        ("SMAJ12CA", "TVS diode 12 V 400 W, bidirectional, SMA", "smaj12ca smaj", sma),
        ("SMAJ24CA", "TVS diode 24 V 400 W, bidirectional, SMA", "smaj24ca smaj", sma),
        ("ESD9B5.0ST5G", "ESD protection diode 5 V, bidirectional, SOD-923", "esd9b5.0 esd9b5.0st5g", "Diode_SMD:D_SOD-923"),
    ] {
        v.push(
            bidirectional(name, description, &format!("diode tvs transient suppressor surge esd bidirectional {keywords} smd"), name)
                .fp(footprint)
                .done(),
        );
    }
    v.push(
        bidirectional("DB3", "Diac 32 V, DO-35, to fire a triac in a dimmer", "diac trigger db3 triac dimmer", "DB3")
            .fp(do35)
            .done(),
    );
    for (name, description, keywords, value, kind) in [
        ("BZX84Cxx", "Zener diode 300 mW", "diode zener bzx84 sot-23 voltage reference clamp", "BZX84C5V1", DiodeKind::Zener),
        ("BAS16", "Switching diode 75 V 215 mA", "diode signal switching bas16 sot-23", "BAS16", DiodeKind::Plain),
        ("BAS21", "Switching diode 200 V 200 mA", "diode signal switching high voltage bas21 sot-23", "BAS21", DiodeKind::Plain),
        ("BAT54", "Schottky diode 30 V 200 mA", "diode schottky bat54 sot-23", "BAT54", DiodeKind::Schottky),
    ] {
        v.push(
            Sym::new(name, "D", DIODES, &format!("{description}, SOT-23 (1 anode, 2 not connected, 3 cathode)"), keywords)
                .value(value)
                .fp(SOT23)
                .hide_names()
                .pin("1", "A", -20.0, 0.0, Right, PAS)
                .pin("3", "K", 20.0, 0.0, Left, PAS)
                .pin("2", "NC", 0.0, 20.0, Up, NC)
                .hidden()
                .line(&[(-10.0, 0.0), (-5.0, 0.0)])
                .line(&[(5.0, 0.0), (10.0, 0.0)])
                .diode(0.0, 0.0, 0.0, kind)
                .done(),
        );
    }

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
    for (name, description, keywords, topology, kind) in [
        ("BAV70", "Dual switching diode 70 V 215 mA, common cathode, SOT-23 (1 and 2 anodes, 3 cathode)", "common cathode bav70", Dual::CommonCathode, DiodeKind::Plain),
        ("BAW56", "Dual switching diode 70 V 215 mA, common anode, SOT-23 (1 and 2 cathodes, 3 anode)", "common anode baw56", Dual::CommonAnode, DiodeKind::Plain),
        ("BAS40-04", "Dual Schottky diode 40 V 120 mA in series, SOT-23 (1 anode, 2 cathode, 3 centre)", "series schottky bas40-04 bas70-04", Dual::Series, DiodeKind::Schottky),
    ] {
        v.push(dual_diode(name, description, &format!("diode dual {keywords} sot-23"), topology, kind));
    }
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

/// Several pads of one drain or source: pins in a row from x = 10 to the right, joined at the body.
fn rails(mut s: Sym, numbers: &[&str], name: &str, y: f64) -> Sym {
    let inner = y / 2.0;
    for (i, number) in numbers.iter().enumerate() {
        s = s.pin(number, name, 10.0 + 10.0 * i as f64, y, if y < 0.0 { Down } else { Up }, PAS);
    }
    s.line(&[(10.0, inner), (10.0 * numbers.len() as f64, inner)])
}

/// A triac (`M` is its second main terminal) or a thyristor, upright: current flows from top to
/// bottom, and the gate is at the bottom left beside the terminal it works against.
fn controlled(mut s: Sym, order: &str, triac: bool) -> Symbol {
    for (i, role) in order.chars().enumerate() {
        let number = (i + 1).to_string();
        s = match role {
            'G' => s.pin(&number, "G", -20.0, 10.0, Right, IN),
            'K' => s.pin(&number, "K", 0.0, 20.0, Up, PAS),
            'A' if triac => s.pin(&number, "A1", 0.0, 20.0, Up, PAS),
            'A' => s.pin(&number, "A", 0.0, -20.0, Down, PAS),
            'M' => s.pin(&number, "A2", 0.0, -20.0, Down, PAS),
            other => panic!("bad thyristor terminal `{other}`"),
        };
    }
    let s = if triac {
        s.line(&[(-10.0, -5.0), (10.0, -5.0)])
            .line(&[(-10.0, 5.0), (10.0, 5.0)])
            .poly(&[(-10.0, -5.0), (0.0, -5.0), (-5.0, 5.0)], Fill::None)
            .poly(&[(0.0, 5.0), (10.0, 5.0), (5.0, -5.0)], Fill::None)
            .line(&[(-5.0, 5.0), (-10.0, 10.0)])
    } else {
        s.line(&[(-6.0, 5.0), (6.0, 5.0)])
            .poly(&[(-6.0, -5.0), (6.0, -5.0), (0.0, 5.0)], Fill::None)
            .line(&[(0.0, 5.0), (-5.0, 10.0), (-10.0, 10.0)])
    };
    s.line(&[(0.0, -10.0), (0.0, -5.0)]).line(&[(0.0, 5.0), (0.0, 10.0)]).done()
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
        ("BC546", true, false, "CBE", TO92, "NPN transistor 65 V 100 mA, TO-92"),
        ("BC548", true, false, "CBE", TO92, "NPN transistor 30 V 100 mA, TO-92"),
        ("BC549", true, false, "CBE", TO92, "NPN transistor 30 V 100 mA, low noise, TO-92"),
        ("BC550", true, false, "CBE", TO92, "NPN transistor 45 V 100 mA, low noise, TO-92"),
        ("BC556", false, false, "CBE", TO92, "PNP transistor 65 V 100 mA, TO-92"),
        ("BC558", false, false, "CBE", TO92, "PNP transistor 30 V 100 mA, TO-92"),
        ("BC559", false, false, "CBE", TO92, "PNP transistor 30 V 100 mA, low noise, TO-92"),
        ("BC560", false, false, "CBE", TO92, "PNP transistor 45 V 100 mA, low noise, TO-92"),
        ("BC517", true, true, "CBE", TO92, "NPN Darlington transistor 30 V 1 A, TO-92"),
        ("BC516", false, true, "CBE", TO92, "PNP Darlington transistor 30 V 1 A, TO-92"),
        ("2SC1815", true, false, "ECB", TO92, "NPN transistor 50 V 150 mA, TO-92"),
        ("2SA1015", false, false, "ECB", TO92, "PNP transistor 50 V 150 mA, TO-92"),
        ("MPSA42", true, false, "EBC", TO92, "NPN high-voltage transistor 300 V 500 mA, TO-92"),
        ("MPSA92", false, false, "EBC", TO92, "PNP high-voltage transistor 300 V 500 mA, TO-92"),
        ("BC846", true, false, "BEC", SOT23, "NPN transistor 65 V 100 mA, SOT-23"),
        ("BC848", true, false, "BEC", SOT23, "NPN transistor 30 V 100 mA, SOT-23"),
        ("BC849", true, false, "BEC", SOT23, "NPN transistor 30 V 100 mA, low noise, SOT-23"),
        ("BC856", false, false, "BEC", SOT23, "PNP transistor 65 V 100 mA, SOT-23"),
        ("BC858", false, false, "BEC", SOT23, "PNP transistor 30 V 100 mA, SOT-23"),
        ("MMBT5551", true, false, "BEC", SOT23, "NPN high-voltage transistor 160 V 600 mA, SOT-23"),
        ("MMBTA42", true, false, "BEC", SOT23, "NPN high-voltage transistor 300 V 500 mA, SOT-23"),
        ("MMBTA92", false, false, "BEC", SOT23, "PNP high-voltage transistor 300 V 500 mA, SOT-23"),
        ("MMBTA06", true, false, "BEC", SOT23, "NPN transistor 80 V 500 mA, SOT-23"),
        ("MMBTA56", false, false, "BEC", SOT23, "PNP transistor 80 V 500 mA, SOT-23"),
        ("BCP56", true, false, "BCE", SOT223, "NPN transistor 80 V 1 A, SOT-223"),
        ("BCP53", false, false, "BCE", SOT223, "PNP transistor 80 V 1 A, SOT-223"),
        ("BD135", true, false, "ECB", TO126, "NPN power transistor 45 V 1.5 A, TO-126"),
        ("BD136", false, false, "ECB", TO126, "PNP power transistor 45 V 1.5 A, TO-126"),
        ("TIP125", false, true, "BCE", TO220, "PNP Darlington transistor 60 V 5 A, TO-220"),
        ("TIP3055", true, false, "BCE", TO247, "NPN power transistor 60 V 15 A, TO-247"),
        ("TIP2955", false, false, "BCE", TO247, "PNP power transistor 60 V 15 A, TO-247"),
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
        ("Si2301", false, "GSD", SOT23, "P-channel logic-level MOSFET 20 V 2.3 A, SOT-23"),
        ("Si2302", true, "GSD", SOT23, "N-channel logic-level MOSFET 20 V 2.6 A, SOT-23"),
        ("AO3402", true, "GSD", SOT23, "N-channel logic-level MOSFET 30 V 4 A, SOT-23"),
        ("AO3407A", false, "GSD", SOT23, "P-channel logic-level MOSFET 30 V 4.3 A, SOT-23"),
        ("IRLML2502", true, "GSD", SOT23, "N-channel logic-level MOSFET 20 V 4.2 A, SOT-23"),
        ("IRLML6244", true, "GSD", SOT23, "N-channel logic-level MOSFET 20 V 6.3 A, SOT-23"),
        ("IRLML0030", true, "GSD", SOT23, "N-channel logic-level MOSFET 30 V 5.3 A, SOT-23"),
        ("IRLML2060", true, "GSD", SOT23, "N-channel logic-level MOSFET 60 V 1.2 A, SOT-23"),
        ("IRLML6401", false, "GSD", SOT23, "P-channel logic-level MOSFET 12 V 4.3 A, SOT-23"),
        ("DMG2301L", false, "GSD", SOT23, "P-channel logic-level MOSFET 20 V 3 A, SOT-23"),
        ("DMG2302U", true, "GSD", SOT23, "N-channel logic-level MOSFET 20 V 4.2 A, SOT-23"),
        ("DMG3404L", true, "GSD", SOT23, "N-channel logic-level MOSFET 30 V 5.8 A, SOT-23"),
        ("FDN340P", false, "GSD", SOT23, "P-channel logic-level MOSFET 20 V 2 A, SOT-23"),
        ("IRFZ44N", true, "GDS", TO220, "N-channel power MOSFET 55 V 49 A, TO-220"),
        ("IRLZ34N", true, "GDS", TO220, "N-channel logic-level power MOSFET 55 V 30 A, TO-220"),
        ("IRF520N", true, "GDS", TO220, "N-channel power MOSFET 100 V 9.7 A, TO-220"),
        ("IRF640N", true, "GDS", TO220, "N-channel power MOSFET 200 V 18 A, TO-220"),
        ("IRF740", true, "GDS", TO220, "N-channel power MOSFET 400 V 10 A, TO-220"),
        ("IRF840", true, "GDS", TO220, "N-channel power MOSFET 500 V 8 A, TO-220"),
        ("FQP30N06L", true, "GDS", TO220, "N-channel logic-level power MOSFET 60 V 32 A, TO-220"),
        ("FQP27P06", false, "GDS", TO220, "P-channel power MOSFET 60 V 27 A, TO-220"),
        ("IRFP4668", true, "GDS", TO247, "N-channel power MOSFET 200 V 130 A, TO-247"),
        ("AOD4184A", true, "GDS", TO252, "N-channel power MOSFET 40 V 50 A, TO-252 (DPAK)"),
        ("IRLR7843", true, "GDS", TO252, "N-channel logic-level power MOSFET 30 V 161 A, TO-252 (DPAK)"),
        ("IRFR5305", false, "GDS", TO252, "P-channel power MOSFET 55 V 31 A, TO-252 (DPAK)"),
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
    // ---- two transistors in an SOT-363 ---------------------------------------------------------
    for (name, npn, description, keywords) in [
        ("BC847BS", true, "Dual NPN transistor 45 V 100 mA", "bc847bs bc847 bc847bdw"),
        ("BC857BS", false, "Dual PNP transistor 45 V 100 mA", "bc857bs bc857 bc857bdw"),
        ("MMDT3904", true, "Dual NPN transistor 40 V 200 mA", "mmdt3904 mmbt3904 mbt3904dw"),
        ("MMDT3906", false, "Dual PNP transistor 40 V 200 mA", "mmdt3906 mmbt3906 mbt3906dw"),
    ] {
        let mut s = Sym::new(
            name,
            "Q",
            TRANSISTORS,
            &format!("{description}, SOT-363 (1 E1, 2 B1, 3 C2, 4 E2, 5 B2, 6 C1)"),
            &format!("transistor {} bjt bipolar dual {keywords} sot-363", if npn { "npn" } else { "pnp" }),
        )
        .value(name)
        .hide_names()
        .fp(SOT363)
        .units(2);
        for (i, [b, e, c]) in [["2", "1", "6"], ["5", "4", "3"]].into_iter().enumerate() {
            let n = i + 1;
            s = s.unit(n as u32);
            s = terminal(s, b, &format!("B{n}"), 'B');
            s = terminal(s, e, &format!("E{n}"), 'E');
            s = terminal(s, c, &format!("C{n}"), 'C');
            s = bjt_body(s, npn, false);
        }
        v.push(s.done());
    }

    // ---- digital transistors: a resistor in the base and one from base to emitter --------------
    for (name, npn, resistors) in [
        ("DTC114E", true, "10 k and 10 k"),
        ("DTC143Z", true, "4.7 k and 47 k"),
        ("DTC123J", true, "2.2 k and 47 k"),
        ("DTA114E", false, "10 k and 10 k"),
        ("DTA143Z", false, "4.7 k and 47 k"),
    ] {
        let kind = if npn { "NPN" } else { "PNP" };
        let s = Sym::new(
            name,
            "Q",
            TRANSISTORS,
            &format!("{kind} digital transistor 50 V 100 mA with base resistors {resistors}, SOT-23 (1 base, 2 emitter, 3 collector)"),
            &format!("transistor {} bjt digital pre-biased resistor {} sot-23", kind.to_lowercase(), name.to_lowercase()),
        )
        .value(name)
        .hide_names();
        v.push(
            bjt_body(terminals(s, "BEC"), npn, false)
                .rect(-9.5, -1.5, 4.0, 3.0, Fill::Body)
                .line(&[(-4.0, 0.0), (-4.0, 8.8), (8.2, 8.8)])
                .rect(-5.5, 2.5, 3.0, 4.0, Fill::Body)
                .fp(SOT23)
                .done(),
        );
    }

    // ---- MOSFETs in an SO-8, where source and drain have several pads each ---------------------
    for (name, n_channel, description) in [
        ("IRF8721", true, "N-channel logic-level MOSFET 30 V 14 A"),
        ("IRF7404", false, "P-channel logic-level MOSFET 20 V 6.7 A"),
        ("AO4407A", false, "P-channel MOSFET 30 V 12 A"),
    ] {
        let s = Sym::new(
            name,
            "Q",
            TRANSISTORS,
            &format!("{description}, SOIC-8 (1 to 3 source, 4 gate, 5 to 8 drain)"),
            &format!("transistor mosfet fet {} {} soic-8", if n_channel { "nmos n-channel" } else { "pmos p-channel" }, name.to_lowercase()),
        )
        .value(name)
        .fp(SOIC8);
        v.push(mosfet_body(terminal(rails(rails(s, &["1", "2", "3"], "S", 20.0), &["5", "6", "7", "8"], "D", -20.0), "4", "G", 'G').hide_names(), n_channel).done());
    }
    for (name, channels, description, keywords) in [
        ("IRF7343", [true, false], "N- and P-channel MOSFET 55 V 4.7 A / 3.4 A", "nmos pmos complementary"),
        ("AO4606", [true, false], "N- and P-channel MOSFET 30 V 6 A / 6.5 A", "nmos pmos complementary"),
        ("FDS9926A", [true, true], "Dual N-channel logic-level MOSFET 20 V 6.5 A", "nmos n-channel"),
    ] {
        let mut s = Sym::new(
            name,
            "Q",
            TRANSISTORS,
            &format!("{description}, SOIC-8 (1 S1, 2 G1, 3 S2, 4 G2, 5 and 6 D2, 7 and 8 D1)"),
            &format!("transistor mosfet fet dual {keywords} {} soic-8", name.to_lowercase()),
        )
        .value(name)
        .hide_names()
        .fp(SOIC8)
        .units(2);
        for (i, (src, g, d)) in [("1", "2", ["7", "8"]), ("3", "4", ["5", "6"])].into_iter().enumerate() {
            let n = i + 1;
            s = terminal(s.unit(n as u32), g, &format!("G{n}"), 'G');
            s = terminal(s, src, &format!("S{n}"), 'S');
            s = rails(s, &d, &format!("D{n}"), -20.0);
            s = mosfet_body(s, channels[i]);
        }
        v.push(s.done());
    }

    // ---- triacs and thyristors -----------------------------------------------------------------
    for (name, order, footprint, description) in [
        ("BT136-600", "AMG", TO220, "Triac 600 V 4 A, TO-220 (1 main terminal 1, 2 main terminal 2, 3 gate)"),
        ("BT139-600", "AMG", TO220, "Triac 600 V 16 A, TO-220 (1 main terminal 1, 2 main terminal 2, 3 gate)"),
        ("BTA16-600B", "AMG", TO220, "Triac 600 V 16 A, insulated tab, TO-220 (1 main terminal 1, 2 main terminal 2, 3 gate)"),
        ("Z0103MN", "AMG", SOT223, "Triac 600 V 1 A, sensitive gate, SOT-223 (1 main terminal 1, 2 main terminal 2, 3 gate)"),
    ] {
        let s = Sym::new(name, "Q", TRANSISTORS, description, &format!("triac thyristor mains ac switch dimmer {}", name.to_lowercase()))
            .value(name)
            .hide_names()
            .fp(footprint);
        v.push(controlled(s, order, true));
    }
    for (name, order, footprint, description) in [
        ("BT169D", "AGK", TO92, "Thyristor 400 V 0.8 A, sensitive gate, TO-92 (1 anode, 2 gate, 3 cathode)"),
        ("TIC106", "KAG", TO220, "Thyristor 5 A, sensitive gate, TO-220 (1 cathode, 2 anode, 3 gate)"),
    ] {
        let s = Sym::new(name, "Q", TRANSISTORS, description, &format!("thyristor scr crowbar {}", name.to_lowercase()))
            .value(name)
            .hide_names()
            .fp(footprint);
        v.push(controlled(s, order, false));
    }
    v
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = diodes();
    v.extend(transistors());
    debug_assert!(v.iter().all(|s| s.pins.iter().all(|p| p.kind != PinType::Unspecified)));
    v
}

//! Around the supply: battery charging and measuring, power switches and ideal diodes, reset
//! supervisors, voltage references and protection against static electricity.

use crate::builder::*;
use electura_core::Symbol;

const CAT: &str = "Power";

const SOT23: &str = "Package_TO_SOT_SMD:SOT-23";
const SOT23_5: &str = "Package_TO_SOT_SMD:SOT-23-5";
const SOT23_6: &str = "Package_TO_SOT_SMD:SOT-23-6";
const SOT143: &str = "Package_TO_SOT_SMD:SOT-143";
const SOT363: &str = "Package_TO_SOT_SMD:SOT-363_SC-70-6";
const SOIC8: &str = "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm";
const TO92: &str = "Package_TO_SOT_THT:TO-92_Inline";
const QFN16: &str = "Package_DFN_QFN:QFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm";

/// Voltage references in SOT-23 with input, output and ground: name, volts, keywords, pads.
const SERIES_REFERENCES: &[(&str, &str, &str, [&str; 3])] = &[
    ("REF3012", "1.25", "ref30xx ref3012aidbz ti", ["1", "2", "3"]),
    ("REF3020", "2.048", "ref30xx ref3020aidbz ti", ["1", "2", "3"]),
    ("REF3025", "2.5", "ref30xx ref3025aidbz ti", ["1", "2", "3"]),
    ("REF3030", "3.0", "ref30xx ref3030aidbz ti", ["1", "2", "3"]),
    ("REF3033", "3.3", "ref30xx ref3033aidbz ti", ["1", "2", "3"]),
    ("REF3040", "4.096", "ref30xx ref3040aidbz ti", ["1", "2", "3"]),
    ("MCP1525", "2.5", "mcp1525t microchip", ["1", "2", "3"]),
    ("MCP1541", "4.096", "mcp1541t microchip", ["1", "2", "3"]),
];

/// Shunt references: a zener with its cathode on top. The third pad of the SOT-23 is not connected.
fn shunt(name: &str, description: &str, keywords: &str, cathode: &str, anode: &str, idle: &str, footprint: &str) -> Symbol {
    Sym::new(name, "U", CAT, description, &format!("voltage reference shunt precision zener {keywords}"))
        .value(name)
        .fp(footprint)
        .hide_names()
        .pin(cathode, "K", 0.0, -20.0, Down, PAS)
        .pin(anode, "A", 0.0, 20.0, Up, PAS)
        .pin(idle, "NC", 10.0, 0.0, Left, NC)
        .hidden()
        .line(&[(0.0, -10.0), (0.0, -5.0)])
        .line(&[(0.0, 5.0), (0.0, 10.0)])
        .diode(0.0, 0.0, -90.0, DiodeKind::Zener)
        .done()
}

fn references() -> Vec<Symbol> {
    let mut v = Vec::new();
    for (name, volts, keywords, [input, output, ground]) in SERIES_REFERENCES {
        v.push(
            ic(
                name,
                CAT,
                &format!("Voltage reference {volts} V, SOT-23"),
                &format!("voltage reference series precision {} {volts}v {keywords} sot-23", name.to_lowercase()),
                &format!("L {input}:IN:w | R {output}:OUT:W | B {ground}:GND:w"),
            )
            .with_fp(SOT23),
        );
    }
    for (name, volts) in [("LM4040-2.5", "2.5"), ("LM4040-4.1", "4.096"), ("LM4040-5.0", "5.0")] {
        v.push(shunt(
            name,
            &format!("Shunt voltage reference {volts} V, SOT-23 (1 cathode, 2 anode, 3 leave open or to the anode)"),
            &format!("lm4040 {volts}v lm4040dbz sot-23"),
            "1",
            "2",
            "3",
            SOT23,
        ));
    }
    v.extend(build(
        CAT,
        &[
            Part(
                "REF5025",
                "Precision voltage reference 2.5 V, 3 ppm/K, SOIC-8",
                "voltage reference series precision ref5025 ref50xx ref5025aid 2.5v low noise soic-8",
                SOIC8,
                "L 2:VIN:w 3:TEMP:o 5:TRIM:i | R 6:VOUT:W | B 4:GND:w | N 1 7 8",
            ),
            Part(
                "TLE2426",
                "Rail splitter: a buffered half of the supply as ground, TO-92",
                "voltage reference rail splitter virtual ground tle2426 tle2426clp to-92",
                TO92,
                "L 3:IN:w | R 1:OUT:W | B 2:COMMON:w",
            ),
        ],
    ));
    v
}

/// Reset supervisors with three pads: name, threshold and output, keywords, and the pads of
/// supply, output and ground.
const SUPERVISORS: &[(&str, &str, &str, [&str; 3], &str)] = &[
    ("MAX809", "push-pull output, active low", "max809 max803 cat809 adm809", ["3", "2", "1"], "o"),
    ("APX803", "open-drain output, active low", "apx803 max803", ["3", "2", "1"], "c"),
    ("LM809", "push-pull output, active low", "lm809 lm809m3", ["3", "2", "1"], "o"),
    ("TPS3839", "push-pull output, active low, 150 nA", "tps3839 tps3839dbz low power", ["3", "2", "1"], "o"),
    ("MCP130", "open-drain output with pull-up, active low", "mcp130 mcp120", ["2", "1", "3"], "c"),
];

fn supervisors() -> Vec<Symbol> {
    let mut v = Vec::new();
    for (name, what, keywords, [supply, reset, ground], kind) in SUPERVISORS {
        v.push(
            ic(
                name,
                CAT,
                &format!("Reset supervisor, {what}, SOT-23"),
                &format!("reset supervisor voltage detector brown-out monitor {keywords} sot-23"),
                &format!("L {supply}:VCC:w | R {reset}:~RESET:{kind} | B {ground}:GND:w"),
            )
            .with_fp(SOT23),
        );
    }
    v.extend(build(
        CAT,
        &[
            Part(
                "MAX811",
                "Reset supervisor with manual reset input, active low, SOT-143",
                "reset supervisor voltage detector brown-out monitor max811 manual button sot-143",
                SOT143,
                "L 4:VCC:w 3:~MR:i | R 2:~RESET:o | B 1:GND:w",
            ),
            Part(
                "TPS3823",
                "Reset supervisor with watchdog and manual reset, SOT-23-5",
                "reset supervisor voltage detector watchdog monitor tps3823 tps382x sot-23-5",
                SOT23_5,
                "L 5:VDD:w 3:~MR:i 4:WDI:i | R 1:~RESET:o | B 2:GND:w",
            ),
            Part(
                "TPS3808",
                "Reset supervisor with programmable delay and sense input, open drain, SOT-23-6",
                "reset supervisor voltage detector monitor tps3808 tps3808g33 delay sot-23-6",
                SOT23_6,
                "L 6:VDD:w 5:SENSE:i 3:~MR:i 4:CT:p | R 1:~RESET:c | B 2:GND:w",
            ),
        ],
    ));
    v
}

fn batteries() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "MCP73832",
                "Single-cell Li-ion linear charger 500 mA, open-drain status, SOT-23-5",
                "battery charger li-ion lipo lithium mcp73832 mcp73831 4.2v sot-23-5",
                SOT23_5,
                "L 4:VDD:w 5:PROG:p | R 3:VBAT:W 1:STAT:c | B 2:VSS:w",
            ),
            Part(
                "TP4057",
                "Single-cell Li-ion linear charger 500 mA with two status outputs, SOT-23-6",
                "battery charger li-ion lipo lithium tp4057 4.2v sot-23-6",
                SOT23_6,
                "L 4:VCC:w 6:PROG:p | R 3:BAT:W 1:~CHRG:c 5:~STDBY:c | B 2:GND:w",
            ),
            Part(
                "TP4054",
                "Single-cell Li-ion linear charger 500 mA, SOT-23-5",
                "battery charger li-ion lipo lithium tp4054 ltc4054 4.2v sot-23-5",
                SOT23_5,
                "L 4:VCC:w 5:PROG:p | R 3:BAT:W 1:~CHRG:c | B 2:GND:w",
            ),
            Part(
                "LTC4054-4.2",
                "Single-cell Li-ion linear charger 800 mA, SOT-23-5",
                "battery charger li-ion lipo lithium ltc4054 tp4054 4.2v sot-23-5",
                SOT23_5,
                "L 4:VCC:w 5:PROG:p | R 3:BAT:W 1:~CHRG:c | B 2:GND:w",
            ),
            Part(
                "MCP73871",
                "Single-cell Li-ion charger with power path, USB or adapter input, QFN-20",
                "battery charger li-ion lipo lithium power path load sharing mcp73871 usb qfn-20",
                "Package_DFN_QFN:QFN-20-1EP_4x4mm_P0.5mm_EP2.5x2.5mm",
                "L 18:IN:w 19:IN:w 2:VPCC:i 3:SEL:i 4:PROG2:i 17:CE:i 9:~TE:i - 13:PROG1:p 12:PROG3:p | \
                 R 1:OUT:W 20:OUT:W - 14:VBAT:b 15:VBAT:b 16:VBAT_SENSE:i 5:THERM:p - 8:STAT1/LBO:c 7:STAT2:c 6:~PG:c | \
                 B 10:VSS:w 11:VSS:w 21:EP:w",
            ),
            Part(
                "BQ24072",
                "Single-cell Li-ion charger 1.5 A with power path, USB or adapter input, VQFN-16",
                "battery charger li-ion lipo lithium power path load sharing bq24072 bq24074 bq24075 usb vqfn-16",
                QFN16,
                "L 13:IN:w 6:EN1:i 5:EN2:i 4:~CE:i 15:TD:i - 12:ILIM:p 16:ISET:p 14:TMR:p | \
                 R 10:OUT:W 11:OUT:W - 2:BAT:b 3:BAT:b 1:TS:p - 7:~PGOOD:c 9:~CHG:c | B 8:VSS:w 17:EP:w",
            ),
            Part(
                "BQ27441-G1",
                "Single-cell Li-ion fuel gauge with I2C and external shunt, SON-12",
                "battery fuel gauge li-ion lipo lithium state of charge bq27441 i2c son-12",
                "",
                "L 6:BAT:w 8:SRP:i 7:SRN:i 10:BIN:i | R 2:SCL:i 1:SDA:b 12:GPOUT:c | T 5:VDD:W | B 3:VSS:w 13:EP:w | N 4 9 11",
            ),
        ],
    )
}

fn switches() -> Vec<Symbol> {
    let mut v = Vec::new();
    // Load switches with controlled rise and output discharge, all with the same pads.
    for (name, what, enable) in [
        ("TPS22917", "1 to 5.5 V, 2 A", "ON"),
        ("TPS22918", "1 to 5.5 V, 2 A", "ON"),
        ("TPS22810", "2.7 to 18 V, 2 A", "EN/UVLO"),
    ] {
        v.push(
            ic(
                name,
                CAT,
                &format!("Load switch {what}, adjustable rise time and discharge, SOT-23-6"),
                &format!("load switch high-side power switch {0} {0}dbv sot-23-6", name.to_lowercase()),
                &format!("L 1:VIN:w 3:{enable}:i 4:CT:p | R 6:VOUT:W 5:QOD:p | B 2:GND:w"),
            )
            .with_fp(SOT23_6),
        );
    }
    for (name, what, flag, enable, extra) in [
        ("TPS2051C", "500 mA, enable active high", "~FLT", "EN", "tps2051 tps2051cdbv"),
        ("AP2161W", "1 A, enable active low", "~FLG", "~EN", "ap2161 ap2171 diodes"),
    ] {
        v.push(
            ic(
                name,
                CAT,
                &format!("USB power switch {what}, current limit and fault output, SOT-23-5"),
                &format!("load switch usb power distribution current limit high-side {} {extra} sot-23-5", name.to_lowercase()),
                &format!("L 5:IN:w 4:{enable}:i | R 1:OUT:W 3:{flag}:c | B 2:GND:w"),
            )
            .with_fp(SOT23_5),
        );
    }
    v.extend(build(
        CAT,
        &[
            Part(
                "TPS2592",
                "Electronic fuse 4.5 to 18 V, 5 A, adjustable current limit and slew rate, VSON-10",
                "efuse electronic fuse hot swap inrush current limit tps2592 tps25923 tps25924 vson-10",
                "",
                "L 3:VIN:w 4:VIN:w 5:VIN:w 2:EN/UVLO:i 1:DV/DT:p | R 6:OUT:W 7:OUT:W 8:OUT:W 9:BFET:p 10:ILIM:p | B 11:GND:w",
            ),
            Part(
                "LM66100",
                "Ideal diode 1.5 to 5.5 V, 1.5 A, input selection with two of them, SC-70-6",
                "ideal diode power path or-ing reverse polarity load switch lm66100 lm66100dck sc-70-6",
                SOT363,
                "L 1:VIN:w 3:~CE:i | R 6:VOUT:W 5:ST:c | B 2:GND:w | N 4",
            ),
            Part(
                "LM74700",
                "Ideal diode controller 3.2 to 65 V for an external N-channel MOSFET, SOT-23-6",
                "ideal diode controller reverse polarity battery automotive lm74700 lm74700-q1 sot-23-6",
                SOT23_6,
                "L 6:ANODE:w 3:EN:i 1:VCAP:p | R 4:CATHODE:i 5:GATE:o | B 2:GND:w",
            ),
            Part(
                "LTC4412",
                "Ideal diode controller 2.5 to 28 V for an external P-channel MOSFET, SOT-23-6",
                "ideal diode controller power path or-ing battery ltc4412 sot-23-6",
                SOT23_6,
                "L 1:VIN:w 3:CTL:i | R 5:GATE:o 6:SENSE:i 4:STAT:c | B 2:GND:w",
            ),
            Part(
                "LM5050-1",
                "High-side OR-ing controller 5 to 75 V for an external N-channel MOSFET, SOT-23-6",
                "ideal diode controller or-ing redundant supply lm5050 lm5050-1 sot-23-6",
                SOT23_6,
                "L 1:VS:w 4:IN:i 3:OFF:i | R 5:GATE:o 6:OUT:i | B 2:GND:w",
            ),
            Part(
                "MAX40200",
                "Ideal diode 1.5 to 5.5 V, 1 A, with enable, SOT-23-5",
                "ideal diode power path or-ing max40200 max40200auk sot-23-5",
                SOT23_5,
                "L 1:VDD:w 3:EN:i | R 5:OUT:W | B 2:GND:w | N 4",
            ),
        ],
    ));
    v
}

fn protection() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "USBLC6-4SC6",
                "Static-electricity protection for four data lines and their supply, SOT-23-6",
                "esd protection tvs usb ethernet usblc6 usblc6-4 rail clamp sot-23-6",
                SOT23_6,
                "L 1:IO1:p 3:IO2:p | R 4:IO3:p 6:IO4:p | T 5:VBUS:p | B 2:GND:w",
            ),
            Part(
                "SRV05-4",
                "Low-capacitance static-electricity protection for four data lines and their supply, SOT-23-6",
                "esd protection tvs usb hdmi ethernet srv05 srv05-4 rail clamp sot-23-6",
                SOT23_6,
                "L 1:IO1:p 3:IO2:p | R 4:IO3:p 6:IO4:p | T 5:VP:p | B 2:VN:p",
            ),
            Part(
                "PRTR5V0U2X",
                "Ultra-low-capacitance static-electricity protection for two data lines, SOT-143",
                "esd protection tvs usb prtr5v0u2x rail clamp nexperia sot-143",
                SOT143,
                "L 2:IO1:p | R 3:IO2:p | T 4:VCC:p | B 1:GND:w",
            ),
            Part(
                "SP0503BAHT",
                "Static-electricity protection for three lines, common anode, SOT-143",
                "esd protection tvs diode array sp0503 sp0503baht littelfuse sot-143",
                SOT143,
                "L 2:K:p 3:K:p 4:K:p | B 1:A:p",
            ),
            Part(
                "NUP2105L",
                "Protection of a CAN bus pair, 24 V bidirectional, SOT-23",
                "esd protection tvs can bus nup2105 nup2105l automotive sot-23",
                SOT23,
                "L 1:CANH:p | R 2:CANL:p | B 3:GND:p",
            ),
            Part(
                "SM712",
                "Protection of an RS-485 pair, -7 to +12 V, SOT-23",
                "esd protection tvs rs-485 rs485 rs-422 sm712 semtech sot-23",
                SOT23,
                "L 1:A:p | R 2:B:p | B 3:GND:p",
            ),
            Part(
                "TPD4E05U06",
                "Static-electricity protection for two fast differential pairs, 0.5 pF, USON-10",
                "esd protection tvs usb 3 hdmi displayport tpd4e05u06 tpd4e05u06dqa uson-10",
                "",
                "L 1:D1+:p 2:D1-:p 4:D2+:p 5:D2-:p | R 10:NC:p 9:NC:p 7:NC:p 6:NC:p | B 3:GND:w 8:GND:w",
            ),
        ],
    )
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = batteries();
    v.extend(switches());
    v.extend(supervisors());
    v.extend(references());
    v.extend(protection());
    v
}

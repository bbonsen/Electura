//! Analog ICs: op-amps and comparators (drawn as triangles, multi-unit where the device has
//! several amplifiers), timers, converters.

use crate::builder::*;
use electura_core::{Fill, PinType, Symbol};

const CAT: &str = "Analog";

const SOT23_5: &str = "Package_TO_SOT_SMD:SOT-23-5";

/// One amplifier in the current unit: non-inverting input top-left, inverting input bottom-left,
/// output on the right.
fn amp_unit(s: Sym, plus: &str, minus: &str, out: &str, out_kind: PinType) -> Sym {
    s.poly(&[(-20.0, -20.0), (-20.0, 20.0), (20.0, 0.0)], Fill::Body)
        .pin(plus, "+", -30.0, -10.0, Right, IN)
        .pin(minus, "-", -30.0, 10.0, Right, IN)
        .pin(out, "OUT", 30.0, 0.0, Left, out_kind)
        .plus(-14.0, -10.0, 2.5)
        .minus(-14.0, 10.0, 2.5)
}

/// Supply unit of a multi-unit device: a small box with the positive rail on top.
pub(crate) fn supply_unit(s: Sym, pos: (&str, &str), neg: (&str, &str)) -> Sym {
    s.rect(-10.0, -10.0, 20.0, 20.0, Fill::Body)
        .pin(pos.0, pos.1, 0.0, -20.0, Down, PWR)
        .pin(neg.0, neg.1, 0.0, 20.0, Up, PWR)
        .text(0.0, -2.0, pos.1, 4.0, "middle")
        .text(0.0, 6.5, neg.1, 4.0, "middle")
}

/// Supply unit for symbols that show their pin names: the names label the pins, so the box
/// carries no text of its own.
pub(crate) fn supply_unit_named(s: Sym, pos: (&str, &str), neg: (&str, &str)) -> Sym {
    s.rect(-10.0, -20.0, 20.0, 40.0, Fill::Body)
        .pin(pos.0, pos.1, 0.0, -30.0, Down, PWR)
        .pin(neg.0, neg.1, 0.0, 30.0, Up, PWR)
}

fn amp_keywords(comparator: bool, extra: &str) -> String {
    if comparator {
        format!("comparator analog open collector {extra}")
    } else {
        format!("opamp op-amp operational amplifier analog {extra}")
    }
}

/// Multi-unit amplifier: `amps` are (+, -, out) pad numbers per unit, the supply pins go into
/// their own last unit.
pub(crate) fn multi_amp(
    name: &str,
    description: &str,
    extra_keywords: &str,
    comparator: bool,
    amps: &[[&str; 3]],
    supply: (&str, &str),
) -> Symbol {
    let out_kind = if comparator { OC } else { OUT };
    let mut s = Sym::new(name, "U", CAT, description, &amp_keywords(comparator, extra_keywords))
        .value(name)
        .hide_names()
        .units(amps.len() as u32 + 1);
    for (i, [plus, minus, out]) in amps.iter().enumerate() {
        s = amp_unit(s.unit(i as u32 + 1), plus, minus, out, out_kind);
    }
    supply_unit(s.unit(amps.len() as u32 + 1), (supply.0, "V+"), (supply.1, "V-")).done()
}

const DUAL: [[&str; 3]; 2] = [["3", "2", "1"], ["5", "6", "7"]];
const QUAD: [[&str; 3]; 4] = [["3", "2", "1"], ["5", "6", "7"], ["10", "9", "8"], ["12", "13", "14"]];

/// Standard dual op-amp pinout (8 pins: V+ 8, V- 4).
pub(crate) fn dual(name: &str, description: &str, extra_keywords: &str, comparator: bool) -> Symbol {
    multi_amp(name, description, extra_keywords, comparator, &DUAL, ("8", "4"))
}

/// Standard quad op-amp pinout (14 pins: V+ 4, V- 11).
pub(crate) fn quad(name: &str, description: &str, extra_keywords: &str) -> Symbol {
    multi_amp(name, description, extra_keywords, false, &QUAD, ("4", "11"))
}

/// Single amplifier with its supply pins on the triangle; `pins` = (+, -, out, V+, V-).
pub(crate) fn single(name: &str, description: &str, extra_keywords: &str, pins: [&str; 5], footprint: &str) -> Symbol {
    let s = Sym::new(name, "U", CAT, description, &amp_keywords(false, extra_keywords)).value(name).hide_names();
    let s = amp_unit(s, pins[0], pins[1], pins[2], OUT)
        .pin(pins[3], "V+", 0.0, -20.0, Down, PWR)
        .pin(pins[4], "V-", 0.0, 20.0, Up, PWR);
    if footprint.is_empty() {
        s.done()
    } else {
        s.fp(footprint).done()
    }
}

/// Single comparator with its supply pins on the triangle; `pins` as in [`single`], `out` the kind
/// of its output.
pub(crate) fn single_comparator(name: &str, description: &str, extra_keywords: &str, pins: [&str; 5], out: PinType, footprint: &str) -> Symbol {
    let keywords = format!("comparator analog {extra_keywords}");
    let s = Sym::new(name, "U", CAT, description, &keywords).value(name).hide_names();
    amp_unit(s, pins[0], pins[1], pins[2], out)
        .pin(pins[3], "V+", 0.0, -20.0, Down, PWR)
        .pin(pins[4], "V-", 0.0, 20.0, Up, PWR)
        .fp(footprint)
        .done()
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = Vec::new();

    // ---- generic amplifiers ------------------------------------------------------------------
    v.push(
        single(
            "OpAmp_SOT-23-5_Out1",
            "Single op-amp, SOT-23-5 with the output on pin 1 (1 OUT, 2 V-, 3 IN+, 4 IN-, 5 V+), e.g. MCP6001, TLV271, OPA333",
            "generic single sot-23-5 rail-to-rail",
            ["3", "4", "1", "5", "2"],
            SOT23_5,
        )
        .with_value("OpAmp"),
    );
    v.push(
        single(
            "OpAmp_SOT-23-5_Out4",
            "Single op-amp, SOT-23-5 with the output on pin 4 (1 IN+, 2 V-, 3 IN-, 4 OUT, 5 V+), e.g. LMV321, MCP6001U",
            "generic single sot-23-5",
            ["1", "3", "4", "5", "2"],
            SOT23_5,
        )
        .with_value("OpAmp"),
    );
    v.push(
        single(
            "OpAmp_Single_8Pin",
            "Single op-amp, standard 8-pin pinout (2 IN-, 3 IN+, 4 V-, 6 OUT, 7 V+); pins 1, 5 and 8 depend on the part and are not included",
            "generic single dip-8 soic-8",
            ["3", "2", "6", "7", "4"],
            "",
        )
        .with_value("OpAmp"),
    );
    v.push(dual("OpAmp_Dual", "Dual op-amp, standard 8-pin pinout (1 OUT A, 2 -A, 3 +A, 4 V-, 5 +B, 6 -B, 7 OUT B, 8 V+)", "generic dual", false).with_value("OpAmp"));
    v.push(quad("OpAmp_Quad", "Quad op-amp, standard 14-pin pinout (V+ 4, V- 11)", "generic quad").with_value("OpAmp"));

    // ---- op-amps -----------------------------------------------------------------------------
    v.push(single("MCP6001", "Single rail-to-rail op-amp 1 MHz, SOT-23-5 (MCP6001-OT)", "mcp6001 single rail-to-rail cmos", ["3", "4", "1", "5", "2"], SOT23_5));
    v.push(single("LMV321", "Single low-voltage rail-to-rail output op-amp, SOT-23-5", "lmv321 single low voltage", ["1", "3", "4", "5", "2"], SOT23_5));
    v.push(dual("LM358", "Dual single-supply op-amp", "lm358 dual single supply", false));
    v.push(dual("LM2904", "Dual single-supply op-amp, extended temperature", "lm2904 dual single supply", false));
    v.push(dual("LMV358", "Dual low-voltage rail-to-rail output op-amp", "lmv358 dual low voltage", false));
    v.push(dual("MCP6002", "Dual rail-to-rail op-amp 1 MHz", "mcp6002 dual rail-to-rail cmos", false));
    v.push(dual("TL072", "Dual low-noise JFET-input op-amp", "tl072 dual jfet audio low noise", false));
    v.push(dual("TL082", "Dual JFET-input op-amp", "tl082 dual jfet", false));
    v.push(dual("NE5532", "Dual low-noise audio op-amp", "ne5532 dual audio low noise", false));
    v.push(quad("LM324", "Quad single-supply op-amp", "lm324 quad single supply"));
    v.push(quad("TL074", "Quad low-noise JFET-input op-amp", "tl074 quad jfet audio low noise"));
    v.push(quad("TL084", "Quad JFET-input op-amp", "tl084 quad jfet"));
    v.push(quad("MCP6004", "Quad rail-to-rail op-amp 1 MHz", "mcp6004 quad rail-to-rail cmos"));

    // ---- comparators -------------------------------------------------------------------------
    v.push(dual("LM393", "Dual comparator, open-collector outputs", "lm393 dual", true));
    v.push(dual("LM2903", "Dual comparator, open-collector outputs, extended temperature", "lm2903 dual", true));
    v.push(multi_amp(
        "LM339",
        "Quad comparator, open-collector outputs",
        "lm339 quad",
        true,
        // Unit order as in the KiCad library: outputs 2, 1, 13, 14.
        &[["5", "4", "2"], ["7", "6", "1"], ["11", "10", "13"], ["9", "8", "14"]],
        ("3", "12"),
    ));

    v.extend(build(
        CAT,
        &[
            Part(
                "LM741",
                "Single op-amp with offset null",
                "opamp op-amp operational amplifier lm741 ua741 single",
                "",
                "L 3:IN+:i 2:IN-:i - 1:NULL:i 5:NULL:i | R 6:OUT:o | T 7:V+:w | B 4:V-:w | N 8",
            ),
            Part(
                "TL071",
                "Single low-noise JFET-input op-amp with offset null",
                "opamp op-amp operational amplifier tl071 single jfet audio",
                "",
                "L 3:IN+:i 2:IN-:i - 1:NULL:i 5:NULL:i | R 6:OUT:o | T 7:V+:w | B 4:V-:w | N 8",
            ),
            Part(
                "TL081",
                "Single JFET-input op-amp with offset null",
                "opamp op-amp operational amplifier tl081 single jfet",
                "",
                "L 3:IN+:i 2:IN-:i - 1:NULL:i 5:NULL:i | R 6:OUT:o | T 7:V+:w | B 4:V-:w | N 8",
            ),
            Part(
                "NE5534",
                "Single low-noise audio op-amp with balance and compensation pins",
                "opamp op-amp operational amplifier ne5534 single audio low noise",
                "",
                "L 3:IN+:i 2:IN-:i - 1:BAL:i 8:COMP/BAL:i 5:COMP:i | R 6:OUT:o | T 7:V+:w | B 4:V-:w",
            ),
            Part(
                "LM386",
                "Low-voltage audio power amplifier",
                "audio amplifier power lm386 speaker",
                "",
                "L 3:IN+:i 2:IN-:i - 1:GAIN:p 8:GAIN:p 7:BYPASS:p | R 5:OUT:o | T 6:VS:w | B 4:GND:w",
            ),
            Part(
                "LM311",
                "Single comparator with strobe, open-collector output",
                "comparator lm311 single strobe open collector",
                "",
                "L 2:IN+:i 3:IN-:i - 5:BAL:i 6:BAL/STRB:i | R 7:OUT:c 1:GND:p | T 8:V+:w | B 4:V-:w",
            ),
            Part(
                "NE555",
                "555 timer",
                "timer 555 ne555 lm555 oscillator astable monostable pwm",
                "",
                "L 2:TRIG:i 6:THR:i - 4:~RESET:i 5:CV:p | R 3:OUT:o - 7:DIS:c | T 8:VCC:w | B 1:GND:w",
            ),
            Part(
                "INA219",
                "I2C current and power monitor, 26 V bus, SOIC-8",
                "current sense power monitor i2c ina219 shunt high side",
                "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm",
                "L 8:IN+:i 7:IN-:i - 2:A0:i 1:A1:i | R 3:SDA:b 4:SCL:i | T 5:VS:w | B 6:GND:w",
            ),
            Part(
                "INA219_SOT-23-8",
                "I2C current and power monitor, 26 V bus, SOT-23-8",
                "current sense power monitor i2c ina219 shunt high side sot-23-8",
                "Package_TO_SOT_SMD:SOT-23-8",
                "L 1:IN+:i 2:IN-:i - 7:A0:i 8:A1:i | R 6:SDA:b 5:SCL:i | T 4:VS:w | B 3:GND:w",
            ),
            Part(
                "ACS712",
                "Hall-effect current sensor, isolated, analog output, SOIC-8",
                "current sensor hall acs712 isolated 5a 20a 30a",
                "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm",
                "L 1:IP+:p 2:IP+:p - 3:IP-:p 4:IP-:p | R 7:VIOUT:o 6:FILTER:p | T 8:VCC:w | B 5:GND:w",
            ),
            Part(
                "MCP3008",
                "8-channel 10-bit ADC, SPI",
                "adc analog digital converter spi mcp3008 10-bit 8 channel",
                "",
                "L 1:CH0:i 2:CH1:i 3:CH2:i 4:CH3:i 5:CH4:i 6:CH5:i 7:CH6:i 8:CH7:i | \
                 R 13:CLK:i 11:DIN:i 12:DOUT:o 10:~CS/SHDN:i | T 16:VDD:w 15:VREF:p | B 14:AGND:w 9:DGND:w",
            ),
            Part(
                "MCP3208",
                "8-channel 12-bit ADC, SPI",
                "adc analog digital converter spi mcp3208 12-bit 8 channel",
                "",
                "L 1:CH0:i 2:CH1:i 3:CH2:i 4:CH3:i 5:CH4:i 6:CH5:i 7:CH6:i 8:CH7:i | \
                 R 13:CLK:i 11:DIN:i 12:DOUT:o 10:~CS/SHDN:i | T 16:VDD:w 15:VREF:p | B 14:AGND:w 9:DGND:w",
            ),
            Part(
                "ADS1115",
                "4-channel 16-bit ADC with PGA, I2C, MSOP-10",
                "adc analog digital converter i2c ads1115 16-bit pga",
                "Package_SO:TSSOP-10_3x3mm_P0.5mm",
                "L 4:AIN0:i 5:AIN1:i 6:AIN2:i 7:AIN3:i | R 9:SDA:b 10:SCL:i 1:ADDR:i 2:ALERT/RDY:c | T 8:VDD:w | B 3:GND:w",
            ),
            Part(
                "HX711",
                "24-bit ADC for load cells and bridge sensors, SOP-16",
                "adc load cell weigh scale bridge hx711 24-bit strain gauge",
                "Package_SO:SOIC-16_3.9x9.9mm_P1.27mm",
                "L 8:INA+:i 7:INA-:i - 10:INB+:i 9:INB-:i - 2:BASE:p 4:VFB:i 6:VBG:p | \
                 R 11:PD_SCK:i 12:DOUT:o - 15:RATE:i 14:XI:p 13:XO:p | T 1:VSUP:w 16:DVDD:w 3:AVDD:w | B 5:AGND:w",
            ),
            Part(
                "MCP4725",
                "12-bit DAC with EEPROM, I2C, SOT-23-6",
                "dac digital analog converter i2c mcp4725 12-bit",
                "Package_TO_SOT_SMD:SOT-23-6",
                "L 4:SDA:b 5:SCL:i 6:A0:i | R 1:VOUT:o | T 3:VDD:w | B 2:VSS:w",
            ),
            Part(
                "MCP4921",
                "12-bit DAC, SPI, external reference",
                "dac digital analog converter spi mcp4921 12-bit",
                "",
                "L 2:~CS:i 3:SCK:i 4:SDI:i 5:~LDAC:i | R 8:VOUT:o 6:VREF:p | T 1:VDD:w | B 7:VSS:w",
            ),
            Part(
                "MCP4822",
                "Dual 12-bit DAC, SPI, internal reference",
                "dac digital analog converter spi mcp4822 12-bit dual",
                "",
                "L 2:~CS:i 3:SCK:i 4:SDI:i 5:~LDAC:i | R 8:VOUTA:o 6:VOUTB:o | T 1:VDD:w | B 7:VSS:w",
            ),
            Part(
                "PCF8591",
                "8-bit ADC (4 channels) and DAC, I2C",
                "adc dac i2c pcf8591 8-bit analog",
                "",
                "L 1:AIN0:i 2:AIN1:i 3:AIN2:i 4:AIN3:i - 5:A0:i 6:A1:i 7:A2:i | \
                 R 9:SDA:b 10:SCL:i - 15:AOUT:o 14:VREF:p - 11:OSC:b 12:EXT:i | T 16:VDD:w | B 8:VSS:w 13:AGND:w",
            ),
        ],
    ));
    v
}

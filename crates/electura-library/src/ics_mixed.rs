//! More analog and mixed-signal parts: op-amps, comparators, instrumentation and current-sense
//! amplifiers, converters, digital potentiometers, clocks and audio.

use crate::builder::*;
use crate::ics_analog::{dual, multi_amp, quad, single, single_comparator};
use electura_core::Symbol;

const CAT: &str = "Analog";

const SOT23_5: &str = "Package_TO_SOT_SMD:SOT-23-5";
const SOT23_6: &str = "Package_TO_SOT_SMD:SOT-23-6";
const SC70_5: &str = "Package_TO_SOT_SMD:SOT-353_SC-70-5";
const SC70_6: &str = "Package_TO_SOT_SMD:SOT-363_SC-70-6";
const SOIC8: &str = "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm";
const SOIC14: &str = "Package_SO:SOIC-14_3.9x8.7mm_P1.27mm";
const SOIC16: &str = "Package_SO:SOIC-16_3.9x9.9mm_P1.27mm";
const MSOP8: &str = "Package_SO:MSOP-8_3x3mm_P0.65mm";
const MSOP10: &str = "Package_SO:MSOP-10_3x3mm_P0.5mm";
const TSSOP16: &str = "Package_SO:TSSOP-16_4.4x5mm_P0.65mm";
const TSSOP20: &str = "Package_SO:TSSOP-20_4.4x6.5mm_P0.65mm";
const TSSOP24: &str = "Package_SO:TSSOP-24_4.4x7.8mm_P0.65mm";
const DIP8: &str = "Package_DIP:DIP-8_W7.62mm";
const DIP14: &str = "Package_DIP:DIP-14_W7.62mm";

/// The two ways the five pads of a single op-amp in SOT-23-5 are numbered, as (+, -, out, V+, V-).
const OUT1: [&str; 5] = ["3", "4", "1", "5", "2"];
const OUT4: [&str; 5] = ["1", "3", "4", "5", "2"];

const SINGLES: &[(&str, &str, &str, [&str; 5], &str)] = &[
    ("LM321", "Single single-supply op-amp, 32 V, SOT-23-5", "lm321 lm358", OUT4, SOT23_5),
    ("TLV9001", "Single rail-to-rail op-amp 1 MHz, SC-70-5", "tlv9001 tlv9001idck rail-to-rail cmos sc-70-5", OUT4, SC70_5),
    ("TLV9061", "Single rail-to-rail op-amp 10 MHz, SOT-23-5", "tlv9061 tlv9061idbv rail-to-rail cmos", OUT1, SOT23_5),
    ("TLV2371", "Single rail-to-rail op-amp 3 MHz, 16 V, SOT-23-5", "tlv2371 tlv271 rail-to-rail", OUT1, SOT23_5),
    ("MCP601", "Single op-amp 2.8 MHz, rail-to-rail output, SOT-23-5", "mcp601 cmos", OUT1, SOT23_5),
    ("MCP6401", "Single rail-to-rail op-amp 1 MHz, 45 uA, SOT-23-5", "mcp6401 rail-to-rail low power cmos", OUT1, SOT23_5),
    ("MCP6L01", "Single rail-to-rail op-amp 1 MHz, low cost, SOT-23-5", "mcp6l01 rail-to-rail cmos", OUT1, SOT23_5),
    ("TSV911", "Single rail-to-rail op-amp 8 MHz, SOT-23-5", "tsv911 st rail-to-rail", OUT1, SOT23_5),
    ("OPA333", "Single zero-drift op-amp, 17 uA, SOT-23-5", "opa333 opa333aidbv zero-drift chopper precision", OUT1, SOT23_5),
    ("OPA188", "Single zero-drift op-amp, 36 V, SOT-23-5", "opa188 zero-drift chopper precision", OUT1, SOT23_5),
    ("OPA340", "Single rail-to-rail op-amp 5.5 MHz, SOT-23-5", "opa340 rail-to-rail", OUT1, SOT23_5),
    ("OPA365", "Single rail-to-rail op-amp 50 MHz, SOT-23-5", "opa365 rail-to-rail fast low noise", OUT1, SOT23_5),
    ("AD8603", "Single precision micropower op-amp, rail-to-rail, SOT-23-5", "ad8603 tsot precision low power", OUT1, SOT23_5),
];

const DUALS: &[(&str, &str, &str)] = &[
    ("OPA2134", "Dual low-distortion audio op-amp, FET input", "opa2134 audio jfet burr-brown"),
    ("OPA2604", "Dual low-distortion audio op-amp, FET input, 48 V", "opa2604 audio jfet burr-brown"),
    ("OPA1612", "Dual ultra-low-noise audio op-amp, SOIC-8", "opa1612 audio low noise"),
    ("OPA1678", "Dual low-distortion audio op-amp, CMOS input", "opa1678 audio low noise"),
    ("LM4562", "Dual ultra-low-distortion audio op-amp", "lm4562 lme49720 audio low noise"),
    ("LM833", "Dual low-noise audio op-amp", "lm833 audio low noise"),
    ("RC4558", "Dual general-purpose op-amp", "rc4558 jrc4558 njm4558 audio guitar"),
    ("NJM4558", "Dual general-purpose op-amp", "njm4558 jrc4558 rc4558 audio guitar"),
    ("MC33078", "Dual low-noise op-amp 16 MHz", "mc33078 audio low noise"),
    ("TL062", "Dual low-power JFET-input op-amp", "tl062 jfet low power"),
    ("OPA2277", "Dual precision op-amp, 10 uV offset", "opa2277 precision low drift"),
    ("OPA2333", "Dual zero-drift op-amp, 17 uA, SOIC-8", "opa2333 zero-drift chopper precision"),
    ("OPA2340", "Dual rail-to-rail op-amp 5.5 MHz", "opa2340 rail-to-rail"),
    ("OPA2376", "Dual low-noise precision op-amp 5.5 MHz, SOIC-8", "opa2376 precision low noise rail-to-rail"),
    ("TLV2372", "Dual rail-to-rail op-amp 3 MHz, 16 V", "tlv2372 tlv272 rail-to-rail"),
    ("TLV9002", "Dual rail-to-rail op-amp 1 MHz", "tlv9002 rail-to-rail cmos"),
    ("TLV9062", "Dual rail-to-rail op-amp 10 MHz", "tlv9062 rail-to-rail cmos"),
    ("TLC272", "Dual CMOS op-amp, single supply", "tlc272 cmos"),
    ("TS912", "Dual rail-to-rail CMOS op-amp, 16 V", "ts912 rail-to-rail cmos"),
    ("TSV912", "Dual rail-to-rail op-amp 8 MHz", "tsv912 rail-to-rail st"),
    ("LMC6482", "Dual rail-to-rail CMOS op-amp", "lmc6482 rail-to-rail cmos"),
    ("MCP602", "Dual op-amp 2.8 MHz, rail-to-rail output", "mcp602 cmos"),
    ("MCP6022", "Dual rail-to-rail op-amp 10 MHz", "mcp6022 rail-to-rail cmos"),
    ("AD8606", "Dual precision low-noise op-amp 10 MHz, rail-to-rail", "ad8606 precision low noise rail-to-rail"),
];

const QUADS: &[(&str, &str, &str)] = &[
    ("LM2902", "Quad single-supply op-amp, extended temperature", "lm2902 lm324"),
    ("LMV324", "Quad low-voltage rail-to-rail output op-amp", "lmv324 low voltage"),
    ("TL064", "Quad low-power JFET-input op-amp", "tl064 jfet low power"),
    ("OPA4134", "Quad low-distortion audio op-amp, FET input", "opa4134 audio jfet burr-brown"),
    ("OPA4340", "Quad rail-to-rail op-amp 5.5 MHz", "opa4340 rail-to-rail"),
    ("TLC274", "Quad CMOS op-amp, single supply", "tlc274 cmos"),
    ("LMC6484", "Quad rail-to-rail CMOS op-amp", "lmc6484 rail-to-rail cmos"),
    ("TLV9064", "Quad rail-to-rail op-amp 10 MHz", "tlv9064 tlv9004 rail-to-rail cmos"),
    ("TSV914", "Quad rail-to-rail op-amp 8 MHz", "tsv914 rail-to-rail st"),
    ("MCP604", "Quad op-amp 2.8 MHz, rail-to-rail output", "mcp604 cmos"),
    ("MC33079", "Quad low-noise op-amp 16 MHz", "mc33079 audio low noise"),
];

fn amplifiers() -> Vec<Symbol> {
    let mut v = Vec::new();
    for (name, description, keywords, pins, footprint) in SINGLES {
        v.push(single(name, description, &format!("single {keywords}"), *pins, footprint));
    }
    for (name, description, keywords) in DUALS {
        v.push(dual(name, description, &format!("dual {keywords}"), false).with_fp(SOIC8));
    }
    for (name, description, keywords) in QUADS {
        v.push(quad(name, description, &format!("quad {keywords}")).with_fp(SOIC14));
    }
    // Singles with eight pins: what pins 1, 5 and 8 do differs.
    for (name, description, keywords, extra) in [
        ("OPA134", "Single low-distortion audio op-amp, FET input, with offset trim", "opa134 audio jfet burr-brown", "1:TRIM:i 8:TRIM:i | N 5"),
        ("OP07", "Single precision op-amp, low offset, with offset trim", "op07 op77 precision low drift", "1:TRIM:i 8:TRIM:i | N 5"),
        ("OP27", "Single low-noise precision op-amp, with offset trim", "op27 op37 precision low noise", "1:TRIM:i 8:TRIM:i | N 5"),
        ("CA3140", "Single MOSFET-input op-amp 4.5 MHz, with offset null and strobe", "ca3140 mosfet single supply", "1:NULL:i 5:NULL:i 8:STRB:i"),
    ] {
        v.push(
            ic(
                name,
                CAT,
                description,
                &format!("opamp op-amp operational amplifier analog single {keywords}"),
                &format!("R 6:OUT:o | T 7:V+:w | B 4:V-:w | L 3:IN+:i 2:IN-:i - {extra}"),
            )
            .with_fp(SOIC8),
        );
    }

    // ---- comparators --------------------------------------------------------------------------
    v.push(single_comparator(
        "LMV331",
        "Single low-voltage comparator, open-collector output, SOT-23-5",
        "lmv331 single open collector sot-23-5",
        OUT4,
        OC,
        SOT23_5,
    ));
    v.push(single_comparator(
        "TL331",
        "Single comparator, open-collector output, 36 V, SOT-23-5",
        "tl331 single open collector lm393 sot-23-5",
        ["3", "1", "4", "5", "2"],
        OC,
        SOT23_5,
    ));
    v.push(single_comparator(
        "MCP6561",
        "Single rail-to-rail comparator 47 ns, push-pull output, SOT-23-5",
        "mcp6561 single push-pull fast sot-23-5",
        OUT1,
        OUT,
        SOT23_5,
    ));
    v.push(single_comparator(
        "TLV7031",
        "Single nanopower comparator, push-pull output, SOT-23-5",
        "tlv7031 single push-pull low power sot-23-5",
        OUT1,
        OUT,
        SOT23_5,
    ));
    v.push(dual("LMV393", "Dual low-voltage comparator, open-collector outputs", "lmv393 dual low voltage", true).with_fp(SOIC8));
    for (name, description, keywords) in [
        ("LM2901", "Quad comparator, open-collector outputs, extended temperature", "lm2901 lm339 quad"),
        ("LMV339", "Quad low-voltage comparator, open-collector outputs", "lmv339 quad low voltage"),
    ] {
        v.push(
            multi_amp(
                name,
                description,
                keywords,
                true,
                // Unit order as in the KiCad library: outputs 2, 1, 13, 14.
                &[["5", "4", "2"], ["7", "6", "1"], ["11", "10", "13"], ["9", "8", "14"]],
                ("3", "12"),
            )
            .with_fp(SOIC14),
        );
    }
    v
}

/// Instrumentation and current-sense amplifiers.
fn sensing() -> Vec<Symbol> {
    let mut v = Vec::new();
    for (name, description, keywords, footprint) in [
        ("INA128", "Instrumentation amplifier, gain set by one resistor, SOIC-8", "ina128 ina129 precision", SOIC8),
        ("INA129", "Instrumentation amplifier, gain set by one resistor (AD620 equation), SOIC-8", "ina129 ina128 precision", SOIC8),
        ("AD620", "Instrumentation amplifier, gain set by one resistor, SOIC-8 / DIP-8", "ad620 precision ecg", SOIC8),
        ("AD623", "Single-supply instrumentation amplifier, rail-to-rail output, SOIC-8", "ad623 single supply", SOIC8),
        ("INA333", "Zero-drift micropower instrumentation amplifier, MSOP-8", "ina333 zero-drift low power", MSOP8),
    ] {
        v.push(
            ic(
                name,
                CAT,
                description,
                &format!("instrumentation amplifier in-amp bridge sensor {keywords}"),
                "L 3:IN+:i 2:IN-:i - 1:RG:p 8:RG:p | R 6:OUT:o 5:REF:i | T 7:V+:w | B 4:V-:w",
            )
            .with_fp(footprint),
        );
    }
    for (name, description, keywords) in [
        ("INA180A1", "Current-sense amplifier, gain 20, -0.2 to 26 V, SOT-23-5 (A pinout)", "ina180 ina180a low side"),
        ("INA139", "High-side current-sense amplifier with current output, 2.7 to 40 V, SOT-23-5", "ina139 current output"),
        ("INA169", "High-side current-sense amplifier with current output, 2.7 to 60 V, SOT-23-5", "ina169 current output 60v"),
    ] {
        v.push(
            ic(
                name,
                CAT,
                description,
                &format!("current sense amplifier shunt high side {keywords} sot-23-5"),
                "L 3:IN+:i 4:IN-:i | R 1:OUT:o | T 5:V+:w | B 2:GND:w",
            )
            .with_fp(SOT23_5),
        );
    }
    v.extend(build(
        CAT,
        &[
            Part(
                "INA821",
                "Precision instrumentation amplifier, gain set by one resistor, SOIC-8",
                "instrumentation amplifier in-amp bridge sensor ina821 ina819 precision low noise",
                SOIC8,
                "L 4:IN+:i 1:IN-:i - 2:RG:p 3:RG:p | R 7:OUT:o 6:REF:i | T 8:V+:w | B 5:V-:w",
            ),
            Part(
                "INA181",
                "Bidirectional current-sense amplifier, -0.2 to 26 V, SOT-23-6",
                "current sense amplifier shunt high side low side bidirectional ina181 sot-23-6",
                SOT23_6,
                "L 3:IN+:i 4:IN-:i | R 1:OUT:o 5:REF:i | T 6:VS:w | B 2:GND:w",
            ),
            Part(
                "INA199",
                "Bidirectional current-sense amplifier, -0.3 to 26 V, zero-drift, SC-70-6",
                "current sense amplifier shunt high side low side bidirectional zero-drift ina199 ina199dck sc-70-6",
                SC70_6,
                "L 4:IN+:i 5:IN-:i | R 6:OUT:o 1:REF:i | T 3:V+:w | B 2:GND:w",
            ),
            Part(
                "INA240",
                "Current-sense amplifier for motor phases, rejects PWM edges, -4 to 80 V, SOIC-8",
                "current sense amplifier shunt inline motor pwm bidirectional ina240 ina240a1 soic-8",
                SOIC8,
                "L 8:IN+:i 1:IN-:i | R 5:OUT:o 7:REF1:i 3:REF2:i | T 6:VS:w | B 2:GND:w 4:GND:w",
            ),
            Part(
                "MAX4080",
                "High-side current-sense amplifier 4.5 to 76 V, SOIC-8",
                "current sense amplifier shunt high side max4080 76v soic-8",
                SOIC8,
                "L 1:RS+:i 8:RS-:i | R 5:OUT:o | T 2:VCC:w | B 4:GND:w | N 3 6 7",
            ),
            Part(
                "LT6106",
                "High-side current-sense amplifier 2.7 to 36 V, gain set by two resistors, SOT-23-5",
                "current sense amplifier shunt high side lt6106 sot-23-5",
                SOT23_5,
                "L 4:IN+:i 3:IN-:i | R 1:OUT:o | T 5:V+:w | B 2:V-:w",
            ),
            Part(
                "INA226",
                "I2C current, voltage and power monitor, 16-bit, 36 V bus, MSOP-10",
                "current sense power monitor i2c ina226 shunt high side 16-bit msop-10",
                MSOP10,
                "L 10:IN+:i 9:IN-:i 8:VBUS:i - 2:A0:i 1:A1:i | R 4:SDA:b 5:SCL:i 3:ALERT:c | T 6:VS:w | B 7:GND:w",
            ),
            Part(
                "INA228",
                "I2C current, voltage, power, energy and charge monitor, 20-bit, 85 V bus, MSOP-10",
                "current sense power energy charge monitor i2c ina228 shunt high side 20-bit 85v msop-10",
                MSOP10,
                "L 10:IN+:i 9:IN-:i 8:VBUS:i - 2:A0:i 1:A1:i | R 4:SDA:b 5:SCL:i 3:ALERT:c | T 6:VS:w | B 7:GND:w",
            ),
            Part(
                "INA3221",
                "I2C three-channel current and voltage monitor, 26 V bus, VQFN-16",
                "current sense power monitor i2c ina3221 shunt high side three channel vqfn-16",
                "",
                "L 12:IN+1:i 11:IN-1:i - 15:IN+2:i 14:IN-2:i - 2:IN+3:i 1:IN-3:i | \
                 R 7:SDA:b 6:SCL:i 5:A0:i - 9:CRITICAL:c 8:WARNING:c 13:TC:c 10:PV:c 16:VPU:p | T 4:VS:w | B 3:GND:w 17:EP:w",
            ),
            Part(
                "ACS723",
                "Hall-effect current sensor, isolated, selectable bandwidth, analog output, SOIC-8",
                "current sensor hall acs723 acs724 isolated soic-8",
                SOIC8,
                "L 1:IP+:p 2:IP+:p - 3:IP-:p 4:IP-:p | R 7:VIOUT:o 6:BW_SEL:i | T 8:VCC:w | B 5:GND:w",
            ),
        ],
    ));
    v
}

fn converters() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "MCP3201",
                "1-channel 12-bit ADC, SPI, SOIC-8 / DIP-8",
                "adc analog digital converter spi mcp3201 12-bit",
                SOIC8,
                "L 2:IN+:i 3:IN-:i | R 7:CLK:i 6:DOUT:t 5:~CS/SHDN:i | T 8:VDD:w 1:VREF:p | B 4:VSS:w",
            ),
            Part(
                "MCP3202",
                "2-channel 12-bit ADC, SPI, SOIC-8 / DIP-8",
                "adc analog digital converter spi mcp3202 12-bit",
                SOIC8,
                "L 2:CH0:i 3:CH1:i | R 7:CLK:i 5:DIN:i 6:DOUT:t 1:~CS/SHDN:i | T 8:VDD/VREF:w | B 4:VSS:w",
            ),
            Part(
                "MCP3002",
                "2-channel 10-bit ADC, SPI, SOIC-8 / DIP-8",
                "adc analog digital converter spi mcp3002 10-bit",
                SOIC8,
                "L 2:CH0:i 3:CH1:i | R 7:CLK:i 5:DIN:i 6:DOUT:t 1:~CS/SHDN:i | T 8:VDD/VREF:w | B 4:VSS:w",
            ),
            Part(
                "MCP3204",
                "4-channel 12-bit ADC, SPI, DIP-14 / SOIC-14",
                "adc analog digital converter spi mcp3204 12-bit 4 channel",
                DIP14,
                "L 1:CH0:i 2:CH1:i 3:CH2:i 4:CH3:i | R 11:CLK:i 9:DIN:i 10:DOUT:t 8:~CS/SHDN:i | T 14:VDD:w 13:VREF:p | \
                 B 12:AGND:w 7:DGND:w | N 5 6",
            ),
            Part(
                "MCP3004",
                "4-channel 10-bit ADC, SPI, DIP-14 / SOIC-14",
                "adc analog digital converter spi mcp3004 10-bit 4 channel",
                DIP14,
                "L 1:CH0:i 2:CH1:i 3:CH2:i 4:CH3:i | R 11:CLK:i 9:DIN:i 10:DOUT:t 8:~CS/SHDN:i | T 14:VDD:w 13:VREF:p | \
                 B 12:AGND:w 7:DGND:w | N 5 6",
            ),
            Part(
                "MCP3421",
                "1-channel 18-bit sigma-delta ADC with reference, I2C, SOT-23-6",
                "adc analog digital converter i2c mcp3421 18-bit sigma-delta pga sot-23-6",
                SOT23_6,
                "L 1:VIN+:i 6:VIN-:i | R 4:SDA:b 3:SCL:i | T 5:VDD:w | B 2:VSS:w",
            ),
            Part(
                "MCP3424",
                "4-channel 18-bit sigma-delta ADC with reference, I2C, SOIC-14",
                "adc analog digital converter i2c mcp3424 18-bit sigma-delta pga soic-14",
                SOIC14,
                "L 1:CH1+:i 2:CH1-:i 3:CH2+:i 4:CH2-:i 11:CH3+:i 12:CH3-:i 13:CH4+:i 14:CH4-:i | R 7:SDA:b 8:SCL:i - 9:ADR0:i 10:ADR1:i | \
                 T 6:VDD:w | B 5:VSS:w",
            ),
            Part(
                "ADS1015",
                "4-channel 12-bit ADC with PGA, I2C, MSOP-10",
                "adc analog digital converter i2c ads1015 12-bit pga msop-10",
                MSOP10,
                "L 4:AIN0:i 5:AIN1:i 6:AIN2:i 7:AIN3:i | R 9:SDA:b 10:SCL:i 1:ADDR:i 2:ALERT/RDY:c | T 8:VDD:w | B 3:GND:w",
            ),
            Part(
                "ADS1118",
                "4-channel 16-bit ADC with PGA and temperature sensor, SPI, MSOP-10",
                "adc analog digital converter spi ads1118 16-bit pga thermocouple msop-10",
                MSOP10,
                "L 4:AIN0:i 5:AIN1:i 6:AIN2:i 7:AIN3:i | R 1:SCLK:i 10:DIN:i 9:DOUT/DRDY:t 2:~CS:i | T 8:VDD:w | B 3:GND:w",
            ),
            Part(
                "ADS1220",
                "4-channel 24-bit sigma-delta ADC with PGA and reference, SPI, TSSOP-16",
                "adc analog digital converter spi ads1220 24-bit sigma-delta pga rtd bridge tssop-16",
                TSSOP16,
                "L 11:AIN0/REFP1:i 10:AIN1:i 7:AIN2:i 6:AIN3/REFN1:i - 9:REFP0:i 8:REFN0:i | \
                 R 1:SCLK:i 16:DIN:i 15:DOUT/~DRDY:t 14:~DRDY:o 2:~CS:i 3:CLK:i | T 12:AVDD:w 13:DVDD:w | B 5:AVSS:w 4:DGND:w",
            ),
            Part(
                "ADS1232",
                "2-channel 24-bit sigma-delta ADC for bridge sensors, TSSOP-24",
                "adc analog digital converter load cell weigh scale bridge ads1232 24-bit tssop-24",
                TSSOP24,
                "L 11:AINP1:i 12:AINN1:i 14:AINP2:i 13:AINN2:i - 16:REFP:i 15:REFN:i - 9:CAP:p 10:CAP:p - 3:CLKIN/XTAL1:i 4:XTAL2:o | \
                 R 23:SCLK:i 24:~DRDY/DOUT:o 22:~PDWN:i - 19:GAIN0:i 20:GAIN1:i 21:SPEED:i - 8:A0:i 7:TEMP:i | T 18:AVDD:w 1:DVDD:w | \
                 B 17:AGND:w 2:DGND:w 5:DGND:w 6:DGND:w",
            ),
            Part(
                "MCP4728",
                "4-channel 12-bit DAC with EEPROM and reference, I2C, MSOP-10",
                "dac digital analog converter i2c mcp4728 12-bit quad msop-10",
                MSOP10,
                "L 3:SDA:b 2:SCL:i 4:~LDAC:i 5:RDY/~BSY:c | R 6:VOUTA:o 7:VOUTB:o 8:VOUTC:o 9:VOUTD:o | T 1:VDD:w | B 10:VSS:w",
            ),
            Part(
                "MCP4922",
                "Dual 12-bit DAC, SPI, external reference, DIP-14 / SOIC-14",
                "dac digital analog converter spi mcp4922 12-bit dual dip-14",
                DIP14,
                "L 3:~CS:i 4:SCK:i 5:SDI:i 8:~LDAC:i 9:~SHDN:i | R 14:VOUTA:o 13:VREFA:p 10:VOUTB:o 11:VREFB:p | T 1:VDD:w | B 12:VSS:w | N 2 6 7",
            ),
            Part(
                "MCP4802",
                "Dual 8-bit DAC, SPI, internal reference, SOIC-8 / DIP-8",
                "dac digital analog converter spi mcp4802 mcp4812 8-bit dual",
                SOIC8,
                "L 2:~CS:i 3:SCK:i 4:SDI:i 5:~LDAC:i | R 8:VOUTA:o 6:VOUTB:o | T 1:VDD:w | B 7:VSS:w",
            ),
            Part(
                "MCP41010",
                "Digital potentiometer 10 k, 256 steps, SPI, SOIC-8 / DIP-8",
                "digital potentiometer digipot spi mcp41010 mcp41050 mcp41100",
                SOIC8,
                "L 1:~CS:i 2:SCK:i 3:SI:i | R 5:PA0:p 6:PW0:p 7:PB0:p | T 8:VDD:w | B 4:VSS:w",
            ),
            Part(
                "MCP4131",
                "Digital potentiometer, 129 steps, SPI, DIP-8 / SOIC-8",
                "digital potentiometer digipot spi mcp4131 mcp4151",
                DIP8,
                "L 1:~CS:i 2:SCK:i 3:SDI/SDO:b | R 5:P0A:p 6:P0W:p 7:P0B:p | T 8:VDD:w | B 4:VSS:w",
            ),
        ],
    )
}

fn clocks() -> Vec<Symbol> {
    let mut v = Vec::new();
    for (name, description, keywords) in [
        ("LMC555", "CMOS 555 timer, 1.5 to 15 V, SOIC-8", "lmc555 cmos low power"),
        ("TLC555", "CMOS 555 timer, 2 to 15 V, SOIC-8", "tlc555 cmos low power lincmos"),
        ("ICM7555", "CMOS 555 timer, 2 to 18 V, SOIC-8", "icm7555 cmos low power"),
    ] {
        v.push(
            ic(
                name,
                CAT,
                description,
                &format!("timer 555 oscillator astable monostable pwm {keywords}"),
                "L 2:TRIG:i 6:THR:i - 4:~RESET:i 5:CV:p | R 3:OUT:o - 7:DIS:c | T 8:VCC:w | B 1:GND:w",
            )
            .with_fp(SOIC8),
        );
    }
    v.extend(build(
        CAT,
        &[
            Part(
                "NE556",
                "Dual 555 timer, DIP-14",
                "timer 555 556 ne556 lm556 dual oscillator astable monostable pwm",
                DIP14,
                "L 6:TRIG1:i 2:THR1:i 4:~RESET1:i 3:CV1:p - 8:TRIG2:i 12:THR2:i 10:~RESET2:i 11:CV2:p | R 5:OUT1:o 1:DIS1:c - - 9:OUT2:o 13:DIS2:c | \
                 T 14:VCC:w | B 7:GND:w",
            ),
            Part(
                "TPL5110",
                "Nanopower timer that switches the supply off between jobs, SOT-23-6",
                "timer low power wake-up interval tpl5110 battery sot-23-6",
                SOT23_6,
                "L 3:DELAY/M_DRV:p 6:EN/~ONE_SHOT:i 4:DONE:i | R 5:~DRV:o | T 1:VDD:w | B 2:GND:w",
            ),
            Part(
                "TPL5111",
                "Nanopower timer that enables a regulator between jobs, SOT-23-6",
                "timer low power wake-up interval tpl5111 battery sot-23-6",
                SOT23_6,
                "L 3:DELAY/M_DRV:p 6:EN/~ONE_SHOT:i 4:DONE:i | R 5:DRV:o | T 1:VDD:w | B 2:GND:w",
            ),
            Part(
                "Si5351A",
                "Clock generator with three outputs, 2.5 kHz to 200 MHz, I2C, MSOP-10",
                "clock generator pll synthesizer oscillator i2c si5351 si5351a msop-10",
                MSOP10,
                "L 5:SDA:b 4:SCL:i - 2:XA:i 3:XB:i | R 10:CLK0:o 9:CLK1:o 6:CLK2:o | T 1:VDD:w 7:VDDO:w | B 8:GND:w",
            ),
            Part(
                "AD9833",
                "Waveform generator, sine, triangle and square up to 12.5 MHz, SPI, MSOP-10",
                "dds waveform function generator synthesizer spi ad9833 msop-10",
                MSOP10,
                "L 8:FSYNC:i 7:SCLK:i 6:SDATA:i - 5:MCLK:i | R 10:VOUT:o 1:COMP:p 3:CAP/2.5V:p | T 2:VDD:w | B 4:DGND:w 9:AGND:w",
            ),
            Part(
                "TS5A3159",
                "Analog switch, one changeover contact, 1 ohm, SOT-23-6",
                "analog switch spdt multiplexer 2:1 ts5a3159 sot-23-6",
                SOT23_6,
                "L 4:COM:p 6:IN:i | R 1:NO:p 3:NC:p | T 5:V+:w | B 2:GND:w",
            ),
        ],
    ));
    v
}

fn audio() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "PAM8403",
                "Stereo class-D audio amplifier 2 x 3 W, 5 V, SOP-16",
                "audio amplifier power class-d class d pam8403 speaker stereo filterless sop-16",
                SOIC16,
                "L 7:INL:i 10:INR:i - 5:~MUTE:i 12:~SHDN:i - 8:VREF:p | R 1:+OUT_L:o 3:-OUT_L:o - 16:+OUT_R:o 14:-OUT_R:o | \
                 T 6:VDD:w 4:PVDD:w 13:PVDD:w | B 11:GND:w 2:PGND:w 15:PGND:w | N 9",
            ),
            Part(
                "PAM8302A",
                "Mono class-D audio amplifier 2.5 W, 5 V, SOIC-8 / MSOP-8",
                "audio amplifier power class-d class d pam8302 speaker mono filterless",
                SOIC8,
                "L 3:IN+:i 4:IN-:i - 1:~SD:i | R 5:VO+:o 8:VO-:o | T 6:VDD:w | B 7:GND:w | N 2",
            ),
            Part(
                "TDA2030",
                "Audio power amplifier 14 W, TO-220-5",
                "audio amplifier power tda2030 tda2050 lm1875 speaker hifi to-220-5",
                "",
                "L 1:IN+:i 2:IN-:i | R 4:OUT:o | T 5:V+:w | B 3:V-:w",
            ),
            Part(
                "LM1875",
                "Audio power amplifier 20 W, TO-220-5",
                "audio amplifier power lm1875 tda2030 tda2050 speaker hifi to-220-5",
                "",
                "L 1:IN+:i 2:IN-:i | R 4:OUT:o | T 5:V+:w | B 3:V-:w",
            ),
            Part(
                "LM3886",
                "Audio power amplifier 68 W with mute, TO-220-11",
                "audio amplifier power lm3886 lm3886tf speaker hifi to-220-11 gainclone",
                "",
                "L 10:IN+:i 9:IN-:i - 8:MUTE:i 7:GND:w | R 3:OUT:o | T 1:V+:w 5:V+:w | B 4:V-:w | N 2 6 11",
            ),
            Part(
                "MAX98357A",
                "Mono class-D audio amplifier 3.2 W with I2S input, TQFN-16",
                "audio amplifier power class-d class d dac i2s max98357 max98357a speaker tqfn-16",
                "",
                "L 16:BCLK:i 14:LRCLK:i 1:DIN:i - 4:~SD_MODE:i 2:GAIN_SLOT:i | R 9:OUTP:o 10:OUTN:o | T 7:VDD:w 8:VDD:w | \
                 B 3:GND:w 11:GND:w 15:GND:w 17:EP:w | N 5 6 12 13",
            ),
            Part(
                "PCM5102A",
                "Stereo audio DAC 32-bit 384 kHz, I2S, 2.1 Vrms line output, TSSOP-20",
                "audio dac i2s pcm5102 pcm5102a pcm5100 stereo hifi line out tssop-20",
                TSSOP20,
                "L 13:BCK:i 14:DIN:i 15:LRCK:i 12:SCK:i - 16:FMT:i 17:XSMT:i 11:FLT:i 10:DEMP:i | \
                 R 6:OUTL:o 7:OUTR:o - 2:CAPP:p 4:CAPM:p 5:VNEG:p 18:LDOO:p | T 8:AVDD:w 1:CPVDD:w 20:DVDD:w | B 9:AGND:w 3:CPGND:w 19:DGND:w",
            ),
            Part(
                "SPH0645LM4H",
                "Digital MEMS microphone with I2S output, LGA-6",
                "microphone mems i2s digital sph0645 sph0645lm4h knowles",
                "",
                "L 4:BCLK:i 1:WS:i 2:SELECT:i | R 6:DATA:t | T 5:VDD:w | B 3:GND:w",
            ),
        ],
    )
}

/// Oscillators in a can or a small ceramic package, ready-made clock sources.
fn oscillators() -> Vec<Symbol> {
    let mut v = build(
        "Misc",
        &[
            Part(
                "Oscillator_SMD",
                "Crystal oscillator with four pads, 3.2 x 2.5 to 7 x 5 mm (1 enable, 2 GND, 3 output, 4 VDD)",
                "oscillator crystal clock xo mems smd 4 pad 25mhz asem sg-8002",
                "",
                "L 1:EN:i | R 3:OUT:o | T 4:VDD:w | B 2:GND:w",
            ),
            Part(
                "Oscillator_DIP14",
                "Crystal oscillator in a full-size can (1 enable, 7 GND, 8 output, 14 VCC)",
                "oscillator crystal clock xo can dip-14",
                "",
                "L 1:EN:i | R 8:OUT:o | T 14:VCC:w | B 7:GND:w",
            ),
            Part(
                "Oscillator_DIP8",
                "Crystal oscillator in a half-size can (1 enable, 4 GND, 5 output, 8 VCC)",
                "oscillator crystal clock xo can dip-8",
                "",
                "L 1:EN:i | R 5:OUT:o | T 8:VCC:w | B 4:GND:w",
            ),
        ],
    );
    for s in &mut v {
        s.prefix = "Y".to_string();
    }
    v
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = amplifiers();
    v.extend(sensing());
    v.extend(converters());
    v.extend(clocks());
    v.extend(audio());
    v.extend(oscillators());
    v
}

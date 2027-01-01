//! More linear regulators, switching converters, charge pumps and controllers. The best-known
//! regulators (78xx, 1117, LM2596 and so on) are in `ics_power`.

use crate::builder::*;
use electura_core::Symbol;

const CAT: &str = "Power";

const TO220: &str = "Package_TO_SOT_THT:TO-220-3_Vertical";
const TO220_5: &str = "Package_TO_SOT_THT:TO-220-5_Vertical";
const TO92: &str = "Package_TO_SOT_THT:TO-92_Inline";
const TO252: &str = "Package_TO_SOT_SMD:TO-252-2";
const TO263: &str = "Package_TO_SOT_SMD:TO-263-2";
const TO263_5: &str = "Package_TO_SOT_SMD:TO-263-5_TabPin3";
const SOT223: &str = "Package_TO_SOT_SMD:SOT-223-3_TabPin2";
const SOT89: &str = "Package_TO_SOT_SMD:SOT-89-3";
const SOT23: &str = "Package_TO_SOT_SMD:SOT-23";
const SOT23_5: &str = "Package_TO_SOT_SMD:SOT-23-5";
const SOT23_6: &str = "Package_TO_SOT_SMD:SOT-23-6";
const TSOT23_6: &str = "Package_TO_SOT_SMD:TSOT-23-6";
const SOIC8: &str = "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm";
const SOIC16: &str = "Package_SO:SOIC-16_3.9x9.9mm_P1.27mm";
const HSOP8: &str = "Package_SO:HTSOP-8-1EP_3.9x4.9mm_P1.27mm_EP2.4x3.2mm";
const DIP8: &str = "Package_DIP:DIP-8_W7.62mm";
const DIP16: &str = "Package_DIP:DIP-16_W7.62mm";
const WSON8: &str = "Package_SON:Texas_DSG0008A_WSON-8-1EP_2x2mm_P0.5mm_EP0.9x1.6mm";

/// Fixed linear regulators: name, output voltage (empty: adjustable), current and package in words,
/// keywords, footprint and the pads of input, output and ground (or ADJ).
type Fixed = (&'static str, &'static str, &'static str, &'static str, &'static str, [&'static str; 3]);

const THREE_PINS: &[Fixed] = &[
    ("LM7806", "6", "1 A, TO-220", "78xx to-220", TO220, ["1", "3", "2"]),
    ("LM7808", "8", "1 A, TO-220", "78xx to-220", TO220, ["1", "3", "2"]),
    ("LM7824", "24", "1 A, TO-220", "78xx to-220", TO220, ["1", "3", "2"]),
    ("LM78M05_TO-252", "5", "500 mA, TO-252 (tab is ground)", "78xx 78m05 dpak to-252", TO252, ["1", "3", "2"]),
    ("78L05_SOT-89", "5", "100 mA, SOT-89", "78xx 78l05 l78l05 sot-89", SOT89, ["3", "1", "2"]),
    ("78L05_SOIC-8", "5", "100 mA, SOIC-8", "78xx 78l05 l78l05 soic-8", SOIC8, ["8", "1", "2"]),
    ("LM7909", "-9", "1 A, TO-220", "79xx negative to-220", TO220, ["2", "3", "1"]),
    ("LM7915", "-15", "1 A, TO-220", "79xx negative to-220", TO220, ["2", "3", "1"]),
    ("79L05_TO-92", "-5", "100 mA, TO-92", "79xx 79l05 lm79l05 negative to-92", TO92, ["2", "3", "1"]),
    ("AMS1117-2.5", "2.5", "1 A low-dropout, SOT-223", "ldo 1117 sot-223", SOT223, ["3", "2", "1"]),
    ("AMS1117-1.5", "1.5", "1 A low-dropout, SOT-223", "ldo 1117 sot-223", SOT223, ["3", "2", "1"]),
    ("NCP1117-3.3_TO-252", "3.3", "1 A low-dropout, TO-252 (tab is the output)", "ldo 1117 dpak to-252", TO252, ["3", "2", "1"]),
    ("NCP1117-5.0_TO-252", "5", "1 A low-dropout, TO-252 (tab is the output)", "ldo 1117 dpak to-252", TO252, ["3", "2", "1"]),
    ("LD1117V33", "3.3", "800 mA low-dropout, TO-220", "ldo 1117 to-220", TO220, ["3", "2", "1"]),
    ("LP2950-3.3", "3.3", "100 mA low-dropout, TO-92", "ldo lp2950 to-92", TO92, ["3", "1", "2"]),
    ("LP2950-5.0", "5", "100 mA low-dropout, TO-92", "ldo lp2950 to-92", TO92, ["3", "1", "2"]),
    ("HT7333-A", "3.3", "250 mA low-dropout, 4 uA quiescent, SOT-89", "ldo holtek battery low quiescent sot-89", SOT89, ["2", "3", "1"]),
    ("HT7533-1", "3.3", "100 mA low-dropout, 30 V input, SOT-89", "ldo holtek battery low quiescent sot-89", SOT89, ["2", "3", "1"]),
    ("HT7550-1", "5", "100 mA low-dropout, 30 V input, SOT-89", "ldo holtek battery low quiescent sot-89", SOT89, ["2", "3", "1"]),
    ("MCP1702_TO-92", "3.3", "250 mA low-dropout, 2 uA quiescent, TO-92", "ldo mcp1702 battery low quiescent to-92", TO92, ["2", "3", "1"]),
    ("MCP1703A_SOT-23", "3.3", "250 mA low-dropout, 16 V input, SOT-23", "ldo mcp1703 battery low quiescent sot-23", SOT23, ["3", "2", "1"]),
    ("LM317L_TO-92", "", "100 mA, TO-92", "lm317 to-92", TO92, ["3", "2", "1"]),
    ("LM317_TO-252", "", "1.5 A, TO-252 (tab is the output)", "lm317 dpak to-252", TO252, ["3", "2", "1"]),
    ("LM317_TO-263", "", "1.5 A, TO-263 (tab is the output)", "lm317 d2pak to-263", TO263, ["3", "2", "1"]),
    ("LM337_TO-220", "", "1.5 A negative, TO-220", "lm337 negative to-220", TO220, ["2", "3", "1"]),
    ("LM337_SOT-223", "", "1.5 A negative, SOT-223", "lm337 negative sot-223", SOT223, ["2", "3", "1"]),
    ("LT1086-ADJ", "", "1.5 A low-dropout, TO-220", "ldo lt1086 lt1085 lt1084 to-220", TO220, ["3", "2", "1"]),
];

/// Regulators in SOT-23-5 with the usual pads (1 in, 2 ground, 3 enable, 5 out). Pad 4 is a noise
/// bypass on some and nothing on the others.
const SOT23_5_LDOS: &[(&str, &str, &str, &str)] = &[
    ("AP2127K-3.3", "3.3 V 300 mA", "ap2127", ""),
    ("AP2204K-3.3", "3.3 V 150 mA, 24 V input", "ap2204", ""),
    ("LP5907-3.3", "3.3 V 250 mA, ultra-low noise", "lp5907 lp5907mfx low noise", ""),
    ("MIC5504-3.3", "3.3 V 300 mA", "mic5504", ""),
    ("MIC5219-3.3", "3.3 V 500 mA, low noise", "mic5219 low noise", "BYP"),
    ("SPX3819M5-3.3", "3.3 V 500 mA, low noise", "spx3819 low noise", "BYP"),
    ("TLV70233", "3.3 V 300 mA", "tlv702 tlv70233dbv", ""),
    ("TLV70033", "3.3 V 200 mA", "tlv700 tlv70033ddc", ""),
    ("TLV75533P", "3.3 V 500 mA", "tlv755 tlv75533pdbv", ""),
    ("TLV75733P", "3.3 V 1 A", "tlv757 tlv75733pdbv", ""),
    ("TPS7A2033P", "3.3 V 300 mA, ultra-low noise", "tps7a20 tps7a2033pdbv low noise", ""),
    ("TPS73633", "3.3 V 400 mA, stable without an output capacitor", "tps736 tps73633dbv", "NR"),
    ("XC6220B331MR", "3.3 V 1 A", "xc6220 torex", ""),
    ("LD39015M33R", "3.3 V 150 mA", "ld39015 st", ""),
];

fn linear() -> Vec<Symbol> {
    let mut v = Vec::new();
    for (name, volts, what, keywords, footprint, [input, output, ground]) in THREE_PINS {
        let (kind, last) = if volts.is_empty() { ("Adjustable linear regulator".to_string(), "ADJ") } else { (format!("Linear regulator {volts} V"), "GND") };
        let pads = {
            let mut p = [(*input, "IN"), (*output, "OUT"), (*ground, last)];
            p.sort();
            p.map(|(n, name)| format!("{n} {name}")).join(", ")
        };
        let voltage = if volts.is_empty() { "adjustable".to_string() } else { format!("{volts}v") };
        let text = format!("{kind} {what} ({pads})");
        let keywords = format!("regulator linear {} {voltage} {keywords}", name.split('_').next().unwrap_or(name).to_lowercase());
        // The ground of a negative regulator is its highest potential: on top, as with the LM79xx.
        let common = match (volts.is_empty(), volts.starts_with('-')) {
            (true, _) => format!("B {ground}:ADJ:i"),
            (false, true) => format!("T {ground}:GND:w"),
            (false, false) => format!("B {ground}:GND:w"),
        };
        // The 78L05 in SOIC-8 has ground on four pads and two that lead nowhere.
        let common = if *name == "78L05_SOIC-8" { "B 2:GND:w 3:GND:w 6:GND:w 7:GND:w | N 4 5".to_string() } else { common };
        v.push(ic(name, CAT, &text, &keywords, &format!("L {input}:IN:w | R {output}:OUT:W | {common}")).with_fp(footprint));
    }
    for (name, what, keywords, pad4) in SOT23_5_LDOS {
        let (right, rest) = if pad4.is_empty() { (String::new(), " | N 4") } else { (format!(" 4:{pad4}:p"), "") };
        v.push(
            ic(
                name,
                CAT,
                &format!("Low-dropout regulator {what}, with enable, SOT-23-5"),
                &format!("regulator linear ldo {} {keywords} 3.3v sot-23-5 enable", name.to_lowercase()),
                &format!("L 1:IN:w 3:EN:i | R 5:OUT:W{right} | B 2:GND:w{rest}"),
            )
            .with_fp(SOT23_5),
        );
    }
    v.extend(build(
        CAT,
        &[
            Part(
                "AP7361C-33E",
                "Low-dropout regulator 3.3 V 1 A, SOT-223 (1 IN, 2 GND and tab, 3 OUT)",
                "regulator linear ldo ap7361c ap7361 3.3v sot-223",
                SOT223,
                "L 1:IN:w | R 3:OUT:W | B 2:GND:w",
            ),
            Part(
                "LP2951-3.3",
                "Low-dropout regulator 3.3 V 100 mA with shutdown and error flag, adjustable with FB, SOIC-8",
                "regulator linear ldo lp2951 mic2951 3.3v adjustable error flag soic-8",
                SOIC8,
                "L 8:IN:w 3:SHDN:i - 6:VTAP:p | R 1:OUT:W 2:SENSE:i 7:FB:i 5:~ERR:c | B 4:GND:w",
            ),
            Part(
                "TPS7A4701",
                "Low-noise linear regulator 1 A, 36 V input, output set by tying pins to ground, VQFN-20",
                "regulator linear ldo tps7a47 tps7a4701 low noise audio 36v vqfn-20",
                "Package_DFN_QFN:QFN-20-1EP_5x5mm_P0.65mm_EP3.35x3.35mm",
                "L 15:IN:w 16:IN:w 13:EN:i 14:NR:p - 12:0P1V:i 11:0P2V:i 10:0P4V:i 9:0P8V:i 8:1P6V:i 6:3P2V:i 5:6P4V1:i 4:6P4V2:i | \
                 R 1:OUT:W 20:OUT:W 3:SENSE/FB:i | B 7:GND:w 21:GND:w | N 2 17 18 19",
            ),
            Part(
                "LT3042",
                "Ultra-low-noise linear regulator 200 mA, output set by one resistor, MSOP-10",
                "regulator linear ldo lt3042 low noise rf precision msop-10",
                "Package_SO:MSOP-10-1EP_3x3mm_P0.5mm_EP1.68x1.88mm",
                "L 1:IN:w 2:IN:w 3:EN/UV:i 4:PG:c 5:ILIM:p | R 10:OUT:W 9:OUTS:i 7:SET:p 6:PGFB:i | B 8:GND:w 11:GND:w",
            ),
        ],
    ));
    v
}

/// Buck converters in SOT-23-6 with the TI pads (1 ground, 2 switch, 3 in, 4 feedback, 5 enable, 6 boost).
const BUCK_SOT23_6: &[(&str, &str, &str, &str)] = &[
    ("TPS54202", "4.5 to 28 V, 2 A, 500 kHz", "tps54202ddc", TSOT23_6),
    ("TPS54302", "4.5 to 28 V, 3 A, 400 kHz", "tps54302ddc", TSOT23_6),
    ("TPS562200", "4.5 to 17 V, 2 A, 650 kHz", "tps562200ddc", TSOT23_6),
    ("TPS562201", "4.5 to 17 V, 2 A, 580 kHz", "tps562201ddc", TSOT23_6),
    ("TPS563200", "4.5 to 17 V, 3 A, 650 kHz", "tps563200ddc", TSOT23_6),
    ("TPS563201", "4.5 to 17 V, 3 A, 580 kHz", "tps563201ddc", TSOT23_6),
    ("TPS565208", "4.5 to 17 V, 5 A, 500 kHz", "tps565208ddc", TSOT23_6),
    ("LMR51430", "4.5 to 36 V, 3 A", "lmr51430 lmr51420 36v", TSOT23_6),
];

fn switching() -> Vec<Symbol> {
    let mut v = Vec::new();
    for (name, what, keywords, footprint) in BUCK_SOT23_6 {
        v.push(
            ic(
                name,
                CAT,
                &format!("Step-down converter {what}, synchronous, SOT-23-6"),
                &format!("switching regulator buck step-down dc-dc converter synchronous {} {keywords} sot-23-6", name.to_lowercase()),
                "L 3:VIN:w 5:EN:i | R 6:BOOT:p 2:SW:W 4:FB:i | B 1:GND:w",
            )
            .with_fp(footprint),
        );
    }
    for (name, volts) in [("AP63203", "3.3 V"), ("AP63205", "5 V"), ("AP63200", "adjustable")] {
        v.push(
            ic(
                name,
                CAT,
                &format!("Step-down converter {volts}, 3.8 to 32 V input, 2 A, synchronous, TSOT-26"),
                &format!("switching regulator buck step-down dc-dc converter synchronous {0} {0}wu diodes tsot-26", name.to_lowercase()),
                "L 3:VIN:w 2:EN:i | R 6:BST:p 5:SW:W 1:FB:i | B 4:GND:w",
            )
            .with_fp(TSOT23_6),
        );
    }
    for (name, volts, tab, footprint) in [
        ("LM2576S-5.0", "5 V", "TO-263-5", TO263_5),
        ("LM2576S-ADJ", "adjustable", "TO-263-5", TO263_5),
        ("LM2576T-5.0", "5 V", "TO-220-5", TO220_5),
        ("LM2576T-ADJ", "adjustable", "TO-220-5", TO220_5),
        ("LM2575S-5.0", "5 V, 1 A", "TO-263-5", TO263_5),
    ] {
        let amps = if name.starts_with("LM2575") { "" } else { ", 3 A" };
        v.push(
            ic(
                name,
                CAT,
                &format!("Step-down converter {volts}{amps}, 40 V input, 52 kHz, {tab}"),
                &format!("switching regulator buck step-down dc-dc converter simple switcher {} lm2576 lm2575 {}", name.to_lowercase(), tab.to_lowercase()),
                "L 1:VIN:w 5:~ON/OFF:i | R 2:OUT:W 4:FB:i | B 3:GND:w",
            )
            .with_fp(footprint),
        );
    }
    v.extend(build(
        CAT,
        &[
            // ---- step-down ---------------------------------------------------------------------
            Part(
                "TPS5450",
                "Step-down converter 5.5 to 36 V, 5 A, 500 kHz, SOIC-8 with exposed pad",
                "switching regulator buck step-down dc-dc converter tps5450 tps5450dda swift",
                HSOP8,
                "L 7:VIN:w 5:ENA:i | R 1:BOOT:p 8:PH:W 4:VSENSE:i | B 6:GND:w 9:PWPD:w | N 2 3",
            ),
            Part(
                "TPS54360",
                "Step-down converter 4.5 to 60 V, 3.5 A, SOIC-8 with exposed pad",
                "switching regulator buck step-down dc-dc converter tps54360 tps54360dda 60v",
                HSOP8,
                "L 2:VIN:w 3:EN:i 4:RT/CLK:p | R 1:BOOT:p 8:SW:W 5:FB:i 6:COMP:p | B 7:GND:w 9:GND:w",
            ),
            Part(
                "TPS54560",
                "Step-down converter 4.5 to 60 V, 5 A, SOIC-8 with exposed pad",
                "switching regulator buck step-down dc-dc converter tps54560 tps54560b tps54560dda 60v",
                HSOP8,
                "L 2:VIN:w 3:EN:i 4:RT/CLK:p | R 1:BOOT:p 8:SW:W 5:FB:i 6:COMP:p | B 7:GND:w 9:GND:w",
            ),
            Part(
                "LMR33630",
                "Step-down converter 3.8 to 36 V, 3 A, synchronous, SOIC-8 with exposed pad",
                "switching regulator buck step-down dc-dc converter synchronous lmr33630 lmr33630adda 36v",
                HSOP8,
                "L 2:VIN:w 3:EN:i 6:VCC:p | R 7:BOOT:p 8:SW:W 5:FB:i 4:PG:c | B 1:PGND:w 9:AGND:w",
            ),
            Part(
                "LMR16006",
                "Step-down converter 4 to 60 V, 600 mA, SOT-23-6",
                "switching regulator buck step-down dc-dc converter lmr16006 60v sot-23-6",
                TSOT23_6,
                "L 5:VIN:w 4:~SHDN:i | R 1:CB:p 6:SW:W 3:FB:i | B 2:GND:w",
            ),
            Part(
                "MCP16301",
                "Step-down converter 4 to 30 V, 600 mA, SOT-23-6",
                "switching regulator buck step-down dc-dc converter mcp16301 sot-23-6",
                SOT23_6,
                "L 5:VIN:w 4:EN:i | R 1:BOOST:p 6:SW:W 3:VFB:i | B 2:GND:w",
            ),
            Part(
                "AP3211K",
                "Step-down converter 4.5 to 18 V, 1.5 A, 1.4 MHz, SOT-23-6",
                "switching regulator buck step-down dc-dc converter ap3211 sot-23-6",
                SOT23_6,
                "L 5:IN:w 4:EN:i | R 1:BS:p 6:SW:W 3:FB:i | B 2:GND:w",
            ),
            Part(
                "XL1509-ADJ",
                "Step-down converter, adjustable, 40 V input, 2 A, 150 kHz, SOIC-8",
                "switching regulator buck step-down dc-dc converter xl1509 xlsemi 40v soic-8",
                SOIC8,
                "L 1:VIN:w 4:~ON/OFF:i | R 2:OUT:W 3:FB:i | B 5:GND:w 6:GND:w 7:GND:w 8:GND:w",
            ),
            Part(
                "TLV62565",
                "Step-down converter 2.7 to 5.5 V, 1.5 A, SOT-23-5",
                "switching regulator buck step-down dc-dc converter tlv62565 tlv62569 tlv62565dbv sot-23-5",
                SOT23_5,
                "L 4:VIN:w 1:EN:i | R 3:SW:W 5:FB:i | B 2:GND:w",
            ),
            Part(
                "TPS62203",
                "Step-down converter 3.3 V, 2.5 to 6 V input, 300 mA, SOT-23-5",
                "switching regulator buck step-down dc-dc converter tps622 tps62203 tps62200 tps62203dbv 3.3v sot-23-5",
                SOT23_5,
                "L 1:VI:w 3:EN:i | R 5:SW:W 4:FB:i | B 2:GND:w",
            ),
            Part(
                "TPS62130",
                "Step-down converter 3 to 17 V, 3 A, 2.5 MHz, VQFN-16",
                "switching regulator buck step-down dc-dc converter tps62130 tps62130rgt tps62140 tps62150 vqfn-16",
                "Package_DFN_QFN:QFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm",
                "L 11:PVIN:w 12:PVIN:w 10:AVIN:w 13:EN:i 9:SS/TR:p 8:DEF:i 7:FSW:i | R 1:SW:W 2:SW:W 3:SW:W 14:VOS:i 5:FB:i 4:PG:c | \
                 B 6:AGND:w 15:PGND:w 16:PGND:w 17:EP:w",
            ),
            Part(
                "TPS62160",
                "Step-down converter 3 to 17 V, 1 A, 2.25 MHz, WSON-8",
                "switching regulator buck step-down dc-dc converter tps62160 tps62160dsg tps62170 wson-8",
                WSON8,
                "L 2:VIN:w 3:EN:i | R 7:SW:W 6:VOS:i 5:FB:i 8:PG:c | B 1:PGND:w 4:AGND:w 9:EP:w",
            ),
            Part(
                "LM5017",
                "Synchronous step-down converter 7.5 to 100 V, 600 mA, SOIC-8 with exposed pad",
                "switching regulator buck step-down dc-dc converter synchronous fly-buck lm5017 lm5017mr 100v 48v",
                HSOP8,
                "L 2:VIN:w 3:UVLO:i 4:RON:p 6:VCC:p | R 7:BST:p 8:SW:W 5:FB:i | B 1:RTN:w 9:EP:w",
            ),
            // ---- step-up -----------------------------------------------------------------------
            Part(
                "TPS61040",
                "Step-up converter 1.8 to 6 V input, up to 28 V output, SOT-23-5",
                "switching regulator boost step-up dc-dc converter tps61040 tps61041 tps61040dbv lcd bias sot-23-5",
                SOT23_5,
                "L 5:VIN:w 4:EN:i | R 1:SW:p 3:FB:i | B 2:GND:w",
            ),
            Part(
                "TPS61200",
                "Step-up converter from 0.3 V input, adjustable, VSON-10",
                "switching regulator boost step-up dc-dc converter tps61200 tps61200drc solar single cell vson-10",
                "",
                "L 5:VIN:w 6:EN:i 7:UVLO:i 8:PS:i 1:VAUX:p | R 3:L:p 2:VOUT:W 10:FB:i | B 4:PGND:w 9:GND:w 11:EP:w",
            ),
            Part(
                "MCP1640",
                "Step-up converter from 0.65 V input, synchronous, SOT-23-6",
                "switching regulator boost step-up dc-dc converter synchronous mcp1640 single cell battery sot-23-6",
                SOT23_6,
                "L 6:VIN:w 3:EN:i | R 1:SW:p 5:VOUT:W 4:VFB:i | B 2:GND:w",
            ),
            // ---- step-down and step-up ---------------------------------------------------------
            Part(
                "TPS63000",
                "Buck-boost converter 1.8 to 5.5 V, adjustable, 1.2 A, VSON-10",
                "switching regulator buck-boost dc-dc converter tps63000 tps63000drc li-ion battery vson-10",
                "",
                "L 5:VIN:w 8:VINA:w 6:EN:i 7:PS/SYNC:i | R 4:L1:p 2:L2:p 1:VOUT:W 10:FB:i | B 3:PGND:w 9:GND:w 11:EP:w",
            ),
            Part(
                "TPS63001",
                "Buck-boost converter 3.3 V, 1.8 to 5.5 V input, 1.2 A, VSON-10",
                "switching regulator buck-boost dc-dc converter tps63001 tps63001drc 3.3v li-ion battery vson-10",
                "",
                "L 5:VIN:w 8:VINA:w 6:EN:i 7:PS/SYNC:i | R 4:L1:p 2:L2:p 1:VOUT:W 10:FB:i | B 3:PGND:w 9:GND:w 11:EP:w",
            ),
            // ---- controllers and off-line -------------------------------------------------------
            Part(
                "TL494",
                "Pulse-width modulation controller, push-pull or single-ended, SOIC-16 / DIP-16",
                "switching regulator pwm controller tl494 ka7500 push-pull half-bridge",
                DIP16,
                "L 1:1IN+:i 2:1IN-:i 3:FEEDBACK:p - 16:2IN+:i 15:2IN-:i - 4:DTC:i 13:OUTCTRL:i 5:CT:p 6:RT:p | \
                 R 8:C1:c 9:E1:e - 11:C2:c 10:E2:e - 14:REF:W | T 12:VCC:w | B 7:GND:w",
            ),
            Part(
                "UC3842",
                "Current-mode pulse-width modulation controller, up to 100 % duty, 16 V start, DIP-8 / SOIC-8",
                "switching regulator pwm controller uc3842 uc2842 uc3844 flyback smps offline",
                DIP8,
                "L 1:COMP:p 2:VFB:i 3:ISENSE:i 4:RT/CT:p | R 8:VREF:W 6:OUTPUT:o | T 7:VCC:w | B 5:GND:w",
            ),
            Part(
                "UC3843",
                "Current-mode pulse-width modulation controller, up to 100 % duty, 8.4 V start, DIP-8 / SOIC-8",
                "switching regulator pwm controller uc3843 uc2843 uc3845 flyback boost dc-dc",
                SOIC8,
                "L 1:COMP:p 2:VFB:i 3:ISENSE:i 4:RT/CT:p | R 8:VREF:W 6:OUTPUT:o | T 7:VCC:w | B 5:GND:w",
            ),
            Part(
                "SG3525",
                "Pulse-width modulation controller with totem-pole outputs, DIP-16 / SOIC-16",
                "switching regulator pwm controller sg3525 sg3525a push-pull inverter half-bridge",
                SOIC16,
                "L 2:IN+:i 1:IN-:i 9:COMP:p - 3:SYNC:i 5:CT:p 6:RT:p 7:DISCH:p 8:SS:p 10:SHUTDOWN:i | \
                 R 11:OUTA:o 14:OUTB:o - 4:OSC:o 16:VREF:W | T 15:VCC:w 13:VC:w | B 12:GND:w",
            ),
            Part(
                "VIPer22A",
                "Off-line primary switcher with 730 V MOSFET, 12 W, DIP-8",
                "switching regulator offline flyback mains viper22a viper12a st smps dip-8",
                DIP8,
                "L 4:VDD:w 3:FB:i | R 5:DRAIN:p 6:DRAIN:p 7:DRAIN:p 8:DRAIN:p | B 1:SOURCE:w 2:SOURCE:w",
            ),
            // ---- charge pumps -------------------------------------------------------------------
            Part(
                "ICL7660",
                "Charge-pump voltage inverter 1.5 to 10 V, 20 mA, SOIC-8 / DIP-8",
                "charge pump voltage inverter switched capacitor icl7660 max1044 tc7660 negative supply",
                SOIC8,
                "L 2:CAP+:p 4:CAP-:p 7:OSC:i 6:LV:i | R 5:VOUT:W | T 8:V+:w | B 3:GND:w | N 1",
            ),
            Part(
                "TPS60403",
                "Charge-pump voltage inverter 1.6 to 5.5 V, 60 mA, SOT-23-5",
                "charge pump voltage inverter switched capacitor tps60403 tps60400 negative supply sot-23-5",
                SOT23_5,
                "L 2:IN:w 5:CFLY+:p 3:CFLY-:p | R 1:OUT:W | B 4:GND:w",
            ),
            Part(
                "LM2776",
                "Charge-pump voltage inverter 2.7 to 5.5 V, 200 mA, SOT-23-6",
                "charge pump voltage inverter switched capacitor lm2776 negative supply sot-23-6",
                SOT23_6,
                "L 3:VIN:w 4:EN:i 5:C1+:p 6:C1-:p | R 1:VOUT:W | B 2:GND:w",
            ),
        ],
    ));
    v
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = linear();
    v.extend(switching());
    v
}

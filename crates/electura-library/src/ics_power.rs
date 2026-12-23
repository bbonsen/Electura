//! Power: linear and switching regulators, references, battery management, protection and
//! load/motor drivers.

use crate::builder::*;
use electura_core::Symbol;

const CAT: &str = "Power";

const TO220: &str = "Package_TO_SOT_THT:TO-220-3_Vertical";
const TO92: &str = "Package_TO_SOT_THT:TO-92_Inline";
const SOT223: &str = "Package_TO_SOT_SMD:SOT-223-3_TabPin2";
const SOT23: &str = "Package_TO_SOT_SMD:SOT-23";
const SOT23_5: &str = "Package_TO_SOT_SMD:SOT-23-5";
const SOT23_6: &str = "Package_TO_SOT_SMD:SOT-23-6";
const TO263_5: &str = "Package_TO_SOT_SMD:TO-263-5_TabPin3";

/// TL431-style shunt reference drawn as a zener with a reference pin.
fn shunt_reference(name: &str, description: &str, cathode: &str, anode: &str, reference: &str, fp: &str) -> Symbol {
    Sym::new(name, "U", CAT, description, "voltage reference shunt regulator tl431 programmable zener 2.5v")
        .value("TL431")
        .fp(fp)
        .hide_names()
        .pin(cathode, "K", 0.0, -20.0, Down, PAS)
        .pin(anode, "A", 0.0, 20.0, Up, PAS)
        .pin(reference, "REF", -20.0, 0.0, Right, IN)
        .line(&[(0.0, -10.0), (0.0, -5.0)])
        .line(&[(0.0, 5.0), (0.0, 10.0)])
        .line(&[(-10.0, 0.0), (-3.0, 0.0)])
        .diode(0.0, 0.0, -90.0, DiodeKind::Zener)
        .done()
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = Vec::new();

    // ---- three-terminal linear regulators --------------------------------------------------
    // Positive 78xx in TO-220: 1 IN, 2 GND, 3 OUT.
    for (name, volts) in [("LM7805", "5"), ("LM7809", "9"), ("LM7812", "12"), ("LM7815", "15")] {
        v.push(
            ic(
                name,
                CAT,
                &format!("Positive linear regulator {volts} V 1 A, TO-220 (1 IN, 2 GND, 3 OUT)"),
                &format!("regulator linear ldo 78xx {} {volts}v positive to-220", name.to_lowercase()),
                "L 1:IN:w | R 3:OUT:W | B 2:GND:w",
            )
            .with_fp(TO220),
        );
    }
    // Negative 79xx in TO-220: 1 GND, 2 IN, 3 OUT.
    for (name, volts) in [("LM7905", "5"), ("LM7912", "12")] {
        v.push(
            ic(
                name,
                CAT,
                &format!("Negative linear regulator -{volts} V 1 A, TO-220 (1 GND, 2 IN, 3 OUT)"),
                &format!("regulator linear 79xx {} -{volts}v negative to-220", name.to_lowercase()),
                "L 2:IN:w | R 3:OUT:W | T 1:GND:w",
            )
            .with_fp(TO220),
        );
    }
    // 1117 family in SOT-223: 1 GND/ADJ, 2 OUT (and tab), 3 IN.
    for (name, volts) in [
        ("AMS1117-3.3", "3.3"),
        ("AMS1117-5.0", "5.0"),
        ("AMS1117-1.8", "1.8"),
        ("LM1117-3.3", "3.3"),
        ("LD1117S33", "3.3"),
    ] {
        v.push(
            ic(
                name,
                CAT,
                &format!("Low-dropout linear regulator {volts} V 1 A, SOT-223 (1 GND, 2 OUT and tab, 3 IN)"),
                &format!("regulator linear ldo 1117 {} {volts}v sot-223", name.to_lowercase()),
                "L 3:IN:w | R 2:OUT:W | B 1:GND:w",
            )
            .with_fp(SOT223),
        );
    }

    v.extend(build(
        CAT,
        &[
            Part(
                "AMS1117-ADJ",
                "Adjustable low-dropout linear regulator 1 A, SOT-223 (1 ADJ, 2 OUT and tab, 3 IN)",
                "regulator linear ldo 1117 ams1117 adjustable sot-223",
                SOT223,
                "L 3:IN:w | R 2:OUT:W | B 1:ADJ:i",
            ),
            Part(
                "LM317_TO-220",
                "Adjustable positive linear regulator 1.5 A, TO-220 (1 ADJ, 2 OUT, 3 IN)",
                "regulator linear adjustable lm317 to-220",
                TO220,
                "L 3:IN:w | R 2:OUT:W | B 1:ADJ:i",
            ),
            Part(
                "LM317_SOT-223",
                "Adjustable positive linear regulator, SOT-223 (1 ADJ, 2 OUT and tab, 3 IN)",
                "regulator linear adjustable lm317 sot-223",
                SOT223,
                "L 3:IN:w | R 2:OUT:W | B 1:ADJ:i",
            ),
            Part(
                "78L05_TO-92",
                "Positive linear regulator 5 V 100 mA, TO-92 (1 OUT, 2 GND, 3 IN)",
                "regulator linear 78l05 l78l05 lm78l05 5v to-92",
                TO92,
                "L 3:IN:w | R 1:OUT:W | B 2:GND:w",
            ),
            Part(
                "AP2112K-3.3",
                "Low-dropout regulator 3.3 V 600 mA with enable, SOT-23-5",
                "regulator linear ldo ap2112 ap2112k 3.3v sot-23-5 enable",
                SOT23_5,
                "L 1:VIN:w 3:EN:i | R 5:VOUT:W | B 2:GND:w | N 4",
            ),
            Part(
                "ME6211C33",
                "Low-dropout regulator 3.3 V 500 mA with enable, SOT-23-5",
                "regulator linear ldo me6211 3.3v sot-23-5 enable",
                SOT23_5,
                "L 1:VIN:w 3:CE:i | R 5:VOUT:W | B 2:VSS:w | N 4",
            ),
            Part(
                "MIC5205-3.3",
                "Low-noise low-dropout regulator 3.3 V 150 mA with enable, SOT-23-5",
                "regulator linear ldo mic5205 3.3v sot-23-5 enable low noise",
                SOT23_5,
                "L 1:IN:w 3:EN:i | R 5:OUT:W 4:BP:p | B 2:GND:w",
            ),
            Part(
                "LP2985-3.3",
                "Low-noise low-dropout regulator 3.3 V 150 mA with enable, SOT-23-5",
                "regulator linear ldo lp2985 3.3v sot-23-5 enable low noise",
                SOT23_5,
                "L 1:VIN:w 3:ON/~OFF:i | R 5:VOUT:W 4:BYPASS:p | B 2:GND:w",
            ),
            Part(
                "MCP1700_SOT-23",
                "Low-quiescent-current LDO 250 mA, SOT-23 (1 GND, 2 OUT, 3 IN)",
                "regulator linear ldo mcp1700 low quiescent sot-23 battery",
                SOT23,
                "L 3:VIN:w | R 2:VOUT:W | B 1:GND:w",
            ),
            Part(
                "MCP1700_TO-92",
                "Low-quiescent-current LDO 250 mA, TO-92 (1 GND, 2 IN, 3 OUT)",
                "regulator linear ldo mcp1700 low quiescent to-92 battery",
                TO92,
                "L 2:VIN:w | R 3:VOUT:W | B 1:GND:w",
            ),
            Part(
                "XC6206P332MR",
                "Low-quiescent-current LDO 3.3 V 200 mA, SOT-23 (1 GND, 2 OUT, 3 IN)",
                "regulator linear ldo xc6206 3.3v sot-23 662k",
                "Package_TO_SOT_SMD:SOT-23-3",
                "L 3:VIN:w | R 2:VOUT:W | B 1:VSS:w",
            ),
            // ---- switching regulators ---------------------------------------------------------
            Part(
                "LM2596S-5.0",
                "Step-down switching regulator 5 V 3 A, 150 kHz, TO-263-5",
                "regulator switching buck step-down lm2596 5v to-263",
                TO263_5,
                "L 1:VIN:w 5:~ON/OFF:i | R 2:OUT:o 4:FB:i | B 3:GND:w",
            ),
            Part(
                "LM2596S-ADJ",
                "Adjustable step-down switching regulator 3 A, 150 kHz, TO-263-5",
                "regulator switching buck step-down lm2596 adjustable to-263",
                TO263_5,
                "L 1:VIN:w 5:~ON/OFF:i | R 2:OUT:o 4:FB:i | B 3:GND:w",
            ),
            Part(
                "MP1584EN",
                "Step-down switching regulator 3 A, 28 V input, SOIC-8 with exposed pad",
                "regulator switching buck step-down mp1584 mp1584en",
                "",
                "L 7:VIN:w 2:EN:i - 6:FREQ:p 3:COMP:p | R 8:BST:p 1:SW:o - 4:FB:i | B 5:GND:w",
            ),
            Part(
                "MT3608",
                "Step-up switching regulator 2 A switch, 1.2 MHz, SOT-23-6",
                "regulator switching boost step-up mt3608 sot-23-6",
                SOT23_6,
                "L 5:IN:w 4:EN:i | R 1:SW:p 3:FB:i | B 2:GND:w | N 6",
            ),
            Part(
                "MC34063A",
                "Switching regulator controller for buck, boost and inverting converters",
                "regulator switching buck boost inverting mc34063 mc34063a",
                "",
                "L 6:VCC:w 7:IPK:i 8:DRVC:c 3:CT:p | R 1:SWC:c 2:SWE:e - 5:FB:i | B 4:GND:w",
            ),
            Part(
                "XL4015",
                "Step-down switching regulator 5 A, 180 kHz, TO-263-5",
                "regulator switching buck step-down xl4015 to-263",
                TO263_5,
                "L 5:VIN:w | R 3:SW:o 2:FB:i 4:VC:p | B 1:GND:w",
            ),
            Part(
                "TPS5430",
                "Step-down switching regulator 3 A, 36 V input, SO-8 PowerPAD",
                "regulator switching buck step-down tps5430",
                "",
                "L 7:VIN:w 5:ENA:i | R 1:BOOT:p 8:PH:o - 4:VSENSE:i | B 6:GND:w 9:PAD:w | N 2 3",
            ),
            // ---- battery management -----------------------------------------------------------
            Part(
                "TP4056",
                "Single-cell Li-ion linear charger 1 A, SOP-8 with exposed pad",
                "battery charger li-ion lipo lithium tp4056 4.2v",
                "",
                "L 4:VCC:w 8:CE:i - 1:TEMP:i 2:PROG:p | R 5:BAT:W - 7:~CHRG:c 6:~STDBY:c | B 3:GND:w 9:EP:p",
            ),
            Part(
                "DW01A",
                "Single-cell Li-ion protection IC, SOT-23-6 (TD is a test pin, leave it open)",
                "battery protection li-ion lipo lithium dw01 dw01a overcharge overdischarge",
                SOT23_6,
                "L 5:VCC:w 2:CS:i 4:TD:p | R 1:OD:o 3:OC:o | B 6:GND:w",
            ),
            Part(
                "MCP73831",
                "Single-cell Li-ion/Li-polymer charge controller 500 mA, SOT-23-5",
                "battery charger li-ion lipo lithium mcp73831 4.2v",
                SOT23_5,
                "L 4:VDD:w 5:PROG:p | R 3:VBAT:W 1:STAT:t | B 2:VSS:w",
            ),
            // ---- protection -------------------------------------------------------------------
            Part(
                "USBLC6-2SC6",
                "ESD protection for two USB data lines and VBUS, SOT-23-6",
                "esd protection tvs usb usblc6 data line",
                SOT23_6,
                "L 1:IO1:p 3:IO2:p | R 6:IO1:p 4:IO2:p | T 5:VBUS:p | B 2:GND:p",
            ),
            // ---- drivers ----------------------------------------------------------------------
            Part(
                "ULN2003A",
                "Seven Darlington sink drivers 500 mA 50 V with clamp diodes",
                "driver darlington array uln2003 uln2003a relay stepper sink",
                "",
                "L 1:I1:i 2:I2:i 3:I3:i 4:I4:i 5:I5:i 6:I6:i 7:I7:i | \
                 R 16:O1:c 15:O2:c 14:O3:c 13:O4:c 12:O5:c 11:O6:c 10:O7:c | T 9:COM:p | B 8:GND:w",
            ),
            Part(
                "ULN2803A",
                "Eight Darlington sink drivers 500 mA 50 V with clamp diodes",
                "driver darlington array uln2803 uln2803a relay sink",
                "",
                "L 1:I1:i 2:I2:i 3:I3:i 4:I4:i 5:I5:i 6:I6:i 7:I7:i 8:I8:i | \
                 R 18:O1:c 17:O2:c 16:O3:c 15:O4:c 14:O5:c 13:O6:c 12:O7:c 11:O8:c | T 10:COM:p | B 9:GND:w",
            ),
            Part(
                "L293D",
                "Quadruple half-H driver 600 mA with clamp diodes, DIP-16",
                "motor driver h-bridge l293 l293d dc stepper",
                "Package_DIP:DIP-16_W7.62mm",
                "L 1:EN1,2:i 2:1A:i 7:2A:i - 9:EN3,4:i 10:3A:i 15:4A:i | R 3:1Y:o 6:2Y:o - 11:3Y:o 14:4Y:o | \
                 T 16:VCC1:w 8:VCC2:w | B 4:GND:w 5:GND:w 12:GND:w 13:GND:w",
            ),
            Part(
                "L298N",
                "Dual full-bridge driver 2 A, Multiwatt15",
                "motor driver h-bridge l298 l298n dc stepper dual",
                "",
                "L 5:IN1:i 7:IN2:i 6:ENA:i - 10:IN3:i 12:IN4:i 11:ENB:i | \
                 R 2:OUT1:o 3:OUT2:o 1:SENSA:p - 13:OUT3:o 14:OUT4:o 15:SENSB:p | T 9:VSS:w 4:VS:w | B 8:GND:w",
            ),
            Part(
                "DRV8833",
                "Dual H-bridge motor driver 1.5 A, 2.7-10.8 V, TSSOP-16",
                "motor driver h-bridge drv8833 dc stepper dual low voltage",
                "",
                "L 16:AIN1:i 15:AIN2:i 9:BIN1:i 10:BIN2:i - 1:~SLEEP:i 8:~FAULT:c - 14:VINT:p 11:VCP:p | \
                 R 2:AOUT1:o 4:AOUT2:o 3:AISEN:p - 7:BOUT1:o 5:BOUT2:o 6:BISEN:p | T 12:VM:w | B 13:GND:w",
            ),
            Part(
                "TB6612FNG",
                "Dual H-bridge motor driver 1.2 A, 15 V, SSOP-24",
                "motor driver h-bridge tb6612 tb6612fng dc dual",
                "Package_SO:SSOP-24_5.3x8.2mm_P0.65mm",
                "L 23:PWMA:i 21:AIN1:i 22:AIN2:i - 15:PWMB:i 17:BIN1:i 16:BIN2:i - 19:STBY:i | \
                 R 1:AO1:o 2:AO1:o 5:AO2:o 6:AO2:o - 11:BO1:o 12:BO1:o 7:BO2:o 8:BO2:o | \
                 T 20:VCC:w 24:VM1:w 13:VM2:w 14:VM3:w | B 18:GND:w 3:PGND1:w 4:PGND1:w 9:PGND2:w 10:PGND2:w",
            ),
            Part(
                "A4988_Module",
                "Pololu-style A4988 stepper driver carrier, 2x8 pins (1-8: GND, VDD, 1B, 1A, 2A, 2B, GND, VMOT; 9-16: ENABLE to DIR; numbering of the KiCad Pololu breakout footprint)",
                "stepper motor driver a4988 pololu stepstick module carrier drv8825",
                "Module:Pololu_Breakout-16_15.2x20.3mm",
                "L 9:~ENABLE:i 10:MS1:i 11:MS2:i 12:MS3:i 13:~RESET:i 14:~SLEEP:i 15:STEP:i 16:DIR:i | \
                 R 3:1B:o 4:1A:o 5:2A:o 6:2B:o | T 8:VMOT:w 2:VDD:w | B 7:GND:w 1:GND:w",
            ),
        ],
    ));

    v.push(shunt_reference(
        "TL431_SOT-23",
        "Programmable shunt voltage reference, SOT-23, TI DBZ pinout (1 cathode, 2 reference, 3 anode); other vendors may differ",
        "1",
        "3",
        "2",
        SOT23,
    ));
    v.push(shunt_reference(
        "TL431_TO-92",
        "Programmable shunt voltage reference, TO-92 (1 reference, 2 anode, 3 cathode)",
        "3",
        "2",
        "1",
        TO92,
    ));
    v
}

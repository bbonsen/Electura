//! More drivers: motors, MOSFET gates, LEDs and arrays of switches.

use crate::builder::*;
use electura_core::Symbol;

const CAT: &str = "Power";
const OPTO: &str = "Opto";

const SOIC8: &str = "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm";
const SOIC16: &str = "Package_SO:SOIC-16_3.9x9.9mm_P1.27mm";
const HSOP8: &str = "Package_SO:HTSOP-8-1EP_3.9x4.9mm_P1.27mm_EP2.4x3.2mm";
const HTSSOP28: &str = "Package_SO:HTSSOP-28-1EP_4.4x9.7mm_P0.65mm_EP3.4x9.5mm";
const QFN28: &str = "Package_DFN_QFN:QFN-28-1EP_5x5mm_P0.5mm_EP3.35x3.35mm";
const SOT23_5: &str = "Package_TO_SOT_SMD:SOT-23-5";
const SOT23_6: &str = "Package_TO_SOT_SMD:SOT-23-6";
const DIP8: &str = "Package_DIP:DIP-8_W7.62mm";
const DIP14: &str = "Package_DIP:DIP-14_W7.62mm";
const DIP16: &str = "Package_DIP:DIP-16_W7.62mm";
const DIP18: &str = "Package_DIP:DIP-18_W7.62mm";
const DIP20: &str = "Package_DIP:DIP-20_W7.62mm";

fn motors() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "DRV8871",
                "Brushed-motor driver 6.5 to 45 V, 3.6 A, current limit by a resistor, SOIC-8 with exposed pad",
                "motor driver h-bridge brushed dc drv8871 drv8871dda",
                HSOP8,
                "L 3:IN1:i 2:IN2:i 4:ILIM:p | R 6:OUT1:o 8:OUT2:o | T 5:VM:w | B 1:GND:w 7:PGND:w 9:EP:w",
            ),
            Part(
                "DRV8870",
                "Brushed-motor driver 6.5 to 45 V, 3.6 A, with current regulation, SOIC-8 with exposed pad",
                "motor driver h-bridge brushed dc drv8870 drv8870dda",
                HSOP8,
                "L 3:IN1:i 2:IN2:i 4:VREF:i | R 6:OUT1:o 8:OUT2:o 7:ISEN:p | T 5:VM:w | B 1:GND:w 9:EP:w",
            ),
            Part(
                "DRV8837",
                "Brushed-motor driver 0 to 11 V, 1.8 A, WSON-8",
                "motor driver h-bridge brushed dc low voltage battery drv8837 drv8837dsg wson-8",
                "Package_SON:Texas_DSG0008A_WSON-8-1EP_2x2mm_P0.5mm_EP0.9x1.6mm",
                "L 6:IN1:i 5:IN2:i 7:~SLEEP:i | R 2:OUT1:o 3:OUT2:o | T 1:VM:w 8:VCC:w | B 4:GND:w 9:EP:w",
            ),
            Part(
                "A4950",
                "Brushed-motor driver 8 to 40 V, 3.5 A, with current regulation, SOIC-8 with exposed pad",
                "motor driver h-bridge brushed dc a4950 allegro",
                HSOP8,
                "L 3:IN1:i 2:IN2:i 4:VREF:i | R 6:OUT1:o 8:OUT2:o 7:LSS:p | T 5:VBB:w | B 1:GND:w 9:EP:w",
            ),
            Part(
                "SN754410",
                "Quadruple half-H driver 1 A, DIP-16 (the pads of the L293D)",
                "motor driver h-bridge sn754410 l293 l293d dc stepper dip-16",
                DIP16,
                "L 1:EN1,2:i 2:1A:i 7:2A:i - 9:EN3,4:i 10:3A:i 15:4A:i | R 3:1Y:o 6:2Y:o - 11:3Y:o 14:4Y:o | \
                 T 16:VCC1:w 8:VCC2:w | B 4:GND:w 5:GND:w 12:GND:w 13:GND:w",
            ),
            Part(
                "TMC2209",
                "Silent stepper-motor driver 4.75 to 29 V, 2 A, with UART and stall detection, QFN-28",
                "stepper motor driver microstepping silent stealthchop stallguard trinamic tmc2209 tmc2209-la 3d printer qfn-28",
                QFN28,
                "L 16:STEP:i 19:DIR:i 2:~EN:i 20:STDBY:i - 14:PDN_UART:b 9:MS1_AD0:i 10:MS2_AD1:i 7:SPREAD:i 13:CLK:i 17:VREF:i - 11:DIAG:o 12:INDEX:o | \
                 R 24:OA1:o 21:OA2:o 23:BRA:p - 26:OB1:o 1:OB2:o 27:BRB:p - 5:CPI:p 4:CPO:p 6:VCP:p 8:5VOUT:p | \
                 T 22:VS:w 28:VS:w 15:VCC_IO:w | B 3:GND:w 18:GND:w 29:EP:w | N 25",
            ),
            Part(
                "TMC2208",
                "Silent stepper-motor driver 4.75 to 36 V, 1.2 A, with UART, QFN-28",
                "stepper motor driver microstepping silent stealthchop trinamic tmc2208 tmc2208-la 3d printer qfn-28",
                QFN28,
                "L 16:STEP:i 19:DIR:i 2:~EN:i - 14:PDN_UART:b 9:MS1:i 10:MS2:i 13:CLK:i 17:VREF:i - 11:DIAG:o 12:INDEX:o | \
                 R 24:OA1:o 21:OA2:o 23:BRA:p - 26:OB1:o 1:OB2:o 27:BRB:p - 5:CPI:p 4:CPO:p 6:VCP:p 8:5VOUT:p | \
                 T 22:VS:w 28:VS:w 15:VCC_IO:w | B 3:GND:w 18:GND:w 29:EP:w | N 7 20 25",
            ),
            Part(
                "DRV8825_Module",
                "Pololu-style DRV8825 stepper driver carrier, 2x8 pins (numbering as with A4988_Module)",
                "stepper motor driver drv8825 pololu stepstick module carrier 3d printer",
                "Module:Pololu_Breakout-16_15.2x20.3mm",
                "L 9:~ENABLE:i 10:M0:i 11:M1:i 12:M2:i 13:~RESET:i 14:~SLEEP:i 15:STEP:i 16:DIR:i | \
                 R 3:A2:o 4:A1:o 5:B1:o 6:B2:o 2:~FAULT:c | T 8:VMOT:w | B 7:GND:w 1:GND:w",
            ),
            Part(
                "DRV2605L",
                "Haptic driver for vibration motors with a library of effects, I2C, VSSOP-10",
                "haptic driver vibration motor erm lra i2c drv2605 drv2605l vssop-10",
                "Package_SO:MSOP-10_3x3mm_P0.5mm",
                "L 3:SDA:b 2:SCL:i 4:IN/TRIG:i 5:EN:i | R 7:OUT+:o 9:OUT-:o 1:REG:p | T 10:VDD:w 6:VDD/NC:w | B 8:GND:w",
            ),
        ],
    )
}

fn gates() -> Vec<Symbol> {
    let mut v = Vec::new();
    // Half-bridge drivers with a floating high side, 600 V unless the text says otherwise.
    for (name, description, keywords, table) in [
        ("IR2104", "Half-bridge gate driver 600 V, one input with shutdown, SOIC-8 / DIP-8", "ir2104 irs2104", "L 2:IN:i 3:~SD:i | R 8:VB:p 7:HO:o 6:VS:p 5:LO:o | T 1:VCC:w | B 4:COM:w"),
        ("IR2101", "High- and low-side gate driver 600 V, two inputs, SOIC-8 / DIP-8", "ir2101 irs2101", "L 2:HIN:i 3:LIN:i | R 8:VB:p 7:HO:o 6:VS:p 5:LO:o | T 1:VCC:w | B 4:COM:w"),
        ("IR2184", "Half-bridge gate driver 600 V, 1.9 A, one input with shutdown, SOIC-8 / DIP-8", "ir2184 irs2184", "L 1:IN:i 2:~SD:i | R 8:VB:p 7:HO:o 6:VS:p 4:LO:o | T 5:VCC:w | B 3:COM:w"),
        ("LM5109B", "High- and low-side gate driver 90 V, 1 A, two inputs, SOIC-8", "lm5109 lm5109b", "L 2:HI:i 3:LI:i | R 8:HB:p 7:HO:o 6:HS:p 5:LO:o | T 1:VDD:w | B 4:VSS:w"),
    ] {
        v.push(
            ic(name, CAT, description, &format!("gate driver mosfet igbt half-bridge bootstrap high side {keywords}"), table).with_fp(SOIC8),
        );
    }
    v.extend(build(
        CAT,
        &[
            Part(
                "IR2110",
                "High- and low-side gate driver 500 V, 2 A, with shutdown, DIP-14",
                "gate driver mosfet igbt half-bridge bootstrap high side ir2110 ir2113 irs2110 dip-14",
                DIP14,
                "L 10:HIN:i 12:LIN:i 11:SD:i | R 6:VB:p 7:HO:o 5:VS:p 1:LO:o | T 9:VDD:w 3:VCC:w | B 13:VSS:w 2:COM:w | N 4 8 14",
            ),
            Part(
                "HIP4081A",
                "Full-bridge gate driver 80 V, 2.5 A, for four N-channel MOSFETs, DIP-20",
                "gate driver mosfet full-bridge h-bridge bootstrap hip4081 hip4081a motor dip-20",
                DIP20,
                "L 7:AHI:i 6:ALI:i 2:BHI:i 5:BLI:i 3:DIS:i - 8:HDEL:p 9:LDEL:p | \
                 R 10:AHB:p 11:AHO:o 12:AHS:p 13:ALO:o 14:ALS:p - 1:BHB:p 20:BHO:o 19:BHS:p 18:BLO:o 17:BLS:p | T 16:VDD:w 15:VCC:w | B 4:VSS:w",
            ),
            Part(
                "UCC27524",
                "Dual low-side gate driver 5 A, with enables, SOIC-8",
                "gate driver mosfet low side dual ucc27524 ucc27524a ucc27524d soic-8",
                SOIC8,
                "L 2:INA:i 4:INB:i 1:ENA:i 8:ENB:i | R 7:OUTA:o 5:OUTB:o | T 6:VDD:w | B 3:GND:w",
            ),
            Part(
                "TC4427",
                "Dual low-side gate driver 1.5 A, SOIC-8 / DIP-8",
                "gate driver mosfet low side dual tc4427 tc4427a mic4427 mcp1402 soic-8",
                SOIC8,
                "L 2:INA:i 4:INB:i | R 7:OUTA:o 5:OUTB:o | T 6:VDD:w | B 3:GND:w | N 1 8",
            ),
            Part(
                "TC4420",
                "Low-side gate driver 6 A, non-inverting, SOIC-8 / DIP-8",
                "gate driver mosfet low side tc4420 tc4422 mic4420 dip-8",
                DIP8,
                "L 2:IN:i | R 6:OUT:o 7:OUT:o | T 1:VDD:w 8:VDD:w | B 4:GND:w 5:GND:w | N 3",
            ),
            Part(
                "MCP1416",
                "Low-side gate driver 1.5 A, non-inverting, SOT-23-5",
                "gate driver mosfet low side mcp1416 sot-23-5",
                SOT23_5,
                "L 3:IN:i | R 5:OUT:o | T 2:VDD:w | B 4:GND:w | N 1",
            ),
            Part(
                "UCC27511A",
                "Low-side gate driver 4 A source, 8 A sink, separate outputs, SOT-23-6",
                "gate driver mosfet low side ucc27511 ucc27511a ucc27511adbv sot-23-6",
                SOT23_6,
                "L 6:IN+:i 5:IN-:i | R 2:OUTH:o 3:OUTL:o | T 1:VDD:w | B 4:GND:w",
            ),
        ],
    ));
    v
}

fn arrays() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "ULN2004A",
                "Seven Darlington sink drivers 500 mA 50 V with clamp diodes, for 6 to 15 V logic, DIP-16",
                "driver darlington array uln2004 uln2004a relay sink cmos dip-16",
                DIP16,
                "L 1:I1:i 2:I2:i 3:I3:i 4:I4:i 5:I5:i 6:I6:i 7:I7:i | R 16:O1:c 15:O2:c 14:O3:c 13:O4:c 12:O5:c 11:O6:c 10:O7:c | T 9:COM:p | B 8:GND:w",
            ),
            Part(
                "TBD62783A",
                "Eight MOSFET source drivers 500 mA 50 V with clamp diodes, DIP-18 (high-side companion of the ULN2803)",
                "driver source high side array tbd62783 tbd62783a udn2981 relay led dip-18",
                DIP18,
                "L 1:I1:i 2:I2:i 3:I3:i 4:I4:i 5:I5:i 6:I6:i 7:I7:i 8:I8:i | \
                 R 18:O1:o 17:O2:o 16:O3:o 15:O4:o 14:O5:o 13:O6:o 12:O7:o 11:O8:o | T 9:VCC:w | B 10:GND:w",
            ),
        ],
    )
}

fn leds() -> Vec<Symbol> {
    // Outputs in a row: the first pad, the number of its output, and how many.
    let outputs = |pad: u32, number: u32, count: u32| (0..count).map(|i| format!("{}:OUT{}:c", pad + i, number + i)).collect::<Vec<_>>().join(" ");
    let mut v = vec![
        ic(
            "TLC5940NT",
            CAT,
            "LED driver, 16 constant-current sinks with 12-bit brightness, DIP-28",
            "led driver pwm constant current sink 16 channel tlc5940 tlc5940nt dip-28",
            &format!(
                "L 26:SIN:i 25:SCLK:i 24:XLAT:i 23:BLANK:i 18:GSCLK:i - 27:VPRG:i 19:DCPRG:i 20:IREF:p - 17:SOUT:o 16:~XERR:c | \
                 R 28:OUT0:c {} | T 21:VCC:w | B 22:GND:w",
                outputs(1, 1, 15)
            ),
        )
        .with_fp("Package_DIP:DIP-28_W7.62mm"),
        ic(
            "TLC5940PWP",
            CAT,
            "LED driver, 16 constant-current sinks with 12-bit brightness, HTSSOP-28",
            "led driver pwm constant current sink 16 channel tlc5940 tlc5940pwp htssop-28",
            &format!(
                "L 5:SIN:i 4:SCLK:i 3:XLAT:i 2:BLANK:i 25:GSCLK:i - 6:VPRG:i 26:DCPRG:i 27:IREF:p - 24:SOUT:o 23:~XERR:c | \
                 R {} | T 28:VCC:w | B 1:GND:w 29:EP:w",
                outputs(7, 0, 16)
            ),
        )
        .with_fp(HTSSOP28),
        ic(
            "TLC5947",
            CAT,
            "LED driver, 24 constant-current sinks with 12-bit brightness and its own clock, HTSSOP-32",
            "led driver pwm constant current sink 24 channel tlc5947 tlc5947dap htssop-32",
            &format!(
                "L 4:SIN:i 3:SCLK:i 30:XLAT:i 2:BLANK:i - 31:IREF:p - 29:SOUT:o | R {} | T 32:VCC:w | B 1:GND:w 33:EP:w",
                outputs(5, 0, 24)
            ),
        ),
        ic(
            "TLC5916",
            CAT,
            "LED driver, 8 constant-current sinks 120 mA, SOIC-16 / DIP-16",
            "led driver constant current sink shift register 8 channel tlc5916 tlc5917 soic-16",
            &format!("L 2:SDI:i 3:CLK:i 4:LE:i 13:~OE:i - 15:R-EXT:p - 14:SDO:o | R {} | T 16:VDD:w | B 1:GND:w", outputs(5, 0, 8)),
        )
        .with_fp(SOIC16),
        ic(
            "STP16CP05",
            CAT,
            "LED driver, 16 constant-current sinks 100 mA, SOIC-24",
            "led driver constant current sink shift register 16 channel stp16cp05 st soic-24",
            &format!("L 2:SDI:i 3:CLK:i 4:LE:i 21:~OE:i - 23:R-EXT:p - 22:SDO:o | R {} | T 24:VDD:w | B 1:GND:w", outputs(5, 0, 16)),
        )
        .with_fp("Package_SO:SOIC-24W_7.5x15.4mm_P1.27mm"),
    ];
    v.extend(build(
        CAT,
        &[
            Part(
                "WS2811",
                "Addressable driver for one RGB LED, three constant-current sinks, SOIC-8",
                "led driver rgb addressable neopixel ws2811 soic-8",
                SOIC8,
                "L 6:DIN:i 7:SET:i | R 1:OUTR:c 2:OUTG:c 3:OUTB:c - 5:DOUT:o | T 8:VDD:w | B 4:GND:w",
            ),
            Part(
                "AL8860",
                "Step-down LED driver 4.5 to 40 V, 1.5 A, dimmable, SOT-23-5",
                "led driver buck constant current high power dimmable al8860 pt4115 sot-23-5",
                SOT23_5,
                "L 5:VIN:w 3:CTRL:i | R 4:SET:i 1:SW:p | B 2:GND:w",
            ),
        ],
    ));
    let mut pixels = build(
        OPTO,
        &[
            Part(
                "SK6812",
                "Addressable RGB LED with integrated driver, 5050 package (1 VSS, 2 DIN, 3 VDD, 4 DOUT)",
                "led rgb rgbw addressable neopixel sk6812 pixel smart",
                "",
                "L 2:DIN:i | R 4:DOUT:o | T 3:VDD:w | B 1:VSS:w",
            ),
            Part(
                "SK6812MINI",
                "Addressable RGB LED with integrated driver, 3535 package (1 DOUT, 2 VSS, 3 DIN, 4 VDD)",
                "led rgb addressable neopixel sk6812 sk6812mini ws2812b-mini 3535 pixel smart",
                "LED_SMD:LED_SK6812MINI_PLCC4_3.5x3.5mm_P1.75mm",
                "L 3:DIN:i | R 1:DOUT:o | T 4:VDD:w | B 2:VSS:w",
            ),
            Part(
                "WS2812B-2020",
                "Addressable RGB LED with integrated driver, 2 x 2 mm (1 DOUT, 2 VSS, 3 DIN, 4 VDD)",
                "led rgb addressable neopixel ws2812 ws2812b-2020 pixel smart",
                "LED_SMD:LED_WS2812B-2020_PLCC4_2.0x2.0mm",
                "L 3:DIN:i | R 1:DOUT:o | T 4:VDD:w | B 2:VSS:w",
            ),
            Part(
                "APA102",
                "Addressable RGB LED with clock and data, 5050 package",
                "led rgb addressable dotstar apa102 sk9822 spi pixel smart",
                "LED_SMD:LED_RGB_5050-6",
                "L 1:DI:i 2:CI:i | R 6:DO:o 5:CO:o | T 4:VDD:w | B 3:GND:w",
            ),
        ],
    );
    for s in &mut pixels {
        s.prefix = "D".to_string();
    }
    v.extend(pixels);
    v
}

/// Optocouplers with a logic or gate-drive output, drawn as boxes like the 6N137.
fn couplers() -> Vec<Symbol> {
    build(
        OPTO,
        &[
            Part(
                "6N136",
                "Optocoupler 1 MBd with photodiode and transistor, DIP-8",
                "optocoupler optoisolator opto isolator high speed 6n136 6n135 dip-8",
                DIP8,
                "L 2:A:p 3:K:p | R 6:VO:c 7:VB:p | T 8:VCC:w | B 5:GND:w | N 1 4",
            ),
            Part(
                "6N138",
                "Optocoupler with Darlington output and high gain, 300 kBd, DIP-8 (MIDI inputs)",
                "optocoupler optoisolator opto isolator darlington midi 6n138 6n139 dip-8",
                DIP8,
                "L 2:A:p 3:K:p | R 6:VO:c 7:VB:p | T 8:VCC:w | B 5:GND:w | N 1 4",
            ),
            Part(
                "6N139",
                "Optocoupler with Darlington output and high gain, low input current, DIP-8",
                "optocoupler optoisolator opto isolator darlington midi 6n139 6n138 dip-8",
                DIP8,
                "L 2:A:p 3:K:p | R 6:VO:c 7:VB:p | T 8:VCC:w | B 5:GND:w | N 1 4",
            ),
            Part(
                "H11L1",
                "Optocoupler with Schmitt-trigger output 1 MHz, DIP-6",
                "optocoupler optoisolator opto isolator schmitt trigger logic midi h11l1 h11l1m dip-6",
                "Package_DIP:DIP-6_W7.62mm",
                "L 1:A:p 2:K:p | R 4:VO:c | T 6:VCC:w | B 5:GND:w | N 3",
            ),
            Part(
                "HCPL-3120",
                "Gate-drive optocoupler 2.5 A for MOSFETs and IGBTs, DIP-8",
                "optocoupler optoisolator opto isolator gate driver mosfet igbt hcpl-3120 hcpl3120 acpl-3120 dip-8",
                DIP8,
                "L 2:A:p 3:K:p | R 6:VO:o 7:VO:o | T 8:VCC:w | B 5:VEE:w | N 1 4",
            ),
            Part(
                "TLP250",
                "Gate-drive optocoupler 1.5 A for MOSFETs and IGBTs, DIP-8",
                "optocoupler optoisolator opto isolator gate driver mosfet igbt tlp250 tlp250h dip-8",
                DIP8,
                "L 2:A:p 3:K:p | R 6:VO:o 7:VO:o | T 8:VCC:w | B 5:GND:w | N 1 4",
            ),
        ],
    )
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = motors();
    v.extend(gates());
    v.extend(arrays());
    v.extend(leds());
    v.extend(couplers());
    v
}

//! Microcontrollers whose pins come in ports, written as the list of their pads in pad order.
//!
//! A data sheet numbers the pads round the package, so a list in that order is the easiest to
//! read next to it and the hardest to get wrong. The box is laid out from the names: supplies at
//! the top, grounds at the bottom, what is not a port first on the left, and then the ports.

use crate::builder::*;
use electura_core::{PinType, Side, Symbol};

const CAT: &str = "MCU";

const SOIC8: &str = "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm";
const SOIC14: &str = "Package_SO:SOIC-14_3.9x8.7mm_P1.27mm";
const SOIC16: &str = "Package_SO:SOIC-16_3.9x9.9mm_P1.27mm";
const SOIC20: &str = "Package_SO:SOIC-20W_7.5x12.8mm_P1.27mm";
const TSSOP20: &str = "Package_SO:TSSOP-20_4.4x6.5mm_P0.65mm";
const DIP8: &str = "Package_DIP:DIP-8_W7.62mm";
const DIP14: &str = "Package_DIP:DIP-14_W7.62mm";
const DIP18: &str = "Package_DIP:DIP-18_W7.62mm";
const DIP20: &str = "Package_DIP:DIP-20_W7.62mm";
const DIP28: &str = "Package_DIP:DIP-28_W7.62mm";
const DIP40: &str = "Package_DIP:DIP-40_W15.24mm";
const LQFP32: &str = "Package_QFP:LQFP-32_7x7mm_P0.8mm";
const LQFP48: &str = "Package_QFP:LQFP-48_7x7mm_P0.5mm";
const LQFP64: &str = "Package_QFP:LQFP-64_10x10mm_P0.5mm";
const LQFP100: &str = "Package_QFP:LQFP-100_14x14mm_P0.5mm";
const TQFP32: &str = "Package_QFP:TQFP-32_7x7mm_P0.8mm";
const TQFP44: &str = "Package_QFP:TQFP-44_10x10mm_P0.8mm";
const TQFP48: &str = "Package_QFP:TQFP-48_7x7mm_P0.5mm";
const TQFP100: &str = "Package_QFP:TQFP-100_14x14mm_P0.5mm";
const QFN32_5: &str = "Package_DFN_QFN:QFN-32-1EP_5x5mm_P0.5mm_EP3.45x3.45mm";
const QFN48_7: &str = "Package_DFN_QFN:QFN-48-1EP_7x7mm_P0.5mm_EP5.6x5.6mm";

/// `PA0..PA7` written out; the numbers may run down and keep their leading zeros.
fn expand(token: &str) -> Vec<String> {
    let Some((first, last)) = token.split_once("..") else { return vec![token.to_string()] };
    let split = |s: &str| {
        let at = s.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + 1);
        (s[..at].to_string(), s[at..].to_string())
    };
    let ((prefix, a), (other, b)) = (split(first), split(last));
    assert_eq!(prefix, other, "bad range `{token}`");
    let (from, to): (i32, i32) = (a.parse().unwrap(), b.parse().unwrap());
    let step = if to < from { -1 } else { 1 };
    (0..=(to - from).abs()).map(|i| format!("{prefix}{:0w$}", from + i * step, w = a.len())).collect()
}

/// The port a pin belongs to (`PA`, `RB`, `P0.`, `GPIO`), or nothing for a pin with a job of its own.
fn port(name: &str) -> Option<String> {
    let main = name.trim_start_matches('~').split('/').next().unwrap_or_default();
    let at = main.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = main.split_at(at);
    let known = letters == "P"
        || letters == "GPIO"
        || letters == "GP"
        || letters == "IO"
        || (letters.len() == 2 && (letters.starts_with('P') || letters.starts_with('R')));
    if !known {
        return None;
    }
    Some(match digits.split_once('.') {
        Some((n, _)) => format!("{letters}{n}."),
        None => letters.to_string(),
    })
}

fn kind_of(name: &str) -> PinType {
    let main = name.trim_start_matches('~').split('/').next().unwrap_or_default();
    let starts = |list: &[&str]| list.iter().any(|p| main.starts_with(p));
    if main == "NC" {
        PinType::Nc
    } else if starts(&["VREF", "AREF", "VCAP", "VDDCORE", "DEC", "UCAP"]) {
        PinType::Passive
    } else if starts(&["VDD", "VCC", "AVCC", "AVDD", "VBAT", "IOVDD", "DVDD", "DVCC", "VSS", "GND", "DVSS", "VPP"]) {
        PinType::PowerIn
    } else if starts(&["NRST", "RESET", "RST", "RUN", "BOOT", "MCLR", "XIN", "XTAL1", "CHIP_EN", "TEST"]) {
        PinType::Input
    } else if starts(&["XOUT", "XTAL2"]) {
        PinType::Output
    } else {
        PinType::Bidirectional
    }
}

/// A microcontroller from the names of its pads in pad order. A name may end in `:type` (letters
/// of the pin table in `builder`) where the name alone does not tell.
fn mcu(name: &str, description: &str, keywords: &str, footprint: &str, pads: &str) -> Symbol {
    let mut pins: Vec<BoxPin> = Vec::new();
    for token in pads.split_whitespace() {
        let (body, kind) = match token.rsplit_once(':') {
            Some((body, letter)) => (body, Some(parse_pins(&format!("L 1:x:{letter}"))[0].kind)),
            None => (token, None),
        };
        for name in expand(body) {
            let kind = kind.unwrap_or_else(|| kind_of(&name));
            let number = (pins.len() + 1).to_string();
            pins.push(BoxPin { number, name, kind, side: Side::Left, inverted: false, clock: false, gap: false });
        }
    }

    let (supplies, signals): (Vec<BoxPin>, Vec<BoxPin>) = pins.into_iter().partition(|p| p.kind == PinType::PowerIn);
    let (idle, signals): (Vec<BoxPin>, Vec<BoxPin>) = signals.into_iter().partition(|p| p.kind == PinType::Nc);
    // Ports in the order of the alphabet, pins with a job of their own before them.
    let mut groups: Vec<(Option<String>, Vec<BoxPin>)> = Vec::new();
    for p in signals {
        let key = port(&p.name);
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, list)) => list.push(p),
            None => groups.push((key, vec![p])),
        }
    }
    groups.sort_by(|a, b| a.0.cmp(&b.0));
    for (key, list) in &mut groups {
        if let Some(key) = key {
            let bit = |p: &BoxPin| -> u32 {
                let rest = p.name.trim_start_matches('~').strip_prefix(key.as_str()).unwrap_or_default();
                rest.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)
            };
            list.sort_by_key(bit);
        }
        list[0].gap = true;
    }
    groups[0].1[0].gap = false;

    // Break to the right-hand side between two groups where that is about even, otherwise within one.
    let total: usize = groups.iter().map(|(_, l)| l.len()).sum();
    let mut seen = 0;
    let mut best = total.div_ceil(2);
    let mut distance = total / 6 + 1;
    for (_, list) in &groups {
        seen += list.len();
        let off = (2 * seen).abs_diff(total) / 2;
        if off < distance {
            (best, distance) = (seen, off);
        }
    }
    let mut out: Vec<BoxPin> = groups.into_iter().flat_map(|(_, l)| l).collect();
    for p in &mut out[best..] {
        p.side = Side::Right;
    }
    if let Some(p) = out.get_mut(best) {
        p.gap = false;
    }
    for mut p in supplies {
        let main = p.name.trim_start_matches('~');
        p.side = if main.contains("VSS") || main.contains("GND") { Side::Bottom } else { Side::Top };
        out.push(p);
    }
    let idle: Vec<String> = idle.into_iter().map(|p| p.number).collect();
    let symbol = ic_from_pins(name, CAT, description, keywords, out, &idle);
    if footprint.is_empty() { symbol } else { symbol.with_fp(footprint) }
}

/// Name, description, keywords, footprint and the pads in order.
type Row = (&'static str, &'static str, &'static str, &'static str, &'static str);

const STM32: &[Row] = &[
    ("STM32F030K6T6", "Arm Cortex-M0 microcontroller, 48 MHz, 32 KB flash, LQFP-32", "f0 value line", LQFP32,
        "VDD PF0/OSC_IN PF1/OSC_OUT NRST VDDA PA0..PA7 PB0 PB1 VSS VDD PA8..PA12 PA13/SWDIO PA14/SWCLK PA15 PB3..PB7 BOOT0 VSS"),
    ("STM32F030C8T6", "Arm Cortex-M0 microcontroller, 48 MHz, 64 KB flash, LQFP-48", "f0 value line", LQFP48,
        "VDD PC13 PC14/OSC32_IN PC15/OSC32_OUT PF0/OSC_IN PF1/OSC_OUT NRST VSSA VDDA PA0..PA7 PB0..PB2 PB10 PB11 VSS VDD \
         PB12..PB15 PA8..PA12 PA13/SWDIO PF6 PF7 PA14/SWCLK PA15 PB3..PB7 BOOT0 PB8 PB9 VSS VDD"),
    ("STM32F042F6P6", "Arm Cortex-M0 microcontroller with crystal-less USB and CAN, 48 MHz, 32 KB flash, TSSOP-20", "f0 usb can", TSSOP20,
        "BOOT0/PB8:b PF0/OSC_IN PF1/OSC_OUT NRST VDDA PA0..PA7 PB1 VSS VDD PA9/PA11/USB_DM PA10/PA12/USB_DP PA13/SWDIO PA14/SWCLK"),
    ("STM32F042K6T6", "Arm Cortex-M0 microcontroller with crystal-less USB and CAN, 48 MHz, 32 KB flash, LQFP-32", "f0 usb can nucleo", LQFP32,
        "VDD PF0/OSC_IN PF1/OSC_OUT NRST VDDA PA0..PA7 PB0 PB1 VSS VDDIO2 PA8..PA10 PA11/USB_DM PA12/USB_DP PA13/SWDIO \
         PA14/SWCLK PA15 PB3..PB7 PB8/BOOT0 VSS"),
    ("STM32F072CBT6", "Arm Cortex-M0 microcontroller with crystal-less USB and CAN, 48 MHz, 128 KB flash, LQFP-48", "f0 usb can", LQFP48,
        "VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT PF0/OSC_IN PF1/OSC_OUT NRST VSSA VDDA PA0..PA7 PB0..PB2 PB10 PB11 VSS VDD \
         PB12..PB15 PA8..PA10 PA11/USB_DM PA12/USB_DP PA13/SWDIO VSS VDDIO2 PA14/SWCLK PA15 PB3..PB7 BOOT0 PB8 PB9 VSS VDD"),
    ("STM32F072RBT6", "Arm Cortex-M0 microcontroller with crystal-less USB and CAN, 48 MHz, 128 KB flash, LQFP-64", "f0 usb can nucleo", LQFP64,
        "VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT PF0/OSC_IN PF1/OSC_OUT NRST PC0..PC3 VSSA VDDA PA0..PA3 VSS VDD PA4..PA7 PC4 PC5 \
         PB0..PB2 PB10 PB11 VSS VDD PB12..PB15 PC6..PC9 PA8..PA10 PA11/USB_DM PA12/USB_DP PA13/SWDIO VSS VDDIO2 PA14/SWCLK PA15 \
         PC10..PC12 PD2 PB3..PB7 BOOT0 PB8 PB9 VSS VDD"),
    ("STM32F103CBT6", "Arm Cortex-M3 microcontroller, 72 MHz, 128 KB flash, USB and CAN, LQFP-48", "f1 blue pill usb can", LQFP48,
        "VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT PD0/OSC_IN PD1/OSC_OUT NRST VSSA VDDA PA0..PA7 PB0 PB1 PB2/BOOT1 PB10 PB11 VSS VDD \
         PB12..PB15 PA8..PA10 PA11/USB_DM PA12/USB_DP PA13/SWDIO VSS VDD PA14/SWCLK PA15 PB3..PB7 BOOT0 PB8 PB9 VSS VDD"),
    ("STM32F103RBT6", "Arm Cortex-M3 microcontroller, 72 MHz, 128 KB flash, USB and CAN, LQFP-64", "f1 nucleo usb can", LQFP64, F103R),
    ("STM32F103RCT6", "Arm Cortex-M3 microcontroller, 72 MHz, 256 KB flash, USB and CAN, LQFP-64", "f1 usb can", LQFP64, F103R),
    ("STM32F103VET6", "Arm Cortex-M3 microcontroller, 72 MHz, 512 KB flash, USB and CAN, LQFP-100", "f1 usb can", LQFP100,
        "PE2..PE6 VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT VSS VDD OSC_IN:i OSC_OUT:o NRST PC0..PC3 VSSA VREF- VREF+ VDDA PA0..PA3 VSS \
         VDD PA4..PA7 PC4 PC5 PB0 PB1 PB2/BOOT1 PE7..PE15 PB10 PB11 VSS VDD PB12..PB15 PD8..PD15 PC6..PC9 PA8..PA10 PA11/USB_DM \
         PA12/USB_DP PA13/SWDIO NC VSS VDD PA14/SWCLK PA15 PC10..PC12 PD0..PD7 PB3..PB7 BOOT0 PB8 PB9 PE0 PE1 VSS VDD"),
    ("STM32F303K8T6", "Arm Cortex-M4F microcontroller, 72 MHz, 64 KB flash, fast ADC and comparators, LQFP-32", "f3 nucleo analog", LQFP32,
        "VDD PF0/OSC_IN PF1/OSC_OUT NRST VDDA/VREF+ PA0..PA7 PB0 PB1 VSS VDD PA8..PA12 PA13/SWDIO PA14/SWCLK PA15 PB3..PB7 BOOT0 VSS"),
    ("STM32F303CCT6", "Arm Cortex-M4F microcontroller, 72 MHz, 256 KB flash, fast ADC, op-amps, USB and CAN, LQFP-48", "f3 analog motor usb can", LQFP48,
        "VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT PF0/OSC_IN PF1/OSC_OUT NRST VSSA/VREF- VDDA/VREF+ PA0..PA7 PB0..PB2 PB10 PB11 VSS VDD \
         PB12..PB15 PA8..PA10 PA11/USB_DM PA12/USB_DP PA13/SWDIO VSS VDD PA14/SWCLK PA15 PB3..PB7 BOOT0 PB8 PB9 VSS VDD"),
    ("STM32F401CCU6", "Arm Cortex-M4F microcontroller, 84 MHz, 256 KB flash, USB, UFQFPN-48 (Black Pill)", "f4 black pill usb", QFN48_7, F4_C),
    ("STM32F411CEU6", "Arm Cortex-M4F microcontroller, 100 MHz, 512 KB flash, USB, UFQFPN-48 (Black Pill)", "f4 black pill usb", QFN48_7, F4_C),
    ("STM32F401RET6", "Arm Cortex-M4F microcontroller, 84 MHz, 512 KB flash, USB, LQFP-64", "f4 nucleo usb", LQFP64, F4_R),
    ("STM32F411RET6", "Arm Cortex-M4F microcontroller, 100 MHz, 512 KB flash, USB, LQFP-64", "f4 nucleo usb", LQFP64, F4_R),
    ("STM32F446RET6", "Arm Cortex-M4F microcontroller, 180 MHz, 512 KB flash, USB and CAN, LQFP-64", "f4 nucleo usb can", LQFP64, F4_R),
    ("STM32F405RGT6", "Arm Cortex-M4F microcontroller, 168 MHz, 1 MB flash, USB and CAN, LQFP-64", "f4 pyboard feather usb can", LQFP64,
        "VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT PH0/OSC_IN PH1/OSC_OUT NRST PC0..PC3 VSSA VDDA PA0..PA3 VSS VDD PA4..PA7 PC4 PC5 \
         PB0 PB1 PB2/BOOT1 PB10 PB11 VCAP_1 VDD PB12..PB15 PC6..PC9 PA8..PA10 PA11/USB_DM PA12/USB_DP PA13/SWDIO VCAP_2 VDD \
         PA14/SWCLK PA15 PC10..PC12 PD2 PB3..PB7 BOOT0 PB8 PB9 VSS VDD"),
    ("STM32F407VGT6", "Arm Cortex-M4F microcontroller, 168 MHz, 1 MB flash, USB, CAN and Ethernet, LQFP-100", "f4 discovery usb can ethernet", LQFP100,
        "PE2..PE6 VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT VSS VDD PH0/OSC_IN PH1/OSC_OUT NRST PC0..PC3 VDD VSSA VREF+ VDDA PA0..PA3 \
         VSS VDD PA4..PA7 PC4 PC5 PB0 PB1 PB2/BOOT1 PE7..PE15 PB10 PB11 VCAP_1 VDD PB12..PB15 PD8..PD15 PC6..PC9 PA8..PA10 \
         PA11/USB_DM PA12/USB_DP PA13/SWDIO VCAP_2 VSS VDD PA14/SWCLK PA15 PC10..PC12 PD0..PD7 PB3..PB7 BOOT0 PB8 PB9 PE0 PE1 VSS VDD"),
    ("STM32H743VIT6", "Arm Cortex-M7 microcontroller, 480 MHz, 2 MB flash, USB, CAN FD and Ethernet, LQFP-100", "h7 usb can ethernet", LQFP100,
        "PE2..PE6 VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT VSS VDD PH0/OSC_IN PH1/OSC_OUT NRST PC0 PC1 PC2_C PC3_C VSSA VREF+ VDDA PA0..PA3 \
         VSS VDD PA4..PA7 PC4 PC5 PB0..PB2 PE7..PE15 PB10 PB11 VCAP1 VSS VDD PB12..PB15 PD8..PD15 PC6..PC9 PA8..PA10 \
         PA11/USB_DM PA12/USB_DP PA13/SWDIO VCAP2 VSS VDD PA14/SWCLK PA15 PC10..PC12 PD0..PD7 PB3..PB7 BOOT0 PB8 PB9 PE0 PE1 VSS VDD"),
    ("STM32G030F6P6", "Arm Cortex-M0+ microcontroller, 64 MHz, 32 KB flash, TSSOP-20", "g0 value line", TSSOP20, G0_F),
    ("STM32G031F8P6", "Arm Cortex-M0+ microcontroller, 64 MHz, 64 KB flash, TSSOP-20", "g0", TSSOP20, G0_F),
    ("STM32G030K8T6", "Arm Cortex-M0+ microcontroller, 64 MHz, 64 KB flash, LQFP-32", "g0 value line", LQFP32, G0_K),
    ("STM32G031K8T6", "Arm Cortex-M0+ microcontroller, 64 MHz, 64 KB flash, LQFP-32", "g0 nucleo", LQFP32, G0_K),
    ("STM32G0B1KBT6", "Arm Cortex-M0+ microcontroller with USB and CAN FD, 64 MHz, 128 KB flash, LQFP-32", "g0 usb can", LQFP32, G0_K),
    ("STM32G030C8T6", "Arm Cortex-M0+ microcontroller, 64 MHz, 64 KB flash, LQFP-48", "g0 value line", LQFP48, G0_C),
    ("STM32G0B1CBT6", "Arm Cortex-M0+ microcontroller with USB and CAN FD, 64 MHz, 128 KB flash, LQFP-48", "g0 usb can", LQFP48, G0_C),
    ("STM32G431KBT6", "Arm Cortex-M4F microcontroller, 170 MHz, 128 KB flash, op-amps, USB and CAN FD, LQFP-32", "g4 analog motor usb can nucleo", LQFP32,
        "VDD PF0/OSC_IN PF1/OSC_OUT PG10/NRST PA0..PA7 PB0 VSSA VDDA VSS VDD PA8..PA10 PA11/USB_DM PA12/USB_DP PA13/SWDIO PA14/SWCLK \
         PA15 PB3..PB7 PB8/BOOT0 VSS"),
    ("STM32G431CBT6", "Arm Cortex-M4F microcontroller, 170 MHz, 128 KB flash, op-amps, USB and CAN FD, LQFP-48", "g4 analog motor usb can", LQFP48,
        "VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT PF0/OSC_IN PF1/OSC_OUT PG10/NRST PA0..PA7 PB0..PB2 VSSA VREF+ VDDA PB10 VSS VDD PB11 \
         PB12..PB15 PA8..PA10 PA11/USB_DM PA12/USB_DP VSS VDD PA13/SWDIO PA14/SWCLK PA15 PB3..PB7 PB8/BOOT0 PB9 VSS VDD"),
    ("STM32G431RBT6", "Arm Cortex-M4F microcontroller, 170 MHz, 128 KB flash, op-amps, USB and CAN FD, LQFP-64", "g4 analog motor usb can nucleo", LQFP64, G4_R),
    ("STM32G474RET6", "Arm Cortex-M4F microcontroller, 170 MHz, 512 KB flash, high-resolution timer, USB and CAN FD, LQFP-64", "g4 analog motor power usb can nucleo", LQFP64, G4_R),
    ("STM32L031F6P6", "Arm Cortex-M0+ ultra-low-power microcontroller, 32 MHz, 32 KB flash, TSSOP-20", "l0 low power", TSSOP20,
        "BOOT0 PC14/OSC32_IN PC15/OSC32_OUT NRST VDDA PA0..PA7 PB1 VSS VDD PA9 PA10 PA13/SWDIO PA14/SWCLK"),
    ("STM32L031K6T6", "Arm Cortex-M0+ ultra-low-power microcontroller, 32 MHz, 32 KB flash, LQFP-32", "l0 low power nucleo", LQFP32,
        "VDD PC14/OSC32_IN PC15/OSC32_OUT NRST VDDA PA0..PA7 PB0 PB1 VSS VDD PA8..PA12 PA13/SWDIO PA14/SWCLK PA15 PB3..PB7 BOOT0 VSS"),
    ("STM32L432KCU6", "Arm Cortex-M4F low-power microcontroller, 80 MHz, 256 KB flash, USB and CAN, UFQFPN-32", "l4 low power usb can nucleo",
        QFN32_5,
        "VDD PC14/OSC32_IN PC15/OSC32_OUT NRST VDDA/VREF+ PA0..PA7 PB0 PB1 VSS VDD PA8..PA10 PA11/USB_DM PA12/USB_DP PA13/SWDIO PA14/SWCLK \
         PA15 PB3..PB7 PH3/BOOT0 VSS VSS"),
    ("STM32L476RGT6", "Arm Cortex-M4F low-power microcontroller, 80 MHz, 1 MB flash, USB and CAN, LQFP-64", "l4 low power usb can nucleo", LQFP64,
        "VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT PH0/OSC_IN PH1/OSC_OUT NRST PC0..PC3 VSSA/VREF- VDDA/VREF+ PA0..PA3 VSS VDD PA4..PA7 \
         PC4 PC5 PB0..PB2 PB10 PB11 VSS VDD PB12..PB15 PC6..PC9 PA8..PA10 PA11/USB_DM PA12/USB_DP PA13/SWDIO VSS VDDUSB PA14/SWCLK PA15 \
         PC10..PC12 PD2 PB3..PB7 BOOT0 PB8 PB9 VSS VDD"),
];

const F103R: &str = "VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT PD0/OSC_IN PD1/OSC_OUT NRST PC0..PC3 VSSA VDDA PA0..PA3 VSS VDD PA4..PA7 PC4 PC5 \
     PB0 PB1 PB2/BOOT1 PB10 PB11 VSS VDD PB12..PB15 PC6..PC9 PA8..PA10 PA11/USB_DM PA12/USB_DP PA13/SWDIO VSS VDD PA14/SWCLK PA15 \
     PC10..PC12 PD2 PB3..PB7 BOOT0 PB8 PB9 VSS VDD";
const F4_C: &str = "VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT PH0/OSC_IN PH1/OSC_OUT NRST VSSA/VREF- VDDA/VREF+ PA0..PA7 PB0 PB1 PB2/BOOT1 \
     PB10 VCAP_1 VSS VDD PB12..PB15 PA8..PA10 PA11/USB_DM PA12/USB_DP PA13/SWDIO VSS VDD PA14/SWCLK PA15 PB3..PB7 BOOT0 PB8 PB9 VSS VDD VSS";
const F4_R: &str = "VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT PH0/OSC_IN PH1/OSC_OUT NRST PC0..PC3 VSSA/VREF- VDDA/VREF+ PA0..PA3 VSS VDD \
     PA4..PA7 PC4 PC5 PB0 PB1 PB2/BOOT1 PB10 VCAP_1 VSS VDD PB12..PB15 PC6..PC9 PA8..PA10 PA11/USB_DM PA12/USB_DP PA13/SWDIO VSS VDD \
     PA14/SWCLK PA15 PC10..PC12 PD2 PB3..PB7 BOOT0 PB8 PB9 VSS VDD";
// Several ports share one pad of the small package; the name lists all of them.
const G0_F: &str = "PB7/PB8 PB9/PC14/OSC32_IN PC15/OSC32_OUT VDD/VDDA VSS/VSSA PF2/NRST PA0..PA7 PB0/PB1/PB2/PA8 PA11/PA9 PA12/PA10 \
     PA13/SWDIO PA14/PA15/SWCLK/BOOT0 PB3/PB4/PB5/PB6";
const G0_K: &str = "PB9 PC14/OSC32_IN PC15/OSC32_OUT VDD/VDDA VSS/VSSA PF2/NRST PA0..PA7 PB0..PB2 PA8 PA9 PC6 PA10..PA12 PA13/SWDIO \
     PA14/SWCLK/BOOT0 PA15 PB3..PB8";
const G0_C: &str = "PC13 PC14/OSC32_IN PC15/OSC32_OUT VBAT VREF+ VDD/VDDA VSS/VSSA PF0/OSC_IN PF1/OSC_OUT PF2/NRST PA0..PA7 PB0..PB2 \
     PB10..PB15 PA8 PA9 PC6 PC7 PA10..PA12 PA13/SWDIO PA14/SWCLK/BOOT0 PA15 PD0..PD3 PB3..PB9";
const G4_R: &str = "VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT PF0/OSC_IN PF1/OSC_OUT PG10/NRST PC0..PC3 PA0..PA2 VSS VDD PA3..PA7 PC4 PC5 \
     PB0..PB2 VSSA VREF+ VDDA PB10 VSS VDD PB11..PB15 PC6..PC9 PA8..PA10 PA11/USB_DM PA12/USB_DP VSS VDD PA13/SWDIO PA14/SWCLK PA15 \
     PC10..PC12 PD2 PB3..PB7 PB8/BOOT0 PB9 VSS VDD";

const AVR: &[Row] = &[
    ("ATmega328P-MU", "8-bit AVR microcontroller, 32 KB flash, QFN-32", "atmega328 arduino qfn-32", QFN32_5_AVR,
        "PD3/INT1 PD4 GND VCC GND VCC PB6/XTAL1 PB7/XTAL2 PD5..PD7 PB0 PB1/OC1A PB2/SS PB3/MOSI PB4/MISO PB5/SCK AVCC ADC6:i AREF GND \
         ADC7:i PC0/ADC0 PC1/ADC1 PC2/ADC2 PC3/ADC3 PC4/SDA PC5/SCL PC6/~RESET PD0/RXD PD1/TXD PD2/INT0 GND"),
    ("ATmega8A-PU", "8-bit AVR microcontroller, 8 KB flash, DIP-28", "atmega8 dip-28", DIP28,
        "~RESET/PC6 PD0/RXD PD1/TXD PD2/INT0 PD3/INT1 PD4 VCC GND PB6/XTAL1 PB7/XTAL2 PD5..PD7 PB0 PB1/OC1A PB2/SS PB3/MOSI PB4/MISO \
         PB5/SCK AVCC AREF GND PC0/ADC0 PC1/ADC1 PC2/ADC2 PC3/ADC3 PC4/SDA PC5/SCL"),
    ("ATmega1284P-PU", "8-bit AVR microcontroller, 128 KB flash, 16 KB RAM, DIP-40", "atmega1284 atmega644 dip-40", DIP40,
        "PB0..PB3 PB4/~SS PB5/MOSI PB6/MISO PB7/SCK ~RESET VCC GND XTAL2 XTAL1 PD0/RXD0 PD1/TXD0 PD2/RXD1 PD3/TXD1 PD4..PD7 PC0/SCL \
         PC1/SDA PC2/TCK PC3/TMS PC4/TDO PC5/TDI PC6 PC7 AVCC GND AREF PA7..PA0"),
    ("ATmega1284P-AU", "8-bit AVR microcontroller, 128 KB flash, 16 KB RAM, TQFP-44", "atmega1284 atmega644 tqfp-44", TQFP44,
        "PB5/MOSI PB6/MISO PB7/SCK ~RESET VCC GND XTAL2 XTAL1 PD0/RXD0 PD1/TXD0 PD2/RXD1 PD3/TXD1 PD4..PD7 VCC GND PC0/SCL PC1/SDA \
         PC2/TCK PC3/TMS PC4/TDO PC5/TDI PC6 PC7 AVCC GND AREF PA7..PA0 VCC GND PB0..PB3 PB4/~SS"),
    ("ATmega2560-16AU", "8-bit AVR microcontroller, 256 KB flash, TQFP-100 (Arduino Mega)", "atmega2560 arduino mega tqfp-100", TQFP100,
        "PG5 PE0/RXD0 PE1/TXD0 PE2..PE7 VCC GND PH0/RXD2 PH1/TXD2 PH2..PH6 PB0/~SS PB1/SCK PB2/MOSI PB3/MISO PB4..PB7 PH7 PG3 PG4 ~RESET \
         VCC GND XTAL2 XTAL1 PL0..PL7 PD0/SCL PD1/SDA PD2/RXD1 PD3/TXD1 PD4..PD7 PG0 PG1 PC0..PC7 VCC GND PJ0/RXD3 PJ1/TXD3 PJ2..PJ6 PG2 \
         PA7..PA0 PJ7 VCC GND PK7..PK0 PF7..PF0 AREF GND AVCC"),
    ("ATmega4809-AU", "8-bit megaAVR microcontroller, 48 KB flash, UPDI, TQFP-48 (Arduino Nano Every)", "atmega4809 megaavr arduino nano every uno wifi tqfp-48", TQFP48,
        "PA5..PA7 PB0..PB5 PC0..PC3 VDD GND PC4..PC7 PD0..PD7 AVDD GND PE0..PE3 PF0..PF5 PF6/~RESET UPDI VDD GND PA0..PA4"),
    ("ATtiny84A-SSU", "8-bit AVR microcontroller, 8 KB flash, 14-pin SOIC", "attiny84 attiny44 attiny24 soic-14", SOIC14, T84),
    ("ATtiny84A-PU", "8-bit AVR microcontroller, 8 KB flash, DIP-14", "attiny84 attiny44 attiny24 dip-14", DIP14, T84),
    ("ATtiny2313A-PU", "8-bit AVR microcontroller, 2 KB flash, DIP-20", "attiny2313 attiny4313 dip-20", DIP20, T2313),
    ("ATtiny2313A-SU", "8-bit AVR microcontroller, 2 KB flash, SOIC-20", "attiny2313 attiny4313 soic-20", SOIC20, T2313),
    ("ATtiny202-SSN", "8-bit tinyAVR microcontroller, 2 KB flash, UPDI, SOIC-8", "attiny202 tinyavr soic-8", SOIC8, TINY8),
    ("ATtiny402-SSN", "8-bit tinyAVR microcontroller, 4 KB flash, UPDI, SOIC-8", "attiny402 tinyavr soic-8", SOIC8, TINY8),
    ("ATtiny412-SSN", "8-bit tinyAVR microcontroller, 4 KB flash, UPDI, SOIC-8", "attiny412 tinyavr soic-8", SOIC8, TINY8),
    ("ATtiny1614-SSN", "8-bit tinyAVR microcontroller, 16 KB flash, UPDI, SOIC-14", "attiny1614 attiny814 attiny414 tinyavr soic-14", SOIC14,
        "VDD PA4 PA5 PA6/DAC PA7 PB3/RXD PB2/TXD PB1/SDA PB0/SCL PA0/~RESET/UPDI PA1 PA2 PA3/EXTCLK GND"),
    ("ATtiny1616-SN", "8-bit tinyAVR microcontroller, 16 KB flash, UPDI, SOIC-20", "attiny1616 attiny816 attiny416 tinyavr soic-20", SOIC20, TINY20),
    ("ATtiny3216-SN", "8-bit tinyAVR microcontroller, 32 KB flash, UPDI, SOIC-20", "attiny3216 tinyavr soic-20", SOIC20, TINY20),
    ("ATtiny3217-MN", "8-bit tinyAVR microcontroller, 32 KB flash, UPDI, VQFN-24", "attiny3217 attiny1617 attiny817 tinyavr qfn-24", QFN24_4,
        "PA2 PA3/EXTCLK GND VDD PA4 PA5 PA6/DAC PA7 PB7..PB4 PB3/RXD PB2/TXD PB1/SDA PB0/SCL PC0..PC5 PA0/~RESET/UPDI PA1 GND"),
];

const QFN32_5_AVR: &str = "Package_DFN_QFN:QFN-32-1EP_5x5mm_P0.5mm_EP3.1x3.1mm";
const QFN24_4: &str = "Package_DFN_QFN:QFN-24-1EP_4x4mm_P0.5mm_EP2.6x2.6mm";
const T84: &str = "VCC PB0/XTAL1 PB1/XTAL2 PB3/~RESET PB2/INT0 PA7 PA6/MOSI/SDA PA5/MISO PA4/SCK/SCL PA3..PA0 GND";
const T2313: &str = "PA2/~RESET PD0/RXD PD1/TXD PA1/XTAL2 PA0/XTAL1 PD2..PD5 GND PD6 PB0..PB4 PB5/MOSI/SDA PB6/MISO PB7/SCK/SCL VCC";
const TINY8: &str = "VDD PA6 PA7 PA1 PA2 PA0/~RESET/UPDI PA3/EXTCLK GND";
const TINY20: &str = "VDD PA4 PA5 PA6/DAC PA7 PB5 PB4 PB3/RXD PB2/TXD PB1/SDA PB0/SCL PC0..PC3 PA0/~RESET/UPDI PA1 PA2 PA3/EXTCLK GND";

const PIC12: &str = "VDD GP5/OSC1 GP4/OSC2 GP3/~MCLR/VPP:i GP2 GP1/ICSPCLK GP0/ICSPDAT VSS";

const PIC: &[Row] = &[
    ("PIC12F675-SN", "8-bit PIC microcontroller with ADC, 1.75 KB flash, SOIC-8", "pic12f675 pic12f629 pic12f683 soic-8", SOIC8, PIC12),
    ("PIC12F675-P", "8-bit PIC microcontroller with ADC, 1.75 KB flash, DIP-8", "pic12f675 pic12f629 pic12f683 dip-8", DIP8, PIC12),
    ("PIC12F1840-SN", "8-bit PIC microcontroller, enhanced core, 7 KB flash, SOIC-8", "pic12f1840 pic12f1822 soic-8", SOIC8,
        "VDD RA5/CLKIN RA4/CLKOUT RA3/~MCLR/VPP:i RA2 RA1/ICSPCLK RA0/ICSPDAT VSS"),
    ("PIC16F84A-P", "8-bit PIC microcontroller, 1.75 KB flash, DIP-18", "pic16f84 dip-18 classic", DIP18,
        "RA2 RA3 RA4/T0CKI ~MCLR:i VSS RB0/INT RB1..RB7 VDD OSC2/CLKOUT:o OSC1/CLKIN:i RA0 RA1"),
    ("PIC16F877A-P", "8-bit PIC microcontroller, 14 KB flash, DIP-40", "pic16f877 pic16f874 dip-40", DIP40,
        "~MCLR/VPP:i RA0 RA1 RA2/VREF- RA3/VREF+ RA4 RA5 RE0..RE2 VDD VSS OSC1/CLKIN:i OSC2/CLKOUT:o RC0..RC2 RC3/SCK/SCL RD0..RD3 RC4/SDI/SDA RC5/SDO \
         RC6/TX RC7/RX RD4..RD7 VSS VDD RB0..RB5 RB6/PGC RB7/PGD"),
    ("PIC16F887-P", "8-bit PIC microcontroller, 14 KB flash, internal oscillator, DIP-40", "pic16f887 pic16f884 dip-40", DIP40,
        "RE3/~MCLR/VPP:i RA0 RA1 RA2/VREF- RA3/VREF+ RA4 RA5 RE0..RE2 VDD VSS RA7/OSC1 RA6/OSC2 RC0..RC2 RC3/SCK/SCL RD0..RD3 RC4/SDI/SDA RC5/SDO \
         RC6/TX RC7/RX RD4..RD7 VSS VDD RB0..RB5 RB6/PGC RB7/PGD"),
    ("PIC16F886-SP", "8-bit PIC microcontroller, 14 KB flash, internal oscillator, narrow DIP-28", "pic16f886 pic16f883 pic16f882 dip-28", DIP28,
        "RE3/~MCLR/VPP:i RA0 RA1 RA2/VREF- RA3/VREF+ RA4 RA5 VSS RA7/OSC1 RA6/OSC2 RC0..RC2 RC3/SCK/SCL RC4/SDI/SDA RC5/SDO RC6/TX RC7/RX \
         VSS VDD RB0..RB5 RB6/ICSPCLK RB7/ICSPDAT"),
    ("PIC16F1455-SL", "8-bit PIC microcontroller with crystal-less USB, 14 KB flash, SOIC-14", "pic16f1455 pic16f1454 usb soic-14", SOIC14,
        "VDD RA5/CLKIN RA4/CLKOUT RA3/~MCLR/VPP:i RC5/RX RC4/TX RC3 RC2/SDO RC1/SDA/ICSPCLK RC0/SCL/ICSPDAT VUSB3V3:p RA1/D- RA0/D+ VSS"),
    ("PIC18F2550-SP", "8-bit PIC microcontroller with USB, 32 KB flash, narrow DIP-28", "pic18f2550 pic18f2455 usb dip-28", DIP28,
        "~MCLR/VPP/RE3:i RA0 RA1 RA2/VREF- RA3/VREF+ RA4 RA5 VSS OSC1/CLKI:i OSC2/CLKO/RA6 RC0..RC2 VUSB:p RC4/D- RC5/D+ RC6/TX RC7/RX \
         VSS VDD RB0/SDA RB1/SCL RB2..RB5 RB6/PGC RB7/PGD"),
    ("PIC18F4550-P", "8-bit PIC microcontroller with USB, 32 KB flash, DIP-40", "pic18f4550 pic18f4455 usb dip-40", DIP40,
        "~MCLR/VPP/RE3:i RA0 RA1 RA2/VREF- RA3/VREF+ RA4 RA5 RE0..RE2 VDD VSS OSC1/CLKI:i OSC2/CLKO/RA6 RC0..RC2 VUSB:p RD0..RD3 RC4/D- RC5/D+ \
         RC6/TX RC7/RX RD4..RD7 VSS VDD RB0..RB5 RB6/PGC RB7/PGD"),
];

const OTHERS: &[Row] = &[
    ("MSP430G2553-N20", "16-bit low-power microcontroller, 16 KB flash, DIP-20 (LaunchPad)", "msp430 msp430g2553 launchpad low power dip-20", DIP20,
        "DVCC P1.0 P1.1/RXD P1.2/TXD P1.3..P1.5 P2.0..P2.5 P1.6/SCL P1.7/SDA ~RST/SBWTDIO:b TEST/SBWTCK P2.7/XOUT P2.6/XIN DVSS"),
    ("STM8S003F3P6", "8-bit STM8 microcontroller, 8 KB flash, TSSOP-20", "stm8 stm8s003 stm8s103 tssop-20", TSSOP20,
        "PD4 PD5/TX PD6/RX NRST PA1/OSCIN PA2/OSCOUT VSS VCAP VDD PA3 PB5/SDA PB4/SCL PC3 PC4 PC5/SCK PC6/MOSI PC7/MISO PD1/SWIM PD2 PD3"),
    ("CH32V003F4P6", "RISC-V microcontroller, 48 MHz, 16 KB flash, TSSOP-20", "risc-v riscv ch32v003 wch tssop-20", TSSOP20,
        "PD4 PD5/TX PD6/RX PD7/NRST PA1/OSCI PA2/OSCO VSS PD0 VDD PC0 PC1/SDA PC2/SCL PC3 PC4 PC5/SCK PC6/MOSI PC7/MISO PD1/SWIO PD2 PD3"),
    ("CH32V003F4U6", "RISC-V microcontroller, 48 MHz, 16 KB flash, QFN-20", "risc-v riscv ch32v003 wch qfn-20", QFN20_3,
        "PD7/NRST PA1/OSCI PA2/OSCO VSS PD0 VDD PC0 PC1/SDA PC2/SCL PC3 PC4 PC5/SCK PC6/MOSI PC7/MISO PD1/SWIO PD2..PD4 PD5/TX PD6/RX VSS"),
    ("CH32V003A4M6", "RISC-V microcontroller, 48 MHz, 16 KB flash, SOP-16", "risc-v riscv ch32v003 wch sop-16", SOIC16,
        "PC1/SDA PC2/SCL PC3 PC4 PC6/MOSI PC7/MISO PD1/SWIO PD4 PD5/TX PD6/RX PD7/NRST PA1/OSCI PA2/OSCO VSS VDD PC0"),
    ("CH32V003J4M6", "RISC-V microcontroller, 48 MHz, 16 KB flash, SOP-8", "risc-v riscv ch32v003 wch sop-8", SOIC8,
        "PD6/PA1/RX VSS PA2/OSCO VDD PC1/SDA PC2/SCL PC4 PD1/PD4/PD5/SWIO"),
    ("CH32V203C8T6", "RISC-V microcontroller, 144 MHz, 64 KB flash, USB and CAN, LQFP-48", "risc-v riscv ch32v203 wch usb can lqfp-48", LQFP48,
        "VBAT PC13 PC14/OSC32_IN PC15/OSC32_OUT PD0/OSC_IN PD1/OSC_OUT NRST VSSA VDDA PA0..PA7 PB0 PB1 PB2/BOOT1 PB10 PB11 VSS VDD \
         PB12..PB15 PA8..PA10 PA11/USB_DM PA12/USB_DP PA13/SWDIO VSS VDD PA14/SWCLK PA15 PB3..PB7 BOOT0 PB8 PB9 VSS VDD"),
    ("ATSAMD11C14A-SSU", "Arm Cortex-M0+ microcontroller with USB, 16 KB flash, SOIC-14", "samd11 atsamd11 usb soic-14", SOIC14,
        "PA05 PA08 PA09 PA14 PA15 PA28/~RESET PA30/SWCLK PA31/SWDIO PA24/USB_DM PA25/USB_DP GND VDD PA02 PA04"),
    ("ATSAMD21E18A-AU", "Arm Cortex-M0+ microcontroller with USB, 256 KB flash, TQFP-32", "samd21 atsamd21 usb trinket tqfp-32", TQFP32,
        "PA00..PA07 VDDANA GND PA08..PA11 PA14..PA19 PA22 PA23 PA24/USB_DM PA25/USB_DP PA27 ~RESET PA28 GND VDDCORE VDDIN PA30/SWCLK PA31/SWDIO"),
    ("ATSAMD21G18A-AU", "Arm Cortex-M0+ microcontroller with USB, 256 KB flash, TQFP-48 (Arduino Zero, Feather M0)", "samd21 atsamd21 usb arduino zero mkr feather tqfp-48", TQFP48,
        "PA00..PA03 GNDANA VDDANA PB08 PB09 PA04..PA11 VDDIO GND PB10 PB11 PA12..PA23 PA24/USB_DM PA25/USB_DP GND VDDIO PB22 PB23 PA27 \
         ~RESET PA28 GND VDDCORE VDDIN PA30/SWCLK PA31/SWDIO PB02 PB03"),
    ("RP2350A", "Dual Cortex-M33 and RISC-V microcontroller, 150 MHz, 520 KB RAM, QFN-60 (Pico 2)", "rp2350 raspberry pi pico 2 pico2 risc-v qfn-60",
        "Package_DFN_QFN:QFN-60-1EP_7x7mm_P0.4mm_EP3.4x3.4mm",
        "IOVDD GPIO0..GPIO3 DVDD GPIO4..GPIO7 IOVDD GPIO8..GPIO15 IOVDD XIN XOUT DVDD SWCLK:i SWDIO RUN GPIO16..GPIO18 IOVDD GPIO19..GPIO25 IOVDD DVDD \
         GPIO26/ADC0 GPIO27/ADC1 GPIO28/ADC2 GPIO29/ADC3 ADC_AVDD:w IOVDD VREG_AVDD:w VREG_PGND:w VREG_LX:W VREG_VIN:w VREG_FB:i USB_DM USB_DP \
         USB_OTP_VDD:w QSPI_IOVDD:w QSPI_SD3 QSPI_SCLK:o QSPI_SD0 QSPI_SD2 QSPI_SD1 ~QSPI_SS GND"),
    ("ESP32-C3", "RISC-V Wi-Fi and Bluetooth LE system on a chip, 160 MHz, QFN-32", "esp32-c3 esp32 espressif wifi ble bluetooth risc-v qfn-32", QFN32_ESP,
        "LNA_IN VDD3P3 VDD3P3 GPIO0/XTAL_32K_P GPIO1/XTAL_32K_N GPIO2 CHIP_EN GPIO3 GPIO4/MTMS GPIO5/MTDI VDD3P3_RTC GPIO6/MTCK GPIO7/MTDO \
         GPIO8 GPIO9 GPIO10 VDD3P3_CPU VDD_SPI SPIHD SPIWP ~SPICS0 SPICLK SPID SPIQ GPIO18/USB_D- GPIO19/USB_D+ U0RXD/GPIO20 U0TXD/GPIO21 \
         XTAL_N:o XTAL_P:i VDDA VDDA GND"),
    ("ESP8266EX", "Wi-Fi system on a chip, 80 MHz, QFN-32", "esp8266 espressif wifi qfn-32", QFN32_ESP,
        "VDDA LNA VDD3P3 VDD3P3 VDD_RTC TOUT:i CHIP_EN:i XPD_DCDC/GPIO16 GPIO14/MTMS GPIO12/MTDI VDDPST GPIO13/MTCK GPIO15/MTDO GPIO2 GPIO0 GPIO4 VDDPST \
         SDIO_DATA_2/GPIO9 SDIO_DATA_3/GPIO10 SDIO_CMD/GPIO11 SDIO_CLK/GPIO6 SDIO_DATA_0/GPIO7 SDIO_DATA_1/GPIO8 GPIO5 U0RXD/GPIO3 U0TXD/GPIO1 \
         XTAL_OUT:o XTAL_IN:i VDDD VDDA RES12K:p ~EXT_RSTB:i GND"),
    ("nRF52832-QFAA", "Arm Cortex-M4F Bluetooth LE system on a chip, 64 MHz, 512 KB flash, QFN-48", "nrf52832 nrf52 nordic ble bluetooth qfn-48",
        "Package_DFN_QFN:QFN-48-1EP_6x6mm_P0.4mm_EP4.6x4.6mm",
        "DEC1 P0.00/XL1 P0.01/XL2 P0.02..P0.08 P0.09/NFC1 P0.10/NFC2 VDD P0.11..P0.20 P0.21/~RESET SWDCLK:i SWDIO P0.22..P0.24 ANT:p VSS DEC2 DEC3 \
         XC1:i XC2:o VDD P0.25..P0.31 NC VSS DEC4 DCC:W VDD VSS"),
];

const QFN20_3: &str = "Package_DFN_QFN:QFN-20-1EP_3x3mm_P0.4mm_EP1.65x1.65mm";
const QFN32_ESP: &str = "Package_DFN_QFN:QFN-32-1EP_5x5mm_P0.5mm_EP3.7x3.7mm";

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = Vec::new();
    for (rows, common) in [
        (STM32, "microcontroller mcu stm32 st arm cortex"),
        (AVR, "microcontroller mcu avr microchip 8-bit"),
        (PIC, "microcontroller mcu pic microchip 8-bit"),
        (OTHERS, "microcontroller mcu"),
    ] {
        for (name, description, keywords, footprint, pads) in rows {
            let first = name.split('-').next().unwrap_or(name).to_lowercase();
            let keywords = if keywords.contains(&first) { format!("{common} {keywords}") } else { format!("{common} {first} {keywords}") };
            v.push(mcu(name, description, &keywords, footprint, pads));
        }
    }
    v
}

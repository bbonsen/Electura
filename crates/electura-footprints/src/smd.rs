//! Surface-mount discretes: chip components, tantalum capacitors, diode packages, SOT/TO
//! transistor packages, SMD crystals, LEDs and switches.

use crate::draw::{num, B};
use crate::name::{mm2, number};

/// A two-terminal part along x: pad 1 on the left. `cx` is the pad centre distance from the
/// centre, `pw` × `ph` the pad.
fn two_pads(description: String, body: (f64, f64), cx: f64, pw: f64, ph: f64, polarised: bool) -> B {
    let mut b = B::new(description);
    b.smd(1, -cx, 0.0, pw, ph);
    b.smd(2, cx, 0.0, pw, ph);
    let (hl, hw) = (body.0 / 2.0, body.1 / 2.0);
    b.body(-hl, -hw, hl, hw);
    if polarised {
        // Bar on the pin-1 (cathode or positive) end of the body.
        let x = -hl + body.0 * 0.2;
        b.line("fab", &[(x, -hw), (x, hw)], false);
        b.pin1();
    }
    // IPC-7351: 0.15 mm courtyard excess for parts smaller than 0603, 0.25 mm otherwise.
    b.courtyard(if body.0 < 1.6 { 0.15 } else { 0.25 });
    b
}

// ---------------------------------------------------------------------------------------------
// Chip components
// ---------------------------------------------------------------------------------------------

/// Chip land pattern: imperial code, metric code, pad centre distance from the centre, pad
/// size along the part and across it (IPC-7351 nominal density, from the IPC-SM-782 component
/// dimensions of each part type).
type Chip = (&'static str, &'static str, f64, f64, f64);

const CHIP_SMALL: &[Chip] = &[("01005", "0402", 0.25, 0.4, 0.3), ("0201", "0603", 0.32, 0.46, 0.4)];

const CHIP_R: &[Chip] = &[
    ("0402", "1005", 0.51, 0.54, 0.64),
    ("0603", "1608", 0.825, 0.8, 0.95),
    ("0805", "2012", 0.9125, 1.025, 1.4),
    ("1206", "3216", 1.4625, 1.125, 1.75),
    ("1210", "3225", 1.4625, 1.125, 2.65),
    ("1218", "3246", 1.475, 1.05, 4.75),
    ("1812", "4532", 2.1375, 1.125, 3.4),
    ("2010", "5025", 2.3125, 1.225, 2.65),
    ("2512", "6332", 2.9625, 1.225, 3.35),
    ("0508", "1220", 0.575, 0.95, 2.15),
    ("0612", "1632", 0.75, 1.0, 3.4),
];

const CHIP_C: &[Chip] = &[
    ("0402", "1005", 0.48, 0.56, 0.62),
    ("0504", "1310", 0.54, 0.66, 1.28),
    ("0603", "1608", 0.775, 0.9, 0.95),
    ("0805", "2012", 0.95, 1.0, 1.45),
    ("1206", "3216", 1.475, 1.15, 1.8),
    ("1210", "3225", 1.475, 1.15, 2.7),
    ("1808", "4520", 2.075, 1.55, 2.3),
    ("1812", "4532", 2.05, 1.4, 3.4),
    ("1825", "4564", 2.05, 1.4, 6.8),
    ("2220", "5750", 2.55, 1.8, 5.4),
    ("2225", "5664", 2.5375, 1.625, 6.6),
];

const CHIP_L: &[Chip] = &[
    ("0402", "1005", 0.485, 0.59, 0.64),
    ("0603", "1608", 0.7875, 0.875, 0.95),
    ("0805", "2012", 1.0625, 0.875, 1.2),
    ("1008", "2520", 1.075, 1.25, 2.2),
    ("1206", "3216", 1.575, 1.05, 1.9),
    ("1210", "3225", 1.4, 1.25, 2.65),
    ("1806", "4516", 2.1125, 1.275, 1.9),
    ("1812", "4532", 2.1375, 1.125, 3.4),
    ("2010", "5025", 2.25, 1.35, 2.65),
    ("2512", "6332", 2.9, 1.35, 3.35),
];

/// LEDs and chip diodes share one set of lands.
const CHIP_D: &[Chip] = &[
    ("0402", "1005", 0.485, 0.59, 0.64),
    ("0603", "1608", 0.7875, 0.875, 0.95),
    ("0805", "2012", 0.9375, 0.975, 1.4),
    ("1206", "3216", 1.4, 1.25, 1.75),
    ("1210", "3225", 1.4, 1.25, 2.65),
    ("1812", "4532", 2.1375, 1.125, 3.4),
    ("2010", "5025", 2.25, 1.35, 2.65),
    ("2512", "6332", 2.9, 1.35, 3.35),
];

/// `R_0603_1608Metric`, `C_0805_2012Metric`, `L_...`, `LED_...`, `D_...`, and the hand-solder
/// variants `R_0603_1608Metric_Pad0.98x0.95mm_HandSolder` (pads 0.175 mm longer outward).
pub(crate) fn chip(name: &str) -> Option<B> {
    let mut tokens = name.split('_');
    let (table, what, polarised) = match tokens.next()? {
        "R" => (CHIP_R, "Resistor", false),
        "C" => (CHIP_C, "Capacitor", false),
        "L" => (CHIP_L, "Inductor", false),
        "LED" => (CHIP_D, "LED", true),
        "D" => (CHIP_D, "Diode", true),
        _ => return None,
    };
    let imperial = tokens.next()?;
    let metric = tokens.next()?.strip_suffix("Metric")?;
    let &(_, _, mut cx, mut pw, ph) = CHIP_SMALL.iter().chain(table).find(|c| c.0 == imperial && c.1 == metric)?;
    let hand = match (tokens.next(), tokens.next(), tokens.next()) {
        (None, ..) => false,
        (Some(pad), Some("HandSolder"), None) => {
            // The name repeats the pad size, rounded to 0.01 mm.
            let (w, h) = mm2(pad, "Pad")?;
            if (w - (pw + 0.175)).abs() > 0.0051 || (h - ph).abs() > 0.0051 {
                return None;
            }
            true
        }
        _ => return None,
    };
    if hand {
        pw += 0.175;
        cx += 0.0875;
    }
    // Body from the metric code: 1608 is 1.6 x 0.8 mm.
    let body = (number(&metric[..2])? / 10.0, number(&metric[2..])? / 10.0);
    let description = format!(
        "{what}, chip {imperial} ({metric} metric), {} x {} mm{}",
        num(body.0),
        num(body.1),
        if hand { ", long pads for hand soldering" } else { "" }
    );
    Some(two_pads(description, body, cx, pw, ph, polarised))
}

// ---------------------------------------------------------------------------------------------
// Tantalum capacitors
// ---------------------------------------------------------------------------------------------

/// Moulded tantalum cases by EIA code: body length and width, pad centre distance, pad size.
const TANTALUM: &[(&str, f64, f64, f64, f64, f64)] = &[
    ("1608", 1.6, 0.85, 0.715, 1.09, 1.13),
    ("2012", 2.0, 1.25, 0.89, 1.14, 1.09),
    ("3216", 3.2, 1.6, 1.3525, 1.415, 1.39),
    ("3528", 3.5, 2.8, 1.54, 1.34, 2.39),
    ("6032", 6.0, 3.2, 2.47, 2.07, 2.39),
    ("7343", 7.3, 4.3, 3.12, 2.07, 2.59),
    ("7360", 7.3, 6.0, 3.12, 2.07, 4.29),
    ("7361", 7.3, 6.1, 3.1025, 2.015, 3.38),
    ("7132", 7.1, 3.2, 2.775, 2.56, 3.57),
    ("7260", 7.2, 6.0, 2.85, 2.51, 6.37),
];

/// `CP_EIA-3216-18_Kemet-A` (EIA case code, height in 0.1 mm, manufacturer case letter), with
/// optional `_HandSolder`.
pub(crate) fn tantalum(name: &str) -> Option<B> {
    let mut tokens = name.strip_prefix("CP_EIA-")?.split('_');
    let (code, height) = tokens.next()?.split_once('-')?;
    let &(_, l, w, mut cx, mut pw, ph) = TANTALUM.iter().find(|t| t.0 == code)?;
    let height = number(height).filter(|h| (6.0..=45.0).contains(h) || *h == 438.0)?;
    let maker = tokens.next()?;
    let case = maker.strip_prefix("Kemet-").or_else(|| maker.strip_prefix("AVX-"))?;
    if case.len() != 1 || !case.bytes().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let hand = match (tokens.next(), tokens.next()) {
        (None, _) => false,
        (Some("HandSolder"), None) => true,
        _ => return None,
    };
    if hand {
        pw += 0.175;
        cx += 0.0875;
    }
    let height = if height > 100.0 { 4.3 } else { height / 10.0 };
    let description = format!(
        "Tantalum capacitor, EIA {code} (case {case}), {} x {} mm, {} mm high{}",
        num(l),
        num(w),
        num(height),
        if hand { ", long pads for hand soldering" } else { "" }
    );
    Some(two_pads(description, (l, w), cx, pw, ph, true))
}

// ---------------------------------------------------------------------------------------------
// Diode packages and MELF
// ---------------------------------------------------------------------------------------------

/// Name, description, body length and width, pad centre distance, pad size, polarised.
type TwoPin = (&'static str, &'static str, f64, f64, f64, f64, f64, bool);

const TWO_PIN: &[TwoPin] = &[
    ("D_SMA", "Diode, SMA (DO-214AC)", 4.6, 3.0, 2.0, 2.5, 1.8, true),
    ("D_SMB", "Diode, SMB (DO-214AA)", 4.6, 4.0, 2.15, 2.5, 2.3, true),
    ("D_SMC", "Diode, SMC (DO-214AB)", 7.1, 6.2, 3.4, 2.5, 3.3, true),
    ("D_SOD-123", "Diode, SOD-123", 2.8, 1.8, 1.65, 0.9, 1.2, true),
    ("D_SOD-323", "Diode, SOD-323 (SC-76)", 1.8, 1.4, 1.05, 0.6, 0.45, true),
    ("D_SOD-523", "Diode, SOD-523 (SC-79)", 1.3, 0.9, 0.7, 0.6, 0.7, true),
    ("D_MELF", "Diode, MELF (DO-213AB)", 5.2, 2.6, 2.4, 1.5, 2.7, true),
    ("D_MiniMELF", "Diode, MiniMELF (SOD-80, LL-34)", 3.3, 1.6, 1.75, 1.3, 1.7, true),
    ("D_MicroMELF", "Diode, MicroMELF", 1.9, 1.15, 0.8, 0.8, 1.2, true),
    ("R_MELF_MMB-0207", "Resistor, MELF 0207", 5.8, 2.2, 2.45, 2.1, 2.6, false),
    ("R_MiniMELF_MMA-0204", "Resistor, MiniMELF 0204", 3.6, 1.4, 1.5, 1.5, 1.8, false),
    ("R_MicroMELF_MMU-0102", "Resistor, MicroMELF 0102", 2.2, 1.1, 0.95, 1.2, 1.5, false),
    ("Crystal_SMD_5032-2Pin_5.0x3.2mm", "Crystal, SMD 5032, 2 pads, 5.0 x 3.2 mm", 5.0, 3.2, 1.85, 2.0, 2.4, false),
    ("Crystal_SMD_HC49-SD", "Crystal, HC-49/S SMD, 11.4 x 4.7 mm", 11.4, 4.7, 4.25, 4.5, 2.0, false),
    ("SW_SPST_B3U-1000P", "Tactile switch, Omron B3U-1000P, 3 x 2.5 mm", 3.0, 2.5, 1.7, 0.9, 1.7, false),
    ("SW_Push_1TS009xxxx-xxxx-xxxx_6x6x5mm", "Tactile switch, SMD 6 x 6 mm, 2 pads", 6.0, 6.0, 3.0, 2.0, 2.0, false),
];

pub(crate) fn two_pin(name: &str) -> Option<B> {
    let &(_, text, l, w, cx, pw, ph, polarised) = TWO_PIN.iter().find(|t| t.0 == name)?;
    Some(two_pads(text.to_string(), (l, w), cx, pw, ph, polarised))
}

// ---------------------------------------------------------------------------------------------
// Fixed packages given as pad lists
// ---------------------------------------------------------------------------------------------

/// A pad of a fixed package: number, centre, size.
type P = (&'static str, f64, f64, f64, f64);

/// Name, description, body box `(x0, y0, x1, y1)`, pads.
type Fixed = (&'static str, &'static str, (f64, f64, f64, f64), &'static [P]);

const SOT23_W: f64 = 1.475;
const SOT23N_W: f64 = 1.325;

const FIXED: &[Fixed] = &[
    (
        "SOT-23",
        "SOT-23, 3 pins (TO-236), body 1.3 x 2.9 mm, pitch 0.95 mm",
        (-0.65, -1.45, 0.65, 1.45),
        &[("1", -0.9375, -0.95, SOT23_W, 0.6), ("2", -0.9375, 0.95, SOT23_W, 0.6), ("3", 0.9375, 0.0, SOT23_W, 0.6)],
    ),
    (
        "SOT-23-3",
        "SOT-23-3, 3 pins, body 1.6 x 2.9 mm, pitch 0.95 mm",
        (-0.8, -1.45, 0.8, 1.45),
        &[("1", -1.1375, -0.95, SOT23N_W, 0.6), ("2", -1.1375, 0.95, SOT23N_W, 0.6), ("3", 1.1375, 0.0, SOT23N_W, 0.6)],
    ),
    (
        "SOT-23-5",
        "SOT-23-5, 5 pins, body 1.6 x 2.9 mm, pitch 0.95 mm",
        (-0.8, -1.45, 0.8, 1.45),
        &[
            ("1", -1.1375, -0.95, SOT23N_W, 0.6),
            ("2", -1.1375, 0.0, SOT23N_W, 0.6),
            ("3", -1.1375, 0.95, SOT23N_W, 0.6),
            ("4", 1.1375, 0.95, SOT23N_W, 0.6),
            ("5", 1.1375, -0.95, SOT23N_W, 0.6),
        ],
    ),
    (
        "SOT-23-6",
        "SOT-23-6, 6 pins, body 1.6 x 2.9 mm, pitch 0.95 mm",
        (-0.8, -1.45, 0.8, 1.45),
        &[
            ("1", -1.1375, -0.95, SOT23N_W, 0.6),
            ("2", -1.1375, 0.0, SOT23N_W, 0.6),
            ("3", -1.1375, 0.95, SOT23N_W, 0.6),
            ("4", 1.1375, 0.95, SOT23N_W, 0.6),
            ("5", 1.1375, 0.0, SOT23N_W, 0.6),
            ("6", 1.1375, -0.95, SOT23N_W, 0.6),
        ],
    ),
    (
        "SOT-23-8",
        "SOT-23-8, 8 pins, body 1.6 x 2.9 mm, pitch 0.65 mm",
        (-0.8, -1.45, 0.8, 1.45),
        &[
            ("1", -1.1375, -0.975, SOT23N_W, 0.4),
            ("2", -1.1375, -0.325, SOT23N_W, 0.4),
            ("3", -1.1375, 0.325, SOT23N_W, 0.4),
            ("4", -1.1375, 0.975, SOT23N_W, 0.4),
            ("5", 1.1375, 0.975, SOT23N_W, 0.4),
            ("6", 1.1375, 0.325, SOT23N_W, 0.4),
            ("7", 1.1375, -0.325, SOT23N_W, 0.4),
            ("8", 1.1375, -0.975, SOT23N_W, 0.4),
        ],
    ),
    (
        "SOT-323_SC-70",
        "SOT-323 (SC-70), 3 pins, body 1.25 x 2.0 mm, pitch 0.65 mm",
        (-0.625, -1.0, 0.625, 1.0),
        &[("1", -0.8875, -0.65, 0.925, 0.45), ("2", -0.8875, 0.65, 0.925, 0.45), ("3", 0.8875, 0.0, 0.925, 0.45)],
    ),
    (
        "SOT-353_SC-70-5",
        "SOT-353 (SC-70-5), 5 pins, body 1.25 x 2.0 mm, pitch 0.65 mm",
        (-0.625, -1.0, 0.625, 1.0),
        &[
            ("1", -0.8375, -0.65, 1.025, 0.35),
            ("2", -0.8375, 0.0, 1.025, 0.35),
            ("3", -0.8375, 0.65, 1.025, 0.35),
            ("4", 0.8375, 0.65, 1.025, 0.35),
            ("5", 0.8375, -0.65, 1.025, 0.35),
        ],
    ),
    (
        "SOT-363_SC-70-6",
        "SOT-363 (SC-70-6), 6 pins, body 1.25 x 2.0 mm, pitch 0.65 mm",
        (-0.625, -1.0, 0.625, 1.0),
        &[
            ("1", -0.8375, -0.65, 1.025, 0.35),
            ("2", -0.8375, 0.0, 1.025, 0.35),
            ("3", -0.8375, 0.65, 1.025, 0.35),
            ("4", 0.8375, 0.65, 1.025, 0.35),
            ("5", 0.8375, 0.0, 1.025, 0.35),
            ("6", 0.8375, -0.65, 1.025, 0.35),
        ],
    ),
    (
        "SOT-523",
        "SOT-523 (SC-89), 3 pins, body 0.8 x 1.6 mm, pitch 0.5 mm",
        (-0.4, -0.8, 0.4, 0.8),
        &[("1", -0.645, -0.5, 0.51, 0.4), ("2", -0.645, 0.5, 0.51, 0.4), ("3", 0.645, 0.0, 0.51, 0.4)],
    ),
    (
        "SOT-563",
        "SOT-563, 6 pins, body 1.2 x 1.6 mm, pitch 0.5 mm",
        (-0.6, -0.8, 0.6, 0.8),
        &[
            ("1", -0.7125, -0.5, 0.675, 0.35),
            ("2", -0.7125, 0.0, 0.675, 0.35),
            ("3", -0.7125, 0.5, 0.675, 0.35),
            ("4", 0.7125, 0.5, 0.675, 0.35),
            ("5", 0.7125, 0.0, 0.675, 0.35),
            ("6", 0.7125, -0.5, 0.675, 0.35),
        ],
    ),
    (
        "SOT-143",
        "SOT-143, 4 pins (pin 1 wide), body 1.3 x 2.9 mm",
        (-0.65, -1.45, 0.65, 1.45),
        &[("1", -1.0, -0.75, 0.7, 1.0), ("2", -1.0, 0.95, 0.7, 0.6), ("3", 1.0, 0.95, 0.7, 0.6), ("4", 1.0, -0.95, 0.7, 0.6)],
    ),
    (
        "SOT-89-3",
        "SOT-89, 3 pins, centre pin joined to the tab, body 2.5 x 4.5 mm",
        (-1.25, -2.25, 1.25, 2.25),
        &[("1", -1.95, -1.5, 1.3, 0.9), ("2", -1.8625, 0.0, 1.475, 0.9), ("3", -1.95, 1.5, 1.3, 0.9)],
    ),
    (
        "SOT-223",
        "SOT-223, 3 pins and tab (pad 4), body 3.5 x 6.5 mm, pitch 2.3 mm",
        (-1.85, -3.35, 1.85, 3.35),
        &[("1", -3.15, -2.3, 2.0, 1.5), ("2", -3.15, 0.0, 2.0, 1.5), ("3", -3.15, 2.3, 2.0, 1.5), ("4", 3.15, 0.0, 2.0, 3.8)],
    ),
    (
        "SOT-223-3_TabPin2",
        "SOT-223, 3 pins, tab is pin 2, body 3.5 x 6.5 mm, pitch 2.3 mm",
        (-1.85, -3.35, 1.85, 3.35),
        &[("1", -3.15, -2.3, 2.0, 1.5), ("2", -3.15, 0.0, 2.0, 1.5), ("3", -3.15, 2.3, 2.0, 1.5), ("2", 3.15, 0.0, 2.0, 3.8)],
    ),
    (
        "TO-252-2",
        "TO-252 (DPAK), 2 leads and tab (pad 2), body 6.6 x 6.1 mm",
        (-2.0, -3.25, 4.11, 3.25),
        &[("1", -5.04, -2.28, 2.2, 1.2), ("2", 1.26, 0.0, 6.4, 5.8), ("3", -5.04, 2.28, 2.2, 1.2)],
    ),
    (
        "TO-252-3_TabPin2",
        "TO-252 (DPAK), 3 leads, tab is pin 2, body 6.6 x 6.1 mm",
        (-2.0, -3.25, 4.11, 3.25),
        &[("1", -5.04, -2.28, 2.2, 1.2), ("2", -5.04, 0.0, 2.2, 1.2), ("3", -5.04, 2.28, 2.2, 1.2), ("2", 1.26, 0.0, 6.4, 5.8)],
    ),
    (
        "TO-252-5_TabPin3",
        "TO-252-5 (DPAK-5), 5 leads, tab is pin 3, body 6.6 x 6.1 mm, pitch 1.14 mm",
        (-2.0, -3.25, 4.11, 3.25),
        &[
            ("1", -5.04, -2.28, 2.2, 0.8),
            ("2", -5.04, -1.14, 2.2, 0.8),
            ("3", -5.04, 0.0, 2.2, 0.8),
            ("4", -5.04, 1.14, 2.2, 0.8),
            ("5", -5.04, 2.28, 2.2, 0.8),
            ("3", 1.26, 0.0, 6.4, 5.8),
        ],
    ),
    (
        "TO-263-2",
        "TO-263 (D2PAK), 2 leads and tab (pad 2), body 10 x 9.2 mm",
        (-3.6, -5.0, 5.625, 5.0),
        &[("1", -7.65, -2.54, 4.6, 1.1), ("2", 1.5, 0.0, 9.4, 10.8), ("3", -7.65, 2.54, 4.6, 1.1)],
    ),
    (
        "TO-263-3_TabPin2",
        "TO-263 (D2PAK), 3 leads, tab is pin 2, body 10 x 9.2 mm",
        (-3.6, -5.0, 5.625, 5.0),
        &[("1", -7.65, -2.54, 4.6, 1.1), ("2", -7.65, 0.0, 4.6, 1.1), ("3", -7.65, 2.54, 4.6, 1.1), ("2", 1.5, 0.0, 9.4, 10.8)],
    ),
    (
        "TO-263-5_TabPin3",
        "TO-263-5 (D2PAK-5), 5 leads, tab is pin 3, body 10 x 9.2 mm, pitch 1.7 mm",
        (-3.6, -5.0, 5.625, 5.0),
        &[
            ("1", -7.65, -3.4, 4.6, 1.1),
            ("2", -7.65, -1.7, 4.6, 1.1),
            ("3", -7.65, 0.0, 4.6, 1.1),
            ("4", -7.65, 1.7, 4.6, 1.1),
            ("5", -7.65, 3.4, 4.6, 1.1),
            ("3", 1.5, 0.0, 9.4, 10.8),
        ],
    ),
    (
        "LED_WS2812B_PLCC4_5.0x5.0mm_P3.2mm",
        "Addressable RGB LED WS2812B, PLCC-4, 5.0 x 5.0 mm",
        (-2.5, -2.5, 2.5, 2.5),
        &[("1", -2.45, -1.65, 1.5, 0.9), ("2", -2.45, 1.65, 1.5, 0.9), ("3", 2.45, 1.65, 1.5, 0.9), ("4", 2.45, -1.65, 1.5, 0.9)],
    ),
    (
        "Crystal_SMD_3225-4Pin_3.2x2.5mm",
        "Crystal, SMD 3225, 4 pads, 3.2 x 2.5 mm",
        (-1.6, -1.25, 1.6, 1.25),
        &[("1", -1.1, 0.85, 1.4, 1.2), ("2", 1.1, 0.85, 1.4, 1.2), ("3", 1.1, -0.85, 1.4, 1.2), ("4", -1.1, -0.85, 1.4, 1.2)],
    ),
    (
        "Crystal_SMD_5032-4Pin_5.0x3.2mm",
        "Crystal, SMD 5032, 4 pads, 5.0 x 3.2 mm",
        (-2.5, -1.6, 2.5, 1.6),
        &[("1", -1.65, 1.0, 1.6, 1.3), ("2", 1.65, 1.0, 1.6, 1.3), ("3", 1.65, -1.0, 1.6, 1.3), ("4", -1.65, -1.0, 1.6, 1.3)],
    ),
    (
        "Crystal_SMD_2520-4Pin_2.5x2.0mm",
        "Crystal, SMD 2520, 4 pads, 2.5 x 2.0 mm",
        (-1.25, -1.0, 1.25, 1.0),
        &[("1", -0.875, 0.7, 1.15, 1.0), ("2", 0.875, 0.7, 1.15, 1.0), ("3", 0.875, -0.7, 1.15, 1.0), ("4", -0.875, -0.7, 1.15, 1.0)],
    ),
    (
        "Crystal_SMD_3215-2Pin_3.2x1.5mm",
        "Crystal, SMD 3215 (32.768 kHz), 2 pads, 3.2 x 1.5 mm",
        (-1.6, -0.75, 1.6, 0.75),
        &[("1", 1.25, 0.0, 1.0, 1.8), ("2", -1.25, 0.0, 1.0, 1.8)],
    ),
    (
        "SW_SPST_PTS645Sx43SMTR92",
        "Tactile switch, C&K PTS645 SMD, 6 x 6 mm, 4 pads",
        (-3.0, -3.0, 3.0, 3.0),
        &[("1", -3.98, -2.25, 1.55, 1.3), ("1", 3.98, -2.25, 1.55, 1.3), ("2", -3.98, 2.25, 1.55, 1.3), ("2", 3.98, 2.25, 1.55, 1.3)],
    ),
    (
        "SW_SPST_SKQG_WithStem",
        "Tactile switch, Alps SKQG, 5.2 x 5.2 mm, 4 pads",
        (-2.6, -2.6, 2.6, 2.6),
        &[("1", -3.1, -1.85, 1.8, 1.1), ("1", 3.1, -1.85, 1.8, 1.1), ("2", -3.1, 1.85, 1.8, 1.1), ("2", 3.1, 1.85, 1.8, 1.1)],
    ),
];

pub(crate) fn fixed(name: &str) -> Option<B> {
    let &(_, text, body, pads) = FIXED.iter().find(|f| f.0 == name)?;
    let mut b = B::new(text);
    for &(number, x, y, w, h) in pads {
        if name == "SOT-89-3" && number == "2" {
            // The centre lead widens into the land under the tab, 3.125 x 1.733 mm.
            let (lead, tab, end) = (h / 2.0, 0.8665, w / 2.0 + 3.125);
            let outline = [(-w / 2.0, -lead), (w / 2.0, -lead), (w / 2.0, -tab), (end, -tab), (end, tab), (w / 2.0, tab), (w / 2.0, lead), (-w / 2.0, lead)];
            b.smd_polygon(number, x, y, &outline);
        } else {
            b.smd(number, x, y, w, h);
        }
    }
    // The chamfered corner of the outline marks pin 1 where that is the top left pad.
    if pads[0].1 < 0.0 && pads[0].2 < 0.0 {
        b.body_ic(body.0, body.1, body.2, body.3);
    } else {
        b.body(body.0, body.1, body.2, body.3);
    }
    Some(b.done(0.25))
}

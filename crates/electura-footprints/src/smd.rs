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
    // Resettable fuses only.
    ("2920", "7451", 3.3875, 1.925, 5.45),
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
        "Fuse" => (CHIP_D, "Fuse", false),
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
// Aluminium electrolytic capacitors and resistor arrays
// ---------------------------------------------------------------------------------------------

/// SMD electrolytic capacitors: can diameter, height range, side of the square base, pad centre
/// distance, pad size.
const CP_ELEC: &[(f64, f64, f64, f64, f64, f64, f64)] = &[
    (4.0, 3.0, 6.0, 4.3, 1.8, 2.6, 1.6),
    (5.0, 3.0, 6.0, 5.3, 2.2, 3.0, 1.6),
    (6.3, 3.0, 4.5, 6.6, 2.7, 3.5, 1.6),
    (6.3, 5.7, 5.8, 6.6, 2.7, 3.5, 1.6),
    (6.3, 7.7, 7.7, 6.6, 2.7, 3.5, 1.6),
    (6.3, 4.9, 10.0, 6.6, 2.8, 3.5, 1.6),
    (8.0, 5.4, 6.7, 8.3, 3.05, 4.0, 2.5),
    (8.0, 10.0, 10.2, 8.3, 3.25, 3.5, 2.5),
    (8.0, 10.5, 10.5, 8.3, 3.7, 4.4, 2.5),
    (10.0, 7.7, 7.9, 10.3, 4.35, 4.4, 1.9),
    (10.0, 10.0, 10.2, 10.3, 4.0, 4.0, 2.5),
    (10.0, 10.5, 12.5, 10.3, 4.2, 4.4, 2.5),
    (10.0, 14.3, 14.3, 10.3, 4.2, 4.4, 2.5),
];

/// `CP_Elec_6.3x5.4`: can diameter and height in mm. Pad 1 is positive.
pub(crate) fn electrolytic(name: &str) -> Option<B> {
    let (d, h) = name.strip_prefix("CP_Elec_")?.split_once('x')?;
    let (d, h) = (number(d)?, number(h)?);
    let &(_, _, _, base, cx, pw, ph) = CP_ELEC.iter().find(|c| c.0 == d && (c.1..=c.2).contains(&h))?;
    let text = format!("Electrolytic capacitor, SMD, diameter {} mm, height {} mm, base {} x {} mm", num(d), num(h), num(base), num(base));
    let mut b = two_pads(text, (base, base), cx, pw, ph, true);
    b.circle("fab", 0.0, 0.0, d / 2.0);
    Some(b)
}

/// Resistor arrays: name, body, pitch, pad centre distance, pad length, width of the inner and of
/// the outer pads.
type Array = (&'static str, (f64, f64), f64, f64, f64, f64, f64);

const ARRAYS: &[Array] = &[
    ("R_Array_Convex_4x0402", (1.0, 2.0), 0.5, 0.5, 0.5, 0.3, 0.4),
    ("R_Array_Convex_4x0603", (1.6, 3.2), 0.8, 0.9, 0.8, 0.4, 0.5),
    ("R_Array_Convex_4x1206", (3.2, 5.2), 1.33, 1.5, 0.9, 0.9, 0.9),
    ("R_Array_Concave_4x0402", (1.0, 2.0), 0.5, 0.5, 0.5, 0.32, 0.32),
    ("R_Array_Concave_4x0603", (1.6, 3.2), 0.8, 0.85, 0.9, 0.4, 0.4),
];

/// Four resistors in one body, pins numbered like an IC: 1 and 8 are the first resistor.
pub(crate) fn resistor_array(name: &str) -> Option<B> {
    let &(_, body, pitch, cx, len, inner, outer) = ARRAYS.iter().find(|a| a.0 == name)?;
    let mut b = B::new(format!("Resistor array, 4 resistors, 8 pads, {} x {} mm, pitch {} mm", num(body.0), num(body.1), num(pitch)));
    for i in 0..8 {
        let (row, side) = if i < 4 { (i, -1.0) } else { (7 - i, 1.0) };
        let end = row == 0 || row == 3;
        // The end pads are wider, outward: their inner edge stays where that of an inner pad is.
        let y = (row as f64 - 1.5) * pitch;
        b.smd(i + 1, side * cx, y, len, if end { outer } else { inner });
    }
    b.body(-body.0 / 2.0, -body.1 / 2.0, body.0 / 2.0, body.1 / 2.0);
    Some(b.done(0.25))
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
    ("D_SOD-123F", "Diode, SOD-123F (flat leads)", 2.8, 1.8, 1.4, 1.1, 1.1, true),
    ("D_SOD-128", "Diode, SOD-128 (flat leads)", 3.8, 2.5, 2.2, 1.4, 2.1, true),
    ("D_SOD-323F", "Diode, SOD-323F (SC-90, flat leads)", 1.7, 1.25, 1.1, 0.5, 0.5, true),
    ("D_SOD-923", "Diode, SOD-923", 0.8, 0.6, 0.42, 0.36, 0.25, true),
    ("D_SOD-882", "Diode, SOD-882 (DFN1006-2)", 1.0, 0.6, 0.35, 0.4, 0.7, true),
    ("D_SMF", "Diode, SMF (DO-219AB)", 2.8, 1.8, 1.45, 1.3, 1.4, true),
    ("D_MELF", "Diode, MELF (DO-213AB)", 5.2, 2.6, 2.4, 1.5, 2.7, true),
    ("D_MiniMELF", "Diode, MiniMELF (SOD-80, LL-34)", 3.3, 1.6, 1.75, 1.3, 1.7, true),
    ("D_MicroMELF", "Diode, MicroMELF", 1.9, 1.15, 0.8, 0.8, 1.2, true),
    ("R_MELF_MMB-0207", "Resistor, MELF 0207", 5.8, 2.2, 2.45, 2.1, 2.6, false),
    ("R_MiniMELF_MMA-0204", "Resistor, MiniMELF 0204", 3.6, 1.4, 1.5, 1.5, 1.8, false),
    ("R_MicroMELF_MMU-0102", "Resistor, MicroMELF 0102", 2.2, 1.1, 0.95, 1.2, 1.5, false),
    ("Crystal_SMD_5032-2Pin_5.0x3.2mm", "Crystal, SMD 5032, 2 pads, 5.0 x 3.2 mm", 5.0, 3.2, 1.85, 2.0, 2.4, false),
    ("Crystal_SMD_HC49-SD", "Crystal, HC-49/S SMD, 11.4 x 4.7 mm", 11.4, 4.7, 4.25, 4.5, 2.0, false),
    ("Crystal_SMD_2012-2Pin_2.0x1.2mm", "Crystal, SMD 2012 (32.768 kHz), 2 pads, 2.0 x 1.2 mm", 2.0, 1.2, 0.7, 0.6, 1.1, false),
    ("Crystal_SMD_7050-2Pin_7.0x5.0mm", "Crystal, SMD 7050, 2 pads, 7.0 x 5.0 mm", 7.0, 5.0, 2.6, 2.8, 3.0, false),
    ("L_Bourns-SRN4018", "Inductor, shielded, 4 x 4 x 1.8 mm (Bourns SRN4018)", 4.0, 4.0, 1.525, 1.5, 3.6, false),
    ("L_Bourns-SRN6028", "Inductor, shielded, 6 x 6 x 2.8 mm (Bourns SRN6028)", 6.0, 6.0, 2.35, 1.6, 5.7, false),
    ("L_Bourns_SRN6045TA", "Inductor, shielded, 6 x 6 x 4.5 mm (Bourns SRN6045TA)", 6.0, 6.0, 2.075, 2.35, 5.1, false),
    ("L_Coilcraft_XAL4020-XXX", "Power inductor, moulded, 4 x 4 x 2.1 mm (Coilcraft XAL4020)", 4.0, 4.0, 1.185, 0.98, 3.4, false),
    ("L_Coilcraft_XAL5030-XXX", "Power inductor, moulded, 5.3 x 5.5 x 3.1 mm (Coilcraft XAL5030)", 5.28, 5.48, 1.655, 1.18, 4.7, false),
    ("L_Coilcraft_XAL6060-XXX", "Power inductor, moulded, 6.4 x 6.6 x 6.1 mm (Coilcraft XAL6060)", 6.36, 6.56, 2.02, 1.43, 5.5, false),
    ("L_7.3x7.3_H3.5", "Inductor, 7.3 x 7.3 x 3.5 mm", 7.3, 7.3, 3.2, 1.5, 2.2, false),
    ("L_7.3x7.3_H4.5", "Inductor, 7.3 x 7.3 x 4.5 mm", 7.3, 7.3, 3.2, 1.5, 2.2, false),
    ("L_12x12mm_H4.5mm", "Inductor, 12 x 12 x 4.5 mm", 12.0, 12.0, 4.95, 2.9, 5.4, false),
    ("L_12x12mm_H6mm", "Inductor, 12 x 12 x 6 mm", 12.0, 12.0, 4.95, 2.9, 5.4, false),
    ("L_12x12mm_H8mm", "Inductor, 12 x 12 x 8 mm", 12.0, 12.0, 4.95, 2.9, 5.4, false),
    ("L_Sunlord_SWPA3015S", "Inductor, shielded, 3 x 3 x 1.5 mm (Sunlord SWPA3015)", 3.0, 3.0, 1.15, 0.8, 2.7, false),
    ("L_Sunlord_SWPA4030S", "Inductor, shielded, 4 x 4 x 3 mm (Sunlord SWPA4030)", 4.0, 4.0, 1.5, 1.1, 3.7, false),
    ("L_Sunlord_SWPA5040S", "Inductor, shielded, 5 x 5 x 4 mm (Sunlord SWPA5040)", 5.0, 5.0, 1.85, 1.4, 4.2, false),
    ("L_Sunlord_SWPA6045S", "Inductor, shielded, 6 x 6 x 4.5 mm (Sunlord SWPA6045)", 6.0, 6.0, 2.25, 1.7, 5.7, false),
    ("L_Sunlord_SWPA8040S", "Inductor, shielded, 8 x 8 x 4 mm (Sunlord SWPA8040)", 8.0, 8.0, 3.0, 2.2, 7.5, false),
    ("L_Sunlord_MWSA0402S", "Power inductor, moulded, 4.4 x 4.2 x 2 mm (Sunlord MWSA0402)", 4.4, 4.2, 1.85, 1.5, 2.5, false),
    ("L_Sunlord_MWSA0503S", "Power inductor, moulded, 5.4 x 5.2 x 3 mm (Sunlord MWSA0503)", 5.4, 5.2, 2.05, 1.9, 2.5, false),
    ("L_Sunlord_MWSA0603S", "Power inductor, moulded, 7.1 x 6.6 x 3 mm (Sunlord MWSA0603)", 7.1, 6.6, 3.025, 2.35, 3.5, false),
    ("L_Sunlord_MWSA1004S", "Power inductor, moulded, 11.5 x 10 x 4 mm (Sunlord MWSA1004)", 11.5, 10.0, 4.75, 4.1, 4.1, false),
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
        "TSOT-23-5",
        "TSOT-23-5, 5 pins, body 1.6 x 2.9 mm, pitch 0.95 mm, 1 mm high",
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
        "TSOT-23-6",
        "TSOT-23-6, 6 pins, body 1.6 x 2.9 mm, pitch 0.95 mm, 1 mm high",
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
        "TSOT-23-8",
        "TSOT-23-8, 8 pins, body 1.6 x 2.9 mm, pitch 0.65 mm, 1 mm high",
        (-0.8, -1.45, 0.8, 1.45),
        &[
            ("1", -1.1375, -0.975, SOT23N_W, 0.45),
            ("2", -1.1375, -0.325, SOT23N_W, 0.45),
            ("3", -1.1375, 0.325, SOT23N_W, 0.45),
            ("4", -1.1375, 0.975, SOT23N_W, 0.45),
            ("5", 1.1375, 0.975, SOT23N_W, 0.45),
            ("6", 1.1375, 0.325, SOT23N_W, 0.45),
            ("7", 1.1375, -0.325, SOT23N_W, 0.45),
            ("8", 1.1375, -0.975, SOT23N_W, 0.45),
        ],
    ),
    (
        "SOT-723",
        "SOT-723, 3 pins, body 0.8 x 1.2 mm, pitch 0.4 mm",
        (-0.4, -0.6, 0.4, 0.6),
        &[("1", -0.575, -0.4, 0.45, 0.35), ("2", -0.575, 0.4, 0.45, 0.35), ("3", 0.575, 0.0, 0.45, 0.4)],
    ),
    (
        "SOT-883",
        "SOT-883 (DFN1006-3), 3 pads, body 0.6 x 1.0 mm",
        (-0.5, -0.3, 0.5, 0.3),
        &[("1", -0.35, -0.225, 0.4, 0.25), ("2", -0.35, 0.225, 0.4, 0.25), ("3", 0.35, 0.0, 0.4, 0.7)],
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
        "Crystal_SMD_2016-4Pin_2.0x1.6mm",
        "Crystal, SMD 2016, 4 pads, 2.0 x 1.6 mm",
        (-1.0, -0.8, 1.0, 0.8),
        &[("1", -0.7, 0.55, 0.9, 0.8), ("2", 0.7, 0.55, 0.9, 0.8), ("3", 0.7, -0.55, 0.9, 0.8), ("4", -0.7, -0.55, 0.9, 0.8)],
    ),
    (
        "Crystal_SMD_7050-4Pin_7.0x5.0mm",
        "Crystal, SMD 7050, 4 pads, 7.0 x 5.0 mm",
        (-3.5, -2.5, 3.5, 2.5),
        &[("1", -2.95, 1.35, 2.1, 1.7), ("2", 2.95, 1.35, 2.1, 1.7), ("3", 2.95, -1.35, 2.1, 1.7), ("4", -2.95, -1.35, 2.1, 1.7)],
    ),
    (
        "Oscillator_SMD_Abracon_ASE-4Pin_3.2x2.5mm",
        "Crystal oscillator, SMD, 4 pads, 3.2 x 2.5 mm (Abracon ASE)",
        (-1.6, -1.25, 1.6, 1.25),
        &[("1", -1.05, 0.825, 1.3, 1.1), ("2", 1.05, 0.825, 1.3, 1.1), ("3", 1.05, -0.825, 1.3, 1.1), ("4", -1.05, -0.825, 1.3, 1.1)],
    ),
    (
        "Oscillator_SMD_EuroQuartz_XO53-4Pin_5.0x3.2mm",
        "Crystal oscillator, SMD, 4 pads, 5.0 x 3.2 mm",
        (-2.5, -1.6, 2.5, 1.6),
        &[("1", -1.27, 1.1, 1.4, 1.2), ("2", 1.27, 1.1, 1.4, 1.2), ("3", 1.27, -1.1, 1.4, 1.2), ("4", -1.27, -1.1, 1.4, 1.2)],
    ),
    (
        "Oscillator_SMD_Abracon_ASV-4Pin_7.0x5.1mm",
        "Crystal oscillator, SMD, 4 pads, 7.0 x 5.1 mm (Abracon ASV)",
        (-3.5, -2.55, 3.5, 2.55),
        &[("1", -2.54, 2.0, 1.8, 2.0), ("2", 2.54, 2.0, 1.8, 2.0), ("3", 2.54, -2.0, 1.8, 2.0), ("4", -2.54, -2.0, 1.8, 2.0)],
    ),
    (
        "LED_RGB_5050-6",
        "RGB LED, 5050, 6 pads, 5.0 x 5.0 mm",
        (-2.5, -2.5, 2.5, 2.5),
        &[
            ("1", -2.4, -1.7, 2.0, 1.1),
            ("2", -2.4, 0.0, 2.0, 1.1),
            ("3", -2.4, 1.7, 2.0, 1.1),
            ("4", 2.4, 1.7, 2.0, 1.1),
            ("5", 2.4, 0.0, 2.0, 1.1),
            ("6", 2.4, -1.7, 2.0, 1.1),
        ],
    ),
    (
        "LED_SK6812MINI_PLCC4_3.5x3.5mm_P1.75mm",
        "Addressable RGB LED SK6812MINI, PLCC-4, 3.5 x 3.5 mm",
        (-1.75, -1.75, 1.75, 1.75),
        &[("1", -1.75, -0.875, 1.6, 0.85), ("2", -1.75, 0.875, 1.6, 0.85), ("3", 1.75, 0.875, 1.6, 0.85), ("4", 1.75, -0.875, 1.6, 0.85)],
    ),
    (
        "LED_WS2812B-2020_PLCC4_2.0x2.0mm",
        "Addressable RGB LED WS2812B-2020, 2.0 x 2.0 mm",
        (-1.1, -1.0, 1.1, 1.0),
        &[("1", -0.915, -0.55, 0.7, 0.7), ("2", -0.915, 0.55, 0.7, 0.7), ("3", 0.915, 0.55, 0.7, 0.7), ("4", 0.915, -0.55, 0.7, 0.7)],
    ),
    (
        "LED_SK6812_PLCC4_5.0x5.0mm_P3.2mm",
        "Addressable RGB LED SK6812, PLCC-4, 5.0 x 5.0 mm",
        (-2.5, -2.5, 2.5, 2.5),
        &[("1", -2.45, -1.6, 1.5, 1.0), ("2", -2.45, 1.6, 1.5, 1.0), ("3", 2.45, 1.6, 1.5, 1.0), ("4", 2.45, -1.6, 1.5, 1.0)],
    ),
    (
        "LED_PLCC_2835",
        "LED, PLCC 2835, 2.8 x 3.5 mm, cathode to the heat sink pad",
        (-1.75, -1.4, 1.75, 1.4),
        &[("1", -0.9, 0.0, 2.2, 2.2), ("2", 1.375, 0.0, 1.25, 2.2)],
    ),
    (
        "SC-74-6_1.55x2.9mm_P0.95mm",
        "SC-74-6 (SOT-457), 6 pins, body 1.55 x 2.9 mm, pitch 0.95 mm",
        (-0.775, -1.45, 0.775, 1.45),
        &[
            ("1", -1.15, -0.95, 1.6, 0.6),
            ("2", -1.15, 0.0, 1.6, 0.6),
            ("3", -1.15, 0.95, 1.6, 0.6),
            ("4", 1.15, 0.95, 1.6, 0.6),
            ("5", 1.15, 0.0, 1.6, 0.6),
            ("6", 1.15, -0.95, 1.6, 0.6),
        ],
    ),
    (
        "TO-277A",
        "TO-277A (SMPC), 2 anode leads and cathode tab (pad 3), body 4.6 x 6.5 mm",
        (-2.3, -3.25, 2.3, 3.25),
        &[("1", -1.04, -2.765, 1.4, 1.27), ("2", 1.04, -2.765, 1.4, 1.27), ("3", 0.0, 1.04, 4.8, 4.72)],
    ),
    (
        "SW_SPST_B3S-1000",
        "Tactile switch, Omron B3S-1000, 6 x 6 mm, 4 pads",
        (-3.0, -3.3, 3.0, 3.3),
        &[("1", -3.975, -2.25, 1.55, 1.3), ("1", 3.975, -2.25, 1.55, 1.3), ("2", -3.975, 2.25, 1.55, 1.3), ("2", 3.975, 2.25, 1.55, 1.3)],
    ),
    (
        "SW_Push_1P1T_XKB_TS-1187A",
        "Tactile switch, XKB TS-1187A, 5.1 x 5.1 mm, 4 pads",
        (-2.55, -2.55, 2.55, 2.55),
        &[("1", -3.0, -1.875, 1.0, 0.75), ("1", 3.0, -1.875, 1.0, 0.75), ("2", -3.0, 1.875, 1.0, 0.75), ("2", 3.0, 1.875, 1.0, 0.75)],
    ),
    (
        "SW_Push_1P1T_NO_CK_KMR2",
        "Tactile switch, C&K KMR2, 4.2 x 2.8 mm, 4 pads",
        (-2.1, -1.4, 2.1, 1.4),
        &[("1", -2.05, -0.8, 0.9, 1.0), ("1", 2.05, -0.8, 0.9, 1.0), ("2", -2.05, 0.8, 0.9, 1.0), ("2", 2.05, 0.8, 0.9, 1.0)],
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

//! A simple body for a component, from its footprint.
//!
//! The footprint says how large the package is from above (its `fab` outline) and where the pins are.
//! How high it is follows, in this order, from
//!
//! 1. the part's property [`HEIGHT`], when someone has entered it;
//! 2. the name of the footprint, where it says so (`CP_EIA-3528-21`, `SW_PUSH_6mm_H5mm`);
//! 3. the usual height of the package family, by its name ([`usual`]);
//! 4. a guess: from a list of packages whose usual height is not known for sure ([`rough`]), or from its size.
//!
//! [`Body::basis`] tells which one it was, so that nobody takes a guess for a fact. The heights of the
//! families are rounded nominal or largest values of the packages, not those of one maker's part.

use super::{Frame, Loop, Material, Profile, Solid};
use crate::geom::{points_box, signed_area2};
use crate::{BoardSide, Footprint, Graphic, Pad, PadKind};
use serde::Serialize;

/// The property of a part that holds its height above the board in millimetres.
pub const HEIGHT: &str = "height";

/// How far pins reach out of the other side of the board.
const TAIL: f64 = 1.5;

/// Where a height comes from.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Basis {
    Given,
    Name,
    Usual,
    Guess,
    /// Measured on the detailed model of the part.
    Model,
}

/// The body of a component, standing on the board with the zero of its footprint at the origin. The
/// surface of the board is at z = 0, y points up.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub solids: Vec<Solid>,
    /// Its highest point.
    pub height: f64,
    /// How far it reaches below the surface it stands on.
    pub below: f64,
    pub basis: Basis,
    /// The free height under a part that stands on pins or spacers.
    pub room: Option<f64>,
}

/// A height as someone writes it: `5`, `5.2 mm`, `5,2mm`. `None` for what is not a length above 0.
pub fn read_height(text: &str) -> Option<f64> {
    let t = text.trim().to_ascii_lowercase().replace(',', ".");
    let v: f64 = t.strip_suffix("mm").unwrap_or(&t).trim().parse().ok()?;
    (v > 0.0 && v <= 500.0).then_some(v)
}

/// `5.3mm` or `5.3`.
fn number(t: &str) -> Option<f64> {
    t.strip_suffix("mm").unwrap_or(t).parse().ok().filter(|v: &f64| v.is_finite() && *v > 0.0)
}

/// The height the name of a footprint states.
fn named(name: &str) -> Option<f64> {
    let mut tokens = name.split('_');
    if let Some(eia) = name.strip_prefix("CP_EIA-") {
        // EIA case codes give the height in tenths of a millimetre.
        let h = number(eia.split('_').next()?.split('-').nth(1)?)?;
        return Some(if h > 100.0 { h / 100.0 } else { h / 10.0 });
    }
    if let Some(size) = name.strip_prefix("CP_Elec_") {
        return number(size.split('_').next()?.split('x').nth(1)?);
    }
    if let Some(size) = name.strip_prefix("Buzzer_") {
        if let Some(h) = size.split(['R', '_']).next().and_then(|t| t.split('x').nth(1)).and_then(number) {
            return Some(h);
        }
    }
    tokens.find_map(|t| {
        let sizes: Vec<&str> = t.split('x').collect();
        match sizes.as_slice() {
            [a, b, c] if t.ends_with("mm") => number(a).and(number(b)).and(number(c)),
            [one] => one.strip_prefix('H').filter(|r| r.ends_with("mm") || name.starts_with("L_")).and_then(number),
            _ => None,
        }
    })
}

/// Chip parts: imperial code, then the usual height as resistor, capacitor, inductor, LED or diode.
const CHIPS: &[(&str, [f64; 4])] = &[
    ("01005", [0.13, 0.2, 0.2, 0.2]),
    ("0201", [0.23, 0.3, 0.3, 0.3]),
    ("0402", [0.35, 0.5, 0.5, 0.45]),
    ("0504", [0.5, 0.8, 0.8, 0.6]),
    ("0508", [0.5, 0.8, 0.8, 0.6]),
    ("0603", [0.45, 0.8, 0.8, 0.8]),
    ("0612", [0.55, 0.9, 0.9, 0.8]),
    ("0805", [0.5, 1.25, 1.25, 0.8]),
    ("1008", [0.6, 1.6, 1.8, 1.1]),
    ("1206", [0.55, 1.6, 1.6, 1.1]),
    ("1210", [0.55, 2.5, 2.2, 1.9]),
];

/// The height above the board that packages of a family usually have, by how their name begins. The
/// longer name of two that fit comes first.
const USUAL: &[(&str, f64)] = &[
    ("Ai-Thinker-Ra-01", 3.2),
    ("Aosong_DHT11", 15.5),
    ("Arduino_", 8.5),
    ("BarrelJack", 11.0),
    ("BGA", 1.4),
    ("Bosch_LGA-14_3x2.5", 0.9),
    ("Bosch_LGA-8", 0.95),
    ("C_Rect_L13.0mm_W4.0mm", 9.0),
    ("C_Rect_L13.0mm_W6.0mm", 12.0),
    ("C_Rect_L18.0mm_W6.0mm", 12.5),
    ("C_Rect_L18.0mm_W9.0mm", 16.0),
    ("C_Rect_L26.5mm_W8.5mm", 18.5),
    ("C_Rect_L7.2mm_W2.5mm", 6.5),
    ("C_Rect_L7.2mm_W3.5mm", 8.5),
    ("C_Rect_L7.2mm_W4.5mm", 9.5),
    ("C_Rect_L7.2mm_W7.2mm", 13.0),
    ("Converter_DCDC_RECOM_R-78E", 10.4),
    ("Crystal_SMD_2016", 0.6),
    ("Crystal_SMD_3225", 0.8),
    ("Crystal_SMD_HC49", 4.3),
    ("Crystal_HC49-4H", 3.6),
    ("Crystal_HC49-U", 13.5),
    ("Crystal_SMD", 1.2),
    ("D_MicroMELF", 1.15),
    ("D_MiniMELF", 1.6),
    ("D_SOD-123", 1.2),
    ("D_SOD-128", 1.0),
    ("D_SOD-323", 1.0),
    ("D_SOD-523", 0.65),
    ("D_SOD-882", 0.5),
    ("D_SOD-923", 0.4),
    ("D_DO-15_", 3.8),
    ("D_DO-201", 5.5),
    ("D_DO-35", 2.2),
    ("D_DO-41", 2.9),
    ("D_MELF", 2.6),
    ("D_SMA", 2.3),
    ("D_SMB", 2.4),
    ("D_SMC", 2.4),
    ("D_SMF", 1.0),
    ("DFN", 0.9),
    ("Diode_Bridge_Vishay_GBU", 18.5),
    ("Diode_Bridge_DIP-4", 3.3),
    ("DIP", 4.6),
    ("ESP-01", 9.0),
    ("ESP-12", 3.2),
    ("ESP32-", 3.2),
    ("Fuse_Littelfuse-NANO2", 2.7),
    ("Fuse_0603", 0.6),
    ("Fuse_0805", 0.8),
    ("Fuse_1206", 0.7),
    ("Fuse_1210", 0.7),
    ("Fuse_1812", 0.8),
    ("Fuse_2920", 1.1),
    ("Hirose_FH12", 2.0),
    ("HSOP-8", 1.7),
    ("HTSOP-8", 1.7),
    ("HTSSOP", 1.2),
    ("HVSSOP", 1.1),
    ("HVSON", 1.0),
    ("IDC-Header", 9.1),
    ("JST_GH_SM", 4.1),
    ("JST_SH_SM", 2.95),
    ("JST_PH_B", 6.0),
    ("JST_PH_S", 4.8),
    ("JST_XH_B", 7.0),
    ("JST_XH_S", 6.1),
    ("L_Coilcraft_XAL4020", 2.1),
    ("L_Coilcraft_XAL5030", 3.1),
    ("L_Coilcraft_XAL6060", 6.1),
    ("L_Sunlord_MWSA0402", 2.0),
    ("L_Sunlord_MWSA0503", 3.0),
    ("L_Sunlord_MWSA0603", 3.0),
    ("L_Sunlord_MWSA1004", 4.0),
    ("L_Sunlord_SWPA3015", 1.5),
    ("L_Sunlord_SWPA4030", 3.0),
    ("L_Sunlord_SWPA5040", 4.0),
    ("L_Sunlord_SWPA6045", 4.5),
    ("L_Sunlord_SWPA8040", 4.0),
    ("L_Bourns-SRN4018", 1.8),
    ("L_Bourns-SRN6028", 2.8),
    ("L_Bourns_SRN6045", 4.5),
    ("LED_RGB_5050-6", 1.6),
    ("LED_SK6812MINI", 1.9),
    ("LED_PLCC_2835", 0.8),
    ("LED_D10.0mm", 13.5),
    ("LED_SK6812_", 1.6),
    ("LED_WS2812B", 1.6),
    ("LED_D3.0mm", 5.3),
    ("LED_D5.0mm", 8.7),
    ("LED_D8.0mm", 11.0),
    ("LGA-14_3x2.5", 0.9),
    ("LGA-12_2x2", 1.0),
    ("LGA-16_3x3", 1.0),
    ("LQFP", 1.6),
    ("Molex_PicoBlade_53261", 3.4),
    ("Molex_Mini-Fit_Jr", 12.8),
    ("MSOP", 1.1),
    ("nRF24L01", 7.5),
    ("Oscillator_SMD_EuroQuartz_XO53", 1.3),
    ("Oscillator_SMD_Abracon_ASE", 1.2),
    ("Oscillator_SMD_Abracon_ASV", 1.8),
    ("PhoenixContact_MSTBA", 8.6),
    ("PhoenixContact_MC", 7.3),
    ("PinHeader_1x", 8.6),
    ("PinHeader_2x", 8.6),
    ("PinSocket_1x", 8.5),
    ("PinSocket_2x", 8.5),
    ("Potentiometer_Bourns_3296W", 10.0),
    ("Potentiometer_Bourns_3386P", 4.9),
    ("Pololu_", 6.5),
    ("QFN", 0.9),
    ("QSOP", 1.75),
    ("R_Array_Concave_4x0402", 0.45),
    ("R_Array_Concave_4x0603", 0.6),
    ("R_Array_Convex_4x0402", 0.45),
    ("R_Array_Convex_4x0603", 0.6),
    ("R_Array_Convex_4x1206", 0.6),
    ("R_Array_SIP", 5.1),
    ("R_MicroMELF", 1.1),
    ("R_MiniMELF", 1.4),
    ("R_MELF", 2.2),
    ("Relay_DPDT_Finder_40.52", 25.0),
    ("Relay_DPDT_Omron_G5V-2", 11.5),
    ("Relay_SPDT_Omron-G5LE", 19.0),
    ("Relay_SPDT_SANYOU_SRD", 15.6),
    ("Relay_DPDT_Omron_G6S", 9.4),
    ("RJ45", 13.5),
    ("SC-74-6", 1.1),
    ("Sensirion_DFN-4", 0.5),
    ("Sensirion_DFN-8", 0.9),
    ("SMDIP", 3.9),
    ("SOP-16_", 1.9),
    ("SOT-143", 1.1),
    ("SOT-223", 1.8),
    ("SOT-23-", 1.45),
    ("SOT-323", 1.1),
    ("SOT-353", 1.1),
    ("SOT-363", 1.1),
    ("SOT-523", 0.9),
    ("SOT-563", 0.6),
    ("SOT-723", 0.5),
    ("SOT-883", 0.5),
    ("SOP-4_", 2.1),
    ("SOT-23", 1.1),
    ("SOT-89", 1.6),
    ("SOIC", 1.75),
    ("SO-", 1.75),
    ("SSOP", 2.0),
    ("ST_VL53L0X", 1.0),
    ("SW_Push_1P1T_XKB_TS-1187A", 1.5),
    ("SW_Push_1P1T_NO_CK_KMR2", 1.9),
    ("SW_SPST_PTS645Sx43", 4.3),
    ("SW_PUSH-12mm", 7.3),
    ("SW_PUSH_6mm", 4.3),
    ("SW_SPST_B3S", 4.3),
    ("SW_SPST_B3U", 1.6),
    ("TerminalBlock_Phoenix_MKDS", 10.0),
    ("TerminalBlock_Phoenix_PT", 10.0),
    ("Texas_DSG0008A", 0.8),
    ("TO-220-3_Horizontal", 4.6),
    ("TO-277A", 1.1),
    ("TO-126", 14.5),
    ("TO-220", 19.5),
    ("TO-247", 25.0),
    ("TO-252", 2.4),
    ("TO-263", 4.6),
    ("TO-92L", 10.0),
    ("TO-92", 7.0),
    ("TQFP", 1.2),
    ("TSOT-23", 1.0),
    ("TSSOP", 1.2),
    ("U.FL", 1.25),
    ("ublox_NEO", 2.4),
    ("UFQFPN", 0.6),
    ("UQFN", 0.6),
    ("USB_Micro-B", 2.6),
    ("USB_Mini-B", 4.0),
    ("USB_A", 7.0),
    ("USB_B", 11.0),
    ("USB_C", 3.3),
    ("VQFN", 1.0),
    ("VSSOP", 1.1),
    ("VSON", 0.8),
    ("WEMOS_", 7.5),
    ("WQFN", 0.8),
    ("WSON", 0.8),
];

/// Packages whose usual height is not known for sure: better than one from their size, but still a guess.
const ROUGH: &[(&str, f64)] = &[
    ("Potentiometer_Bourns_PTV09A", 20.0),
    ("Potentiometer_Bourns_TC33X", 1.3),
    ("Diode_Bridge_Round", 5.5),
    ("Diode_Bridge_Vishay_KBU", 19.0),
    ("Diode_Bridge_Vishay_KBL", 15.0),
    ("TO-3P-3_Vertical", 23.0),
    ("TO-251", 9.0),
    ("TO-262", 12.0),
    ("LGA-16_4x4", 1.1),
    ("JST_GH_BM", 4.3),
    ("JST_SH_BM", 4.3),
    ("JST_EH", 8.0),
    ("JST_VH", 9.5),
    ("JST_ZH", 6.0),
    ("Molex_KK-254", 11.5),
    ("Molex_PicoBlade_53047", 4.2),
    ("Molex_PicoBlade_53398", 4.2),
    ("FanPinHeader", 11.5),
    ("NS-Tech_Grove", 8.0),
    ("SMA_Amphenol", 13.5),
    ("RaspberryPi_Pico", 14.0),
    ("Adafruit_Feather", 14.0),
    ("HOPERF_RFM9XW", 2.0),
    ("Vishay_MOLD-3Pin", 8.0),
    ("R_LDR_5.1x4.3", 5.0),
    ("SW_DIP_SPSTx02_Slide_9.78x7.26mm_W7.62mm", 6.0),
    ("SW_DIP_SPSTx04_Slide_9.78x12.34mm_W7.62mm", 6.0),
    ("SW_DIP_SPSTx08_Slide_9.78x22.5mm_W7.62mm", 6.0),
    ("SW_DIP_SPST", 4.0),
    ("SW_SPDT_CK_JS102011", 3.5),
    ("Relay_SPDT_Finder_36.11", 16.0),
    ("Fuseholder_Cylinder-5x20", 11.0),
    ("Fuseholder_TR5", 9.0),
    ("BatteryHolder_Keystone_3034", 4.0),
    ("BatteryHolder_Keystone_103", 6.0),
];

/// The number behind `key` in a name of the kind `R_Axial_DIN0207_L6.3mm_D2.5mm`.
fn size(name: &str, key: char) -> Option<f64> {
    name.split('_').find_map(|t| t.strip_prefix(key).filter(|r| r.ends_with("mm")).and_then(number))
}

fn listed(list: &[(&str, f64)], name: &str) -> Option<f64> {
    list.iter().find(|(start, _)| name.starts_with(start)).map(|x| x.1)
}

/// A height to begin with where the usual one is not known for sure.
pub fn rough(name: &str) -> Option<f64> {
    listed(ROUGH, name)
}

/// The usual height of the package a name stands for.
pub fn usual(name: &str) -> Option<f64> {
    if name.contains("Metric") && !name.starts_with("Fuse_") {
        let mut t = name.split('_');
        let kind = match t.next()? {
            "R" => 0,
            "C" => 1,
            "L" => 2,
            "LED" | "D" => 3,
            _ => return None,
        };
        let code = t.next()?;
        let known = CHIPS.iter().find(|c| c.0 == code).map(|c| c.1[kind]);
        // What is larger is not much higher.
        return known.or(Some([0.6, 2.5, 2.5, 2.0][kind]));
    }
    if name.starts_with("R_Axial") {
        let (l, d) = (size(name, 'L')?, size(name, 'D')?);
        return Some(if name.ends_with("Vertical") { l + 2.5 } else { d + 0.2 });
    }
    if name.starts_with("CP_Radial") {
        // The usual can for each diameter; the same diameter comes in several heights.
        let d = size(name, 'D')?;
        return Some([(5.0, 11.0), (6.3, 11.0), (8.0, 12.0), (10.0, 16.0), (13.0, 20.0), (16.0, 25.0)].iter().find(|x| d <= x.0).map_or(35.0, |x| x.1));
    }
    if name.starts_with("C_Disc") {
        return Some(size(name, 'D')? + 2.0);
    }
    if name.starts_with("SOIC") && (name.contains("W_") || name.contains("_7.5x")) {
        return Some(2.65);
    }
    if name.starts_with("SOIC") && name.contains("_5.3x") {
        return Some(2.1);
    }
    if name.starts_with("Pin") && !name.contains("P2.54mm") {
        return Some(match (name.starts_with("PinSocket"), name.contains("P2.00mm")) {
            (true, _) => 4.4,
            (false, true) => 6.0,
            (false, false) => 4.0,
        });
    }
    if name.starts_with("PinHeader") && name.ends_with("Horizontal") {
        return Some(2.6);
    }
    listed(USUAL, name)
}

/// Things that are only copper, a hole or print.
fn bodiless(fp: &Footprint, name: &str) -> bool {
    const FLAT: &[&str] = &["MountingHole", "TestPoint", "Fiducial", "Logo", "Symbol", "NetTie", "SolderJumper", "Jumper_", "SolderPad", "Solderpad", "EdgeConnector", "ToolingHole", "Tag-Connect"];
    let library = fp.id.rsplit_once(':').map_or("", |x| x.0);
    FLAT.iter().any(|f| name.starts_with(f) || library.ends_with(f) || library.contains(&format!("{f}:"))) || fp.pads.iter().all(|p| p.kind == PadKind::Npth)
}

// ---- the outline ---------------------------------------------------------------------------------------

/// The lines of a drawing on the fabrication layer as chains of points; the last says whether it is closed.
fn chain(g: &Graphic) -> Option<(Vec<[f64; 2]>, bool)> {
    let arc = |cx: f64, cy: f64, r: f64, a1: f64, a2: f64| {
        let n = ((a2 - a1).abs() / 15.0).ceil().max(2.0) as usize;
        (0..=n)
            .map(|i| {
                let (s, c) = (a1 + (a2 - a1) * i as f64 / n as f64).to_radians().sin_cos();
                [cx + r * c, cy + r * s]
            })
            .collect::<Vec<_>>()
    };
    match g {
        Graphic::Line { pts, closed, .. } => {
            let same = pts.len() > 3 && pts.first() == pts.last();
            Some((pts[..pts.len() - usize::from(same)].to_vec(), *closed || same))
        }
        Graphic::Rect { x, y, w, h, .. } => Some((vec![[*x, *y], [x + w, *y], [x + w, y + h], [*x, y + h]], true)),
        Graphic::Arc { cx, cy, r, a1, a2, .. } => Some((arc(*cx, *cy, *r, *a1, if a2 < a1 { a2 + 360.0 } else { *a2 }), false)),
        Graphic::Circle { .. } | Graphic::Text { .. } => None,
    }
}

/// Join lines whose ends meet into closed ones.
fn joined(mut open: Vec<Vec<[f64; 2]>>) -> Vec<Vec<[f64; 2]>> {
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.005;
    let mut out = Vec::new();
    while let Some(mut line) = open.pop() {
        loop {
            let (first, last) = (line[0], line[line.len() - 1]);
            if line.len() > 3 && near(first, last) {
                line.pop();
                out.push(line);
                break;
            }
            let Some(i) = open.iter().position(|o| near(o[0], last) || near(o[o.len() - 1], last)) else { break };
            let mut next = open.swap_remove(i);
            if !near(next[0], last) {
                next.reverse();
            }
            line.extend(next.into_iter().skip(1));
        }
    }
    out
}

/// The outline of a package, y up.
#[derive(Clone, Debug)]
struct Outline {
    shape: Loop,
    /// The box around it.
    b: [f64; 4],
}

fn outline(fp: &Footprint) -> Option<Outline> {
    let turned = |pts: &[[f64; 2]]| -> Outline {
        let mut p: Vec<[f64; 2]> = pts.iter().map(|p| [p[0], -p[1]]).collect();
        if signed_area2(&p) < 0.0 {
            p.reverse();
        }
        Outline { b: points_box(&p), shape: Loop::Points(p) }
    };
    let rect = |b: [f64; 4]| turned(&[[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]]);
    let on = |layer: &'static str| fp.graphics.iter().filter(move |g| g.layer == layer).map(|g| &g.shape);

    let mut closed: Vec<Outline> = Vec::new();
    let mut open = Vec::new();
    for g in on("fab") {
        match (g, chain(g)) {
            (Graphic::Circle { cx, cy, r, .. }, _) => closed.push(Outline { shape: Loop::Circle { at: [*cx, -cy], r: *r }, b: [cx - r, -cy - r, cx + r, -cy + r] }),
            (_, Some((pts, true))) if pts.len() >= 3 => closed.push(turned(&pts)),
            (_, Some((pts, false))) if pts.len() >= 2 => open.push(pts),
            _ => {}
        }
    }
    let all = points_box(&open.concat());
    closed.extend(joined(open).iter().map(|p| turned(p)));
    let area = |o: &Outline| match &o.shape {
        Loop::Points(p) => signed_area2(p) / 2.0,
        _ => (o.b[2] - o.b[0]).powi(2) * 0.785,
    };
    let largest = closed.into_iter().max_by(|a, b| area(a).total_cmp(&area(b)));
    let whole = (all[2] - all[0]) * (all[3] - all[1]);
    // Lines that do not close into most of what they span are no outline by themselves.
    if let Some(o) = largest.filter(|o| area(o) > 0.05 && !(whole.is_finite() && area(o) < 0.3 * whole)) {
        return Some(o);
    }
    if whole.is_finite() && whole > 0.05 {
        return Some(rect(all));
    }
    // No drawing of the body: the courtyard less its usual margin, or the pads.
    let yard = crate::board::footprint_box(fp)?;
    let has_yard = on("courtyard").next().is_some();
    let m = if has_yard { 0.25f64.min((yard[2] - yard[0]) / 4.0).min((yard[3] - yard[1]) / 4.0) } else { 0.0 };
    let b = [yard[0] + m, yard[1] + m, yard[2] - m, yard[3] - m];
    (b[2] - b[0] > 0.05 && b[3] - b[1] > 0.05).then(|| rect(b))
}

// ---- building ------------------------------------------------------------------------------------------

struct Maker<'a> {
    fp: &'a Footprint,
    solids: Vec<Solid>,
    /// How far the pins go down.
    tail: f64,
}

/// A box `(x0, y0, x1, y1)`, y up.
type Box4 = [f64; 4];

impl Maker<'_> {
    fn add(&mut self, frame: Frame, outline: Loop, length: f64, material: Material) {
        if length > 1e-6 {
            self.solids.push(Solid { frame, profile: Profile { outline, holes: vec![] }, length, material });
        }
    }

    fn upright(&mut self, shape: &Loop, z: [f64; 2], material: Material) {
        self.add(Frame::level(z[0]), shape.clone(), z[1] - z[0], material);
    }

    fn block(&mut self, b: Box4, z: [f64; 2], material: Material) {
        if b[2] - b[0] > 1e-6 && b[3] - b[1] > 1e-6 {
            self.upright(&Loop::Points(vec![[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]]), z, material);
        }
    }

    fn can(&mut self, at: [f64; 2], r: f64, z: [f64; 2], material: Material) {
        self.upright(&Loop::Circle { at, r }, z, material);
    }

    /// A round bar lying along x from `x[0]` to `x[1]`, or along y.
    fn bar(&mut self, along_x: bool, s: [f64; 2], across: f64, z: f64, r: f64, material: Material) {
        let frame = match along_x {
            // u × v is the way it grows: y × z = x, z × x = y.
            true => Frame { o: [s[0], across, z], u: [0.0, 1.0, 0.0], v: [0.0, 0.0, 1.0] },
            false => Frame { o: [across, s[0], z], u: [0.0, 0.0, 1.0], v: [1.0, 0.0, 0.0] },
        };
        self.add(frame, Loop::Circle { at: [0.0, 0.0], r }, s[1] - s[0], material);
    }

    fn pads(&self, kind: PadKind) -> impl Iterator<Item = &Pad> {
        self.fp.pads.iter().filter(move |p| p.kind == kind)
    }

    /// A pin in every plated hole, from `top` down through the board.
    fn pins(&mut self, top: f64, square: Option<f64>) {
        let pads: Vec<Pad> = self.pads(PadKind::Through).cloned().collect();
        for p in pads {
            let Some(d) = p.drill.filter(|d| *d > 0.0) else { continue };
            let (x, y, z) = (p.x, -p.y, [-self.tail, top]);
            // Large holes hold tabs, whose pins are thin compared with the hole.
            let w = if d > 2.0 { d * 0.5 } else { d * 0.72 };
            match (square, p.slot) {
                (_, Some(slot)) if slot > d => {
                    let (l, t) = ((slot - d + w) / 2.0, w / 4.0);
                    let turned = (p.h > p.w) != ((p.rot.rem_euclid(180.0) - 90.0).abs() < 45.0);
                    let b = if turned { [x - t, y - l, x + t, y + l] } else { [x - l, y - t, x + l, y + t] };
                    self.block(b, z, Material::Metal);
                }
                (Some(s), _) if s * 1.3 < d * 1.45 => {
                    let h = s.min(d * 0.7) / 2.0;
                    self.block([x - h, y - h, x + h, y + h], z, Material::Metal);
                }
                _ => self.can([x, y], w / 2.0, z, Material::Metal),
            }
        }
    }

    /// Bent leads from the sides of the body `b` down to the pads that reach out from under it.
    fn leads(&mut self, b: Box4, high: f64) {
        let pads: Vec<Pad> = self.pads(PadKind::Smd).filter(|p| p.side == BoardSide::Top).cloned().collect();
        for p in pads {
            let e = p.extent();
            let e = [e[0], -e[3], e[2], -e[1]];
            // How far the pad reaches out on each side: left, down, right, up.
            let out = [b[0] - e[0], b[1] - e[1], e[2] - b[2], e[3] - b[3]];
            let side = (0..4).max_by(|i, j| out[*i].total_cmp(&out[*j])).unwrap_or(0);
            if out[side] < 0.15 {
                continue;
            }
            let across_x = side % 2 == 1;
            let (lo, hi) = if across_x { (e[0], e[2]) } else { (e[1], e[3]) };
            let (mid, width) = ((lo + hi) / 2.0, (hi - lo) * 0.72);
            // The lead seen from the side: `t` away from the body, then up.
            let reach = out[side] * 0.86;
            let thick = (high * 0.12).clamp(0.08, 0.5).min(reach * 0.4);
            let bend = (reach * 0.4).max(thick * 1.2).min(reach - thick * 0.5);
            let shape = vec![[-0.02, high], [-0.02, high - thick], [bend - thick, high - thick], [bend - thick, 0.0], [reach, 0.0], [reach, thick], [bend, thick], [bend, high]];
            let edge = b[side];
            let (sign, half) = (if side < 2 { -1.0 } else { 1.0 }, width / 2.0);
            // u away from the body, v up; the lead grows along u × v.
            let frame = match across_x {
                false => Frame { o: [edge, mid + sign * half, 0.0], u: [sign, 0.0, 0.0], v: [0.0, 0.0, 1.0] },
                true => Frame { o: [mid - sign * half, edge, 0.0], u: [0.0, sign, 0.0], v: [0.0, 0.0, 1.0] },
            };
            self.add(frame, Loop::Points(shape), width, Material::Metal);
        }
    }
}

/// The name of a footprint without its library.
fn short(fp: &Footprint) -> &str {
    let name = if fp.name.is_empty() { fp.id.rsplit(':').next().unwrap_or("") } else { fp.name.as_str() };
    name.rsplit(':').next().unwrap_or(name)
}

/// The height of a body that is `l` by `w` seen from above, and what it rests on.
fn high(fp: &Footprint, given: Option<f64>, [l, w]: [f64; 2]) -> (f64, Basis) {
    let name = short(fp);
    let through = fp.pads.iter().any(|p| p.kind == PadKind::Through);
    given
        .map(|h| (h, Basis::Given))
        .or_else(|| named(name).map(|h| (h, Basis::Name)))
        .or_else(|| usual(name).map(|h| (h, Basis::Usual)))
        .or_else(|| rough(name).map(|h| (h, Basis::Guess)))
        .unwrap_or_else(|| (if through { l.min(w).clamp(2.0, 15.0) } else { (l.min(w) * 0.4).clamp(0.5, 3.0) }, Basis::Guess))
}

/// The box around the body seen from above, in the coordinates of the footprint (x1, y1, x2, y2), and its
/// height. Only where the fabrication layer has a drawing of the body: nothing is made up from the pads.
pub fn drawn(fp: &Footprint, given: Option<f64>) -> Option<([f64; 4], f64)> {
    if bodiless(fp, short(fp)) || !fp.graphics.iter().any(|g| g.layer == "fab" && !matches!(g.shape, Graphic::Text { .. })) {
        return None;
    }
    let b = outline(fp)?.b;
    Some(([b[0], -b[3], b[2], -b[1]], high(fp, given, [b[2] - b[0], b[3] - b[1]]).0))
}

/// A body for the footprint, or `None` for what is only a hole, a pad or print. `given` is the height
/// someone entered, `thickness` that of the board, which the pins go through.
pub fn body(fp: &Footprint, given: Option<f64>, thickness: f64) -> Option<Body> {
    let name = short(fp);
    if bodiless(fp, name) {
        return None;
    }
    let o = outline(fp)?;
    let b = o.b;
    let (l, w) = (b[2] - b[0], b[3] - b[1]);
    let through = fp.pads.iter().any(|p| p.kind == PadKind::Through);
    let (height, basis) = high(fp, given, [l, w]);
    let top = height;
    let mut m = Maker { fp, solids: Vec::new(), tail: thickness + TAIL };
    let starts = |s: &[&str]| s.iter().any(|x| name.starts_with(x));
    let mut room = None;
    let long_x = l >= w;

    if name.contains("Metric") && fp.pads.len() == 2 && !through {
        // A block with metal ends.
        let end = (if long_x { l } else { w }) * 0.2;
        let ends: [Box4; 3] = match fp.pads[0].x.abs() >= fp.pads[0].y.abs() {
            true => [[b[0], b[1], b[0] + end, b[3]], [b[2] - end, b[1], b[2], b[3]], [b[0] + end, b[1], b[2] - end, b[3]]],
            false => [[b[0], b[1], b[2], b[1] + end], [b[0], b[3] - end, b[2], b[3]], [b[0], b[1] + end, b[2], b[3] - end]],
        };
        m.block(ends[0], [0.0, top], Material::Metal);
        m.block(ends[1], [0.0, top], Material::Metal);
        let t = 0.015f64.min(top * 0.1);
        let shrunk = [ends[2][0], ends[2][1] + t, ends[2][2], ends[2][3] - t];
        if starts(&["R_"]) {
            m.block(shrunk, [t, top * 0.8], Material::Silk);
            m.block(shrunk, [top * 0.8, top - t], Material::Resistor);
        } else if starts(&["LED_"]) {
            m.block(shrunk, [t, top * 0.4], Material::PlasticLight);
            m.block(shrunk, [top * 0.4, top - t], Material::Lens);
        } else {
            m.block(shrunk, [t, top - t], if starts(&["C_"]) { Material::Ceramic } else { Material::Epoxy });
        }
    } else if name.contains("MELF") {
        let (r, mid) = (top / 2.0, (b[1] + b[3]) / 2.0);
        let end = l * 0.18;
        m.bar(true, [b[0], b[0] + end], mid, r, r, Material::Metal);
        m.bar(true, [b[2] - end, b[2]], mid, r, r, Material::Metal);
        m.bar(true, [b[0] + end, b[2] - end], mid, r, r * 0.94, if starts(&["D_"]) { Material::Lens } else { Material::Ceramic });
    } else if starts(&["CP_Radial", "CP_Elec"]) {
        let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let r = l.min(w) / 2.0;
        let foot = if through { 0.0 } else { (top * 0.1).min(1.0) };
        if !through {
            m.upright(&o.shape, [0.0, foot], Material::PlasticDark);
        }
        let rim = (top * 0.05).min(0.5);
        m.can(c, r, [foot, top - rim], Material::Sleeve);
        m.can(c, r * 0.86, [top - rim, top], Material::Metal);
        m.pins(0.0, None);
        m.leads(b, 0.2);
    } else if name.starts_with("C_Disc") {
        // A disc on edge.
        let r = (l / 2.0).min(top / 2.0);
        m.bar(false, [b[1], b[3]], (b[0] + b[2]) / 2.0, top - r, r, Material::Ceramic);
        m.pins((top - 2.0 * r).max(0.1) + r * 0.3, None);
    } else if starts(&["LED_D"]) && matches!(o.shape, Loop::Circle { .. }) {
        let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let (r, lens) = (l / 2.0, size(name, 'D').map_or(l * 0.43, |d| d / 2.0));
        m.can(c, r, [0.0, (top * 0.12).min(1.0)], Material::Lens);
        // The round tip in a few steps.
        let tip = lens.min(top * 0.5);
        m.can(c, lens, [(top * 0.12).min(1.0), top - tip], Material::Lens);
        let mut from = top - tip;
        for a in [22.5f64, 45.0, 67.5, 90.0] {
            let to = top - tip + tip * a.to_radians().sin();
            m.can(c, lens * (a - 11.25).to_radians().cos(), [from, to], Material::Lens);
            from = to;
        }
        m.pins(0.0, None);
    } else if starts(&["R_Axial", "D_DO-"]) {
        let pads: Vec<[f64; 2]> = m.pads(PadKind::Through).map(|p| [p.x, -p.y]).collect();
        let wire = fp.pads.iter().filter_map(|p| p.drill).fold(0.8, f64::min) * 0.36;
        let m1 = if starts(&["D_"]) { Material::Epoxy } else { Material::Ceramic };
        if name.ends_with("Vertical") {
            let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
            let far = pads.iter().copied().max_by(|p, q| p[0].total_cmp(&q[0])).unwrap_or(c);
            m.can(c, l.min(w) / 2.0, [0.2, top - 2.0 * wire], m1);
            m.bar(true, [c[0], far[0]], c[1], top - wire, wire, Material::Metal);
            m.can(far, wire, [0.0, top - wire], Material::Metal);
        } else {
            let (r, y) = (w / 2.0, (b[1] + b[3]) / 2.0);
            let z = top - r;
            m.bar(true, [b[0], b[2]], y, z, r, m1);
            let (first, last) = pads.iter().fold((b[0], b[2]), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
            m.bar(true, [first - wire, b[0]], y, z, wire, Material::Metal);
            m.bar(true, [b[2], last + wire], y, z, wire, Material::Metal);
            for p in pads {
                m.can(p, wire, [0.0, z], Material::Metal);
            }
        }
        m.pins(0.0, None);
    } else if starts(&["PinHeader"]) {
        let pitch = size(name, 'P').unwrap_or(2.54);
        let pin = (pitch * 0.25).min(top);
        let lying = name.ends_with("Horizontal");
        m.block(b, [0.0, if lying { top } else { pitch.min(top) }], Material::PlasticDark);
        if lying {
            let pads: Vec<[f64; 2]> = m.pads(PadKind::Through).map(|p| [p.x, -p.y]).collect();
            let z = (top / 2.0 - pin / 2.0).max(0.0);
            for p in pads {
                m.block([p[0] - pin / 2.0, p[1] - pin / 2.0, b[0], p[1] + pin / 2.0], [z, z + pin], Material::Metal);
                m.block([b[2], p[1] - pin / 2.0, b[2] + 2.4 * pitch, p[1] + pin / 2.0], [z, z + pin], Material::Metal);
            }
            m.pins(z, Some(pin));
        } else if through {
            m.pins(top, Some(pin));
        } else {
            // Feet go out to the pads; the pins stand in one row or two.
            let rows = if name.starts_with("PinHeader_1x") { 0.0 } else { pitch / 2.0 };
            let pads: Vec<[f64; 2]> = m.pads(PadKind::Smd).map(|p| [p.x, -p.y]).collect();
            for p in pads {
                let x = rows * p[0].signum();
                m.block([x - pin / 2.0, p[1] - pin / 2.0, x + pin / 2.0, p[1] + pin / 2.0], [0.0, top], Material::Metal);
            }
            m.leads(b, pin);
        }
    } else if starts(&["PinSocket"]) {
        m.block(b, [0.0, top], Material::PlasticDark);
        m.pins(0.0, Some(0.5));
    } else if through && starts(&["Arduino_", "Adafruit_", "Pololu_", "WEMOS_", "ESP-01", "nRF24L01", "Raspberry", "NUCLEO"]) || (through && name.contains("Breakout")) {
        // A board on pin headers.
        let low = 2.54f64.min(top * 0.6);
        let thick = 1.6f64.min(top - low);
        room = Some(low);
        // The strips of the headers: pins that stand side by side.
        let pins: Vec<[f64; 2]> = m.pads(PadKind::Through).map(|p| [p.x, -p.y]).collect();
        for p in &pins {
            m.block([p[0] - 1.25, p[1] - 1.25, p[0] + 1.25, p[1] + 1.25], [0.0, low], Material::PlasticDark);
        }
        m.upright(&o.shape, [low, low + thick], Material::Module);
        let (dx, dy) = (l * 0.22, w * 0.22);
        m.block([b[0] + dx, b[1] + dy, b[2] - dx, b[3] - dy], [low + thick, top], Material::Epoxy);
        m.pins(low, Some(0.64));
    } else if starts(&["ESP-12", "ESP32-"]) {
        let pcb = 0.8f64.min(top * 0.3);
        m.upright(&o.shape, [0.0, pcb], Material::Module);
        // The can leaves the antenna at the top free.
        let e = 0.8;
        m.block([b[0] + e, b[1] + 1.6, b[2] - e, b[3] - w * 0.27], [pcb, top], Material::Metal);
    } else if starts(&["TO-220", "TO-126", "TO-247"]) && !name.contains("Horizontal") {
        // Standing: a moulded body, and the tab behind it, at the top of the footprint.
        let low = top * 0.2;
        let tab = b[3] - w * 0.29;
        let body_top = if starts(&["TO-220"]) && !starts(&["TO-220F"]) { top - (top - low) * 0.42 } else { top };
        m.block([b[0], b[1], b[2], tab], [low, body_top], Material::Epoxy);
        m.block([b[0], tab, b[2], b[3]], [low, top], if starts(&["TO-220F"]) { Material::Epoxy } else { Material::Metal });
        m.pins(low, None);
    } else if starts(&["TO-92"]) {
        let low = top * 0.3;
        m.upright(&o.shape, [low, top], Material::Epoxy);
        m.pins(low, None);
    } else if name.starts_with("DIP") {
        let low = 0.4f64.min(top * 0.2);
        // Wide leads outside the body, at half its height.
        let half = low + (top - low) * 0.5;
        m.upright(&o.shape, [low, top], Material::Epoxy);
        let pads: Vec<[f64; 2]> = m.pads(PadKind::Through).map(|p| [p.x, -p.y]).collect();
        for p in pads {
            let (x0, x1) = if p[0] < (b[0] + b[2]) / 2.0 { (p[0] - 0.13, b[0].max(p[0] + 0.13)) } else { (b[2].min(p[0] - 0.13), p[0] + 0.13) };
            m.block([p[0] - 0.13, p[1] - 0.7, p[0] + 0.13, p[1] + 0.7], [0.0, half], Material::Metal);
            m.block([x0, p[1] - 0.7, x1, p[1] + 0.7], [half - 0.26, half], Material::Metal);
        }
        m.pins(0.0, Some(0.46));
    } else if name.starts_with("SW_") {
        // A frame with a button in it.
        let base = if through { 3.5 } else { top * 0.7 }.min(top * 0.85);
        m.upright(&o.shape, [0.0, base], Material::PlasticDark);
        m.can([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], (l.min(w) * 0.29).min(1.75), [base, top], Material::PlasticLight);
        m.pins(0.0, None);
        m.leads(b, base * 0.3);
    } else if through {
        // Anything else with pins: a block of the size of its outline.
        let material = match () {
            _ if starts(&["TerminalBlock"]) => Material::PlasticGreen,
            _ if starts(&["JST", "Molex", "Relay"]) => Material::PlasticLight,
            _ if starts(&["USB", "Crystal", "RJ45", "TO-"]) => Material::Metal,
            _ => Material::PlasticDark,
        };
        m.upright(&o.shape, [0.0, top], if name.starts_with("TO-") { Material::Epoxy } else { material });
        m.pins(0.0, None);
        m.leads(b, (top * 0.1).min(0.3));
    } else {
        // Surface-mounted, with or without leads.
        let flat = starts(&["QFN", "DFN", "VQFN", "WQFN", "UQFN", "UFQFPN", "LGA", "Crystal", "WLCSP"]);
        let ball = starts(&["BGA", "LFBGA", "TFBGA", "UFBGA", "WLCSP"]);
        let gap = if flat { 0.0 } else { (top * 0.08).min(0.3) };
        m.upright(&o.shape, [gap, top], if starts(&["Crystal"]) { Material::Metal } else if starts(&["LED"]) { Material::PlasticLight } else if starts(&["CP_EIA"]) { Material::Ceramic } else { Material::Epoxy });
        if ball {
            let balls: Vec<([f64; 2], f64)> = m.pads(PadKind::Smd).map(|p| ([p.x, -p.y], p.w.min(p.h) / 2.0)).collect();
            balls.into_iter().for_each(|(at, r)| m.can(at, r, [0.0, gap], Material::Metal));
        } else if !flat {
            m.leads(b, gap + (top - gap) * 0.45);
        }
    }

    let mut below = 0.0f64;
    let mut highest = 0.0f64;
    for s in &m.solids {
        let [lo, hi] = s.extent();
        below = below.max(-lo[2]);
        highest = highest.max(hi[2]);
    }
    debug_assert!((highest - height).abs() < 0.02, "{name}: {highest} high, not {height}");
    Some(Body { solids: m.solids, height, below, basis, room })
}

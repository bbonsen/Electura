//! Through-hole discretes: axial resistors and diodes, radial and disc capacitors, LEDs,
//! TO packages, crystals and tactile switches. The origin is pin 1.

use crate::draw::{num, B};
use crate::name::{mm, same};

/// Axial resistor bodies by DIN size: code, body length, body diameter, pad diameter, drill.
const AXIAL: &[(&str, f64, f64, f64, f64)] = &[
    ("DIN0204", 3.6, 1.6, 1.4, 0.7),
    ("DIN0207", 6.3, 2.5, 1.6, 0.8),
    ("DIN0309", 9.0, 3.2, 1.6, 0.8),
    ("DIN0411", 9.9, 3.6, 2.4, 1.2),
    ("DIN0414", 11.9, 4.5, 2.4, 1.2),
    ("DIN0516", 15.5, 5.0, 2.4, 1.2),
    ("DIN0614", 14.3, 5.7, 2.8, 1.4),
    ("DIN0617", 17.0, 6.0, 2.4, 1.2),
    ("DIN0918", 18.0, 9.0, 2.4, 1.2),
    ("DIN0922", 20.0, 9.0, 2.4, 1.2),
];

/// An axial part lying flat: pads at 0 and `pitch`, body centred between them.
fn axial_horizontal(b: &mut B, pitch: f64, len: f64, dia: f64) {
    let (x0, x1, r) = ((pitch - len) / 2.0, (pitch + len) / 2.0, dia / 2.0);
    b.body(x0, -r, x1, r);
    b.line("fab", &[(0.0, 0.0), (x0, 0.0)], false);
    b.line("fab", &[(x1, 0.0), (pitch, 0.0)], false);
}

/// `R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal` and `..._P2.54mm_Vertical`.
pub(crate) fn axial_resistor(name: &str) -> Option<B> {
    let t: Vec<&str> = name.split('_').collect();
    let ["R", "Axial", din, l, d, p, mount] = t.as_slice() else { return None };
    let &(_, len, dia, pad, drill) = AXIAL.iter().find(|a| a.0 == *din)?;
    let pitch = mm(p, "P")?;
    if !same(mm(l, "L")?, len) || !same(mm(d, "D")?, dia) || pitch > 45.0 {
        return None;
    }
    let size = format!("{} x {} mm", num(len), num(dia));
    let mut b;
    match *mount {
        "Horizontal" if pitch >= len + 0.9 => {
            b = B::new(format!("Resistor, axial, {size} ({}), lying, lead spacing {} mm", &din[3..], num(pitch)));
            b.tht(1, 0.0, 0.0, pad, pad, drill, false);
            b.tht(2, pitch, 0.0, pad, pad, drill, false);
            axial_horizontal(&mut b, pitch, len, dia);
        }
        "Vertical" if pitch >= dia / 2.0 + pad / 2.0 + 0.2 && pitch <= 10.2 => {
            b = B::new(format!("Resistor, axial, {size} ({}), standing, lead spacing {} mm", &din[3..], num(pitch)));
            b.tht(1, 0.0, 0.0, pad, pad, drill, false);
            b.tht(2, pitch, 0.0, pad, pad, drill, false);
            b.body_round(0.0, 0.0, dia / 2.0);
            b.line("fab", &[(dia / 2.0, 0.0), (pitch, 0.0)], false);
        }
        _ => return None,
    }
    b.courtyard(0.25);
    Some(b)
}

/// Axial diode bodies: JEDEC name, second name used by KiCad, body length, diameter, pad, drill.
const DIODES: &[(&str, &str, f64, f64, f64, f64)] = &[
    ("DO-35", "SOD27", 4.0, 2.0, 1.6, 0.8),
    ("DO-41", "SOD81", 5.2, 2.7, 2.2, 1.1),
    ("DO-15", "", 7.6, 3.6, 2.4, 1.2),
    ("DO-201AD", "", 9.5, 5.2, 3.2, 1.6),
];

/// `D_DO-35_SOD27_P7.62mm_Horizontal`, `D_DO-41_SOD81_P10.16mm_Horizontal`,
/// `D_DO-201AD_P15.24mm_Horizontal`. Pin 1 is the cathode.
pub(crate) fn axial_diode(name: &str) -> Option<B> {
    let t: Vec<&str> = name.split('_').collect();
    let (pkg, alias, p) = match t.as_slice() {
        ["D", pkg, alias, p, "Horizontal"] => (*pkg, *alias, *p),
        ["D", pkg, p, "Horizontal"] => (*pkg, "", *p),
        _ => return None,
    };
    let &(_, _, len, dia, pad, drill) = DIODES.iter().find(|d| d.0 == pkg && d.1 == alias)?;
    let pitch = mm(p, "P")?;
    if pitch < len + 2.0 || pitch > 30.5 {
        return None;
    }
    let mut b = B::new(format!("Diode, {pkg}, axial, {} x {} mm, lying, lead spacing {} mm", num(len), num(dia), num(pitch)));
    b.tht(1, 0.0, 0.0, pad, pad, drill, true);
    b.tht(2, pitch, 0.0, pad, pad, drill, false);
    axial_horizontal(&mut b, pitch, len, dia);
    let bar = (pitch - len) / 2.0 + len * 0.15;
    b.line("fab", &[(bar, -dia / 2.0), (bar, dia / 2.0)], false);
    Some(b.done(0.25))
}

/// `CP_Radial_D5.0mm_P2.00mm`: radial electrolytic capacitor, pin 1 positive.
pub(crate) fn radial_capacitor(name: &str) -> Option<B> {
    let t: Vec<&str> = name.split('_').collect();
    let ["CP", "Radial", d, p] = t.as_slice() else { return None };
    let (dia, pitch) = (mm(d, "D")?, mm(p, "P")?);
    if !(4.0..=18.0).contains(&dia) || ![1.5, 2.0, 2.5, 3.5, 3.8, 5.0, 7.5].iter().any(|v| same(*v, pitch)) {
        return None;
    }
    // Lead diameter grows with the can: 0.45 mm up to 4 mm, 0.5-0.6 mm up to 10 mm, 0.8 mm above.
    let (pad, drill) = if dia <= 4.0 {
        (1.2, 0.6)
    } else if dia <= 8.0 || (dia <= 10.0 && pitch <= 2.5) {
        (1.6, 0.8)
    } else if dia <= 10.0 {
        (2.0, 1.0)
    } else {
        (2.4, 1.2)
    };
    if pitch < pad + 0.25 || pitch > dia - 0.5 {
        return None;
    }
    let mut b = B::new(format!("Electrolytic capacitor, radial, diameter {} mm, lead spacing {} mm", num(dia), num(pitch)));
    b.tht(1, 0.0, 0.0, pad, pad, drill, true);
    b.tht(2, pitch, 0.0, pad, pad, drill, false);
    b.body_round(pitch / 2.0, 0.0, dia / 2.0);
    // Plus sign next to pin 1 on the fabrication layer.
    let (x, y, s) = (pitch / 2.0 - dia * 0.3, -dia * 0.25, dia * 0.06);
    b.line("fab", &[(x - s, y), (x + s, y)], false);
    b.line("fab", &[(x, y - s), (x, y + s)], false);
    Some(b.done(0.25))
}

/// `C_Disc_D5.0mm_W2.5mm_P5.00mm`: ceramic disc capacitor.
pub(crate) fn disc_capacitor(name: &str) -> Option<B> {
    let t: Vec<&str> = name.split('_').collect();
    let ["C", "Disc", d, w, p] = t.as_slice() else { return None };
    let (dia, wid, pitch) = (mm(d, "D")?, mm(w, "W")?, mm(p, "P")?);
    if !(3.0..=16.0).contains(&dia) || !(1.5..=5.0).contains(&wid) || ![2.5, 5.0, 7.5, 10.0].iter().any(|v| same(*v, pitch)) {
        return None;
    }
    if pitch > dia + 2.6 {
        return None;
    }
    // Thick (high-voltage) discs have 0.8 mm leads, the others 0.5-0.6 mm.
    let (pad, drill) = if wid >= 5.0 || (same(dia, 7.5) && same(wid, 2.5)) { (2.0, 1.0) } else { (1.6, 0.8) };
    let mut b = B::new(format!("Capacitor, ceramic disc, {} x {} mm, lead spacing {} mm", num(dia), num(wid), num(pitch)));
    b.tht(1, 0.0, 0.0, pad, pad, drill, false);
    b.tht(2, pitch, 0.0, pad, pad, drill, false);
    b.body(pitch / 2.0 - dia / 2.0, -wid / 2.0, pitch / 2.0 + dia / 2.0, wid / 2.0);
    b.courtyard(0.25);
    Some(b)
}

/// `LED_D3.0mm`, `LED_D5.0mm`, `LED_D8.0mm`, `LED_D10.0mm`: round LED, pin 1 is the cathode.
pub(crate) fn led(name: &str) -> Option<B> {
    let dia = mm(name.strip_prefix("LED_")?, "D")?;
    if ![3.0, 5.0, 8.0, 10.0].iter().any(|v| same(*v, dia)) || !name.ends_with(".0mm") {
        return None;
    }
    let mut b = B::new(format!("LED, round, {} mm, lead spacing 2.54 mm, pin 1 cathode", num(dia)));
    b.tht(1, 0.0, 0.0, 1.8, 1.8, 0.9, true);
    b.tht(2, 2.54, 0.0, 1.8, 1.8, 0.9, false);
    // The collar is wider than the lens.
    let r = dia / 2.0 + if dia <= 5.0 { 0.4 } else { 0.5 };
    b.body_round(1.27, 0.0, r);
    Some(b.done(0.25))
}

/// Outline of a round body with a flat face at `y = flat`, as a polygon.
fn d_shape(cx: f64, cy: f64, r: f64, flat: f64) -> Vec<(f64, f64)> {
    let a0 = ((flat - cy) / r).asin();
    // From the right end of the flat, over the top (negative y), to the left end.
    let steps = 16;
    (0..=steps)
        .map(|i| {
            let a = a0 - (std::f64::consts::PI + 2.0 * a0) * i as f64 / steps as f64;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// One row of pins: name, description, pin count, pitch, pad width and height, drill, body box.
type Row = (&'static str, &'static str, usize, f64, f64, f64, f64, (f64, f64, f64, f64));

// The 6.28 mm in the TO-126 outline is a dimension, not 2π.
#[allow(clippy::approx_constant)]
const ROWS: &[Row] = &[
    ("TO-92_Inline", "TO-92, 3 pins in line, pitch 1.27 mm", 3, 1.27, 1.05, 1.5, 0.75, (-1.21, -2.48, 3.75, 1.75)),
    ("TO-92L_Inline", "TO-92L (long body), 3 pins in line, pitch 1.27 mm", 3, 1.27, 1.05, 1.5, 0.75, (-1.29, -2.48, 3.67, 1.6)),
    ("TO-92_Inline_Wide", "TO-92, 3 pins in line, leads spread to 2.54 mm pitch", 3, 2.54, 1.5, 1.5, 0.8, (0.06, -2.48, 5.02, 1.75)),
    ("TO-220-2_Vertical", "TO-220, 2 pins, standing, pitch 5.08 mm", 2, 5.08, 2.0, 2.0, 1.1, (-2.46, -3.15, 7.54, 1.25)),
    ("TO-220-3_Vertical", "TO-220, 3 pins, standing, pitch 2.54 mm", 3, 2.54, 1.905, 2.0, 1.1, (-2.46, -3.15, 7.54, 1.25)),
    ("TO-220-5_Vertical", "TO-220-5, 5 pins in line, standing, pitch 1.7 mm", 5, 1.7, 1.275, 1.8, 1.1, (-1.6, -3.15, 8.4, 1.25)),
    ("TO-220F-3_Vertical", "TO-220F (insulated), 3 pins, standing, pitch 2.54 mm", 3, 2.54, 1.905, 2.0, 1.2, (-2.59, -3.047, 7.67, 1.653)),
    ("TO-126-3_Vertical", "TO-126 (SOT-32), 3 pins, standing, pitch 2.28 mm", 3, 2.28, 1.71, 1.8, 1.0, (-1.72, -2.0, 6.28, 1.25)),
    ("TO-247-3_Vertical", "TO-247, 3 pins, standing, pitch 5.45 mm", 3, 5.45, 2.5, 4.5, 1.5, (-2.5, -2.33, 13.4, 2.7)),
    ("TO-220-3_Horizontal_TabDown", "TO-220, 3 pins, lying on its tab, mounting hole 3.5 mm", 3, 2.54, 1.905, 2.0, 1.1, (-2.46, -19.46, 7.54, -3.81)),
    ("TO-220-2_Horizontal_TabDown", "TO-220, 2 pins, lying on its tab, mounting hole 3.5 mm", 2, 5.08, 2.0, 2.0, 1.1, (-2.46, -19.46, 7.54, -3.81)),
    ("TO-220-4_Vertical", "TO-220-4, 4 pins in line, standing, pitch 2.54 mm", 4, 2.54, 1.905, 2.0, 1.1, (-1.19, -3.15, 8.81, 1.25)),
    ("TO-220F-2_Vertical", "TO-220F (insulated), 2 pins, standing, pitch 5.08 mm", 2, 5.08, 2.0, 2.0, 1.2, (-2.59, -3.047, 7.67, 1.653)),
    ("TO-247-2_Vertical", "TO-247, 2 pins, standing, pitch 10.9 mm", 2, 10.9, 2.5, 4.5, 1.5, (-2.5, -2.33, 13.4, 2.7)),
    ("TO-3P-3_Vertical", "TO-3P, 3 pins, standing, pitch 5.45 mm", 3, 5.45, 2.5, 4.5, 1.5, (-2.35, -2.8, 13.25, 2.0)),
    ("TO-251-3_Vertical", "TO-251 (IPAK), 3 pins, standing, pitch 2.29 mm", 3, 2.29, 1.7175, 1.8, 1.1, (-1.05, -1.27, 5.63, 1.03)),
    ("TO-262-3_Vertical", "TO-262 (I2PAK), 3 pins, standing, pitch 2.54 mm", 3, 2.54, 1.905, 2.0, 1.1, (-2.46, -3.15, 7.54, 1.25)),
];

/// `C_Rect_L7.2mm_W2.5mm_P5.00mm`: film capacitor in a box, also with the names of the series
/// that come in it (`_FKS2_FKP2_MKS2_MKP2`).
pub(crate) fn film_capacitor(name: &str) -> Option<B> {
    let t: Vec<&str> = name.split('_').collect();
    let ["C", "Rect", l, w, p, series @ ..] = t.as_slice() else { return None };
    let (len, wid, pitch) = (mm(l, "L")?, mm(w, "W")?, mm(p, "P")?);
    // The leads are as far apart as the box allows; they get thicker with it.
    let (longest, pad, drill, types): (f64, f64, f64, &[&str]) = if same(pitch, 2.5) {
        (4.6, 1.6, 0.8, &["MKS02", "FKP02"])
    } else if same(pitch, 5.0) {
        (7.2, 1.6, 0.8, &["FKS2", "FKP2", "MKS2", "MKP2"])
    } else if same(pitch, 10.0) {
        (13.0, 2.0, 1.0, &["FKS3", "FKP3", "MKS4"])
    } else if same(pitch, 15.0) {
        (18.0, 2.4, 1.2, &["FKS3", "FKP3"])
    } else if same(pitch, 22.5) {
        (26.5, 2.4, 1.2, &["MKS4"])
    } else {
        return None;
    };
    // The small MKS02 has thin leads.
    let (pad, drill) = if series == ["MKS02", "FKP02"] { (1.4, 0.7) } else { (pad, drill) };
    if len > longest + 1e-6 || len < pitch + 1.5 || !(2.0..=12.0).contains(&wid) || !(series == types || (series.is_empty() && len <= 7.0 && wid <= 6.0)) {
        return None;
    }
    let mut b = B::new(format!("Capacitor, film, box {} x {} mm, lead spacing {} mm", num(len), num(wid), num(pitch)));
    b.tht(1, 0.0, 0.0, pad, pad, drill, false);
    b.tht(2, pitch, 0.0, pad, pad, drill, false);
    b.body((pitch - len) / 2.0, -wid / 2.0, (pitch + len) / 2.0, wid / 2.0);
    b.courtyard(0.25);
    Some(b)
}

/// `R_Array_SIP9`: resistor network with one row of pins, pin 1 common.
pub(crate) fn resistor_sip(name: &str) -> Option<B> {
    let n: usize = name.strip_prefix("R_Array_SIP")?.parse().ok()?;
    if !(4..=14).contains(&n) || name != format!("R_Array_SIP{n}") {
        return None;
    }
    let mut b = B::new(format!("Resistor network, SIP-{n}, pitch 2.54 mm"));
    b.tht_row(1, n, 0.0, 0.0, 2.54, 0.0, 1.6, 1.6, 0.8);
    b.body(-1.29, -1.25, (n as f64 - 1.0) * 2.54 + 1.29, 1.25);
    Some(b.done(0.25))
}

/// TO packages with one row of pins, and the TO-92 with its centre pin set back.
pub(crate) fn to_package(name: &str) -> Option<B> {
    if name == "TO-92" {
        let mut b = B::new("TO-92, 3 pins, centre pin set back 1.27 mm");
        b.tht(1, 0.0, 0.0, 1.3, 1.3, 0.75, true);
        b.tht(2, 1.27, -1.27, 1.3, 1.3, 0.75, false);
        b.tht(3, 2.54, 0.0, 1.3, 1.3, 0.75, false);
        b.line("fab", &d_shape(1.27, 0.0, 2.48, 1.75), true);
        b.silk_seg((-0.54, 1.86), (3.08, 1.86));
        return Some(b.done(0.25));
    }
    let &(_, text, n, pitch, w, h, drill, body) = ROWS.iter().find(|r| r.0 == name)?;
    let mut b = B::new(text);
    b.tht_row(1, n, 0.0, 0.0, pitch, 0.0, w, h, drill);
    if name.starts_with("TO-92") {
        // Round body with a flat front.
        let cx = (body.0 + body.2) / 2.0;
        b.line("fab", &d_shape(cx, 0.0, 2.48, body.3), true);
        b.silk_seg((body.0 + 0.6, body.3 + 0.11), (body.2 - 0.6, body.3 + 0.11));
    } else {
        b.body(body.0, body.1, body.2, body.3);
    }
    if name.contains("Horizontal") {
        b.npth((body.0 + body.2) / 2.0, -16.66, 3.5);
    } else if name.starts_with("TO-2") || name.starts_with("TO-126") {
        // The metal tab is at the back (negative y).
        let t = body.1 + (body.3 - body.1) * 0.29;
        b.line("fab", &[(body.0, t), (body.2, t)], false);
    }
    Some(b.done(0.25))
}

/// Parts with two or four fixed through-hole pads: name, description, body box, pad size,
/// drill, pads (number, x, y).
type Pins = (&'static str, &'static str, (f64, f64, f64, f64), f64, f64, &'static [(&'static str, f64, f64)]);

const PINS: &[Pins] = &[
    ("Crystal_HC49-U_Vertical", "Crystal, HC-49/U, standing, lead spacing 4.88 mm", (-3.01, -2.325, 7.89, 2.325), 1.5, 0.8, &[("1", 0.0, 0.0), ("2", 4.88, 0.0)]),
    ("Crystal_HC49-4H_Vertical", "Crystal, HC-49/4H (low profile), standing, lead spacing 4.88 mm", (-3.085, -2.325, 7.965, 2.325), 1.5, 0.8, &[("1", 0.0, 0.0), ("2", 4.88, 0.0)]),
    (
        "SW_PUSH_6mm",
        "Tactile switch, 6 x 6 mm, through-hole, 4 pins (2 per contact)",
        (0.25, -0.75, 6.25, 5.25),
        2.0,
        1.1,
        &[("1", 0.0, 0.0), ("1", 6.5, 0.0), ("2", 0.0, 4.5), ("2", 6.5, 4.5)],
    ),
];

pub(crate) fn pins(name: &str) -> Option<B> {
    // The tactile switch comes with several actuator heights, e.g. `SW_PUSH_6mm_H5mm`.
    let (key, height) = match name.strip_prefix("SW_PUSH_6mm_") {
        Some(h) => ("SW_PUSH_6mm", Some(mm(h, "H")?)),
        None => (name, None),
    };
    let &(_, text, body, pad, drill, pads) = PINS.iter().find(|p| p.0 == key)?;
    let mut b = B::new(match height {
        Some(h) => format!("{text}, height {} mm", num(h)),
        None => text.to_string(),
    });
    for &(number, x, y) in pads {
        b.tht(number, x, y, pad, pad, drill, false);
    }
    b.body(body.0, body.1, body.2, body.3);
    if key.starts_with("SW_") {
        b.circle("fab", (body.0 + body.2) / 2.0, (body.1 + body.3) / 2.0, 1.75);
    }
    b.courtyard(0.25);
    Some(b)
}

//! Modules and boards that plug into or solder onto a PCB, relays, mounting holes and test
//! points.

use crate::draw::{num, B};
use crate::name::{mm, mm2, same};

/// Two columns of through-hole pins numbered down the left and up the right, pin 1 at the
/// origin (Arduino Nano, Pololu breakouts, D1 mini).
#[allow(clippy::too_many_arguments)]
fn dual_inline_module(text: &str, per_side: usize, row_spacing: f64, pad: (f64, f64), drill: f64, body: (f64, f64, f64, f64)) -> B {
    let mut b = B::new(text);
    let last = (per_side as f64 - 1.0) * 2.54;
    b.tht_row(1, per_side, 0.0, 0.0, 0.0, 2.54, pad.0, pad.1, drill);
    b.tht_row(per_side + 1, per_side, row_spacing, last, 0.0, -2.54, pad.0, pad.1, drill);
    b.body(body.0, body.1, body.2, body.3);
    b.done(0.25)
}

/// Castellated SMD module with pads down the left side, along the bottom and up the right
/// side, plus an optional ground pad.
struct Castellated {
    text: &'static str,
    body: (f64, f64, f64, f64),
    /// Pad size as on the left and right sides (length x width).
    pad: (f64, f64),
    pitch: f64,
    /// Left side: count, x, y of the first (top) pad.
    left: (usize, f64, f64),
    /// Bottom side: count, x of the first (left) pad, y, pad size.
    bottom: Option<(usize, f64, f64, (f64, f64))>,
    /// Right side: count, x, y of the first (bottom) pad.
    right: (usize, f64, f64),
    /// Ground pad: centre and size.
    ground: Option<(f64, f64, f64)>,
}

fn castellated(m: &Castellated) -> B {
    let mut b = B::new(m.text);
    let mut n = 0;
    for i in 0..m.left.0 {
        n += 1;
        b.smd_rect(n, m.left.1, m.left.2 + i as f64 * m.pitch, m.pad.0, m.pad.1);
    }
    if let Some((count, x, y, size)) = m.bottom {
        for i in 0..count {
            n += 1;
            b.smd_rect(n, x + i as f64 * m.pitch, y, size.0, size.1);
        }
    }
    for i in 0..m.right.0 {
        n += 1;
        b.smd_rect(n, m.right.1, m.right.2 - i as f64 * m.pitch, m.pad.0, m.pad.1);
    }
    if let Some((x, y, size)) = m.ground {
        b.smd_rect(n + 1, x, y, size, size);
        b.paste_windows();
    }
    b.body(m.body.0, m.body.1, m.body.2, m.body.3);
    b.done(0.25)
}

pub(crate) fn module(name: &str) -> Option<B> {
    Some(match name {
        "Arduino_Nano" => dual_inline_module("Arduino Nano, 2 x 15 pins, row spacing 15.24 mm, board 18 x 43 mm", 15, 15.24, (1.6, 1.6), 1.0, (-1.27, -3.81, 16.51, 41.91)),
        "Pololu_Breakout-16_15.2x20.3mm" => {
            dual_inline_module("Pololu breakout (A4988, DRV8825), 2 x 8 pins, row spacing 12.7 mm, board 15.2 x 20.3 mm", 8, 12.7, (1.6, 1.6), 0.8, (-1.27, -1.27, 13.97, 19.05))
        }
        "WEMOS_D1_mini_light" => {
            let mut b = dual_inline_module("WEMOS D1 mini, 2 x 8 pins, row spacing 22.86 mm, board 25.6 x 34.2 mm", 8, 22.86, (2.0, 1.6), 0.9, (-1.37, -8.21, 24.23, 25.99));
            // Pin 1 is a 2 mm square.
            b.pads[0].h = 2.0;
            b
        }
        "Arduino_UNO_R3" => {
            // Shield headers of the UNO R3: power and analog along y = 0, digital along
            // y = 48.26 mm, numbered counter-clockwise from the power header.
            let mut b = B::new("Arduino UNO R3 shield headers, 32 pins, board 68.6 x 53.3 mm");
            b.tht_row(1, 8, 0.0, 0.0, 2.54, 0.0, 1.6, 1.6, 1.0);
            b.tht_row(9, 6, 22.86, 0.0, 2.54, 0.0, 1.6, 1.6, 1.0);
            b.tht_row(15, 8, 35.56, 48.26, -2.54, 0.0, 1.6, 1.6, 1.0);
            b.tht_row(23, 10, 13.72, 48.26, -2.54, 0.0, 1.6, 1.6, 1.0);
            b.body(-27.94, -2.54, 40.64, 50.8);
            // USB and power connectors overhang the board edge.
            b.rect("fab", -34.29, 29.21, -27.94, 41.91);
            b.done(0.25)
        }
        "ESP-01" => {
            let mut b = B::new("ESP-01 WiFi module, 2 x 4 pin header, board 14.4 x 24.7 mm");
            b.tht_row(1, 4, 0.0, 0.0, 2.54, 0.0, 1.5, 1.5, 0.8);
            for i in 0..4 {
                b.tht(5 + i, i as f64 * 2.54, 2.54, 1.5, 1.5, 0.8, false);
            }
            b.body(-3.5, -20.66, 10.9, 4.04);
            b.done(0.25)
        }
        "nRF24L01_Breakout" => {
            let mut b = B::new("nRF24L01+ breakout, 2 x 4 pin header, board 29 x 15.25 mm");
            for i in 0..8 {
                b.tht(i + 1, (i % 2) as f64 * 2.54, (i / 2) as f64 * 2.54, 1.7, 1.7, 1.0, i == 0);
            }
            b.body(-1.5, -2.0, 27.5, 13.25);
            b.done(0.25)
        }
        "ESP-12E" => castellated(&Castellated {
            text: "ESP-12E/ESP-12F WiFi module, 22 castellated pads, 16 x 24 mm",
            body: (-8.0, -12.0, 8.0, 12.0),
            pad: (2.5, 1.0),
            pitch: 2.0,
            left: (8, -7.6, -3.5),
            bottom: Some((6, -5.0, 12.0, (1.0, 1.8))),
            right: (8, 7.6, 10.5),
            ground: None,
        }),
        "ESP32-WROOM-32" => castellated(&Castellated {
            text: "ESP32-WROOM-32 module, 38 pads and ground pad, 18 x 25.5 mm",
            body: (-9.0, -15.74, 9.0, 9.76),
            pad: (1.5, 0.9),
            pitch: 1.27,
            left: (14, -8.75, -8.25),
            bottom: Some((10, -5.71, 9.51, (0.9, 1.5))),
            right: (14, 8.75, 8.26),
            ground: Some((-0.68, -0.91, 4.2)),
        }),
        "HOPERF_RFM9XW_SMD" => castellated(&Castellated {
            text: "LoRa module RFM95W/RFM96W/RFM98W (SX1276), 16 castellated pads, 16 x 16 mm",
            body: (-8.0, -8.0, 8.0, 8.0),
            pad: (2.95, 1.27),
            pitch: 2.0,
            left: (8, -7.525, -7.0),
            bottom: None,
            right: (8, 7.525, 7.0),
            ground: None,
        }),
        "Ai-Thinker-Ra-01-LoRa" => castellated(&Castellated {
            text: "LoRa module Ra-01 (SX1278), 16 castellated pads, 17 x 16 mm",
            body: (-8.5, -8.0, 8.5, 8.0),
            pad: (2.0, 1.5),
            pitch: 2.0,
            left: (8, -8.0, -7.0),
            bottom: None,
            right: (8, 8.0, 7.0),
            ground: None,
        }),
        "ublox_NEO" => {
            // Twelve pads a side at 1.1 mm; between the seventh and the eighth pad of the left
            // side, and across from there on the right, the step is 3 mm.
            let mut b = B::new("GNSS receiver module, u-blox NEO, 24 castellated pads, 12.2 x 16 mm");
            let y = |i: usize| -7.0 + i as f64 * 1.1 + if i >= 7 { 1.9 } else { 0.0 };
            for i in 0..12 {
                b.smd_rect(i + 1, -6.0, y(i), 1.8, 0.8);
            }
            for i in 0..12 {
                b.smd_rect(i + 13, 6.0, y(11 - i), 1.8, 0.8);
            }
            b.body(-6.1, -8.0, 6.1, 8.0);
            b.done(0.25)
        }
        "Adafruit_Feather" => {
            let mut b = B::new("Adafruit Feather board, 16 and 12 pins, row spacing 20.32 mm, board 22.9 x 50.8 mm");
            b.tht_row(1, 16, 0.0, 0.0, 0.0, 2.54, 2.6, 1.6, 1.0);
            b.tht_row(17, 12, 20.32, 38.1, 0.0, -2.54, 2.6, 1.6, 1.0);
            b.body(-1.27, -6.35, 21.59, 44.45);
            b.done(0.25)
        }
        "RaspberryPi_Pico_Common_THT" => {
            let mut b = B::new("Raspberry Pi Pico, 2 x 20 pins, row spacing 17.78 mm, board 21 x 51 mm");
            b.tht_row(1, 20, 0.0, 0.0, 0.0, 2.54, 1.6, 1.6, 1.0);
            b.tht_row(21, 20, 17.78, 48.26, 0.0, -2.54, 1.6, 1.6, 1.0);
            b.body(-1.61, -1.37, 19.39, 49.63);
            b.done(0.25)
        }
        "ESP32-S3-WROOM-1" => castellated(&Castellated {
            text: "ESP32-S3-WROOM-1 module, 40 pads and ground pad, 18 x 25.5 mm",
            body: (-9.0, -12.75, 9.0, 12.75),
            pad: (1.5, 0.9),
            pitch: 1.27,
            left: (14, -8.75, -5.26),
            bottom: Some((12, -6.985, 12.5, (0.9, 1.5))),
            right: (14, 8.75, 11.25),
            ground: Some((-1.5, 2.46, 3.9)),
        }),
        "ESP32-C3-WROOM-02" => castellated(&Castellated {
            text: "ESP32-C3-WROOM-02 module, 18 pads and ground pad, 18 x 20 mm",
            body: (-9.0, -13.1, 9.0, 6.9),
            pad: (1.5, 0.9),
            pitch: 1.5,
            left: (9, -8.75, -6.0),
            bottom: None,
            right: (9, 8.75, 6.0),
            ground: Some((0.96, 0.2, 2.9)),
        }),
        "Relay_DPDT_Omron_G5V-2" => {
            let mut b = B::new("Relay, DPDT, Omron G5V-2, 8 pins on a 2.54 mm grid, 10.1 x 20.5 mm");
            for (number, x, y) in [("1", 0.0, 0.0), ("4", 0.0, 7.62), ("6", 0.0, 12.7), ("8", 0.0, 17.78), ("9", 7.62, 17.78), ("11", 7.62, 12.7), ("13", 7.62, 7.62), ("16", 7.62, 0.0)] {
                b.tht(number, x, y, 1.4, 1.4, 0.7, number == "1");
            }
            b.body(-1.24, -1.26, 8.86, 19.04);
            b.done(0.25)
        }
        "Relay_SPDT_SANYOU_SRD_Series_Form_C" => {
            // Songle/Sanyou SRD ("sugar cube"): common at the origin, coil 2 mm further and
            // 6 mm to either side, contacts 14.2 mm from the common.
            let mut b = B::new("Relay, SPDT, Sanyou/Songle SRD series (sugar cube), 5 pins, 19.6 x 15.4 mm");
            b.tht(1, 0.0, 0.0, 3.0, 3.0, 1.3, false);
            b.tht(2, 2.0, 6.0, 2.5, 2.5, 1.0, false);
            b.tht(3, 14.2, 6.0, 3.0, 3.0, 1.3, false);
            b.tht(4, 14.2, -6.0, 3.0, 3.0, 1.3, false);
            b.tht(5, 2.0, -6.0, 2.5, 2.5, 1.0, false);
            b.body(-1.3, -7.7, 18.3, 7.7);
            b.done(0.25)
        }
        _ => return None,
    })
}

/// `MountingHole_3.2mm_M3` (non-plated hole), `MountingHole_3.2mm_M3_Pad` (plated, pad twice the
/// hole), also without the screw size: `MountingHole_3mm`, `MountingHole_3mm_Pad`.
pub(crate) fn mounting_hole(name: &str) -> Option<B> {
    let t: Vec<&str> = name.split('_').collect();
    let (d, screw, pad) = match t.as_slice() {
        ["MountingHole", d] => (*d, None, false),
        ["MountingHole", d, "Pad"] => (*d, None, true),
        ["MountingHole", d, m] => (*d, Some(*m), false),
        ["MountingHole", d, m, "Pad"] => (*d, Some(*m), true),
        _ => return None,
    };
    let d = mm(d, "")?;
    if !(1.0..=10.0).contains(&d) {
        return None;
    }
    if let Some(m) = screw {
        // The hole is the ISO 273 medium clearance hole of the screw.
        let size = crate::name::number(m.strip_prefix('M')?)?;
        let clearance = [(2.0, 2.2), (2.5, 2.7), (3.0, 3.2), (4.0, 4.3), (5.0, 5.3), (6.0, 6.4), (8.0, 8.4)].iter().find(|c| same(c.0, size))?.1;
        if !same(clearance, d) {
            return None;
        }
    }
    let screw_text = screw.map(|m| format!(" for {m}")).unwrap_or_default();
    let mut b = B::new(if pad {
        format!("Mounting hole {} mm{screw_text}, plated, pad {} mm", num(d), num(2.0 * d))
    } else {
        format!("Mounting hole {} mm{screw_text}, not plated", num(d))
    });
    if pad {
        b.tht(1, 0.0, 0.0, 2.0 * d, 2.0 * d, d, false);
    } else {
        b.npth(0.0, 0.0, d);
    }
    // Room for the screw head or washer: twice the hole diameter.
    b.circle("fab", 0.0, 0.0, d);
    b.courtyard_round(0.0, 0.0, d + 0.25);
    Some(b)
}

/// `TestPoint_Pad_D1.5mm`, `TestPoint_Pad_1.5x1.5mm`, `TestPoint_THTPad_D2.0mm_Drill1.0mm`,
/// `TestPoint_THTPad_2.0x2.0mm_Drill1.0mm`.
pub(crate) fn test_point(name: &str) -> Option<B> {
    let t: Vec<&str> = name.split('_').collect();
    let (size, drill) = match t.as_slice() {
        ["TestPoint", "Pad", size] => (*size, None),
        ["TestPoint", "THTPad", size, drill] => (*size, Some(mm(drill, "Drill")?)),
        _ => return None,
    };
    let (round, w, h) = match mm(size, "D") {
        Some(d) => (true, d, d),
        None => {
            let (w, h) = mm2(size, "")?;
            (false, w, h)
        }
    };
    if !(0.5..=6.0).contains(&w) || !same(w, h) || drill.is_some_and(|d| d > w - 0.4 || d < 0.3) {
        return None;
    }
    let shape = if round { format!("round {} mm", num(w)) } else { format!("square {} x {} mm", num(w), num(h)) };
    let mut b = match drill {
        Some(d) => {
            let mut b = B::new(format!("Test point, through-hole pad, {shape}, drill {} mm", num(d)));
            b.tht(1, 0.0, 0.0, w, h, d, !round);
            b
        }
        None => {
            let mut b = B::new(format!("Test point, SMD pad, {shape}"));
            if round {
                b.smd_round(1, 0.0, 0.0, w);
            } else {
                b.smd_rect(1, 0.0, 0.0, w, h);
            }
            b
        }
    };
    if round {
        b.courtyard_round(0.0, 0.0, w / 2.0 + 0.5);
    } else {
        b.rect("courtyard", -w / 2.0 - 0.5, -h / 2.0 - 0.5, w / 2.0 + 0.5, h / 2.0 + 0.5);
    }
    Some(b)
}

/// `SW_DIP_SPSTx04_Slide_9.78x12.34mm_W7.62mm_P2.54mm`: DIP switch, one pair of pins per
/// switch, numbered as an IC; row spacing 7.62 mm through-hole, 8.61 mm surface-mounted.
pub(crate) fn dip_switch(name: &str) -> Option<B> {
    let rest = name.strip_prefix("SW_DIP_SPSTx")?;
    let n: usize = rest.get(..2)?.parse().ok()?;
    if !(1..=12).contains(&n) {
        return None;
    }
    let len = 2.54 * (n as f64 - 1.0) + 4.72;
    let smd = match rest.get(2..)?.strip_prefix(&format!("_Slide_9.78x{}mm_W", num(len)))? {
        "7.62mm_P2.54mm" => false,
        "8.61mm_P2.54mm" => true,
        _ => return None,
    };
    let mount = if smd { "SMD" } else { "through-hole" };
    let mut b = B::new(format!("DIP switch, {n}-fold, slide, {mount}, pitch 2.54 mm"));
    let (row, top) = if smd { (8.61, -(n as f64 - 1.0) * 1.27) } else { (7.62, 0.0) };
    let left = if smd { -row / 2.0 } else { 0.0 };
    for i in 0..2 * n {
        let (x, k) = if i < n { (left, i) } else { (left + row, 2 * n - 1 - i) };
        let y = top + k as f64 * 2.54;
        if smd {
            b.smd_rect(i + 1, x, y, 2.44, 1.12);
        } else {
            b.tht(i + 1, x, y, 1.6, 1.6, 0.8, i == 0);
        }
    }
    let (cx, cy) = (left + row / 2.0, top + (n as f64 - 1.0) * 1.27);
    b.body(cx - 4.89, cy - len / 2.0, cx + 4.89, cy + len / 2.0);
    Some(b.done(0.25))
}

//! Connectors: pin headers and sockets, JST PH and XH headers, Phoenix screw terminals and a
//! few USB receptacles.
//! The origin is pin 1, and the middle for the surface-mounted ones; the courtyard is 0.5 mm outside the body.

use crate::draw::{num, B};
use crate::name::count;

/// `1x04` → (1, 4). The pin count is written with two digits.
fn rows_by_pins(token: &str) -> Option<(usize, usize)> {
    let (rows, pins) = token.split_once('x')?;
    if pins.len() != 2 {
        return None;
    }
    Some((count(rows)?, count(pins)?))
}

/// `PinHeader_1x04_P2.54mm_Vertical`, `PinHeader_2x05_P2.54mm_Vertical`,
/// `PinSocket_1x08_P2.54mm_Vertical`, also at 2.00 and 1.27 mm pitch, and at 2.54 mm the angled
/// `PinHeader_1x04_P2.54mm_Horizontal`, `PinSocket_1x04_P2.54mm_Horizontal`.
pub(crate) fn pin_header(name: &str) -> Option<B> {
    let t: Vec<&str> = name.split('_').collect();
    let [kind, layout, pitch, mount] = t.as_slice() else { return None };
    let socket = match *kind {
        "PinHeader" => false,
        "PinSocket" => true,
        _ => return None,
    };
    let (rows, n) = rows_by_pins(layout)?;
    if !(1..=2).contains(&rows) || n > 40 {
        return None;
    }
    // Pitch, pad, drill, half body width across a row.
    let (p, pad, drill, half): (f64, f64, f64, f64) = match *pitch {
        "P2.54mm" => (2.54, 1.7, 1.0, 1.27),
        "P2.00mm" => (2.0, 1.35, 0.8, 1.0),
        "P1.27mm" => (1.27, 1.0, if socket { 0.7 } else { 0.65 }, if socket { 1.27 } else { 1.05 }),
        _ => return None,
    };
    let horizontal = match *mount {
        "Vertical" => false,
        "Horizontal" if p == 2.54 => true,
        _ => return None,
    };
    let last = (n as f64 - 1.0) * p;
    // The second row of a header is to the right of pin 1, that of a socket (the mirror image)
    // to the left.
    let dx = if socket { -p } else { p };
    let mut b = B::new(format!(
        "Pin {}, {rows} x {n}, pitch {} mm, {}",
        if socket { "socket" } else { "header" },
        num(p),
        if horizontal { "angled" } else { "straight" }
    ));
    for i in 0..n * rows {
        let (col, row) = (i % rows, i / rows);
        b.tht(i + 1, col as f64 * dx, row as f64 * p, pad, pad, drill, i == 0);
    }
    let along = p / 2.0;
    if horizontal && socket {
        // The socket lies to the left of the pins and overhangs the edge of the board.
        let edge = -1.52 - (rows as f64 - 1.0) * p;
        b.body(edge - 8.51, -along, edge, last + along);
    } else if horizontal {
        // Plastic body beside the pins, pins pointing away to the right.
        let edge = 1.5 + (rows as f64 - 1.0) * p;
        b.body(edge, -along, edge + 2.54, last + along);
        for row in 0..n {
            let y = row as f64 * p;
            b.rect("fab", edge + 2.54, y - 0.32, edge + 8.54, y + 0.32);
        }
    } else {
        let far = (rows as f64 - 1.0) * dx;
        b.body((-half).min(far - half), -along, half.max(far + half), last + along);
    }
    Some(b.done(0.5))
}

/// `PinHeader_2x05_P1.27mm_Vertical_SMD`: the two-row header of the SWD and JTAG debug connectors,
/// also at 2.00 and 2.54 mm pitch. The origin is the middle; odd numbers are on the left.
pub(crate) fn pin_header_smd(name: &str) -> Option<B> {
    let t: Vec<&str> = name.split('_').collect();
    let ["PinHeader", layout, pitch, "Vertical", "SMD"] = t.as_slice() else { return None };
    let (2, n) = rows_by_pins(layout)? else { return None };
    // Pitch, pad centres from the middle, pad, width of the body.
    let (p, cx, pad, body): (f64, f64, (f64, f64), f64) = match *pitch {
        "P2.54mm" => (2.54, 2.525, (3.15, 1.0), 5.08),
        "P2.00mm" => (2.0, 2.085, (2.58, 1.0), 4.0),
        "P1.27mm" => (1.27, 1.95, (2.4, 0.74), 3.42),
        _ => return None,
    };
    if n > 40 {
        return None;
    }
    let first = -(n as f64 - 1.0) * p / 2.0;
    let mut b = B::new(format!("Pin header, 2 x {n}, pitch {} mm, straight, SMD", num(p)));
    for i in 0..2 * n {
        b.smd_rect(i + 1, if i % 2 == 0 { -cx } else { cx }, first + (i / 2) as f64 * p, pad.0, pad.1);
    }
    b.body(-body / 2.0, first - p / 2.0, body / 2.0, -first + p / 2.0);
    Some(b.done(0.5))
}

/// `JST_PH_B4B-PH-K_1x04_P2.00mm_Vertical`, `JST_XH_B4B-XH-A_1x04_P2.50mm_Vertical` (top
/// entry) and the side-entry `JST_PH_S4B-PH-K_1x04_P2.00mm_Horizontal`,
/// `JST_XH_S4B-XH-A_1x04_P2.50mm_Horizontal`.
pub(crate) fn jst(name: &str) -> Option<B> {
    let t: Vec<&str> = name.split('_').collect();
    let ["JST", series, part, layout, pitch, mount] = t.as_slice() else { return None };
    let (rows, n) = rows_by_pins(layout)?;
    let side = match *mount {
        "Vertical" => false,
        "Horizontal" => true,
        _ => return None,
    };
    // Part number: B4B-PH-K (top entry) or S4B-PH-K (side entry).
    let (suffix, p_name, p, pad, drill) = match *series {
        "PH" => ("B-PH-K", "P2.00mm", 2.0, (1.2, 1.75), 0.75),
        "XH" => ("B-XH-A", "P2.50mm", 2.5, (1.7, 1.95), 0.95),
        _ => return None,
    };
    let part_pins = count(part.strip_prefix(if side { 'S' } else { 'B' })?.strip_suffix(suffix)?)?;
    if rows != 1 || part_pins != n || !(2..=16).contains(&n) || *pitch != p_name {
        return None;
    }
    // The two-pin XH header is specified with 1.0 mm holes.
    let (pad, drill) = if *series == "XH" && n == 2 { ((1.7, 2.0), 1.0) } else { (pad, drill) };
    let last = (n as f64 - 1.0) * p;
    let mut b = B::new(format!("JST {series} header, {n} pins, pitch {} mm, {} entry", num(p), if side { "side" } else { "top" }));
    b.tht_row(1, n, 0.0, 0.0, p, 0.0, pad.0, pad.1, drill);
    // Housing: PH is 4.5 mm deep and 1.95 mm past the end pins, XH 5.75 mm and 2.45 mm.
    let (x, y0, y1) = match (*series, side) {
        ("PH", false) => (1.95, -1.7, 2.8),
        ("PH", true) => (1.95, -1.35, 6.25),
        (_, false) => (2.45, -2.35, 3.4),
        (_, true) => (2.45, -2.3, 9.2),
    };
    b.body(-x, y0, last + x, y1);
    Some(b.done(0.5))
}

/// A screw terminal series: part number before and after the pole count, pitch token, pitch,
/// pad, drill, body extent in y.
type TerminalSeries = (&'static str, &'static str, &'static str, f64, f64, f64, f64, f64);

/// Phoenix PCB screw terminals: `TerminalBlock_Phoenix_MKDS-1,5-2-5.08_1x02_P5.08mm_Horizontal`,
/// `..._MKDS-1,5-2_1x02_P5.00mm_Horizontal`, `..._PT-1,5-2-3.5-H_1x02_P3.50mm_Horizontal`,
/// `..._PT-1,5-2-5.0-H_1x02_P5.00mm_Horizontal`.
pub(crate) fn screw_terminal(name: &str) -> Option<B> {
    let rest = name.strip_prefix("TerminalBlock_Phoenix_")?;
    let t: Vec<&str> = rest.split('_').collect();
    let [part, layout, pitch, "Horizontal"] = t.as_slice() else { return None };
    let (rows, n) = rows_by_pins(layout)?;
    let series: &[TerminalSeries] = &[
        ("MKDS-1,5-", "-5.08", "P5.08mm", 5.08, 2.6, 1.3, -5.2, 4.6),
        ("MKDS-1,5-", "", "P5.00mm", 5.0, 2.6, 1.3, -5.2, 4.6),
        ("PT-1,5-", "-3.5-H", "P3.50mm", 3.5, 2.4, 1.2, -3.1, 4.5),
        ("PT-1,5-", "-5.0-H", "P5.00mm", 5.0, 2.6, 1.3, -4.0, 5.0),
    ];
    let &(prefix, _, _, p, pad, drill, y0, y1) = series.iter().find(|s| {
        *pitch == s.2 && part.strip_prefix(s.0).and_then(|r| r.strip_suffix(s.1)).and_then(count) == Some(n)
    })?;
    if rows != 1 || !(2..=16).contains(&n) {
        return None;
    }
    let last = (n as f64 - 1.0) * p;
    let mut b = B::new(format!("Screw terminal, Phoenix {}, {n} poles, pitch {} mm", prefix.trim_end_matches('-'), num(p)));
    b.tht_row(1, n, 0.0, 0.0, p, 0.0, pad, pad, drill);
    b.body(-p / 2.0, y0, last + p / 2.0, y1);
    for i in 0..n {
        // Screw heads.
        b.circle("fab", i as f64 * p, 0.0, (p / 2.0 - 0.6).min(1.5));
    }
    Some(b.done(0.5))
}

/// USB receptacles, from their manufacturers' drawings. The shield pads are numbered `SH`.
pub(crate) fn usb(name: &str) -> Option<B> {
    let mut b;
    match name {
        "USB_B_OST_USB-B1HSxx_Horizontal" => {
            b = B::new("USB type B receptacle, through-hole, angled (On Shore USB-B1HSxx)");
            for (number, x, y) in [(1, 0.0, 0.0), (2, 0.0, 2.5), (3, 2.0, 2.5), (4, 2.0, 0.0)] {
                b.tht(number, x, y, 1.7, 1.7, 0.92, number == 1);
            }
            b.tht("SH", 4.71, -4.77, 3.5, 3.5, 2.33, false);
            b.tht("SH", 4.71, 7.27, 3.5, 3.5, 2.33, false);
            b.body(-1.49, -4.8, 15.01, 7.3);
        }
        "USB_A_Molex_67643_Horizontal" => {
            b = B::new("USB type A receptacle, through-hole, angled (Molex 67643)");
            b.tht(1, 0.0, 0.0, 1.6, 1.5, 0.95, true);
            for (number, x) in [(2, 2.5), (3, 4.5), (4, 7.0)] {
                b.tht(number, x, 0.0, 1.6, 1.6, 0.95, false);
            }
            b.tht("SH", -3.07, 2.71, 3.0, 3.0, 2.3, false);
            b.tht("SH", 10.07, 2.71, 3.0, 3.0, 2.3, false);
            b.body(-3.7, -2.27, 10.7, 12.99);
        }
        "USB_C_Receptacle_HRO_TYPE-C-31-M-12" => {
            // 16-pin USB 2.0 type C receptacle. The ground and VBUS contacts of both rows share
            // a land: A1/B12, A4/B9, B4/A9 and B1/A12 are two pads on the same copper.
            b = B::new("USB type C receptacle, USB 2.0, 16 pins, SMD with through-hole shield (HRO TYPE-C-31-M-12)");
            let y = -4.045;
            for (a, bb, x) in [("A1", "B12", -3.25), ("A4", "B9", -2.45), ("B4", "A9", 2.45), ("B1", "A12", 3.25)] {
                b.smd(a, x, y, 0.6, 1.45);
                b.smd(bb, x, y, 0.6, 1.45);
            }
            for (number, x) in [("B8", -1.75), ("A5", -1.25), ("B7", -0.75), ("A6", -0.25), ("A7", 0.25), ("B6", 0.75), ("A8", 1.25), ("B5", 1.75)] {
                b.smd(number, x, y, 0.3, 1.45);
            }
            for x in [-4.32, 4.32] {
                b.tht_slot("SH", x, -3.13, 1.0, 2.1, 0.6, 1.7);
                b.tht_slot("SH", x, 1.05, 1.0, 1.6, 0.6, 1.2);
                b.npth(x.signum() * 2.89, -2.6, 0.65);
            }
            b.body(-4.47, -3.65, 4.47, 3.65);
        }
        _ => return None,
    }
    Some(b.done(0.5))
}

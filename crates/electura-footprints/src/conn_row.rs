//! Connector series that come with any number of contacts: wire-to-board headers of JST and Molex,
//! pluggable terminals, FFC sockets and box headers. Each series is one row of a table; the
//! number of contacts is read from the name.

use crate::draw::{num, B};
use crate::name::count;

/// The name of a series' part with `n` contacts a row: `{n}` in the pattern stands for the number,
/// `{nn}` for the number in two digits and `{2n}` for twice the number.
pub(crate) fn part_name(pattern: &str, n: usize) -> String {
    pattern.replace("{nn}", &format!("{n:02}")).replace("{2n}", &format!("{:02}", 2 * n)).replace("{n}", &n.to_string())
}

/// Contacts in a row, from the `1x04` or `2x05` in the name.
fn contacts(name: &str, rows: &str) -> Option<usize> {
    let token = name.split('_').find(|t| t.starts_with(rows) && t.as_bytes().get(2).is_some_and(u8::is_ascii_digit))?;
    let digits = &token[2..];
    count(&digits[..digits.find('-').unwrap_or(digits.len())])
}

/// A series with surface-mount contacts in one row and a solder lug at both ends, numbered `MP`.
/// Lengths in mm, seen from the middle of the row.
struct Smd {
    name: &'static str,
    text: &'static str,
    contacts: (usize, usize),
    pitch: f64,
    /// Contact lands: y of their centres, width, height.
    land: (f64, f64, f64),
    /// Lug lands: distance beyond the last contact, y, width, height.
    lug: (f64, f64, f64, f64),
    /// Housing: distance beyond the last contact, top and bottom.
    body: (f64, f64, f64),
}

const SMD: &[Smd] = &[
    Smd {
        name: "JST_GH_SM{nn}B-GHS-TB_1x{nn}-1MP_P1.25mm_Horizontal",
        text: "JST GH header, side entry, SMD",
        contacts: (2, 15),
        pitch: 1.25,
        land: (-1.85, 0.6, 1.7),
        lug: (1.85, 1.35, 1.0, 2.7),
        body: (2.25, -1.6, 2.45),
    },
    Smd {
        name: "JST_GH_BM{nn}B-GHS-TBT_1x{nn}-1MP_P1.25mm_Vertical",
        text: "JST GH header, top entry, SMD",
        contacts: (2, 15),
        pitch: 1.25,
        land: (1.95, 0.6, 1.7),
        lug: (1.85, -1.4, 1.0, 2.8),
        body: (2.25, -2.5, 1.75),
    },
    Smd {
        name: "JST_SH_SM{nn}B-SRSS-TB_1x{nn}-1MP_P1.00mm_Horizontal",
        text: "JST SH header, side entry, SMD (four contacts: Qwiic, STEMMA QT)",
        contacts: (2, 15),
        pitch: 1.0,
        land: (-2.0, 0.6, 1.55),
        lug: (1.3, 1.875, 1.2, 1.8),
        body: (1.5, -1.675, 2.575),
    },
    Smd {
        name: "JST_SH_BM{nn}B-SRSS-TB_1x{nn}-1MP_P1.00mm_Vertical",
        text: "JST SH header, top entry, SMD",
        contacts: (2, 15),
        pitch: 1.0,
        land: (1.325, 0.6, 1.55),
        lug: (1.3, -1.2, 1.2, 1.8),
        body: (1.5, -1.9, 1.0),
    },
    Smd {
        name: "JST_PH_S{n}B-PH-SM4-TB_1x{nn}-1MP_P2.00mm_Horizontal",
        text: "JST PH header, side entry, SMD",
        contacts: (2, 15),
        pitch: 2.0,
        land: (-2.85, 1.0, 3.5),
        lug: (2.35, 2.9, 1.5, 3.4),
        body: (2.95, -3.2, 4.4),
    },
    Smd {
        name: "JST_PH_B{n}B-PH-SM4-TB_1x{nn}-1MP_P2.00mm_Vertical",
        text: "JST PH header, top entry, SMD",
        contacts: (2, 15),
        pitch: 2.0,
        land: (0.5, 1.0, 5.5),
        lug: (2.4, -1.75, 1.6, 3.0),
        body: (2.975, -3.0, 2.0),
    },
    Smd {
        name: "Molex_PicoBlade_53261-{nn}71_1x{nn}-1MP_P1.25mm_Horizontal",
        text: "Molex PicoBlade header, side entry, SMD",
        contacts: (2, 15),
        pitch: 1.25,
        land: (-2.4, 0.8, 1.6),
        lug: (2.55, 0.5, 2.1, 3.0),
        body: (3.0, -1.6, 2.6),
    },
    Smd {
        name: "Molex_PicoBlade_53398-{nn}71_1x{nn}-1MP_P1.25mm_Vertical",
        text: "Molex PicoBlade header, top entry, SMD",
        contacts: (2, 15),
        pitch: 1.25,
        land: (-1.25, 0.8, 1.3),
        lug: (2.55, 1.5, 2.1, 3.0),
        body: (3.0, -0.75, 2.75),
    },
    Smd {
        name: "Hirose_FH12-{n}S-0.5SH_1x{nn}-1MP_P0.50mm_Horizontal",
        text: "FFC/FPC socket, bottom contact, 0.5 mm pitch, SMD (Hirose FH12)",
        contacts: (6, 60),
        pitch: 0.5,
        land: (-1.85, 0.3, 1.3),
        lug: (1.9, 1.4, 1.8, 2.2),
        body: (2.55, -1.3, 4.4),
    },
];

/// `JST_GH_SM04B-GHS-TB_1x04-1MP_P1.25mm_Horizontal`, `Hirose_FH12-24S-0.5SH_1x24-1MP_...` ...
pub(crate) fn smd_row(name: &str) -> Option<B> {
    let n = contacts(name, "1x")?;
    let s = SMD.iter().find(|s| (s.contacts.0..=s.contacts.1).contains(&n) && part_name(s.name, n) == name)?;
    let end = (n as f64 - 1.0) * s.pitch / 2.0;
    let mut b = B::new(format!("{}, {n} contacts, pitch {} mm", s.text, num(s.pitch)));
    for i in 0..n {
        b.smd(i + 1, i as f64 * s.pitch - end, s.land.0, s.land.1, s.land.2);
    }
    for side in [-1.0, 1.0] {
        b.smd("MP", side * (end + s.lug.0), s.lug.1, s.lug.2, s.lug.3);
    }
    b.body(-end - s.body.0, s.body.1, end + s.body.0, s.body.2);
    Some(b.done(0.5))
}

/// A series with through-hole contacts in one or two rows. The origin is contact 1.
struct Through {
    name: &'static str,
    text: &'static str,
    contacts: (usize, usize),
    pitch: f64,
    /// y of the second row, which carries the numbers after those of the first; 0 for one row.
    row: f64,
    pad: (f64, f64),
    drill: f64,
    /// Housing: distance beyond the first and the last contact, top and bottom.
    body: (f64, f64, f64, f64),
}

const THROUGH: &[Through] = &[
    Through {
        name: "Molex_KK-254_AE-6410-{nn}A_1x{nn}_P2.54mm_Vertical",
        text: "Molex KK 254 header with friction lock, straight",
        contacts: (2, 16),
        pitch: 2.54,
        row: 0.0,
        pad: (1.74, 2.19),
        drill: 1.19,
        body: (1.27, 1.27, -2.92, 2.88),
    },
    Through {
        name: "Molex_PicoBlade_53047-{nn}10_1x{nn}_P1.25mm_Vertical",
        text: "Molex PicoBlade header, straight",
        contacts: (2, 15),
        pitch: 1.25,
        row: 0.0,
        pad: (0.8, 1.3),
        drill: 0.5,
        body: (1.5, 1.5, -2.075, 1.125),
    },
    Through {
        name: "Molex_PicoBlade_53048-{nn}10_1x{nn}_P1.25mm_Horizontal",
        text: "Molex PicoBlade header, angled",
        contacts: (2, 15),
        pitch: 1.25,
        row: 0.0,
        pad: (0.8, 1.3),
        drill: 0.5,
        body: (1.5, 1.5, -1.1, 4.45),
    },
    Through {
        name: "JST_EH_B{n}B-EH-A_1x{nn}_P2.50mm_Vertical",
        text: "JST EH header, top entry",
        contacts: (2, 15),
        pitch: 2.5,
        row: 0.0,
        pad: (1.7, 1.95),
        drill: 0.95,
        body: (2.5, 2.5, -1.6, 2.2),
    },
    Through {
        name: "JST_EH_S{n}B-EH_1x{nn}_P2.50mm_Horizontal",
        text: "JST EH header, side entry",
        contacts: (2, 15),
        pitch: 2.5,
        row: 0.0,
        pad: (1.7, 1.95),
        drill: 0.95,
        body: (2.5, 2.5, -6.7, 1.5),
    },
    Through {
        name: "JST_VH_B{n}P-VH_1x{nn}_P3.96mm_Vertical",
        text: "JST VH header, top entry",
        contacts: (2, 10),
        pitch: 3.96,
        row: 0.0,
        pad: (2.7, 2.7),
        drill: 1.7,
        body: (1.95, 1.95, -2.0, 4.8),
    },
    Through {
        name: "JST_ZH_B{n}B-ZR_1x{nn}_P1.50mm_Vertical",
        text: "JST ZH header, top entry",
        contacts: (2, 12),
        pitch: 1.5,
        row: 0.0,
        pad: (1.03, 1.73),
        drill: 0.73,
        body: (1.5, 1.5, -1.3, 2.2),
    },
    Through {
        name: "Molex_SPOX_5267-{nn}A_1x{nn}_P2.50mm_Vertical",
        text: "Molex SPOX header, straight",
        contacts: (2, 15),
        pitch: 2.5,
        row: 0.0,
        pad: (1.7, 1.85),
        drill: 0.85,
        body: (2.45, 2.45, -3.1, 1.8),
    },
    Through {
        name: "Molex_Mini-Fit_Jr_5566-{2n}A_2x{nn}_P4.20mm_Vertical",
        text: "Molex Mini-Fit Jr header, straight",
        contacts: (1, 12),
        pitch: 4.2,
        row: 5.5,
        pad: (2.7, 3.3),
        drill: 1.4,
        body: (2.7, 2.7, -2.25, 7.35),
    },
    Through {
        name: "PhoenixContact_MC_1,5_{n}-G-3.5_1x{nn}_P3.50mm_Horizontal",
        text: "Header for pluggable terminals, Phoenix MC 1,5 G-3.5",
        contacts: (2, 16),
        pitch: 3.5,
        row: 0.0,
        pad: (1.8, 3.6),
        drill: 1.2,
        body: (2.45, 2.45, -1.2, 8.0),
    },
    Through {
        name: "PhoenixContact_MC_1,5_{n}-G-3.81_1x{nn}_P3.81mm_Horizontal",
        text: "Header for pluggable terminals, Phoenix MC 1,5 G-3.81",
        contacts: (2, 16),
        pitch: 3.81,
        row: 0.0,
        pad: (1.8, 3.6),
        drill: 1.2,
        body: (2.6, 2.6, -1.2, 8.0),
    },
    Through {
        name: "PhoenixContact_MSTBA_2,5_{n}-G-5,08_1x{nn}_P5.08mm_Horizontal",
        text: "Header for pluggable terminals, Phoenix MSTBA 2,5 G-5.08",
        contacts: (2, 16),
        pitch: 5.08,
        row: 0.0,
        pad: (2.08, 3.6),
        drill: 1.4,
        body: (3.54, 3.54, -2.0, 10.0),
    },
    Through {
        name: "TerminalBlock_Phoenix_MKDS-3-{n}-5.08_1x{nn}_P5.08mm_Horizontal",
        text: "Screw terminal, Phoenix MKDS-3",
        contacts: (2, 16),
        pitch: 5.08,
        row: 0.0,
        pad: (2.6, 2.6),
        drill: 1.3,
        body: (2.54, 2.54, -5.9, 5.3),
    },
    Through {
        name: "TerminalBlock_Phoenix_MKDS-1-{n}-3.81_1x{nn}_P3.81mm_Horizontal",
        text: "Screw terminal, Phoenix MKDS-1",
        contacts: (2, 16),
        pitch: 3.81,
        row: 0.0,
        pad: (2.0, 2.0),
        drill: 1.1,
        body: (1.905, 1.905, -4.0, 3.3),
    },
    Through {
        name: "TerminalBlock_Phoenix_MPT-0,5-{n}-2.54_1x{nn}_P2.54mm_Horizontal",
        text: "Screw terminal, Phoenix MPT-0,5",
        // Two and three poles have pegs besides.
        contacts: (4, 12),
        pitch: 2.54,
        row: 0.0,
        pad: (2.2, 2.2),
        drill: 1.1,
        body: (1.52, 1.52, -3.1, 3.1),
    },
];

/// `Molex_KK-254_AE-6410-04A_1x04_P2.54mm_Vertical`, `JST_VH_B3P-VH_1x03_P3.96mm_Vertical`,
/// `PhoenixContact_MC_1,5_4-G-3.81_1x04_P3.81mm_Horizontal` ...
pub(crate) fn through_row(name: &str) -> Option<B> {
    let (n, rows) = contacts(name, "1x").map(|n| (n, 1)).or_else(|| Some((contacts(name, "2x")?, 2)))?;
    let s = THROUGH.iter().find(|s| {
        (s.contacts.0..=s.contacts.1).contains(&n) && (s.row != 0.0) == (rows == 2) && part_name(s.name, n) == name
    })?;
    let last = (n as f64 - 1.0) * s.pitch;
    // The two-pin EH header is specified with 1.0 mm holes, as the XH is.
    let (pad, drill) = if s.name.starts_with("JST_EH") && n == 2 { ((1.7, 2.0), 1.0) } else { (s.pad, s.drill) };
    let mut b = B::new(format!("{}, {} contacts, pitch {} mm", s.text, n * rows, num(s.pitch)));
    for row in 0..rows {
        b.tht_row(row * n + 1, n, 0.0, row as f64 * s.row, s.pitch, 0.0, pad.0, pad.1, drill);
    }
    b.body(-s.body.0, s.body.2, last + s.body.1, s.body.3);
    Some(b.done(0.5))
}

/// `IDC-Header_2x05_P2.54mm_Vertical`: box header for a ribbon cable. Numbered like a pin header,
/// the odd contacts on the left; the notch of the shroud is on that side.
pub(crate) fn box_header(name: &str) -> Option<B> {
    let n = contacts(name, "2x")?;
    if name != format!("IDC-Header_2x{n:02}_P2.54mm_Vertical") || !(3..=32).contains(&n) {
        return None;
    }
    let last = (n as f64 - 1.0) * 2.54;
    let mut b = B::new(format!("Box header for a ribbon cable (IDC), 2 x {n}, pitch 2.54 mm, straight"));
    for i in 0..2 * n {
        b.tht(i + 1, (i % 2) as f64 * 2.54, (i / 2) as f64 * 2.54, 1.7, 1.7, 1.0, i == 0);
    }
    let (x0, x1, y0, y1) = (-3.18, 5.72, -5.1, last + 5.1);
    b.body(x0, y0, x1, y1);
    // Inside of the shroud, open at the notch.
    let (mid, t) = (last / 2.0, 1.2);
    b.line("fab", &[(x0, mid - 2.05), (x0 + t, mid - 2.05), (x0 + t, y0 + t), (x1 - t, y0 + t), (x1 - t, y1 - t), (x0 + t, y1 - t), (x0 + t, mid + 2.05), (x0, mid + 2.05)], false);
    Some(b.done(0.5))
}

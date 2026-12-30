//! The package wizard: a footprint from the numbers of a datasheet's land pattern, for packages
//! the generators do not know.

use crate::draw::{num, quad, B};
use electura_core::Footprint;
use serde::Deserialize;

/// Arrangement of the pads.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Two pads, left and right: resistors, capacitors, diodes.
    Chip,
    /// Rows on the left and right: SOIC, SSOP, SOT, DFN.
    Dual,
    /// Rows on four sides: QFP, QFN.
    Quad,
    /// A grid of round pads named A1, A2 … B1: BGA, WLCSP.
    Grid,
    /// Through-hole pins in rows, numbered across: pin headers and connectors.
    Header,
    /// Through-hole pins in two rows, numbered around: DIP.
    Dip,
}

/// What a datasheet's drawing gives. Lengths are in millimetres. Fields a kind does not use are
/// ignored.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Spec {
    pub kind: Kind,
    /// Name of the footprint; empty: made from the dimensions.
    pub name: String,
    /// Number of pins without the exposed pad.
    pub pins: usize,
    /// Pins on the left and right side of a `quad` when they differ from top and bottom; 0: a
    /// quarter of all.
    pub side_pins: usize,
    pub pitch: f64,
    /// Body size, across the rows (x) and along them (y).
    pub body_w: f64,
    pub body_l: f64,
    /// Distance between the centres of the pads on the left and on the right.
    pub distance: f64,
    /// The same from top to bottom, for `quad`; 0: as `distance`.
    pub distance_y: f64,
    /// Pad size, away from the body and along the row. `grid` and through-hole pads use the width.
    pub pad_length: f64,
    pub pad_width: f64,
    pub drill: f64,
    /// Exposed pad under the body, 0 for none.
    pub ep_w: f64,
    pub ep_l: f64,
    /// `grid`: columns and rows. `header`: columns.
    pub columns: usize,
    pub rows: usize,
    /// `grid`: how many columns and rows are left out in the middle.
    pub empty_middle: usize,
    /// Mark pin 1 of a `chip`.
    pub polarized: bool,
}

impl Default for Spec {
    fn default() -> Spec {
        Spec {
            kind: Kind::Dual,
            name: String::new(),
            pins: 8,
            side_pins: 0,
            pitch: 1.27,
            body_w: 3.9,
            body_l: 4.9,
            distance: 4.95,
            distance_y: 0.0,
            pad_length: 1.95,
            pad_width: 0.6,
            drill: 1.0,
            ep_w: 0.0,
            ep_l: 0.0,
            columns: 1,
            rows: 1,
            empty_middle: 0,
            polarized: false,
        }
    }
}

/// Row letters of a ball grid: I, O, Q, S, X and Z are left out (JEDEC).
const ROWS: &[u8] = b"ABCDEFGHJKLMNPRTUVWY";

/// `A` … `Y`, `AA`, `AB` …
pub fn row_name(row: usize) -> String {
    let n = ROWS.len();
    let last = ROWS[row % n] as char;
    if row < n {
        last.to_string()
    } else {
        format!("{}{last}", row_name(row / n - 1))
    }
}

/// Build the footprint; the error says in plain words which number does not fit.
pub fn build(spec: &Spec) -> Result<Footprint, String> {
    let s = spec;
    let positive = |v: f64, what: &str| if v.is_finite() && v > 0.0 && v < 1000.0 { Ok(()) } else { Err(format!("Enter {what}.")) };
    positive(s.body_w, "the width of the body")?;
    positive(s.body_l, "the length of the body")?;
    positive(s.pad_width, "the size of the pads")?;
    if s.pins > 2000 {
        return Err("More than 2000 pins is not possible.".into());
    }
    let two_rows = matches!(s.kind, Kind::Dual | Kind::Quad | Kind::Chip);
    if two_rows {
        positive(s.pad_length, "the length of the pads")?;
        positive(s.distance, "the distance between the pad rows")?;
    }
    if s.kind == Kind::Dip {
        positive(s.distance, "the distance between the rows")?;
    }
    if s.kind != Kind::Chip {
        positive(s.pitch, "the pitch")?;
    }
    if matches!(s.kind, Kind::Header | Kind::Dip) {
        positive(s.drill, "the drill size")?;
        if s.drill >= s.pad_width {
            return Err("The hole has to be smaller than the pad.".into());
        }
    } else if s.kind == Kind::Grid {
        if s.pad_width >= s.pitch {
            return Err("The pads are as wide as the pitch: they would touch.".into());
        }
    } else if s.kind != Kind::Chip && s.pad_width >= s.pitch {
        return Err("The pads are as wide as the pitch: they would touch.".into());
    }

    let body = format!("{}x{}mm", num(s.body_w), num(s.body_l));
    let (hw, hl) = (s.body_w / 2.0, s.body_l / 2.0);
    let ep = (s.ep_w > 0.0 && s.ep_l > 0.0).then_some((s.ep_w, s.ep_l));
    let ep_name = ep.map(|(w, l)| (String::from("-1EP"), format!("_EP{}x{}mm", num(w), num(l)))).unwrap_or_default();
    // The exposed pad may not reach the pads around it.
    let room = |half: f64, distance: f64| half < distance / 2.0 - s.pad_length / 2.0 - 1e-9;
    let (mut b, auto_name);
    match s.kind {
        Kind::Chip => {
            if s.distance <= s.pad_length {
                return Err("The two pads overlap: the distance between their centres has to be more than their length.".into());
            }
            auto_name = format!("Chip_{body}");
            b = B::new(format!("Two pads, body {} x {} mm", num(s.body_w), num(s.body_l)));
            b.smd(1, -s.distance / 2.0, 0.0, s.pad_length, s.pad_width);
            b.smd(2, s.distance / 2.0, 0.0, s.pad_length, s.pad_width);
            b.body(-hw, -hl, hw, hl);
            if s.polarized {
                b.pin1();
            }
            b.courtyard(0.25);
        }
        Kind::Dual | Kind::Quad => {
            let quads = s.kind == Kind::Quad;
            let step = if quads { 4 } else { 2 };
            if s.pins < step || !s.pins.is_multiple_of(2) || (quads && s.side_pins == 0 && !s.pins.is_multiple_of(4)) {
                return Err(if quads { "The number of pins has to be a multiple of four, or give the pins per side.".into() } else { "The number of pins has to be even.".into() });
            }
            let ny = if !quads { s.pins / 2 } else if s.side_pins > 0 { s.side_pins } else { s.pins / 4 };
            if quads && ny * 2 >= s.pins {
                return Err("No pins are left for the top and the bottom.".into());
            }
            let nx = if quads { s.pins / 2 - ny } else { 0 };
            let dy = if s.distance_y > 0.0 { s.distance_y } else { s.distance };
            if s.distance <= s.pad_length || (quads && dy <= s.pad_length) {
                return Err("The pad rows overlap: the distance between their centres has to be more than the length of the pads.".into());
            }
            if let Some((w, l)) = ep {
                if !room(w / 2.0, s.distance) || (quads && !room(l / 2.0, dy)) {
                    return Err("The exposed pad reaches the pads around it.".into());
                }
            }
            auto_name = format!("{}-{}{}_{body}_P{}mm{}", if quads { "Quad" } else { "Dual" }, s.pins, ep_name.0, num(s.pitch), ep_name.1);
            b = B::new(format!("{} pins on {} sides, body {} x {} mm, pitch {} mm", s.pins, step, num(s.body_w), num(s.body_l), num(s.pitch)));
            if quads {
                quad(&mut b, nx, ny, s.pitch, s.distance / 2.0, dy / 2.0, s.pad_length, s.pad_width);
            } else {
                crate::draw::dual_row(&mut b, s.pins, s.pitch, s.distance / 2.0, s.pad_length, s.pad_width);
            }
            if let Some((w, l)) = ep {
                b.smd_rect(s.pins + 1, 0.0, 0.0, w, l);
                b.paste_windows();
            }
            b.body_ic(-hw, -hl, hw, hl);
            b = b.done(0.25);
        }
        Kind::Grid => {
            let (cols, rows) = (s.columns, s.rows);
            if cols == 0 || rows == 0 || cols * rows > 2000 {
                return Err("Enter the number of columns and rows.".into());
            }
            if s.empty_middle > 0 && s.empty_middle >= cols.min(rows) {
                return Err("The empty middle is as large as the grid.".into());
            }
            // The first and the last position that is left out along a side of `n`.
            let gap = |n: usize| ((n - s.empty_middle) / 2, (n - s.empty_middle) / 2 + s.empty_middle);
            let (gx, gy) = (gap(cols), gap(rows));
            b = B::new("");
            let (x0, y0) = (-(cols as f64 - 1.0) / 2.0 * s.pitch, -(rows as f64 - 1.0) / 2.0 * s.pitch);
            for row in 0..rows {
                for col in 0..cols {
                    if (gx.0..gx.1).contains(&col) && (gy.0..gy.1).contains(&row) {
                        continue;
                    }
                    b.smd_round(format!("{}{}", row_name(row), col + 1), x0 + col as f64 * s.pitch, y0 + row as f64 * s.pitch, s.pad_width);
                }
            }
            auto_name = format!("BGA-{}_{cols}x{rows}_{body}_P{}mm", b.pads.len(), num(s.pitch));
            b.description = format!("Ball grid, {} balls in {cols} columns and {rows} rows, body {} x {} mm, pitch {} mm", b.pads.len(), num(s.body_w), num(s.body_l), num(s.pitch));
            b.body_ic(-hw, -hl, hw, hl);
            // The dot sits outside the body, at the corner of ball A1.
            b.silk_dot(-hw - 0.5, y0.max(-hl));
            b.courtyard(0.5);
        }
        Kind::Header => {
            let cols = s.columns.max(1);
            if s.pins == 0 || !s.pins.is_multiple_of(cols) {
                return Err("The number of pins has to fill all columns.".into());
            }
            if s.pad_width >= s.pitch {
                return Err("The pads are as wide as the pitch: they would touch.".into());
            }
            let rows = s.pins / cols;
            auto_name = format!("Header_{cols}x{rows}_P{}mm", num(s.pitch));
            b = B::new(format!("{} through-hole pins, {cols} x {rows}, pitch {} mm", s.pins, num(s.pitch)));
            for i in 0..s.pins {
                b.tht(i + 1, (i % cols) as f64 * s.pitch, (i / cols) as f64 * s.pitch, s.pad_width, s.pad_width, s.drill, i == 0);
            }
            let (cx, cy) = ((cols as f64 - 1.0) / 2.0 * s.pitch, (rows as f64 - 1.0) / 2.0 * s.pitch);
            b.body_ic(cx - hw, cy - hl, cx + hw, cy + hl);
            b = b.done(0.25);
        }
        Kind::Dip => {
            if s.pins < 2 || !s.pins.is_multiple_of(2) {
                return Err("The number of pins has to be even.".into());
            }
            if s.pad_width >= s.pitch.min(s.distance) {
                return Err("The pads are as wide as the pitch: they would touch.".into());
            }
            let per = s.pins / 2;
            let last = (per as f64 - 1.0) * s.pitch;
            auto_name = format!("DIP-{}_W{}mm_P{}mm", s.pins, num(s.distance), num(s.pitch));
            b = B::new(format!("{} through-hole pins in two rows {} mm apart, pitch {} mm", s.pins, num(s.distance), num(s.pitch)));
            b.tht_row(1, per, 0.0, 0.0, 0.0, s.pitch, s.pad_width, s.pad_width, s.drill);
            b.tht_row(per + 1, per, s.distance, last, 0.0, -s.pitch, s.pad_width, s.pad_width, s.drill);
            b.body_ic(s.distance / 2.0 - hw, last / 2.0 - hl, s.distance / 2.0 + hw, last / 2.0 + hl);
            b = b.done(0.25);
        }
    }
    let name = if s.name.trim().is_empty() { auto_name } else { s.name.trim().to_string() };
    Ok(b.finish(&format!("user:{name}"), &name))
}

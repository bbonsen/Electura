//! Drawings on a schematic sheet: lines, shapes, text boxes, tables and pictures. They mean nothing to
//! the circuit: no net, no check and no list looks at them.
//!
//! Coordinates are those of the sheet (1 unit = 10 mil, y down). `ui/src/drawings.js` mirrors what is
//! computed here, so that screen and paper show the same.

use crate::model::Id;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Parts of an imported drawing without a counterpart here, for the way back: format -> texts.
pub type Foreign = BTreeMap<String, Vec<String>>;

/// The width of a line that does not say its own, as in KiCad (6 mil).
pub const LINE: f64 = 0.6;
/// From one line of a wrapped text to the next, in heights of the text.
pub const LINE_PITCH: f64 = 1.17;
/// How transparent the lines of a hatched area are.
pub const HATCH_ALPHA: f64 = 0.4;
/// Width of the lines of a hatched area, and how far apart they are along x.
pub const HATCH_WIDTH: f64 = 0.5;
pub const HATCH_PITCH: f64 = 20.0;
/// How large a text is drawn against the height KiCad gives for it, which is that of a capital.
pub const TEXT_SCALE: f64 = 1.38;

fn is_false(b: &bool) -> bool {
    !*b
}
fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SheetDrawing {
    pub id: Id,
    #[serde(flatten)]
    pub shape: SheetShape,
    /// Width of the line in schematic units; not given: [`LINE`], and 0: no line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub dash: Dash,
    /// Colour of the line, `#rrggbb` or `#rrggbbaa`; not given: that of notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub fill: SheetFill,
    /// Colour of an area that is `solid`; not given: that of the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_color: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub foreign: Foreign,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Dash {
    #[default]
    Solid,
    Dash,
    Dot,
    DashDot,
    DashDotDot,
}

impl Dash {
    /// Lengths drawn and left out in turn, for a line of this width with round ends.
    pub fn pattern(self, width: f64) -> Vec<f64> {
        let (long, dot, gap) = (11.0, 0.2, 4.0);
        let parts: &[f64] = match self {
            Dash::Solid => &[],
            Dash::Dash => &[long, gap],
            Dash::Dot => &[dot, gap],
            Dash::DashDot => &[long, gap, dot, gap],
            Dash::DashDotDot => &[long, gap, dot, gap, dot, gap],
        };
        parts.iter().map(|p| p * width.max(0.1)).collect()
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SheetFill {
    #[default]
    None,
    /// The colour of a symbol's body.
    Body,
    Solid,
    /// Lines that rise to the right, in the colour of the outline.
    Hatch,
    /// Lines that fall to the right.
    HatchBack,
    HatchCross,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum SheetShape {
    Line {
        pts: Vec<[f64; 2]>,
        #[serde(default, skip_serializing_if = "is_false")]
        closed: bool,
    },
    /// A cubic Bezier curve: start, two control points, end.
    Curve { pts: [[f64; 2]; 4] },
    Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        /// Radius of the corners.
        #[serde(default, skip_serializing_if = "is_default")]
        r: f64,
    },
    Circle { cx: f64, cy: f64, r: f64 },
    /// From angle `a1` to `a2` in degrees, clockwise on screen, as in [`crate::Graphic::Arc`].
    Arc { cx: f64, cy: f64, r: f64, a1: f64, a2: f64 },
    Box { x: f64, y: f64, w: f64, h: f64, words: Words },
    Table(Table),
    /// One of [`crate::Project::pictures`], in this frame.
    Picture { x: f64, y: f64, w: f64, h: f64, picture: String },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    #[default]
    Start,
    Middle,
    End,
}

/// Text in a box or in a cell of a table. It is wrapped at the edge.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Words {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Height in schematic units.
    #[serde(default = "default_size")]
    pub size: f64,
    /// Along the lines: start, middle or end.
    #[serde(default, skip_serializing_if = "is_default")]
    pub align: Align,
    /// Across the lines, from the first to the last.
    #[serde(default, skip_serializing_if = "is_default")]
    pub valign: Align,
    /// 0, or 270 for a text that reads upward.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rot: i32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Free space at the left, top, right and bottom; not given: it follows from the size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margins: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub foreign: Foreign,
}

fn default_size() -> f64 {
    5.0
}
fn one_each() -> [usize; 2] {
    [1, 1]
}
fn is_one_each(v: &[usize; 2]) -> bool {
    *v == [1, 1]
}

/// The line around the drawing itself is that of the outer border and of the header.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    pub x: f64,
    pub y: f64,
    /// Widths of the columns and heights of the rows.
    pub cols: Vec<f64>,
    pub rows: Vec<f64>,
    /// Row by row, as many as there are rows times columns.
    pub cells: Vec<Cell>,
    /// A line around the table, and one under its first row.
    #[serde(default, skip_serializing_if = "is_false")]
    pub border: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub header: bool,
    /// Lines between the rows and between the columns.
    #[serde(default, skip_serializing_if = "is_false")]
    pub row_lines: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub col_lines: bool,
    /// How those are drawn; not given: as the border.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inner: Option<Pen>,
}

/// How a line is drawn, with the meaning these fields have in [`SheetDrawing`].
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Pen {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub dash: Dash,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Cell {
    #[serde(flatten)]
    pub words: Words,
    /// How many columns and rows it takes. A cell that another one covers has 0 and 0.
    #[serde(default = "one_each", skip_serializing_if = "is_one_each")]
    pub span: [usize; 2],
    #[serde(default, skip_serializing_if = "is_default")]
    pub fill: SheetFill,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_color: Option<String>,
}

impl Default for Cell {
    fn default() -> Cell {
        Cell { words: Words { size: default_size(), ..Default::default() }, span: one_each(), fill: SheetFill::None, fill_color: None }
    }
}

impl SheetDrawing {
    pub fn new(id: &str, shape: SheetShape) -> SheetDrawing {
        SheetDrawing { id: id.to_string(), shape, width: None, dash: Dash::Solid, color: None, fill: SheetFill::None, fill_color: None, foreign: Foreign::new() }
    }

    /// The line of the drawing itself.
    pub fn pen(&self) -> Pen {
        Pen { width: self.width, dash: self.dash, color: self.color.clone() }
    }

    /// What it is, in a word or two.
    pub fn kind(&self) -> &'static str {
        match &self.shape {
            SheetShape::Line { .. } | SheetShape::Curve { .. } => "line",
            SheetShape::Rect { .. } => "rectangle",
            SheetShape::Circle { .. } => "circle",
            SheetShape::Arc { .. } => "arc",
            SheetShape::Box { .. } => "text box",
            SheetShape::Table(_) => "table",
            SheetShape::Picture { .. } => "picture",
        }
    }

    /// What to call it in a sentence: `a line`, `the text box "Inputs"`.
    pub fn name(&self) -> String {
        let text = self.words().iter().flat_map(|w| w.text.split_whitespace()).collect::<Vec<_>>().join(" ");
        let short: String = text.chars().take(40).collect();
        let kind = self.kind();
        match short.len() {
            0 if kind == "arc" => format!("an {kind}"),
            0 => format!("a {kind}"),
            n if n < text.len() => format!("the {kind} \"{}…\"", short.trim_end()),
            _ => format!("the {kind} \"{short}\""),
        }
    }

    /// Everything that is written in it.
    pub fn words(&self) -> Vec<&Words> {
        match &self.shape {
            SheetShape::Box { words, .. } => vec![words],
            SheetShape::Table(t) => t.cells.iter().filter(|c| c.span != [0, 0]).map(|c| &c.words).collect(),
            _ => Vec::new(),
        }
    }

    /// The box around it, without the width of its line: left, top, right, bottom.
    pub fn bounds(&self) -> [f64; 4] {
        match &self.shape {
            SheetShape::Line { pts, .. } => around(pts),
            SheetShape::Curve { .. } | SheetShape::Arc { .. } => around(&self.outline()),
            SheetShape::Rect { x, y, w, h, .. } | SheetShape::Box { x, y, w, h, .. } | SheetShape::Picture { x, y, w, h, .. } => {
                [x.min(x + w), y.min(y + h), x.max(x + w), y.max(y + h)]
            }
            SheetShape::Circle { cx, cy, r } => [cx - r, cy - r, cx + r, cy + r],
            SheetShape::Table(t) => [t.x, t.y, t.x + t.cols.iter().sum::<f64>(), t.y + t.rows.iter().sum::<f64>()],
        }
    }

    /// The shape as points, curves in short pieces.
    pub fn outline(&self) -> Vec<[f64; 2]> {
        let arc = |cx: f64, cy: f64, r: f64, a1: f64, a2: f64| {
            let sweep = sweep(a1, a2);
            let n = (sweep / 6.0).ceil().max(1.0) as usize;
            (0..=n).map(move |i| (a1 + sweep * i as f64 / n as f64).to_radians()).map(move |a| [cx + r * a.cos(), cy + r * a.sin()])
        };
        match &self.shape {
            SheetShape::Line { pts, .. } => pts.clone(),
            SheetShape::Curve { pts: [a, b, c, d] } => (0..=24)
                .map(|i| f64::from(i) / 24.0)
                .map(|t| {
                    let u = 1.0 - t;
                    [0, 1].map(|i| u * u * u * a[i] + 3.0 * u * u * t * b[i] + 3.0 * u * t * t * c[i] + t * t * t * d[i])
                })
                .collect(),
            SheetShape::Circle { cx, cy, r } => arc(*cx, *cy, *r, 0.0, 360.0).collect(),
            SheetShape::Arc { cx, cy, r, a1, a2 } => arc(*cx, *cy, *r, *a1, *a2).collect(),
            SheetShape::Rect { x, y, w, h, r } if corner(*w, *h, *r) > 0.0 => {
                let r = corner(*w, *h, *r);
                let corners = [(x + w - r, y + r, 270.0), (x + w - r, y + h - r, 0.0), (x + r, y + h - r, 90.0), (x + r, y + r, 180.0)];
                corners.into_iter().flat_map(|(cx, cy, from)| arc(cx, cy, r, from, from + 90.0)).collect()
            }
            _ => {
                let [l, t, r, b] = self.bounds();
                vec![[l, t], [r, t], [r, b], [l, b]]
            }
        }
    }
}

/// The radius the corners of a rectangle can have.
pub fn corner(w: f64, h: f64, r: f64) -> f64 {
    r.min(w.abs() / 2.0).min(h.abs() / 2.0).max(0.0)
}

/// How far an arc goes round, in degrees.
pub fn sweep(a1: f64, a2: f64) -> f64 {
    let s = (a2 - a1).rem_euclid(360.0);
    if s == 0.0 { 360.0 } else { s }
}

fn around(pts: &[[f64; 2]]) -> [f64; 4] {
    if pts.is_empty() {
        return [0.0; 4];
    }
    pts.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])
}

/// The lines that fill an area, cut off at its edge.
pub fn hatch(outline: &[[f64; 2]], fill: SheetFill) -> Vec<[[f64; 2]; 2]> {
    let (ways, pitch): (&[f64], f64) = match fill {
        SheetFill::Hatch => (&[1.0], HATCH_PITCH),
        SheetFill::HatchBack => (&[-1.0], HATCH_PITCH),
        SheetFill::HatchCross => (&[1.0, -1.0], HATCH_PITCH * std::f64::consts::SQRT_2),
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    for way in ways {
        // The lines are where x + way * y is a multiple of the pitch, all over the sheet.
        let value = |p: [f64; 2]| p[0] + way * p[1];
        let (lo, hi) = outline.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(value(*p)), hi.max(value(*p))));
        // A sheet has room for a few thousand of them; more is a damaged file.
        if !(lo.is_finite() && hi.is_finite()) || (hi - lo) / pitch > 5000.0 {
            continue;
        }
        for i in (lo / pitch).ceil() as i64..=(hi / pitch).floor() as i64 {
            let c = i as f64 * pitch;
            let mut cuts: Vec<[f64; 2]> = Vec::new();
            for (j, a) in outline.iter().enumerate() {
                let b = outline[(j + 1) % outline.len()];
                let (va, vb) = (value(*a) - c, value(b) - c);
                if (va < 0.0) != (vb < 0.0) {
                    let t = va / (va - vb);
                    cuts.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
                }
            }
            cuts.sort_by(|p, q| p[0].total_cmp(&q[0]));
            out.extend(cuts.as_chunks::<2>().0.iter().filter(|[a, b]| b[0] - a[0] > 1e-6));
        }
    }
    out
}

/// Widths of the letters from the space to `~` in parts of 1/21 of the height KiCad gives: those of
/// KiCad's own font, so that a text is wrapped where KiCad wraps it. The fonts used here are not wider.
const WIDTHS: [u8; 95] = [
    16, 10, 16, 21, 20, 24, 26, 10, 14, 14, 16, 26, 10, 26, 10, 22, 20, 20, 20, 20, 20, 20, 20, 20, 20, 20, 10, 10, 26, 26, 26, 18, 27, 18, 21, 21, 21, 19, 18,
    21, 22, 10, 16, 21, 17, 24, 22, 22, 21, 22, 21, 20, 16, 22, 18, 24, 20, 18, 20, 14, 14, 14, 12, 16, 8, 19, 19, 18, 19, 18, 12, 19, 19, 10, 10, 17, 11, 28, 19,
    19, 19, 19, 13, 17, 12, 19, 16, 22, 17, 16, 17, 14, 20, 14, 15,
];

fn letter(c: char) -> f64 {
    f64::from(WIDTHS.get((c as usize).wrapping_sub(0x20)).copied().unwrap_or(21)) / 21.0
}

impl Words {
    pub fn margins(&self) -> [f64; 4] {
        self.margins.unwrap_or([self.size / TEXT_SCALE * 0.75 + LINE / 2.0; 4])
    }

    /// The lines of the text in a frame of this size. A word that is too long stays whole.
    pub fn lines(&self, w: f64, h: f64) -> Vec<String> {
        let [left, top, right, bottom] = self.margins();
        let room = (if self.rot == 0 { w - left - right } else { h - top - bottom }) / (self.size / TEXT_SCALE).max(1e-6);
        let mut out = Vec::new();
        for paragraph in self.text.split('\n') {
            let (mut line, mut used) = (String::new(), 0.0);
            for word in paragraph.split_inclusive(' ') {
                let width: f64 = word.trim_end().chars().map(letter).sum();
                if !line.trim().is_empty() && used + width > room {
                    out.push(line.trim_end().to_string());
                    (line, used) = (String::new(), 0.0);
                }
                line.push_str(word);
                used += word.chars().map(letter).sum::<f64>();
            }
            out.push(line.trim_end().to_string());
        }
        out
    }
}

/// A line of a table: from, to, and whether it is one between the cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableLine {
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub inner: bool,
}

impl Table {
    /// Where a cell is: x, y, width, height. `None` for one that another covers.
    pub fn frame(&self, cell: usize) -> Option<[f64; 4]> {
        let n = self.cols.len().max(1);
        let (row, col) = (cell / n, cell % n);
        let [wide, high] = self.cells.get(cell)?.span;
        if wide == 0 || high == 0 || row >= self.rows.len() {
            return None;
        }
        let sum = |list: &[f64], from: usize, to: usize| list[from.min(list.len())..to.min(list.len())].iter().sum::<f64>();
        Some([
            self.x + sum(&self.cols, 0, col),
            self.y + sum(&self.rows, 0, row),
            sum(&self.cols, col, col.saturating_add(wide)),
            sum(&self.rows, row, row.saturating_add(high)),
        ])
    }

    /// The cell that shows at a row and a column.
    fn shown(&self, row: usize, col: usize) -> usize {
        let n = self.cols.len();
        for r in (0..=row).rev() {
            for c in (0..=col).rev() {
                if let Some([wide, high]) = self.cells.get(r * n + c).map(|x| x.span) {
                    if wide > 0 && high > 0 && r.saturating_add(high) > row && c.saturating_add(wide) > col {
                        return r * n + c;
                    }
                }
            }
        }
        row * n + col
    }

    /// The lines to draw: between two cells that differ, and around the table.
    pub fn lines(&self) -> Vec<TableLine> {
        let (nc, nr) = (self.cols.len(), self.rows.len());
        let along = |start: f64, list: &[f64]| list.iter().fold(vec![start], |mut v, d| { v.push(v[v.len() - 1] + d); v });
        let (xs, ys) = (along(self.x, &self.cols), along(self.y, &self.rows));
        let mut out: Vec<TableLine> = Vec::new();
        // Pieces in a row are one line, so that its dashes go on.
        let mut add = |from: [f64; 2], to: [f64; 2], inner: bool| match out.last_mut() {
            Some(l) if l.inner == inner && l.to == from && ((l.from[0] == from[0]) == (from[0] == to[0])) => l.to = to,
            _ => out.push(TableLine { from, to, inner }),
        };
        for (r, &y) in ys.iter().enumerate().take(nr).skip(1) {
            let header = r == 1 && self.header;
            if !header && !self.row_lines {
                continue;
            }
            for c in 0..nc {
                if self.shown(r - 1, c) != self.shown(r, c) {
                    add([xs[c], y], [xs[c + 1], y], !header);
                }
            }
        }
        if self.col_lines {
            for (c, &x) in xs.iter().enumerate().take(nc).skip(1) {
                for r in 0..nr {
                    if self.shown(r, c - 1) != self.shown(r, c) {
                        add([x, ys[r]], [x, ys[r + 1]], !(r == 0 && self.header));
                    }
                }
            }
        }
        if self.border && nc > 0 && nr > 0 {
            let [l, t, r, b] = [xs[0], ys[0], xs[nc], ys[nr]];
            for (from, to) in [([l, t], [r, t]), ([r, t], [r, b]), ([r, b], [l, b]), ([l, b], [l, t])] {
                out.push(TableLine { from, to, inner: false });
            }
        }
        out
    }
}

/// `#rrggbb` or `#rrggbbaa` as red, green, blue and alpha. `None` for anything else.
pub fn color(text: &str) -> Option<[u8; 4]> {
    let digits = text.strip_prefix('#').filter(|d| matches!(d.len(), 6 | 8) && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let part = |i: usize| digits.get(2 * i..2 * i + 2).map_or(Some(255), |d| u8::from_str_radix(d, 16).ok());
    Some([part(0)?, part(1)?, part(2)?, part(3)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Words {
        // 1.27 mm in KiCad, in a box 30.48 mm wide with its usual margins.
        Words { text: text.into(), size: 6.9, margins: Some([3.75; 4]), ..Default::default() }
    }

    #[test]
    fn text_is_wrapped_where_kicad_wraps_it() {
        // As `kicad-cli sch export svg` has it, KiCad 10.
        let lines = words("This text is wrapped at the edge of its box, on several lines.\n\nA second paragraph.").lines(120.0, 70.0);
        assert_eq!(lines, ["This text is wrapped at the", "edge of its box, on several", "lines.", "", "A second paragraph."]);
        assert_eq!(words("Unbreakablewordthatistoolongforitsbox and more").lines(60.0, 70.0), ["Unbreakablewordthatistoolongforitsbox", "and more"]);
        // Upward, the height counts.
        assert_eq!(Words { rot: 270, ..words("one two three") }.lines(200.0, 50.0), ["one two", "three"]);
        assert_eq!(words("").lines(10.0, 10.0), [""]);
    }

    #[test]
    fn hatching_stays_inside_and_lines_up_over_the_sheet() {
        let square = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]];
        let lines = hatch(&square, SheetFill::Hatch);
        assert_eq!(lines, [[[0.0, 20.0], [20.0, 0.0]], [[10.0, 30.0], [40.0, 0.0]], [[30.0, 30.0], [40.0, 20.0]]]);
        assert!(hatch(&square, SheetFill::HatchBack).iter().all(|[a, b]| a[1] < b[1]));
        assert_eq!((hatch(&square, SheetFill::Solid).len(), hatch(&[], SheetFill::Hatch).len()), (0, 0));
        assert!(hatch(&[[0.0, 0.0], [1e12, 0.0], [0.0, 1e12]], SheetFill::HatchCross).is_empty());
    }

    #[test]
    fn a_table_has_no_line_inside_a_cell_that_is_over_several() {
        let mut t = Table { cols: vec![10.0, 10.0, 10.0], rows: vec![5.0, 5.0], cells: vec![Cell::default(); 6], row_lines: true, col_lines: true, ..Default::default() };
        t.cells[0].span = [2, 1];
        t.cells[1].span = [0, 0];
        assert_eq!((t.frame(0), t.frame(1), t.frame(5), t.frame(6)), (Some([0.0, 0.0, 20.0, 5.0]), None, Some([20.0, 5.0, 10.0, 5.0]), None));
        let line = |from, to, inner| TableLine { from, to, inner };
        assert_eq!(t.lines(), [line([0.0, 5.0], [30.0, 5.0], true), line([10.0, 5.0], [10.0, 10.0], true), line([20.0, 0.0], [20.0, 10.0], true)]);
        (t.header, t.border) = (true, true);
        assert_eq!(t.lines()[..4], [line([0.0, 5.0], [30.0, 5.0], false), line([10.0, 5.0], [10.0, 10.0], true), line([20.0, 0.0], [20.0, 5.0], false), line([20.0, 5.0], [20.0, 10.0], true)]);
        assert_eq!(t.lines().len(), 8);
        // A damaged file: fewer cells than rows and columns, and a span past the edge.
        t.cells.truncate(1);
        t.cells[0].span = [usize::MAX, usize::MAX];
        assert_eq!(t.frame(0), Some([0.0, 0.0, 30.0, 10.0]));
        t.lines();
    }

    #[test]
    fn colours_are_read_strictly() {
        assert_eq!(color("#C20000"), Some([194, 0, 0, 255]));
        assert_eq!(color("#00783c80"), Some([0, 120, 60, 128]));
        for bad in ["red", "#fff", "#12345g", "#1234567", "url(#a)", "#é1234"] {
            assert_eq!(color(bad), None, "{bad}");
        }
    }
}

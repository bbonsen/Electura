//! The drawings on a sheet, and its notes. `ui/src/drawings.js` draws the same on screen.

use crate::shape::{arc, circle, polyline, rect, Anchor, Color, Drawing, Image, Point, Seg, Shape};
use crate::sheet::{rounded, Palette};
use electura_core::drawing::{color, corner, hatch, Align, Dash, Pen, SheetDrawing, SheetFill, SheetShape, Words, HATCH_ALPHA, HATCH_WIDTH, LINE, LINE_PITCH};
use electura_core::{Sheet, Text};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The pictures that can be drawn, by their names in the project.
pub type Images = BTreeMap<String, Arc<Image>>;

/// Size of the notice in place of a picture that cannot be drawn.
const NOTICE: f64 = 5.0;

/// A colour of the file on white paper, or `usual`. In black and white there is only black.
fn own(text: &Option<String>, usual: Color, c: &Palette) -> Color {
    match text.as_deref().and_then(color) {
        Some([r, g, b, a]) if !c.mono() => Color(r, g, b).tint(f64::from(a) / 255.0),
        _ => usual,
    }
}

/// How a text is written.
struct Looks<'a> {
    size: f64,
    align: Align,
    valign: Align,
    up: bool,
    bold: bool,
    italic: bool,
    color: &'a Option<String>,
    /// From one line to the next.
    pitch: f64,
}

/// Lines of text at a point, which is at their start, middle or end in both directions.
fn write(d: &mut Drawing, at: Point, lines: &[String], l: &Looks, c: &Palette) {
    let rest = l.pitch * l.size * (lines.len() as f64 - 1.0);
    // From the point to the baseline of the first line.
    let first = match l.valign {
        Align::Start => 0.76 * l.size,
        Align::Middle => 0.33 * l.size - rest / 2.0,
        Align::End => -0.1 * l.size - rest,
    };
    let anchor = match l.align {
        Align::Start => Anchor::Start,
        Align::Middle => Anchor::Middle,
        Align::End => Anchor::End,
    };
    for (i, line) in lines.iter().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
        let drop = first + i as f64 * l.pitch * l.size;
        let at = if l.up { [at[0] + drop, at[1]] } else { [at[0], at[1] + drop] };
        d.0.push(Shape::Text { at, text: line.clone(), size: l.size, anchor, bold: l.bold, italic: l.italic, up: l.up, color: own(l.color, c.note, c) });
    }
}

pub fn note(d: &mut Drawing, t: &Text, c: &Palette) {
    let lines: Vec<String> = t.text.split('\n').map(String::from).collect();
    let pitch = t.line_height.unwrap_or(Text::LINE_HEIGHT);
    write(d, [t.x, t.y], &lines, &Looks { size: t.size, align: t.align, valign: t.valign, up: upward(t.rot), bold: t.bold, italic: t.italic, color: &t.color, pitch }, c);
}

fn upward(rot: i32) -> bool {
    rot.rem_euclid(180) == 90
}

/// Text in a frame, wrapped at its edge.
fn words(d: &mut Drawing, w: &Words, [x, y, wide, high]: [f64; 4], c: &Palette) {
    let [left, top, right, bottom] = w.margins();
    let (l, t, r, b) = (x + left, y + top, x + wide - right, y + high - bottom);
    let up = upward(w.rot);
    let place = |a: Align, from: f64, to: f64| match a {
        Align::Start => from,
        Align::Middle => (from + to) / 2.0,
        Align::End => to,
    };
    // Upward, a line starts at the bottom and the first line is at the left.
    let at = if up { [place(w.valign, l, r), place(w.align, b, t)] } else { [place(w.align, l, r), place(w.valign, t, b)] };
    let looks = Looks { size: w.size, align: w.align, valign: w.valign, up, bold: w.bold, italic: w.italic, color: &w.color, pitch: LINE_PITCH };
    write(d, at, &w.lines(wide, high), &looks, c);
}

/// Width, colour and dashes of a line. `None`: no line.
fn line(pen: &Pen, c: &Palette) -> Option<(Color, f64, Dash)> {
    let width = pen.width.unwrap_or(LINE);
    (width > 0.0).then(|| (own(&pen.color, c.note, c), width, pen.dash))
}

fn stroke(d: &mut Drawing, segs: Vec<Seg>, pen: &Pen, c: &Palette) {
    if let Some((color, width, dash)) = line(pen, c) {
        d.0.push(Shape::Path { segs, fill: None, stroke: Some((color, width)), dash: dash.pattern(width) });
    }
}

fn outline(shape: &SheetShape) -> Vec<Seg> {
    match shape {
        SheetShape::Line { pts, closed } => polyline(pts, *closed),
        SheetShape::Curve { pts: [a, b, e, f] } => vec![Seg::Move(*a), Seg::Curve(*b, *e, *f)],
        SheetShape::Rect { x, y, w, h, r } if corner(*w, *h, *r) > 0.0 => rounded(*x, *y, *w, *h, corner(*w, *h, *r)),
        SheetShape::Rect { x, y, w, h, .. } | SheetShape::Box { x, y, w, h, .. } | SheetShape::Picture { x, y, w, h, .. } => rect(*x, *y, *w, *h),
        SheetShape::Circle { cx, cy, r } => circle(*cx, *cy, *r),
        SheetShape::Arc { cx, cy, r, a1, a2 } => arc(*cx, *cy, *r, *a1, *a2),
        SheetShape::Table(_) => Vec::new(),
    }
}

/// An area in a colour that goes behind every line, as KiCad draws it.
fn behind(d: &mut Drawing, segs: Vec<Seg>, fill: SheetFill, color: &Option<String>, c: &Palette) {
    let fill = match fill {
        SheetFill::Body => c.body,
        // Paper in black and white keeps what is written on a coloured area legible.
        SheetFill::Solid if color.is_some() => own(color, Color::WHITE, c),
        _ => return,
    };
    d.path(segs, Some(fill), None);
}

/// An area in the colour of its line, or hatched in it.
fn in_front(d: &mut Drawing, segs: Vec<Seg>, points: &[Point], fill: SheetFill, color: &Option<String>, pen: &Pen, c: &Palette) {
    let ink = own(&pen.color, c.note, c);
    if fill == SheetFill::Solid && color.is_none() {
        d.path(segs, Some(ink), None);
    }
    for [a, b] in hatch(points, fill) {
        d.line(&[a, b], ink.tint(HATCH_ALPHA), HATCH_WIDTH);
    }
}

fn cells(t: &electura_core::drawing::Table) -> impl Iterator<Item = (&electura_core::drawing::Cell, [f64; 4])> {
    t.cells.iter().enumerate().filter_map(|(i, c)| t.frame(i).map(|f| (c, f)))
}

/// Everything that is behind the circuit: the pictures, then areas, then lines and text.
pub fn draw(d: &mut Drawing, sheet: &Sheet, images: &Images, c: &Palette) {
    for s in &sheet.drawings {
        let SheetShape::Picture { x, y, w, h, picture } = &s.shape else { continue };
        match images.get(picture) {
            Some(image) => d.0.push(Shape::Picture { frame: [*x, *y, *w, *h], image: image.clone() }),
            None => {
                stroke(d, rect(*x, *y, *w, *h), &Pen::default(), c);
                let looks = Looks { size: NOTICE, align: Align::Middle, valign: Align::Middle, up: false, bold: false, italic: false, color: &None, pitch: 1.0 };
                write(d, [x + w / 2.0, y + h / 2.0], &["picture missing".to_string()], &looks, c);
            }
        }
    }
    let drawn = || sheet.drawings.iter().filter(|s| !matches!(s.shape, SheetShape::Picture { .. }));
    for s in drawn() {
        if let SheetShape::Table(t) = &s.shape {
            for (cell, [x, y, w, h]) in cells(t) {
                behind(d, rect(x, y, w, h), cell.fill, &cell.fill_color, c);
            }
        } else {
            behind(d, outline(&s.shape), s.fill, &s.fill_color, c);
        }
    }
    for s in drawn() {
        front(d, s, c);
    }
}

fn front(d: &mut Drawing, s: &SheetDrawing, c: &Palette) {
    let pen = s.pen();
    if let SheetShape::Table(t) = &s.shape {
        for (cell, [x, y, w, h]) in cells(t) {
            in_front(d, rect(x, y, w, h), &[[x, y], [x + w, y], [x + w, y + h], [x, y + h]], cell.fill, &cell.fill_color, &pen, c);
        }
        for l in t.lines() {
            stroke(d, polyline(&[l.from, l.to], false), if l.inner { t.inner.as_ref().unwrap_or(&pen) } else { &pen }, c);
        }
        cells(t).for_each(|(cell, frame)| words(d, &cell.words, frame, c));
        return;
    }
    in_front(d, outline(&s.shape), &s.outline(), s.fill, &s.fill_color, &pen, c);
    stroke(d, outline(&s.shape), &pen, c);
    if let SheetShape::Box { x, y, w, h, words: text } = &s.shape {
        words(d, text, [*x, *y, *w, *h], c);
    }
}

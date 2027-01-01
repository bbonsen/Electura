//! Drawings on a sheet, both ways: lines, shapes, text boxes, tables, pictures and notes.
//!
//! What an item says and Electura does not use (a font, a link, a lock) is kept in its `foreign` field
//! as the part of KiCad's own text that is left over, and is put back into the item on export.

use super::export::Page;
use crate::kept::{self, Foreign, KICAD};
use crate::util::{atom, node, num, nums, quadrant, string, units_to_mm, yes_no};

use electura_core::drawing::{color, Align, Cell, Dash, Pen, SheetDrawing, SheetFill, SheetShape, Table, Words, TEXT_SCALE};
use electura_core::picture::{Picture, MAX_BYTES, MAX_TOTAL};
use electura_core::sexpr::Sexpr;
use electura_core::base64::{decode, encode};
use electura_core::{Text, MM_PER_UNIT};
use std::collections::BTreeMap;

type Pictures = BTreeMap<String, Picture>;

/// Tags of a sheet's items that are drawings.
pub(super) fn is_drawing(tag: &str) -> bool {
    matches!(tag, "polyline" | "rectangle" | "circle" | "arc" | "bezier" | "text_box" | "table" | "image")
}

// Numbers ---------------------------------------------------------------------------------------

fn rounded(v: f64, digits: i32) -> f64 {
    let p = 10f64.powi(digits);
    (v * p).round() / p + 0.0
}

/// Millimetres in schematic units, fine enough to give the same millimetres again.
fn units(mm: f64) -> f64 {
    rounded(mm / MM_PER_UNIT, 4)
}

/// The size of a text, in no more digits than it takes to give KiCad's again.
fn size_from_kicad(mm: f64) -> f64 {
    let exact = mm / MM_PER_UNIT * TEXT_SCALE;
    (1..4).map(|d| rounded(exact, d)).find(|s| (size_to_kicad(*s) - mm).abs() < 1e-9).unwrap_or(rounded(exact, 5))
}

fn size_to_kicad(size: f64) -> f64 {
    units_to_mm(size / TEXT_SCALE)
}

fn point(item: &Sexpr, tag: &str) -> Option<[f64; 2]> {
    let n = item.child(tag)?;
    Some([units(n.arg_f64(0)?), units(n.arg_f64(1)?)])
}

// Looks -----------------------------------------------------------------------------------------

/// `(color r g b a)`, the last one from 0 to 1. Nothing at all is KiCad's way to say: the usual one.
fn color_from_kicad(parent: &Sexpr) -> Option<String> {
    let c = parent.child("color")?;
    let part = |i: usize| c.arg_f64(i).unwrap_or(0.0).clamp(0.0, 255.0).round() as u8;
    let alpha = (c.arg_f64(3).unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
    let (r, g, b) = (part(0), part(1), part(2));
    match alpha {
        0 if (r, g, b) == (0, 0, 0) => None,
        255 => Some(format!("#{r:02x}{g:02x}{b:02x}")),
        _ => Some(format!("#{r:02x}{g:02x}{b:02x}{alpha:02x}")),
    }
}

fn color_to_kicad(text: &Option<String>) -> Option<Sexpr> {
    let [r, g, b, a] = color(text.as_deref()?)?;
    Some(nums("color", &[f64::from(r), f64::from(g), f64::from(b), rounded(f64::from(a) / 255.0, 2)]))
}

const DASHES: [(Dash, &str); 4] = [(Dash::Dash, "dash"), (Dash::Dot, "dot"), (Dash::DashDot, "dash_dot"), (Dash::DashDotDot, "dash_dot_dot")];
const FILLS: [(SheetFill, &str); 5] =
    [(SheetFill::Body, "background"), (SheetFill::Solid, "outline"), (SheetFill::Hatch, "hatch"), (SheetFill::HatchBack, "reverse_hatch"), (SheetFill::HatchCross, "cross_hatch")];

fn pen_from_kicad(parent: &Sexpr) -> Pen {
    let Some(stroke) = parent.child("stroke") else { return Pen::default() };
    let width = match stroke.child_f64("width").unwrap_or(0.0) {
        0.0 => None,
        w if w < 0.0 => Some(0.0),
        w => Some(units(w)),
    };
    let kind = stroke.child_text("type");
    Pen { width, dash: DASHES.iter().find(|d| Some(d.1) == kind).map(|d| d.0).unwrap_or_default(), color: color_from_kicad(stroke) }
}

fn pen_to_kicad(pen: &Pen) -> Sexpr {
    let width = match pen.width {
        None => 0.0,
        Some(w) if w <= 0.0 => -0.0001,
        Some(w) => units_to_mm(w).max(0.0001),
    };
    let kind = DASHES.iter().find(|d| d.0 == pen.dash).map_or("default", |d| d.1);
    let mut items = vec![num_node("width", width), node("type", vec![atom(kind)])];
    items.extend(color_to_kicad(&pen.color));
    node("stroke", items)
}

fn num_node(tag: &str, v: f64) -> Sexpr {
    node(tag, vec![num(v)])
}

fn fill_from_kicad(parent: &Sexpr) -> (SheetFill, Option<String>) {
    let Some(fill) = parent.child("fill") else { return Default::default() };
    match fill.child_text("type") {
        Some("color") => color_from_kicad(fill).map_or_else(Default::default, |c| (SheetFill::Solid, Some(c))),
        Some(kind) => {
            let found = FILLS.iter().find(|f| f.1 == kind).map(|f| f.0).unwrap_or_default();
            // Only hatching has a colour besides the kind, and KiCad draws it in that of the line.
            (found, if matches!(found, SheetFill::Hatch | SheetFill::HatchBack | SheetFill::HatchCross) { color_from_kicad(fill) } else { None })
        }
        None => Default::default(),
    }
}

fn fill_to_kicad(fill: SheetFill, own: &Option<String>) -> Sexpr {
    let own = color_to_kicad(own).filter(|_| !matches!(fill, SheetFill::None | SheetFill::Body));
    let kind = if fill == SheetFill::Solid && own.is_some() { "color" } else { FILLS.iter().find(|f| f.0 == fill).map_or("none", |f| f.1) };
    let mut items = vec![node("type", vec![atom(kind)])];
    items.extend(own);
    node("fill", items)
}

/// How a text is written: size, bold, italic, colour, and how it is lined up.
struct Looks {
    size: f64,
    bold: bool,
    italic: bool,
    color: Option<String>,
    align: Align,
    valign: Align,
    rot: i32,
}

/// `(bold yes)`, or the bare word of older files.
fn flag(item: &Sexpr, name: &str) -> bool {
    item.has_flag(name) || item.child_text(name) == Some("yes")
}

fn looks_from_kicad(item: &Sexpr) -> Looks {
    let effects = item.child("effects");
    let font = effects.and_then(|e| e.child("font"));
    let justify = |word: &str| effects.and_then(|e| e.child("justify")).is_some_and(|j| j.has_flag(word));
    let place = |first: &str, last: &str| if justify(first) { Align::Start } else if justify(last) { Align::End } else { Align::Middle };
    let mm = font.and_then(|f| f.child("size")).and_then(|s| s.arg_f64(0)).filter(|s| *s > 0.0).unwrap_or(1.27);
    // KiCad never writes upside down or downward.
    let turned = quadrant(item.child("at").and_then(|a| a.arg_f64(2)).unwrap_or(0.0)) % 180 == 90;
    Looks {
        size: size_from_kicad(mm),
        bold: font.is_some_and(|f| flag(f, "bold")),
        italic: font.is_some_and(|f| flag(f, "italic")),
        color: font.and_then(color_from_kicad),
        align: place("left", "right"),
        valign: place("top", "bottom"),
        rot: if turned { 270 } else { 0 },
    }
}

fn looks_to_kicad(l: &Looks) -> Sexpr {
    let size = size_to_kicad(l.size);
    let mut font = vec![nums("size", &[size, size])];
    font.extend(l.bold.then(|| yes_no("bold", true)));
    font.extend(l.italic.then(|| yes_no("italic", true)));
    font.extend(color_to_kicad(&l.color));
    let mut items = vec![node("font", font)];
    let word = |a: Align, first, last| match a {
        Align::Start => Some(atom(first)),
        Align::Middle => None,
        Align::End => Some(atom(last)),
    };
    let words: Vec<Sexpr> = word(l.align, "left", "right").into_iter().chain(word(l.valign, "top", "bottom")).collect();
    if !words.is_empty() {
        items.push(node("justify", words));
    }
    node("effects", items)
}

/// KiCad's angle of a text.
fn angle(rot: i32) -> f64 {
    if rot.rem_euclid(180) == 90 { 90.0 } else { 0.0 }
}

// What is left over -----------------------------------------------------------------------------

/// The parts of KiCad's item that the one Electura writes for it does not have.
fn left_over(item: &Sexpr, ours: &Sexpr) -> Vec<Sexpr> {
    let mut out = Vec::new();
    for part in item.args() {
        let Some(tag) = part.tag() else { continue };
        let usual = matches!(tag, "uuid" | "cells" | "data" | "color") || matches!(part.args(), [Sexpr::Atom(a)] if a == "no");
        match ours.child(tag) {
            _ if usual => {}
            None => out.push(part.clone()),
            Some(other) => {
                let inner = left_over(part, other);
                if !inner.is_empty() {
                    out.push(node(tag, inner));
                }
            }
        }
    }
    out
}

fn keep(item: &Sexpr, ours: &Sexpr) -> Foreign {
    let mut foreign = Foreign::new();
    let mut rest = left_over(item, ours);
    // This one Electura always writes, so it does not show as left over.
    rest.extend(item.child("exclude_from_sim").filter(|e| e.has_flag("yes")).cloned());
    kept::write(&mut foreign, KICAD, &rest);
    foreign
}

/// Put back what was left over.
fn with_kept(ours: Sexpr, foreign: &Foreign) -> Sexpr {
    fn merge(into: &mut Vec<Sexpr>, part: Sexpr) {
        let same = part.tag().and_then(|tag| into.iter_mut().find(|i| i.tag() == Some(tag)));
        match same {
            Some(there) if part.args().iter().any(|a| matches!(a, Sexpr::List(_))) => {
                let mut items = there.items().to_vec();
                part.args().iter().for_each(|a| merge(&mut items, a.clone()));
                *there = Sexpr::List(items);
            }
            Some(there) => *there = part,
            None => into.push(part),
        }
    }
    let kept = kept::read(foreign, KICAD);
    if kept.is_empty() {
        return ours;
    }
    let mut items = ours.items().to_vec();
    kept.into_iter().filter(|k| k.tag().is_some()).for_each(|k| merge(&mut items, k));
    Sexpr::List(items)
}

// Notes -----------------------------------------------------------------------------------------

/// From one line to the next in a KiCad text, in heights of ours.
const KICAD_LINES: f64 = electura_core::drawing::LINE_PITCH;

/// `(text "…" (at x y angle) (effects …))`; the id is left to the caller.
pub(super) fn text_from_kicad(item: &Sexpr) -> Option<Text> {
    let text = item.arg_text(0)?.to_string();
    let [x, y] = point(item, "at")?;
    let l = looks_from_kicad(item);
    let line_height = text.contains('\n').then_some(KICAD_LINES);
    let mut t = Text { text, x, y, size: l.size, rot: l.rot, align: l.align, valign: l.valign, bold: l.bold, italic: l.italic, color: l.color, line_height, ..Default::default() };
    t.foreign = keep(item, &text_to_kicad(&t, &Page::as_it_is(), ""));
    Some(t)
}

pub(super) fn text_to_kicad(t: &Text, page: &Page, uuid: &str) -> Sexpr {
    let looks = Looks { size: t.size, bold: t.bold, italic: t.italic, color: t.color.clone(), align: t.align, valign: t.valign, rot: t.rot };
    let items = vec![
        string(&t.text),
        yes_no("exclude_from_sim", false),
        nums("at", &[page.x(t.x), page.y(t.y), angle(t.rot)]),
        looks_to_kicad(&looks),
        node("uuid", vec![string(uuid)]),
    ];
    with_kept(node("text", items), &t.foreign)
}

// Drawings --------------------------------------------------------------------------------------

/// The drawings an item becomes, without ids: one, or the cells of a table that is turned. An error
/// says why there is none. Pictures are added to `pictures`.
pub(super) fn drawing_from_kicad(item: &Sexpr, pictures: &mut Pictures) -> Result<Vec<SheetDrawing>, String> {
    let bad = || "it cannot be read".to_string();
    let shape = match item.tag() {
        Some("polyline") => {
            let mut pts = xy_list(item);
            let closed = pts.len() > 3 && pts.first() == pts.last();
            if closed {
                pts.pop();
            }
            (pts.len() > 1).then_some(SheetShape::Line { pts, closed })
        }
        Some("bezier") => xy_list(item).try_into().ok().map(|pts| SheetShape::Curve { pts }),
        Some("rectangle") => point(item, "start").zip(point(item, "end")).map(|(a, b)| {
            let [x, y, w, h] = frame(a, [rounded(b[0] - a[0], 4), rounded(b[1] - a[1], 4)]);
            SheetShape::Rect { x, y, w, h, r: units(item.child_f64("radius").unwrap_or(0.0)) }
        }),
        Some("circle") => point(item, "center").zip(item.child_f64("radius")).map(|(c, r)| SheetShape::Circle { cx: c[0], cy: c[1], r: units(r) }),
        Some("arc") => point(item, "start").zip(point(item, "mid")).zip(point(item, "end")).map(|((a, m), b)| arc(a, m, b)),
        Some("text_box") => box_frame(item).map(|[x, y, w, h]| SheetShape::Box { x, y, w, h, words: words_from_kicad(item) }),
        Some("table") => {
            let (table, turned) = table_from_kicad(item).ok_or_else(bad)?;
            if turned {
                return Ok(cells_as_boxes(item, &table));
            }
            Some(SheetShape::Table(table))
        }
        Some("image") => Some(picture_from_kicad(item, pictures)?),
        _ => None,
    };
    let mut d = SheetDrawing::new("", shape.ok_or_else(bad)?);
    let pen = match &d.shape {
        SheetShape::Table(_) => item.child("border").map(pen_from_kicad).unwrap_or_default(),
        _ => pen_from_kicad(item),
    };
    (d.width, d.dash, d.color) = (pen.width, pen.dash, pen.color);
    (d.fill, d.fill_color) = fill_from_kicad(item);
    d.foreign = keep(item, &drawing_to_kicad(&d, &Page::as_it_is(), pictures, &|_| String::new()).ok_or_else(bad)?);
    Ok(vec![d])
}

fn xy_list(item: &Sexpr) -> Vec<[f64; 2]> {
    let Some(pts) = item.child("pts") else { return Vec::new() };
    pts.children("xy").filter_map(|p| Some([units(p.arg_f64(0)?), units(p.arg_f64(1)?)])).collect()
}

/// x, y, width and height of a box that may be given from any corner.
fn frame(at: [f64; 2], size: [f64; 2]) -> [f64; 4] {
    let low = |at: f64, size: f64| if size < 0.0 { rounded(at + size, 4) } else { at };
    [low(at[0], size[0]), low(at[1], size[1]), size[0].abs(), size[1].abs()]
}

fn box_frame(item: &Sexpr) -> Option<[f64; 4]> {
    Some(frame(point(item, "at")?, point(item, "size")?))
}

/// An arc through three points; a line when they are on one.
fn arc(a: [f64; 2], m: [f64; 2], b: [f64; 2]) -> SheetShape {
    let (p, q) = ([m[0] - a[0], m[1] - a[1]], [b[0] - a[0], b[1] - a[1]]);
    let cross = p[0] * q[1] - p[1] * q[0];
    let (pp, qq) = (p[0] * p[0] + p[1] * p[1], q[0] * q[0] + q[1] * q[1]);
    if cross.abs() < 1e-6 * (pp * qq).sqrt().max(1e-9) {
        return SheetShape::Line { pts: vec![a, b], closed: false };
    }
    let centre = [a[0] + (q[1] * pp - p[1] * qq) / (2.0 * cross), a[1] + (p[0] * qq - q[0] * pp) / (2.0 * cross)];
    let at = |p: [f64; 2]| rounded((p[1] - centre[1]).atan2(p[0] - centre[0]).to_degrees().rem_euclid(360.0), 6);
    // With y down, a turn to the right is one clockwise on screen.
    let (from, to) = if cross > 0.0 { (a, b) } else { (b, a) };
    let r = (a[0] - centre[0]).hypot(a[1] - centre[1]);
    SheetShape::Arc { cx: rounded(centre[0], 6), cy: rounded(centre[1], 6), r: rounded(r, 6), a1: at(from), a2: at(to) }
}

fn words_from_kicad(item: &Sexpr) -> Words {
    let l = looks_from_kicad(item);
    let margins = item.child("margins").and_then(|m| Some([m.arg_f64(0)?, m.arg_f64(1)?, m.arg_f64(2)?, m.arg_f64(3)?].map(units)));
    Words { text: item.arg_text(0).unwrap_or("").to_string(), size: l.size, align: l.align, valign: l.valign, rot: l.rot, bold: l.bold, italic: l.italic, color: l.color, margins, foreign: Foreign::new() }
}

/// What a text box and a cell have in common: text, place, size, margins.
fn words_to_kicad(w: &Words, [x, y, wide, high]: [f64; 4], page: &Page) -> Vec<Sexpr> {
    vec![
        string(&w.text),
        yes_no("exclude_from_sim", false),
        nums("at", &[page.x(x), page.y(y), angle(w.rot)]),
        nums("size", &[units_to_mm(wide), units_to_mm(high)]),
        nums("margins", &w.margins().map(units_to_mm)),
    ]
}

fn looks_of(w: &Words) -> Looks {
    Looks { size: w.size, bold: w.bold, italic: w.italic, color: w.color.clone(), align: w.align, valign: w.valign, rot: w.rot }
}

fn table_from_kicad(item: &Sexpr) -> Option<(Table, bool)> {
    let list = |tag: &str| -> Vec<f64> { item.child(tag).map(|n| n.args().iter().filter_map(|a| a.as_f64().map(units)).collect()).unwrap_or_default() };
    let (cols, rows) = (list("column_widths"), list("row_heights"));
    let cells: Vec<&Sexpr> = item.child("cells")?.children("table_cell").collect();
    if cols.is_empty() || rows.is_empty() || cells.len() != cols.len() * rows.len() {
        return None;
    }
    let [x, y] = point(cells[0], "at")?;
    let yes = |part: &str, name: &str| item.child(part).is_some_and(|p| flag(p, name));
    let (outer, inner) = (item.child("border").map(pen_from_kicad).unwrap_or_default(), item.child("separators").map(pen_from_kicad).unwrap_or_default());
    let mut table = Table {
        x,
        y,
        cols,
        rows,
        cells: Vec::with_capacity(cells.len()),
        border: yes("border", "external"),
        header: yes("border", "header"),
        row_lines: yes("separators", "rows"),
        col_lines: yes("separators", "cols"),
        inner: (inner != outer).then_some(inner),
    };
    for c in &cells {
        let span = c.child("span").map_or([1, 1], |s| [s.arg_f64(0).unwrap_or(1.0) as usize, s.arg_f64(1).unwrap_or(1.0) as usize]);
        let (fill, fill_color) = fill_from_kicad(c);
        let mut cell = Cell { words: words_from_kicad(c), span, fill, fill_color };
        cell.words.foreign = keep(c, &cell_to_kicad(&cell, [0.0; 4], &Page::as_it_is(), ""));
        table.cells.push(cell);
    }
    // Every cell says where it is. In a table that was turned that is not where its columns put it.
    let near = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
    let turned = cells.iter().enumerate().any(|(i, c)| table.frame(i).is_some_and(|f| !box_frame(c).is_some_and(|b| near(f, b))));
    Some((table, turned))
}

/// A table that is turned, as text boxes in the same places.
fn cells_as_boxes(item: &Sexpr, table: &Table) -> Vec<SheetDrawing> {
    let pen = item.child("border").map(pen_from_kicad).unwrap_or_default();
    let cells = item.child("cells").into_iter().flat_map(|c| c.children("table_cell")).zip(&table.cells).filter(|(_, c)| c.span != [0, 0]);
    cells
        .filter_map(|(node, cell)| {
            let [x, y, w, h] = box_frame(node)?;
            let mut d = SheetDrawing::new("", SheetShape::Box { x, y, w, h, words: cell.words.clone() });
            (d.width, d.dash, d.color, d.fill, d.fill_color) = (pen.width, pen.dash, pen.color.clone(), cell.fill, cell.fill_color.clone());
            Some(d)
        })
        .collect()
}

fn cell_to_kicad(c: &Cell, frame: [f64; 4], page: &Page, uuid: &str) -> Sexpr {
    let mut items = words_to_kicad(&c.words, frame, page);
    items.push(nums("span", &c.span.map(|n| n as f64)));
    items.push(fill_to_kicad(c.fill, &c.fill_color));
    items.push(looks_to_kicad(&looks_of(&c.words)));
    items.push(node("uuid", vec![string(uuid)]));
    with_kept(node("table_cell", items), &c.words.foreign)
}

/// How large a picture is in KiCad at scale 1, in millimetres.
fn natural(pixels: u32, ppi: f64) -> f64 {
    f64::from(pixels) * 25.4 / ppi
}

fn picture_from_kicad(item: &Sexpr, pictures: &mut Pictures) -> Result<SheetShape, String> {
    let bad = || "the picture cannot be read".to_string();
    let c = point(item, "at").ok_or_else(bad)?;
    let parts = || item.child("data").into_iter().flat_map(|d| d.args()).filter_map(Sexpr::text);
    if parts().map(str::len).sum::<usize>() > MAX_BYTES / 3 * 4 + 4 {
        return Err(format!("the picture is larger than {} MB", MAX_BYTES >> 20));
    }
    let (key, picture, info) = Picture::new(&decode(&parts().collect::<String>()).map_err(|_| bad())?)?;
    if !pictures.contains_key(&key) && pictures.values().map(|p| p.data.len()).sum::<usize>() + picture.data.len() > MAX_TOTAL / 3 * 4 {
        return Err(format!("the pictures of the design are larger than {} MB together", MAX_TOTAL >> 20));
    }
    let scale = item.child_f64("scale").filter(|s| *s > 0.0 && s.is_finite()).unwrap_or(1.0);
    let [w, h] = [info.width, info.height].map(|n| units(natural(n, info.ppi) * scale));
    pictures.insert(key.clone(), picture);
    Ok(SheetShape::Picture { x: rounded(c[0] - w / 2.0, 4), y: rounded(c[1] - h / 2.0, 4), w, h, picture: key })
}

/// A drawing as KiCad has it. `None`: a picture that the project does not have, or a line without points.
pub(super) fn drawing_to_kicad(d: &SheetDrawing, page: &Page, pictures: &Pictures, uuid: &dyn Fn(&str) -> String) -> Option<Sexpr> {
    let at = |tag: &str, [x, y]: [f64; 2]| nums(tag, &[page.x(x), page.y(y)]);
    let list = |pts: &[[f64; 2]], first: Option<&[f64; 2]>| node("pts", pts.iter().chain(first).map(|p| at("xy", *p)).collect());
    let id = || node("uuid", vec![string(&uuid(&d.id))]);
    let pen = pen_to_kicad(&d.pen());
    let fill = fill_to_kicad(d.fill, &d.fill_color);
    let (tag, items) = match &d.shape {
        SheetShape::Line { pts, closed } => {
            let first = pts.first()?;
            ("polyline", vec![list(pts, closed.then_some(first)), pen, fill, id()])
        }
        SheetShape::Curve { pts } => ("bezier", vec![list(pts, None), pen, fill, id()]),
        SheetShape::Rect { x, y, w, h, r } => {
            let mut items = vec![at("start", [*x, *y]), at("end", [x + w, y + h])];
            items.extend((*r > 0.0).then(|| num_node("radius", units_to_mm(*r))));
            items.extend([pen, fill, id()]);
            ("rectangle", items)
        }
        SheetShape::Circle { cx, cy, r } => ("circle", vec![at("center", [*cx, *cy]), num_node("radius", units_to_mm(*r)), pen, fill, id()]),
        SheetShape::Arc { cx, cy, r, a1, a2 } => {
            let on = |a: f64| [cx + r * a.to_radians().cos(), cy + r * a.to_radians().sin()];
            let half = electura_core::drawing::sweep(*a1, *a2) / 2.0;
            ("arc", vec![at("start", on(*a1)), at("mid", on(a1 + half)), at("end", on(a1 + 2.0 * half)), pen, fill, id()])
        }
        SheetShape::Box { x, y, w, h, words } => {
            let mut items = words_to_kicad(words, [*x, *y, *w, *h], page);
            items.extend([pen, fill, looks_to_kicad(&looks_of(words)), id()]);
            ("text_box", items)
        }
        SheetShape::Table(t) => {
            let inner = t.inner.as_ref().map_or_else(|| pen.clone(), pen_to_kicad);
            let (empty, n) = (Cell::default(), t.cols.len());
            let cells = (0..n * t.rows.len()).map(|i| {
                let c = t.cells.get(i).unwrap_or(&empty);
                // A cell that another one covers still has its own place in the file.
                let own = || [t.x + t.cols[..i % n].iter().sum::<f64>(), t.y + t.rows[..i / n].iter().sum::<f64>(), t.cols[i % n], t.rows[i / n]];
                cell_to_kicad(c, t.frame(i).unwrap_or_else(own), page, &uuid(&format!("{}|{i}", d.id)))
            });
            let sizes = |tag: &str, list: &[f64]| nums(tag, &list.iter().map(|v| units_to_mm(*v)).collect::<Vec<_>>());
            let items = vec![
                num_node("column_count", n as f64),
                node("border", vec![yes_no("external", t.border), yes_no("header", t.header), pen]),
                node("separators", vec![yes_no("rows", t.row_lines), yes_no("cols", t.col_lines), inner]),
                sizes("column_widths", &t.cols),
                sizes("row_heights", &t.rows),
                id(),
                node("cells", cells.collect()),
            ];
            ("table", items)
        }
        SheetShape::Picture { x, y, w, h, picture } => {
            let (file, info) = pictures.get(picture)?.read().ok()?;
            let scale = rounded(w * MM_PER_UNIT / natural(info.width, info.ppi), 5);
            let text = encode(&file);
            let lines = text.as_bytes().chunks(76).map(|c| string(std::str::from_utf8(c).unwrap_or(""))).collect();
            let mut items = vec![at("at", [x + w / 2.0, y + h / 2.0])];
            items.extend((scale != 1.0).then(|| num_node("scale", scale)));
            items.extend([id(), node("data", lines)]);
            ("image", items)
        }
    };
    Some(with_kept(node(tag, items), &d.foreign))
}

/// What a note or warning calls it.
pub(super) fn name_of(tag: &str) -> &'static str {
    match tag {
        "image" => "picture",
        "table" => "table",
        "text_box" => "text box",
        _ => "drawing",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use electura_core::sexpr::parse;

    fn back(text: &str) -> (SheetDrawing, String) {
        let mut pictures = Pictures::new();
        let item = parse(text).unwrap();
        let d = drawing_from_kicad(&item, &mut pictures).unwrap().remove(0);
        let out = drawing_to_kicad(&d, &Page::as_it_is(), &pictures, &|_| "u".into()).unwrap();
        (d, kept::line(&out))
    }

    #[test]
    fn arcs_turn_the_way_their_middle_says() {
        for (mid, a1, a2) in [("2 1", 270.0, 90.0), ("0 1", 90.0, 270.0)] {
            let (d, out) = back(&format!("(arc (start 1 0) (mid {mid}) (end 1 2) (stroke (width 0) (type default)) (fill (type none)))"));
            let SheetShape::Arc { a1: from, a2: to, .. } = d.shape else { panic!("{d:?}") };
            assert_eq!((from, to), (a1, a2));
            assert!(out.contains(&format!("(mid {mid})")), "{out}");
        }
        assert!(matches!(back("(arc (start 0 0) (mid 1 0) (end 2 0))").0.shape, SheetShape::Line { .. }));
    }

    #[test]
    fn what_electura_does_not_use_goes_back() {
        let box_ = r#"(text_box "A" (exclude_from_sim yes) (at 1 2 90) (size 3 4) (margins 1 1 1 1) (stroke (width 0) (type default)) (fill (type none)) (effects (font (face "Courier New") (size 1 1) (thickness 0.2) (bold yes)) (justify left top) (href "https://example.com/")) (locked yes) (uuid "x"))"#;
        let (d, out) = back(box_);
        assert_eq!(d.foreign[KICAD], [r#"(effects (font (face "Courier New") (thickness 0.2)) (href "https://example.com/"))"#, "(locked yes)", "(exclude_from_sim yes)"]);
        let mut words: Vec<&str> = box_.split([' ', '(', ')']).collect();
        let mut again: Vec<&str> = out.split([' ', '(', ')']).collect();
        words.sort_unstable();
        again.sort_unstable();
        assert_eq!(words.iter().filter(|w| !w.contains('x')).collect::<Vec<_>>(), again.iter().filter(|w| !w.contains('x') && **w != "\"u\"").collect::<Vec<_>>(), "{out}");
        // What a file says that is as usual leaves nothing behind.
        assert!(back("(circle (center 1 1) (radius 1) (stroke (width 0.2) (type solid) (color 0 0 0 0)) (fill (type none)) (locked no) (uuid \"x\"))").0.foreign.is_empty());
    }

    #[test]
    fn sizes_and_colours_survive() {
        for mm in [0.5, 1.0, 1.016, 1.27, 1.5, 1.8, 2.0, 2.54, 3.1416] {
            assert_eq!(size_to_kicad(size_from_kicad(mm)), mm);
        }
        assert_eq!((size_from_kicad(1.27), size_from_kicad(size_to_kicad(5.0)), size_from_kicad(size_to_kicad(8.0))), (6.9, 5.0, 8.0));
        for a in 0..=100 {
            let text = format!("(x (color 1 2 3 {}))", f64::from(a) / 100.0);
            let item = parse(&text).unwrap();
            assert_eq!(color_to_kicad(&color_from_kicad(&item)).unwrap(), item.child("color").unwrap().clone());
        }
        assert_eq!(back("(circle (center 1 1) (radius 1) (stroke (width -0.0001) (type default)) (fill (type outline)))").0.width, Some(0.0));
    }

    #[test]
    fn damaged_items_are_refused() {
        let says = |t: &str| drawing_from_kicad(&parse(t).unwrap(), &mut Pictures::new()).unwrap_err();
        for t in ["(polyline)", "(polyline (pts (xy 1 1)))", "(rectangle (start 1 1))", "(bezier (pts (xy 1 1) (xy 2 2)))", "(table)", "(table (column_widths 1 2) (row_heights 1) (cells (table_cell \"\" (at 0 0) (size 1 1))))", "(text_box \"a\")"] {
            assert!(says(t).contains("cannot be read"), "{t}");
        }
        assert!(says("(image (at 1 1) (data \"not base64!\"))").contains("cannot be read"));
        let svg = encode(b"<svg xmlns='http://www.w3.org/2000/svg' onload='alert(1)'/>");
        assert!(says(&format!("(image (at 1 1) (data \"{svg}\"))")).contains("not a PNG or JPEG"));
    }
}

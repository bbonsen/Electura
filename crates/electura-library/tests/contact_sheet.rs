//! Renders the built-in library to SVG contact sheets for a visual check.
//!
//! Ignored by default. Run with
//!
//! ```text
//! ELECTURA_CONTACT_SHEET_DIR=/some/dir cargo test -p electura-library --test contact_sheet -- --ignored
//! ```
//!
//! It writes `hand-NN.svg` (every hand-drawn symbol), `box-NN.svg` (generated box symbols),
//! `conn-NN.svg` (generated connectors) and `builtin.json` (the whole library) into that
//! directory; `ELECTURA_CONTACT_SHEET_ONLY=Name1,Name2` writes just those symbols, enlarged, to
//! `only-NN.svg`. The drawing follows the application's renderer (`ui/src/render.js`): pin names
//! inside the body, pin numbers on the pin, bubbles for inverted pins.

use std::fmt::Write as _;

use electura_core::{Fill, Graphic, Pin, PinDir, Symbol};
use electura_library::{builtin, BOX_PIN_LENGTH};

const PIN_NAME: f64 = 4.2;
const PIN_NUMBER: f64 = 3.2;

fn dir_vec(d: PinDir) -> (f64, f64) {
    match d {
        PinDir::Right => (1.0, 0.0),
        PinDir::Left => (-1.0, 0.0),
        PinDir::Up => (0.0, -1.0),
        PinDir::Down => (0.0, 1.0),
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn in_unit(item_unit: u32, unit: u32) -> bool {
    item_unit == 0 || item_unit == unit
}

fn graphic_unit(g: &Graphic) -> u32 {
    match g {
        Graphic::Line { unit, .. }
        | Graphic::Rect { unit, .. }
        | Graphic::Circle { unit, .. }
        | Graphic::Arc { unit, .. }
        | Graphic::Text { unit, .. } => *unit,
    }
}

#[derive(Clone, Copy)]
struct BBox {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

impl BBox {
    fn empty() -> BBox {
        BBox { x0: f64::MAX, y0: f64::MAX, x1: f64::MIN, y1: f64::MIN }
    }
    fn add(&mut self, x: f64, y: f64) {
        self.x0 = self.x0.min(x);
        self.y0 = self.y0.min(y);
        self.x1 = self.x1.max(x);
        self.y1 = self.y1.max(y);
    }
}

fn unit_bbox(s: &Symbol, unit: u32) -> BBox {
    let mut b = BBox::empty();
    b.add(-10.0, -10.0);
    b.add(10.0, 10.0);
    for g in s.graphics.iter().filter(|g| in_unit(graphic_unit(g), unit)) {
        match g {
            Graphic::Line { pts, .. } => pts.iter().for_each(|p| b.add(p[0], p[1])),
            Graphic::Rect { x, y, w, h, .. } => {
                b.add(*x, *y);
                b.add(x + w, y + h);
            }
            Graphic::Circle { cx, cy, r, .. } | Graphic::Arc { cx, cy, r, .. } => {
                b.add(cx - r, cy - r);
                b.add(cx + r, cy + r);
            }
            Graphic::Text { x, y, text, size, .. } => {
                let w = text.chars().count() as f64 * size * 0.6;
                b.add(x - w, y - size);
                b.add(x + w, y + size);
            }
        }
    }
    for p in s.pins.iter().filter(|p| in_unit(p.unit, unit)) {
        let (dx, dy) = dir_vec(p.dir);
        b.add(p.x, p.y);
        b.add(p.x + dx * p.length, p.y + dy * p.length);
    }
    b
}

fn fill_attr(fill: Fill) -> &'static str {
    match fill {
        Fill::None => "none",
        Fill::Body => "#fdf3c8",
        Fill::Solid => "#7a2e1d",
    }
}

fn draw_pin(out: &mut String, s: &Symbol, p: &Pin) {
    let (dx, dy) = dir_vec(p.dir);
    let (ex, ey) = (p.x + dx * p.length, p.y + dy * p.length);
    if p.hidden {
        // Hidden pins are not drawn by the application; mark them so they can be checked.
        let _ = write!(
            out,
            r##"<path d="M{} {}l3 3m-3 0l3 -3" stroke="#bbb" stroke-width="0.4" fill="none" transform="translate(-1.5 -1.5)"/><text x="{}" y="{}" font-size="2.4" fill="#aaa" text-anchor="middle">{}</text>"##,
            p.x,
            p.y,
            p.x,
            p.y - 2.2,
            esc(&p.number)
        );
        return;
    }
    if p.inverted && p.length > 4.0 {
        let _ = write!(
            out,
            r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="#1d6b3a" stroke-width="0.7"/><circle cx="{}" cy="{}" r="2" fill="none" stroke="#1d6b3a" stroke-width="0.7"/>"##,
            p.x,
            p.y,
            ex - dx * 4.0,
            ey - dy * 4.0,
            ex - dx * 2.0,
            ey - dy * 2.0
        );
    } else {
        let _ = write!(out, r##"<line x1="{}" y1="{}" x2="{ex}" y2="{ey}" stroke="#1d6b3a" stroke-width="0.7"/>"##, p.x, p.y);
    }
    if p.clock {
        let _ = write!(
            out,
            r##"<path d="M{} {}L{} {}L{} {}" fill="none" stroke="#1d6b3a" stroke-width="0.7"/>"##,
            ex - dy * 2.5,
            ey + dx * 2.5,
            ex + dx * 4.0,
            ey + dy * 4.0,
            ex + dy * 2.5,
            ey - dx * 2.5
        );
    }
    // The connection point.
    let _ = write!(out, r##"<circle cx="{}" cy="{}" r="1" fill="#d22"/>"##, p.x, p.y);
    let vertical = matches!(p.dir, PinDir::Up | PinDir::Down);
    if !s.hide_pin_names && !p.name.is_empty() && p.name != "~" {
        let off = p.length + 2.5 + if p.clock { 3.0 } else { 0.0 };
        let (x, y) = (p.x + dx * off, p.y + dy * off);
        if vertical {
            let anchor = if p.dir == PinDir::Down { "end" } else { "start" };
            let _ = write!(
                out,
                r##"<text transform="translate({x} {y}) rotate(-90)" font-size="{PIN_NAME}" text-anchor="{anchor}" dominant-baseline="central" fill="#234">{}</text>"##,
                esc(&p.name)
            );
        } else {
            let anchor = if p.dir == PinDir::Right { "start" } else { "end" };
            let _ = write!(
                out,
                r##"<text x="{x}" y="{y}" font-size="{PIN_NAME}" text-anchor="{anchor}" dominant-baseline="central" fill="#234">{}</text>"##,
                esc(&p.name)
            );
        }
    }
    if !s.hide_pin_numbers && !p.number.is_empty() {
        let (x, y) = (p.x + dx * p.length * 0.5, p.y + dy * p.length * 0.5);
        if vertical {
            let _ = write!(
                out,
                r##"<text transform="translate({} {y}) rotate(-90)" font-size="{PIN_NUMBER}" text-anchor="middle" fill="#1d6b3a">{}</text>"##,
                x - 0.8,
                esc(&p.number)
            );
        } else {
            let _ = write!(
                out,
                r##"<text x="{x}" y="{}" font-size="{PIN_NUMBER}" text-anchor="middle" fill="#1d6b3a">{}</text>"##,
                y - 0.6,
                esc(&p.number)
            );
        }
    }
}

/// One unit of a symbol as SVG, drawn around the origin.
fn draw_unit(s: &Symbol, unit: u32) -> String {
    let mut out = String::new();
    for g in s.graphics.iter().filter(|g| in_unit(graphic_unit(g), unit)) {
        match g {
            Graphic::Line { pts, closed, fill, .. } => {
                let d: Vec<String> = pts.iter().map(|p| format!("{} {}", p[0], p[1])).collect();
                let _ = write!(
                    out,
                    r##"<path d="M{}{}" fill="{}" stroke="#7a2e1d" stroke-width="0.9" stroke-linejoin="round" stroke-linecap="round"/>"##,
                    d.join("L"),
                    if *closed { "Z" } else { "" },
                    fill_attr(*fill)
                );
            }
            Graphic::Rect { x, y, w, h, fill, .. } => {
                let _ = write!(
                    out,
                    r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{}" stroke="#7a2e1d" stroke-width="0.9"/>"##,
                    fill_attr(*fill)
                );
            }
            Graphic::Circle { cx, cy, r, fill, .. } => {
                let _ = write!(
                    out,
                    r##"<circle cx="{cx}" cy="{cy}" r="{r}" fill="{}" stroke="#7a2e1d" stroke-width="0.9"/>"##,
                    fill_attr(*fill)
                );
            }
            Graphic::Arc { cx, cy, r, a1, a2, .. } => {
                // Canvas convention: from a1 to a2 with increasing angle, clockwise on screen.
                let mut sweep = (a2 - a1).rem_euclid(360.0);
                if sweep == 0.0 && a2 != a1 {
                    sweep = 359.99;
                }
                let (s1, e1) = (a1.to_radians(), (a1 + sweep).to_radians());
                let _ = write!(
                    out,
                    r##"<path d="M{} {}A{r} {r} 0 {} 1 {} {}" fill="none" stroke="#7a2e1d" stroke-width="0.9" stroke-linecap="round"/>"##,
                    cx + r * s1.cos(),
                    cy + r * s1.sin(),
                    if sweep > 180.0 { 1 } else { 0 },
                    cx + r * e1.cos(),
                    cy + r * e1.sin()
                );
            }
            Graphic::Text { x, y, text, size, anchor, .. } => {
                let anchor = match anchor.as_str() {
                    "start" => "start",
                    "end" => "end",
                    _ => "middle",
                };
                let _ = write!(
                    out,
                    r##"<text x="{x}" y="{y}" font-size="{size}" text-anchor="{anchor}" dominant-baseline="central" fill="#7a2e1d">{}</text>"##,
                    esc(text)
                );
            }
        }
    }
    for p in s.pins.iter().filter(|p| in_unit(p.unit, unit)) {
        draw_pin(&mut out, s, p);
    }
    out
}

struct Cell {
    w: f64,
    h: f64,
    svg: String,
}

const LABEL: f64 = 9.0;
const MARGIN: f64 = 8.0;

/// A labelled cell with every unit of the symbol side by side over a faint 10-unit grid.
fn cell(s: &Symbol) -> Cell {
    let units: Vec<u32> = (1..=s.units.max(1)).collect();
    let boxes: Vec<BBox> = units.iter().map(|u| unit_bbox(s, *u)).collect();
    let label = format!("{}{}", s.name, if s.units > 1 { format!("  ({} units)", s.units) } else { String::new() });
    let label_w = label.chars().count() as f64 * 2.6 + 4.0;
    let inner_h = boxes.iter().map(|b| b.y1 - b.y0).fold(0.0, f64::max);
    let mut svg = String::new();
    let mut x = MARGIN;
    for (u, b) in units.iter().zip(&boxes) {
        let (ox, oy) = (x - b.x0, LABEL + MARGIN - b.y0);
        let _ = write!(svg, r##"<g transform="translate({ox} {oy})">"##);
        // Grid lines every 10 units.
        let mut gx = (b.x0 / 10.0).floor() * 10.0;
        while gx <= b.x1 + 1e-6 {
            let _ = write!(svg, r##"<line x1="{gx}" y1="{}" x2="{gx}" y2="{}" stroke="#e4e8ee" stroke-width="0.25"/>"##, b.y0 - 3.0, b.y1 + 3.0);
            gx += 10.0;
        }
        let mut gy = (b.y0 / 10.0).floor() * 10.0;
        while gy <= b.y1 + 1e-6 {
            let _ = write!(svg, r##"<line x1="{}" y1="{gy}" x2="{}" y2="{gy}" stroke="#e4e8ee" stroke-width="0.25"/>"##, b.x0 - 3.0, b.x1 + 3.0);
            gy += 10.0;
        }
        // Origin cross.
        svg.push_str(r##"<path d="M-2 0h4M0 -2v4" stroke="#9ab" stroke-width="0.3"/>"##);
        svg.push_str(&draw_unit(s, *u));
        svg.push_str("</g>");
        x += (b.x1 - b.x0) + MARGIN * 1.5;
    }
    let w = (x - MARGIN * 0.5).max(label_w + MARGIN);
    let h = LABEL + inner_h + MARGIN * 2.0;
    let header = format!(
        r##"<rect x="0.5" y="0.5" width="{}" height="{}" fill="#fff" stroke="#cfd6de" stroke-width="0.4"/><text x="3" y="6.5" font-size="4.6" font-weight="600" fill="#123">{}</text>"##,
        w - 1.0,
        h - 1.0,
        esc(&label)
    );
    Cell { w, h, svg: header + &svg }
}

/// Shelf-pack cells into pages of roughly `page` x `page` units and write them out.
fn write_pages(dir: &std::path::Path, stem: &str, symbols: &[&Symbol], page: f64) -> usize {
    let mut pages: Vec<(String, f64, f64)> = Vec::new();
    let (mut body, mut x, mut y, mut row_h, mut width) = (String::new(), 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for s in symbols {
        let c = cell(s);
        if x > 0.0 && x + c.w > page {
            x = 0.0;
            y += row_h;
            row_h = 0.0;
        }
        if y > 0.0 && y + c.h > page {
            pages.push((std::mem::take(&mut body), width, y));
            x = 0.0;
            y = 0.0;
            row_h = 0.0;
            width = 0.0;
        }
        let _ = write!(body, r##"<g transform="translate({x} {y})">{}</g>"##, c.svg);
        x += c.w;
        width = width.max(x);
        row_h = row_h.max(c.h);
    }
    if !body.is_empty() {
        pages.push((body, width, y + row_h));
    }
    for (i, (body, w, h)) in pages.iter().enumerate() {
        // Square pages: thumbnailers crop anything else.
        let side = w.max(*h);
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {side} {side}" width="{}" height="{}" font-family="Helvetica, Arial, sans-serif"><rect width="{side}" height="{side}" fill="#f4f6f9"/>{body}</svg>"##,
            side * 4.0,
            side * 4.0
        );
        std::fs::write(dir.join(format!("{stem}-{:02}.svg", i + 1)), svg).unwrap();
    }
    pages.len()
}

fn is_box(s: &Symbol) -> bool {
    s.units == 1
        && s.graphics.len() == 1
        && matches!(s.graphics[0], Graphic::Rect { fill: Fill::Body, .. })
        && s.pins.iter().filter(|p| !p.hidden).all(|p| p.length == BOX_PIN_LENGTH)
}

fn is_generated_connector(s: &Symbol) -> bool {
    ["Conn_01x", "Conn_02x", "Screw_Terminal_", "JST_XH_", "JST_PH_", "RJ45", "DB9"].iter().any(|p| s.name.starts_with(p))
}

#[test]
#[ignore = "writes SVG contact sheets; set ELECTURA_CONTACT_SHEET_DIR"]
fn contact_sheet() {
    let Ok(dir) = std::env::var("ELECTURA_CONTACT_SHEET_DIR") else {
        eprintln!("ELECTURA_CONTACT_SHEET_DIR is not set; nothing written");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let all = builtin();
    std::fs::write(dir.join("builtin.json"), serde_json::to_string(&all).unwrap()).unwrap();

    // ELECTURA_CONTACT_SHEET_ONLY=Name1,Name2 renders just those symbols, enlarged.
    if let Ok(only) = std::env::var("ELECTURA_CONTACT_SHEET_ONLY") {
        let names: Vec<&str> = only.split(',').map(str::trim).collect();
        let picked: Vec<&Symbol> = names.iter().filter_map(|n| all.iter().find(|s| s.name == *n)).collect();
        let n = write_pages(&dir, "only", &picked, 280.0);
        eprintln!("only: {} symbols on {n} pages", picked.len());
        return;
    }
    let conn: Vec<&Symbol> = all.iter().filter(|s| is_generated_connector(s)).collect();
    let boxes: Vec<&Symbol> = all.iter().filter(|s| is_box(s) && !is_generated_connector(s)).collect();
    let hand: Vec<&Symbol> = all.iter().filter(|s| !is_box(s) && !is_generated_connector(s)).collect();
    let pages = [
        ("hand", write_pages(&dir, "hand", &hand, 560.0), hand.len()),
        ("box", write_pages(&dir, "box", &boxes, 900.0), boxes.len()),
        ("conn", write_pages(&dir, "conn", &conn, 900.0), conn.len()),
    ];
    for (stem, n, count) in pages {
        eprintln!("{stem}: {count} symbols on {n} pages");
    }
    eprintln!("written to {}", dir.display());
}

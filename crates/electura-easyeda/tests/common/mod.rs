//! Test helper: render a converted symbol or footprint to SVG for visual inspection.
//!
//! This is deliberately independent of the converter: it only reads the Electura model, using the
//! conventions documented in `electura_core::model` (y down, `Pin.dir` toward the body, canvas
//! style arcs).

#![allow(dead_code)]

use electura_core::{Fill, Footprint, Graphic, PadKind, PadShape, PinDir, Symbol};
use std::fmt::Write;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn graphic_svg(g: &Graphic, stroke: &str, sw: f64, body: &str, text_scale: f64, out: &mut String) {
    let fill_attr = |f: &Fill| match f {
        Fill::None => "none".to_string(),
        Fill::Body => body.to_string(),
        Fill::Solid => stroke.to_string(),
    };
    match g {
        Graphic::Line { pts, closed, fill, .. } => {
            let d: Vec<String> = pts.iter().map(|p| format!("{},{}", p[0], p[1])).collect();
            let tag = if *closed { "polygon" } else { "polyline" };
            let _ = writeln!(out, r#"<{tag} points="{}" fill="{}" stroke="{stroke}" stroke-width="{sw}" stroke-linejoin="round"/>"#, d.join(" "), fill_attr(fill));
        }
        Graphic::Rect { x, y, w, h, fill, .. } => {
            let _ = writeln!(out, r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{}" stroke="{stroke}" stroke-width="{sw}"/>"#, fill_attr(fill));
        }
        Graphic::Circle { cx, cy, r, fill, .. } => {
            let _ = writeln!(out, r#"<circle cx="{cx}" cy="{cy}" r="{r}" fill="{}" stroke="{stroke}" stroke-width="{sw}"/>"#, fill_attr(fill));
        }
        Graphic::Arc { cx, cy, r, a1, a2, .. } => {
            // Canvas convention: from a1 to a2 with increasing angle, angles from +x toward +y.
            let (s1, c1) = a1.to_radians().sin_cos();
            let (s2, c2) = a2.to_radians().sin_cos();
            let large = if (a2 - a1).abs() > 180.0 { 1 } else { 0 };
            let _ = writeln!(
                out,
                r#"<path d="M {} {} A {r} {r} 0 {large} 1 {} {}" fill="none" stroke="{stroke}" stroke-width="{sw}"/>"#,
                cx + r * c1,
                cy + r * s1,
                cx + r * c2,
                cy + r * s2
            );
        }
        Graphic::Text { x, y, text, size, anchor, .. } => {
            let _ = writeln!(out, r#"<text x="{x}" y="{y}" font-size="{}" text-anchor="{anchor}" fill="{stroke}" font-family="Helvetica">{}</text>"#, size * text_scale, esc(text));
        }
    }
}

/// Bounding box of a symbol unit including pins, as (x0, y0, x1, y1).
pub fn symbol_bbox(sym: &Symbol, unit: u32) -> [f64; 4] {
    let mut bb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let mut add = |x: f64, y: f64| {
        bb[0] = bb[0].min(x);
        bb[1] = bb[1].min(y);
        bb[2] = bb[2].max(x);
        bb[3] = bb[3].max(y);
    };
    for p in sym.pins.iter().filter(|p| p.unit == 0 || p.unit == unit) {
        add(p.x, p.y);
    }
    for g in sym.graphics.iter().filter(|g| g.unit() == 0 || g.unit() == unit) {
        match g {
            Graphic::Line { pts, .. } => pts.iter().for_each(|p| add(p[0], p[1])),
            Graphic::Rect { x, y, w, h, .. } => {
                add(*x, *y);
                add(*x + *w, *y + *h);
            }
            Graphic::Circle { cx, cy, r, .. } | Graphic::Arc { cx, cy, r, .. } => {
                add(*cx - *r, *cy - *r);
                add(*cx + *r, *cy + *r);
            }
            Graphic::Text { x, y, .. } => add(*x, *y),
        }
    }
    bb
}

/// All units of a symbol, laid out in a grid on a square canvas.
pub fn symbol_svg(sym: &Symbol) -> String {
    let n = sym.units.max(1);
    let margin = 30.0;
    let cols = (n as f64).sqrt().ceil() as u32;
    // Cell size: the largest unit.
    let mut cell: f64 = 0.0;
    for u in 1..=n {
        let bb = symbol_bbox(sym, if sym.units <= 1 { 0 } else { u });
        if bb[0].is_finite() {
            cell = cell.max(bb[2] - bb[0] + 2.0 * margin).max(bb[3] - bb[1] + 2.0 * margin);
        }
    }
    let mut body = String::new();
    for u in 1..=n {
        let unit = if sym.units <= 1 { 0 } else { u };
        let bb = symbol_bbox(sym, unit);
        if !bb[0].is_finite() {
            continue;
        }
        let (col, row) = ((u - 1) % cols, (u - 1) / cols);
        let tx = col as f64 * cell + cell / 2.0 - (bb[0] + bb[2]) / 2.0;
        let ty = row as f64 * cell + cell / 2.0 - (bb[1] + bb[3]) / 2.0;
        let _ = writeln!(body, r#"<g transform="translate({tx} {ty})">"#);
        // 10-unit grid dots and the origin cross.
        let mut gx = ((bb[0] - margin) / 10.0).ceil() * 10.0;
        while gx <= bb[2] + margin {
            let mut gy = ((bb[1] - margin) / 10.0).ceil() * 10.0;
            while gy <= bb[3] + margin {
                let _ = writeln!(body, r##"<circle cx="{gx}" cy="{gy}" r="0.35" fill="#b8c4d0"/>"##);
                gy += 10.0;
            }
            gx += 10.0;
        }
        for g in sym.graphics.iter().filter(|g| g.unit() == 0 || g.unit() == unit) {
            graphic_svg(g, "#8a1c1c", 0.8, "#fff6c8", 1.0, &mut body);
        }
        let _ = writeln!(body, r##"<path d="M -4 0 H 4 M 0 -4 V 4" stroke="#e08a00" stroke-width="0.5"/>"##);
        for p in sym.pins.iter().filter(|p| p.unit == 0 || p.unit == unit) {
            let (dx, dy) = match p.dir {
                PinDir::Right => (1.0, 0.0),
                PinDir::Left => (-1.0, 0.0),
                PinDir::Down => (0.0, 1.0),
                PinDir::Up => (0.0, -1.0),
            };
            let (ex, ey) = (p.x + dx * p.length, p.y + dy * p.length);
            let line_end = if p.inverted { (ex - dx * 3.0, ey - dy * 3.0) } else { (ex, ey) };
            let _ = writeln!(body, r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="#1c5a8a" stroke-width="0.8"/>"##, p.x, p.y, line_end.0, line_end.1);
            let _ = writeln!(body, r##"<circle cx="{}" cy="{}" r="1.1" fill="none" stroke="#d00000" stroke-width="0.4"/>"##, p.x, p.y);
            if p.inverted {
                let _ = writeln!(body, r##"<circle cx="{}" cy="{}" r="1.5" fill="white" stroke="#1c5a8a" stroke-width="0.6"/>"##, ex - dx * 1.5, ey - dy * 1.5);
            }
            if p.clock {
                let (px, py) = (-dy * 2.5, dx * 2.5);
                let _ = writeln!(
                    body,
                    r##"<path d="M {} {} L {} {} L {} {}" fill="none" stroke="#1c5a8a" stroke-width="0.6"/>"##,
                    ex + px,
                    ey + py,
                    ex + dx * 4.0,
                    ey + dy * 4.0,
                    ex - px,
                    ey - py
                );
            }
            let vertical = dx == 0.0;
            if !sym.hide_pin_numbers {
                let (nx, ny) = (p.x + dx * p.length / 2.0, p.y + dy * p.length / 2.0);
                if vertical {
                    let _ = writeln!(body, r##"<text x="{}" y="{}" font-size="3.5" text-anchor="end" fill="#444" font-family="Helvetica">{}</text>"##, nx - 1.0, ny + 1.2, esc(&p.number));
                } else {
                    let _ = writeln!(body, r##"<text x="{nx}" y="{}" font-size="3.5" text-anchor="middle" fill="#444" font-family="Helvetica">{}</text>"##, ny - 1.0, esc(&p.number));
                }
            }
            if !sym.hide_pin_names && !p.name.is_empty() {
                let (lx, ly) = (ex + dx * 3.0, ey + dy * 3.0);
                if vertical {
                    let anchor = if dy > 0.0 { "end" } else { "start" };
                    let _ = writeln!(
                        body,
                        r##"<text x="{lx}" y="{ly}" font-size="4.5" text-anchor="{anchor}" fill="#0a6b2c" font-family="Helvetica" transform="rotate(-90 {lx} {ly})" dominant-baseline="middle">{}</text>"##,
                        esc(&p.name)
                    );
                } else {
                    let anchor = if dx > 0.0 { "start" } else { "end" };
                    let _ = writeln!(body, r##"<text x="{lx}" y="{}" font-size="4.5" text-anchor="{anchor}" fill="#0a6b2c" font-family="Helvetica">{}</text>"##, ly + 1.6, esc(&p.name));
                }
            }
        }
        let _ = writeln!(body, "</g>");
    }
    let side = (cell * cols as f64).max(1.0);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {side} {side}" width="1600" height="1600"><rect width="100%" height="100%" fill="white"/>
{body}</svg>"##
    )
}

pub fn footprint_bbox(fp: &Footprint) -> [f64; 4] {
    let mut bb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let mut add = |x: f64, y: f64| {
        bb[0] = bb[0].min(x);
        bb[1] = bb[1].min(y);
        bb[2] = bb[2].max(x);
        bb[3] = bb[3].max(y);
    };
    for p in &fp.pads {
        let r = p.w.max(p.h) / 2.0;
        add(p.x - r, p.y - r);
        add(p.x + r, p.y + r);
    }
    for g in &fp.graphics {
        match &g.shape {
            Graphic::Line { pts, .. } => pts.iter().for_each(|p| add(p[0], p[1])),
            Graphic::Rect { x, y, w, h, .. } => {
                add(*x, *y);
                add(*x + *w, *y + *h);
            }
            Graphic::Circle { cx, cy, r, .. } | Graphic::Arc { cx, cy, r, .. } => {
                add(*cx - *r, *cy - *r);
                add(*cx + *r, *cy + *r);
            }
            Graphic::Text { x, y, .. } => add(*x, *y),
        }
    }
    bb
}

pub fn footprint_svg(fp: &Footprint) -> String {
    let bb = footprint_bbox(fp);
    // Square canvas around the drawing.
    let side = (bb[2] - bb[0]).max(bb[3] - bb[1]) + 2.0;
    let (x0, y0) = ((bb[0] + bb[2]) / 2.0 - side / 2.0, (bb[1] + bb[3]) / 2.0 - side / 2.0);
    let (w, h) = (side, side);
    let mut body = String::new();
    let draw_layer = |layer: &str, colour: &str, body: &mut String| {
        for g in fp.graphics.iter().filter(|g| g.layer == layer) {
            graphic_svg(&g.shape, colour, 0.06, colour, 1.0, body);
        }
    };
    draw_layer("fab", "#5c6f82", &mut body);
    draw_layer("courtyard", "#d24bd2", &mut body);
    draw_layer("edge", "#00a000", &mut body);
    for p in &fp.pads {
        let colour = match p.kind {
            PadKind::Smd => "#c0392b",
            PadKind::Through => "#b8860b",
            PadKind::Npth => "#7f8c8d",
        };
        let _ = writeln!(body, r#"<g transform="translate({} {}) rotate({})">"#, p.x, p.y, p.rot);
        let rx = match p.shape {
            PadShape::Rect | PadShape::Polygon => 0.0,
            PadShape::Round | PadShape::Oval => p.w.min(p.h) / 2.0,
            PadShape::RoundRect => p.radius.unwrap_or(0.25) * p.w.min(p.h),
        };
        let _ = writeln!(body, r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{rx}" fill="{colour}" fill-opacity="0.75"/>"#, -p.w / 2.0, -p.h / 2.0, p.w, p.h);
        if let Some(d) = p.drill {
            // The slot runs along the longer side of the pad.
            let (dw, dh) = match p.slot {
                Some(s) if p.w > p.h => (s, d),
                Some(s) => (d, s),
                None => (d, d),
            };
            let _ = writeln!(body, r##"<rect x="{}" y="{}" width="{dw}" height="{dh}" rx="{}" fill="#101418"/>"##, -dw / 2.0, -dh / 2.0, d / 2.0);
        }
        let _ = writeln!(body, "</g>");
        let fs = (p.w.min(p.h) * 0.6).clamp(0.12, 0.9);
        let _ = writeln!(
            body,
            r#"<text x="{}" y="{}" font-size="{fs}" text-anchor="middle" fill="white" font-family="Helvetica" dominant-baseline="central">{}</text>"#,
            p.x,
            p.y,
            esc(&p.number)
        );
    }
    draw_layer("silk", "#e6a700", &mut body);
    let _ = writeln!(body, r##"<path d="M -0.4 0 H 0.4 M 0 -0.4 V 0.4" stroke="#00a0e0" stroke-width="0.04"/>"##);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{x0} {y0} {w} {h}" width="1600" height="1600"><rect x="{x0}" y="{y0}" width="{w}" height="{h}" fill="#1d2630"/>
{body}</svg>"##
    )
}

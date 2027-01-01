//! A page as SVG.

use crate::page::Page;
use crate::shape::{Anchor, Color, Seg, Shape};
use electura_core::base64::encode;
use std::fmt::Write;

/// A number with at most three decimals.
pub(crate) fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Text as it may stand in XML. What XML does not allow at all is dropped.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\t' | '\n' | '\r' => out.push(' '),
            '\0'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

fn hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

/// The text of an SVG file: the page at its size in millimetres.
pub fn write(page: &Page) -> String {
    let (w, h) = (num(page.width), num(page.height));
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\" \
         font-family=\"Helvetica, Arial, sans-serif\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n<title>{}</title>\n<rect width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>\n",
        escape(&page.title)
    );
    for shape in &page.shapes {
        match shape {
            Shape::Path { segs, fill, stroke, dash } => {
                let mut d = String::new();
                for s in segs {
                    let p = |p: &[f64; 2]| format!("{} {}", num(p[0]), num(p[1]));
                    d += &match s {
                        Seg::Move(a) => format!("M{}", p(a)),
                        Seg::Line(a) => format!("L{}", p(a)),
                        Seg::Curve(a, b, c) => format!("C{} {} {}", p(a), p(b), p(c)),
                        Seg::Close => "Z".into(),
                    };
                }
                let _ = write!(out, "<path d=\"{d}\" fill=\"{}\"", fill.map_or("none".into(), hex));
                if let Some((color, width)) = stroke {
                    let _ = write!(out, " stroke=\"{}\" stroke-width=\"{}\"", hex(*color), num(*width));
                }
                if !dash.is_empty() {
                    let _ = write!(out, " stroke-dasharray=\"{}\"", dash.iter().map(|d| num(*d)).collect::<Vec<_>>().join(" "));
                }
                out += "/>\n";
            }
            Shape::Text { at, text, size, anchor, bold, italic, up, color } => {
                let (x, y) = (num(at[0]), num(at[1]));
                let _ = write!(out, "<text x=\"{x}\" y=\"{y}\" font-size=\"{}\" fill=\"{}\" xml:space=\"preserve\"", num(*size), hex(*color));
                match anchor {
                    Anchor::Start => {}
                    Anchor::Middle => out += " text-anchor=\"middle\"",
                    Anchor::End => out += " text-anchor=\"end\"",
                }
                if *bold {
                    out += " font-weight=\"bold\"";
                }
                if *italic {
                    out += " font-style=\"italic\"";
                }
                if *up {
                    let _ = write!(out, " transform=\"rotate(-90 {x} {y})\"");
                }
                let _ = writeln!(out, ">{}</text>", escape(text));
            }
            Shape::Picture { frame: [x, y, w, h], image } => {
                let _ = writeln!(
                    out,
                    "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" href=\"data:{};base64,{}\"/>",
                    num(*x),
                    num(*y),
                    num(*w),
                    num(*h),
                    image.info.kind.mime(),
                    encode(&image.file)
                );
            }
        }
    }
    out + "</svg>\n"
}

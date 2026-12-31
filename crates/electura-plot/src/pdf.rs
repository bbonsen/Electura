//! Pages as one PDF, with a bookmark for each.
//!
//! The file is plain PDF 1.4 without compression: a page takes some tens of kilobytes. The same pages
//! and the same date give the same bytes.

use crate::font::{glyph, width, Glyph};
use crate::page::Page;
use crate::shape::{Anchor, Color, Seg, Shape};
use crate::svg::num;
use std::collections::BTreeSet;
use std::fmt::Write;

/// Points per millimetre.
const K: f64 = 72.0 / 25.4;

/// A PDF file, and the letters that stand in it as `?` because the standard fonts lack them.
pub struct Pdf {
    pub data: Vec<u8>,
    pub missing: BTreeSet<char>,
}

/// Text for the lists of a reader, in any script.
fn wide(text: &str) -> String {
    let units: String = text.encode_utf16().map(|u| format!("{u:04X}")).collect();
    format!("<FEFF{units}>")
}

fn paint(c: Color, operator: &str) -> String {
    let part = |v: u8| num(f64::from(v) / 255.0);
    format!("{} {} {} {operator}\n", part(c.0), part(c.1), part(c.2))
}

/// `2026-12-30T11:00:00+01:00` or `2026-12-30` as PDF writes the day; None for anything else.
fn stamp(date: &str) -> Option<String> {
    let day: String = date.get(..10)?.split('-').collect();
    (day.len() == 8 && day.bytes().all(|b| b.is_ascii_digit())).then(|| format!("(D:{day})"))
}

fn draw(page: &Page, missing: &mut BTreeSet<char>) -> String {
    // Millimetres with y down, as the shapes have them.
    let mut out = format!("{} 0 0 {} 0 {} cm\n1 J 1 j\n", num(K), num(-K), num(page.height * K));
    for shape in &page.shapes {
        match shape {
            Shape::Path { segs, fill, stroke } => {
                if let Some(c) = fill {
                    out += &paint(*c, "rg");
                }
                if let Some((c, w)) = stroke {
                    out += &paint(*c, "RG");
                    let _ = writeln!(out, "{} w", num(*w));
                }
                for s in segs {
                    let p = |p: &[f64; 2]| format!("{} {}", num(p[0]), num(p[1]));
                    let _ = match s {
                        Seg::Move(a) => writeln!(out, "{} m", p(a)),
                        Seg::Line(a) => writeln!(out, "{} l", p(a)),
                        Seg::Curve(a, b, c) => writeln!(out, "{} {} {} c", p(a), p(b), p(c)),
                        Seg::Close => writeln!(out, "h"),
                    };
                }
                out += match (fill, stroke) {
                    (Some(_), Some(_)) => "B\n",
                    (Some(_), None) => "f\n",
                    (None, Some(_)) => "S\n",
                    (None, None) => "n\n",
                };
            }
            Shape::Text { at, text, size, anchor, bold, up, color } => {
                let back = width(text, *size, *bold)
                    * match anchor {
                        Anchor::Start => 0.0,
                        Anchor::Middle => 0.5,
                        Anchor::End => 1.0,
                    };
                let (matrix, x, y) = if *up { ("0 -1 -1 0", at[0], at[1] + back) } else { ("1 0 0 -1", at[0] - back, at[1]) };
                let _ = write!(out, "BT\n{}{matrix} {} {} Tm\n", paint(*color, "rg"), num(x), num(y));
                // Letters of one font in a row are one string.
                let mut font = "";
                for c in text.chars() {
                    let g = glyph(c, *bold).map(|g| g.0).unwrap_or_else(|| {
                        missing.insert(c);
                        Glyph::Text(b'?')
                    });
                    let (name, code) = match g {
                        Glyph::Text(code) => (if *bold { "/F2" } else { "/F1" }, code),
                        Glyph::Symbol(code) => ("/F3", code),
                    };
                    if name != font {
                        if !font.is_empty() {
                            out += ") Tj\n";
                        }
                        let _ = write!(out, "{name} {} Tf (", num(*size));
                        font = name;
                    }
                    match code {
                        b'(' | b')' | b'\\' => {
                            out.push('\\');
                            out.push(char::from(code));
                        }
                        0x20..=0x7E => out.push(char::from(code)),
                        _ => {
                            let _ = write!(out, "\\{code:03o}");
                        }
                    }
                }
                out += if font.is_empty() { "ET\n" } else { ") Tj\nET\n" };
            }
        }
    }
    out
}

/// One file with all pages. `title` is for the reader's window, `date` for the day it was made.
pub fn write(pages: &[Page], title: &str, date: Option<&str>) -> Pdf {
    let mut missing = BTreeSet::new();
    let font = |name: &str, encoding: &str| format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name}{encoding} >>");
    // Fixed objects first; then three for every page: the page, what is on it, its bookmark.
    const FIRST: usize = 8;
    let of = |i: usize| FIRST + 3 * i;
    let n = pages.len();
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", of(i))).collect();
    let made = date.and_then(stamp).map_or(String::new(), |d| format!(" /CreationDate {d}"));
    let marks = if n == 0 { String::new() } else { format!(" /First {} 0 R /Last {} 0 R", of(0) + 2, of(n - 1) + 2) };
    let mut objects = vec![
        format!("<< /Type /Catalog /Pages 2 0 R /Outlines 7 0 R{} >>", if n > 1 { " /PageMode /UseOutlines" } else { "" }),
        format!("<< /Type /Pages /Count {n} /Kids [{}] >>", kids.join(" ")),
        font("Helvetica", " /Encoding /WinAnsiEncoding"),
        font("Helvetica-Bold", " /Encoding /WinAnsiEncoding"),
        font("Symbol", ""),
        format!("<< /Title {} /Producer (Electura){made} >>", wide(title)),
        format!("<< /Type /Outlines /Count {n}{marks} >>"),
    ];
    for (i, page) in pages.iter().enumerate() {
        let content = draw(page, &mut missing);
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> /Contents {} 0 R >>",
            num(page.width * K),
            num(page.height * K),
            of(i) + 1
        ));
        objects.push(format!("<< /Length {} >>\nstream\n{content}endstream", content.len()));
        let mut mark = format!("<< /Title {} /Parent 7 0 R /Dest [{} 0 R /Fit]", wide(&page.title), of(i));
        if i > 0 {
            let _ = write!(mark, " /Prev {} 0 R", of(i - 1) + 2);
        }
        if i + 1 < n {
            let _ = write!(mark, " /Next {} 0 R", of(i + 1) + 2);
        }
        objects.push(mark + " >>");
    }
    // The comment of high bytes tells programs that carry the file that it is not text.
    let mut data = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut starts = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        starts.push(data.len());
        data.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).bytes());
    }
    let table = data.len();
    let mut end = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for s in starts {
        let _ = writeln!(end, "{s:010} 00000 n ");
    }
    let _ = write!(end, "trailer\n<< /Size {} /Root 1 0 R /Info 6 0 R >>\nstartxref\n{table}\n%%EOF\n", objects.len() + 1);
    data.extend(end.bytes());
    Pdf { data, missing }
}

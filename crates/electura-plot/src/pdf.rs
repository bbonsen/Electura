//! Pages as one PDF, with a bookmark for each.
//!
//! The file is plain PDF 1.4 without compression: a page takes some tens of kilobytes. Pictures stay
//! packed as they are where PDF can take them so. The same pages and the same date give the same bytes.

use crate::font::{glyph, width, Glyph};
use crate::page::Page;
use crate::shape::{Anchor, Color, Image, Seg, Shape};
use crate::svg::num;
use electura_core::picture::{chunks, components, decode_png, PictureKind};
use std::collections::{BTreeMap, BTreeSet};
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
    let mut dashed: &[f64] = &[];
    for shape in &page.shapes {
        match shape {
            Shape::Path { segs, fill, stroke, dash } => {
                if dash != dashed {
                    let _ = writeln!(out, "[{}] 0 d", dash.iter().map(|d| num(*d)).collect::<Vec<_>>().join(" "));
                    dashed = dash;
                }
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
            Shape::Text { at, text, size, anchor, bold, italic, up, color } => {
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
                        Glyph::Text(code) => (["/F1", "/F2", "/F4", "/F5"][usize::from(*bold) + 2 * usize::from(*italic)], code),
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
            Shape::Picture { frame: [x, y, w, h], image } => {
                // A picture fills the square from 0 to 1, with y up.
                let _ = writeln!(out, "q {} 0 0 {} {} {} cm /P{} Do Q", num(*w), num(-h), num(*x), num(y + h), image.name);
            }
        }
    }
    out
}

/// Most pixels a picture is written with that has to be unpacked; a larger one is made smaller. It is
/// enough for 300 per inch on half a sheet of A4.
const UNPACKED: usize = 4_000_000;

/// Packed in the simplest way PDF knows: runs of one byte, and bytes as they are.
fn run_length(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 2);
    let mut at = 0;
    while at < data.len() {
        let same = data[at..].iter().take(128).take_while(|b| **b == data[at]).count();
        if same > 2 {
            out.extend([(257 - same) as u8, data[at]]);
            at += same;
            continue;
        }
        let from = at;
        while at < data.len() && at - from < 128 && !(at + 2 < data.len() && data[at] == data[at + 1] && data[at] == data[at + 2]) {
            at += 1;
        }
        out.push((at - from - 1) as u8);
        out.extend(&data[from..at]);
    }
    out.push(128);
    out
}

/// Every `by`-th pixel in both directions, as the mean of those it stands for.
fn smaller(data: &[u8], [w, h]: [usize; 2], parts: usize, by: usize) -> Vec<u8> {
    let (to_w, to_h) = (w.div_ceil(by), h.div_ceil(by));
    let mut out = Vec::with_capacity(to_w * to_h * parts);
    for y in 0..to_h {
        for x in 0..to_w {
            for part in 0..parts {
                let (mut sum, mut n) = (0usize, 0);
                for row in y * by..(y * by + by).min(h) {
                    for col in x * by..(x * by + by).min(w) {
                        sum += usize::from(data[(row * w + col) * parts + part]);
                        n += 1;
                    }
                }
                out.push((sum / n.max(1)) as u8);
            }
        }
    }
    out
}

fn stream(head: &str, data: &[u8]) -> Vec<u8> {
    [format!("<< {head} /Length {} >>\nstream\n", data.len()).as_bytes(), data, b"\nendstream"].concat()
}

/// The objects of a picture: the picture, and how opaque it is when it is not all there. `next` is the
/// number of the second. A picture that cannot be unpacked is left white.
fn image(image: &Image, next: usize) -> Vec<Vec<u8>> {
    let head = |w: usize, h: usize, colors: &str, depth: u8, more: &str| {
        format!("/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace {colors} /BitsPerComponent {depth}{more}")
    };
    let (w, h) = (image.info.width as usize, image.info.height as usize);
    if image.info.kind == PictureKind::Jpeg {
        let colors = if components(&image.file) == Some(1) { "/DeviceGray" } else { "/DeviceRGB" };
        return vec![stream(&head(w, h, colors, 8, " /Filter /DCTDecode"), &image.file)];
    }
    let Some(mut pixels) = decode_png(&image.file) else {
        return vec![stream(&head(1, 1, "/DeviceGray", 8, ""), &[255])];
    };
    let of = |name: &[u8; 4]| chunks(&image.file).flatten().filter(|c| c.name == *name).flat_map(|c| c.data.to_vec()).collect::<Vec<u8>>();
    let kind = of(b"IHDR");
    let (depth, colour, interlaced) = (kind[8], kind[9], kind[12] == 1);
    if pixels.alpha.is_empty() && depth <= 8 && !interlaced {
        // PDF reads the rows of a PNG as they are.
        let palette = of(b"PLTE");
        let (colors, n) = match colour {
            0 => ("/DeviceGray".to_string(), 1),
            2 => ("/DeviceRGB".to_string(), 3),
            _ => (format!("[/Indexed /DeviceRGB {} <{}>]", palette.len() / 3 - 1, palette.iter().map(|b| format!("{b:02x}")).collect::<String>()), 1),
        };
        let filter = format!(" /Filter /FlateDecode /DecodeParms << /Predictor 15 /Colors {n} /BitsPerComponent {depth} /Columns {w} >>");
        return vec![stream(&head(w, h, &colors, depth, &filter), &of(b"IDAT"))];
    }
    let by = (1..).find(|n| w.div_ceil(*n) * h.div_ceil(*n) <= UNPACKED).unwrap_or(1);
    if by > 1 {
        pixels.rgb = smaller(&pixels.rgb, [w, h], 3, by);
        pixels.alpha = smaller(&pixels.alpha, [w, h], 1, by);
    }
    let (w, h) = (w.div_ceil(by), h.div_ceil(by));
    let packed = " /Filter /RunLengthDecode";
    if pixels.alpha.is_empty() {
        return vec![stream(&head(w, h, "/DeviceRGB", 8, packed), &run_length(&pixels.rgb))];
    }
    vec![
        stream(&head(w, h, "/DeviceRGB", 8, &format!("{packed} /SMask {next} 0 R")), &run_length(&pixels.rgb)),
        stream(&head(w, h, "/DeviceGray", 8, packed), &run_length(&pixels.alpha)),
    ]
}

/// One file with all pages. `title` is for the reader's window, `date` for the day it was made.
pub fn write(pages: &[Page], title: &str, date: Option<&str>) -> Pdf {
    let mut missing = BTreeSet::new();
    let font = |name: &str, encoding: &str| format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name}{encoding} >>");
    // Fixed objects first; then three for every page: the page, what is on it, its bookmark.
    const FIRST: usize = 10;
    let of = |i: usize| FIRST + 3 * i;
    let n = pages.len();
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", of(i))).collect();
    let made = date.and_then(stamp).map_or(String::new(), |d| format!(" /CreationDate {d}"));
    let marks = if n == 0 { String::new() } else { format!(" /First {} 0 R /Last {} 0 R", of(0) + 2, of(n - 1) + 2) };
    let mut objects = [
        format!("<< /Type /Catalog /Pages 2 0 R /Outlines 7 0 R{} >>", if n > 1 { " /PageMode /UseOutlines" } else { "" }),
        format!("<< /Type /Pages /Count {n} /Kids [{}] >>", kids.join(" ")),
        font("Helvetica", " /Encoding /WinAnsiEncoding"),
        font("Helvetica-Bold", " /Encoding /WinAnsiEncoding"),
        font("Symbol", ""),
        format!("<< /Title {} /Producer (Electura){made} >>", wide(title)),
        format!("<< /Type /Outlines /Count {n}{marks} >>"),
        font("Helvetica-Oblique", " /Encoding /WinAnsiEncoding"),
        font("Helvetica-BoldOblique", " /Encoding /WinAnsiEncoding"),
    ]
    .map(String::into_bytes)
    .to_vec();
    // Every picture is in the file once, behind the pages.
    let mut pictures: BTreeMap<&str, usize> = BTreeMap::new();
    let mut behind: Vec<Vec<u8>> = Vec::new();
    for shape in pages.iter().flat_map(|p| &p.shapes) {
        if let Shape::Picture { image: i, .. } = shape {
            let number = of(n) + behind.len();
            pictures.entry(&i.name).or_insert_with(|| {
                behind.extend(image(i, number + 1));
                number
            });
        }
    }
    for (i, page) in pages.iter().enumerate() {
        let content = draw(page, &mut missing);
        let here: BTreeSet<&str> = page.shapes.iter().filter_map(|s| if let Shape::Picture { image, .. } = s { Some(image.name.as_str()) } else { None }).collect();
        let list: String = here.iter().map(|name| format!("/P{name} {} 0 R ", pictures[name])).collect();
        let list = if list.is_empty() { list } else { format!(" /XObject << {list}>>") };
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 8 0 R /F5 9 0 R >>{list} >> /Contents {} 0 R >>",
            num(page.width * K),
            num(page.height * K),
            of(i) + 1
        ).into_bytes());
        objects.push(format!("<< /Length {} >>\nstream\n{content}endstream", content.len()).into_bytes());
        let mut mark = format!("<< /Title {} /Parent 7 0 R /Dest [{} 0 R /Fit]", wide(&page.title), of(i));
        if i > 0 {
            let _ = write!(mark, " /Prev {} 0 R", of(i - 1) + 2);
        }
        if i + 1 < n {
            let _ = write!(mark, " /Next {} 0 R", of(i + 1) + 2);
        }
        objects.push((mark + " >>").into_bytes());
    }
    objects.extend(behind);
    // The comment of high bytes tells programs that carry the file that it is not text.
    let mut data = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut starts = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        starts.push(data.len());
        data.extend(format!("{} 0 obj\n", i + 1).bytes());
        data.extend(object);
        data.extend(b"\nendobj\n");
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

#[cfg(test)]
mod tests {
    use super::*;

    fn unpacked(data: &[u8]) -> Vec<u8> {
        let (mut out, mut at) = (Vec::new(), 0);
        while data[at] != 128 {
            let n = usize::from(data[at]);
            if n < 128 {
                out.extend(&data[at + 1..at + n + 2]);
                at += n + 2;
            } else {
                out.extend(std::iter::repeat_n(data[at + 1], 257 - n));
                at += 2;
            }
        }
        assert_eq!(at + 1, data.len());
        out
    }

    #[test]
    fn runs_are_packed_and_come_back() {
        let mixed: Vec<u8> = (0..2000u32).map(|i| if i % 300 < 170 { 7 } else { (i * i % 251) as u8 }).collect();
        for data in [&b""[..], b"a", b"aa", b"aaa", b"abc", b"aabbb", &[9; 128], &[9; 129], &[9; 400], &mixed] {
            assert_eq!(unpacked(&run_length(data)), data);
        }
        assert!(run_length(&[9; 12800]).len() < 210);
    }

    #[test]
    fn a_smaller_picture_is_the_mean() {
        assert_eq!(smaller(&[0, 10, 20, 30, 40, 50], [3, 2], 1, 2), [(30 + 10 + 40) / 4, 35]);
    }
}

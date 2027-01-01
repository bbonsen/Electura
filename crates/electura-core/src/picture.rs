//! Pictures on a schematic sheet. They come from files of others, so only PNG and JPEG are taken, only
//! after a look at their structure, and only up to a size. They are never anything but pixels: what is
//! shown or written into a document is a copy with just the parts that make up the picture.

use crate::base64;
use serde::{Deserialize, Serialize};

/// The largest file of one picture, and of all pictures of an imported design together.
pub const MAX_BYTES: usize = 5 << 20;
pub const MAX_TOTAL: usize = 25 << 20;
/// The largest side and the most pixels of a picture.
pub const MAX_SIDE: u32 = 10_000;
pub const MAX_PIXELS: u64 = 25_000_000;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PictureKind {
    Png,
    Jpeg,
}

impl PictureKind {
    pub fn mime(self) -> &'static str {
        match self {
            PictureKind::Png => "image/png",
            PictureKind::Jpeg => "image/jpeg",
        }
    }
}

/// A picture file, as it was read.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Picture {
    pub kind: PictureKind,
    /// The file in base64.
    pub data: String,
}

/// What a picture file says about itself.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub kind: PictureKind,
    pub width: u32,
    pub height: u32,
    /// Pixels per inch, as KiCad takes it from the file.
    pub ppi: f64,
}

/// Without a density of its own a picture has 300 pixels per inch, as in KiCad.
const PPI: f64 = 300.0;

impl Picture {
    /// A picture from a file, its key for [`crate::Project::pictures`], and what it says.
    pub fn new(file: &[u8]) -> Result<(String, Picture, Info), String> {
        let info = check(file)?;
        Ok((key(file), Picture { kind: info.kind, data: base64::encode(file) }, info))
    }

    /// The file and what it says, if it is a picture that is safe to show.
    pub fn read(&self) -> Result<(Vec<u8>, Info), String> {
        if self.data.len() > MAX_BYTES.div_ceil(3) * 4 {
            return Err(too_large());
        }
        let file = base64::decode(&self.data)?;
        let info = check(&file)?;
        if info.kind != self.kind {
            return Err("the picture is of another kind than it says".into());
        }
        Ok((file, info))
    }
}

/// The name of a picture follows from its contents, so the same picture is stored once. This tells
/// pictures apart; it does not protect against pictures made to have the same name.
fn key(file: &[u8]) -> String {
    let hash = file.iter().fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128, |h, b| (h ^ u128::from(*b)).wrapping_mul(0x0100_0000_0000_0000_0000_013b));
    format!("{hash:032x}")
}

fn too_large() -> String {
    format!("the picture is larger than {} MB", MAX_BYTES >> 20)
}

fn check(file: &[u8]) -> Result<Info, String> {
    if file.len() > MAX_BYTES {
        return Err(too_large());
    }
    let info = match file {
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => png(file)?,
        [0xff, 0xd8, 0xff, ..] => jpeg(file)?,
        [b'B', b'M', ..] => return Err("it is a BMP, and only PNG and JPEG are taken".into()),
        [b'G', b'I', b'F', ..] => return Err("it is a GIF, and only PNG and JPEG are taken".into()),
        _ => return Err("it is not a PNG or JPEG".into()),
    };
    if info.width == 0 || info.height == 0 {
        return Err("the picture is empty".into());
    }
    if info.width > MAX_SIDE || info.height > MAX_SIDE || u64::from(info.width) * u64::from(info.height) > MAX_PIXELS {
        return Err(format!("the picture has {} × {} pixels, which is too many", info.width, info.height));
    }
    Ok(info)
}

/// Only what makes up the picture: no comments, colour profiles, animation or data behind the end, and
/// none of the ways to say that a picture is to be turned, which KiCad does not follow either.
pub fn plain(file: &[u8], kind: PictureKind) -> Vec<u8> {
    match kind {
        PictureKind::Png => {
            let mut out = file[..8].to_vec();
            for c in chunks(file).flatten() {
                if matches!(&c.name, b"IHDR" | b"PLTE" | b"tRNS" | b"IDAT" | b"IEND") {
                    out.extend(c.whole);
                }
            }
            out
        }
        PictureKind::Jpeg => {
            let mut out = file[..2].to_vec();
            for s in Segments::new(file).flatten() {
                // APP0 is the heading, and APP14 tells how the colours are written.
                if !matches!(s.marker, 0xe1..=0xed | 0xef | 0xfe) {
                    out.extend(s.whole);
                }
            }
            out
        }
    }
}

fn damaged() -> String {
    "the picture is damaged".into()
}

fn number(b: &[u8]) -> u32 {
    b.iter().fold(0, |n, b| n << 8 | u32::from(*b))
}

// PNG (ISO/IEC 15948) ---------------------------------------------------------------------------

pub struct Chunk<'a> {
    pub name: [u8; 4],
    pub data: &'a [u8],
    whole: &'a [u8],
}

/// The chunks of a PNG, up to its end. An error when it is cut off.
pub fn chunks(file: &[u8]) -> impl Iterator<Item = Result<Chunk<'_>, String>> {
    let mut rest = file.get(8..).unwrap_or_default();
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let head = rest.get(..8).map(|h| (number(&h[..4]) as usize, [h[4], h[5], h[6], h[7]]));
        let Some((name, whole)) = head.and_then(|(n, name)| Some((name, rest.get(..n.checked_add(12)?)?))) else {
            rest = &[];
            return Some(Err(damaged()));
        };
        rest = if &name == b"IEND" { &[] } else { &rest[whole.len()..] };
        Some(Ok(Chunk { name, data: &whole[8..whole.len() - 4], whole }))
    })
}

fn png(file: &[u8]) -> Result<Info, String> {
    let mut info: Option<Info> = None;
    let (mut palette, mut data, mut end) = (false, false, false);
    let mut indexed = false;
    for chunk in chunks(file) {
        let c = chunk?;
        match (&c.name, &info) {
            (b"IHDR", None) if c.data.len() == 13 => {
                let [depth, colour, packing, filter, interlace] = [c.data[8], c.data[9], c.data[10], c.data[11], c.data[12]];
                let fits = match colour {
                    0 => matches!(depth, 1 | 2 | 4 | 8 | 16),
                    3 => matches!(depth, 1 | 2 | 4 | 8),
                    2 | 4 | 6 => matches!(depth, 8 | 16),
                    _ => false,
                };
                if !fits || packing != 0 || filter != 0 || interlace > 1 {
                    return Err(damaged());
                }
                indexed = colour == 3;
                info = Some(Info { kind: PictureKind::Png, width: number(&c.data[..4]), height: number(&c.data[4..8]), ppi: PPI });
            }
            (_, None) | (b"IHDR", _) => return Err(damaged()),
            (b"PLTE", _) => palette = !c.data.is_empty() && c.data.len() <= 768 && c.data.len().is_multiple_of(3),
            (b"IDAT", _) => data = true,
            (b"IEND", _) => end = true,
            (b"pHYs", _) if c.data.len() == 9 && c.data[8] == 1 => {
                // KiCad reads whole pixels per centimetre.
                let per_inch = (f64::from(number(&c.data[..4]) / 100) * 2.54).round();
                if let (true, Some(i)) = (per_inch > 0.0, info.as_mut()) {
                    i.ppi = per_inch;
                }
            }
            _ => {}
        }
    }
    info.filter(|_| data && end && (palette || !indexed)).ok_or_else(damaged)
}

// JPEG (ITU T.81, JFIF) -------------------------------------------------------------------------

struct Segment<'a> {
    marker: u8,
    /// What follows the length.
    data: &'a [u8],
    /// From the marker, for a scan with the coded picture behind it.
    whole: &'a [u8],
}

struct Segments<'a> {
    rest: &'a [u8],
}

impl Segments<'_> {
    fn new(file: &[u8]) -> Segments<'_> {
        Segments { rest: file.get(2..).unwrap_or_default() }
    }
}

impl<'a> Iterator for Segments<'a> {
    type Item = Result<Segment<'a>, String>;

    fn next(&mut self) -> Option<Self::Item> {
        // A marker may have more than one 0xff before it.
        while let [0xff, 0xff, tail @ ..] = self.rest {
            self.rest = &self.rest[self.rest.len() - tail.len() - 1..];
        }
        let rest = self.rest;
        if rest.is_empty() {
            return None;
        }
        self.rest = &[];
        let [0xff, marker, tail @ ..] = rest else {
            return Some(Err(damaged()));
        };
        if *marker == 0xd9 {
            return Some(Ok(Segment { marker: *marker, data: &[], whole: &rest[..2] }));
        }
        let Some(data) = tail.get(..2).map(|n| number(n) as usize).filter(|n| *n >= 2).and_then(|n| tail.get(2..n)) else {
            return Some(Err(damaged()));
        };
        let mut length = 4 + data.len();
        if *marker == 0xda {
            // The coded picture lasts until a marker that is not a restart; 0xff00 stands for 0xff.
            let coded = &rest[length..];
            length += coded.windows(2).position(|w| w[0] == 0xff && !matches!(w[1], 0 | 0xff | 0xd0..=0xd7)).unwrap_or(coded.len());
        }
        self.rest = &rest[length..];
        Some(Ok(Segment { marker: *marker, data, whole: &rest[..length] }))
    }
}

/// How many colours a JPEG has: 1 or 3.
pub fn components(file: &[u8]) -> Option<u8> {
    Segments::new(file).flatten().find(|s| matches!(s.marker, 0xc0..=0xc2)).and_then(|s| s.data.get(5).copied())
}

fn jpeg(file: &[u8]) -> Result<Info, String> {
    let mut info: Option<Info> = None;
    let mut ppi = PPI;
    let mut scan = false;
    for segment in Segments::new(file) {
        let s = segment?;
        match s.marker {
            0xc0..=0xc2 if info.is_none() && s.data.len() >= 6 => {
                if s.data[0] != 8 || !matches!(s.data[5], 1 | 3) {
                    return Err("the JPEG has colours for printing, which are not supported".into());
                }
                info = Some(Info { kind: PictureKind::Jpeg, width: number(&s.data[3..5]), height: number(&s.data[1..3]), ppi: PPI });
            }
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => return Err("this way of packing a JPEG is not supported".into()),
            0xe0 if s.data.starts_with(b"JFIF\0") && s.data.len() >= 12 => {
                let density = f64::from(number(&s.data[8..10]));
                ppi = match s.data[7] {
                    _ if density == 0.0 => PPI,
                    1 => density,
                    2 => (density * 2.54).round(),
                    _ => PPI,
                };
            }
            0xda => scan = true,
            _ => {}
        }
    }
    // A missing end is common and harmless.
    info.filter(|_| scan).map(|i| Info { ppi, ..i }).ok_or_else(damaged)
}

// Pixels ----------------------------------------------------------------------------------------

/// Decoded pixels, 8 bits each, for a document that cannot take a PNG as it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels {
    pub width: usize,
    pub height: usize,
    /// Red, green and blue.
    pub rgb: Vec<u8>,
    /// How opaque each pixel is; empty when all are.
    pub alpha: Vec<u8>,
}

/// Decode a PNG that [`Picture::read`] has accepted.
pub fn decode_png(file: &[u8]) -> Option<Pixels> {
    let (mut head, mut palette, mut clear, mut packed): (&[u8], &[u8], &[u8], Vec<u8>) = (&[], &[], &[], Vec::new());
    for c in chunks(file).flatten() {
        match &c.name {
            b"IHDR" => head = c.data,
            b"PLTE" => palette = c.data,
            b"tRNS" => clear = c.data,
            b"IDAT" => packed.extend(c.data),
            _ => {}
        }
    }
    let (width, height) = (number(head.get(..4)?) as usize, number(head.get(4..8)?) as usize);
    let (depth, colour, interlaced) = (usize::from(head[8]), head[9], *head.get(12)? == 1);
    let samples = match colour {
        2 => 3,
        4 => 2,
        6 => 4,
        _ => 1,
    };
    // Where the first pixel of each pass is, and how far apart its pixels are.
    let passes: &[[usize; 4]] = if interlaced { &[[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4], [0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]] } else { &[[0, 0, 1, 1]] };
    let sizes: Vec<[usize; 2]> = passes.iter().map(|[x, y, dx, dy]| [(width + dx - 1 - x) / dx, (height + dy - 1 - y) / dy]).collect();
    let row_bytes = |w: usize| (w * samples * depth).div_ceil(8);
    let total: usize = sizes.iter().filter(|s| s[0] > 0).map(|s| (row_bytes(s[0]) + 1) * s[1]).sum();
    let mut raw = crate::inflate::unpack(&packed, total)?;
    if raw.len() != total {
        return None;
    }
    let opaque = clear.is_empty() && colour < 4;
    let mut out = Pixels { width, height, rgb: vec![0; width * height * 3], alpha: if opaque { Vec::new() } else { vec![255; width * height] } };
    let step = (samples * depth).div_ceil(8);
    let mut at = 0;
    for ([x0, y0, dx, dy], [w, h]) in passes.iter().zip(sizes) {
        if w == 0 {
            continue;
        }
        let n = row_bytes(w);
        for row in 0..h {
            let (before, here) = raw.split_at_mut(at);
            let above: &[u8] = if row == 0 { &[] } else { &before[at - n..] };
            let (filter, line) = (here[0], &mut here[1..=n]);
            for i in 0..n {
                let a = if i >= step { line[i - step] } else { 0 };
                let b = above.get(i).copied().unwrap_or(0);
                let c = if i >= step { above.get(i - step).copied().unwrap_or(0) } else { 0 };
                let guess = match filter {
                    0 => 0,
                    1 => a,
                    2 => b,
                    3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                    4 => {
                        let p = i16::from(a) + i16::from(b) - i16::from(c);
                        let (pa, pb, pc) = ((p - i16::from(a)).abs(), (p - i16::from(b)).abs(), (p - i16::from(c)).abs());
                        if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                    }
                    _ => return None,
                };
                line[i] = line[i].wrapping_add(guess);
            }
            // A sample as it is written, which is what the transparent colour is compared with.
            let sample = |i: usize| match depth {
                8 => u16::from(line[i]),
                16 => u16::from(line[2 * i]) << 8 | u16::from(line[2 * i + 1]),
                _ => u16::from(line[i * depth / 8] >> (8 - depth - i * depth % 8)) & ((1 << depth) - 1),
            };
            let eight = |v: u16| match depth {
                16 => (v >> 8) as u8,
                _ => (usize::from(v) * 255 / ((1 << depth) - 1)) as u8,
            };
            for i in 0..w {
                let to = (y0 + row * dy) * width + x0 + i * dx;
                let s = |k: usize| sample(i * samples + k);
                let (rgb, alpha) = match colour {
                    3 => {
                        let p = usize::from(s(0));
                        let c = palette.get(3 * p..3 * p + 3).unwrap_or(&[0, 0, 0]);
                        ([c[0], c[1], c[2]], clear.get(p).copied().unwrap_or(255))
                    }
                    0 | 4 => {
                        let seen = if colour == 4 { eight(s(1)) } else { hidden(clear, &[s(0)]) };
                        ([eight(s(0)); 3], seen)
                    }
                    _ => {
                        let seen = if colour == 6 { eight(s(3)) } else { hidden(clear, &[s(0), s(1), s(2)]) };
                        ([eight(s(0)), eight(s(1)), eight(s(2))], seen)
                    }
                };
                out.rgb[3 * to..3 * to + 3].copy_from_slice(&rgb);
                if !opaque {
                    out.alpha[to] = alpha;
                }
            }
            // The next row looks at this one without its first byte, so that byte must not be in between.
            at += n + 1;
        }
    }
    Some(out)
}

/// 0 for the one colour that is transparent, 255 for any other.
fn hidden(clear: &[u8], colour: &[u16]) -> u8 {
    let same = clear.len() == 2 * colour.len() && colour.iter().zip(clear.as_chunks::<2>().0).all(|(c, b)| *c == u16::from_be_bytes(*b));
    if same { 0 } else { 255 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        [&(data.len() as u32).to_be_bytes()[..], name, data, &[0; 4]].concat()
    }

    /// Rows with their filter bytes, packed without compression.
    fn zlib(raw: &[u8]) -> Vec<u8> {
        let n = raw.len() as u16;
        [&[0x78, 1, 1][..], &n.to_le_bytes(), &(!n).to_le_bytes(), raw, &[0; 4]].concat()
    }

    fn png_of(w: u32, h: u32, kind: [u8; 2], interlace: u8, extra: &[Vec<u8>], raw: &[u8]) -> Vec<u8> {
        let head = [&w.to_be_bytes()[..], &h.to_be_bytes(), &kind, &[0, 0, interlace]].concat();
        [b"\x89PNG\r\n\x1a\n".to_vec(), chunk(b"IHDR", &head), extra.concat(), chunk(b"IDAT", &zlib(raw)), chunk(b"IEND", b"")].concat()
    }

    fn jpeg_of(frame: u8, components: u8, app: &[u8]) -> Vec<u8> {
        let segment = |m: u8, d: &[u8]| [&[0xff, m][..], &(d.len() as u16 + 2).to_be_bytes(), d].concat();
        [vec![0xff, 0xd8], app.to_vec(), segment(frame, &[8, 0, 20, 0, 30, components, 1, 0x11, 0]), segment(0xda, &[1, 1, 0, 0, 63, 0]), vec![1, 0xff, 0, 2, 0xff, 0xd0, 3, 0xff, 0xd9]].concat()
    }

    #[test]
    fn a_picture_says_its_size_and_density() {
        let phys = |n: u32, unit: u8| chunk(b"pHYs", &[&n.to_be_bytes()[..], &n.to_be_bytes(), &[unit]].concat());
        let of = |extra: &[Vec<u8>]| Picture::new(&png_of(2, 1, [8, 2], 0, extra, &[0; 7])).unwrap().2;
        assert_eq!(of(&[]), Info { kind: PictureKind::Png, width: 2, height: 1, ppi: 300.0 });
        // 72, 150 and 300 per inch, as KiCad 10 makes of them.
        assert_eq!([2835, 5906, 11811].map(|n| of(&[phys(n, 1)]).ppi), [71.0, 150.0, 300.0]);
        assert_eq!((of(&[phys(5906, 0)]).ppi, of(&[phys(0, 1)]).ppi), (300.0, 300.0));
        let jfif = |unit: u8, n: u8| [&[0xff, 0xe0, 0, 16][..], b"JFIF\0", &[1, 1, unit, 0, n, 0, n, 0, 0]].concat();
        let of = |app: &[u8]| Picture::new(&jpeg_of(0xc0, 3, app)).unwrap().2;
        assert_eq!(of(&[]), Info { kind: PictureKind::Jpeg, width: 30, height: 20, ppi: 300.0 });
        assert_eq!([jfif(1, 150), jfif(2, 40), jfif(0, 1), jfif(1, 0)].map(|a| of(&a).ppi), [150.0, 102.0, 300.0, 300.0]);
    }

    #[test]
    fn only_sound_pictures_are_taken() {
        let says = |file: &[u8]| Picture::new(file).map(|_| ()).unwrap_err();
        for (file, word) in [(&b"<svg onload='x()'/>"[..], "not a PNG or JPEG"), (b"", "not a PNG"), (b"GIF89a", "GIF"), (b"BM1234", "BMP"), (b"\x89PNG\r\n\x1a\n", "damaged")] {
            assert!(says(file).contains(word), "{}", says(file));
        }
        let good = png_of(2, 1, [8, 2], 0, &[], &[0; 7]);
        for end in 8..good.len() {
            says(&good[..end]);
        }
        assert!(says(&png_of(0, 1, [8, 2], 0, &[], &[0])).contains("empty"));
        assert!(says(&png_of(20_000, 1, [8, 2], 0, &[], &[0])).contains("too many"));
        assert!(says(&png_of(9000, 9000, [8, 2], 0, &[], &[0])).contains("too many"));
        assert!(says(&png_of(1, 1, [8, 3], 0, &[], &[0, 0])).contains("damaged"), "a palette is missing");
        assert!(says(&png_of(1, 1, [4, 2], 0, &[], &[0, 0])).contains("damaged"));
        assert!(says(&[good.clone(), vec![0; MAX_BYTES]].concat()).contains("larger than 5 MB"));
        assert!(says(&jpeg_of(0xc0, 4, &[])).contains("printing"));
        assert!(says(&jpeg_of(0xc9, 3, &[])).contains("packing"));
        let jpeg = jpeg_of(0xc2, 1, &[]);
        says(&jpeg[..12]);
        let (_, mut p, _) = Picture::new(&jpeg).unwrap();
        assert!(p.read().is_ok());
        p.kind = PictureKind::Png;
        assert!(p.read().is_err());
        assert!(Picture { kind: PictureKind::Png, data: "data:text/html,<b>".into() }.read().is_err());
    }

    #[test]
    fn what_is_shown_has_only_the_picture_in_it() {
        let file = [png_of(2, 1, [8, 2], 0, &[chunk(b"tEXt", b"note\0<script>"), chunk(b"acTL", &[0; 8])], &[0; 7]), b"<html>".to_vec()].concat();
        let (key, picture, info) = Picture::new(&file).unwrap();
        assert_eq!((key.len(), picture.read().unwrap().0 == file), (32, true), "the file itself is kept for the way back");
        let shown = plain(&file, info.kind);
        assert_eq!(shown, png_of(2, 1, [8, 2], 0, &[], &[0; 7]));
        // The turn a camera notes down, and a comment.
        let exif = [&[0xff, 0xe1, 0, 10][..], b"Exif\0\0MM", &[0xff, 0xfe, 0, 4, b'h', b'i']].concat();
        let file = [jpeg_of(0xc0, 3, &exif), b"<html>".to_vec()].concat();
        assert!(Picture::new(&file).is_ok());
        assert_eq!(plain(&file, PictureKind::Jpeg), jpeg_of(0xc0, 3, &[]));
        assert_ne!(Picture::new(&file).unwrap().0, Picture::new(&jpeg_of(0xc0, 3, &[])).unwrap().0);
    }

    #[test]
    fn pixels_of_every_kind_of_png() {
        let trns = |d: &[u8]| chunk(b"tRNS", d);
        // All five filters, grey.
        let raw = [0, 10, 20, 1, 5, 5, 2, 1, 1, 3, 4, 4, 4, 1, 1];
        let p = decode_png(&png_of(2, 5, [8, 0], 0, &[], &raw)).unwrap();
        assert_eq!(p.rgb.chunks(3).map(|c| c[0]).collect::<Vec<_>>(), [10, 20, 5, 10, 6, 11, 7, 13, 8, 14]);
        assert!(p.alpha.is_empty());
        // A palette with 2 bits per pixel, of which the first colour is half transparent.
        let plte = chunk(b"PLTE", &[255, 0, 0, 0, 255, 0, 0, 0, 255]);
        let p = decode_png(&png_of(3, 1, [2, 3], 0, &[plte, trns(&[128])], &[0, 0b00_01_10_00])).unwrap();
        assert_eq!((p.rgb, p.alpha), (vec![255, 0, 0, 0, 255, 0, 0, 0, 255], vec![128, 255, 255]));
        // Colours with a transparent one, and with their own transparency in 16 bits.
        let p = decode_png(&png_of(2, 1, [8, 2], 0, &[trns(&[0, 1, 0, 2, 0, 3])], &[0, 1, 2, 3, 4, 5, 6])).unwrap();
        assert_eq!(p.alpha, [0, 255]);
        let p = decode_png(&png_of(1, 1, [16, 6], 0, &[], &[0, 1, 9, 2, 9, 3, 9, 4, 9])).unwrap();
        assert_eq!((p.rgb, p.alpha), (vec![1, 2, 3], vec![4]));
        // Interlaced, 3 by 3: passes of one pixel, one (the fifth starts in row 2), and so on.
        let p = decode_png(&png_of(3, 3, [8, 0], 1, &[], &[0, 1, 0, 3, 0, 7, 9, 0, 2, 0, 8, 0, 4, 5, 6])).unwrap();
        assert_eq!(p.rgb.chunks(3).map(|c| c[0]).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6, 7, 8, 9]);
        // Too little or too much data.
        assert_eq!((decode_png(&png_of(2, 2, [8, 0], 0, &[], &[0; 5])), decode_png(&png_of(1, 1, [8, 0], 0, &[], &[0; 5]))), (None, None));
    }
}

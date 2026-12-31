//! What is in the streams: lists of properties as text (`|RECORD=1|X=100|…`), each behind its
//! length, and binary records.

use std::collections::HashMap;

/// Most properties of one record. The settings of a board are the longest, with some ten thousand.
const MAX_PROPS: usize = 200_000;

/// A list of properties. Names count without regard to case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Props(HashMap<String, String>);

impl Props {
    /// Read `|NAME=value|NAME=value`, up to the first zero byte. Texts are in the code page of
    /// Western Windows; a text it does not have stands beside it a second time, as `%UTF8%NAME` or
    /// as the numbers of its characters in `UNICODE__NAME`. Where a name comes twice, the last one counts.
    pub fn parse(bytes: &[u8]) -> Props {
        let bytes = bytes.iter().position(|b| *b == 0).map_or(bytes, |end| &bytes[..end]);
        let mut map: HashMap<String, String> = HashMap::new();
        let mut better: Vec<(String, String)> = Vec::new();
        for item in bytes.split(|b| *b == b'|').take(MAX_PROPS) {
            let Some(eq) = item.iter().position(|b| *b == b'=') else { continue };
            let name = western(&item[..eq]).trim().to_uppercase();
            let value = &item[eq + 1..];
            if let Some(name) = name.strip_prefix("%UTF8%") {
                better.push((name.to_string(), String::from_utf8_lossy(value).trim_end_matches(['\r', '\n']).to_string()));
            } else if let Some(name) = name.strip_prefix("UNICODE__") {
                let units: Vec<u16> = western(value).split(',').filter_map(|n| n.trim().parse().ok()).collect();
                better.push((name.to_string(), String::from_utf16_lossy(&units)));
            } else {
                map.insert(name, western(value).trim_end_matches(['\r', '\n']).to_string());
            }
        }
        map.extend(better);
        Props(map)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    /// The text, empty when it is not there.
    pub fn text(&self, name: &str) -> &str {
        self.get(name).unwrap_or("")
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub fn int(&self, name: &str) -> i64 {
        self.get(name).and_then(|v| v.trim().parse().ok()).unwrap_or(0)
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.get(name).and_then(|v| v.trim().replace(',', ".").parse::<f64>().ok()).filter(|v| v.is_finite())
    }

    /// `T` in schematics, `TRUE` in boards.
    pub fn yes(&self, name: &str) -> bool {
        self.get(name).is_some_and(|v| v.eq_ignore_ascii_case("T") || v.eq_ignore_ascii_case("TRUE"))
    }

    /// A length on a sheet, in units of 10 mil, with the part behind the point in a property of its own.
    pub fn unit(&self, name: &str) -> f64 {
        within(self.int(name) as f64 + self.int(&format!("{name}_FRAC")) as f64 / 100_000.0)
    }

    /// A length on a board, written as `12.5mil`, in millimetres.
    pub fn mm(&self, name: &str) -> Option<f64> {
        let text = self.get(name)?.trim();
        let lower = text.to_ascii_lowercase();
        let (digits, scale) = if let Some(d) = lower.strip_suffix("mil") {
            (d, 0.0254)
        } else if let Some(d) = lower.strip_suffix("mm") {
            (d, 1.0)
        } else {
            (lower.as_str(), 0.0254)
        };
        digits.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| within(v * scale))
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
}

/// Keep wild numbers of a damaged file out of the geometry.
fn within(v: f64) -> f64 {
    v.clamp(-1e6, 1e6)
}

/// Text in the code page Windows-1252.
pub fn western(bytes: &[u8]) -> String {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–',
        '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    bytes.iter().map(|b| if (0x80..0xA0).contains(b) { HIGH[usize::from(*b) - 0x80] } else { char::from(*b) }).collect()
}

/// Text for Windows-1252; `None` when it has a character that is not in it.
pub fn to_western(text: &str) -> Option<Vec<u8>> {
    text.chars()
        .map(|c| match u8::try_from(c) {
            Ok(b) if !(0x80..0xA0).contains(&b) => Some(b),
            _ => (0x80..0xA0u8).find(|b| western(&[*b]).starts_with(c)),
        })
        .collect()
}

/// A stream cut into its blocks: four bytes of length, of which the highest is a mark of its own
/// (1: the block is binary).
pub struct Blocks<'a> {
    data: &'a [u8],
    /// The stream ended in the middle of a block.
    pub cut: bool,
}

impl<'a> Blocks<'a> {
    pub fn new(data: &'a [u8]) -> Blocks<'a> {
        Blocks { data, cut: false }
    }

    /// What is left of the stream.
    pub fn rest(&self) -> &'a [u8] {
        self.data
    }

    pub fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.data.split_first()?;
        self.data = rest;
        Some(*first)
    }

    pub fn jump(&mut self, n: usize) {
        self.data = self.data.get(n..).unwrap_or_default();
    }

    /// A short text inside a block, behind one byte of length.
    pub fn text(&mut self) -> Option<String> {
        let (_, block) = self.next()?;
        Some(short_text(block))
    }
}

/// A text behind one byte of length.
pub fn short_text(block: &[u8]) -> String {
    let n = usize::from(block.first().copied().unwrap_or(0));
    western(block.get(1..=n).or_else(|| block.get(1..)).unwrap_or_default())
}

impl<'a> Iterator for Blocks<'a> {
    type Item = (u8, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        if self.data.is_empty() {
            return None;
        }
        let head = self.data.get(..4).map(|h| u32::from_le_bytes([h[0], h[1], h[2], h[3]]));
        let block = head.and_then(|h| Some(((h >> 24) as u8, self.data.get(4..4 + (h & 0xFF_FFFF) as usize)?)));
        match block {
            Some((_, b)) => self.data = &self.data[4 + b.len()..],
            None => (self.cut, self.data) = (true, &[]),
        }
        block
    }
}

/// Numbers at fixed places in a binary record. Records grow with every version of Altium, so what a
/// short record does not have is `None`.
#[derive(Clone, Copy)]
pub struct Fields<'a>(pub &'a [u8]);

impl Fields<'_> {
    fn bytes<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        self.0.get(at..at.checked_add(N)?)?.try_into().ok()
    }

    pub fn u8(&self, at: usize) -> Option<u8> {
        self.0.get(at).copied()
    }

    /// The number of a net, a component or a polygon; the highest number means none.
    pub fn index(&self, at: usize) -> Option<usize> {
        self.bytes(at).map(u16::from_le_bytes).filter(|n| *n != u16::MAX).map(usize::from)
    }

    pub fn u16(&self, at: usize) -> Option<u16> {
        self.bytes(at).map(u16::from_le_bytes)
    }

    pub fn i16(&self, at: usize) -> Option<i16> {
        self.bytes(at).map(i16::from_le_bytes)
    }

    pub fn u32(&self, at: usize) -> Option<u32> {
        self.bytes(at).map(u32::from_le_bytes)
    }

    pub fn i32(&self, at: usize) -> Option<i32> {
        self.bytes(at).map(i32::from_le_bytes)
    }

    pub fn f64(&self, at: usize) -> Option<f64> {
        self.bytes(at).map(f64::from_le_bytes).filter(|v| v.is_finite()).map(|v| v.clamp(-1e12, 1e12))
    }

    /// A length in ten-thousandths of a mil, in millimetres.
    pub fn mm(&self, at: usize) -> Option<f64> {
        self.i32(at).map(|v| f64::from(v) * MM)
    }

    /// A place on the board, with y down.
    pub fn point(&self, at: usize) -> Option<[f64; 2]> {
        Some([self.mm(at)?, -self.mm(at + 4)?])
    }
}

/// Millimetres in the unit of binary records, a ten-thousandth of a mil.
pub const MM: f64 = 2.54e-6;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_know_their_better_spelling() {
        let p = Props::parse("|RECORD=41|Name=Comment|TEXT=1\u{b5}F|%UTF8%TEXT=1ÎŒF|LOCATION.X=12|LOCATION.X_FRAC=50000|ISHIDDEN=T\0rest".as_bytes());
        assert_eq!((p.int("RECORD"), p.text("NAME"), p.unit("LOCATION.X"), p.yes("ISHIDDEN")), (41, "Comment", 12.5, true));
        assert_eq!(p.text("TEXT"), "1ÎŒF");
        let p = Props::parse(b"|A=\x80 5|UNICODE=EXISTS|B=?|UNICODE__B=937,49|GAP=8mil|W=0.2mm\0");
        assert_eq!((p.text("A"), p.text("B")), ("€ 5", "Ω1"));
        assert!((p.mm("GAP").unwrap() - 0.2032).abs() < 1e-12 && p.mm("W") == Some(0.2));
        assert_eq!(to_western("€ 5µ"), Some(b"\x80 5\xb5".to_vec()));
        assert_eq!(to_western("Ω"), None);
    }

    #[test]
    fn blocks_end_with_the_stream() {
        let mut b = Blocks::new(&[2, 0, 0, 1, 7, 8, 200, 0, 0, 0, 1]);
        assert_eq!(b.next(), Some((1, &[7u8, 8][..])));
        assert!(b.next().is_none() && b.cut);
        assert_eq!(short_text(&[9, b'a']), "a");
        assert_eq!(short_text(&[]), "");
    }
}

//! KiCad text markup in net names.
//!
//! KiCad writes an overbar as `~{RESET}`, sub- and superscripts as `_{x}` and `^{x}`, and escapes
//! characters with a special meaning as `{slash}`, `{colon}` … Electura has no text markup, and
//! braces mean a bus group there (`I2C{SDA,SCL}`), so label texts are translated both ways:
//!
//! | KiCad            | Electura      |
//! |------------------|---------------|
//! | `~{RESET}`       | `~RESET`      |
//! | `D0{slash}RX`    | `D0/RX`       |
//! | `I2C{SDA SCL}`   | `I2C{SDA SCL}` (import), from `I2C{SDA,SCL}` (export) |

/// KiCad's `{name}` escapes and the characters they stand for.
const ESCAPES: [(&str, char); 14] = [
    ("slash", '/'),
    ("backslash", '\\'),
    ("colon", ':'),
    ("dblquote", '"'),
    ("quote", '\''),
    ("lt", '<'),
    ("gt", '>'),
    ("bar", '|'),
    ("comma", ','),
    ("space", ' '),
    ("dollar", '$'),
    ("tab", '\t'),
    ("return", '\n'),
    ("brace", '{'),
];

/// Index of the `}` that closes the `{` at `open`.
fn closing_brace(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in chars.iter().enumerate().skip(open) {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Translate a KiCad net name (label text, sheet pin name, power symbol value) to Electura.
pub(crate) fn name_from_kicad(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if matches!(c, '~' | '_' | '^') && chars.get(i + 1) == Some(&'{') {
            // Markup: keep the marker, drop the braces.
            if let Some(close) = closing_brace(&chars, i + 1) {
                let inner: String = chars[i + 2..close].iter().collect();
                out.push(c);
                out.push_str(&name_from_kicad(&inner));
                i = close + 1;
                continue;
            }
        } else if c == '{' {
            if let Some(close) = closing_brace(&chars, i) {
                let inner: String = chars[i + 1..close].iter().collect();
                if let Some((_, ch)) = ESCAPES.iter().find(|(name, _)| *name == inner) {
                    out.push(*ch);
                } else {
                    // A bus group: keep the braces, translate the members.
                    out.push('{');
                    out.push_str(&name_from_kicad(&inner));
                    out.push('}');
                }
                i = close + 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Translate an Electura net name to KiCad: the inverse of [`name_from_kicad`].
pub(crate) fn name_to_kicad(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut depth = 0usize;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '~' => {
                // `~NAME` → `~{NAME}` (overbar over the following word).
                let end = (i + 1..chars.len()).find(|&j| !(chars[j].is_alphanumeric() || chars[j] == '_')).unwrap_or(chars.len());
                if end > i + 1 {
                    out.push_str("~{");
                    out.extend(&chars[i + 1..end]);
                    out.push('}');
                    i = end;
                    continue;
                }
                out.push(c);
            }
            '/' => out.push_str("{slash}"),
            '{' => {
                depth += 1;
                out.push(c);
            }
            '}' => {
                depth = depth.saturating_sub(1);
                out.push(c);
            }
            // KiCad separates the members of a bus group with spaces.
            ',' if depth > 0 => {
                if !out.ends_with(' ') {
                    out.push(' ');
                }
                if chars.get(i + 1) == Some(&' ') {
                    i += 1;
                }
            }
            _ => out.push(c),
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_markup_and_escapes() {
        assert_eq!(name_from_kicad("~{RESET}"), "~RESET");
        assert_eq!(name_from_kicad("RD/~{WR}"), "RD/~WR");
        assert_eq!(name_from_kicad("D0{slash}RX"), "D0/RX");
        assert_eq!(name_from_kicad("V_{REF}"), "V_REF");
        assert_eq!(name_from_kicad("plain"), "plain");
        assert_eq!(name_from_kicad("D[0..7]"), "D[0..7]");
        assert_eq!(name_from_kicad("I2C{SDA SCL ~{INT}}"), "I2C{SDA SCL ~INT}");
        assert_eq!(name_from_kicad("odd{"), "odd{");
    }

    #[test]
    fn translates_back() {
        assert_eq!(name_to_kicad("~RESET"), "~{RESET}");
        assert_eq!(name_to_kicad("RD/~WR"), "RD{slash}~{WR}");
        assert_eq!(name_to_kicad("D0/RX"), "D0{slash}RX");
        assert_eq!(name_to_kicad("I2C{SDA,SCL}"), "I2C{SDA SCL}");
        assert_eq!(name_to_kicad("I2C{SDA, SCL, ~INT}"), "I2C{SDA SCL ~{INT}}");
        assert_eq!(name_to_kicad("D[0..7]"), "D[0..7]");
        assert_eq!(name_to_kicad("a~"), "a~");
        for name in ["~{RESET}", "D0{slash}RX", "*D13", "+3V3", "I2C{SDA SCL}"] {
            assert_eq!(name_to_kicad(&name_from_kicad(name)), name);
        }
    }
}

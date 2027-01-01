//! Numbers as people and files write them.
//!
//! The two disagree about one letter: on a schematic `1M` is a million, in a SPICE file it is a
//! thousandth, and a million is `1Meg`. So there is a reader for each.

/// A number in a SPICE file: `4.7k`, `10uF`, `1Meg`, `2.2E-6`. Letters after the factor are a unit and
/// say nothing.
pub fn spice(text: &str) -> Option<f64> {
    let t = text.trim();
    let (number, rest) = split(t)?;
    let rest = rest.to_ascii_lowercase();
    let scale = match rest.as_bytes().first() {
        None => 1.0,
        Some(b'm') if rest.starts_with("meg") => 1e6,
        Some(b'm') if rest.starts_with("mil") => 25.4e-6,
        Some(c) => match c {
            b't' => 1e12,
            b'g' => 1e9,
            b'k' => 1e3,
            b'm' => 1e-3,
            b'u' => 1e-6,
            b'n' => 1e-9,
            b'p' => 1e-12,
            b'f' => 1e-15,
            b'a' if rest.len() == 1 => 1e-18,
            c if c.is_ascii_alphabetic() => 1.0,
            _ => return micro(&rest).then_some(number * 1e-6),
        },
    };
    rest.chars().all(|c| c.is_ascii_alphanumeric() || "_%.Ωµμ".contains(c)).then_some(number * scale)
}

fn micro(rest: &str) -> bool {
    rest.starts_with(['µ', 'μ'])
}

/// The number at the start of a text, and what is left.
fn split(t: &str) -> Option<(f64, &str)> {
    let b = t.as_bytes();
    let mut i = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    let digits = |mut i: usize| {
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let first = i;
    i = digits(i);
    let mut any = i - first;
    if b.get(i) == Some(&b'.') {
        let from = i + 1;
        i = digits(from);
        any += i - from;
    }
    if any == 0 {
        return None;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let sign = i + 1 + usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
        if b.get(sign).is_some_and(u8::is_ascii_digit) {
            i = digits(sign);
        }
    }
    let v: f64 = t[..i].parse().ok()?;
    v.is_finite().then_some((v, &t[i..]))
}

/// A value on a schematic: `4k7`, `100n`, `10 µF`, `4R7`, `1M`, `100nF/50V X7R`, `10k 1%`, `0,1u`. `unit`
/// is the letter of the unit: `F`, `H`, `R` (ohms), `V`, `A`, `Hz`.
pub fn schematic(text: &str, unit: &str) -> Option<f64> {
    // What follows is the tolerance, the voltage or the material.
    let text = text.trim().replace(',', ".");
    let text = text.trim_start_matches(['+', '~']);
    let mut words = text.split(|c: char| c.is_whitespace() || "/;()@".contains(c)).filter(|w| !w.is_empty());
    let first = words.next()?;
    // "10 k", "4.7 µF"
    let second = words.next().filter(|w| !w.starts_with(|c: char| c.is_ascii_digit())).unwrap_or("");
    let plain = first.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-');
    let word = if plain { format!("{first}{second}") } else { first.to_string() };
    let word = word.trim_end_matches(['Ω', 'Ω']);
    let end = word.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(word.len());
    let (number, rest) = word.split_at(end);
    let lower = rest.to_ascii_lowercase();
    // "5V1", "4k7", "4R7": the letter stands where the point would.
    let (scale, letters) = factor(rest, &lower, unit)?;
    let tail = &rest[letters..];
    let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
    let (fraction, tail) = tail.split_at(digits);
    if !fraction.is_empty() && number.contains('.') || !(number.contains(|c: char| c.is_ascii_digit()) || !fraction.is_empty()) {
        return None;
    }
    let known = ["", "ohm", "ohms", "r", "f", "h", "v", "a", "hz"];
    if !known.contains(&tail.to_ascii_lowercase().as_str()) {
        return None;
    }
    let v: f64 = match fraction {
        "" => number.parse().ok()?,
        f => format!("{}.{f}", if number.is_empty() { "0" } else { number }).parse().ok()?,
    };
    (v * scale).is_finite().then_some(v * scale)
}

/// The factor a value's letters begin with, and how many bytes of them it takes.
fn factor(rest: &str, lower: &str, unit: &str) -> Option<(f64, usize)> {
    if rest.is_empty() {
        return Some((1.0, 0));
    }
    if lower.starts_with("meg") {
        return Some((1e6, 3));
    }
    let c = rest.chars().next()?;
    let own = unit.chars().next().is_some_and(|u| c.eq_ignore_ascii_case(&u));
    Some(match c {
        // A small m is a thousandth; for resistors and crystals a large one is a million.
        'M' if matches!(unit, "R" | "Hz") => (1e6, 1),
        'm' | 'M' => (1e-3, 1),
        'G' => (1e9, 1),
        'k' | 'K' => (1e3, 1),
        'u' | 'U' => (1e-6, 1),
        'µ' | 'μ' => (1e-6, c.len_utf8()),
        'n' | 'N' => (1e-9, 1),
        'p' | 'P' => (1e-12, 1),
        _ if own => (1.0, if lower.starts_with("hz") { 2 } else { 1 }),
        'o' | 'O' if unit == "R" && lower.starts_with("ohm") => (1.0, 0),
        _ => return None,
    })
}

/// A number with a prefix, for messages: `4.7 kΩ`.
pub fn show(v: f64, unit: &str) -> String {
    let size = v.abs();
    let steps = [(1e9, "G"), (1e6, "M"), (1e3, "k"), (1.0, ""), (1e-3, "m"), (1e-6, "µ"), (1e-9, "n"), (1e-12, "p")];
    let (scale, prefix) = steps.iter().find(|s| size >= s.0 * 0.99995).copied().unwrap_or(if size == 0.0 { (1.0, "") } else { (1e-15, "f") });
    let text = digits(v / scale);
    if prefix.is_empty() && unit.is_empty() { text } else { format!("{text} {prefix}{unit}") }
}

/// Four digits that count, without zeros at the end.
fn digits(v: f64) -> String {
    let places = if v == 0.0 { 0 } else { (3 - v.abs().log10().floor() as i32).clamp(0, 9) as usize };
    let t = format!("{v:.places$}");
    if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t }
}

/// A number the way every simulator reads it.
pub fn plain(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    // What was worked out from text should not end in ...0000001.
    let v: f64 = format!("{v:.11e}").parse().unwrap_or(v);
    if (1e-3..1e6).contains(&v.abs()) { format!("{v}") } else { format!("{v:e}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Option<f64>, b: f64, what: &str) {
        let a = a.unwrap_or_else(|| panic!("{what} is not read"));
        assert!((a - b).abs() <= b.abs() * 1e-12, "{what}: {a} is not {b}");
    }

    #[test]
    fn values_on_a_schematic() {
        for (text, unit, v) in [
            ("10k", "R", 1e4), ("4k7", "R", 4700.0), ("4R7", "R", 4.7), ("R47", "R", 0.47), ("1M", "R", 1e6), ("2M2", "R", 2.2e6), ("10m", "R", 0.01),
            ("330", "R", 330.0), ("330Ω", "R", 330.0), ("10 kΩ", "R", 1e4), ("10k 1%", "R", 1e4), ("47K", "R", 47e3), ("100 ohm", "R", 100.0), ("1Meg", "R", 1e6),
            ("100nF", "F", 1e-7), ("100n", "F", 1e-7), ("4u7", "F", 4.7e-6), ("10uF/25V", "F", 1e-5), ("0,1µF", "F", 1e-7), ("4.7 µF", "F", 4.7e-6), ("22p", "F", 22e-12), ("1000uF", "F", 1e-3),
            ("2p2", "F", 2.2e-12), ("100nF X7R 50V", "F", 1e-7), ("1F", "F", 1.0), ("10uH", "H", 1e-5), ("1mH", "H", 1e-3), ("5V1", "V", 5.1), ("9V", "V", 9.0), ("3.3V", "V", 3.3), ("+5V", "V", 5.0),
            ("16MHz", "Hz", 16e6), ("32.768kHz", "Hz", 32768.0), ("600R@100MHz", "R", 600.0), ("500mA", "A", 0.5), ("0", "R", 0.0), ("0R", "R", 0.0),
        ] {
            near(schematic(text, unit), v, text);
        }
        for (text, unit) in [("", "R"), ("LDR", "R"), ("DNP", "F"), ("abc", "H"), ("NE555", "R"), ("k", "R"), ("10x", "R"), ("-", "R")] {
            assert_eq!(schematic(text, unit), None, "{text}");
        }
    }

    #[test]
    fn numbers_in_a_file() {
        for (text, v) in [("1k", 1e3), ("1K", 1e3), ("10uF", 1e-5), ("1M", 1e-3), ("1Meg", 1e6), ("1MEGohm", 1e6), ("2.5e-3", 2.5e-3), ("1e3k", 1e6), ("-5V", -5.0), (".5", 0.5), ("5.", 5.0), ("1mil", 25.4e-6), ("3.3n", 3.3e-9), ("1E", 1.0)] {
            near(spice(text), v, text);
        }
        for text in ["", "k", "-", "VCC", "1+2", "1e999", "{x}"] {
            assert_eq!(spice(text), None, "{text}");
        }
    }

    #[test]
    fn numbers_to_read() {
        assert_eq!(show(4700.0, "Ω"), "4.7 kΩ");
        assert_eq!(show(1e-7, "F"), "100 nF");
        assert_eq!(show(0.0, "V"), "0 V");
        assert_eq!(show(-1.23456, "V"), "-1.235 V");
        assert_eq!(show(999.99, "Hz"), "1 kHz");
        assert_eq!(plain(4.7e3 * 1e-3), "4.7");
        assert_eq!(plain(1e-7), "1e-7");
        assert_eq!(plain(0.1 + 0.2), "0.3");
    }
}

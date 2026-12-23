//! Bus name syntax.
//!
//! * Vector bus: `D[0..7]` has members `D0`, `D1` ... `D7` (`D[7..0]` counts down).
//! * Group bus: `I2C{SDA,SCL}` has members `I2C.SDA` and `I2C.SCL`; without a prefix,
//!   `{SDA,SCL}` has members `SDA` and `SCL`. Group members may themselves be vectors:
//!   `MEM{A[0..3],WE}`.
//!
//! Any other text names a single net.

/// Expand a bus name into its member net names, in order. Returns `None` when `text` is not a
/// bus name (it names one net) or is malformed.
pub fn members(text: &str) -> Option<Vec<String>> {
    let text = text.trim();
    if let Some(open) = text.find('{') {
        if !text.ends_with('}') {
            return None;
        }
        let prefix = text[..open].trim();
        let inner = &text[open + 1..text.len() - 1];
        let mut out = Vec::new();
        for raw in inner.split(|c| c == ',' || c == ' ') {
            let item = raw.trim();
            if item.is_empty() {
                continue;
            }
            let names = match vector(item) {
                Some(v) => v,
                None => vec![item.to_string()],
            };
            for n in names {
                out.push(if prefix.is_empty() { n } else { format!("{prefix}.{n}") });
            }
        }
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    } else {
        vector(text)
    }
}

/// True when the text uses bus syntax.
pub fn is_bus(text: &str) -> bool {
    members(text).is_some()
}

fn vector(text: &str) -> Option<Vec<String>> {
    let open = text.find('[')?;
    if !text.ends_with(']') || open == 0 {
        return None;
    }
    let prefix = &text[..open];
    let range = &text[open + 1..text.len() - 1];
    let (a, b) = range.split_once("..")?;
    let a: i64 = a.trim().parse().ok()?;
    let b: i64 = b.trim().parse().ok()?;
    if (a - b).abs() > 4096 {
        return None;
    }
    let mut out = Vec::new();
    let mut i = a;
    loop {
        out.push(format!("{prefix}{i}"));
        if i == b {
            break;
        }
        i += if b > a { 1 } else { -1 };
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_vectors() {
        assert_eq!(members("D[0..3]").unwrap(), ["D0", "D1", "D2", "D3"]);
        assert_eq!(members("A[2..0]").unwrap(), ["A2", "A1", "A0"]);
        assert_eq!(members("D[5..5]").unwrap(), ["D5"]);
    }

    #[test]
    fn expands_groups() {
        assert_eq!(members("I2C{SDA,SCL}").unwrap(), ["I2C.SDA", "I2C.SCL"]);
        assert_eq!(members("{SDA SCL}").unwrap(), ["SDA", "SCL"]);
        assert_eq!(members("MEM{A[0..1],WE}").unwrap(), ["MEM.A0", "MEM.A1", "MEM.WE"]);
    }

    #[test]
    fn plain_names_are_not_buses() {
        assert!(members("VCC").is_none());
        assert!(members("D[0..x]").is_none());
        assert!(members("[0..3]").is_none());
        assert!(!is_bus("RESET"));
    }
}

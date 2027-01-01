//! Names and texts as Altium writes them.

/// A name with a line over it: Altium puts a backslash behind every letter below the line
/// (`R\D\`), Electura a `~` before the first one.
pub fn name(text: &str) -> String {
    let mut out = String::new();
    let mut over = false;
    let mut rest = text.trim().chars().peekable();
    while let Some(c) = rest.next() {
        if c == '\\' {
            continue;
        }
        let now = rest.peek() == Some(&'\\');
        if now && !over {
            out.push('~');
        }
        over = now;
        out.push(c);
    }
    out
}

/// The other way: `~RD` to `R\D\`, up to the end of the word.
pub fn to_altium(text: &str) -> String {
    let mut out = String::new();
    let mut over = false;
    for c in text.chars() {
        match c {
            '~' => over = true,
            _ => {
                over &= !matches!(c, '/' | ' ' | '.' | ',' | '{' | '}' | '[' | ']');
                out.push(c);
                if over {
                    out.push('\\');
                }
            }
        }
    }
    out
}

/// The value of a text that may name a parameter (`=Value`).
pub fn resolve<'a>(text: &'a str, parameters: impl Fn(&str) -> Option<&'a str>) -> &'a str {
    let mut text = text;
    // A parameter can name another one; a few steps are enough, and a circle ends.
    for _ in 0..4 {
        match text.strip_prefix('=').and_then(|n| parameters(n.trim().trim_matches('\''))) {
            Some(next) => text = next,
            None => break,
        }
    }
    text
}

/// The key of a property in Electura for the name of a parameter in Altium.
pub fn prop_key(name: &str) -> String {
    let plain: String = name.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
    let key = match plain.as_str() {
        "footprint" => "footprint",
        "datasheet" | "datasheeturl" | "datasheetlink" => "datasheet",
        "manufacturer" | "mfr" | "mfg" | "manufacturername" | "manufacturer1" => "manufacturer",
        "mpn" | "manufacturerpartnumber" | "manufacturerpartnumber1" | "manufacturerpartno" | "mfrpartnumber" | "mfgpartnumber" | "manufacturerpn" | "mfgpn"
        | "mfrpn" => "mpn",
        "lcsc" | "lcscpart" | "lcscpartnumber" | "lcscpn" => "lcsc",
        "mouser" | "mouserpart" | "mouserpartnumber" | "mouserpn" => "mouser",
        "digikey" | "digikeypart" | "digikeypartnumber" | "digikeypn" => "digikey",
        "description" => "description",
        _ => return name.trim().to_string(),
    };
    key.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_over_names_go_both_ways() {
        assert_eq!((name("R\\D\\").as_str(), name("R/W\\R\\").as_str(), name("CLK").as_str()), ("~RD", "R/~WR", "CLK"));
        for n in ["~RD", "R/~WR", "CLK", "~A/~B"] {
            assert_eq!(name(&to_altium(n)), n);
        }
    }

    #[test]
    fn order_numbers_are_known_by_the_names_people_give_them() {
        assert_eq!(["Mouser Part Number", "MOUSER_PN", "Digi-Key Part Number", "DigiKey", "LCSC", "Height"].map(prop_key), ["mouser", "mouser", "digikey", "digikey", "lcsc", "Height"]);
    }

    #[test]
    fn a_text_can_name_a_parameter() {
        let p = |n: &str| match n {
            "Value" => Some("10k"),
            "Comment" => Some("=Value"),
            "Loop" => Some("=Loop"),
            _ => None,
        };
        assert_eq!((resolve("=Comment", p), resolve("10", p), resolve("=Loop", p), resolve("=x", p)), ("10k", "10", "=Loop", "=x"));
    }
}

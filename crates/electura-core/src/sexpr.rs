//! S-expression reader and writer for KiCad files (`.kicad_sym`, `.kicad_sch`, `.kicad_mod`,
//! `.kicad_pcb`, netlists).

use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub enum Sexpr {
    /// Unquoted token: a keyword, number or bare word.
    Atom(String),
    /// Quoted string.
    Str(String),
    List(Vec<Sexpr>),
}

impl Sexpr {
    pub fn atom(s: impl Into<String>) -> Sexpr {
        Sexpr::Atom(s.into())
    }
    pub fn str(s: impl Into<String>) -> Sexpr {
        Sexpr::Str(s.into())
    }
    pub fn num(v: f64) -> Sexpr {
        Sexpr::Atom(fmt_num(v))
    }
    pub fn list(items: Vec<Sexpr>) -> Sexpr {
        Sexpr::List(items)
    }
    /// `(tag items...)`
    pub fn tagged(tag: &str, mut items: Vec<Sexpr>) -> Sexpr {
        items.insert(0, Sexpr::atom(tag));
        Sexpr::List(items)
    }

    /// Text of an atom or string.
    pub fn text(&self) -> Option<&str> {
        match self {
            Sexpr::Atom(s) | Sexpr::Str(s) => Some(s),
            Sexpr::List(_) => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        self.text().and_then(|s| s.parse().ok())
    }
    pub fn items(&self) -> &[Sexpr] {
        match self {
            Sexpr::List(v) => v,
            _ => &[],
        }
    }
    /// The first element of a list when it is an atom: the "tag" of `(tag ...)`.
    pub fn tag(&self) -> Option<&str> {
        match self.items().first() {
            Some(Sexpr::Atom(s)) => Some(s),
            _ => None,
        }
    }
    /// Arguments of a list: everything after the tag.
    pub fn args(&self) -> &[Sexpr] {
        let items = self.items();
        if items.is_empty() {
            items
        } else {
            &items[1..]
        }
    }
    /// First child list with the given tag.
    pub fn child(&self, tag: &str) -> Option<&Sexpr> {
        self.items().iter().find(|c| c.tag() == Some(tag))
    }
    /// All child lists with the given tag.
    pub fn children<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a Sexpr> + 'a {
        self.items().iter().filter(move |c| c.tag() == Some(tag))
    }
    /// Text of the n-th argument (0-based, after the tag).
    pub fn arg_text(&self, n: usize) -> Option<&str> {
        self.args().get(n).and_then(|a| a.text())
    }
    pub fn arg_f64(&self, n: usize) -> Option<f64> {
        self.args().get(n).and_then(|a| a.as_f64())
    }
    /// Text of the first argument of the child with the given tag: `(tag value)`.
    pub fn child_text(&self, tag: &str) -> Option<&str> {
        self.child(tag).and_then(|c| c.arg_text(0))
    }
    pub fn child_f64(&self, tag: &str) -> Option<f64> {
        self.child(tag).and_then(|c| c.arg_f64(0))
    }
    /// True when the list contains the bare atom `word` (a flag such as `hide`).
    pub fn has_flag(&self, word: &str) -> bool {
        self.items().iter().skip(1).any(|c| matches!(c, Sexpr::Atom(s) if s == word))
    }
}

/// Format a number the way KiCad does: no trailing zeros, at most six decimals.
pub fn fmt_num(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let s = format!("{:.6}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
}

/// Lists inside lists. KiCad's files stay below twenty; what reads them goes down by calling itself,
/// so a file made to be deeper would end the program.
const MOST_NESTED: usize = 200;

/// Parse one S-expression (the whole file is a single list).
pub fn parse(src: &str) -> Result<Sexpr, String> {
    let bytes = src.as_bytes();
    let mut pos = 0usize;
    let mut stack: Vec<Vec<Sexpr>> = Vec::new();
    let mut result: Option<Sexpr> = None;
    while pos < bytes.len() {
        let c = bytes[pos];
        match c {
            b' ' | b'\t' | b'\r' | b'\n' => pos += 1,
            b'(' => {
                if stack.len() >= MOST_NESTED {
                    return Err(format!("lists are nested too deep at byte {pos}"));
                }
                stack.push(Vec::new());
                pos += 1;
            }
            b')' => {
                let done = stack.pop().ok_or_else(|| format!("unexpected ')' at byte {pos}"))?;
                let node = Sexpr::List(done);
                match stack.last_mut() {
                    Some(parent) => parent.push(node),
                    None => {
                        result = Some(node);
                        break;
                    }
                }
                pos += 1;
            }
            b'"' => {
                pos += 1;
                let mut buf: Vec<u8> = Vec::new();
                loop {
                    let Some(&ch) = bytes.get(pos) else {
                        return Err("unterminated string".to_string());
                    };
                    pos += 1;
                    match ch {
                        b'"' => break,
                        b'\\' => {
                            let Some(&esc) = bytes.get(pos) else {
                                return Err("unterminated string".to_string());
                            };
                            pos += 1;
                            match esc {
                                b'n' => buf.push(b'\n'),
                                b't' => buf.push(b'\t'),
                                b'r' => buf.push(b'\r'),
                                other => buf.push(other),
                            }
                        }
                        other => buf.push(other),
                    }
                }
                let s = String::from_utf8(buf).map_err(|_| "invalid UTF-8 in string".to_string())?;
                match stack.last_mut() {
                    Some(parent) => parent.push(Sexpr::Str(s)),
                    None => return Err("string outside of a list".to_string()),
                }
            }
            _ => {
                let start = pos;
                while pos < bytes.len() && !matches!(bytes[pos], b' ' | b'\t' | b'\r' | b'\n' | b'(' | b')' | b'"') {
                    pos += 1;
                }
                let s = std::str::from_utf8(&bytes[start..pos]).map_err(|_| "invalid UTF-8".to_string())?;
                match stack.last_mut() {
                    Some(parent) => parent.push(Sexpr::Atom(s.to_string())),
                    None => return Err(format!("token '{s}' outside of a list")),
                }
            }
        }
    }
    if !stack.is_empty() && result.is_none() {
        return Err("unbalanced parentheses: missing ')'".to_string());
    }
    result.ok_or_else(|| "empty input".to_string())
}

fn quote(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            other => out.push(other),
        }
    }
    out.push('"');
}

fn is_flat(node: &Sexpr) -> bool {
    node.items().iter().all(|c| !matches!(c, Sexpr::List(_)))
}

fn write_inline(node: &Sexpr, out: &mut String) {
    match node {
        Sexpr::Atom(s) => out.push_str(s),
        Sexpr::Str(s) => quote(s, out),
        Sexpr::List(items) => {
            out.push('(');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                write_inline(item, out);
            }
            out.push(')');
        }
    }
}

fn inline_len(node: &Sexpr) -> usize {
    let mut s = String::new();
    write_inline(node, &mut s);
    s.len()
}

fn write_node(node: &Sexpr, indent: usize, out: &mut String) {
    match node {
        Sexpr::List(items) if !(is_flat(node) || inline_len(node) <= 60) => {
            out.push('(');
            let mut first_list_seen = false;
            for (i, item) in items.iter().enumerate() {
                let is_list = matches!(item, Sexpr::List(_));
                if is_list || first_list_seen {
                    first_list_seen = true;
                    out.push('\n');
                    for _ in 0..=indent {
                        out.push('\t');
                    }
                    write_node(item, indent + 1, out);
                } else {
                    if i > 0 {
                        out.push(' ');
                    }
                    write_inline(item, out);
                }
            }
            out.push('\n');
            for _ in 0..indent {
                out.push('\t');
            }
            out.push(')');
        }
        other => write_inline(other, out),
    }
}

/// Serialize with KiCad-like indentation.
pub fn to_string(node: &Sexpr) -> String {
    let mut out = String::new();
    write_node(node, 0, &mut out);
    let _ = writeln!(out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_navigates() {
        let s = parse(r#"(kicad_symbol_lib (version 20231120) (symbol "R" (pin passive line (at 0 3.81 270) (length 1.27) hide)))"#).unwrap();
        assert_eq!(s.tag(), Some("kicad_symbol_lib"));
        assert_eq!(s.child_text("version"), Some("20231120"));
        let sym = s.child("symbol").unwrap();
        assert_eq!(sym.arg_text(0), Some("R"));
        let pin = sym.child("pin").unwrap();
        assert_eq!(pin.arg_text(0), Some("passive"));
        assert!(pin.has_flag("hide"));
        assert_eq!(pin.child("at").unwrap().arg_f64(1), Some(3.81));
    }

    #[test]
    fn round_trips_strings_with_escapes() {
        let node = Sexpr::tagged("property", vec![Sexpr::str("a \"b\" \\ c"), Sexpr::num(1.27), Sexpr::num(-3.0)]);
        let text = to_string(&node);
        assert_eq!(parse(&text).unwrap(), node);
        assert!(text.contains("1.27 -3"));
    }

    #[test]
    fn reports_unbalanced_input() {
        assert!(parse("(a (b)").is_err());
        assert!(parse("a").is_err());
    }
}

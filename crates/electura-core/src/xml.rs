//! Just enough XML for the file formats that need it (Eagle, IPC-2581): elements, attributes and
//! text.
//!
//! A file from outside is not trusted. There are no entities but the five of XML itself and
//! character numbers, so nothing can refer to another file or grow without end; a document that
//! declares its own is refused. Size, depth and the number of elements are limited, and the tree
//! is read and dropped without recursion deeper than that limit.

use std::fmt::Write;

/// The largest file read, in bytes. Real designs are far below it.
pub const MAX_BYTES: usize = 64_000_000;
/// The most elements in one file.
pub const MAX_ELEMENTS: usize = 2_000_000;
/// The deepest nesting. Eagle's own format and IPC-2581 stay below 15.
pub const MAX_DEPTH: usize = 40;

/// One element. Attributes keep their order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
    /// The text directly inside, put together.
    pub text: String,
}

impl Element {
    pub fn new(name: &str) -> Element {
        Element { name: name.to_string(), ..Default::default() }
    }

    /// Add an attribute.
    pub fn with(mut self, name: &str, value: impl Into<String>) -> Element {
        self.attrs.push((name.to_string(), value.into()));
        self
    }

    /// Add an attribute when there is a value.
    pub fn with_opt(self, name: &str, value: Option<impl Into<String>>) -> Element {
        match value {
            Some(v) => self.with(name, v),
            None => self,
        }
    }

    /// Add elements inside.
    pub fn inside(mut self, children: impl IntoIterator<Item = Element>) -> Element {
        self.children.extend(children);
        self
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    /// An attribute, empty when it is missing.
    pub fn get(&self, name: &str) -> &str {
        self.attr(name).unwrap_or("")
    }

    /// A number without a unit; `None` when it is missing or no sensible number.
    pub fn num(&self, name: &str) -> Option<f64> {
        self.attr(name).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && v.abs() <= 1e6)
    }

    /// A number that is 0 when it is missing.
    pub fn n(&self, name: &str) -> f64 {
        self.num(name).unwrap_or(0.0)
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }

    /// The elements `item` of the lists called `list`: `items("parts", "part")`.
    pub fn items<'a>(&'a self, list: &'a str, item: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.all(list).flat_map(move |l| l.all(item))
    }
}

/// Read a document and return its outermost element.
pub fn parse(src: &str) -> Result<Element, String> {
    if src.len() > MAX_BYTES {
        return Err(format!("the file is larger than {} MB, the most that is read", MAX_BYTES / 1_000_000));
    }
    Reader { src, at: 0, count: 0 }.document()
}

struct Reader<'a> {
    src: &'a str,
    at: usize,
    count: usize,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.src[self.at..]
    }

    fn fail<T>(&self, what: &str) -> Result<T, String> {
        let line = self.src.as_bytes()[..self.at.min(self.src.len())].iter().filter(|b| **b == b'\n').count() + 1;
        Err(format!("line {line}: {what}"))
    }

    /// Go on behind the next `end`.
    fn skip_past(&mut self, end: &str, what: &str) -> Result<&'a str, String> {
        match self.rest().find(end) {
            Some(i) => {
                let inside = &self.rest()[..i];
                self.at += i + end.len();
                Ok(inside)
            }
            None => self.fail(&format!("{what} does not end")),
        }
    }

    fn space(&mut self) {
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start_matches([' ', '\t', '\r', '\n']).len();
    }

    fn name(&mut self) -> Result<&'a str, String> {
        let rest = self.rest();
        let end = rest.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))).unwrap_or(rest.len());
        if end == 0 {
            return self.fail("a name is missing");
        }
        self.at += end;
        Ok(&rest[..end])
    }

    /// `<!DOCTYPE eagle SYSTEM "eagle.dtd">`. The file it names is never looked for.
    fn doctype(&mut self) -> Result<(), String> {
        let mut quote = None;
        for (i, c) in self.rest().char_indices() {
            match (quote, c) {
                (Some(q), _) if q == c => quote = None,
                (Some(_), _) => {}
                (None, '"' | '\'') => quote = Some(c),
                (None, '[') => return self.fail("the file declares parts of its own format, which is not allowed here"),
                (None, '>') => {
                    self.at += i + 1;
                    return Ok(());
                }
                _ => {}
            }
        }
        self.fail("the document type does not end")
    }

    fn document(mut self) -> Result<Element, String> {
        let mut open: Vec<Element> = Vec::new();
        let mut seen_root = false;
        loop {
            let rest = self.rest();
            let text = &rest[..rest.find('<').unwrap_or(rest.len())];
            if let Some(e) = open.last_mut() {
                match decode(text) {
                    Ok(t) if e.text.is_empty() => e.text = t,
                    Ok(t) => e.text.push_str(&t),
                    Err(e) => return self.fail(&e),
                }
            } else if !text.trim_start_matches('\u{feff}').trim().is_empty() {
                return self.fail("this is not XML");
            }
            self.at += text.len();
            let rest = self.rest();
            if rest.is_empty() {
                return self.fail(if seen_root { "the file ends too early" } else { "the file is empty" });
            }
            if rest.starts_with("<!--") {
                self.at += 4;
                self.skip_past("-->", "a comment")?;
            } else if rest.starts_with("<?") {
                self.skip_past("?>", "an instruction")?;
            } else if rest.starts_with("<![CDATA[") {
                self.at += 9;
                let inside = self.skip_past("]]>", "a text")?;
                match open.last_mut() {
                    Some(e) => e.text.push_str(inside),
                    None => return self.fail("this is not XML"),
                }
            } else if rest.starts_with("<!DOCTYPE") {
                if seen_root {
                    return self.fail("the document type stands in the wrong place");
                }
                self.doctype()?;
            } else if rest.starts_with("<!") {
                return self.fail("this is not XML as it is read here");
            } else if rest.starts_with("</") {
                self.at += 2;
                let name = self.name()?;
                self.space();
                if !self.rest().starts_with('>') {
                    return self.fail(&format!("the end of '{name}' is damaged"));
                }
                self.at += 1;
                // Line breaks between elements are no text.
                if let Some(e) = open.last_mut().filter(|e| !e.children.is_empty() && e.text.trim().is_empty()) {
                    e.text = String::new();
                }
                match open.pop() {
                    Some(e) if e.name == name => match open.last_mut() {
                        Some(parent) => parent.children.push(e),
                        None => return Ok(e),
                    },
                    Some(e) => return self.fail(&format!("'{}' is closed as '{name}'", e.name)),
                    None => return self.fail(&format!("'{name}' is closed but was never opened")),
                }
            } else {
                self.at += 1;
                seen_root = true;
                self.count += 1;
                if self.count > MAX_ELEMENTS {
                    return self.fail(&format!("there are more than {MAX_ELEMENTS} elements, the most that is read"));
                }
                if open.len() >= MAX_DEPTH {
                    return self.fail(&format!("elements are nested more than {MAX_DEPTH} deep"));
                }
                let (e, closed) = self.tag()?;
                if !closed {
                    open.push(e);
                } else if let Some(parent) = open.last_mut() {
                    parent.children.push(e);
                } else {
                    return Ok(e);
                }
            }
        }
    }

    /// An opening tag, from behind its `<`. True when it is also the end of the element.
    fn tag(&mut self) -> Result<(Element, bool), String> {
        let mut e = Element::new(self.name()?);
        loop {
            self.space();
            let rest = self.rest();
            if rest.starts_with("/>") {
                self.at += 2;
                return Ok((e, true));
            }
            if rest.starts_with('>') {
                self.at += 1;
                return Ok((e, false));
            }
            let name = self.name()?;
            self.space();
            if !self.rest().starts_with('=') {
                return self.fail(&format!("'{name}' has no value"));
            }
            self.at += 1;
            self.space();
            let quote = match self.rest().chars().next() {
                Some(q @ ('"' | '\'')) => q,
                _ => return self.fail(&format!("the value of '{name}' has no quotes")),
            };
            self.at += 1;
            let raw = self.skip_past(if quote == '"' { "\"" } else { "'" }, "a value")?;
            // No element of the formats read here has more than some twenty.
            if e.attrs.len() >= 100 {
                return self.fail("an element has too many attributes");
            }
            match decode(raw) {
                Ok(v) => e.attrs.push((name.to_string(), v)),
                Err(what) => return self.fail(&what),
            }
        }
    }
}

/// Text with `&lt;`, `&#38;` and the like replaced.
fn decode(raw: &str) -> Result<String, String> {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        // The longest one is `&#x10FFFF;`. Eagle itself writes no bare `&`, old scripts do.
        let end = rest.char_indices().take(10).find(|(_, c)| *c == ';').map(|(i, _)| i);
        let Some(end) = end else {
            out.push('&');
            continue;
        };
        let name = &rest[..end];
        let number = name.strip_prefix('#').map(|n| match n.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => n.parse().ok(),
        });
        match (name, number) {
            ("lt", _) => out.push('<'),
            ("gt", _) => out.push('>'),
            ("amp", _) => out.push('&'),
            ("quot", _) => out.push('"'),
            ("apos", _) => out.push('\''),
            // A number that is no character is left out.
            (_, Some(code)) => out.extend(code.and_then(char::from_u32).filter(|c| *c != '\0')),
            _ if name.chars().all(char::is_alphanumeric) => return Err(format!("the file uses '&{name};', which is not allowed here")),
            _ => {
                out.push('&');
                continue;
            }
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' | '\t' => out.push(c),
            // XML has no way to write these.
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
}

/// An element as text, one line for each element inside.
pub fn to_text(e: &Element) -> String {
    let mut out = String::new();
    put(e, &mut out);
    out
}

fn put(e: &Element, out: &mut String) {
    let _ = write!(out, "<{}", e.name);
    for (name, value) in &e.attrs {
        let _ = write!(out, " {name}=\"");
        // A line break in an attribute would be read as a space.
        let mut v = String::new();
        escape(value, &mut v);
        out.push_str(&v.replace('\n', "&#10;").replace('\t', "&#9;"));
        out.push('"');
    }
    if e.children.is_empty() && e.text.is_empty() {
        out.push_str("/>\n");
        return;
    }
    out.push('>');
    if e.children.is_empty() {
        escape(&e.text, out);
    } else {
        out.push('\n');
        for c in &e.children {
            put(c, out);
        }
    }
    let _ = writeln!(out, "</{}>", e.name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_eagle_writes() {
        let e = parse("\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE eagle SYSTEM \"eagle.dtd\">\n<eagle version='9.6.2'>\n<!-- x --><a n=\"1&quot; &#956; &#x3a9;\" v = \"2\"/><d>&lt;b&gt;x&lt;/b&gt;<![CDATA[<&]]></d>\n</eagle>\n").unwrap();
        assert_eq!((e.name.as_str(), e.get("version")), ("eagle", "9.6.2"));
        assert_eq!(e.child("a").unwrap().get("n"), "1\" μ Ω");
        assert_eq!(e.child("a").unwrap().num("v"), Some(2.0));
        assert_eq!(e.child("d").unwrap().text, "<b>x</b><&");
    }

    #[test]
    fn writes_what_it_reads() {
        let e = Element::new("eagle").with("v", "a \"b\" <c> & 'd'\nµ").inside([Element::new("x"), Element { text: " t & <u> ".into(), ..Element::new("y") }]);
        let back = parse(&to_text(&e)).unwrap();
        assert_eq!(back.attrs, e.attrs);
        assert_eq!(back.children, e.children);
    }

    #[test]
    fn refuses_what_could_do_harm() {
        let bomb = "<!DOCTYPE eagle [<!ENTITY a \"aaaa\"><!ENTITY b \"&a;&a;\">]><eagle>&b;</eagle>";
        assert!(parse(bomb).unwrap_err().contains("not allowed"));
        assert!(parse("<eagle>&xxe;</eagle>").unwrap_err().contains("&xxe;"));
        // A file named by the document type is not opened: nothing here could.
        assert!(parse("<!DOCTYPE eagle SYSTEM \"file:///etc/passwd\"><eagle/>").is_ok());
        let deep = "<a>".repeat(100_000);
        assert!(parse(&deep).unwrap_err().contains("nested"));
    }

    #[test]
    fn says_what_is_wrong_with_a_damaged_file() {
        for (text, what) in [
            ("", "empty"),
            ("hello", "not XML"),
            ("<eagle>\n<a>\n</eagle>", "line 3: 'a' is closed as 'eagle'"),
            ("<eagle", "a name is missing"),
            ("<eagle><a b=></eagle>", "no quotes"),
            ("<eagle><a b=\"1></eagle>", "does not end"),
            ("<eagle><a>", "too early"),
            ("<eagle><!-- ", "does not end"),
            ("</eagle>", "never opened"),
        ] {
            let e = parse(text).unwrap_err();
            assert!(e.contains(what), "{text:?} gives {e:?}");
        }
        // Cut off anywhere, even within a character, it is an error and nothing worse.
        let whole = "<?xml version=\"1.0\"?><eagle a=\"µ&#956;\"><b c='d'/>&amp;<!-- e --></eagle>";
        for (i, _) in whole.char_indices() {
            assert!(parse(&whole[..i]).is_err(), "{}", &whole[..i]);
        }
    }

    #[test]
    fn numbers_that_make_no_sense_are_none() {
        let e = Element::new("a").with("x", "1e300").with("y", "NaN").with("z", " 2.5 ").with("w", "inf");
        assert_eq!([e.num("x"), e.num("y"), e.num("z"), e.num("w"), e.num("v")], [None, None, Some(2.5), None, None]);
    }
}

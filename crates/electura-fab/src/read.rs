//! Reads Gerber (RS-274X with X2 attributes) and Excellon files.
//!
//! This is the check on the writers: the preview shows what these files say, and the tests compare
//! them with KiCad's. It therefore uses nothing from the rest of the crate, and what it does not
//! understand is an error or a note, never a guess.

use std::collections::BTreeMap;

use serde::Serialize;

/// Something on a layer, in millimetres with y up. `clear` takes away what is under it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Item {
    #[serde(flatten)]
    pub form: Form,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub clear: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Form {
    /// A disc.
    Dot { x: f64, y: f64, r: f64 },
    /// A line with round ends.
    Line { a: [f64; 2], b: [f64; 2], r: f64 },
    /// A filled polygon, by the even-odd rule.
    Area { pts: Vec<[f64; 2]> },
}

/// What a file says.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Image {
    /// `gerber` or `drill`.
    pub format: &'static str,
    /// File attributes, such as `FileFunction` -> `["Copper", "L1", "Top"]`.
    pub attributes: BTreeMap<String, Vec<String>>,
    pub items: Vec<Item>,
    /// Number of flashes, lines and areas in the file, or of holes and slots.
    pub flashes: usize,
    pub lines: usize,
    pub areas: usize,
    /// Tool sizes of a drill file with how often each is used.
    pub tools: Vec<(f64, usize)>,
    /// `[x1, y1, x2, y2]`, when there is anything.
    #[serde(rename = "box")]
    pub bounds: Option<[f64; 4]>,
    /// What the reader left out.
    pub notes: Vec<String>,
}

impl Image {
    pub(crate) fn finish(mut self) -> Image {
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        let mut grow = |p: [f64; 2], r: f64| {
            b = [b[0].min(p[0] - r), b[1].min(p[1] - r), b[2].max(p[0] + r), b[3].max(p[1] + r)];
        };
        for item in &self.items {
            match &item.form {
                Form::Dot { x, y, r } => grow([*x, *y], *r),
                Form::Line { a, b, r } => {
                    grow(*a, *r);
                    grow(*b, *r);
                }
                Form::Area { pts } => pts.iter().for_each(|p| grow(*p, 0.0)),
            }
        }
        self.bounds = b[0].is_finite().then_some(b);
        self.notes.sort();
        self.notes.dedup();
        self
    }

    fn attribute(&mut self, text: &str) {
        // `TF.Name,value,value`; attributes of apertures and objects are of no use here.
        if let Some(rest) = text.strip_prefix("TF.") {
            let mut fields = rest.split(',').map(unescape);
            let name = fields.next().unwrap_or_default();
            self.attributes.insert(name, fields.collect());
        }
    }
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let digits = match rest[at + 1..].chars().next() {
            Some('u') => 4,
            Some('U') => 8,
            _ => 0,
        };
        let code = rest.get(at + 2..at + 2 + digits).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32);
        match code.filter(|_| digits > 0) {
            Some(c) => {
                out.push(c);
                rest = &rest[at + 2 + digits..];
            }
            None => {
                out.push('\\');
                rest = &rest[at + 1..];
            }
        }
    }
    out + rest
}

/// Read a file of either kind.
pub fn read(text: &str) -> Result<Image, String> {
    match text.trim_start().starts_with("M48") {
        true => drill(text),
        false => gerber(text),
    }
}

fn number(s: &str) -> Result<f64, String> {
    s.trim().parse().map_err(|_| format!("'{s}' is not a number"))
}

// ---------------------------------------------------------------------------------------------
// Gerber

pub(crate) fn spin([x, y]: [f64; 2], degrees: f64) -> [f64; 2] {
    let (s, c) = degrees.to_radians().sin_cos();
    [x * c - y * s, x * s + y * c]
}

fn shifted(form: &Form, d: [f64; 2]) -> Form {
    let go = |p: &[f64; 2]| [p[0] + d[0], p[1] + d[1]];
    match form {
        Form::Dot { x, y, r } => Form::Dot { x: x + d[0], y: y + d[1], r: *r },
        Form::Line { a, b, r } => Form::Line { a: go(a), b: go(b), r: *r },
        Form::Area { pts } => Form::Area { pts: pts.iter().map(go).collect() },
    }
}

fn rectangle(c: [f64; 2], w: f64, h: f64, degrees: f64) -> Form {
    let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    // Primitives turn around the origin of the macro, not around themselves.
    Form::Area { pts: corners.iter().map(|k| spin([c[0] + k[0] * w / 2.0, c[1] + k[1] * h / 2.0], degrees)).collect() }
}

/// An arithmetic expression of a macro: numbers, `$1`, `+ - x /` and parentheses.
struct Sum<'a> {
    text: &'a [u8],
    at: usize,
    vars: &'a BTreeMap<usize, f64>,
}

impl Sum<'_> {
    fn value(text: &str, vars: &BTreeMap<usize, f64>) -> Result<f64, String> {
        let clean: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
        let mut sum = Sum { text: &clean, at: 0, vars };
        let v = sum.terms()?;
        if sum.at < clean.len() {
            return Err(format!("cannot read '{text}'"));
        }
        Ok(v)
    }

    fn next(&mut self, any: &[u8]) -> Option<u8> {
        let c = *self.text.get(self.at)?;
        any.contains(&c).then(|| {
            self.at += 1;
            c
        })
    }

    fn terms(&mut self) -> Result<f64, String> {
        let mut v = self.factors()?;
        while let Some(op) = self.next(b"+-") {
            let w = self.factors()?;
            v = if op == b'+' { v + w } else { v - w };
        }
        Ok(v)
    }

    fn factors(&mut self) -> Result<f64, String> {
        let mut v = self.atom()?;
        while let Some(op) = self.next(b"xX/") {
            let w = self.atom()?;
            v = if op == b'/' { v / w } else { v * w };
        }
        Ok(v)
    }

    fn atom(&mut self) -> Result<f64, String> {
        match self.next(b"+-(") {
            Some(b'-') => return Ok(-self.atom()?),
            Some(b'+') => return self.atom(),
            Some(_) => {
                let v = self.terms()?;
                return self.next(b")").map(|_| v).ok_or_else(|| "a parenthesis is not closed".into());
            }
            None => {}
        }
        let variable = self.next(b"$").is_some();
        let start = self.at;
        while self.next(b"0123456789.").is_some() {}
        let text = std::str::from_utf8(&self.text[start..self.at]).unwrap_or("");
        let v = number(text)?;
        // A variable nobody has set is 0.
        Ok(if variable { self.vars.get(&(v as usize)).copied().unwrap_or(0.0) } else { v })
    }
}

/// An aperture: its forms around the origin, with `true` for those that take away.
#[derive(Clone, Default)]
struct Aperture {
    forms: Vec<(Form, bool)>,
    /// Diameter of a plain circle, the only thing lines are drawn with.
    circle: Option<f64>,
}

fn from_macro(body: &[String], params: &[f64], unit: f64) -> Result<Aperture, String> {
    let mut vars: BTreeMap<usize, f64> = params.iter().enumerate().map(|(i, v)| (i + 1, *v)).collect();
    let mut out = Aperture::default();
    for line in body {
        let line = line.trim();
        if line.is_empty() || line == "0" || line.starts_with("0 ") {
            continue;
        }
        if let Some((name, value)) = line.strip_prefix('$').and_then(|l| l.split_once('=')) {
            let v = Sum::value(value, &vars)?;
            vars.insert(name.trim().parse().map_err(|_| format!("bad variable ${name}"))?, v);
            continue;
        }
        let v: Vec<f64> = line.split(',').map(|f| Sum::value(f, &vars)).collect::<Result<_, _>>()?;
        let get = |i: usize| v.get(i).copied().unwrap_or(0.0);
        let mm = |i: usize| get(i) * unit;
        let clear = get(1) == 0.0;
        let form = match v[0] as i64 {
            1 => {
                let c = spin([mm(3), mm(4)], get(5));
                Form::Dot { x: c[0], y: c[1], r: mm(2) / 2.0 }
            }
            2 | 20 => {
                let (a, b) = ([mm(3), mm(4)], [mm(5), mm(6)]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let k = mm(2) / 2.0 / dx.hypot(dy).max(1e-12);
                let n = [-dy * k, dx * k];
                let pts = [[a[0] + n[0], a[1] + n[1]], [a[0] - n[0], a[1] - n[1]], [b[0] - n[0], b[1] - n[1]], [b[0] + n[0], b[1] + n[1]]];
                Form::Area { pts: pts.map(|p| spin(p, get(7))).to_vec() }
            }
            21 => rectangle([mm(4), mm(5)], mm(2), mm(3), get(6)),
            4 => {
                let n = get(2) as usize;
                if v.len() < 5 + 2 * n {
                    return Err("an outline in a macro has too few points".into());
                }
                Form::Area { pts: (0..n).map(|i| spin([mm(3 + 2 * i), mm(4 + 2 * i)], get(5 + 2 * n))).collect() }
            }
            5 => {
                let n = get(2).max(3.0) as usize;
                let corner = |i: usize| {
                    let (s, c) = (i as f64 / n as f64 * std::f64::consts::TAU).sin_cos();
                    spin([mm(3) + mm(5) / 2.0 * c, mm(4) + mm(5) / 2.0 * s], get(6))
                };
                Form::Area { pts: (0..n).map(corner).collect() }
            }
            other => return Err(format!("macro primitive {other} is not supported")),
        };
        out.forms.push((form, clear));
    }
    Ok(out)
}

fn aperture(name: &str, params: &[f64], macros: &BTreeMap<String, Vec<String>>, unit: f64) -> Result<Aperture, String> {
    let mm = |i: usize| params.get(i).copied().unwrap_or(0.0) * unit;
    let hole = |i: usize| (mm(i) > 0.0).then(|| (Form::Dot { x: 0.0, y: 0.0, r: mm(i) / 2.0 }, true));
    Ok(match name {
        "C" => {
            let mut forms = vec![(Form::Dot { x: 0.0, y: 0.0, r: mm(0) / 2.0 }, false)];
            forms.extend(hole(1));
            Aperture { forms, circle: Some(mm(0)) }
        }
        "R" => {
            let mut forms = vec![(rectangle([0.0, 0.0], mm(0), mm(1), 0.0), false)];
            forms.extend(hole(2));
            Aperture { forms, circle: None }
        }
        "O" => {
            let (w, h) = (mm(0), mm(1));
            let d = [(w - h).max(0.0) / 2.0, (h - w).max(0.0) / 2.0];
            let mut forms = vec![(Form::Line { a: [-d[0], -d[1]], b: d, r: w.min(h) / 2.0 }, false)];
            forms.extend(hole(2));
            Aperture { forms, circle: None }
        }
        "P" => {
            let (n, turn) = (params.get(1).copied().unwrap_or(3.0) as usize, params.get(2).copied().unwrap_or(0.0));
            let pts = (0..n).map(|i| spin([mm(0) / 2.0, 0.0], turn + 360.0 * i as f64 / n as f64)).collect();
            let mut forms = vec![(Form::Area { pts }, false)];
            forms.extend(hole(3));
            Aperture { forms, circle: None }
        }
        _ => from_macro(macros.get(name).ok_or_else(|| format!("aperture macro '{name}' is not defined"))?, params, unit)?,
    })
}

/// Points along the arc from `a` to `b` around `c`, the start left out, less than 1 µm off.
pub(crate) fn sweep(a: [f64; 2], b: [f64; 2], c: [f64; 2], clockwise: bool) -> Vec<[f64; 2]> {
    let r = (a[0] - c[0]).hypot(a[1] - c[1]);
    let from = (a[1] - c[1]).atan2(a[0] - c[0]);
    let mut angle = (b[1] - c[1]).atan2(b[0] - c[0]) - from;
    let turn = std::f64::consts::TAU;
    let same = (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9;
    if clockwise {
        while angle >= -1e-12 || same && angle > -turn + 1e-9 {
            angle -= turn;
        }
    } else {
        while angle <= 1e-12 || same && angle < turn - 1e-9 {
            angle += turn;
        }
    }
    let step = 2.0 * (1.0 - (0.001 / r.max(1e-9)).min(0.5)).acos();
    let n = (angle.abs() / step).ceil().clamp(1.0, 2000.0) as usize;
    (1..=n)
        .map(|i| {
            if i == n {
                return b;
            }
            let (s, co) = (from + angle * i as f64 / n as f64).sin_cos();
            [c[0] + r * co, c[1] + r * s]
        })
        .collect()
}

#[derive(Default)]
struct Gerber {
    image: Image,
    macros: BTreeMap<String, Vec<String>>,
    apertures: BTreeMap<u32, Aperture>,
    unit: f64,
    /// Decimals of a coordinate.
    decimals: Option<i32>,
    at: [f64; 2],
    current: Option<u32>,
    /// 1 straight, 2 clockwise, 3 counter-clockwise.
    mode: u8,
    clear: bool,
    /// The contour being drawn, inside `G36` … `G37`.
    region: Option<Vec<[f64; 2]>>,
    ended: bool,
}

impl Gerber {
    fn extended(&mut self, commands: &[String]) -> Result<(), String> {
        let first = commands[0].as_str();
        if let Some(name) = first.strip_prefix("AM") {
            self.macros.insert(name.to_string(), commands[1..].to_vec());
            return Ok(());
        }
        for c in commands {
            if let Some(f) = c.strip_prefix("FSLA") {
                // X46Y46: the last digit is the number of decimals.
                let digits: Vec<i32> = f.chars().filter_map(|c| c.to_digit(10)).map(|d| d as i32).collect();
                if digits.len() != 4 || digits[1] != digits[3] {
                    return Err(format!("coordinate format '{f}' is not supported"));
                }
                self.decimals = Some(digits[1]);
            } else if let Some(u) = c.strip_prefix("MO") {
                self.unit = if u == "IN" { 25.4 } else { 1.0 };
            } else if let Some(d) = c.strip_prefix("ADD") {
                let digits = d.find(|c: char| !c.is_ascii_digit()).ok_or("an aperture without a shape")?;
                let (name, params) = d[digits..].split_once(',').unwrap_or((&d[digits..], ""));
                let params: Vec<f64> = params.split('X').filter(|p| !p.is_empty()).map(number).collect::<Result<_, _>>()?;
                let made = aperture(name, &params, &self.macros, self.unit)?;
                self.apertures.insert(d[..digits].parse().map_err(|_| "a bad aperture number")?, made);
            } else if let Some(p) = c.strip_prefix("LP") {
                self.clear = p == "C";
            } else if c.starts_with("TF") {
                self.image.attribute(c);
            } else if c.starts_with("TA") || c.starts_with("TO") || c.starts_with("TD") || c.starts_with("IN") || c.starts_with("LN") {
                // Attributes of apertures and objects, and names: nothing to draw.
            } else if matches!(c.as_str(), "IPPOS" | "LMN" | "LR0" | "LR0.0" | "LS1" | "LS1.0" | "SR" | "SRX1Y1I0J0") {
                // The defaults, said again.
            } else {
                return Err(format!("the command '{c}' is not supported"));
            }
        }
        Ok(())
    }

    fn put(&mut self, form: Form, clear: bool) {
        self.image.items.push(Item { form, clear });
    }

    fn close(&mut self) {
        if let Some(contour) = &mut self.region {
            let mut pts = std::mem::take(contour);
            if pts.len() > 1 && pts.first() == pts.last() {
                pts.pop();
            }
            if pts.len() >= 3 {
                self.image.areas += 1;
                let clear = self.clear;
                self.put(Form::Area { pts }, clear);
            }
        }
    }

    fn word(&mut self, word: &str) -> Result<(), String> {
        if let Some(comment) = word.strip_prefix("G04") {
            // X2 attributes for readers that do not know them travel in comments.
            if let Some(a) = comment.trim_start().strip_prefix("#@!") {
                self.image.attribute(a.trim());
            }
            return Ok(());
        }
        let mut rest = word;
        let mut fields: Vec<(char, &str)> = Vec::new();
        while let Some(letter) = rest.chars().next() {
            let end = rest[1..].find(|c: char| c.is_ascii_alphabetic()).map_or(rest.len(), |i| i + 1);
            fields.push((letter, &rest[1..end]));
            rest = &rest[end..];
        }
        let coordinate = |s: &str, g: &Gerber| -> Result<f64, String> {
            let decimals = g.decimals.ok_or("a coordinate before the format is set")?;
            Ok(number(s)? / 10f64.powi(decimals) * g.unit)
        };
        let (mut to, mut centre, mut operation) = (self.at, [0.0, 0.0], None);
        for (letter, value) in fields {
            match letter {
                'X' => to[0] = coordinate(value, self)?,
                'Y' => to[1] = coordinate(value, self)?,
                'I' => centre[0] = coordinate(value, self)?,
                'J' => centre[1] = coordinate(value, self)?,
                'G' => match value.trim_start_matches('0') {
                    "1" => self.mode = 1,
                    "2" => self.mode = 2,
                    "3" => self.mode = 3,
                    "36" => self.region = Some(Vec::new()),
                    "37" => {
                        self.close();
                        self.region = None;
                    }
                    "54" | "55" | "75" | "90" => {}
                    "70" => self.unit = 25.4,
                    "71" => self.unit = 1.0,
                    _ => return Err(format!("G{value} is not supported")),
                },
                'D' => match value.parse::<u32>() {
                    Ok(n @ 1..=3) => operation = Some(n),
                    Ok(n) if self.apertures.contains_key(&n) => self.current = Some(n),
                    _ => return Err(format!("D{value} is not defined")),
                },
                'M' => self.ended = true,
                _ => return Err(format!("'{word}' cannot be read")),
            }
        }
        match operation {
            Some(1) => {
                let path = match self.mode {
                    2 | 3 => sweep(self.at, to, [self.at[0] + centre[0], self.at[1] + centre[1]], self.mode == 2),
                    _ => vec![to],
                };
                if let Some(contour) = &mut self.region {
                    if contour.is_empty() {
                        contour.push(self.at);
                    }
                    contour.extend(path);
                } else {
                    let d = self.current.and_then(|c| self.apertures.get(&c)?.circle).ok_or("a line drawn with something other than a circle")?;
                    self.image.lines += 1;
                    let (mut a, clear) = (self.at, self.clear);
                    for b in path {
                        self.put(Form::Line { a, b, r: d / 2.0 }, clear);
                        a = b;
                    }
                }
                self.at = to;
            }
            Some(2) => {
                self.close();
                self.at = to;
            }
            Some(3) => {
                let aperture = self.current.and_then(|c| self.apertures.get(&c)).cloned().ok_or("a flash without an aperture")?;
                self.image.flashes += 1;
                if aperture.forms.iter().any(|f| f.1) {
                    self.image.notes.push("An aperture has a hole in it; what lies under the hole is shown as gone.".into());
                }
                for (form, gone) in &aperture.forms {
                    self.put(shifted(form, to), *gone != self.clear);
                }
                self.at = to;
            }
            _ => {}
        }
        Ok(())
    }
}

fn gerber(text: &str) -> Result<Image, String> {
    let mut g = Gerber { unit: 1.0, mode: 1, ..Default::default() };
    g.image.format = "gerber";
    // Between two `%` stand extended commands, outside them words; all of them end in `*`.
    for (i, part) in text.split('%').enumerate() {
        let commands: Vec<String> = part.split('*').map(|c| c.chars().filter(|c| !matches!(c, '\n' | '\r')).collect()).collect();
        let commands: Vec<String> = commands.into_iter().filter(|c: &String| !c.trim().is_empty()).collect();
        if commands.is_empty() {
            continue;
        }
        if i % 2 == 1 {
            g.extended(&commands)?;
        } else {
            for c in &commands {
                g.word(c.trim())?;
            }
        }
    }
    if g.decimals.is_none() {
        return Err("this is not a Gerber file".into());
    }
    if !g.ended {
        return Err("the file ends before its end mark (M02): it is not complete".into());
    }
    Ok(g.image.finish())
}

// ---------------------------------------------------------------------------------------------
// Excellon

fn drill(text: &str) -> Result<Image, String> {
    let mut image = Image { format: "drill", ..Default::default() };
    let mut unit = None;
    let mut tools: BTreeMap<u32, (f64, usize)> = BTreeMap::new();
    let mut tool = 0;
    let mut at = [0.0, 0.0];
    let (mut header, mut ended) = (true, false);
    // The start of a slot while the tool is down.
    let mut down = None;

    let point = |s: &str, from: [f64; 2], unit: f64| -> Result<[f64; 2], String> {
        let mut p = from;
        let y = s.find('Y').unwrap_or(s.len());
        for (value, axis) in [(s[..y].strip_prefix('X'), 0), (s.get(y + 1..), 1)] {
            if let Some(v) = value {
                if !v.contains('.') {
                    return Err(format!("the position '{s}' has no decimal point; its size cannot be known for sure"));
                }
                p[axis] = number(v)? * unit;
            }
        }
        Ok(p)
    };

    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(comment) = line.strip_prefix(';') {
            if let Some(a) = comment.trim_start().strip_prefix("#@!") {
                image.attribute(a.trim());
            }
            continue;
        }
        if header {
            match line {
                "%" | "M95" => header = false,
                "M48" | "FMAT,2" => {}
                l if l.starts_with("METRIC") => unit = Some(1.0),
                l if l.starts_with("INCH") => unit = Some(25.4),
                l if l.starts_with('T') => {
                    let (n, d) = l[1..].split_once('C').ok_or_else(|| format!("tool '{l}' has no size"))?;
                    let d = number(d.split(['F', 'S']).next().unwrap_or(d))? * unit.ok_or("a tool before the unit")?;
                    tools.insert(n.parse().map_err(|_| format!("bad tool '{l}'"))?, (d, 0));
                }
                l => image.notes.push(format!("'{l}' in the header was left out.")),
            }
            continue;
        }
        let unit = unit.ok_or("the file does not say its unit")?;
        let mut put = |a: [f64; 2], b: [f64; 2], tool: u32| -> Result<(), String> {
            let (d, count) = tools.get_mut(&tool).ok_or_else(|| format!("tool T{tool} is not defined"))?;
            *count += 1;
            let r = *d / 2.0;
            let form = if a == b { Form::Dot { x: a[0], y: a[1], r } } else { Form::Line { a, b, r } };
            image.items.push(Item { form, clear: false });
            Ok(())
        };
        if let Some(t) = line.strip_prefix('T') {
            tool = t.parse().map_err(|_| format!("bad tool '{line}'"))?;
        } else if line.starts_with(['X', 'Y']) {
            if let Some((a, b)) = line.split_once("G85") {
                let from = point(a, at, unit)?;
                at = point(b, from, unit)?;
                put(from, at, tool)?;
                image.lines += 1;
            } else {
                at = point(line, at, unit)?;
                put(at, at, tool)?;
                image.flashes += 1;
            }
        } else if let Some(p) = line.strip_prefix("G00") {
            at = point(p, at, unit)?;
        } else if let Some(p) = line.strip_prefix("G01") {
            let from: [f64; 2] = down.ok_or("a slot without the tool being down")?;
            at = point(p, at, unit)?;
            put(from, at, tool)?;
            image.lines += 1;
            down = Some(at);
        } else {
            match line {
                "M15" => down = Some(at),
                "M16" | "M17" => down = None,
                "G90" | "G05" => {}
                "M30" => ended = true,
                other => return Err(format!("'{other}' is not supported in a drill file")),
            }
        }
    }
    if !ended {
        return Err("the file ends before its end mark (M30): it is not complete".into());
    }
    image.tools = tools.into_values().collect();
    Ok(image.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_other_programs_write() {
        // Roughly the way KiCad writes a rounded rectangle, an arc and a clear area.
        let text = "G04 #@! TF.FileFunction,Copper,L1,Top*\n%FSLAX46Y46*%\n%MOMM*%\n%AMRoundRect*\n0 a comment*\n1,1,$1+$1,$2,$3*\n20,1,$1+$1,$2,$3,-$2,$3,0*%\n\
            %ADD10RoundRect,0.1X0.4X0.2*%\n%ADD11C,0.2*%\nD10*\nX1000000Y2000000D03*\nD11*\nX0Y0D02*\nG75*\nG03*\nX0Y0I1000000J0D01*\n%LPC*%\nG36*\nX0Y0D02*\nG01*\nX1000000Y0D01*\nX0Y1000000D01*\nX0Y0D01*\nG37*\nM02*\n";
        let image = read(text).unwrap();
        assert_eq!(image.attributes["FileFunction"], ["Copper", "L1", "Top"]);
        assert_eq!((image.flashes, image.lines, image.areas), (1, 1, 1));
        assert_eq!(image.items[0].form, Form::Dot { x: 1.4, y: 2.2, r: 0.1 });
        assert!(image.items.last().unwrap().clear);
        let b = image.bounds.unwrap();
        assert!((b[2] - 2.1).abs() < 1e-3 && (b[1] + 1.1).abs() < 1e-3, "a full circle around (1, 0): {b:?}");
    }

    #[test]
    fn a_cut_off_file_is_an_error() {
        assert!(read("%FSLAX46Y46*%\n%MOMM*%\n").unwrap_err().contains("not complete"));
        assert!(read("M48\nMETRIC\nT1C0.3\n%\nT1\nX1.0Y1.0\n").unwrap_err().contains("not complete"));
        assert!(read("hello").is_err());
    }

    #[test]
    fn both_ways_to_write_a_slot() {
        let head = "M48\nFMAT,2\nMETRIC\nT1C0.5\n%\nT1\n";
        let g85 = read(&format!("{head}X1.0Y2.0G85X3.0Y2.0\nG05\nX5.0Y5.0\nM30\n")).unwrap();
        let routed = read(&format!("{head}G00X1.0Y2.0\nM15\nG01X3.0Y2.0\nM16\nG05\nX5.0Y5.0\nM30\n")).unwrap();
        assert_eq!(g85.items, routed.items);
        assert_eq!(g85.tools, [(0.5, 2)]);
        assert!(read(&format!("{head}X1000Y2000\nM30\n")).unwrap_err().contains("decimal"));
    }
}

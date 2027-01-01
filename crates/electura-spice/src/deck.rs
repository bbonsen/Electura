//! Text in the language of SPICE: what our own circuits are written in, and the models of makers.
//!
//! Makers write for several simulators, so this reads what PSpice, LTspice and ngspice have in common
//! and the best known of what they do not. A file is not trusted: size, number of elements and depth
//! have limits, other files it points to are not looked for, and what is not understood is an error
//! with its name, never something that is left out.

use crate::expr::{self, Expr, Own};
use crate::value::spice;
use std::collections::BTreeMap;

/// The largest text that is read, in bytes.
pub const LARGEST: usize = 8 << 20;
/// Elements in one circuit, those of its parts not counted.
const MOST: usize = 20_000;
/// Circuits within circuits.
const DEEP: usize = 20;
/// Factors in all terms of a polynomial together.
const FACTORS: usize = 2_000;

/// What a file or circuit defines.
#[derive(Clone, Debug, Default)]
pub struct Deck {
    /// By name in small letters, as SPICE does not tell them apart.
    pub models: BTreeMap<String, Card>,
    pub subckts: BTreeMap<String, Subckt>,
    pub params: Vec<(String, Expr)>,
    pub funcs: BTreeMap<String, Own>,
    pub elements: Vec<Element>,
}

/// A `.model` line.
#[derive(Clone, Debug)]
pub struct Card {
    pub name: String,
    /// `d`, `npn`, `nmos`, `sw`, …
    pub kind: String,
    pub params: Vec<(String, Expr)>,
    /// The model it is a variation of.
    pub like: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Subckt {
    pub name: String,
    pub pins: Vec<String>,
    pub params: Vec<(String, Expr)>,
    pub body: Deck,
}

#[derive(Clone, Debug)]
pub struct Element {
    pub name: String,
    pub nodes: Vec<String>,
    pub what: What,
}

#[derive(Clone, Debug)]
pub enum What {
    Resistor { value: Option<Expr>, model: Option<String>, tc: [Option<Expr>; 2] },
    Capacitor { value: Option<Expr>, model: Option<String>, start: Option<Expr> },
    Inductor { value: Expr, start: Option<Expr> },
    /// Inductors on one core.
    Coupling { of: Vec<String>, k: Expr },
    Source { current: bool, dc: Option<Expr>, ac: Option<(Expr, Expr)>, wave: Option<(Shape, Vec<Expr>)> },
    /// A voltage or current that a formula gives.
    Formula { current: bool, formula: Expr },
    /// A diode, transistor or switch with a model; `nodes` has its pins, those that control it last.
    Device { letter: char, model: String, area: Option<Expr>, params: Vec<(String, Expr)>, by: Option<String> },
    Call { name: String, params: Vec<(String, Expr)> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Pulse,
    Sine,
    Exp,
    Points,
}

// ---------------------------------------------------------------------------------------------
// Lines and words

/// A line with what continues it, without comments.
#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    /// Where it stands in the file, from 0: first and last line.
    pub from: usize,
    pub to: usize,
}

pub fn lines(text: &str) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let t = without_comment(raw).trim();
        if t.is_empty() || t.starts_with('*') {
            continue;
        }
        match (t.strip_prefix('+'), out.last_mut()) {
            (Some(more), Some(last)) => {
                last.text.push(' ');
                last.text.push_str(more);
                last.to = i;
            }
            (Some(_), None) => {}
            _ => out.push(Line { text: t.to_string(), from: i, to: i }),
        }
    }
    out
}

/// A `;` begins a comment, and so does a `$` that stands by itself.
fn without_comment(line: &str) -> &str {
    let t = line.split(';').next().unwrap_or("");
    let mut from = 0;
    while let Some(i) = t[from..].find('$').map(|i| i + from) {
        let before = t[..i].chars().next_back().is_none_or(char::is_whitespace);
        let after = t[i + 1..].chars().next().is_none_or(char::is_whitespace);
        if before && after {
            return &t[..i];
        }
        from = i + 1;
    }
    t
}

#[derive(Clone, Debug, PartialEq)]
struct Word {
    text: String,
    /// Where it begins and ends in the line.
    from: usize,
    to: usize,
    /// It stood in braces or quotes.
    formula: bool,
}

/// The words of a line. Commas are spaces; brackets and `=` are words; what stands in braces or quotes
/// is one.
fn words(line: &str) -> Result<Vec<Word>, String> {
    let mut out = Vec::new();
    let b: Vec<(usize, char)> = line.char_indices().collect();
    let mut i = 0;
    let end = |i: usize| b.get(i).map_or(line.len(), |c| c.0);
    while let Some(&(at, c)) = b.get(i) {
        match c {
            c if c.is_whitespace() || c == ',' => i += 1,
            '(' | ')' | '=' => {
                out.push(Word { text: c.to_string(), from: at, to: at + 1, formula: false });
                i += 1;
            }
            '{' | '\'' | '"' => {
                let mut deep = 0;
                let mut j = i;
                loop {
                    match b.get(j).map(|x| x.1) {
                        None => return Err(format!("a {} is not closed", if c == '{' { "brace" } else { "quote" })),
                        Some('{') if c == '{' => deep += 1,
                        Some('}') if c == '{' => {
                            deep -= 1;
                            if deep == 0 {
                                break;
                            }
                        }
                        Some(x) if x == c && c != '{' && j > i => break,
                        _ => {}
                    }
                    j += 1;
                }
                out.push(Word { text: line[at + 1..b[j].0].to_string(), from: at, to: end(j + 1), formula: true });
                i = j + 1;
            }
            '}' => return Err("a brace is closed that was not opened".into()),
            _ => {
                let from = i;
                while b.get(i).is_some_and(|(_, c)| !c.is_whitespace() && !",()={}'\"".contains(*c)) {
                    i += 1;
                }
                out.push(Word { text: line[at..end(i)].to_string(), from: b[from].0, to: end(i), formula: false });
            }
        }
    }
    Ok(out)
}

fn formula(w: &Word) -> Result<Expr, String> {
    if w.formula {
        return expr::parse(&w.text);
    }
    match spice(&w.text) {
        Some(v) => Ok(Expr::Num(v)),
        None => expr::parse(&w.text),
    }
}

/// A word that is a number beyond doubt. `2N2222` is a name, though it begins like one.
fn is_number(w: &Word) -> bool {
    let unit = w.text.trim_start_matches(|c: char| c.is_ascii_digit() || "+-.".contains(c));
    let unit = unit.strip_prefix(['e', 'E']).filter(|r| r.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+')).map_or(unit, |r| r.trim_start_matches(|c: char| c.is_ascii_digit() || "+-".contains(c)));
    w.formula || spice(&w.text).is_some() && !unit.contains(|c: char| c.is_ascii_digit())
}

/// `a=1 b = {2}` among the words, taken out of them.
fn named(words: &mut Vec<Word>) -> Result<Vec<(String, Expr)>, String> {
    let mut out = Vec::new();
    let mut rest: Vec<Word> = Vec::with_capacity(words.len());
    let mut i = 0;
    while let Some(w) = words.get(i) {
        let Some(name) = (if w.text == "=" && !w.formula { rest.pop() } else { None }) else {
            rest.push(w.clone());
            i += 1;
            continue;
        };
        let Some(v) = words.get(i + 1) else { return Err(format!("nothing follows '{}='", name.text)) };
        let name = name.text.to_lowercase();
        out.push((name.clone(), formula(v)?));
        i += 2;
        // `TC=0.01,0.02`: the second value belongs to the name as well.
        if name == "tc" {
            if let Some(w) = words.get(i).filter(|w| is_number(w) && words.get(i + 1).is_none_or(|n| n.text != "=")) {
                out.push(("tc2".into(), formula(w)?));
                i += 1;
            }
        }
    }
    *words = rest;
    Ok(out)
}

fn take(params: &mut Vec<(String, Expr)>, name: &str) -> Option<Expr> {
    params.iter().position(|p| p.0 == name).map(|i| params.remove(i).1)
}

fn node(w: &Word) -> String {
    node_name(w.text.trim_matches(['[', ']']))
}

/// The name of a node. `gnd` stays as it is: a circuit may have a pin of that name.
pub fn node_name(t: &str) -> String {
    t.to_lowercase()
}

/// Whether a node that is no pin of its circuit is ground.
pub fn is_ground(node: &str) -> bool {
    matches!(node, "0" | "gnd" | "gnd!" | "$g_0")
}

// ---------------------------------------------------------------------------------------------
// Elements

fn element(line: &str) -> Result<Element, String> {
    let mut w = words(line)?;
    if w.is_empty() {
        return Err("there is nothing in its line".into());
    }
    let name = w.remove(0).text;
    let letter = name.chars().next().unwrap_or(' ').to_ascii_lowercase();
    let need = |w: &[Word], n: usize| if w.len() < n { Err("something is missing in its line".to_string()) } else { Ok(()) };
    need(&w, 2)?;
    let two = |w: &[Word]| vec![node(&w[0]), node(&w[1])];
    let (nodes, what) = match letter {
        'r' | 'c' | 'l' => {
            let mut p = named(&mut w)?;
            need(&w, 2)?;
            let nodes = two(&w);
            let mut rest = w.split_off(2);
            let value = take(&mut p, &letter.to_string());
            // `R1 a b 1k`, `R1 a b model 1k`, `R1 a b 1k model`
            let at = rest.iter().position(is_number);
            let value = match (value, at) {
                (Some(v), _) => Some(v),
                (None, Some(i)) => Some(formula(&rest.remove(i))?),
                _ => None,
            };
            let model = if rest.is_empty() { None } else { Some(rest.remove(0).text.to_lowercase()) };
            if let Some(more) = rest.first() {
                return Err(format!("'{}' in its line is not understood", more.text));
            }
            let start = take(&mut p, "ic");
            let tc = [take(&mut p, "tc").or_else(|| take(&mut p, "tc1")), take(&mut p, "tc2")];
            if let Some((other, _)) = p.iter().find(|x| !["m", "temp", "dtemp", "noise", "noisy"].contains(&x.0.as_str())) {
                return Err(format!("it has the property '{other}', which Electura cannot calculate"));
            }
            // So many of them side by side.
            let many = take(&mut p, "m");
            let times = |v: Expr, f: expr::Func| match &many { Some(m) => Expr::Call(f, vec![v, m.clone()]), None => v };
            (nodes, match letter {
                'r' => What::Resistor { value: value.map(|v| times(v, expr::Func::Div)), model, tc },
                'c' => What::Capacitor { value: value.map(|v| times(v, expr::Func::Mul)), model, start },
                _ => What::Inductor { value: times(value.ok_or("it has no value")?, expr::Func::Div), start },
            })
        }
        'k' => {
            let k = formula(&w.pop().unwrap_or_else(|| unreachable!()))?;
            (vec![], What::Coupling { of: w.iter().map(|x| x.text.to_lowercase()).collect(), k })
        }
        'v' | 'i' => source(&w, letter == 'i').map(|s| (two(&w), s))?,
        'b' => {
            let what = w.get(2).map(|x| x.text.to_lowercase()).unwrap_or_default();
            if w.get(3).is_none_or(|x| x.text != "=") || !["v", "i"].contains(&what.as_str()) {
                return Err("it needs V=… or I=…".into());
            }
            (two(&w), What::Formula { current: what == "i", formula: expr::parse(&line[w[3].to..])? })
        }
        'e' | 'g' | 'f' | 'h' => (two(&w), controlled(&w, letter, line)?),
        'd' | 'q' | 'm' | 'j' | 's' | 'w' | 'z' => {
            let p = named(&mut w)?;
            while w.last().is_some_and(|x| ["off", "on"].contains(&x.text.to_lowercase().as_str())) {
                w.pop();
            }
            let pins = match letter { 'd' | 'w' => 2, 's' => 4, _ => 3 };
            let least = pins + 1 + usize::from(letter == 'w');
            let mut area = None;
            while w.len() > least && w.last().is_some_and(is_number) {
                area = w.pop().map(|x| formula(&x)).transpose()?;
            }
            need(&w, least)?;
            let model = w.pop().map(|x| x.text.to_lowercase()).unwrap_or_default();
            let by = if letter == 'w' { w.pop().map(|x| x.text.to_lowercase()) } else { None };
            (w.iter().map(node).collect(), What::Device { letter, model, area, params: p, by })
        }
        'x' => {
            let p = named(&mut w)?;
            w.retain(|x| !x.text.eq_ignore_ascii_case("params:") && !x.text.is_empty());
            let name = w.pop().map(|x| x.text.to_lowercase()).ok_or("it names no circuit")?;
            (w.iter().map(node).collect(), What::Call { name, params: p })
        }
        't' | 'o' | 'u' => return Err("it is a transmission line, which Electura cannot calculate".into()),
        'a' | 'y' | 'n' => return Err("it is a block of one simulator only, which Electura cannot calculate".into()),
        _ => return Err("Electura does not know this kind of element".into()),
    };
    if nodes.iter().any(|n| n.is_empty() || ["(", ")", "="].contains(&n.as_str())) {
        return Err("its line cannot be understood".into());
    }
    Ok(Element { name, nodes, what })
}

fn source(w: &[Word], current: bool) -> Result<What, String> {
    let (mut dc, mut ac, mut wave) = (None, None, None);
    let mut i = 2;
    let plain = |w: &Word| !w.formula && ["(", ")", "="].contains(&w.text.as_str());
    while let Some(x) = w.get(i) {
        i += 1;
        let word = if x.formula { String::new() } else { x.text.to_lowercase() };
        let shape = match word.as_str() {
            "(" | ")" | "=" => continue,
            "dc" => {
                while w.get(i).is_some_and(plain) {
                    i += 1;
                }
                dc = Some(formula(w.get(i).ok_or("DC has no value")?)?);
                i += 1;
                continue;
            }
            "ac" => {
                let mut of = |or: f64| match w.get(i).filter(|x| is_number(x)) {
                    Some(x) => {
                        i += 1;
                        formula(x)
                    }
                    None => Ok(Expr::Num(or)),
                };
                ac = Some((of(1.0)?, of(0.0)?));
                continue;
            }
            "pulse" => Shape::Pulse,
            "sin" | "sine" => Shape::Sine,
            "exp" => Shape::Exp,
            "pwl" => Shape::Points,
            "sffm" | "am" | "trnoise" | "trrandom" | "external" | "wavefile" | "file" | "noise" => return Err(format!("its signal '{}' is one Electura cannot calculate", x.text)),
            _ => {
                dc = Some(formula(x)?);
                continue;
            }
        };
        let mut values = Vec::new();
        while let Some(x) = w.get(i).filter(|x| plain(x) || is_number(x) || x.formula) {
            i += 1;
            if !plain(x) {
                values.push(formula(x)?);
            } else if x.text == ")" {
                break;
            }
        }
        if let Some(x) = w.get(i).filter(|_| shape == Shape::Points && values.is_empty()) {
            return Err(format!("its points come from '{}', which is not in this file", x.text));
        }
        wave = Some((shape, values));
    }
    Ok(What::Source { current, dc, ac, wave })
}

/// Sources that follow a voltage (E, G) or a current (F, H): all are formulas here.
fn controlled(w: &[Word], letter: char, line: &str) -> Result<What, String> {
    let current = matches!(letter, 'g' | 'f');
    let by_volts = matches!(letter, 'e' | 'g');
    let key = w.get(2).map(|x| if x.formula { String::new() } else { x.text.to_lowercase() }).unwrap_or_default();
    let done = |formula| Ok(What::Formula { current, formula });
    let missing = || "something is missing in its line".to_string();
    match key.as_str() {
        "value" | "vol" | "cur" => {
            let at = if w.get(3).is_some_and(|x| x.text == "=") { 4 } else { 3 };
            let x = w.get(at).ok_or_else(missing)?;
            return done(expr::parse(if x.formula { &x.text } else { &line[x.from..] })?);
        }
        "table" => {
            let at = if w.get(3).is_some_and(|x| x.text == "=") { 4 } else { 3 };
            let x = w.get(at).filter(|x| x.formula).ok_or("its table has no formula in braces")?;
            let mut args = vec![expr::parse(&x.text)?];
            for p in w[at + 1..].iter().filter(|x| x.formula || !["(", ")", "="].contains(&x.text.as_str())) {
                args.push(formula(p)?);
            }
            if args.len() < 3 || args.len() % 2 == 0 {
                return Err("its table has a value without a partner".into());
            }
            return done(Expr::Call(expr::Func::Table, args));
        }
        "laplace" | "freq" | "chebyshev" | "foster" | "cauer" | "err" => return Err(format!("it is given by {}, which Electura cannot calculate", key.to_uppercase())),
        _ => {}
    }
    let plain: Vec<&Word> = w[2..].iter().filter(|x| x.formula || !["(", ")"].contains(&x.text.as_str())).collect();
    let (n, mut at) = match key.as_str() {
        "poly" => {
            let n = plain.get(1).and_then(|x| spice(&x.text)).filter(|n| (1.0..=50.0).contains(n)).ok_or("POLY needs its number of inputs")?;
            (n as usize, 2)
        }
        _ => (1, 0),
    };
    let mut inputs = Vec::new();
    for _ in 0..n {
        let take = plain.get(at..at + if by_volts { 2 } else { 1 }).ok_or_else(missing)?;
        at += take.len();
        inputs.push(if by_volts { Expr::Volts(node(take[0]), Some(node(take[1]))) } else { Expr::Amps(take[0].text.to_lowercase()) });
    }
    let values = plain[at..].iter().map(|x| formula(x)).collect::<Result<Vec<_>, _>>()?;
    if values.is_empty() || key != "poly" && values.len() > 1 {
        return Err("its gain is not one number".into());
    }
    // One value alone is the gain, also of a polynomial.
    let values = if n == 1 && values.len() == 1 { vec![Expr::Num(0.0), values[0].clone()] } else { values };
    done(polynomial(&inputs, values)?)
}

/// p0 + p1·x1 + … + p·x1² + p·x1·x2 + …, in the order SPICE counts them.
fn polynomial(x: &[Expr], p: Vec<Expr>) -> Result<Expr, String> {
    use expr::Func::{Add, Mul};
    let mut p = p.into_iter();
    let mut sum = p.next().unwrap_or(Expr::Num(0.0));
    let mut p = p.peekable();
    let mut of: Vec<usize> = vec![0];
    let mut factors = 0;
    while p.peek().is_some() {
        let Some(c) = p.next() else { break };
        if c != Expr::Num(0.0) {
            factors += of.len();
            if factors > FACTORS {
                return Err("its polynomial is too long".into());
            }
            let product = of.iter().fold(c, |a, i| Expr::Call(Mul, vec![a, x[*i].clone()]));
            sum = Expr::Call(Add, vec![sum, product]);
        }
        // The next product: the last factor that can go up does, and those behind it follow.
        match of.iter().rposition(|i| i + 1 < x.len()) {
            Some(k) => {
                let up = of[k] + 1;
                of[k..].iter_mut().for_each(|i| *i = up);
            }
            None => of = vec![0; of.len() + 1],
        }
    }
    Ok(sum)
}

// ---------------------------------------------------------------------------------------------
// Files

fn card(line: &str) -> Result<Card, String> {
    let mut w = words(line)?;
    w.remove(0);
    if w.len() < 2 {
        return Err("a .model line without a name or kind".into());
    }
    let name = w.remove(0).text;
    let of = |e: String| format!("model {name}: {e}");
    let like = w[0].text.to_lowercase().strip_prefix("ako:").map(str::to_string);
    if like.is_some() {
        w.remove(0);
    }
    let kind = if w.first().is_none_or(|x| ["(", "="].contains(&x.text.as_str())) || w.get(1).is_some_and(|x| x.text == "=") { String::new() } else { w.remove(0).text.to_lowercase() };
    if kind.is_empty() && like.is_none() {
        return Err(of("it does not say what it is".into()));
    }
    w.retain(|x| x.formula || !["(", ")"].contains(&x.text.as_str()));
    let params = named(&mut w).map_err(of)?;
    // Words without a value are switches, such as `pchan`.
    let mut params: Vec<(String, Expr)> = params.into_iter().filter(|p| !["dev", "lot"].contains(&p.0.as_str()) && !p.0.starts_with("dev/") && !p.0.starts_with("lot/")).collect();
    params.extend(w.iter().filter(|x| !is_number(x) && !x.formula && !x.text.contains('%')).map(|x| (x.text.to_lowercase(), Expr::Num(1.0))));
    Ok(Card { name, kind, params, like })
}

impl Deck {
    pub fn parse(text: &str) -> Result<Deck, String> {
        if text.len() > LARGEST {
            return Err(format!("the text has more than {} MB", LARGEST >> 20));
        }
        if let Some(why) = locked(text) {
            return Err(why);
        }
        let lines = lines(text);
        let mut at = 0;
        let deck = Deck::read(&lines, &mut at, 0)?;
        Ok(deck)
    }

    fn read(lines: &[Line], at: &mut usize, deep: usize) -> Result<Deck, String> {
        let mut d = Deck::default();
        while let Some(line) = lines.get(*at) {
            *at += 1;
            let t = line.text.as_str();
            let (head, rest) = t.split_at(t.find(char::is_whitespace).unwrap_or(t.len()));
            let here = |e: String| format!("line {}: {e}", line.from + 1);
            if !t.starts_with('.') {
                let e = element(t).map_err(|e| format!("{head}: {e}"))?;
                d.elements.push(e);
                if d.elements.len() > MOST {
                    return Err(format!("it has more than {MOST} elements"));
                }
                continue;
            }
            match head.to_lowercase().as_str() {
                ".model" => {
                    let c = card(t).map_err(here)?;
                    // The first one counts, as in a file with several sections.
                    d.models.entry(c.name.to_lowercase()).or_insert(c);
                }
                ".subckt" | ".macro" => {
                    if deep >= DEEP {
                        return Err(here("circuits are defined within each other too deeply".into()));
                    }
                    let mut s = head_of(t).map_err(here)?;
                    s.body = Deck::read(lines, at, deep + 1).map_err(|e| format!("{}, {e}", s.name))?;
                    d.subckts.entry(s.name.to_lowercase()).or_insert(s);
                }
                ".ends" | ".eom" if deep > 0 => return Ok(d),
                ".param" | ".params" | ".csparam" => {
                    let mut w = words(rest).map_err(here)?;
                    d.params.extend(named(&mut w).map_err(here)?);
                }
                ".func" => {
                    let (name, f) = function(rest).map_err(here)?;
                    d.funcs.insert(name, f);
                }
                ".include" | ".inc" | ".incl" => return Err(here(format!("it needs another file, {}: put the text of that file in as well", rest.trim()))),
                ".lib" if rest.split_whitespace().count() > 1 || rest.contains('.') => return Err(here(format!("it needs another file, {}: put the text of that file in as well", rest.trim()))),
                ".end" if deep == 0 => break,
                // What to calculate and how is said elsewhere.
                _ => {}
            }
        }
        if deep > 0 {
            return Err("its .ends is missing".into());
        }
        Ok(d)
    }
}

/// The first line of a `.subckt`.
fn head_of(line: &str) -> Result<Subckt, String> {
    let mut w = words(line)?;
    w.remove(0);
    if w.is_empty() {
        return Err("a .subckt without a name".into());
    }
    let name = w.remove(0).text;
    let params = named(&mut w)?;
    if let Some(i) = w.iter().position(|x| x.text.eq_ignore_ascii_case("optional:") || x.text.eq_ignore_ascii_case("text:")) {
        w.truncate(i);
    }
    w.retain(|x| !x.text.eq_ignore_ascii_case("params:") && !["(", ")"].contains(&x.text.as_str()));
    Ok(Subckt { name, pins: w.iter().map(node).collect(), params, body: Deck::default() })
}

/// `name(a,b) {formula}`, with or without a `=`.
fn function(text: &str) -> Result<(String, Own), String> {
    let (head, body) = text.split_once(')').ok_or("a .func without brackets")?;
    let (name, args) = head.split_once('(').ok_or("a .func without brackets")?;
    let args = args.split(',').map(|a| a.trim().to_lowercase()).filter(|a| !a.is_empty()).collect();
    Ok((name.trim().to_lowercase(), Own { args, body: expr::parse(body.trim().trim_start_matches('='))? }))
}

/// Why a file cannot be read at all, when its maker has locked it.
pub fn locked(text: &str) -> Option<String> {
    let start: String = text.chars().take(4000).collect::<String>().to_lowercase();
    if start.contains("ltspice encrypted") || start.contains("$cdnencstart") || start.contains(".prot\n") || text.contains("$CDNENCSTART") {
        return Some("the maker has encrypted this file for one simulator, so nothing else can read it. Ask for an open model, or look for one of a part like it".into());
    }
    (text.contains('\0')).then(|| "this is not a text file".to_string())
}

// ---------------------------------------------------------------------------------------------
// What is in a file, without reading all of it

/// A model or circuit that a file defines.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    /// Kind of a `.model`; empty for a `.subckt`.
    pub kind: String,
    /// Nodes of a `.subckt`.
    pub pins: Vec<String>,
    from: usize,
    to: usize,
}

pub struct Outline<'a> {
    text: Vec<&'a str>,
    pub entries: Vec<Entry>,
    /// Lines with parameters and functions that count for the whole file: name, first and last line.
    common: Vec<(String, usize, usize)>,
}

impl<'a> Outline<'a> {
    pub fn new(text: &'a str) -> Result<Outline<'a>, String> {
        if text.len() > LARGEST {
            return Err(format!("The file is larger than {} MB. Take the part you need out of it, in a file of its own.", LARGEST >> 20));
        }
        if let Some(why) = locked(text) {
            return Err(format!("This file cannot be used: {why}."));
        }
        let mut entries = Vec::new();
        let mut common = Vec::new();
        let mut open: Vec<(Option<Subckt>, usize)> = Vec::new();
        for line in lines(text) {
            let head = line.text.split_whitespace().next().unwrap_or("").to_lowercase();
            match head.as_str() {
                ".subckt" | ".macro" => open.push((head_of(&line.text).ok(), line.from)),
                ".ends" | ".eom" => {
                    if let (Some((Some(s), from)), true) = (open.pop(), open.is_empty()) {
                        entries.push(Entry { name: s.name, kind: String::new(), pins: s.pins, from, to: line.to });
                    }
                }
                _ if !open.is_empty() => {}
                ".model" => {
                    if let Ok(c) = card(&line.text) {
                        entries.push(Entry { name: c.name, kind: if c.kind.is_empty() { "like another".into() } else { c.kind }, pins: vec![], from: line.from, to: line.to });
                    }
                }
                ".param" | ".params" => {
                    let mut w = words(&line.text[head.len()..]).unwrap_or_default();
                    common.extend(named(&mut w).unwrap_or_default().into_iter().map(|p| (p.0, line.from, line.to)));
                }
                ".func" => common.extend(function(&line.text[head.len()..]).ok().map(|f| (f.0, line.from, line.to))),
                _ => {}
            }
        }
        Ok(Outline { text: text.lines().collect(), entries, common })
    }

    /// The text of one model with all it needs from the same file, and nothing else.
    pub fn extract(&self, name: &str) -> Option<String> {
        let at = self.entries.iter().position(|e| e.name.eq_ignore_ascii_case(name))?;
        let mut of: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        for e in &self.entries {
            of.entry(e.name.to_lowercase()).or_insert_with(|| vec![(e.from, e.to)]);
        }
        for (n, from, to) in &self.common {
            of.entry(n.clone()).or_default().push((*from, *to));
        }
        let first = (self.entries[at].from, self.entries[at].to);
        let mut taken = vec![first];
        let mut next = 0;
        while let Some(&(from, to)) = taken.get(next) {
            next += 1;
            for line in self.text[from..=to].iter().filter(|l| !l.trim_start().starts_with('*')) {
                for word in line.split(|c: char| c.is_whitespace() || ",(){}='+*/;".contains(c)).chain(line.split(|c: char| c.is_whitespace() || ",(){}='\"".contains(c))) {
                    let word = word.to_lowercase();
                    for r in of.remove(word.strip_prefix("ako:").unwrap_or(&word)).into_iter().flatten() {
                        if !taken.contains(&r) {
                            taken.push(r);
                        }
                    }
                }
            }
        }
        taken.sort_unstable();
        let mut out = String::new();
        for (from, to) in taken {
            // The comment above a circuit often says what its pins are.
            let mut start = from;
            while (from, to) == first && start > 0 && from - start < 40 && self.text[start - 1].trim_start().starts_with('*') {
                start -= 1;
            }
            for line in &self.text[start..=to] {
                out.push_str(line.trim_end());
                out.push('\n');
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(line: &str) -> Element {
        element(line).unwrap_or_else(|e| panic!("{line}: {e}"))
    }

    #[test]
    fn elements_as_makers_write_them() {
        assert!(matches!(one("R1 a b 4.7k").what, What::Resistor { value: Some(Expr::Num(v)), model: None, .. } if v == 4700.0));
        assert!(matches!(one("R1 a b rmod 4.7k").what, What::Resistor { value: Some(_), model: Some(m), .. } if m == "rmod"));
        assert!(matches!(one("R1 a b 1k TC=0.01,0.02").what, What::Resistor { tc: [Some(Expr::Num(a)), Some(Expr::Num(b))], .. } if (a, b) == (0.01, 0.02)));
        assert!(matches!(one("C1 a GND 1u IC=5").what, What::Capacitor { start: Some(_), .. }));
        assert_eq!(one("C1 a GND 1u").nodes, ["a", "gnd"]);
        for (line, nodes, model) in [("Q1 C B E 2N2222", 3, "2n2222"), ("Q1 1 2 3 0 2N2222 1.5", 4, "2n2222"), ("Q1 1 2 3 [4] QX off", 4, "qx"), ("M1 D G S S IRF540 L=1u W=2u", 4, "irf540"), ("M1 D G S IRF540", 3, "irf540"), ("D1 a k 1N4148 2", 2, "1n4148"), ("S1 a b c d SMOD ON", 4, "smod"), ("J1 d g s J2N3819", 3, "j2n3819")] {
            let e = one(line);
            assert_eq!(e.nodes.len(), nodes, "{line}");
            assert!(matches!(e.what, What::Device { model: m, .. } if m == model), "{line}");
        }
        assert!(matches!(one("X1 1 2 3 OPA PARAMS: GAIN={2*k} A=3").what, What::Call { name, params } if name == "opa" && params.len() == 2));
        assert!(matches!(one("V1 a 0 DC 5 AC 1 SIN(0 1 1k)").what, What::Source { dc: Some(_), ac: Some(_), wave: Some((Shape::Sine, v)), .. } if v.len() == 3));
        assert!(matches!(one("V1 a 0 PWL 0 0 1m {5*2}").what, What::Source { wave: Some((Shape::Points, v)), dc: None, .. } if v.len() == 4));
        assert!(matches!(one("V1 a 0 PULSE 0 5 0 1n 1n 1u 2u").what, What::Source { wave: Some((Shape::Pulse, v)), .. } if v.len() == 7));
        for line in ["T1 1 0 2 0 Z0=50", "R1 a", "R1 a b", "B1 a b 5", "E1 a b LAPLACE {V(1)} = {1/(1+s)}", "A1 1 2 3 foo", "E1 a b {", "V1 a 0 SFFM(0 1)", "C1 a b 1u Rser=1"] {
            assert!(element(line).is_err() || line == "R1 a b", "{line}");
        }
    }

    #[test]
    fn sources_that_follow_others() {
        let at = |line: &str| -> f64 {
            let What::Formula { formula, .. } = one(line).what else { panic!("{line}") };
            let p = expr::Program::new(&formula.bind(&Default::default()).unwrap()).unwrap();
            let v: Vec<f64> = p.inputs.iter().map(|i| match i {
                expr::Input::Node(n) => match n.as_str() { "a" => 2.0, "b" => 3.0, "c" => 5.0, _ => 0.0 },
                expr::Input::Source(_) => 7.0,
            }).collect();
            p.run(&v, 0.0, &mut Default::default())
        };
        assert_eq!(at("E1 1 0 a 0 10"), 20.0);
        assert_eq!(at("E1 1 0 (a,0) 10"), 20.0);
        assert_eq!(at("G1 1 0 VALUE={V(a)*V(b)}"), 6.0);
        assert_eq!(at("E1 1 0 VALUE = { V(a) + 1 }"), 3.0);
        assert_eq!(at("F1 1 0 VX 2"), 14.0);
        assert_eq!(at("E1 1 0 POLY(1) a 0 1 2 3"), 1.0 + 4.0 + 12.0);
        assert_eq!(at("E1 1 0 POLY(1) a 0 4"), 8.0);
        // a, b, c; aa, ab, ac, bb, bc, cc
        assert_eq!(at("E1 1 0 POLY(3) a 0 b 0 c 0  0  1 1 1  0 1 0 0 1 0"), 10.0 + 6.0 + 15.0);
        assert_eq!(at("F1 1 0 POLY(2) V1 V2 1 1 1"), 15.0);
        assert_eq!(at("E1 1 0 TABLE {V(a)} = (0,0) (4,8)"), 4.0);
        assert_eq!(at("B1 1 0 V=V(a)>1 ? 5 : 6"), 5.0);
    }

    const FILE: &str = "* A library\n.param k=2 other=3\n.func twice(x) {2*x}\n.model Dx D(IS=1n\n+ N=1.5)\n.model Dy D(IS=2n)\n.model Dz AKO:Dx (RS=1)\n* Connections: in out\n.SUBCKT Part in out PARAMS: R={twice(k)}\nD1 in out Dz\nX1 in out inner\n.ENDS\n.subckt inner a b\nR1 a b 1k\n.ends inner\n.subckt unused a\nR1 a 0 {other}\n.ends\n.end\n";

    #[test]
    fn a_library_and_one_part_of_it() {
        let d = Deck::parse(FILE).unwrap();
        assert_eq!((d.models.len(), d.subckts.len(), d.params.len()), (3, 3, 2));
        assert_eq!(d.models["dz"].like.as_deref(), Some("dx"));
        let o = Outline::new(FILE).unwrap();
        assert_eq!(o.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Dx", "Dy", "Dz", "Part", "inner", "unused"]);
        let text = o.extract("PART").unwrap();
        let d = Deck::parse(&text).unwrap();
        assert!(text.contains("Connections") && !text.contains("Dy"), "{text}");
        assert_eq!((d.models.len(), d.subckts.len(), d.funcs.len(), d.params.len()), (2, 2, 1, 2), "{text}");
    }

    #[test]
    fn files_that_cannot_be_used_say_why() {
        for (text, word) in [
            (".subckt a 1 2\nR1 1 2 1", ".ends"), (".include other.lib", "other.lib"), ("* LTspice Encrypted File\n* aa bb", "encrypted"), (".model x", "line 1"), (".subckt a 1\nR1 1 0 {1+}\n.ends", "R1"), ("R1 a b {", "brace"), ("R1 a b}1k", "brace"),
        ] {
            let e = Deck::parse(text).unwrap_err();
            assert!(e.contains(word), "{text}: {e}");
        }
        assert!(Deck::parse(&".subckt a 1\n".repeat(1000)).is_err());
        // Cut off or changed anywhere, it is an answer and not an end.
        for i in 0..FILE.len() {
            let _ = Deck::parse(&FILE[..i]);
            let _ = Deck::parse(&format!("{}({}", &FILE[..i], &FILE[i..]));
            let _ = Outline::new(&FILE[i..]).map(|o| o.extract("part"));
        }
    }
}

//! Formulas in models: `{2*pi*f}`, `V(in,out)*limit(I(V1),0,1)`.
//!
//! A formula is read into a tree, its parameters are put in when the circuit is built, and what is
//! left becomes a [`Program`]: a list of steps that gives the value and how it changes with every
//! voltage and current in it. The solver needs both.

use std::collections::{BTreeMap, HashMap};

/// How deep brackets, and functions of functions, may go.
const DEEP: usize = 60;
/// Steps of one formula, after functions of the file have been put in.
const LONG: usize = 20_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(f64),
    /// A parameter, or the argument of a function of the file.
    Name(String),
    /// Voltage of a node, against another one or ground.
    Volts(String, Option<String>),
    /// Current through a voltage source.
    Amps(String),
    Time,
    Call(Func, Vec<Expr>),
    /// A function the file defines.
    Own(String, Vec<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Func {
    Add, Sub, Mul, Div, Pow, Neg, Not, And, Or, Lt, Le, Gt, Ge, Eq, Ne, If,
    Abs, Sqrt, Exp, Ln, Log10, Sin, Cos, Tan, Asin, Acos, Atan, Atan2, Sinh, Cosh, Tanh,
    Min, Max, Limit, Sgn, Step, Ramp, Pwr, Pwrs, Floor, Ceil, Int, Hypot, Table,
}

use Func::*;

/// Name in a file, function, smallest and largest number of arguments.
const FUNCS: &[(&str, Func, usize, usize)] = &[
    ("abs", Abs, 1, 1), ("sqrt", Sqrt, 1, 1), ("exp", Exp, 1, 1), ("ln", Ln, 1, 1), ("log", Ln, 1, 1), ("log10", Log10, 1, 1),
    ("sin", Sin, 1, 1), ("cos", Cos, 1, 1), ("tan", Tan, 1, 1), ("asin", Asin, 1, 1), ("arcsin", Asin, 1, 1), ("acos", Acos, 1, 1), ("arccos", Acos, 1, 1),
    ("atan", Atan, 1, 1), ("arctan", Atan, 1, 1), ("atan2", Atan2, 2, 2), ("sinh", Sinh, 1, 1), ("cosh", Cosh, 1, 1), ("tanh", Tanh, 1, 1),
    ("min", Min, 2, 2), ("max", Max, 2, 2), ("limit", Limit, 3, 3), ("if", If, 3, 3), ("sgn", Sgn, 1, 1), ("sign", Sgn, 1, 1),
    ("u", Step, 1, 1), ("stp", Step, 1, 1), ("uramp", Ramp, 1, 1), ("pwr", Pwr, 2, 2), ("pwrs", Pwrs, 2, 2), ("pow", Pow, 2, 2),
    ("floor", Floor, 1, 1), ("ceil", Ceil, 1, 1), ("int", Int, 1, 1), ("hypot", Hypot, 2, 2), ("table", Table, 3, 4000),
];

/// Functions of other simulators that need a memory or a filter, which a formula here has not.
const NOT_HERE: &[&str] = &["ddt", "sdt", "idt", "idtmod", "laplace", "delay", "absdelay", "freq", "chebyshev", "rand", "random", "white", "gauss", "agauss", "unif", "aunif", "mc", "m", "p", "r", "img", "schedule", "inoise", "pwl"];

struct Reader<'a> {
    text: &'a [char],
    at: usize,
    deep: usize,
    nodes: usize,
}

/// Read a formula, without the braces or quotes around it.
pub fn parse(text: &str) -> Result<Expr, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut r = Reader { text: &chars, at: 0, deep: 0, nodes: 0 };
    let e = r.choice()?;
    r.space();
    match r.text.get(r.at) {
        None => Ok(e),
        Some(c) => Err(format!("'{c}' is not expected in '{}'", short(text))),
    }
}

fn short(text: &str) -> String {
    let t: String = text.chars().take(60).collect();
    if t.len() < text.len() { t + "…" } else { t }
}

impl Reader<'_> {
    fn space(&mut self) {
        while self.text.get(self.at).is_some_and(|c| c.is_whitespace() || matches!(c, '{' | '}' | '\'')) {
            self.at += 1;
        }
    }

    /// Take one of these signs, the longest first.
    fn sign(&mut self, signs: &[(&str, Func)]) -> Option<Func> {
        self.space();
        for (s, f) in signs {
            if self.text[self.at..].iter().copied().take(s.len()).eq(s.chars()) {
                self.at += s.len();
                return Some(*f);
            }
        }
        None
    }

    fn take(&mut self, c: char) -> bool {
        self.space();
        let is = self.text.get(self.at) == Some(&c);
        self.at += usize::from(is);
        is
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.take(c) { Ok(()) } else { Err(format!("a '{c}' is missing in '{}'", short(&self.text.iter().collect::<String>()))) }
    }

    fn node(&mut self, f: Func, args: Vec<Expr>) -> Result<Expr, String> {
        self.nodes += 1;
        if self.nodes > LONG {
            return Err("the formula is too long".into());
        }
        Ok(Expr::Call(f, args))
    }

    fn deeper<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> {
        self.deep += 1;
        if self.deep > DEEP {
            return Err("the formula has too many brackets in each other".into());
        }
        let out = read(self);
        self.deep -= 1;
        out
    }

    fn choice(&mut self) -> Result<Expr, String> {
        self.deeper(|r| {
            let c = r.level(0)?;
            if !r.take('?') {
                return Ok(c);
            }
            let a = r.choice()?;
            r.expect(':')?;
            let b = r.choice()?;
            r.node(If, vec![c, a, b])
        })
    }

    fn level(&mut self, n: usize) -> Result<Expr, String> {
        const LEVELS: &[&[(&str, Func)]] = &[
            &[("||", Or), ("|", Or)],
            &[("&&", And), ("&", And)],
            &[("==", Eq), ("!=", Ne), ("<>", Ne), ("<=", Le), (">=", Ge), ("<", Lt), (">", Gt)],
            &[("+", Add), ("-", Sub)],
            &[("*", Mul), ("/", Div)],
        ];
        let Some(signs) = LEVELS.get(n) else { return self.sign_before() };
        let mut a = self.level(n + 1)?;
        loop {
            // `**` is a power and belongs to the next level.
            self.space();
            if n == 4 && self.text[self.at..].starts_with(&['*', '*']) {
                return Ok(a);
            }
            let Some(f) = self.sign(signs) else { return Ok(a) };
            let b = self.level(n + 1)?;
            a = self.node(f, vec![a, b])?;
        }
    }

    fn sign_before(&mut self) -> Result<Expr, String> {
        match self.sign(&[("-", Neg), ("+", Add), ("!", Not), ("~", Not)]) {
            Some(Add) => self.deeper(Self::sign_before),
            Some(f) => {
                let a = self.deeper(Self::sign_before)?;
                self.node(f, vec![a])
            }
            None => self.power(),
        }
    }

    fn power(&mut self) -> Result<Expr, String> {
        let a = self.atom()?;
        if self.sign(&[("**", Pow), ("^", Pow)]).is_none() {
            return Ok(a);
        }
        let b = self.deeper(Self::sign_before)?;
        self.node(Pow, vec![a, b])
    }

    fn word(&mut self, more: &str) -> String {
        self.space();
        let from = self.at;
        while self.text.get(self.at).is_some_and(|c| c.is_alphanumeric() || more.contains(*c)) {
            self.at += 1;
        }
        self.text[from..self.at].iter().collect()
    }

    /// The name of a node or source: nearly anything up to a comma or bracket.
    fn place(&mut self) -> Result<String, String> {
        self.space();
        let from = self.at;
        while self.text.get(self.at).is_some_and(|c| !c.is_whitespace() && !",()".contains(*c)) {
            self.at += 1;
        }
        if from == self.at {
            return Err("a name is missing between brackets".into());
        }
        Ok(self.text[from..self.at].iter().collect::<String>().to_lowercase())
    }

    fn atom(&mut self) -> Result<Expr, String> {
        self.space();
        let Some(&c) = self.text.get(self.at) else { return Err("the formula ends too early".into()) };
        if c == '(' {
            self.at += 1;
            let e = self.choice()?;
            self.expect(')')?;
            return Ok(e);
        }
        if c.is_ascii_digit() || c == '.' {
            let from = self.at;
            while self.text.get(self.at).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
                self.at += 1;
            }
            if matches!(self.text.get(self.at), Some('e' | 'E')) {
                let sign = self.at + 1 + usize::from(matches!(self.text.get(self.at + 1), Some('+' | '-')));
                if self.text.get(sign).is_some_and(char::is_ascii_digit) {
                    self.at = sign;
                }
            }
            while self.text.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric() || *c == 'µ') {
                self.at += 1;
            }
            let t: String = self.text[from..self.at].iter().collect();
            return crate::value::spice(&t).map(Expr::Num).ok_or_else(|| format!("'{t}' is not a number"));
        }
        let name = self.word("_.:#$@").to_lowercase();
        if name.is_empty() {
            return Err(format!("'{c}' is not expected in '{}'", short(&self.text.iter().collect::<String>())));
        }
        if !self.take('(') {
            return Ok(match name.as_str() {
                "time" => Expr::Time,
                "pi" => Expr::Num(std::f64::consts::PI),
                "e" => Expr::Num(std::f64::consts::E),
                "true" => Expr::Num(1.0),
                "false" => Expr::Num(0.0),
                _ => Expr::Name(name),
            });
        }
        match name.as_str() {
            "v" => {
                let a = self.place()?;
                let b = if self.take(',') { Some(self.place()?) } else { None };
                self.expect(')')?;
                return Ok(Expr::Volts(a, b));
            }
            "i" => {
                let a = self.place()?;
                self.expect(')')?;
                return Ok(Expr::Amps(a));
            }
            _ => {}
        }
        let mut args = Vec::new();
        if !self.take(')') {
            loop {
                args.push(self.choice()?);
                if !self.take(',') {
                    break;
                }
            }
            self.expect(')')?;
        }
        if let Some((_, f, least, most)) = FUNCS.iter().find(|f| f.0 == name) {
            if !(*least..=*most).contains(&args.len()) || *f == Table && args.len() % 2 == 0 {
                return Err(format!("{name}() has {} values", args.len()));
            }
            return self.node(*f, args);
        }
        if NOT_HERE.contains(&name.as_str()) {
            return Err(format!("it uses the function {name}(), which Electura cannot calculate"));
        }
        self.nodes += 1;
        Ok(Expr::Own(name, args))
    }
}

/// A function the file defines: the names of its arguments, and what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub args: Vec<String>,
    pub body: Expr,
}

/// What the names in a formula stand for.
#[derive(Clone, Default)]
pub struct Scope {
    pub values: HashMap<String, f64>,
    pub funcs: BTreeMap<String, Own>,
}

impl Expr {
    /// Put in parameters and functions, and work out what is a number by then.
    pub fn bind(&self, scope: &Scope) -> Result<Expr, String> {
        let mut left = LONG;
        self.bound(scope, None, 0, &mut left)
    }

    fn bound(&self, scope: &Scope, args: Option<&HashMap<&str, Expr>>, deep: usize, left: &mut usize) -> Result<Expr, String> {
        if deep > DEEP * 4 {
            return Err("its functions call each other without an end".into());
        }
        *left = left.checked_sub(1).ok_or("the formula is too long")?;
        Ok(match self {
            Expr::Name(n) => match args.and_then(|a| a.get(n.as_str())) {
                Some(e) => e.clone(),
                None => Expr::Num(*scope.values.get(n).ok_or_else(|| format!("nothing says what '{n}' is"))?),
            },
            Expr::Call(f, list) => {
                let list = list.iter().map(|e| e.bound(scope, args, deep + 1, left)).collect::<Result<Vec<_>, _>>()?;
                fold(*f, list)
            }
            Expr::Own(name, given) => {
                let own = scope.funcs.get(name).ok_or_else(|| format!("nothing says what the function {name}() is"))?;
                if own.args.len() != given.len() {
                    return Err(format!("{name}() takes {} values and gets {}", own.args.len(), given.len()));
                }
                let given = given.iter().map(|e| e.bound(scope, args, deep + 1, left)).collect::<Result<Vec<_>, _>>()?;
                // Each place an argument is used has a copy of it.
                *left = left.checked_sub(given.iter().map(Expr::size).sum()).ok_or("the formula is too long")?;
                let inner: HashMap<&str, Expr> = own.args.iter().map(String::as_str).zip(given).collect();
                own.body.bound(scope, Some(&inner), deep + 1, left)?
            }
            other => other.clone(),
        })
    }

    fn size(&self) -> usize {
        match self {
            Expr::Call(_, list) | Expr::Own(_, list) => 1 + list.iter().map(Expr::size).sum::<usize>(),
            _ => 1,
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Expr::Num(v) => Some(*v),
            _ => None,
        }
    }
}

fn fold(f: Func, list: Vec<Expr>) -> Expr {
    let values: Option<Vec<f64>> = list.iter().map(Expr::number).collect();
    match values {
        Some(v) => Expr::Num(value(f, &v)),
        None => match (f, list[0].number()) {
            // A choice that is made already.
            (If, Some(c)) => list[if c != 0.0 { 1 } else { 2 }].clone(),
            _ => Expr::Call(f, list),
        },
    }
}

/// Something a formula depends on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Input {
    Node(String),
    Source(String),
}

#[derive(Clone, Debug)]
enum Op {
    Num(f64),
    Time,
    Input(usize),
    /// A function of earlier steps: where they begin in `refs`, and how many there are.
    Call(Func, usize, usize),
}

/// A formula ready to be worked out.
#[derive(Clone, Debug, Default)]
pub struct Program {
    ops: Vec<Op>,
    refs: Vec<usize>,
    pub inputs: Vec<Input>,
}

/// Memory for working out programs, used again and again.
#[derive(Clone, Debug, Default)]
pub struct Scratch {
    values: Vec<f64>,
    slopes: Vec<f64>,
    args: Vec<f64>,
    /// How the value changes with each input.
    pub partials: Vec<f64>,
}

impl Program {
    /// From a formula without names, see [`Expr::bind`].
    pub fn new(e: &Expr) -> Result<Program, String> {
        let mut p = Program::default();
        p.add(e)?;
        Ok(p)
    }

    fn input(&mut self, i: Input) -> usize {
        let at = self.inputs.iter().position(|x| *x == i).unwrap_or_else(|| {
            self.inputs.push(i);
            self.inputs.len() - 1
        });
        self.ops.push(Op::Input(at));
        self.ops.len() - 1
    }

    fn call(&mut self, f: Func, args: &[usize]) -> usize {
        let from = self.refs.len();
        self.refs.extend(args);
        self.ops.push(Op::Call(f, from, args.len()));
        self.ops.len() - 1
    }

    fn add(&mut self, e: &Expr) -> Result<usize, String> {
        Ok(match e {
            Expr::Num(v) => {
                self.ops.push(Op::Num(*v));
                self.ops.len() - 1
            }
            Expr::Time => {
                self.ops.push(Op::Time);
                self.ops.len() - 1
            }
            Expr::Volts(a, None) => self.input(Input::Node(a.clone())),
            Expr::Volts(a, Some(b)) => {
                let (a, b) = (self.input(Input::Node(a.clone())), self.input(Input::Node(b.clone())));
                self.call(Sub, &[a, b])
            }
            Expr::Amps(a) => self.input(Input::Source(a.clone())),
            Expr::Call(f, list) => {
                let args = list.iter().map(|x| self.add(x)).collect::<Result<Vec<_>, _>>()?;
                self.call(*f, &args)
            }
            Expr::Name(n) | Expr::Own(n, _) => return Err(format!("nothing says what '{n}' is")),
        })
    }

    /// Whether time is in it, so that it changes by itself.
    pub fn moves(&self) -> bool {
        self.ops.iter().any(|o| matches!(o, Op::Time))
    }

    /// The value for these inputs; afterwards `s.partials` says how it changes with each of them.
    pub fn run(&self, inputs: &[f64], time: f64, s: &mut Scratch) -> f64 {
        s.values.clear();
        for op in &self.ops {
            let v = match op {
                Op::Num(v) => *v,
                Op::Time => time,
                Op::Input(i) => inputs[*i],
                Op::Call(f, from, n) => {
                    s.args.clear();
                    s.args.extend(self.refs[*from..from + n].iter().map(|r| s.values[*r]));
                    value(*f, &s.args)
                }
            };
            s.values.push(v);
        }
        s.slopes.clear();
        s.slopes.resize(self.ops.len(), 0.0);
        s.partials.clear();
        s.partials.resize(self.inputs.len(), 0.0);
        let Some(last) = s.slopes.last_mut() else { return 0.0 };
        *last = 1.0;
        for (i, op) in self.ops.iter().enumerate().rev() {
            let slope = s.slopes[i];
            if slope == 0.0 {
                continue;
            }
            match op {
                Op::Input(k) => s.partials[*k] += slope,
                Op::Call(f, from, n) => {
                    let refs = &self.refs[*from..from + n];
                    s.args.clear();
                    s.args.extend(refs.iter().map(|r| s.values[*r]));
                    for (k, r) in refs.iter().enumerate() {
                        let d = slope * partial(*f, &s.args, k, s.values[i]);
                        s.slopes[*r] += d;
                    }
                }
                _ => {}
            }
        }
        // A slope without limits would throw the solver off; a steep one does the same work.
        for p in &mut s.partials {
            *p = if p.is_nan() { 0.0 } else { p.clamp(-1e12, 1e12) };
        }
        let v = s.values[self.ops.len() - 1];
        if v.is_nan() { 0.0 } else { v.clamp(-1e30, 1e30) }
    }
}

/// `exp` goes on as a straight line where it would leave the numbers.
const EXP_TOP: f64 = 200.0;

fn truth(b: bool) -> f64 {
    f64::from(u8::from(b))
}

/// x to the power y; for a negative x with a y that is not whole, of its size.
fn power(x: f64, y: f64) -> f64 {
    if x < 0.0 && y.fract() != 0.0 { x.abs().powf(y) } else { x.powf(y) }
}

fn value(f: Func, a: &[f64]) -> f64 {
    match f {
        Add => a[0] + a[1],
        Sub => a[0] - a[1],
        Mul => a[0] * a[1],
        // Dividing by nothing gives a very large number, not none at all.
        Div => a[0] / if a[1].abs() < 1e-32 { 1e-32f64.copysign(a[1]) } else { a[1] },
        Pow => power(a[0], a[1]),
        Neg => -a[0],
        Not => truth(a[0] == 0.0),
        And => truth(a[0] != 0.0 && a[1] != 0.0),
        Or => truth(a[0] != 0.0 || a[1] != 0.0),
        Lt => truth(a[0] < a[1]),
        Le => truth(a[0] <= a[1]),
        Gt => truth(a[0] > a[1]),
        Ge => truth(a[0] >= a[1]),
        Eq => truth(a[0] == a[1]),
        Ne => truth(a[0] != a[1]),
        If => if a[0] != 0.0 { a[1] } else { a[2] },
        Abs => a[0].abs(),
        Sqrt => a[0].max(0.0).sqrt(),
        Exp => if a[0] > EXP_TOP { EXP_TOP.exp() * (1.0 + a[0] - EXP_TOP) } else { a[0].exp() },
        Ln => a[0].abs().max(1e-300).ln(),
        Log10 => a[0].abs().max(1e-300).log10(),
        Sin => a[0].sin(),
        Cos => a[0].cos(),
        Tan => a[0].tan(),
        Asin => a[0].clamp(-1.0, 1.0).asin(),
        Acos => a[0].clamp(-1.0, 1.0).acos(),
        Atan => a[0].atan(),
        Atan2 => a[0].atan2(a[1]),
        Sinh => a[0].clamp(-EXP_TOP, EXP_TOP).sinh(),
        Cosh => a[0].clamp(-EXP_TOP, EXP_TOP).cosh(),
        Tanh => a[0].tanh(),
        Min => a[0].min(a[1]),
        Max => a[0].max(a[1]),
        Limit => a[0].max(a[1].min(a[2])).min(a[1].max(a[2])),
        Sgn => if a[0] == 0.0 { 0.0 } else { a[0].signum() },
        Step => truth(a[0] > 0.0),
        Ramp => a[0].max(0.0),
        Pwr => a[0].abs().powf(a[1]),
        Pwrs => a[0].abs().powf(a[1]).copysign(a[0]),
        Floor => a[0].floor(),
        Ceil => a[0].ceil(),
        Int => a[0].trunc(),
        Hypot => a[0].hypot(a[1]),
        Table => piece(a).map_or_else(|end| end, |(x0, y0, x1, y1)| y0 + (y1 - y0) * (a[0] - x0) / (x1 - x0)),
    }
}

/// The two points of a table around its first value, or the value at its end.
fn piece(a: &[f64]) -> Result<(f64, f64, f64, f64), f64> {
    let n = (a.len() - 1) / 2;
    let at = |i: usize| (a[1 + 2 * i], a[2 + 2 * i]);
    if a[0] <= at(0).0 {
        return Err(at(0).1);
    }
    for i in 1..n {
        let ((x0, y0), (x1, y1)) = (at(i - 1), at(i));
        if a[0] <= x1 && x1 > x0 {
            return Ok((x0, y0, x1, y1));
        }
    }
    Err(at(n - 1).1)
}

/// How a function with the value `v` changes with its argument `k`.
fn partial(f: Func, a: &[f64], k: usize, v: f64) -> f64 {
    match (f, k) {
        (Add, _) => 1.0,
        (Sub, 0) => 1.0,
        (Sub, _) | (Neg, _) => -1.0,
        (Mul, k) => a[1 - k],
        (Div, 0) => value(Div, &[1.0, a[1]]),
        (Div, _) => -value(Div, &[v, a[1]]),
        (Pow, 0) => if a[0] == 0.0 { if a[1] == 1.0 { 1.0 } else { 0.0 } } else { a[1] * v / a[0] },
        (Pow, _) => if a[0] == 0.0 { 0.0 } else { v * a[0].abs().ln() },
        (If, 0) => 0.0,
        (If, 1) => truth(a[0] != 0.0),
        (If, _) => truth(a[0] == 0.0),
        (Abs, _) => if a[0] < 0.0 { -1.0 } else { 1.0 },
        (Sqrt, _) => if v > 1e-12 { 0.5 / v } else { 0.0 },
        (Exp, _) => a[0].min(EXP_TOP).exp(),
        (Ln, _) => if a[0] == 0.0 { 0.0 } else { 1.0 / a[0] },
        (Log10, _) => if a[0] == 0.0 { 0.0 } else { std::f64::consts::LOG10_E / a[0] },
        (Sin, _) => a[0].cos(),
        (Cos, _) => -a[0].sin(),
        (Tan, _) => 1.0 + v * v,
        (Asin, _) => if a[0].abs() < 1.0 { 1.0 / (1.0 - a[0] * a[0]).sqrt() } else { 0.0 },
        (Acos, _) => if a[0].abs() < 1.0 { -1.0 / (1.0 - a[0] * a[0]).sqrt() } else { 0.0 },
        (Atan, _) => 1.0 / (1.0 + a[0] * a[0]),
        (Atan2, 0) => a[1] / (a[0] * a[0] + a[1] * a[1]).max(1e-300),
        (Atan2, _) => -a[0] / (a[0] * a[0] + a[1] * a[1]).max(1e-300),
        (Sinh, _) => value(Cosh, a),
        (Cosh, _) => value(Sinh, a),
        (Tanh, _) => 1.0 - v * v,
        (Min, k) => truth(a[k] < a[1 - k] || k == 0 && a[0] == a[1]),
        (Max, k) => truth(a[k] > a[1 - k] || k == 0 && a[0] == a[1]),
        (Limit, k) => if a[k] == v && (k == 0 || a[0] != v) { 1.0 } else { 0.0 },
        (Ramp, _) => truth(a[0] > 0.0),
        (Pwr, 0) => if a[0] == 0.0 { 0.0 } else { a[1] * v / a[0] },
        (Pwrs, 0) => if a[0] == 0.0 { 0.0 } else { a[1] * v.abs() / a[0].abs() },
        (Pwr | Pwrs, _) => if a[0] == 0.0 { 0.0 } else { v * a[0].abs().ln() },
        (Hypot, k) => if v == 0.0 { 0.0 } else { a[k] / v },
        (Table, 0) => piece(a).map_or(0.0, |(x0, y0, x1, y1)| (y1 - y0) / (x1 - x0)),
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(text: &str) -> f64 {
        let scope = Scope { values: HashMap::from([("a".into(), 2.0), ("tail.x".into(), 7.0)]), funcs: BTreeMap::from([("sq".into(), Own { args: vec!["x".into()], body: parse("x*x").unwrap() })]) };
        parse(text).and_then(|e| e.bind(&scope)).unwrap_or_else(|e| panic!("{text}: {e}")).number().unwrap_or_else(|| panic!("{text} is no number"))
    }

    #[test]
    fn formulas_that_are_numbers() {
        for (text, v) in [
            ("1+2*3", 7.0), ("(1+2)*3", 9.0), ("-2**2", -4.0), ("2^3^2", 512.0), ("2**-1", 0.5), ("10k/2.5k", 4.0), ("{a*3}", 6.0), ("a>1 ? 5 : 6", 5.0), ("if(a<1,5,6)", 6.0),
            ("limit(5,0,1)", 1.0), ("limit(-5,1,0)", 0.0), ("min(3,a)", 2.0), ("sq(a+1)", 9.0), ("sq(sq(a))", 16.0), ("table(1.5, 1,10, 2,20, 3,0)", 15.0), ("table(9,1,10,2,20)", 20.0),
            ("1e-3*1Meg", 1000.0), ("a==2 && !0", 1.0), ("pwrs(-2,2)", -4.0), ("u(1)", 1.0), ("tail.x", 7.0), ("8/2/2", 2.0), ("5-3-1", 1.0), ("2*-3", -6.0),
        ] {
            assert!((number(text) - v).abs() < 1e-12, "{text}: {}", number(text));
        }
    }

    #[test]
    fn what_is_not_a_formula_is_refused() {
        for text in ["", "1+", "(1", "1)", "sin()", "sin(1,2)", "foo(1)", "b", "ddt(V(1))", "1 2", "v()", "table(1,2)", "$"] {
            let all = parse(text).and_then(|e| e.bind(&Scope::default()));
            assert!(all.is_err(), "{text}: {all:?}");
        }
        // Neither deep nor endless ones take the program down.
        assert!(parse(&"(".repeat(100_000)).is_err());
        assert!(parse(&"-".repeat(100_000)).is_err());
        let round = Scope { funcs: BTreeMap::from([("f".into(), Own { args: vec!["x".into()], body: parse("f(x)+f(x)").unwrap() })]), ..Default::default() };
        assert!(parse("f(1)").unwrap().bind(&round).is_err());
    }

    #[test]
    fn slopes_are_those_of_the_formula() {
        for text in [
            "V(a)*V(b)+I(v1)", "V(a,b)**3", "exp(V(a)/2)*sin(V(b))", "sqrt(V(a)*V(a)+1)/V(b)", "tanh(3*V(a,b))*I(v1)", "if(V(a)>V(b), V(a)*2, V(b)*3)", "table(V(a), 0,0, 1,5, 2,7, 9,1)",
            "limit(V(a), -1, 1)+V(b)", "pwrs(V(a,b),1.5)", "ln(V(a))*atan(V(b))", "max(V(a),V(b))-min(V(a),I(v1))", "V(a)**V(b)", "hypot(V(a),V(b))", "atan2(V(a),V(b))", "cosh(V(a))+sinh(V(b))+asin(I(v1))+log10(V(a))",
        ] {
            let p = Program::new(&parse(text).unwrap().bind(&Scope::default()).unwrap()).unwrap();
            let mut s = Scratch::default();
            let given = |i: &Input| match i { Input::Node(n) if n == "a" => 1.3, Input::Node(_) => 0.7, Input::Source(_) => 0.4 };
            let at: Vec<f64> = p.inputs.iter().map(given).collect();
            p.run(&at, 0.0, &mut s);
            let slopes = s.partials.clone();
            for (i, slope) in slopes.iter().enumerate() {
                let (mut up, mut down) = (at.clone(), at.clone());
                up[i] += 1e-6;
                down[i] -= 1e-6;
                let measured = (p.run(&up, 0.0, &mut s) - p.run(&down, 0.0, &mut s)) / 2e-6;
                assert!((slope - measured).abs() < 1e-6 * (1.0 + measured.abs()), "{text}, {:?}: {slope} and not {measured}", p.inputs[i]);
            }
        }
    }
}

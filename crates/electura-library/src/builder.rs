//! Drawing helpers shared by the built-in symbols, the pin-table DSL used for ICs, and the public
//! box-symbol generator.
//!
//! All coordinates are schematic units (1 unit = 10 mil), x to the right, y **down**. Angles are
//! degrees measured from +x toward +y (clockwise on screen), the same convention as
//! [`electura_core::Graphic::Arc`].

use electura_core::{Fill, Graphic, Pin, PinDir, PinType, Side, Symbol};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Pin pitch of every symbol.
pub(crate) const PITCH: f64 = 10.0;

/// Short pin-type aliases, also the letters of the pin-table DSL (see [`ic`]).
pub(crate) const IN: PinType = PinType::Input;
pub(crate) const OUT: PinType = PinType::Output;
#[allow(dead_code)]
pub(crate) const BI: PinType = PinType::Bidirectional;
pub(crate) const TRI: PinType = PinType::TriState;
pub(crate) const PAS: PinType = PinType::Passive;
pub(crate) const PWR: PinType = PinType::PowerIn;
pub(crate) const PWO: PinType = PinType::PowerOut;
pub(crate) const OC: PinType = PinType::OpenCollector;
pub(crate) const NC: PinType = PinType::Nc;

pub(crate) use PinDir::{Down, Left, Right, Up};

fn r3(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// Rotate a point about the origin by `deg` (clockwise on screen).
pub(crate) fn rot(x: f64, y: f64, deg: f64) -> (f64, f64) {
    let (s, c) = deg.to_radians().sin_cos();
    (x * c - y * s, x * s + y * c)
}

/// Points along a circular arc from `a1` to `a2` degrees (either direction), `n` segments.
pub(crate) fn arc_pts(cx: f64, cy: f64, r: f64, a1: f64, a2: f64, n: usize) -> Vec<(f64, f64)> {
    (0..=n)
        .map(|i| {
            let a = (a1 + (a2 - a1) * i as f64 / n as f64).to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// How the cathode bar of a diode is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiodeKind {
    Plain,
    Schottky,
    Zener,
}

/// Fluent symbol builder.
pub(crate) struct Sym {
    s: Symbol,
    unit: u32,
}

impl Sym {
    pub fn new(name: &str, prefix: &str, category: &str, description: &str, keywords: &str) -> Sym {
        Sym {
            s: Symbol {
                id: format!("builtin:{name}"),
                name: name.to_string(),
                prefix: prefix.to_string(),
                description: description.to_string(),
                keywords: keywords.to_string(),
                category: category.to_string(),
                units: 1,
                ..Default::default()
            },
            unit: 0,
        }
    }

    pub fn done(self) -> Symbol {
        self.s
    }

    // ---- metadata ----------------------------------------------------------------------------

    pub fn value(mut self, v: &str) -> Sym {
        self.s.props.insert("value".into(), v.into());
        self
    }
    pub fn fp(mut self, footprint: &str) -> Sym {
        self.s.props.insert("footprint".into(), footprint.into());
        self
    }
    pub fn hide_names(mut self) -> Sym {
        self.s.hide_pin_names = true;
        self
    }
    pub fn hide_numbers(mut self) -> Sym {
        self.s.hide_pin_numbers = true;
        self
    }
    pub fn hide_pins(self) -> Sym {
        self.hide_names().hide_numbers()
    }
    pub fn power(mut self) -> Sym {
        self.s.power = true;
        self
    }
    /// Declare the number of units of a multi-unit symbol.
    pub fn units(mut self, n: u32) -> Sym {
        self.s.units = n;
        self
    }
    /// Select the unit that the following pins and graphics belong to (0 = all units).
    pub fn unit(mut self, u: u32) -> Sym {
        self.unit = u;
        self
    }

    // ---- pins --------------------------------------------------------------------------------

    /// Pin of length 10 with its connection point at (x, y).
    pub fn pin(self, number: &str, name: &str, x: f64, y: f64, dir: PinDir, kind: PinType) -> Sym {
        self.pin_l(number, name, x, y, dir, 10.0, kind)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn pin_l(
        mut self,
        number: &str,
        name: &str,
        x: f64,
        y: f64,
        dir: PinDir,
        length: f64,
        kind: PinType,
    ) -> Sym {
        self.s.pins.push(Pin {
            number: number.to_string(),
            name: name.to_string(),
            x: r3(x),
            y: r3(y),
            length: r3(length),
            dir,
            kind,
            unit: self.unit,
            hidden: false,
            inverted: false,
            clock: false,
        });
        self
    }

    /// Mark the pin added last as inverted (bubble).
    pub fn inv(mut self) -> Sym {
        if let Some(p) = self.s.pins.last_mut() {
            p.inverted = true;
        }
        self
    }
    /// Mark the pin added last as a clock input (wedge).
    pub fn clk(mut self) -> Sym {
        if let Some(p) = self.s.pins.last_mut() {
            p.clock = true;
        }
        self
    }
    /// Hide the pin added last (it still exists electrically).
    pub fn hidden(mut self) -> Sym {
        if let Some(p) = self.s.pins.last_mut() {
            p.hidden = true;
        }
        self
    }

    // ---- primitives --------------------------------------------------------------------------

    fn pts(p: &[(f64, f64)]) -> Vec<[f64; 2]> {
        p.iter().map(|&(x, y)| [r3(x), r3(y)]).collect()
    }

    /// Open polyline.
    pub fn line(mut self, p: &[(f64, f64)]) -> Sym {
        self.s.graphics.push(Graphic::Line {
            pts: Self::pts(p),
            closed: false,
            fill: Fill::None,
            unit: self.unit,
        });
        self
    }
    /// Closed polygon.
    pub fn poly(mut self, p: &[(f64, f64)], fill: Fill) -> Sym {
        self.s.graphics.push(Graphic::Line { pts: Self::pts(p), closed: true, fill, unit: self.unit });
        self
    }
    pub fn rect(mut self, x: f64, y: f64, w: f64, h: f64, fill: Fill) -> Sym {
        self.s.graphics.push(Graphic::Rect {
            x: r3(x),
            y: r3(y),
            w: r3(w),
            h: r3(h),
            fill,
            unit: self.unit,
        });
        self
    }
    pub fn circle(mut self, cx: f64, cy: f64, r: f64, fill: Fill) -> Sym {
        self.s.graphics.push(Graphic::Circle { cx: r3(cx), cy: r3(cy), r: r3(r), fill, unit: self.unit });
        self
    }
    /// Arc from `a1` to `a2` degrees, drawn with increasing angle (clockwise on screen).
    pub fn arc(mut self, cx: f64, cy: f64, r: f64, a1: f64, a2: f64) -> Sym {
        self.s.graphics.push(Graphic::Arc {
            cx: r3(cx),
            cy: r3(cy),
            r: r3(r),
            a1: r3(a1),
            a2: r3(a2),
            unit: self.unit,
        });
        self
    }
    pub fn text(mut self, x: f64, y: f64, text: &str, size: f64, anchor: &str) -> Sym {
        self.s.graphics.push(Graphic::Text {
            x: r3(x),
            y: r3(y),
            text: text.to_string(),
            size,
            anchor: anchor.to_string(),
            unit: self.unit,
        });
        self
    }

    // ---- compound shapes ---------------------------------------------------------------------

    /// Solid junction dot.
    pub fn dot(self, x: f64, y: f64) -> Sym {
        self.circle(x, y, 1.2, Fill::Solid)
    }

    /// "+" sign centred on (x, y), arm length `s`.
    pub fn plus(self, x: f64, y: f64, s: f64) -> Sym {
        self.line(&[(x - s, y), (x + s, y)]).line(&[(x, y - s), (x, y + s)])
    }
    /// "-" sign centred on (x, y), arm length `s`.
    pub fn minus(self, x: f64, y: f64, s: f64) -> Sym {
        self.line(&[(x - s, y), (x + s, y)])
    }

    /// Solid arrow head with its tip at (x, y), pointing in direction `deg`.
    pub fn head(self, x: f64, y: f64, deg: f64, len: f64) -> Sym {
        let w = len * 0.42;
        let (ax, ay) = rot(-len, -w, deg);
        let (bx, by) = rot(-len, w, deg);
        self.poly(&[(x, y), (x + ax, y + ay), (x + bx, y + by)], Fill::Solid)
    }

    /// Line from (x1, y1) to (x2, y2) with a solid arrow head at the end.
    pub fn arrow(self, x1: f64, y1: f64, x2: f64, y2: f64, head: f64) -> Sym {
        let deg = (y2 - y1).atan2(x2 - x1).to_degrees();
        self.line(&[(x1, y1), (x2, y2)]).head(x2, y2, deg, head)
    }

    /// Diode centred on (cx, cy) conducting in direction `deg` (0 = anode left, cathode right).
    /// The triangle is 10 long and 12 wide; no leads are drawn.
    pub fn diode(self, cx: f64, cy: f64, deg: f64, kind: DiodeKind) -> Sym {
        let t = |x: f64, y: f64| {
            let (rx, ry) = rot(x, y, deg);
            (cx + rx, cy + ry)
        };
        let s = self.poly(&[t(-5.0, -6.0), t(-5.0, 6.0), t(5.0, 0.0)], Fill::None);
        match kind {
            DiodeKind::Plain => s.line(&[t(5.0, -6.0), t(5.0, 6.0)]),
            DiodeKind::Schottky => s.line(&[
                t(7.5, -4.0),
                t(7.5, -6.0),
                t(5.0, -6.0),
                t(5.0, 6.0),
                t(2.5, 6.0),
                t(2.5, 4.0),
            ]),
            DiodeKind::Zener => s.line(&[t(7.5, -7.5), t(5.0, -6.0), t(5.0, 6.0), t(2.5, 7.5)]),
        }
    }

    /// Two small arrows for light, starting near (x, y) and travelling in direction `deg`.
    pub fn light(self, x: f64, y: f64, deg: f64) -> Sym {
        let (dx, dy) = rot(7.0, 0.0, deg);
        let (ox, oy) = rot(0.0, 4.5, deg);
        self.arrow(x, y, x + dx, y + dy, 3.0).arrow(x + ox, y + oy, x + ox + dx, y + oy + dy, 3.0)
    }
}

// ---------------------------------------------------------------------------------------------
// Box symbols
// ---------------------------------------------------------------------------------------------

/// Description of a rectangular "box" IC symbol: a pin table plus library metadata.
///
/// Pins are placed on a 10-unit pitch in the order they are listed, per side. The body is a
/// rectangle centred on the origin whose half-width and half-height are multiples of 10, so every
/// pin connection point lands on the 10-unit grid.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BoxSpec {
    /// Symbol id, e.g. `user:MyPart`.
    pub id: String,
    pub name: String,
    /// Reference designator prefix; `U` when empty.
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub keywords: String,
    #[serde(default)]
    pub category: String,
    pub pins: Vec<BoxPin>,
    /// Default properties of the symbol (`value`, `footprint`, `lcsc`, ...).
    #[serde(default)]
    pub props: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BoxPin {
    /// Pad number or name on the footprint.
    pub number: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "type")]
    pub kind: PinType,
    #[serde(default)]
    pub side: Side,
    #[serde(default)]
    pub inverted: bool,
    #[serde(default)]
    pub clock: bool,
    /// Leave one empty pin slot before this pin (visual grouping).
    #[serde(default)]
    pub gap: bool,
}

/// Pin length of box symbols.
pub const BOX_PIN_LENGTH: f64 = 20.0;
/// Estimated width of one pin-name character at the UI's pin-name size.
const CHAR_W: f64 = 3.0;
const MIN_BOX_WIDTH: f64 = 40.0;

fn up_to(v: f64, step: f64) -> f64 {
    (v / step).ceil() * step
}

/// Estimated drawn length of a pin name inside the body, including bubble/clock markers.
fn name_extent(p: &BoxPin) -> f64 {
    let chars = p.name.chars().count() as f64;
    let mut w = chars * CHAR_W;
    if p.clock {
        w += 4.0;
    }
    if chars > 0.0 || p.clock {
        w += 2.0;
    }
    w
}

/// Generate a rectangular IC symbol from a pin table. Never panics, whatever the input.
pub fn box_symbol(spec: &BoxSpec) -> Symbol {
    // Slots per side: `None` is a gap.
    let slots = |side: Side| -> Vec<Option<&BoxPin>> {
        let mut v: Vec<Option<&BoxPin>> = Vec::new();
        for p in spec.pins.iter().filter(|p| p.side == side) {
            if p.gap && !v.is_empty() {
                v.push(None);
            }
            v.push(Some(p));
        }
        v
    };
    let left = slots(Side::Left);
    let right = slots(Side::Right);
    let top = slots(Side::Top);
    let bottom = slots(Side::Bottom);

    let extent = |v: &[Option<&BoxPin>]| v.iter().flatten().map(|p| name_extent(p)).fold(0.0, f64::max);
    let (lw, rw, tw, bw) = (extent(&left), extent(&right), extent(&top), extent(&bottom));

    // Width: left and right names side by side with a gap, the top/bottom pin rows, and room
    // for the symbol name.
    let names_w = lw + rw + if lw > 0.0 && rw > 0.0 { 10.0 } else { 4.0 };
    let rows_w = (top.len().max(bottom.len()) as f64 + 1.0) * PITCH;
    let title_w = spec.name.chars().count().min(16) as f64 * CHAR_W + 10.0;
    let width = names_w.max(rows_w).max(title_w).max(MIN_BOX_WIDTH);
    let hw = up_to(width / 2.0, PITCH);

    // Height: the left/right rows, pushed down/up far enough to clear vertical top/bottom names.
    let rows = left.len().max(right.len());
    let top_pad = PITCH + if top.is_empty() || rows == 0 { 0.0 } else { up_to(tw, PITCH) };
    let bottom_pad = PITCH + if bottom.is_empty() || rows == 0 { 0.0 } else { up_to(bw, PITCH) };
    let rows_h = top_pad + rows.saturating_sub(1) as f64 * PITCH + bottom_pad;
    let tb_h = tw + bw + if tw > 0.0 && bw > 0.0 { 10.0 } else { 4.0 };
    let height = rows_h.max(tb_h).max(2.0 * PITCH);
    let hh = up_to(height / 2.0, PITCH);

    let mut pins: Vec<Pin> = Vec::with_capacity(spec.pins.len());
    let mut add = |p: &BoxPin, x: f64, y: f64, dir: PinDir| {
        pins.push(Pin {
            number: p.number.clone(),
            name: p.name.clone(),
            x,
            y,
            length: BOX_PIN_LENGTH,
            dir,
            kind: p.kind,
            unit: 0,
            hidden: false,
            inverted: p.inverted,
            clock: p.clock,
        });
    };
    let y0 = -hh + top_pad;
    for (i, p) in left.iter().enumerate() {
        if let Some(p) = p {
            add(p, -(hw + BOX_PIN_LENGTH), y0 + i as f64 * PITCH, PinDir::Right);
        }
    }
    for (i, p) in right.iter().enumerate() {
        if let Some(p) = p {
            add(p, hw + BOX_PIN_LENGTH, y0 + i as f64 * PITCH, PinDir::Left);
        }
    }
    let x0 = |n: usize| -((n / 2) as f64) * PITCH;
    for (i, p) in top.iter().enumerate() {
        if let Some(p) = p {
            add(p, x0(top.len()) + i as f64 * PITCH, -(hh + BOX_PIN_LENGTH), PinDir::Down);
        }
    }
    for (i, p) in bottom.iter().enumerate() {
        if let Some(p) = p {
            add(p, x0(bottom.len()) + i as f64 * PITCH, hh + BOX_PIN_LENGTH, PinDir::Up);
        }
    }

    Symbol {
        id: spec.id.clone(),
        name: spec.name.clone(),
        prefix: if spec.prefix.trim().is_empty() { "U".to_string() } else { spec.prefix.clone() },
        description: spec.description.clone(),
        keywords: spec.keywords.clone(),
        category: spec.category.clone(),
        units: 1,
        power: false,
        hide_pin_names: false,
        hide_pin_numbers: false,
        pins,
        graphics: vec![Graphic::Rect { x: -hw, y: -hh, w: 2.0 * hw, h: 2.0 * hh, fill: Fill::Body, unit: 0 }],
        props: spec.props.clone(),
    }
}

// ---------------------------------------------------------------------------------------------
// Pin-table DSL
// ---------------------------------------------------------------------------------------------

/// Parse a pin table.
///
/// Sections are separated by `|`; each starts with the side letter (`L`, `R`, `T`, `B`) followed
/// by whitespace-separated pins `number:name:type`. A lone `-` leaves a gap. The type is one
/// letter, optionally followed by flags:
///
/// | letter | type            | letter | type           |
/// |--------|-----------------|--------|----------------|
/// | `i`    | input           | `w`    | power in       |
/// | `o`    | output          | `W`    | power out      |
/// | `b`    | bidirectional   | `c`    | open collector |
/// | `t`    | tri-state       | `e`    | open emitter   |
/// | `p`    | passive         | `n`    | not connected  |
/// | `u`    | unspecified     |        |                |
///
/// Flags: `!` inversion bubble, `^` clock wedge. A leading `~` in a name marks an active-low
/// signal (shown literally). Panics on malformed input: tables are compile-time constants that
/// the tests exercise.
pub(crate) fn parse_pins(table: &str) -> Vec<BoxPin> {
    let mut pins = Vec::new();
    for section in table.split('|') {
        let mut tokens = section.split_whitespace();
        let side = match tokens.next() {
            Some("L") => Side::Left,
            Some("R") => Side::Right,
            Some("T") => Side::Top,
            Some("B") => Side::Bottom,
            Some(other) => panic!("bad side `{other}` in pin table `{table}`"),
            None => continue,
        };
        let mut gap = false;
        for tok in tokens {
            if tok == "-" {
                gap = true;
                continue;
            }
            let mut parts = tok.splitn(3, ':');
            let number = parts.next().unwrap_or_default();
            let name = parts.next().unwrap_or_else(|| panic!("pin `{tok}` has no name in `{table}`"));
            let ty = parts.next().unwrap_or_else(|| panic!("pin `{tok}` has no type in `{table}`"));
            let mut chars = ty.chars();
            let kind = match chars.next() {
                Some('i') => PinType::Input,
                Some('o') => PinType::Output,
                Some('b') => PinType::Bidirectional,
                Some('t') => PinType::TriState,
                Some('p') => PinType::Passive,
                Some('w') => PinType::PowerIn,
                Some('W') => PinType::PowerOut,
                Some('c') => PinType::OpenCollector,
                Some('e') => PinType::OpenEmitter,
                Some('n') => PinType::Nc,
                Some('u') => PinType::Unspecified,
                _ => panic!("pin `{tok}` has a bad type in `{table}`"),
            };
            let (mut inverted, mut clock) = (false, false);
            for flag in chars {
                match flag {
                    '!' => inverted = true,
                    '^' => clock = true,
                    _ => panic!("pin `{tok}` has a bad flag in `{table}`"),
                }
            }
            assert!(!number.is_empty(), "pin `{tok}` has no number in `{table}`");
            pins.push(BoxPin {
                number: number.to_string(),
                name: name.to_string(),
                kind,
                side,
                inverted,
                clock,
                gap,
            });
            gap = false;
        }
    }
    pins
}

/// A built-in box IC from a pin table (see [`parse_pins`]). The default value is the part name.
///
/// On top of the four sides the table may have an `N` section listing the numbers of pads that
/// are not connected inside the device (`N 2 3 14`). They become hidden `nc` pins parked on grid
/// points inside the body, so the symbol accounts for every pad without cluttering the outline.
pub(crate) fn ic(name: &str, category: &str, description: &str, keywords: &str, table: &str) -> Symbol {
    let mut sides = Vec::new();
    let mut unconnected: Vec<String> = Vec::new();
    for section in table.split('|') {
        match section.trim_start().strip_prefix("N ") {
            Some(list) => unconnected.extend(list.split_whitespace().map(str::to_string)),
            None => sides.push(section),
        }
    }
    ic_from_pins(name, category, description, keywords, parse_pins(&sides.join("|")), &unconnected)
}

/// The same from a list of pins; `unconnected` are the pads of the `N` section.
pub(crate) fn ic_from_pins(
    name: &str,
    category: &str,
    description: &str,
    keywords: &str,
    pins: Vec<BoxPin>,
    unconnected: &[String],
) -> Symbol {
    let mut props = BTreeMap::new();
    props.insert("value".to_string(), name.to_string());
    let mut sym = box_symbol(&BoxSpec {
        id: format!("builtin:{name}"),
        name: name.to_string(),
        prefix: "U".to_string(),
        description: description.to_string(),
        keywords: keywords.to_string(),
        category: category.to_string(),
        pins,
        props,
    });
    if !unconnected.is_empty() {
        let (hw, hh) = match sym.graphics.first() {
            Some(Graphic::Rect { w, h, .. }) => (w / 2.0, h / 2.0),
            _ => (20.0, 10.0),
        };
        let columns = (((2.0 * hw) / PITCH) as usize).saturating_sub(1).max(1);
        for (i, number) in unconnected.iter().enumerate() {
            sym.pins.push(Pin {
                number: number.to_string(),
                name: "NC".to_string(),
                x: -hw + PITCH + (i % columns) as f64 * PITCH,
                y: hh - PITCH - (i / columns) as f64 * PITCH,
                length: 0.0,
                dir: PinDir::Up,
                kind: PinType::Nc,
                unit: 0,
                hidden: true,
                inverted: false,
                clock: false,
            });
        }
    }
    sym
}

/// One row of an IC table: name, description, keywords, footprint (may be empty), pin table.
pub(crate) struct Part(pub &'static str, pub &'static str, pub &'static str, pub &'static str, pub &'static str);

/// Build every part of a table as a box symbol in `category`.
pub(crate) fn build(category: &str, parts: &[Part]) -> Vec<Symbol> {
    parts
        .iter()
        .map(|Part(name, description, keywords, footprint, table)| {
            let sym = ic(name, category, description, keywords, table);
            if footprint.is_empty() {
                sym
            } else {
                sym.with_fp(footprint)
            }
        })
        .collect()
}

/// Small conveniences for finished symbols.
pub(crate) trait SymbolExt {
    fn with_fp(self, footprint: &str) -> Self;
    fn with_value(self, value: &str) -> Self;
}

impl SymbolExt for Symbol {
    fn with_fp(mut self, footprint: &str) -> Symbol {
        self.props.insert("footprint".into(), footprint.into());
        self
    }
    fn with_value(mut self, value: &str) -> Symbol {
        self.props.insert("value".into(), value.into());
        self
    }
}

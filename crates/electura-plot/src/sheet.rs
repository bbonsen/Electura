//! One sheet as shapes, in schematic units. This follows `ui/src/render.js`, so that paper and screen
//! show the same; what is only for the screen (grid, selection, findings) is left out.

use crate::drawing::{self, Images};
use crate::font::width;
use crate::shape::{arc, circle, mapped, polyline, rect, Anchor, Base, Color, Drawing, Point, Seg};
use electura_core::bus::is_bus;
use electura_core::netlist::effective_ref;
use electura_core::{Block, Fill, Graphic, Label, LabelKind, Part, Pin, PinDir, PortDir, Project, Sheet, Side, Symbol};
use std::collections::{BTreeMap, BTreeSet};

/// The colours of the light theme (`ui/style.css`), or black.
pub struct Palette {
    wire: Color,
    bus: Color,
    outline: Color,
    pub body: Color,
    pin: Color,
    pin_text: Color,
    reference: Color,
    value: Color,
    label: Color,
    global: Color,
    port: Color,
    block: Color,
    pub note: Color,
    power: Color,
    error: Color,
    /// How much of a colour an area gets that is only tinted.
    tint: f64,
}

impl Palette {
    pub const COLOR: Palette = Palette {
        wire: Color(0x05, 0x96, 0x69),
        bus: Color(0x4f, 0x46, 0xe5),
        outline: Color(0x1f, 0x29, 0x37),
        body: Color(0xff, 0xf8, 0xe1),
        pin: Color(0x6b, 0x72, 0x80),
        pin_text: Color(0x37, 0x41, 0x51),
        reference: Color(0x11, 0x18, 0x27),
        value: Color(0x4b, 0x55, 0x63),
        label: Color(0xb4, 0x53, 0x09),
        global: Color(0xbe, 0x18, 0x5d),
        port: Color(0x03, 0x69, 0xa1),
        block: Color(0x4f, 0x46, 0xe5),
        note: Color(0x6b, 0x72, 0x80),
        power: Color(0xb9, 0x1c, 0x1c),
        error: Color(0xdc, 0x26, 0x26),
        tint: 0.1,
    };
    pub const MONO: Palette = {
        let k = Color::BLACK;
        let (wire, bus, outline, pin, pin_text, reference, value) = (k, k, k, k, k, k, k);
        let (label, global, port, block, note, power, error) = (k, k, k, k, k, k, k);
        Palette { wire, bus, outline, body: Color::WHITE, pin, pin_text, reference, value, label, global, port, block, note, power, error, tint: 0.0 }
    };

    /// Black and white.
    pub fn mono(&self) -> bool {
        self.tint == 0.0
    }
}

const PIN_NAME: f64 = 4.2;
const PIN_NUMBER: f64 = 3.2;
const REFERENCE: f64 = 4.8;
const LABEL: f64 = 4.6;
const BLOCK: f64 = 5.0;
const EPS: f64 = 0.02;

fn vector(dir: PinDir) -> Point {
    match dir {
        PinDir::Right => [1.0, 0.0],
        PinDir::Left => [-1.0, 0.0],
        PinDir::Up => [0.0, -1.0],
        PinDir::Down => [0.0, 1.0],
    }
}

/// Direction of a pin after the part's mirror and rotation.
fn turned(part: &Part, dir: PinDir) -> PinDir {
    let v = vector(dir);
    let (x, y) = part.transform(v[0], v[1]);
    match (x - part.x, y - part.y) {
        (x, _) if x > 0.5 => PinDir::Right,
        (x, _) if x < -0.5 => PinDir::Left,
        (_, y) if y < 0.0 => PinDir::Up,
        _ => PinDir::Down,
    }
}

/// Without the braces KiCad puts around an inverted name, a subscript and a superscript.
fn clean(name: &str) -> String {
    let Some(at) = ["~{", "_{", "^{"].iter().filter_map(|mark| name.find(mark)).min() else { return name.to_string() };
    match name[at + 2..].split_once('}') {
        Some((inside, after)) => format!("{}{inside}{}", &name[..at], clean(after)),
        None => name.to_string(),
    }
}

/// Pins and graphics of one unit of a symbol.
struct Unit<'a> {
    sym: &'a Symbol,
    unit: u32,
}

impl<'a> Unit<'a> {
    fn of(part: &Part, sym: &'a Symbol) -> Unit<'a> {
        Unit { sym, unit: part.unit.max(1) }
    }
    fn pins(&self) -> impl Iterator<Item = &'a Pin> + '_ {
        self.sym.pins.iter().filter(|p| p.unit == 0 || p.unit == self.unit)
    }
    fn graphics(&self) -> impl Iterator<Item = &'a Graphic> + '_ {
        self.sym.graphics.iter().filter(|g| g.unit() == 0 || g.unit() == self.unit)
    }

    /// Boxes in the symbol's own coordinates: around the body, and around body and pins.
    fn boxes(&self) -> ([f64; 4], [f64; 4]) {
        const NONE: [f64; 4] = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        let grow = |b: &mut [f64; 4], x: f64, y: f64| *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        let mut body = NONE;
        for g in self.graphics() {
            match g {
                Graphic::Line { pts, .. } => pts.iter().for_each(|p| grow(&mut body, p[0], p[1])),
                Graphic::Rect { x, y, w, h, .. } => {
                    grow(&mut body, *x, *y);
                    grow(&mut body, x + w, y + h);
                }
                Graphic::Circle { cx, cy, r, .. } | Graphic::Arc { cx, cy, r, .. } => {
                    grow(&mut body, cx - r, cy - r);
                    grow(&mut body, cx + r, cy + r);
                }
                Graphic::Text { .. } => {}
            }
        }
        let mut all = body;
        for p in self.pins() {
            let v = vector(p.dir);
            grow(&mut all, p.x, p.y);
            grow(&mut all, p.x + v[0] * p.length, p.y + v[1] * p.length);
        }
        if all[0] > all[2] {
            all = [-10.0, -10.0, 10.0, 10.0];
        }
        (if body[0] > body[2] { all } else { body }, all)
    }
}

fn placed_box(part: &Part, b: [f64; 4]) -> [f64; 4] {
    let (p, q) = (part.transform(b[0], b[1]), part.transform(b[2], b[3]));
    [p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1)]
}

struct Painter<'a> {
    d: Drawing,
    c: &'a Palette,
}

impl Painter<'_> {
    fn symbol(&mut self, part: &Part, unit: &Unit) {
        let c = self.c;
        let to = |p: Point| {
            let (x, y) = part.transform(p[0], p[1]);
            [x, y]
        };
        let filled = |fill: &Fill| match fill {
            Fill::None => None,
            Fill::Body => Some(c.body),
            Fill::Solid => Some(c.outline),
        };
        let line = Some((c.outline, 0.9));
        for g in unit.graphics() {
            let (segs, fill) = match g {
                Graphic::Line { pts, closed, fill, .. } => (polyline(pts, *closed), filled(fill)),
                Graphic::Rect { x, y, w, h, fill, .. } => (rect(*x, *y, *w, *h), filled(fill)),
                Graphic::Circle { cx, cy, r, fill, .. } => (circle(*cx, *cy, *r), filled(fill)),
                Graphic::Arc { cx, cy, r, a1, a2, .. } => (arc(*cx, *cy, *r, *a1, *a2), None),
                Graphic::Text { .. } => continue,
            };
            self.d.path(mapped(segs, to), fill, line);
        }
        for pin in unit.pins().filter(|p| !p.hidden) {
            let ([dx, dy], len) = (vector(pin.dir), pin.length);
            let end = [pin.x + dx * len, pin.y + dy * len];
            let stroke = Some((c.pin, 0.7));
            if pin.inverted && len > 4.0 {
                self.d.path(mapped(polyline(&[[pin.x, pin.y], [end[0] - dx * 4.0, end[1] - dy * 4.0]], false), to), None, stroke);
                self.d.path(mapped(circle(end[0] - dx * 2.0, end[1] - dy * 2.0, 2.0), to), None, stroke);
            } else if len > 0.0 {
                self.d.path(mapped(polyline(&[[pin.x, pin.y], end], false), to), None, stroke);
            }
            if pin.clock {
                let wedge = [[end[0] - dy * 2.5, end[1] + dx * 2.5], [end[0] + dx * 4.0, end[1] + dy * 4.0], [end[0] + dy * 2.5, end[1] - dx * 2.5]];
                self.d.path(mapped(polyline(&wedge, false), to), None, stroke);
            }
        }
        // Text is upright, however the part is turned.
        for g in unit.graphics() {
            if let Graphic::Text { x, y, text, size, anchor, .. } = g {
                let anchor = match anchor.as_str() {
                    "start" => Anchor::Start,
                    "end" => Anchor::End,
                    _ => Anchor::Middle,
                };
                self.d.text(to([*x, *y]), text, *size, anchor, Base::Middle, false, false, c.outline);
            }
        }
        for pin in unit.pins().filter(|p| !p.hidden) {
            let ([dx, dy], len) = (vector(pin.dir), pin.length);
            let dir = turned(part, pin.dir);
            let up = matches!(dir, PinDir::Up | PinDir::Down);
            let name = clean(&pin.name);
            if !unit.sym.hide_pin_names && !name.is_empty() && name != "~" {
                let off = len + 2.5 + if pin.clock { 3.0 } else { 0.0 };
                let anchor = if matches!(dir, PinDir::Right | PinDir::Up) { Anchor::Start } else { Anchor::End };
                self.d.text(to([pin.x + dx * off, pin.y + dy * off]), &name, PIN_NAME, anchor, Base::Middle, false, up, c.pin_text);
            }
            if !unit.sym.hide_pin_numbers {
                let [x, y] = to([pin.x + dx * len * 0.5, pin.y + dy * len * 0.5]);
                let at = if up { [x - 0.8, y] } else { [x, y - 0.6] };
                self.d.text(at, &pin.number, PIN_NUMBER, Anchor::Middle, Base::Bottom, false, up, c.pin);
            }
        }
    }

    /// Reference and value, on a side of the body without pins.
    fn part_texts(&mut self, part: &Part, unit: &Unit, reference: &str) {
        let c = self.c;
        let b = placed_box(part, unit.boxes().0);
        let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        let has = |dir: PinDir| unit.pins().any(|p| turned(part, p.dir) == dir);
        // A pin that runs to the right is on the left.
        let (left, right, top, bottom) = (has(PinDir::Right), has(PinDir::Left), has(PinDir::Down), has(PinDir::Up));
        let value = part.value.as_str();
        // Supply symbols and flags have no number to show, only what they stand for.
        if unit.sym.power || reference.starts_with('#') {
            let (at, anchor) = match () {
                _ if top => ([cx, b[3] + 4.0], Anchor::Middle),
                _ if bottom => ([cx, b[1] - 4.0], Anchor::Middle),
                _ if left => ([b[2] + 2.0, cy], Anchor::Start),
                _ => ([b[0] - 2.0, cy], Anchor::End),
            };
            return self.d.text(at, if value.is_empty() { &unit.sym.name } else { value }, REFERENCE, anchor, Base::Middle, false, false, c.power);
        }
        let two = !value.is_empty() && value != reference;
        let (first, second, anchor, base) = if !top && !bottom {
            ([cx, b[1] - 2.0], [cx, b[3] + 2.0], Anchor::Middle, (Base::Bottom, Base::Top))
        } else if !right || !left {
            let (x, anchor) = if right { (b[0] - 3.0, Anchor::End) } else { (b[2] + 3.0, Anchor::Start) };
            ([x, if two { cy - 3.0 } else { cy }], [x, cy + 3.0], anchor, (Base::Middle, Base::Middle))
        } else {
            // Pins all round: above the top left corner, clear of them.
            let x = b[0] - 2.0;
            ([x, b[1] - if two { 8.0 } else { 2.0 }], [x, b[1] - 2.0], Anchor::End, (Base::Bottom, Base::Bottom))
        };
        self.d.text(first, reference, REFERENCE, anchor, base.0, true, false, c.reference);
        if two {
            self.d.text(second, value, REFERENCE, anchor, base.1, false, false, c.value);
        }
    }

    fn part(&mut self, part: &Part, sym: Option<&Symbol>, reference: &str, fitted: bool) {
        let red = Some((self.c.error, 0.8));
        let Some(sym) = sym else {
            self.d.path(rect(part.x - 10.0, part.y - 10.0, 20.0, 20.0), None, red);
            return self.d.text([part.x, part.y], "?", 4.0, Anchor::Middle, Base::Middle, false, false, self.c.error);
        };
        let unit = Unit::of(part, sym);
        self.symbol(part, &unit);
        let suffix = if sym.units > 1 { char::from_u32(64 + unit.unit).map(String::from).unwrap_or_default() } else { String::new() };
        self.part_texts(part, &unit, &format!("{reference}{suffix}"));
        if !fitted {
            let b = placed_box(part, unit.boxes().1);
            self.d.path(polyline(&[[b[0], b[1]], [b[2], b[3]]], false), None, red);
            self.d.path(polyline(&[[b[2], b[1]], [b[0], b[3]]], false), None, red);
        }
    }

    fn label(&mut self, l: &Label) {
        let c = self.c;
        let r = l.rot.rem_euclid(360);
        let (color, text) = match l.kind {
            LabelKind::Local => (c.label, l.text.as_str()),
            LabelKind::Global => (c.global, l.text.as_str()),
            LabelKind::Port => (c.port, l.text.as_str()),
        };
        if l.kind == LabelKind::Local {
            let up = r == 90 || r == 270;
            let (at, anchor) = match r {
                180 => ([l.x - 1.5, l.y - 1.0], Anchor::End),
                90 => ([l.x - 1.0, l.y + 1.5], Anchor::End),
                270 => ([l.x - 1.0, l.y - 1.5], Anchor::Start),
                _ => ([l.x + 1.5, l.y - 1.0], Anchor::Start),
            };
            self.d.text(at, text, LABEL, anchor, Base::Bottom, false, up, color);
            return self.d.path(circle(l.x, l.y, 0.9), Some(color), None);
        }
        let (long, h, t) = (width(text, LABEL, false) + 9.0, 3.6, 3.2);
        let dir = if l.kind == LabelKind::Global { PortDir::Bidir } else { l.dir };
        let (near, far) = (matches!(dir, PortDir::In | PortDir::Bidir), matches!(dir, PortDir::Out | PortDir::Bidir));
        let mut pts: Vec<Point> = if near { vec![[0.0, 0.0], [t, -h]] } else { vec![[0.0, -h]] };
        pts.extend(if far { vec![[long - t, -h], [long, 0.0], [long - t, h]] } else { vec![[long, -h], [long, h]] });
        pts.push(if near { [t, h] } else { [0.0, h] });
        let turn = Part { x: l.x, y: l.y, rot: r, ..Default::default() };
        let to = |p: Point| {
            let (x, y) = turn.transform(p[0], p[1]);
            [x, y]
        };
        self.d.path(mapped(polyline(&pts, true), to), Some(color.tint(c.tint)), Some((color, 0.7)));
        self.d.text(to([long / 2.0, 0.0]), text, LABEL, Anchor::Middle, Base::Middle, false, r == 90 || r == 270, color);
    }

    fn block(&mut self, b: &Block, child: Option<&Sheet>) {
        let c = self.c;
        self.d.path(rounded(b.x, b.y, b.w, b.h, 2.5), Some(c.block.tint(c.tint * 0.6)), Some((c.block, 1.0)));
        self.d.text([b.x, b.y - 2.0], &b.name, BLOCK, Anchor::Start, Base::Bottom, true, false, c.block);
        let Some(child) = child else {
            return self.d.text([b.x + b.w / 2.0, b.y + b.h / 2.0], "missing sheet", 4.0, Anchor::Middle, Base::Middle, false, false, c.error);
        };
        if child.name != b.name {
            self.d.text([b.x, b.y + b.h + 2.0], &child.name, 3.8, Anchor::Start, Base::Top, false, false, c.block);
        }
        for pin in &b.pins {
            let (x, y) = b.pin_point(pin);
            let [ix, iy]: Point = match pin.side {
                Side::Left => [1.0, 0.0],
                Side::Right => [-1.0, 0.0],
                Side::Top => [0.0, 1.0],
                Side::Bottom => [0.0, -1.0],
            };
            // `along` the way in, `across` it.
            let at = |along: f64, across: f64| [x + ix * along - iy * across, y + iy * along + ix * across];
            let bus = is_bus(&pin.name);
            let a = if bus { 2.4 } else { 1.8 };
            let port = child.labels.iter().find(|l| l.kind == LabelKind::Port && l.text.trim() == pin.name.trim());
            let mark = match port.map_or(PortDir::Passive, |l| l.dir) {
                PortDir::In => vec![at(0.5, a), at(3.5, 0.0), at(0.5, -a)],
                PortDir::Out => vec![at(3.5, a), at(0.5, 0.0), at(3.5, -a)],
                PortDir::Bidir => vec![at(0.5, 0.0), at(2.2, a), at(3.9, 0.0), at(2.2, -a)],
                PortDir::Passive => vec![at(0.6, 1.2), at(3.0, 1.2), at(3.0, -1.2), at(0.6, -1.2)],
            };
            self.d.path(polyline(&mark, true), Some(c.block), None);
            let up = matches!(pin.side, Side::Top | Side::Bottom);
            let anchor = if matches!(pin.side, Side::Right | Side::Top) { Anchor::End } else { Anchor::Start };
            self.d.text(at(6.0, 0.0), &pin.name, PIN_NAME, anchor, Base::Middle, bus, up, c.block);
        }
    }
}

pub fn rounded(x: f64, y: f64, w: f64, h: f64, r: f64) -> Vec<Seg> {
    let mut segs: Vec<Seg> = Vec::new();
    for (cx, cy, from) in [(x + w - r, y + r, 270.0), (x + w - r, y + h - r, 0.0), (x + r, y + h - r, 90.0), (x + r, y + r, 180.0)] {
        for s in arc(cx, cy, r, from, from + 90.0) {
            segs.push(match s {
                Seg::Move(p) if !segs.is_empty() => Seg::Line(p),
                s => s,
            });
        }
    }
    segs.push(Seg::Close);
    segs
}

/// Points where three or more connections meet, and whether they are on a bus.
fn junctions(project: &Project, sheet: &Sheet) -> Vec<(Point, bool)> {
    let mut out = Vec::new();
    for bus in [false, true] {
        let wires: Vec<_> = sheet.wires.iter().filter(|w| w.bus == bus).collect();
        let mut points: BTreeMap<(i64, i64), (Point, usize)> = BTreeMap::new();
        let mut add = |x: f64, y: f64| points.entry(((x * 20.0).round() as i64, (y * 20.0).round() as i64)).or_insert(([x, y], 0)).1 += 1;
        for w in &wires {
            add(w.x1, w.y1);
            add(w.x2, w.y2);
        }
        if !bus {
            for part in &sheet.parts {
                if let Some(sym) = project.symbols.get(&part.symbol) {
                    for pin in Unit::of(part, sym).pins() {
                        let (x, y) = part.transform(pin.x, pin.y);
                        add(x, y);
                    }
                }
            }
            for b in &sheet.blocks {
                for pin in &b.pins {
                    let (x, y) = b.pin_point(pin);
                    add(x, y);
                }
            }
        }
        for ([x, y], n) in points.into_values() {
            let near = |px: f64, py: f64| (x - px).abs() < EPS && (y - py).abs() < EPS;
            let through = wires.iter().filter(|w| {
                let (dx, dy) = (w.x2 - w.x1, w.y2 - w.y1);
                let len = dx.hypot(dy);
                let t = ((x - w.x1) * dx + (y - w.y1) * dy) / len;
                !near(w.x1, w.y1) && !near(w.x2, w.y2) && len > EPS && t > 0.0 && t < len && ((x - w.x1) * dy - (y - w.y1) * dx).abs() / len < EPS
            });
            if n + 2 * through.count() >= 3 {
                out.push(([x, y], bus));
            }
        }
    }
    out
}

/// Draw the sheet as the instance `key` of it sees it: with its references, and without the parts in
/// `unfitted`, given as `(instance key, part id)`.
pub fn draw(project: &Project, sheet: &Sheet, key: &str, unfitted: &BTreeSet<(String, String)>, images: &Images, colors: &Palette) -> Drawing {
    let c = colors;
    let mut p = Painter { d: Drawing::default(), c };
    drawing::draw(&mut p.d, sheet, images, c);
    for b in &sheet.blocks {
        p.block(b, project.sheet(&b.sheet));
    }
    for w in &sheet.wires {
        let (color, width) = if w.bus { (c.bus, 2.6) } else { (c.wire, 1.0) };
        p.d.line(&[[w.x1, w.y1], [w.x2, w.y2]], color, width);
    }
    for ([x, y], bus) in junctions(project, sheet) {
        let (color, r) = if bus { (c.bus, 2.4) } else { (c.wire, 1.7) };
        p.d.path(circle(x, y, r), Some(color), None);
    }
    for part in &sheet.parts {
        let fitted = !unfitted.contains(&(key.to_string(), part.id.clone()));
        p.part(part, project.symbols.get(&part.symbol), effective_ref(project, key, part), fitted);
    }
    for l in &sheet.labels {
        p.label(l);
    }
    for f in &sheet.flags {
        for s in [1.0, -1.0] {
            p.d.line(&[[f.x - 2.5, f.y - 2.5 * s], [f.x + 2.5, f.y + 2.5 * s]], c.outline, 0.9);
        }
    }
    for t in &sheet.texts {
        drawing::note(&mut p.d, t, c);
    }
    p.d
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn markup_of_kicad_is_not_printed() {
        for (name, printed) in [("~{RESET}", "RESET"), ("V_{CC}", "VCC"), ("RD/~{WR}", "RD/WR"), ("10^{3}V_{IN}", "103VIN"), ("A_B", "A_B"), ("odd_{", "odd_{")] {
            assert_eq!(clean(name), printed);
        }
    }
}

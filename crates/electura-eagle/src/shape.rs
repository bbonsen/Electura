//! Places, angles and drawn things of an Eagle file in the axes of Electura.
//!
//! Eagle measures in millimetres with y up. A placement is `R90`, `MR180`, `SR0`: turn
//! counter-clockwise by the angle, then with `M` mirror left to right; `S` lets a text stand on its
//! head. Electura has y down, mirrors first and turns clockwise after that:
//!
//! | Eagle | Electura |
//! |---|---|
//! | `Ra` | not mirrored, turned `-a` |
//! | `MRa` | mirrored, turned `a` |

use crate::xml::Element;
use electura_core::trace::{arc_points, arc_through};
use electura_core::{Fill, Graphic, MM_PER_UNIT};

/// Width of a character of a text, in parts of its height.
const CHARACTER: f64 = 0.93;

/// Rounded to a step of `1 / per`, and never `-0`.
pub(crate) fn round(v: f64, per: f64) -> f64 {
    (v * per).round() / per + 0.0
}

/// Millimetres to a hundredth of a micrometre, as far as Eagle stores them.
pub(crate) fn r6(v: f64) -> f64 {
    round(v, 1e6)
}

/// Millimetres → schematic units. Finer than the grid, so that parts off the grid still meet.
pub(crate) fn units(mm: f64) -> f64 {
    round(mm / MM_PER_UNIT, 1e4)
}

/// Schematic units → millimetres.
pub(crate) fn mm(units: f64) -> f64 {
    round(units * MM_PER_UNIT, 1e5)
}

pub(crate) fn norm_deg(a: f64) -> f64 {
    let r = r6(a).rem_euclid(360.0);
    if r >= 360.0 {
        0.0
    } else {
        r
    }
}

/// `MR90`, `SR180`, `R12.5`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rot {
    pub mirror: bool,
    pub spin: bool,
    /// Counter-clockwise, in `[0, 360)`.
    pub angle: f64,
}

impl Rot {
    pub fn of(e: &Element) -> Rot {
        let text = e.get("rot");
        let (letters, number) = text.split_at(text.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(text.len()));
        let angle = number.parse::<f64>().ok().filter(|a| a.is_finite() && a.abs() < 1e6).unwrap_or(0.0);
        Rot { mirror: letters.contains('M'), spin: letters.contains('S'), angle: norm_deg(angle) }
    }

    pub fn text(&self) -> String {
        format!("{}{}R{}", if self.spin { "S" } else { "" }, if self.mirror { "M" } else { "" }, number(self.angle))
    }

    /// A point of the thing placed, still with y up.
    pub fn place(&self, x: f64, y: f64) -> (f64, f64) {
        let (x, y) = turn(x, y, self.angle);
        (if self.mirror { -x } else { x }, y)
    }

    /// The turn in Electura, for what is mirrored before it is turned.
    pub fn clockwise(&self) -> f64 {
        norm_deg(if self.mirror { self.angle } else { -self.angle })
    }

    /// The placement for a turn in Electura.
    pub fn from_clockwise(rot: f64, mirror: bool) -> Rot {
        Rot { mirror, spin: false, angle: norm_deg(if mirror { rot } else { -rot }) }
    }

    /// The nearest quarter turn, for schematics.
    pub fn quarter(&self) -> i32 {
        ((self.clockwise() / 90.0).round() as i32).rem_euclid(4) * 90
    }

    /// Where something that runs to the right runs to when it is placed so: a quarter turn
    /// clockwise from the right.
    pub fn direction(&self) -> i32 {
        let (x, y) = self.place(1.0, 0.0);
        ((-y).atan2(x).to_degrees() / 90.0).round().rem_euclid(4.0) as i32 * 90
    }
}

/// Turn counter-clockwise with y up; quarter turns are exact.
fn turn(x: f64, y: f64, angle: f64) -> (f64, f64) {
    match angle {
        0.0 => (x, y),
        90.0 => (-y, x),
        180.0 => (-x, -y),
        270.0 => (y, -x),
        _ => {
            let (s, c) = angle.to_radians().sin_cos();
            (x * c - y * s, x * s + y * c)
        }
    }
}

/// A number as Eagle writes it: no zeros at the end.
pub(crate) fn number(v: f64) -> String {
    let v = r6(v);
    format!("{v}")
}

/// From the axes of the file to those of the thing it goes into.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    pub schematic: bool,
    /// Added after y has been turned around.
    pub shift: [f64; 2],
}

impl Frame {
    /// A library item in a board: millimetres.
    pub const FOOTPRINT: Frame = Frame { schematic: false, shift: [0.0, 0.0] };
    /// A library item in a schematic: schematic units.
    pub const SYMBOL: Frame = Frame { schematic: true, shift: [0.0, 0.0] };

    pub fn point(&self, x: f64, y: f64) -> [f64; 2] {
        if self.schematic {
            [round(units(x) + self.shift[0], 1e4), round(units(-y) + self.shift[1], 1e4)]
        } else {
            [r6(x + self.shift[0]), r6(-y + self.shift[1])]
        }
    }

    pub fn at(&self, e: &Element, x: &str, y: &str) -> [f64; 2] {
        self.point(e.n(x), e.n(y))
    }

    pub fn length(&self, mm: f64) -> f64 {
        if self.schematic {
            units(mm)
        } else {
            r6(mm)
        }
    }
}

/// The point halfway along a line that bends by `curve` degrees, counter-clockwise with y up.
/// Here y is down.
fn halfway(a: [f64; 2], b: [f64; 2], curve: f64) -> (f64, f64) {
    let bend = (curve / 4.0).to_radians().tan() / 2.0;
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    ((a[0] + b[0]) / 2.0 - dy * bend, (a[1] + b[1]) / 2.0 + dx * bend)
}

/// The bend of a line, 0 when it is straight.
pub(crate) fn curve_of(e: &Element) -> f64 {
    e.num("curve").filter(|c| c.abs() > 1e-6 && c.abs() < 360.0).unwrap_or(0.0)
}

/// Points along a line from `a` to `b`, both included.
pub(crate) fn along(a: [f64; 2], b: [f64; 2], curve: f64) -> Vec<[f64; 2]> {
    if curve == 0.0 {
        return vec![a, b];
    }
    arc_points((a[0], a[1]), halfway(a, b, curve), (b[0], b[1])).into_iter().map(|p| [r6(p[0]), r6(p[1])]).collect()
}

/// The corners of a polygon, its bends as short lines.
pub(crate) fn corners(e: &Element, frame: &Frame) -> Vec<[f64; 2]> {
    let vertices: Vec<(&Element, [f64; 2])> = e.all("vertex").map(|v| (v, frame.at(v, "x", "y"))).collect();
    let mut out: Vec<[f64; 2]> = Vec::new();
    for (i, (v, p)) in vertices.iter().enumerate() {
        let next = vertices[(i + 1) % vertices.len()].1;
        let mut pts = along(*p, next, curve_of(v));
        pts.pop();
        out.extend(pts);
    }
    out.dedup();
    if out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}

/// The corners of a rectangle, turned about its middle.
pub(crate) fn rectangle(e: &Element, frame: &Frame) -> Vec<[f64; 2]> {
    let (x1, y1, x2, y2) = (e.n("x1"), e.n("y1"), e.n("x2"), e.n("y2"));
    let (cx, cy) = ((x1 + x2) / 2.0, (y1 + y2) / 2.0);
    let rot = Rot::of(e);
    [(x1, y1), (x2, y1), (x2, y2), (x1, y2)]
        .into_iter()
        .map(|(x, y)| {
            let (dx, dy) = rot.place(x - cx, y - cy);
            frame.point(cx + dx, cy + dy)
        })
        .collect()
}

/// A drawn thing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drawn {
    pub width: f64,
    pub shape: Graphic,
}

/// What an element becomes, and what the shapes lack of it.
#[derive(Debug, Default)]
pub(crate) struct Converted {
    pub drawn: Vec<Drawn>,
    pub simpler: Option<&'static str>,
}

/// The shapes of a drawn element; `None` when it is none that can be shown.
pub(crate) fn convert(e: &Element, frame: &Frame) -> Option<Converted> {
    let width = frame.length(e.n("width").max(0.0));
    let one = |shape: Graphic, simpler: Option<&'static str>| Some(Converted { drawn: vec![Drawn { width, shape }], simpler });
    match e.name.as_str() {
        "wire" => {
            let (a, b) = (frame.at(e, "x1", "y1"), frame.at(e, "x2", "y2"));
            let simpler = (!matches!(e.get("style"), "" | "continuous")).then_some("dashed lines");
            let curve = curve_of(e);
            let m = halfway(a, b, curve);
            match arc_through((a[0], a[1]), m, (b[0], b[1])).filter(|_| curve != 0.0) {
                Some(g) => one(Graphic::Arc { cx: r6(g.cx), cy: r6(g.cy), r: r6(g.r), a1: r6(g.a1), a2: r6(g.a2), unit: 0 }, simpler),
                None => one(Graphic::Line { pts: vec![a, b], closed: false, fill: Fill::None, unit: 0 }, simpler),
            }
        }
        "circle" => {
            let c = frame.at(e, "x", "y");
            let fill = if width > 0.0 { Fill::None } else { Fill::Solid };
            one(Graphic::Circle { cx: c[0], cy: c[1], r: frame.length(e.n("radius").abs()), fill, unit: 0 }, None)
        }
        "rectangle" => {
            let pts = rectangle(e, frame);
            Some(Converted { drawn: vec![Drawn { width: 0.0, shape: closed(pts, Fill::Solid) }], simpler: None })
        }
        "polygon" => {
            let pts = corners(e, frame);
            if pts.len() < 3 {
                return None;
            }
            let hatched = (e.get("pour") == "hatch").then_some("hatching");
            one(Graphic::Line { pts, closed: true, fill: Fill::Solid, unit: 0 }, hatched)
        }
        "frame" => {
            let (a, b) = (frame.at(e, "x1", "y1"), frame.at(e, "x2", "y2"));
            one(closed(vec![a, [b[0], a[1]], b, [a[0], b[1]]], Fill::None), Some("rows and columns of drawing frames"))
        }
        "text" => Some(text(e, frame)),
        _ => None,
    }
}

/// A closed line, as a rectangle when it is one that stands straight.
fn closed(pts: Vec<[f64; 2]>, fill: Fill) -> Graphic {
    if let [a, b, c, d] = pts[..] {
        let level = |p: [f64; 2], q: [f64; 2]| (p[1] - q[1]).abs() < 1e-6;
        let plumb = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).abs() < 1e-6;
        if (level(a, b) && plumb(b, c) && level(c, d) && plumb(d, a)) || (plumb(a, b) && level(b, c) && plumb(c, d) && level(d, a)) {
            let (x, y) = (a[0].min(c[0]), a[1].min(c[1]));
            return Graphic::Rect { x, y, w: r6((a[0] - c[0]).abs()), h: r6((a[1] - c[1]).abs()), fill, unit: 0 };
        }
    }
    Graphic::Line { pts, closed: true, fill, unit: 0 }
}

fn text(e: &Element, frame: &Frame) -> Converted {
    let mut rot = Rot::of(e);
    let size = e.num("size").unwrap_or(1.778).clamp(0.01, 1000.0);
    let align = if e.get("align").is_empty() { "bottom-left" } else { e.get("align") };
    let across = if align.contains("left") { -1.0 } else if align.contains("right") { 1.0 } else { 0.0 };
    let up = if align.contains("bottom") { -1.0 } else if align.contains("top") { 1.0 } else { 0.0 };
    // Unless it is told to, a text does not stand on its head: it is turned about its corner.
    let head = !rot.spin && rot.angle > 90.0 && rot.angle <= 270.0;
    let (across, up) = if head { (-across, -up) } else { (across, up) };
    if head {
        rot.angle = norm_deg(rot.angle - 180.0);
    }
    let lines: Vec<&str> = e.text.lines().map(str::trim_end).collect();
    let pitch = size * (1.0 + e.num("distance").unwrap_or(50.0).clamp(0.0, 500.0) / 100.0);
    let block = pitch * lines.len().saturating_sub(1) as f64;
    let first = -up * size / 2.0 + if up < 0.0 { block } else if up > 0.0 { 0.0 } else { block / 2.0 };
    let turned = rot.angle != 0.0;
    let anchor = if turned || across == 0.0 { "middle" } else if across < 0.0 { "start" } else { "end" };
    let mut drawn = Vec::new();
    for (i, line) in lines.iter().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        // A turned text stands upright, with its middle where the middle of the turned one is.
        let half = if turned { line.chars().count() as f64 * CHARACTER * size / 2.0 } else { 0.0 };
        let (dx, dy) = rot.place(-across * half, first - pitch * i as f64);
        let p = frame.point(e.n("x") + dx, e.n("y") + dy);
        let shape = Graphic::Text { x: p[0], y: p[1], text: line.to_string(), size: frame.length(size), anchor: anchor.to_string(), unit: 0 };
        drawn.push(Drawn { width: frame.length(size * e.num("ratio").unwrap_or(8.0).clamp(0.0, 31.0) / 100.0), shape });
    }
    Converted { drawn, simpler: if turned { Some("turned text") } else if lines.len() > 1 { Some("texts of several lines") } else { None } }
}

/// Lines that follow one another become one, and four of them a rectangle.
pub(crate) fn join(drawn: Vec<Drawn>) -> Vec<Drawn> {
    let mut out: Vec<Drawn> = Vec::new();
    for d in drawn {
        if let (Graphic::Line { pts, closed: false, .. }, Some(Drawn { width, shape: Graphic::Line { pts: before, closed: false, .. } })) = (&d.shape, out.last_mut()) {
            let same = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6;
            if *width == d.width && pts.len() == 2 {
                // The first two lines may meet at any of their ends.
                if before.len() == 2 && !same(before[1], pts[0]) && !same(before[1], pts[1]) && (same(before[0], pts[0]) || same(before[0], pts[1])) {
                    before.reverse();
                }
                let end = before[before.len() - 1];
                let next = if same(end, pts[0]) { Some(pts[1]) } else if same(end, pts[1]) { Some(pts[0]) } else { None };
                if let Some(next) = next {
                    if before.len() > 2 && same(next, before[0]) {
                        let width = *width;
                        let pts = match out.pop() {
                            Some(Drawn { shape: Graphic::Line { pts, .. }, .. }) => pts,
                            _ => Vec::new(),
                        };
                        out.push(Drawn { width, shape: closed(pts, Fill::None) });
                    } else {
                        before.push(next);
                    }
                    continue;
                }
            }
        }
        out.push(d);
    }
    out
}

/// The elements of a drawn thing, on Eagle's layer `layer`. The inverse of [`convert`].
pub(crate) fn elements(shape: &Graphic, width: f64, layer: u32, mirror: bool, schematic: bool) -> Vec<Element> {
    let len = |v: f64| number(if schematic { mm(v) } else { r6(v) });
    let y = |v: f64| len(-v);
    let layer = layer.to_string();
    let wire = |a: [f64; 2], b: [f64; 2], curve: f64| {
        Element::new("wire")
            .with("x1", len(a[0]))
            .with("y1", y(a[1]))
            .with("x2", len(b[0]))
            .with("y2", y(b[1]))
            .with("width", len(width))
            .with("layer", layer.as_str())
            .with_opt("curve", (curve != 0.0).then(|| number(curve)))
    };
    let filled = |f: &Fill| *f == Fill::Solid;
    let around = |pts: &[[f64; 2]]| (0..pts.len()).map(|i| wire(pts[i], pts[(i + 1) % pts.len()], 0.0)).collect::<Vec<_>>();
    match shape {
        Graphic::Line { pts, closed: true, fill, .. } if filled(fill) && pts.len() > 2 => {
            let vertices = pts.iter().map(|p| Element::new("vertex").with("x", len(p[0])).with("y", y(p[1])));
            vec![Element::new("polygon").with("width", len(width)).with("layer", layer.as_str()).inside(vertices)]
        }
        Graphic::Line { pts, closed: true, .. } if pts.len() > 2 => around(pts),
        Graphic::Line { pts, .. } => pts.windows(2).map(|w| wire(w[0], w[1], 0.0)).collect(),
        Graphic::Rect { x, y: top, w, h, fill, .. } if filled(fill) => {
            vec![Element::new("rectangle").with("x1", len(*x)).with("y1", y(top + h)).with("x2", len(x + w)).with("y2", y(*top)).with("layer", layer.as_str())]
        }
        Graphic::Rect { x, y: top, w, h, .. } => around(&[[*x, *top], [x + w, *top], [x + w, top + h], [*x, top + h]]),
        Graphic::Circle { cx, cy, r, fill, .. } => {
            let width = if filled(fill) { 0.0 } else { width };
            vec![Element::new("circle").with("x", len(*cx)).with("y", y(*cy)).with("radius", len(*r)).with("width", len(width)).with("layer", layer.as_str())]
        }
        Graphic::Arc { cx, cy, r, a1, a2, .. } => {
            let at = |a: f64| [cx + r * a.to_radians().cos(), cy + r * a.to_radians().sin()];
            // The angles grow clockwise here, bends counter-clockwise there. A whole circle is two.
            let sweep = (a2 - a1).clamp(0.0, 360.0);
            if sweep > 350.0 {
                let half = a1 + sweep / 2.0;
                return vec![wire(at(*a1), at(half), -sweep / 2.0), wire(at(half), at(*a2), -sweep / 2.0)];
            }
            vec![wire(at(*a1), at(*a2), -sweep)]
        }
        Graphic::Text { x, y: ty, text, size, anchor, .. } => {
            let align = match anchor.as_str() {
                "start" => "center-left",
                "end" => "center-right",
                _ => "center",
            };
            let ratio = if width > 0.0 && *size > 0.0 { (width / size * 100.0).round().clamp(1.0, 31.0) } else { 8.0 };
            let e = Element::new("text").with("x", len(*x)).with("y", y(*ty)).with("size", len(*size)).with("layer", layer.as_str());
            let e = e.with("ratio", number(ratio)).with_opt("rot", mirror.then_some("MR0")).with("align", align);
            vec![Element { text: text.clone(), ..e }]
        }
    }
}

/// Move everything in an element; y is up, as in the file.
pub(crate) fn moved(e: &Element, dx: f64, dy: f64) -> Element {
    let mut e = e.clone();
    for (name, value) in &mut e.attrs {
        let by = match name.as_str() {
            "x" | "x1" | "x2" | "x3" => dx,
            "y" | "y1" | "y2" | "y3" => dy,
            _ => continue,
        };
        if let Ok(v) = value.trim().parse::<f64>() {
            *value = number(v + by);
        }
    }
    e.children = e.children.iter().map(|c| moved(c, dx, dy)).collect();
    e
}

/// The outline moved outwards by `d`, inwards when it is negative: Eagle draws the edge of an area
/// with a pen, half of which is outside. Corners stay corners. An outline that would cross itself
/// is left as it is.
pub(crate) fn widened(pts: &[[f64; 2]], d: f64) -> Vec<[f64; 2]> {
    let n = pts.len();
    if !(3..=2000).contains(&n) || d.abs() < 1e-6 {
        return pts.to_vec();
    }
    let around = electura_core::geom::signed_area2(pts).signum();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (a, p, b) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let normal = |a: [f64; 2], b: [f64; 2]| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy);
            if l < 1e-9 { [0.0, 0.0] } else { [dy / l * around, -dx / l * around] }
        };
        let (m, k) = (normal(a, p), normal(p, b));
        // Both edges move by `d`; a very sharp corner is not drawn out further than five times that.
        let scale = 1.0 / (1.0 + m[0] * k[0] + m[1] * k[1]).max(0.08);
        out.push([r6(p[0] + (m[0] + k[0]) * d * scale), r6(p[1] + (m[1] + k[1]) * d * scale)]);
    }
    let turned = electura_core::geom::signed_area2(&out).signum() != around;
    if turned || electura_core::geom::self_intersects(&out) && !electura_core::geom::self_intersects(pts) {
        return pts.to_vec();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;
    use electura_core::{BoardComponent, BoardSide, Part};

    #[test]
    fn placing_in_electura_gives_the_same_points() {
        for text in ["R0", "R90", "R180", "R270", "MR0", "MR90", "MR180", "MR270", "R33.5", "MR33.5"] {
            let rot = Rot::of(&Element::new("i").with("rot", text));
            assert_eq!(rot.text(), text);
            let (x, y) = rot.place(3.0, 1.0);
            let side = if rot.mirror { BoardSide::Bottom } else { BoardSide::Top };
            let c = BoardComponent { rot: rot.clockwise(), side, ..Default::default() };
            let p = c.transform(3.0, -1.0);
            assert!((p.0 - x).abs() < 1e-6 && (p.1 + y).abs() < 1e-6, "{text} {p:?}");
            if rot.angle % 90.0 == 0.0 {
                let part = Part { rot: rot.quarter(), mirror: rot.mirror, ..Default::default() };
                assert_eq!(part.transform(3.0, -1.0), (x, -y), "{text}");
            }
            assert_eq!(Rot::from_clockwise(rot.clockwise(), rot.mirror), rot);
        }
    }

    #[test]
    fn a_text_runs_where_its_placement_says() {
        let way = |t: &str| Rot::of(&Element::new("i").with("rot", t)).direction();
        // Clockwise from the right: 270 is up.
        assert_eq!(["R0", "R90", "R180", "R270", "MR0", "MR90", "MR180", "MR270"].map(way), [0, 270, 180, 90, 180, 270, 0, 90]);
    }

    #[test]
    fn drawn_things_come_back() {
        for text in [
            r#"<wire x1="1" y1="2" x2="3" y2="5" width="0.2" layer="21"/>"#,
            r#"<wire x1="1" y1="0" x2="0" y2="1" width="0.2" layer="21" curve="90"/>"#,
            r#"<wire x1="1" y1="0" x2="0" y2="1" width="0.2" layer="21" curve="-270"/>"#,
            r#"<circle x="1" y="2" radius="3" width="0.1" layer="21"/>"#,
            r#"<circle x="1" y="2" radius="3" width="0" layer="21"/>"#,
            r#"<rectangle x1="1" y1="2" x2="3" y2="5" layer="21"/>"#,
            r#"<polygon width="0.1" layer="21"><vertex x="0" y="0"/><vertex x="2" y="0"/><vertex x="1" y="3"/></polygon>"#,
            r#"<text x="1" y="2" size="1" layer="21" ratio="10" align="center-left">A &lt; B</text>"#,
        ] {
            let e = parse(text).unwrap();
            let c = convert(&e, &Frame::FOOTPRINT).unwrap();
            let back: Vec<Drawn> = elements(&c.drawn[0].shape, c.drawn[0].width, 21, false, false).iter().flat_map(|e| convert(e, &Frame::FOOTPRINT).unwrap().drawn).collect();
            let close = |a: &Drawn, b: &Drawn| match (&a.shape, &b.shape) {
                (Graphic::Arc { cx, cy, r, a1, a2, .. }, Graphic::Arc { cx: x, cy: y, r: s, a1: b1, a2: b2, .. }) => {
                    [cx - x, cy - y, r - s, a1 - b1, a2 - b2].iter().all(|d| d.abs() < 1e-3)
                }
                (x, y) => x == y && a.width == b.width,
            };
            assert!(back.len() == 1 && close(&back[0], &c.drawn[0]), "{text}\n{:?}\n{back:?}", c.drawn);
        }
    }

    #[test]
    fn a_bend_goes_to_the_right_side() {
        // A quarter turn counter-clockwise around the origin, from the right to the top.
        let e = parse(r#"<wire x1="1" y1="0" x2="0" y2="1" width="0" layer="1" curve="90"/>"#).unwrap();
        let Graphic::Arc { cx, cy, r, a1, a2, .. } = convert(&e, &Frame::FOOTPRINT).unwrap().drawn[0].shape.clone() else { panic!() };
        assert!(cx.abs() < 1e-6 && cy.abs() < 1e-6 && (r - 1.0).abs() < 1e-6, "{cx} {cy} {r}");
        // With y down that is from the top (270) to the right (360).
        assert!((a1 - 270.0).abs() < 1e-6 && (a2 - 360.0).abs() < 1e-6, "{a1} {a2}");
    }

    #[test]
    fn four_lines_are_a_rectangle() {
        let line = |a: [f64; 2], b: [f64; 2]| Drawn { width: 0.1, shape: Graphic::Line { pts: vec![a, b], closed: false, fill: Fill::None, unit: 0 } };
        let joined = join(vec![line([0.0, 0.0], [4.0, 0.0]), line([4.0, 0.0], [4.0, 2.0]), line([0.0, 2.0], [4.0, 2.0]), line([0.0, 2.0], [0.0, 0.0]), line([9.0, 9.0], [8.0, 9.0])]);
        assert_eq!(joined.len(), 2);
        assert_eq!(joined[0].shape, Graphic::Rect { x: 0.0, y: 0.0, w: 4.0, h: 2.0, fill: Fill::None, unit: 0 });
    }

    #[test]
    fn a_text_on_its_head_is_turned_about_its_corner() {
        let e = |rot: &str| parse(&format!(r#"<text x="0" y="0" size="2" layer="21" rot="{rot}">AB</text>"#)).unwrap();
        let at = |rot: &str| match &convert(&e(rot), &Frame::FOOTPRINT).unwrap().drawn[0].shape {
            Graphic::Text { x, y, anchor, .. } => (*x, *y, anchor.clone()),
            _ => unreachable!(),
        };
        assert_eq!(at("R0"), (0.0, -1.0, "start".to_string()));
        assert_eq!(at("R180"), (0.0, 1.0, "end".to_string()));
        // Up from the corner, to the left of it.
        assert_eq!(at("R90"), (-1.0, -1.86, "middle".to_string()));
        assert_eq!(at("R270"), (1.0, 1.86, "middle".to_string()));
    }

    #[test]
    fn an_area_grows_by_its_pen_and_shrinks_again() {
        let l = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 4.0], [4.0, 4.0], [4.0, 9.0], [0.0, 9.0]];
        let big = widened(&l, 0.1);
        assert_eq!(big[0], [-0.1, -0.1]);
        assert_eq!(big[3], [4.1, 4.1]);
        assert_eq!(widened(&big, -0.1), l);
        let reversed: Vec<_> = l.iter().rev().copied().collect();
        assert_eq!(widened(&reversed, 0.1)[5], [-0.1, -0.1]);
    }
}

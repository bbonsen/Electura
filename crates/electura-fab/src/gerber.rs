//! Writes a layer as Gerber X2 (Ucamco, "The Gerber Layer Format Specification").
//!
//! Millimetres with six decimals, y up, zero at the lower left corner of the board. Pads are
//! flashes, areas are regions; a hole in an area is joined to its outline by a cut of no width,
//! so that everything is dark on clear and the order of things does not matter.

use std::collections::HashMap;
use std::fmt::Write;

use electura_core::geom::{convex_hull, signed_area2};
use electura_core::pour::Area;
use electura_core::shape::Piece;

use crate::plot::{Blob, Draw, Layer, LayerKind, Object, Side, Stamp, Use};
use crate::preset::Attributes;

/// What every file of one set has in common.
#[derive(Clone, Debug)]
pub struct Header {
    pub project: String,
    /// `2026-12-30T12:00:00+01:00`; left out when the host does not tell the time.
    pub date: Option<String>,
    pub origin: [f64; 2],
    /// Number of copper layers.
    pub layers: usize,
    pub attributes: Attributes,
}

/// Whole nanometres, y up, from the lower left corner.
type Q = [i64; 2];

pub(crate) fn nm(v: f64) -> i64 {
    (v * 1e6).round() as i64
}

impl Header {
    fn place(&self, p: [f64; 2]) -> Q {
        [nm(p[0] - self.origin[0]), nm(self.origin[1] - p[1])]
    }

    /// Position in millimetres, y up, for the other files of the set.
    pub fn at(&self, p: [f64; 2]) -> [f64; 2] {
        self.place(p).map(|v| v as f64 / 1e6)
    }

    /// The lines about the file itself, without the leading `%` or comment.
    pub fn file_attributes(&self, function: &str, polarity: Option<&str>) -> Vec<String> {
        let mut out = vec![format!("TF.GenerationSoftware,Electura,Electura,{}", env!("CARGO_PKG_VERSION"))];
        out.extend(self.date.iter().map(|d| format!("TF.CreationDate,{}", field(d))));
        out.push(format!("TF.ProjectId,{},{},1", field(&self.project), self.id()));
        out.push("TF.SameCoordinates,Original".into());
        out.push(format!("TF.FileFunction,{function}"));
        out.extend(polarity.map(|p| format!("TF.FilePolarity,{p}")));
        out
    }

    /// A stable id for the project in the form of a UUID, from its name.
    pub fn id(&self) -> String {
        let hash = |seed: u64| self.project.bytes().fold(seed, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        let (a, b) = (hash(0xcbf2_9ce4_8422_2325), hash(0x9e37_79b9_7f4a_7c15));
        format!("{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}", a >> 32, (a >> 16) & 0xffff, a & 0xfff, b >> 52, b & 0xffff_ffff_ffff)
    }
}

/// A value inside an attribute: what has a meaning in Gerber, and everything beyond ASCII, escaped.
fn field(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '%' | '*' | ',' | '\\' => write!(out, "\\u{:04X}", c as u32).unwrap(),
            ' '..='~' => out.push(c),
            c if (c as u32) < 0x20 => {}
            c if (c as u32) < 0x1_0000 => write!(out, "\\u{:04X}", c as u32).unwrap(),
            c => write!(out, "\\U{:08X}", c as u32).unwrap(),
        }
    }
    out
}

/// The function of a layer, as X2 and the job file name it, and its polarity.
pub fn function(kind: LayerKind, layers: usize) -> (String, &'static str) {
    let side = |s: Side| if s == Side::Top { "Top" } else { "Bot" };
    match kind {
        LayerKind::Copper(i) => {
            let place = if i == 0 { "Top" } else if i + 1 == layers { "Bot" } else { "Inr" };
            (format!("Copper,L{},{place}", i + 1), "Positive")
        }
        LayerKind::Mask(s) => (format!("Soldermask,{}", side(s)), "Negative"),
        LayerKind::Paste(s) => (format!("Paste,{}", side(s)), "Positive"),
        LayerKind::Silk(s) => (format!("Legend,{}", side(s)), "Positive"),
        LayerKind::Outline => ("Profile,NP".into(), "Positive"),
    }
}

fn aperture_function(used: Use) -> &'static str {
    match used {
        Use::ViaPad => "ViaPad",
        Use::ComponentPad => "ComponentPad",
        Use::SmdPad => "SMDPad,CuDef",
        Use::Conductor => "Conductor",
        Use::Material => "Material",
        Use::Profile => "Profile",
    }
}

/// A number with up to six decimals and no more than it needs.
pub(crate) fn num(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

struct Writer {
    comments: bool,
    macros: String,
    apertures: String,
    body: String,
    /// Aperture code by function and definition.
    codes: HashMap<(Use, String), usize>,
    macro_names: HashMap<String, String>,
    current: usize,
    /// The object attributes in force: component, pin, net.
    set: [Option<String>; 3],
}

impl Writer {
    fn attribute(&self, text: &str) -> String {
        if self.comments {
            format!("G04 #@! {text}*\n")
        } else {
            format!("%{text}*%\n")
        }
    }

    fn select(&mut self, used: Use, definition: String) {
        let next = 10 + self.codes.len();
        let code = match self.codes.get(&(used, definition.clone())) {
            Some(c) => *c,
            None => {
                self.apertures += &self.attribute(&format!("TA.AperFunction,{}", aperture_function(used)));
                writeln!(self.apertures, "%ADD{next}{definition}*%").unwrap();
                self.apertures += &self.attribute("TD");
                self.codes.insert((used, definition), next);
                next
            }
        };
        if self.current != code {
            writeln!(self.body, "D{code}*").unwrap();
            self.current = code;
        }
    }

    /// The name of a macro that draws these primitives.
    fn shape(&mut self, primitives: String) -> String {
        if let Some(name) = self.macro_names.get(&primitives) {
            return name.clone();
        }
        let name = format!("SHAPE{}", self.macro_names.len() + 1);
        writeln!(self.macros, "%AM{name}*\n{primitives}%").unwrap();
        self.macro_names.insert(primitives, name.clone());
        name
    }

    fn describe(&mut self, object: &Object) {
        // An empty name is a pad without a net; the standard calls it N/C.
        let net = object.net.as_ref().map(|n| if n.is_empty() { "N/C".into() } else { field(n) });
        let wanted = [
            object.pin.as_ref().map(|(r, _)| format!("TO.C,{}", field(r))),
            object.pin.as_ref().map(|(r, p)| format!("TO.P,{},{}", field(r), field(p))),
            net.map(|n| format!("TO.N,{n}")),
        ];
        for (i, wanted) in wanted.into_iter().enumerate() {
            if self.set[i] == wanted {
                continue;
            }
            let line = match &wanted {
                Some(text) => self.attribute(text),
                None => self.attribute(["TD.C", "TD.P", "TD.N"][i]),
            };
            self.body += &line;
            self.set[i] = wanted;
        }
    }

    fn go(&mut self, p: Q, code: &str) {
        writeln!(self.body, "X{}Y{}{code}*", p[0], p[1]).unwrap();
    }

    fn stamp(&mut self, used: Use, stamp: &Stamp) {
        // The rectangle and oval of Gerber stand upright; everything turned otherwise is a macro.
        let upright = |w: f64, h: f64, rot: f64| {
            let quarters = rot / 90.0;
            let whole = (quarters - quarters.round()).abs() < 1e-9;
            whole.then_some(if quarters.round() as i64 % 2 == 0 { [w, h] } else { [h, w] })
        };
        let definition = match stamp {
            Stamp::Round { d } => format!("C,{}", num(*d)),
            Stamp::Rect { w, h, rot } => match upright(*w, *h, *rot) {
                Some([w, h]) => format!("R,{}X{}", num(w), num(h)),
                None => {
                    let turn = |x: f64, y: f64| electura_core::board::rotate(x, y, *rot).into();
                    let pts: Vec<[f64; 2]> = vec![turn(-w / 2.0, -h / 2.0), turn(w / 2.0, -h / 2.0), turn(w / 2.0, h / 2.0), turn(-w / 2.0, h / 2.0)];
                    self.shape(blob(&Blob { pts, r: 0.0 }))
                }
            },
            Stamp::Oval { w, h, rot } => match upright(*w, *h, *rot) {
                Some([w, h]) => format!("O,{}X{}", num(w), num(h)),
                None => {
                    let half = (w - h).abs() / 2.0;
                    let end = if w >= h { [half, 0.0] } else { [0.0, half] };
                    let (x, y) = electura_core::board::rotate(end[0], end[1], *rot);
                    self.shape(blob(&Blob { pts: vec![[-x, -y], [x, y]], r: w.min(*h) / 2.0 }))
                }
            },
            Stamp::Free(blobs) => self.shape(blobs.iter().map(blob).collect()),
        };
        self.select(used, definition);
    }

    fn object(&mut self, header: &Header, object: &Object) {
        self.describe(object);
        match &object.draw {
            Draw::Flash { at, stamp } => {
                self.stamp(object.used, stamp);
                self.go(header.place(*at), "D03");
            }
            Draw::Line { pts, width } => {
                self.select(object.used, format!("C,{}", num(*width)));
                let pts: Vec<Q> = pts.iter().map(|p| header.place(*p)).collect();
                self.go(pts[0], "D02");
                if pts.len() == 1 {
                    self.go(pts[0], "D01");
                }
                for p in &pts[1..] {
                    self.go(*p, "D01");
                }
            }
            Draw::Path { path, width } => {
                self.select(object.used, format!("C,{}", num(*width)));
                let Some(first) = path.first() else { return };
                let mut at = header.place(first.from());
                self.go(at, "D02");
                let mut mode = "G01";
                for piece in path {
                    let to = header.place(piece.to());
                    // What is shorter than the unit of the file would become a full circle.
                    if to == at {
                        continue;
                    }
                    let (wanted, by) = match piece {
                        Piece::Line(_) => ("G01", String::new()),
                        Piece::Arc(a) => {
                            let c = header.place(a.centre);
                            (if a.angle > 0.0 { "G02" } else { "G03" }, format!("I{}J{}", c[0] - at[0], c[1] - at[1]))
                        }
                    };
                    if wanted != mode {
                        // Arcs of any angle.
                        self.body += if wanted != "G01" && mode == "G01" { "G75*\n" } else { "" };
                        writeln!(self.body, "{wanted}*").unwrap();
                        mode = wanted;
                    }
                    self.go(to, &format!("{by}D01"));
                    at = to;
                }
                if mode != "G01" {
                    self.body += "G01*\n";
                }
            }
            Draw::Area(area) => {
                let ring = one_ring(area, |p| header.place(p));
                if ring.len() < 3 {
                    return;
                }
                self.body += "G36*\n";
                self.go(ring[0], "D02");
                for p in ring[1..].iter().chain(&ring[..1]) {
                    self.go(*p, "D01");
                }
                self.body += "G37*\n";
            }
        }
    }
}

/// The primitives of a macro that draw a blob, y up: its outline grown by the radius, and a circle
/// on every corner.
fn blob(b: &Blob) -> String {
    let mut out = String::new();
    let polygon = |out: &mut String, pts: &[[f64; 2]]| {
        write!(out, "4,1,{}", pts.len()).unwrap();
        for p in pts.iter().chain(&pts[..1]) {
            write!(out, ",\n{},{}", num(p[0]), num(-p[1])).unwrap();
        }
        *out += ",0*\n";
    };
    if b.r <= 0.0 {
        if b.pts.len() >= 3 {
            polygon(&mut out, &b.pts);
        }
        return out;
    }
    if b.pts.len() >= 2 {
        // Every side moved outwards by the radius; together they are the shape without its corners.
        let ccw = b.pts.len() == 2 || signed_area2(&b.pts) >= 0.0;
        let mut moved = Vec::new();
        for (i, a) in b.pts.iter().enumerate() {
            let c = b.pts[(i + 1) % b.pts.len()];
            let length = (c[0] - a[0]).hypot(c[1] - a[1]);
            if length > 1e-9 {
                let k = if ccw { b.r / length } else { -b.r / length };
                let n = [(c[1] - a[1]) * k, (a[0] - c[0]) * k];
                moved.extend([[a[0] + n[0], a[1] + n[1]], [c[0] + n[0], c[1] + n[1]]]);
            }
        }
        if moved.len() >= 3 {
            polygon(&mut out, &convex_hull(&moved));
        }
    }
    for p in &b.pts {
        writeln!(out, "1,1,{},{},{}*", num(2.0 * b.r), num(p[0]), num(-p[1])).unwrap();
    }
    out
}

/// Outline and holes of an area as a single closed line: each hole is reached by a horizontal cut
/// from its rightmost point, there and back on the same line.
fn one_ring(area: &Area, place: impl Fn([f64; 2]) -> Q) -> Vec<Q> {
    let ints = |ring: &[[f64; 2]], positive: bool| {
        let mut out: Vec<Q> = ring.iter().map(|p| place(*p)).collect();
        out.dedup();
        while out.len() > 1 && out.first() == out.last() {
            out.pop();
        }
        // The area may be far larger than what fits a 64-bit product of nanometres.
        let twice: i128 = (0..out.len())
            .map(|i| {
                let (a, b) = (out[i], out[(i + 1) % out.len()]);
                i128::from(a[0]) * i128::from(b[1]) - i128::from(b[0]) * i128::from(a[1])
            })
            .sum();
        if (twice > 0) != positive {
            out.reverse();
        }
        out
    };
    let mut ring = ints(&area.outline, true);
    let mut holes: Vec<Vec<Q>> = area.holes.iter().map(|h| ints(h, false)).filter(|h| h.len() >= 3).collect();
    holes.sort_by_key(|h| std::cmp::Reverse(h.iter().map(|p| p[0]).max()));
    for hole in holes {
        let start = (0..hole.len()).max_by_key(|i| hole[*i][0]).unwrap_or(0);
        let m = hole[start];
        // The nearest side to the right. Holes further right are part of the ring already.
        let mut best: Option<(f64, usize)> = None;
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            if (a[1] <= m[1]) == (b[1] <= m[1]) {
                continue;
            }
            let x = a[0] as f64 + (m[1] - a[1]) as f64 / (b[1] - a[1]) as f64 * (b[0] - a[0]) as f64;
            if x >= m[0] as f64 - 1.0 && best.is_none_or(|(bx, _)| x < bx) {
                best = Some((x, i));
            }
        }
        // A hole that is not inside the outline takes nothing away.
        let Some((x, i)) = best else { continue };
        let p = [x.round() as i64, m[1]];
        let mut cut = vec![p];
        cut.extend(hole[start..].iter().chain(&hole[..=start]));
        cut.push(p);
        ring.splice(i + 1..i + 1, cut);
    }
    ring.dedup();
    ring
}

/// A layer as the text of a Gerber file.
pub fn write(layer: &Layer, header: &Header) -> String {
    let mut w = Writer {
        comments: header.attributes == Attributes::Comments,
        macros: String::new(),
        apertures: String::new(),
        body: String::new(),
        codes: HashMap::new(),
        macro_names: HashMap::new(),
        current: 0,
        set: [None, None, None],
    };
    for object in &layer.objects {
        w.object(header, object);
    }
    let (function, polarity) = function(layer.kind, header.layers);
    let mut out: String = header.file_attributes(&function, Some(polarity)).iter().map(|a| w.attribute(a)).collect();
    out += "%FSLAX46Y46*%\n%MOMM*%\n%LPD*%\nG01*\n";
    out + &w.macros + &w.apertures + &w.body + "M02*\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hole_is_joined_to_the_outline_and_takes_its_area_away() {
        let square = |a: f64, b: f64| vec![[a, a], [b, a], [b, b], [a, b]];
        let shifted = |dx: f64| square(2.0, 3.0).into_iter().map(|p| [p[0] + dx, p[1]]).collect::<Vec<_>>();
        let area = Area { outline: square(0.0, 10.0), holes: vec![shifted(0.0), shifted(4.0), square(7.0, 8.0)] };
        let ring = one_ring(&area, |p| [nm(p[0]), nm(p[1])]);
        let twice: i128 = (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()])).map(|(a, b)| i128::from(a[0]) * i128::from(b[1]) - i128::from(b[0]) * i128::from(a[1])).sum();
        assert_eq!(twice.abs(), 2 * 97 * 1_000_000_000_000);
    }

    #[test]
    fn names_are_escaped() {
        assert_eq!(field("A,B*50%"), "A\\u002CB\\u002A50\\u0025");
        assert_eq!(field("5 Ω"), "5 \\u03A9");
        assert_eq!(num(-0.0000001), "0");
        assert_eq!(num(1.25), "1.25");
    }
}

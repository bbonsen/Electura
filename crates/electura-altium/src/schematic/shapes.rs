//! Pins and lines of a symbol, as they are in a placed component and in a library.

use super::doc::kind;
use crate::notes::Count;
use crate::record::Props;
use crate::text;
use electura_core::{Fill, Graphic, Pin, PinDir, PinType};

/// Points of an ellipse or a curve that is drawn as a line.
const STEPS: usize = 24;
/// Most points of one line.
const MAX_POINTS: i64 = 100_000;

pub fn round(v: f64) -> f64 {
    let r = (v * 1e4).round() / 1e4;
    if r == 0.0 { 0.0 } else { r }
}

/// Where a component stands and how it is turned. Its shapes are written as they lie on the sheet;
/// this takes them back to how they lie in the symbol. Sheets of Altium have y up, Electura's have y down.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    /// As [`electura_core::Part::rot`].
    pub rot: i32,
    pub mirror: bool,
}

impl Frame {
    /// A place in the file to a place in the symbol.
    pub fn point(&self, x: f64, y: f64) -> [f64; 2] {
        let [x, y] = self.turn(x - self.x, self.y - y);
        [round(x), round(y)]
    }

    /// Undo the turn, then the mirror.
    fn turn(&self, x: f64, y: f64) -> [f64; 2] {
        let (x, y) = match self.rot {
            90 => (y, -x),
            180 => (-x, -y),
            270 => (-y, x),
            _ => (x, y),
        };
        [if self.mirror { -x } else { x }, y]
    }

    /// One of Altium's four directions (0 right, 1 up, 2 left, 3 down) as it is in the symbol.
    pub fn direction(&self, quarter: i64) -> PinDir {
        let (x, y) = match quarter.rem_euclid(4) {
            0 => (1.0, 0.0),
            1 => (0.0, -1.0),
            2 => (-1.0, 0.0),
            _ => (0.0, 1.0),
        };
        match self.turn(x, y) {
            [x, _] if x > 0.5 => PinDir::Right,
            [x, _] if x < -0.5 => PinDir::Left,
            [_, y] if y > 0.5 => PinDir::Down,
            _ => PinDir::Up,
        }
    }
}

fn opposite(d: PinDir) -> PinDir {
    match d {
        PinDir::Right => PinDir::Left,
        PinDir::Left => PinDir::Right,
        PinDir::Up => PinDir::Down,
        PinDir::Down => PinDir::Up,
    }
}

/// A pin, whether from the text of a sheet or from the numbers of a library.
#[derive(Clone, Debug, Default)]
pub struct RawPin {
    pub x: f64,
    pub y: f64,
    pub length: f64,
    /// Bits 0 and 1 the direction away from the body, 2 hidden, 3 name shown, 4 number shown.
    pub flags: i64,
    pub electrical: i64,
    pub inner_edge: i64,
    pub outer_edge: i64,
    pub name: String,
    pub number: String,
    /// The net a hidden pin is on.
    pub hidden_net: String,
}

impl RawPin {
    pub fn from_props(p: &Props) -> RawPin {
        RawPin {
            x: p.unit("LOCATION.X"),
            y: p.unit("LOCATION.Y"),
            length: p.unit("PINLENGTH"),
            flags: p.int("PINCONGLOMERATE"),
            electrical: p.int("ELECTRICAL"),
            inner_edge: p.int("SYMBOL_INNEREDGE"),
            outer_edge: p.int("SYMBOL_OUTEREDGE"),
            name: p.text("NAME").to_string(),
            number: p.text("DESIGNATOR").to_string(),
            hidden_net: p.text("HIDDENNETNAME").to_string(),
        }
    }

    pub fn shows_name(&self) -> bool {
        self.flags & 8 != 0
    }

    pub fn shows_number(&self) -> bool {
        self.flags & 16 != 0
    }

    pub fn is_hidden(&self) -> bool {
        self.flags & 4 != 0
    }

    pub fn pin(&self, frame: &Frame, unit: u32) -> Pin {
        let away = self.flags & 3;
        let (dx, dy) = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)][away as usize];
        let [x, y] = frame.point(self.x + dx * self.length, self.y + dy * self.length);
        let net = self.hidden_net.trim();
        let (name, kind) = match self.electrical {
            // A hidden pin joins the net it is said to be on. Electura does the same with hidden
            // supply pins, and goes by their name.
            _ if self.is_hidden() && !net.is_empty() => (net, PinType::PowerIn),
            7 if self.is_hidden() => (self.name.as_str(), PinType::Passive),
            0 => (self.name.as_str(), PinType::Input),
            1 => (self.name.as_str(), PinType::Bidirectional),
            2 => (self.name.as_str(), PinType::Output),
            3 => (self.name.as_str(), PinType::OpenCollector),
            5 => (self.name.as_str(), PinType::TriState),
            6 => (self.name.as_str(), PinType::OpenEmitter),
            7 => (self.name.as_str(), PinType::PowerIn),
            _ => (self.name.as_str(), PinType::Passive),
        };
        Pin {
            number: self.number.trim().to_string(),
            name: text::name(name),
            x,
            y,
            length: round(self.length),
            dir: opposite(frame.direction(away)),
            kind,
            unit,
            hidden: self.is_hidden(),
            inverted: self.outer_edge == 1,
            clock: self.inner_edge == 3,
        }
    }
}

/// The points of a line on a sheet, as `X1`, `Y1` and on; a long line goes on in `EX`, `EY`.
pub fn points(p: &Props) -> Vec<[f64; 2]> {
    let read = |x: &str, y: &str, n: i64| (1..=n.clamp(0, MAX_POINTS)).map(|i| [p.unit(&format!("{x}{i}")), p.unit(&format!("{y}{i}"))]).collect::<Vec<_>>();
    let mut out = read("X", "Y", p.int("LOCATIONCOUNT"));
    let more = p.int("EXTRALOCATIONCOUNT");
    if more > 0 {
        let from = out.len() as i64;
        out.extend((1..=more.min(MAX_POINTS)).map(|i| [p.unit(&format!("EX{}", from + i)), p.unit(&format!("EY{}", from + i))]));
    }
    out
}

/// The lines and texts of one record. `text` gives a text its final form, `None` when it is left out.
pub fn graphics<'a>(kind: i64, p: &'a Props, frame: &Frame, unit: u32, size: f64, text: impl Fn(&'a str) -> Option<&'a str>, simpler: &mut Count) -> Vec<Graphic> {
    let at = |[x, y]: [f64; 2]| frame.point(x, y);
    let (x, y) = (p.unit("LOCATION.X"), p.unit("LOCATION.Y"));
    let fill = match () {
        () if !p.yes("ISSOLID") => Fill::None,
        () if p.int("AREACOLOR") == p.int("COLOR") => Fill::Solid,
        () => Fill::Body,
    };
    let line = |pts: Vec<[f64; 2]>, closed: bool, fill: Fill| Graphic::Line { pts: pts.into_iter().map(at).collect(), closed, fill, unit };
    let ellipse = |rx: f64, ry: f64, from: f64, to: f64| -> Vec<[f64; 2]> {
        (0..=STEPS)
            .map(|i| {
                let (s, c) = (from + (to - from) * i as f64 / STEPS as f64).to_radians().sin_cos();
                [x + rx * c, y + ry * s]
            })
            .collect()
    };
    let r = p.unit("RADIUS");
    let r2 = if p.has("SECONDARYRADIUS") || p.has("SECONDARYRADIUS_FRAC") { p.unit("SECONDARYRADIUS") } else { r };
    let (from, mut to) = (p.number("STARTANGLE").unwrap_or(0.0).rem_euclid(360.0), p.number("ENDANGLE").unwrap_or(0.0).rem_euclid(360.0));
    if to <= from {
        to += 360.0;
    }
    match kind {
        kind::POLYLINE | kind::POLYGON => {
            let pts = points(p);
            if pts.len() < 2 {
                return Vec::new();
            }
            let closed = kind == kind::POLYGON;
            vec![line(pts, closed, if closed { fill } else { Fill::None })]
        }
        kind::LINE => vec![line(vec![[x, y], [p.unit("CORNER.X"), p.unit("CORNER.Y")]], false, Fill::None)],
        kind::RECT | kind::ROUND_RECT => {
            if kind == kind::ROUND_RECT {
                simpler.add("rounded rectangles");
            }
            let (a, b) = (at([x, y]), at([p.unit("CORNER.X"), p.unit("CORNER.Y")]));
            vec![Graphic::Rect { x: a[0].min(b[0]), y: a[1].min(b[1]), w: round((a[0] - b[0]).abs()), h: round((a[1] - b[1]).abs()), fill, unit }]
        }
        kind::ELLIPSE if (r - r2).abs() < 1e-6 => {
            let c = at([x, y]);
            vec![Graphic::Circle { cx: c[0], cy: c[1], r: round(r), fill, unit }]
        }
        kind::ELLIPSE => vec![line(ellipse(r, r2, 0.0, 360.0).split_off(1), true, fill)],
        kind::ARC | kind::ELLIPSE_ARC if (r - r2).abs() < 1e-6 => {
            let c = at([x, y]);
            if to - from >= 360.0 - 1e-6 {
                return vec![Graphic::Circle { cx: c[0], cy: c[1], r: round(r), fill: Fill::None, unit }];
            }
            // Where the two ends are in the symbol. Turning y over also turns the direction, and so
            // does a mirror.
            let angle = |a: f64| {
                let [ax, ay] = frame.point(x + 1000.0 * a.to_radians().cos(), y + 1000.0 * a.to_radians().sin());
                (ay - c[1]).atan2(ax - c[0]).to_degrees().rem_euclid(360.0)
            };
            let (a, b) = if frame.mirror { (angle(from), angle(to)) } else { (angle(to), angle(from)) };
            let a1 = (a * 100.0).round() / 100.0 % 360.0;
            let sweep = (to - from).min((b - a).rem_euclid(360.0));
            vec![Graphic::Arc { cx: c[0], cy: c[1], r: round(r), a1, a2: round(((a1 + sweep) * 100.0).round() / 100.0), unit }]
        }
        kind::ARC | kind::ELLIPSE_ARC => vec![line(ellipse(r, r2, from, to), false, Fill::None)],
        kind::PIE => {
            let mut pts = ellipse(r, r, from, to);
            pts.push([x, y]);
            vec![line(pts, true, fill)]
        }
        kind::BEZIER => {
            let p = points(p);
            let mut out = Vec::new();
            for four in p.windows(4).step_by(3).take(10_000) {
                for i in usize::from(!out.is_empty())..=STEPS / 2 {
                    let t = i as f64 / (STEPS / 2) as f64;
                    let w = [(1.0 - t).powi(3), 3.0 * t * (1.0 - t).powi(2), 3.0 * t * t * (1.0 - t), t.powi(3)];
                    out.push([0, 1].map(|k| (0..4).map(|j| w[j] * four[j][k]).sum()));
                }
            }
            if out.len() < 2 { Vec::new() } else { vec![line(out, false, Fill::None)] }
        }
        kind::LABEL | kind::HYPERLINK => {
            let Some(shown) = text(p.text("TEXT")).filter(|t| !t.trim().is_empty()) else { return Vec::new() };
            let at = at([x, y]);
            // Which way the text runs in the symbol, and which way is up for it.
            let (run, up) = (frame.direction(p.int("ORIENTATION")), frame.direction(p.int("ORIENTATION") + 1));
            if matches!(run, PinDir::Up | PinDir::Down) {
                simpler.add("upright texts in symbols");
            }
            let just = p.int("JUSTIFICATION").clamp(0, 8);
            // Texts of a symbol stand on the middle of their height.
            let lift = size / 2.0 * (1 - just / 3) as f64;
            let (dx, dy) = match up {
                PinDir::Up => (0.0, -lift),
                PinDir::Down => (0.0, lift),
                PinDir::Left => (-lift, 0.0),
                PinDir::Right => (lift, 0.0),
            };
            let anchor = match (just % 3, run) {
                (1, _) | (_, PinDir::Up | PinDir::Down) => "middle",
                (0, PinDir::Right) | (2, PinDir::Left) => "start",
                _ => "end",
            };
            vec![Graphic::Text { x: round(at[0] + dx), y: round(at[1] + dy), text: shown.to_string(), size: round(size), anchor: anchor.to_string(), unit }]
        }
        kind::IMAGE => {
            simpler.add("pictures in symbols (as their frame)");
            let (a, b) = (at([x, y]), at([p.unit("CORNER.X"), p.unit("CORNER.Y")]));
            vec![Graphic::Rect { x: a[0].min(b[0]), y: a[1].min(b[1]), w: round((a[0] - b[0]).abs()), h: round((a[1] - b[1]).abs()), fill: Fill::None, unit }]
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use electura_core::Part;

    #[test]
    fn a_frame_undoes_what_placing_a_part_does() {
        for rot in [0, 90, 180, 270] {
            for mirror in [false, true] {
                let part = Part { x: 100.0, y: -200.0, rot, mirror, ..Default::default() };
                let frame = Frame { x: 100.0, y: 200.0, rot, mirror };
                let (x, y) = part.transform(7.0, 3.0);
                assert_eq!(frame.point(x, -y), [7.0, 3.0]);
            }
        }
    }

    #[test]
    fn a_pin_connects_at_its_far_end() {
        let raw = RawPin { x: 110.0, y: 200.0, length: 20.0, flags: 0, electrical: 7, ..Default::default() };
        let pin = raw.pin(&Frame { x: 100.0, y: 200.0, rot: 0, mirror: false }, 1);
        assert_eq!((pin.x, pin.y, pin.dir, pin.kind), (30.0, 0.0, PinDir::Left, PinType::PowerIn));
        // The part turned a quarter to the left: the pin that lies to the right now points up.
        let raw = RawPin { x: 100.0, y: 210.0, length: 20.0, flags: 1, ..Default::default() };
        let pin = raw.pin(&Frame { x: 100.0, y: 200.0, rot: 270, mirror: false }, 1);
        assert_eq!((pin.x, pin.y, pin.dir), (30.0, 0.0, PinDir::Left));
    }

    #[test]
    fn arcs_keep_the_side_they_bulge_to() {
        let p = Props::parse(b"|LOCATION.X=0|LOCATION.Y=0|RADIUS=10|STARTANGLE=270|ENDANGLE=90");
        for (mirror, want) in [(false, 0.0), (true, 180.0)] {
            let f = Frame { mirror, ..Default::default() };
            let g = graphics(kind::ARC, &p, &f, 0, 5.0, Some, &mut Count::default());
            let Graphic::Arc { a1, a2, .. } = g[0] else { panic!("{g:?}") };
            assert_eq!((((a1 + a2) / 2.0).rem_euclid(360.0), a2 - a1), (want, 180.0));
        }
    }
}

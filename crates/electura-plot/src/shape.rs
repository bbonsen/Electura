//! What a page is made of: paths, lines of text and pictures.

use crate::font::width;
use electura_core::picture::Info;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);

impl Color {
    pub const BLACK: Color = Color(0, 0, 0);
    pub const WHITE: Color = Color(255, 255, 255);

    /// The colour laid over white, `part` of it.
    pub fn tint(self, part: f64) -> Color {
        let mix = |c: u8| (255.0 - (255.0 - f64::from(c)) * part).round() as u8;
        Color(mix(self.0), mix(self.1), mix(self.2))
    }
}

pub type Point = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(Point),
    Line(Point),
    /// A cubic Bezier curve: two control points and the end.
    Curve(Point, Point, Point),
    Close,
}

impl Seg {
    fn map(self, f: impl Fn(Point) -> Point) -> Seg {
        match self {
            Seg::Move(p) => Seg::Move(f(p)),
            Seg::Line(p) => Seg::Line(f(p)),
            Seg::Curve(a, b, c) => Seg::Curve(f(a), f(b), f(c)),
            Seg::Close => Seg::Close,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Path {
        segs: Vec<Seg>,
        fill: Option<Color>,
        /// Colour and width of the line, whose ends and corners are round.
        stroke: Option<(Color, f64)>,
        /// Lengths drawn and left out in turn; empty for a whole line.
        dash: Vec<f64>,
    },
    Text {
        /// On the baseline.
        at: Point,
        text: String,
        size: f64,
        anchor: Anchor,
        bold: bool,
        italic: bool,
        /// Reads upward instead of to the right.
        up: bool,
        color: Color,
    },
    Picture {
        /// Left, top, width and height.
        frame: [f64; 4],
        image: Arc<Image>,
    },
}

/// A picture that was checked, with only what makes up the picture in its file.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    /// A number, to name it by in a file.
    pub name: String,
    pub info: Info,
    pub file: Vec<u8>,
}

impl Shape {
    /// Scale, then move.
    pub fn place(&self, scale: f64, by: Point) -> Shape {
        let to = |p: Point| [p[0] * scale + by[0], p[1] * scale + by[1]];
        match self {
            Shape::Path { segs, fill, stroke, dash } => Shape::Path {
                segs: segs.iter().map(|s| s.map(to)).collect(),
                fill: *fill,
                stroke: stroke.map(|(c, w)| (c, w * scale)),
                dash: dash.iter().map(|d| d * scale).collect(),
            },
            Shape::Text { at, text, size, anchor, bold, italic, up, color } => {
                Shape::Text { at: to(*at), text: text.clone(), size: size * scale, anchor: *anchor, bold: *bold, italic: *italic, up: *up, color: *color }
            }
            Shape::Picture { frame: [x, y, w, h], image } => {
                let [x, y] = to([*x, *y]);
                Shape::Picture { frame: [x, y, w * scale, h * scale], image: image.clone() }
            }
        }
    }

    /// Box around it: left, top, right, bottom.
    pub fn bounds(&self) -> [f64; 4] {
        match self {
            Shape::Picture { frame: [x, y, w, h], .. } => [*x, *y, x + w, y + h],
            Shape::Path { segs, stroke, .. } => {
                let r = stroke.map_or(0.0, |s| s.1 / 2.0);
                let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
                let mut add = |p: Point| b = [b[0].min(p[0] - r), b[1].min(p[1] - r), b[2].max(p[0] + r), b[3].max(p[1] + r)];
                for s in segs {
                    match *s {
                        Seg::Move(p) | Seg::Line(p) => add(p),
                        // The control points are outside the curve, so the box is a little large.
                        Seg::Curve(p, q, e) => [p, q, e].into_iter().for_each(&mut add),
                        Seg::Close => {}
                    }
                }
                b
            }
            Shape::Text { at: [x, y], text, size, anchor, bold, up, .. } => {
                let w = width(text, *size, *bold);
                let from = match anchor {
                    Anchor::Start => 0.0,
                    Anchor::Middle => -w / 2.0,
                    Anchor::End => -w,
                };
                let (above, below) = (size * 0.75, size * 0.22);
                if *up {
                    [x - above, y - from - w, x + below, y - from]
                } else {
                    [x + from, y - above, x + from + w, y + below]
                }
            }
        }
    }
}

/// Where a text stands against the height it is given for.
#[derive(Clone, Copy, PartialEq)]
pub enum Base {
    Top,
    Middle,
    Bottom,
}

/// Shapes in the making.
#[derive(Default)]
pub struct Drawing(pub Vec<Shape>);

impl Drawing {
    pub fn path(&mut self, segs: Vec<Seg>, fill: Option<Color>, stroke: Option<(Color, f64)>) {
        self.0.push(Shape::Path { segs, fill, stroke, dash: Vec::new() });
    }

    pub fn line(&mut self, pts: &[Point], color: Color, width: f64) {
        self.path(polyline(pts, false), None, Some((color, width)));
    }

    /// A line of text at a height given by its middle, top or bottom, as a canvas takes it.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, at: Point, text: &str, size: f64, anchor: Anchor, base: Base, bold: bool, up: bool, color: Color) {
        if text.trim().is_empty() {
            return;
        }
        let drop = size
            * match base {
                Base::Top => 0.76,
                Base::Middle => 0.35,
                Base::Bottom => -0.21,
            };
        let at = if up { [at[0] + drop, at[1]] } else { [at[0], at[1] + drop] };
        self.0.push(Shape::Text { at, text: text.to_string(), size, anchor, bold, italic: false, up, color });
    }
}

pub fn polyline(pts: &[Point], closed: bool) -> Vec<Seg> {
    let mut segs: Vec<Seg> = pts.iter().enumerate().map(|(i, p)| if i == 0 { Seg::Move(*p) } else { Seg::Line(*p) }).collect();
    if closed {
        segs.push(Seg::Close);
    }
    segs
}

pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<Seg> {
    polyline(&[[x, y], [x + w, y], [x + w, y + h], [x, y + h]], true)
}

/// Arc from `a1` to `a2` degrees with increasing angle, clockwise where y points down.
pub fn arc(cx: f64, cy: f64, r: f64, a1: f64, a2: f64) -> Vec<Seg> {
    let (from, mut sweep) = (a1.to_radians(), (a2 - a1).to_radians());
    if sweep <= 0.0 {
        sweep += std::f64::consts::TAU;
    }
    // One curve for every quarter turn is exact to 0.03 % of the radius.
    let n = (sweep / std::f64::consts::FRAC_PI_2 - 1e-9).ceil().max(1.0);
    let step = sweep / n;
    let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
    let at = |a: f64| [cx + r * a.cos(), cy + r * a.sin()];
    let mut segs = vec![Seg::Move(at(from))];
    for i in 0..n as usize {
        let (a, b) = (from + step * i as f64, from + step * (i + 1) as f64);
        let (p, q) = (at(a), at(b));
        segs.push(Seg::Curve([p[0] - k * a.sin(), p[1] + k * a.cos()], [q[0] + k * b.sin(), q[1] - k * b.cos()], q));
    }
    segs
}

pub fn circle(cx: f64, cy: f64, r: f64) -> Vec<Seg> {
    let mut segs = arc(cx, cy, r, 0.0, 360.0);
    segs.push(Seg::Close);
    segs
}

/// Move the points of a path.
pub fn mapped(segs: Vec<Seg>, f: impl Fn(Point) -> Point) -> Vec<Seg> {
    segs.into_iter().map(|s| s.map(&f)).collect()
}

/// Box around several shapes, None when there are none.
pub fn bounds<'a>(shapes: impl IntoIterator<Item = &'a Shape>) -> Option<[f64; 4]> {
    shapes.into_iter().map(Shape::bounds).filter(|b| b[0] <= b[2]).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arc_stays_on_its_circle_and_goes_clockwise_on_screen() {
        for (a1, a2, curves) in [(0.0, 90.0, 1), (270.0, 450.0, 2), (350.0, 10.0, 1), (0.0, 360.0, 4)] {
            let segs = arc(10.0, 20.0, 5.0, a1, a2);
            assert_eq!(segs.len(), curves + 1, "{a1} to {a2}");
            let Seg::Move(mut from) = segs[0] else { panic!() };
            for s in &segs[1..] {
                let Seg::Curve(p, q, e) = *s else { panic!() };
                for t in [0.25, 0.5, 0.75, 1.0] {
                    let u: f64 = 1.0 - t;
                    let at = [0, 1].map(|i| u * u * u * from[i] + 3.0 * u * u * t * p[i] + 3.0 * u * t * t * q[i] + t * t * t * e[i]);
                    let r = (at[0] - 10.0).hypot(at[1] - 20.0);
                    assert!((r - 5.0).abs() < 0.003, "{r}");
                }
                from = e;
            }
            assert!((from[0] - (10.0 + 5.0 * a2.to_radians().cos())).abs() < 1e-9 && (from[1] - (20.0 + 5.0 * a2.to_radians().sin())).abs() < 1e-9);
        }
        // From the right over the bottom, where y is larger.
        let Seg::Curve(_, _, e) = arc(0.0, 0.0, 1.0, 0.0, 90.0)[1] else { panic!() };
        assert!((e[1] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn boxes_of_text() {
        let text = |anchor, up| Shape::Text { at: [100.0, 50.0], text: "00".into(), size: 10.0, anchor, bold: false, italic: false, up, color: Color::BLACK };
        assert_eq!(text(Anchor::Start, false).bounds(), [100.0, 42.5, 111.12, 52.2]);
        assert_eq!(text(Anchor::End, false).bounds()[2], 100.0);
        // Upward, a text that starts at a point is above it.
        let up = text(Anchor::Start, true).bounds();
        assert_eq!((up[1], up[3]), (50.0 - 11.12, 50.0));
        assert_eq!(text(Anchor::End, true).bounds()[1], 50.0);
    }
}

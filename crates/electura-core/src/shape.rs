//! The shape of the board: its outline and cut-outs with round and cut corners and curved sides.
//!
//! The model keeps what a person draws: the sharp corners as a polygon, and a [`RingShape`] that says
//! which corners are taken off and which sides are arcs. So a radius stays a radius when the board
//! changes its size. The line that follows from both is worked out here and nowhere else:
//!
//! * [`Ring::path`] gives it exactly, as lines and arcs, for files that know arcs;
//! * [`outline`] and [`cutouts`] give it as points, for everything that works with polygons. They lie
//!   on the curve, close enough together that the lines between them stray at most [`ERROR`] from it.
//!
//! A ring without round corners and arcs is its points, unchanged.
//!
//! A corner that asks for more than its sides have room for gets less ([`Ring::corners`] says how
//! much). Two corners that share a side each get what they ask for, or half of it, or what the other
//! leaves.
//!
//! Angles are degrees, clockwise on screen (y down).

use std::borrow::Cow;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::geom::{point_in_polygon, points_box, signed_area2};
use crate::model::{ArcSide, Board, Corner, CornerCut, RingShape, Track};

type P = [f64; 2];

/// How far the points of a curve may let the line stray from it, in millimetres.
pub const ERROR: f64 = 0.002;

/// Lengths below this are none.
const NONE: f64 = 1e-7;

/// The milling tool of board houses that say nothing else, in millimetres.
pub const CUTTER: f64 = 1.0;

/// What a tool may leave between two straight lines without a word about it: a curve of short lines is
/// no row of corners, and less than this varies with the edge of a board anyway.
const LEFT_IN_CORNER: f64 = 0.05;
/// The same for a radius that someone chose.
const LEFT_IN_ARC: f64 = 0.005;

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn along(p: P, d: P, t: f64) -> P {
    [p[0] + d[0] * t, p[1] + d[1] * t]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dist(a: P, b: P) -> f64 {
    crate::geom::length(a[0] - b[0], a[1] - b[1])
}

fn unit(a: P) -> P {
    let l = crate::geom::length(a[0], a[1]);
    if l > 0.0 { [a[0] / l, a[1] / l] } else { [0.0, 0.0] }
}

/// A quarter turn clockwise on screen.
fn right(d: P) -> P {
    [-d[1], d[0]]
}

// ---------------------------------------------------------------------------------------------
// Lines and arcs

/// A part of a circle from one point to another.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Arc {
    pub from: P,
    pub to: P,
    pub centre: P,
    pub radius: f64,
    /// From the first point to the last, in degrees, clockwise on screen; negative the other way.
    pub angle: f64,
}

impl Arc {
    /// The arc between two points that turns by `angle`. `None` when that is a straight line or the
    /// points are one.
    pub fn turning(from: P, to: P, angle: f64) -> Option<Arc> {
        let chord = dist(from, to);
        if chord < NONE || !angle.is_finite() || angle.abs() < 1e-6 || angle.abs() >= 360.0 - 1e-6 {
            return None;
        }
        let half = (angle / 2.0).to_radians();
        let middle = [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0];
        let centre = along(middle, right(unit(sub(to, from))), chord / 2.0 / half.tan());
        Some(Arc { from, to, centre, radius: chord / 2.0 / half.sin().abs(), angle })
    }

    /// The arc through three points. `None` when they are on a line.
    pub fn through(from: P, by: P, to: P) -> Option<Arc> {
        // Seen from a point of the arc, the ends are half the rest of the circle apart.
        let (a, b) = (sub(from, by), sub(to, by));
        let seen = cross(a, b).atan2(dot(a, b)).to_degrees();
        let angle = 2.0 * (180.0 - seen.abs()) * -seen.signum();
        // Flatter than this is a straight line drawn with three points.
        let height = dist(from, to) / 2.0 * (angle / 4.0).to_radians().tan().abs();
        Arc::turning(from, to, angle).filter(|_| height > NONE)
    }

    /// The arc around `centre` from one point to another, clockwise on screen or not.
    pub fn around(centre: P, from: P, to: P, clockwise: bool) -> Option<Arc> {
        let at = |p: P| (p[1] - centre[1]).atan2(p[0] - centre[0]).to_degrees();
        let turn = (at(to) - at(from)).rem_euclid(360.0);
        Arc::turning(from, to, if clockwise { turn } else { turn - 360.0 })
    }

    /// The point a part `t` of the way along, 0 to 1.
    pub fn point(&self, t: f64) -> P {
        let (s, c) = (self.angle * t).to_radians().sin_cos();
        let r = sub(self.from, self.centre);
        [self.centre[0] + r[0] * c - r[1] * s, self.centre[1] + r[0] * s + r[1] * c]
    }

    pub fn middle(&self) -> P {
        self.point(0.5)
    }

    pub fn length(&self) -> f64 {
        self.angle.to_radians().abs() * self.radius
    }

    /// The first point and those on the way, without the last one.
    pub fn points(&self, error: f64) -> impl Iterator<Item = P> + '_ {
        let step = 2.0 * (1.0 - (error / self.radius.max(NONE)).min(0.3)).acos();
        // An even number, so that half a circle reaches as far as it should.
        let n = 2 * (self.angle.to_radians().abs() / step / 2.0).ceil().clamp(1.0, 5000.0) as usize;
        (0..n).map(move |i| if i == 0 { self.from } else { self.point(i as f64 / n as f64) })
    }

    /// The direction of travel at a part of the way.
    fn direction(&self, t: f64) -> P {
        let r = unit(sub(self.point(t), self.centre));
        let d = right(r);
        if self.angle > 0.0 { d } else { [-d[0], -d[1]] }
    }

    fn reversed(&self) -> Arc {
        Arc { from: self.to, to: self.from, angle: -self.angle, ..*self }
    }
}

/// A piece of a closed line.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Piece {
    Line([P; 2]),
    Arc(Arc),
}

impl Piece {
    /// The side between two points that turns by `angle`.
    pub fn new(from: P, to: P, angle: f64) -> Piece {
        Arc::turning(from, to, angle).map_or(Piece::Line([from, to]), Piece::Arc)
    }

    pub fn from(&self) -> P {
        match self {
            Piece::Line(l) => l[0],
            Piece::Arc(a) => a.from,
        }
    }

    pub fn to(&self) -> P {
        match self {
            Piece::Line(l) => l[1],
            Piece::Arc(a) => a.to,
        }
    }

    pub fn length(&self) -> f64 {
        match self {
            Piece::Line(l) => dist(l[0], l[1]),
            Piece::Arc(a) => a.length(),
        }
    }

    pub fn reversed(&self) -> Piece {
        match self {
            Piece::Line([a, b]) => Piece::Line([*b, *a]),
            Piece::Arc(a) => Piece::Arc(a.reversed()),
        }
    }

    /// Lines along these points.
    pub fn lines(pts: &[P], closed: bool) -> Vec<Piece> {
        let back = if closed { pts.first() } else { None };
        pts.iter().zip(pts.iter().skip(1).chain(back)).map(|(a, b)| Piece::Line([*a, *b])).collect()
    }

    /// Moved, turned or mirrored.
    pub fn mapped(&self, to: impl Fn(P) -> P) -> Piece {
        match self {
            Piece::Line([a, b]) => Piece::Line([to(*a), to(*b)]),
            Piece::Arc(a) => {
                let (from, by, end) = (to(a.from), to(a.middle()), to(a.to));
                // The same angle, whichever way round it is now.
                let side = |p: P, q: P, r: P| cross(sub(q, p), sub(r, p));
                let same = side(a.from, a.middle(), a.to) * side(from, by, end) > 0.0;
                Piece::new(from, end, if same { a.angle } else { -a.angle })
            }
        }
    }

    /// How far a point is from it.
    fn distance(&self, p: P) -> f64 {
        match self {
            Piece::Line([a, b]) => crate::geom::point_segment_distance(p, *a, *b),
            Piece::Arc(a) => {
                let on = Arc::around(a.centre, a.from, along(a.centre, unit(sub(p, a.centre)), a.radius), a.angle > 0.0);
                if on.is_some_and(|x| x.angle.abs() <= a.angle.abs()) { (dist(p, a.centre) - a.radius).abs() } else { dist(p, a.from).min(dist(p, a.to)) }
            }
        }
    }

    /// The point this far from the start, measured along the piece.
    fn at(&self, length: f64) -> P {
        match self {
            Piece::Line(l) => along(l[0], unit(sub(l[1], l[0])), length),
            Piece::Arc(a) => a.point(length / a.length()),
        }
    }

    pub fn middle(&self) -> P {
        match self {
            Piece::Line([a, b]) => [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
            Piece::Arc(a) => a.middle(),
        }
    }

    /// The direction of travel at its start and at its end.
    fn directions(&self) -> [P; 2] {
        match self {
            Piece::Line([a, b]) => [unit(sub(*b, *a)); 2],
            Piece::Arc(a) => [a.direction(0.0), a.direction(1.0)],
        }
    }

    /// What is left when `start` and `end` of its length are taken off.
    fn trimmed(&self, start: f64, end: f64) -> Piece {
        if start <= 0.0 && end <= 0.0 {
            return *self;
        }
        let whole = self.length();
        let a = if start > 0.0 { self.at(start) } else { self.from() };
        let b = if end > 0.0 { self.at(whole - end) } else { self.to() };
        match self {
            Piece::Line(_) => Piece::Line([a, b]),
            Piece::Arc(arc) => Piece::Arc(Arc { from: a, to: b, angle: arc.angle * ((whole - start - end) / whole).max(0.0), ..*arc }),
        }
    }

    /// The same between other ends, which lie close to its own.
    fn between(&self, from: P, to: P) -> Piece {
        match self {
            Piece::Line(_) => Piece::Line([from, to]),
            Piece::Arc(a) => Piece::new(from, to, a.angle),
        }
    }
}

/// The points of a closed line; of a line with two ends all but the last.
pub fn points_of(path: &[Piece]) -> Vec<P> {
    let mut out = Vec::new();
    for piece in path {
        match piece {
            Piece::Line(l) => out.push(l[0]),
            Piece::Arc(a) => out.extend(a.points(ERROR)),
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Tracks

/// The line through these points, with the parts that are arcs.
pub fn open_path(pts: &[P], arcs: &[ArcSide]) -> Vec<Piece> {
    let mut path = Piece::lines(pts, false);
    for a in arcs {
        if let Some(piece) = path.get_mut(a.at) {
            *piece = Piece::new(piece.from(), piece.to(), a.angle);
        }
    }
    path
}

/// All points of a line with two ends, close enough together to follow its arcs.
pub fn open_points(path: &[Piece]) -> Vec<P> {
    let mut out = points_of(path);
    out.extend(path.last().map(Piece::to));
    out
}

/// What the model keeps of a line: the ends of its parts, and which of them are arcs.
pub fn kept_of(path: &[Piece]) -> (Vec<P>, Vec<ArcSide>) {
    let pts = path.iter().map(Piece::from).chain(path.last().map(Piece::to)).collect();
    let arcs = path.iter().enumerate().filter_map(|(at, p)| if let Piece::Arc(a) = p { Some(ArcSide { at, angle: a.angle }) } else { None }).collect();
    (pts, arcs)
}

impl Track {
    /// Its middle as lines and arcs, for what knows arcs.
    pub fn path(&self) -> Vec<Piece> {
        open_path(&self.pts, &self.arcs)
    }

    /// Its middle as points, for what works with straight lines. They lie on the curve, and the lines
    /// between them stray at most [`ERROR`] from it. Without arcs these are its own points.
    pub fn points(&self) -> Cow<'_, [P]> {
        if self.arcs.is_empty() { Cow::Borrowed(&self.pts) } else { Cow::Owned(open_points(&self.path())) }
    }

    pub fn length(&self) -> f64 {
        if self.arcs.is_empty() { crate::lengths::along(&self.pts) } else { self.path().iter().map(Piece::length).sum() }
    }

    pub fn set_path(&mut self, path: &[Piece]) {
        (self.pts, self.arcs) = kept_of(path);
    }
}

// ---------------------------------------------------------------------------------------------
// Corners

/// Where two sides meet, as seen from the corner.
struct Meeting {
    /// The side before, walked back from the corner, and the side after.
    sides: [Piece; 2],
    at: P,
    /// Away from the corner along both sides.
    away: [P; 2],
    /// How far the line turns here, in radians, clockwise on screen.
    turn: f64,
}

/// A round corner: how much it takes off both sides, and where it is.
struct Rounded {
    off: [f64; 2],
    centre: P,
}

impl Meeting {
    fn new(before: &Piece, after: &Piece) -> Meeting {
        let (a, b) = (before.directions()[1], after.directions()[0]);
        Meeting { sides: [before.reversed(), *after], at: after.from(), away: [[-a[0], -a[1]], b], turn: cross(a, b).atan2(dot(a, b)) }
    }

    /// Nothing to take off: the line goes straight on, or back over itself.
    fn flat(&self) -> bool {
        self.turn.abs() < 1e-6 || self.turn.abs() > std::f64::consts::PI - 1e-6
    }

    /// Both sides are straight.
    fn straight(&self) -> bool {
        self.sides.iter().all(|s| matches!(s, Piece::Line(_)))
    }

    /// The circle of this radius that touches both sides.
    fn rounded(&self, r: f64) -> Option<Rounded> {
        if self.flat() || r <= 0.0 {
            return None;
        }
        let bisector = unit([self.away[0][0] + self.away[1][0], self.away[0][1] + self.away[1][1]]);
        if self.straight() {
            let half = self.turn.abs() / 2.0;
            let off = r * half.tan();
            return Some(Rounded { off: [off; 2], centre: along(self.at, bisector, r / half.cos()) });
        }
        // The centre lies at distance r from both sides, on the inner side of the corner.
        enum Locus {
            Line(P, P),
            Circle(P, f64),
        }
        let inner = |k: usize| {
            let n = right(self.away[k]);
            if dot(n, self.away[1 - k]) > 0.0 { n } else { [-n[0], -n[1]] }
        };
        let locus = |k: usize| match &self.sides[k] {
            Piece::Line(_) => Some(Locus::Line(along(self.at, inner(k), r), self.away[k])),
            Piece::Arc(a) => {
                // Nearer to its centre when that is on the inner side too.
                let reach = if dot(inner(k), sub(a.centre, self.at)) > 0.0 { a.radius - r } else { a.radius + r };
                (reach > NONE).then_some(Locus::Circle(a.centre, reach))
            }
        };
        let (a, b) = (locus(0)?, locus(1)?);
        let centres: [Option<P>; 2] = match (&a, &b) {
            (Locus::Line(p, d), Locus::Circle(c, r)) | (Locus::Circle(c, r), Locus::Line(p, d)) => {
                let foot = along(*p, *d, dot(sub(*c, *p), *d));
                let h = r * r - dist(foot, *c).powi(2);
                if h < 0.0 { [None; 2] } else { [Some(along(foot, *d, h.sqrt())), Some(along(foot, *d, -h.sqrt()))] }
            }
            (Locus::Circle(c1, r1), Locus::Circle(c2, r2)) => {
                let d = dist(*c1, *c2);
                if d < NONE {
                    [None; 2]
                } else {
                    let t = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
                    let h = r1 * r1 - t * t;
                    let u = unit(sub(*c2, *c1));
                    let foot = along(*c1, u, t);
                    if h < 0.0 { [None; 2] } else { [Some(along(foot, right(u), h.sqrt())), Some(along(foot, right(u), -h.sqrt()))] }
                }
            }
            (Locus::Line(..), Locus::Line(..)) => [None; 2],
        };
        let offs = |c: P| -> Option<Rounded> {
            let off = |k: usize| -> Option<f64> {
                match &self.sides[k] {
                    Piece::Line(_) => Some(dot(sub(c, self.at), self.away[k])).filter(|t| *t >= 0.0),
                    Piece::Arc(a) => {
                        // Where the two circles touch lies on the line through their centres.
                        let d = sub(c, a.centre);
                        let (s, t) = (sub(self.at, a.centre), if dot(d, d) > 0.0 { d } else { return None });
                        let turn = cross(s, t).atan2(dot(s, t)) * a.angle.signum();
                        Some(turn.rem_euclid(std::f64::consts::TAU) * a.radius)
                    }
                }
            };
            Some(Rounded { off: [off(0)?, off(1)?], centre: c })
        };
        centres.into_iter().flatten().filter_map(offs).min_by(|a, b| (a.off[0] + a.off[1]).total_cmp(&(b.off[0] + b.off[1])))
    }

    /// What a cut takes off both sides; `None` when there is no such cut.
    fn off(&self, cut: CornerCut) -> Option<[f64; 2]> {
        match cut {
            CornerCut::Fillet(r) => self.rounded(r).map(|x| x.off),
            CornerCut::Chamfer(l) => (!self.flat()).then_some([l; 2]),
        }
    }

    /// The cut nearest to the one asked for that takes no more off the sides than `room`.
    fn fitted(&self, wanted: CornerCut, room: [f64; 2]) -> f64 {
        let size = size_of(wanted);
        if self.flat() || size.is_nan() || size <= 0.0 {
            return 0.0;
        }
        let fits = |v: f64| self.off(with_size(wanted, v)).is_some_and(|o| o[0] <= room[0] + NONE / 10.0 && o[1] <= room[1] + NONE / 10.0);
        if size.is_finite() && fits(size) {
            return size;
        }
        let least = room[0].min(room[1]).max(0.0);
        match wanted {
            CornerCut::Chamfer(_) => least,
            CornerCut::Fillet(_) if self.straight() => least / (self.turn.abs() / 2.0).tan(),
            CornerCut::Fillet(_) => {
                // No corner takes a circle much larger than what it is made of.
                let largest = self.sides.iter().map(|s| match s {
                    Piece::Line(_) => s.length(),
                    Piece::Arc(a) => a.length().max(a.radius),
                });
                let (mut lo, mut hi) = (0.0, size.min(1e3 * largest.fold(0.0, f64::max)));
                for _ in 0..80 {
                    let mid = (lo + hi) / 2.0;
                    if fits(mid) { lo = mid } else { hi = mid }
                }
                lo
            }
        }
    }

    /// What stands in for the corner when this much is taken off.
    fn piece(&self, cut: CornerCut) -> Option<(Piece, [f64; 2])> {
        let size = size_of(cut);
        if self.flat() || size.is_nan() || size < NONE {
            return None;
        }
        let round = match cut {
            CornerCut::Fillet(r) => Some(self.rounded(r)?),
            CornerCut::Chamfer(_) => None,
        };
        let off = round.as_ref().map_or([size; 2], |r| r.off);
        let [a, b] = [self.sides[0].at(off[0]), self.sides[1].at(off[1])];
        let piece = match round {
            Some(r) => Piece::Arc(Arc::around(r.centre, a, b, self.turn > 0.0)?),
            None => Piece::Line([a, b]),
        };
        Some((piece, off))
    }

    /// The size of the cut whose middle is nearest to a point, for dragging.
    fn towards(&self, chamfer: bool, p: P) -> f64 {
        let kind = |v: f64| if chamfer { CornerCut::Chamfer(v) } else { CornerCut::Fillet(v) };
        let bisector = unit([self.away[0][0] + self.away[1][0], self.away[0][1] + self.away[1][1]]);
        let wanted = dot(sub(p, self.at), bisector);
        if self.flat() || wanted <= 0.0 {
            return 0.0;
        }
        let depth = |v: f64| self.piece(kind(v)).map(|(piece, _)| dot(sub(piece.middle(), self.at), bisector));
        let (mut lo, mut hi) = (0.0, 1.0);
        while depth(hi).is_some_and(|d| d < wanted) && hi < 1e6 {
            (lo, hi) = (hi, hi * 2.0);
        }
        for _ in 0..60 {
            let mid = (lo + hi) / 2.0;
            if depth(mid).is_some_and(|d| d < wanted) || mid < NONE { lo = mid } else { hi = mid }
        }
        lo
    }
}

fn size_of(cut: CornerCut) -> f64 {
    match cut {
        CornerCut::Fillet(v) | CornerCut::Chamfer(v) => v,
    }
}

fn with_size(cut: CornerCut, v: f64) -> CornerCut {
    match cut {
        CornerCut::Fillet(_) => CornerCut::Fillet(v),
        CornerCut::Chamfer(_) => CornerCut::Chamfer(v),
    }
}

/// A side as it is between its two corners, before these are taken off.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Side {
    /// How far it turns; 0 for a straight one.
    pub angle: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    pub length: f64,
    pub middle: P,
    /// From corner to corner, along the curve.
    pub points: Vec<P>,
}

/// What became of a corner.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Fitted {
    /// What was asked for; `None` for a sharp corner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cut: Option<CornerCut>,
    /// The size it got.
    pub size: f64,
    /// The largest size there is room for, beside the other corners as they are. Of a sharp corner:
    /// the largest radius.
    pub most: f64,
    /// Where its middle lies.
    pub middle: P,
}

// ---------------------------------------------------------------------------------------------
// Rings

/// A closed line as the model keeps it.
#[derive(Clone, Copy, Debug)]
pub struct Ring<'a> {
    pub pts: &'a [P],
    pub shape: &'a RingShape,
}

const PLAIN: &RingShape = &RingShape { corners: Vec::new(), arcs: Vec::new() };

impl<'a> Ring<'a> {
    pub fn new(pts: &'a [P], shape: &'a RingShape) -> Ring<'a> {
        Ring { pts, shape }
    }

    /// The sides with their corners still sharp.
    fn sides(&self) -> Vec<Piece> {
        let n = self.pts.len();
        let mut angle = vec![0.0; n];
        self.shape.arcs.iter().filter(|a| a.at < n).for_each(|a| angle[a.at] = a.angle);
        (0..n).map(|i| Piece::new(self.pts[i], self.pts[(i + 1) % n], angle[i])).collect()
    }

    fn cuts(&self) -> Vec<Option<CornerCut>> {
        let n = self.pts.len();
        let mut cuts = vec![None; n];
        self.shape.corners.iter().filter(|c| c.at < n).for_each(|c| cuts[c.at] = Some(c.cut));
        cuts
    }

    /// The corners with the sizes they get.
    fn fit(&self) -> (Vec<Piece>, Vec<Meeting>, Vec<Option<CornerCut>>) {
        let sides = self.sides();
        let n = sides.len();
        let meetings: Vec<Meeting> = (0..n).map(|i| Meeting::new(&sides[(i + n - 1) % n], &sides[i])).collect();
        let wanted = self.cuts();
        let lengths: Vec<f64> = sides.iter().map(Piece::length).collect();
        // What each corner would take off the side before it and the one after it.
        let off = |i: usize, cut: Option<CornerCut>| -> [f64; 2] {
            match cut {
                Some(c) if !meetings[i].flat() && size_of(c) > 0.0 => meetings[i].off(c).unwrap_or([f64::INFINITY; 2]),
                _ => [0.0; 2],
            }
        };
        let asked: Vec<[f64; 2]> = (0..n).map(|i| off(i, wanted[i])).collect();
        let share = |side: usize, mine: f64, other: f64| {
            let l = lengths[side];
            if mine + other <= l || mine <= l / 2.0 {
                mine
            } else {
                (l - other).max(l / 2.0)
            }
        };
        let mut got: Vec<Option<CornerCut>> = (0..n)
            .map(|i| {
                let (before, prev, next) = ((i + n - 1) % n, (i + n - 1) % n, (i + 1) % n);
                let cut = wanted[i]?;
                let room = [share(before, asked[i][0], asked[prev][1]), share(i, asked[i][1], asked[next][0])];
                Some(with_size(cut, meetings[i].fitted(cut, room)))
            })
            .collect();
        // A neighbour that got less than it asked for leaves room.
        for i in 0..n {
            let Some(cut) = wanted[i] else { continue };
            if got[i].map(size_of) != Some(size_of(cut)) {
                got[i] = Some(with_size(cut, meetings[i].fitted(cut, self.room(&lengths, i, |k| off(k, got[k])))));
            }
        }
        (sides, meetings, got)
    }

    /// What the neighbours of a corner leave it of its two sides.
    fn room(&self, lengths: &[f64], i: usize, off: impl Fn(usize) -> [f64; 2]) -> [f64; 2] {
        let n = lengths.len();
        let (prev, next) = ((i + n - 1) % n, (i + 1) % n);
        [(lengths[prev] - off(prev)[1]).max(0.0), (lengths[i] - off(next)[0]).max(0.0)]
    }

    /// The closed line as it is made: lines and arcs, each from where the one before it ends.
    pub fn path(&self) -> Vec<Piece> {
        let n = self.pts.len();
        if n < 2 {
            return Vec::new();
        }
        if self.shape.is_plain() {
            return (0..n).map(|i| Piece::Line([self.pts[i], self.pts[(i + 1) % n]])).collect();
        }
        let (sides, meetings, got) = self.fit();
        let corners: Vec<Option<(Piece, [f64; 2])>> = (0..n).map(|i| got[i].and_then(|cut| meetings[i].piece(cut))).collect();
        let mut out: Vec<Piece> = Vec::with_capacity(2 * n);
        for i in 0..n {
            out.extend(corners[i].as_ref().map(|c| c.0));
            let off = |k: usize, end: usize| corners[k].as_ref().map_or(0.0, |c| c.1[end]);
            let (start, end) = (off(i, 1), off((i + 1) % n, 0));
            if sides[i].length() - start - end > NONE {
                out.push(sides[i].trimmed(start, end));
            }
        }
        // Where a side is used up, the pieces beside it meet within a rounding error: in one point.
        let m = out.len();
        for i in 0..m {
            let end = out[i].to();
            let next = out[(i + 1) % m];
            if next.from() != end {
                out[(i + 1) % m] = match next {
                    Piece::Line([_, b]) => Piece::Line([end, b]),
                    Piece::Arc(a) => Piece::Arc(Arc { from: end, ..a }),
                };
            }
        }
        out
    }

    /// Whether these points are this line with its arcs as short lines, no more than 5 µm beside it: how
    /// files with arcs came in before the model had them.
    pub fn in_short_lines(&self, points: &[P]) -> bool {
        let path = self.path();
        let arcs: f64 = self.arcs().iter().map(Arc::length).sum();
        let less = (signed_area2(&points_of(&path)).abs() - signed_area2(points).abs()).abs() / 2.0;
        points.len() >= 3 && less <= 0.006 * arcs + 1e-6 && points.iter().all(|p| path.iter().any(|piece| piece.distance(*p) < 1e-5))
    }

    /// Its arcs only.
    pub fn arcs(&self) -> Vec<Arc> {
        if self.shape.is_plain() {
            return Vec::new();
        }
        self.path().into_iter().filter_map(|p| if let Piece::Arc(a) = p { Some(a) } else { None }).collect()
    }

    /// The closed line as points.
    pub fn points(&self) -> Cow<'a, [P]> {
        if self.shape.is_plain() {
            return Cow::Borrowed(self.pts);
        }
        Cow::Owned(points_of(&self.path()))
    }

    /// What every corner asked for and got.
    pub fn corners(&self) -> Vec<Fitted> {
        if self.pts.len() < 2 {
            return Vec::new();
        }
        let (sides, meetings, got) = self.fit();
        let lengths: Vec<f64> = sides.iter().map(Piece::length).collect();
        let wanted = self.cuts();
        (0..meetings.len())
            .map(|i| {
                let room = self.room(&lengths, i, |k| got[k].filter(|c| size_of(*c) > 0.0).and_then(|c| meetings[k].off(c)).unwrap_or([0.0; 2]));
                let most = meetings[i].fitted(with_size(wanted[i].unwrap_or(CornerCut::Fillet(0.0)), f64::INFINITY), room);
                let middle = got[i].and_then(|c| meetings[i].piece(c)).map_or(self.pts[i], |(p, _)| p.middle());
                Fitted { cut: wanted[i], size: got[i].map_or(0.0, size_of), most, middle }
            })
            .collect()
    }

    /// What every side is like.
    pub fn side_list(&self) -> Vec<Side> {
        let one = |p: &Piece| {
            let (angle, radius, between) = match p {
                Piece::Line(_) => (0.0, None, Vec::new()),
                Piece::Arc(a) => (a.angle, Some(a.radius), a.points(ERROR).collect()),
            };
            let points = std::iter::once(p.from()).chain(between.into_iter().filter(|q| *q != p.from() && *q != p.to())).chain([p.to()]).collect();
            Side { angle, radius, length: p.length(), middle: p.middle(), points }
        };
        self.sides().iter().map(one).collect()
    }

    /// Centre and diameter, when the whole line is one circle.
    pub fn circle(&self) -> Option<(P, f64)> {
        let arcs: Vec<Arc> = self.path().into_iter().map(|p| if let Piece::Arc(a) = p { Some(a) } else { None }).collect::<Option<_>>()?;
        let first = arcs.first()?;
        let same = |a: &Arc| dist(a.centre, first.centre) < 1e-4 && (a.radius - first.radius).abs() < 1e-4 && a.angle.signum() == first.angle.signum();
        let clean = |v: f64| (v * 1e6).round() / 1e6;
        arcs.iter().all(same).then(|| (first.centre.map(clean), clean(2.0 * first.radius)))
    }

    /// The centres of both ends and the width, when the line is what a round tool mills along a straight
    /// line.
    pub fn slot(&self) -> Option<(P, P, f64)> {
        if self.pts.len() != 4 || !self.shape.corners.is_empty() || self.shape.arcs.len() != 2 {
            return None;
        }
        let at = self.shape.arcs.iter().map(|a| a.at).min()?;
        let half = |i: usize| self.shape.arcs.iter().any(|a| a.at == i && (a.angle.abs() - 180.0).abs() < 1e-3);
        if at > 1 || !half(at) || !half(at + 2) || self.shape.arcs[0].angle * self.shape.arcs[1].angle < 0.0 {
            return None;
        }
        let p = |k: usize| self.pts[(at + k) % 4];
        let (from, to) = (along(p(2), sub(p(3), p(2)), 0.5), along(p(0), sub(p(1), p(0)), 0.5));
        let (width, way) = (dist(p(0), p(1)), unit(sub(to, from)));
        // Both ends as wide as each other, and square to the way.
        let square = |a: P, b: P| (dist(a, b) - width).abs() < 1e-4 && dot(sub(b, a), way).abs() < 1e-4;
        let outward = dist(Piece::new(p(0), p(1), self.shape.arcs[0].angle).middle(), from) > dist(to, from);
        let clean = |v: f64| (v * 1e6).round() / 1e6;
        (outward && square(p(0), p(1)) && square(p(2), p(3)) && dist(from, to) > NONE).then(|| (from.map(clean), to.map(clean), clean(width)))
    }
}

/// The line around the board.
pub fn outline_ring(board: &Board) -> Ring<'_> {
    Ring { pts: &board.outline, shape: &board.outline_shape }
}

/// The lines around its cut-outs.
pub fn cutout_rings(board: &Board) -> impl Iterator<Item = Ring<'_>> {
    board.cutouts.iter().enumerate().map(|(i, pts)| Ring { pts, shape: board.cutout_shapes.get(i).unwrap_or(PLAIN) })
}

/// The outline of the board as points.
pub fn outline(board: &Board) -> Cow<'_, [P]> {
    outline_ring(board).points()
}

/// The cut-outs of the board as points, in their order.
pub fn cutouts(board: &Board) -> Vec<Cow<'_, [P]>> {
    cutout_rings(board).map(|r| r.points()).collect()
}

/// The box around the board, `[x1, y1, x2, y2]`; not finite without an outline.
pub fn bounds(board: &Board) -> [f64; 4] {
    points_box(&outline(board))
}

/// The board with its outline and cut-outs as plain points, for code that takes a whole board.
pub fn flattened(board: &Board) -> Cow<'_, Board> {
    if board.outline_shape.is_plain() && board.cutout_shapes.iter().all(RingShape::is_plain) {
        return Cow::Borrowed(board);
    }
    let outline = outline(board).into_owned();
    let cutouts = cutouts(board).into_iter().map(Cow::into_owned).collect();
    Cow::Owned(Board { outline, cutouts, outline_shape: RingShape::default(), cutout_shapes: Vec::new(), ..board.clone() })
}

// ---------------------------------------------------------------------------------------------
// Rings of one's own

/// A closed line that is kept: what [`Ring`] looks at.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    pub pts: Vec<P>,
    #[serde(default, skip_serializing_if = "RingShape::is_plain")]
    pub shape: RingShape,
}

/// A change to a closed line. Corners and sides are counted from 0; `corners` left out means all.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "do", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Edit {
    /// Round corners with a radius, or so that the middle of one comes nearest to a point.
    Fillet {
        #[serde(default)]
        corners: Option<Vec<usize>>,
        #[serde(default)]
        radius: Option<f64>,
        #[serde(default)]
        to: Option<P>,
        /// With `to`: a whole number of these.
        #[serde(default)]
        step: Option<f64>,
    },
    /// Cut corners off.
    Chamfer {
        #[serde(default)]
        corners: Option<Vec<usize>>,
        #[serde(default)]
        length: Option<f64>,
        #[serde(default)]
        to: Option<P>,
        #[serde(default)]
        step: Option<f64>,
    },
    /// Make corners sharp again.
    Sharp {
        #[serde(default)]
        corners: Option<Vec<usize>>,
    },
    /// Bend a side: by an angle, with a radius, or through a point.
    Arc {
        side: usize,
        #[serde(default)]
        angle: Option<f64>,
        #[serde(default)]
        radius: Option<f64>,
        #[serde(default)]
        to: Option<P>,
        /// With `to`: nearer to a straight line than this is one, and the angle is a whole number.
        #[serde(default)]
        step: Option<f64>,
    },
    Straight { side: usize },
    /// A new corner on a side. On an arc it comes on the arc and leaves its shape as it is.
    Insert { side: usize, at: P },
    Remove { corner: usize },
}

/// The largest angle of a side: an arc that is a whole circle has no two ends.
const MOST_ANGLE: f64 = 350.0;

/// A micrometre: what is entered by hand or with the pointer is kept in these.
fn tidy(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

impl Drawn {
    pub fn ring(&self) -> Ring<'_> {
        Ring { pts: &self.pts, shape: &self.shape }
    }

    /// A circle, as four quarters.
    pub fn circle(at: P, diameter: f64) -> Drawn {
        let r = diameter / 2.0;
        let pts = [[r, 0.0], [0.0, r], [-r, 0.0], [0.0, -r]].map(|d| [at[0] + d[0], at[1] + d[1]]);
        Drawn { pts: pts.into(), shape: RingShape { corners: Vec::new(), arcs: (0..4).map(|at| ArcSide { at, angle: 90.0 }).collect() } }
    }

    /// What a round tool of this diameter mills on its way from `a` to `b`.
    pub fn slot(a: P, b: P, width: f64) -> Drawn {
        if dist(a, b) < NONE {
            return Drawn::circle(a, width);
        }
        let n = right(unit(sub(b, a)));
        let n = [n[0] * width / 2.0, n[1] * width / 2.0];
        let pts = vec![sub(a, n), sub(b, n), along(b, n, 1.0), along(a, n, 1.0)];
        let pts = pts.into_iter().map(|p| p.map(|v| (v * 1e6).round() / 1e6)).collect();
        Drawn { pts, shape: RingShape { corners: Vec::new(), arcs: vec![ArcSide { at: 1, angle: 180.0 }, ArcSide { at: 3, angle: 180.0 }] } }
    }

    /// What a round tool of this diameter mills along a line or an arc. `None` where it would mill over
    /// its own way, inside a bend that is narrower than the tool.
    pub fn milled(way: &Piece, width: f64) -> Option<Drawn> {
        match way {
            Piece::Line([a, b]) => Some(Drawn::slot(*a, *b, width)),
            Piece::Arc(a) => {
                let (out, inn) = (a.radius + width / 2.0, a.radius - width / 2.0);
                let at = |p: P, r: f64| along(a.centre, unit(sub(p, a.centre)), r);
                let pts = vec![at(a.from, out), at(a.to, out), at(a.to, inn), at(a.from, inn)];
                let angles = [a.angle, 180.0 * a.angle.signum(), -a.angle, 180.0 * a.angle.signum()];
                let arcs = angles.into_iter().enumerate().map(|(at, angle)| ArcSide { at, angle }).collect();
                (inn > NONE && dist(a.from, a.to) > width).then_some(Drawn { pts, shape: RingShape { corners: Vec::new(), arcs } })
            }
        }
    }

    /// The same line, counted from another of its corners.
    pub fn counted_from(mut self, first: usize) -> Drawn {
        let n = self.pts.len();
        if n > 0 {
            self.pts.rotate_left(first % n);
            self.shape.corners.iter_mut().for_each(|c| c.at = (c.at + n - first % n) % n);
            self.shape.arcs.iter_mut().for_each(|a| a.at = (a.at + n - first % n) % n);
            self.shape.corners.sort_by_key(|c| c.at);
            self.shape.arcs.sort_by_key(|a| a.at);
        }
        self
    }

    fn cut(&mut self, at: usize, cut: Option<CornerCut>) {
        self.shape.corners.retain(|c| c.at != at);
        self.shape.corners.extend(cut.map(|cut| Corner { at, cut }));
        self.shape.corners.sort_by_key(|c| c.at);
    }

    fn bend(&mut self, at: usize, angle: f64) {
        self.shape.arcs.retain(|a| a.at != at);
        if angle.abs() > 1e-3 {
            self.shape.arcs.push(ArcSide { at, angle: angle.clamp(-MOST_ANGLE, MOST_ANGLE) });
            self.shape.arcs.sort_by_key(|a| a.at);
        }
    }

    pub fn edit(&mut self, edit: &Edit) -> Result<(), String> {
        let n = self.pts.len();
        if n < 2 {
            return Err("the shape has no sides".into());
        }
        let known = |what: &str, i: usize| if i < n { Ok(i) } else { Err(format!("there is no {what} {i}: they are numbered 0 to {}", n - 1)) };
        let positive = |what: &str, v: f64| if v.is_finite() && v > 0.0 { Ok(v) } else { Err(format!("{what} has to be larger than 0")) };
        match edit {
            Edit::Fillet { corners, to, step, .. } | Edit::Chamfer { corners, to, step, .. } => {
                let (chamfer, size) = match edit {
                    Edit::Chamfer { length, .. } => (true, *length),
                    Edit::Fillet { radius, .. } => (false, *radius),
                    _ => (false, None),
                };
                let all: Vec<usize> = corners.clone().unwrap_or_else(|| (0..n).collect());
                for &i in &all {
                    known("corner", i)?;
                }
                let size = match (size, to, &all[..]) {
                    (Some(v), None, _) => positive(if chamfer { "the length" } else { "the radius" }, v)?,
                    (None, Some(p), [i]) => {
                        let sides = self.ring().sides();
                        let v = Meeting::new(&sides[(i + n - 1) % n], &sides[*i]).towards(chamfer, *p);
                        // No larger than there is room for, so that the pointer does not run away from it.
                        self.cut(*i, Some(if chamfer { CornerCut::Chamfer(0.0) } else { CornerCut::Fillet(0.0) }));
                        let most = self.ring().corners()[*i].most;
                        let v = v.min(most);
                        match step.filter(|s| *s > 0.0) {
                            Some(s) if (v / s).round() * s > most + NONE => tidy((v / s).floor() * s),
                            Some(s) => tidy((v / s).round() * s),
                            None => tidy(v),
                        }
                    }
                    (None, Some(_), _) => return Err("'to' is for one corner at a time".into()),
                    _ => return Err(format!("give either '{}' or 'to'", if chamfer { "length" } else { "radius" })),
                };
                for i in all {
                    self.cut(i, (size > 0.0).then_some(if chamfer { CornerCut::Chamfer(size) } else { CornerCut::Fillet(size) }));
                }
            }
            Edit::Sharp { corners: None } => self.shape.corners.clear(),
            Edit::Sharp { corners: Some(list) } => {
                for &i in list {
                    known("corner", i)?;
                    self.cut(i, None);
                }
            }
            Edit::Arc { side, angle, radius, to, step } => {
                let i = known("side", *side)?;
                let (a, b) = (self.pts[i], self.pts[(i + 1) % n]);
                let was = self.shape.arcs.iter().find(|x| x.at == i).map_or(0.0, |x| x.angle);
                let angle = match (angle, radius, to) {
                    (Some(v), None, None) if v.is_finite() => *v,
                    (None, Some(r), None) => {
                        // The smallest circle through both ends is half of it.
                        let half = (dist(a, b) / 2.0 / positive("the radius", *r)?).min(1.0).asin().to_degrees();
                        let size = if was.abs() > 180.0 { 360.0 - 2.0 * half } else { 2.0 * half };
                        if was == 0.0 { self.outwards(size) } else { size * was.signum() }
                    }
                    (None, None, Some(p)) => {
                        let off = crate::geom::point_segment_distance(*p, a, b);
                        let angle = Arc::through(a, *p, b).filter(|_| off > step.unwrap_or(0.0)).map_or(0.0, |x| x.angle);
                        if step.is_some() { angle.round() } else { tidy(angle) }
                    }
                    _ => return Err("give one of 'angle', 'radius' and 'to'".into()),
                };
                self.bend(i, angle);
            }
            Edit::Straight { side } => {
                let i = known("side", *side)?;
                self.bend(i, 0.0);
            }
            Edit::Insert { side, at } => {
                let i = known("side", *side)?;
                let piece = self.ring().sides()[i];
                let p = match piece {
                    Piece::Line(_) => *at,
                    Piece::Arc(a) => along(a.centre, unit(sub(*at, a.centre)), a.radius),
                };
                self.pts.insert(i + 1, p);
                self.shape.corners.iter_mut().filter(|c| c.at > i).for_each(|c| c.at += 1);
                self.shape.arcs.iter_mut().filter(|a| a.at > i).for_each(|a| a.at += 1);
                if let Piece::Arc(a) = piece {
                    let first = Arc::around(a.centre, a.from, p, a.angle > 0.0).map_or(0.0, |x| x.angle);
                    self.bend(i, first);
                    self.bend(i + 1, a.angle - first);
                }
            }
            Edit::Remove { corner } => {
                let i = known("corner", *corner)?;
                if n <= 3 {
                    return Err("a shape needs at least three corners".into());
                }
                // The side before it and the one after it become one, which is straight.
                let before = (i + n - 1) % n;
                self.pts.remove(i);
                self.shape.corners.retain(|c| c.at != i);
                self.shape.arcs.retain(|a| a.at != i && a.at != before);
                self.shape.corners.iter_mut().filter(|c| c.at > i).for_each(|c| c.at -= 1);
                self.shape.arcs.iter_mut().filter(|a| a.at > i).for_each(|a| a.at -= 1);
            }
        }
        Ok(())
    }

    /// An angle of this size with the sign that bends a side away from the inside.
    fn outwards(&self, size: f64) -> f64 {
        if signed_area2(&self.pts) >= 0.0 { size } else { -size }
    }

    /// The outline or cut-out that a closed line of a file stands for. An arc that runs smoothly into
    /// the straight lines on both sides of it is a round corner; any other arc is a side.
    pub fn from_path(path: &[Piece]) -> Drawn {
        let path: Vec<Piece> = path.iter().filter(|p| p.length() > NONE).copied().collect();
        let n = path.len();
        /// How far the corner made from a file's rounded numbers may lie beside it.
        const CLOSE: f64 = 2e-3;
        let corner = |i: usize| -> Option<(P, f64)> {
            let (Piece::Arc(a), Piece::Line([p, _]), Piece::Line([_, q])) = (&path[i], &path[(i + n - 1) % n], &path[(i + 1) % n]) else { return None };
            if n < 4 || a.angle.abs() > 170.0 {
                return None;
            }
            // Where the two lines meet.
            let (d, e) = (unit(sub(a.from, *p)), unit(sub(*q, a.to)));
            let turn = cross(d, e).atan2(dot(d, e));
            if turn * a.angle <= 0.0 || turn.abs() > 175f64.to_radians() {
                return None;
            }
            let at = along(*p, d, cross(sub(a.to, *p), e) / cross(d, e));
            let (before, after) = (dot(sub(a.from, at), d), dot(sub(a.to, at), e));
            let (off, half) = ((after - before) / 2.0, turn.abs() / 2.0);
            let r = off / half.tan();
            // The round corner there is the arc of the file.
            let sound = before < 0.0 && after > 0.0 && (before + after).abs() < CLOSE && (r * (1.0 / half.cos() - 1.0) - dist(at, a.middle())).abs() < CLOSE && (r - a.radius).abs() * a.angle.to_radians().abs() < CLOSE;
            let clean = |v: f64| (v * 1e6).round() / 1e6;
            sound.then(|| (at.map(clean), clean(r)))
        };
        let round: Vec<Option<(P, f64)>> = (0..n).map(corner).collect();
        let mut out = Drawn::default();
        for i in 0..n {
            if round[i].is_some() {
                continue;
            }
            let at = out.pts.len();
            match round[(i + n - 1) % n] {
                Some((p, r)) => {
                    out.pts.push(p);
                    out.cut(at, Some(CornerCut::Fillet(r)));
                }
                None => out.pts.push(path[i].from()),
            }
            if let Piece::Arc(a) = &path[i] {
                out.shape.arcs.push(ArcSide { at, angle: (a.angle * 1e9).round() / 1e9 });
            }
        }
        // Everything that looks at an outline expects three corners.
        while (1..3).contains(&out.pts.len()) {
            let Some(longest) = (0..out.pts.len()).filter(|i| out.shape.arcs.iter().any(|a| a.at == *i)).max_by(|a, b| {
                let sides = out.ring().sides();
                sides[*a].length().total_cmp(&sides[*b].length())
            }) else {
                break;
            };
            let middle = out.ring().sides()[longest].middle();
            if out.edit(&Edit::Insert { side: longest, at: middle }).is_err() {
                break;
            }
        }
        out
    }
}

impl Board {
    pub fn set_outline(&mut self, ring: Drawn) {
        (self.outline, self.outline_shape) = (ring.pts, ring.shape);
    }

    pub fn add_cutout(&mut self, ring: Drawn) {
        self.cutouts.push(ring.pts);
        self.set_cutout_shape(self.cutouts.len() - 1, ring.shape);
    }

    /// Give a cut-out a shape; the list stays as short as it can be.
    pub fn set_cutout_shape(&mut self, i: usize, shape: RingShape) {
        if self.cutout_shapes.len() <= i {
            self.cutout_shapes.resize_with(i + 1, RingShape::default);
        }
        self.cutout_shapes[i] = shape;
        while self.cutout_shapes.last().is_some_and(RingShape::is_plain) {
            self.cutout_shapes.pop();
        }
    }
}

// ---------------------------------------------------------------------------------------------
// From the pieces of a file

/// Put loose pieces together end to end into closed lines. Ends meet when they are within 10 µm.
/// Returns the closed lines and the number of runs that are left over. Each item is a run of pieces that
/// belong together already.
pub fn close_loops(runs: Vec<Vec<Piece>>) -> (Vec<Vec<Piece>>, usize) {
    const GAP: f64 = 0.01;
    let backwards = |run: &mut Vec<Piece>| {
        run.reverse();
        run.iter_mut().for_each(|p| *p = p.reversed());
    };
    let whole = |r: &Vec<Piece>| r.len() > 1 && r[0].from() == r[r.len() - 1].to();
    let (mut loops, mut open): (Vec<Vec<Piece>>, Vec<Vec<Piece>>) = runs.into_iter().filter(|r| !r.is_empty()).partition(whole);
    // The free ends by place, in squares as large as the gap: an end is in the same square or the next.
    let square = |p: P| p.map(|v| (v / GAP).floor() as i64);
    let mut ends: HashMap<[i64; 2], Vec<(usize, bool)>> = HashMap::new();
    for (i, run) in open.iter().enumerate() {
        ends.entry(square(run[0].from())).or_default().push((i, false));
        ends.entry(square(run[run.len() - 1].to())).or_default().push((i, true));
    }
    let mut left_over = 0;
    for start in (0..open.len()).rev() {
        let mut chain = std::mem::take(&mut open[start]);
        if chain.is_empty() {
            continue;
        }
        let mut runs = 1;
        let mut turned = false;
        let closed = loop {
            let (first, last) = (chain[0].from(), chain[chain.len() - 1].to());
            // Two arcs enclose something, and so do a line and an arc; one piece never does.
            if chain.len() >= 2 && dist(first, last) <= GAP {
                break true;
            }
            // The nearest free end continues the chain.
            let [x, y] = square(last);
            let near = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| [x, y])).filter_map(|k| ends.get(&k)).flatten().copied();
            let away = |(i, reversed): (usize, bool)| {
                // One that is used up has no ends.
                let end = if reversed { open[i].last()?.to() } else { open[i].first()?.from() };
                Some(dist(last, end)).filter(|d| *d <= GAP)
            };
            let best = near.filter_map(|e| away(e).map(|d| (d, e))).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            match best {
                Some((_, (i, reversed))) => {
                    let mut next = std::mem::take(&mut open[i]);
                    if reversed {
                        backwards(&mut next);
                    }
                    chain.extend(next);
                    runs += 1;
                }
                // Nothing continues this end: try the other end once.
                None if !turned => {
                    turned = true;
                    backwards(&mut chain);
                }
                None => break false,
            }
        };
        if !closed {
            left_over += runs;
            continue;
        }
        // Each piece begins where the one before it ends.
        let n = chain.len();
        for i in 0..n {
            let (from, to) = (if i == 0 { chain[0].from() } else { chain[i - 1].to() }, if i + 1 == n { chain[0].from() } else { chain[i].to() });
            chain[i] = chain[i].between(from, to);
        }
        chain.retain(|p| p.length() > 1e-9);
        if points_of(&chain).len() >= 3 {
            loops.push(chain);
        } else {
            left_over += runs;
        }
    }
    (loops, left_over)
}

/// The largest of these closed lines as the outline, those inside it as cut-outs, and how many are
/// outside it. Every line is in the form [`Drawn::from_path`] gives it.
pub fn sorted(loops: Vec<Vec<Piece>>) -> (Option<Drawn>, Vec<Drawn>, usize) {
    let mut loops: Vec<(Vec<P>, Vec<Piece>)> = loops.into_iter().map(|l| (points_of(&l), l)).collect();
    loops.sort_by(|a, b| signed_area2(&b.0).abs().total_cmp(&signed_area2(&a.0).abs()));
    let mut loops = loops.into_iter();
    let Some((around, outline)) = loops.next() else { return (None, Vec::new(), 0) };
    let (inside, outside): (Vec<_>, Vec<_>) = loops.partition(|l| l.0.iter().all(|p| point_in_polygon(*p, &around)));
    (Some(Drawn::from_path(&outline)), inside.iter().map(|l| Drawn::from_path(&l.1)).collect(), outside.len())
}

/// What [`traced`] finds.
#[derive(Clone, Debug, PartialEq)]
pub enum Traced {
    Circle { centre: P, radius: f64 },
    Path(Vec<Piece>),
}

/// Lines and arcs again, from the points of a closed line that was made of these arcs and cut up since.
pub fn traced(points: &[P], arcs: &[Arc]) -> Traced {
    /// More than the whole nanometres that points are rounded to.
    const ROUNDED: f64 = 5e-6;
    let n = points.len();
    if n == 0 {
        return Traced::Path(Vec::new());
    }
    // The circle each side is a chord of, and the way round.
    let on = |i: usize| -> Option<(P, f64, bool)> {
        let (p, q) = (points[i], points[(i + 1) % n]);
        let a = arcs.iter().find(|a| {
            let chord = dist(p, q);
            let deep = a.radius - (a.radius * a.radius - chord * chord / 4.0).max(0.0).sqrt();
            (dist(p, a.centre) - a.radius).abs() < ROUNDED && (dist(q, a.centre) - a.radius).abs() < ROUNDED && (deep < 1.5 * ERROR || chord < 4.0 * ROUNDED)
        })?;
        Some((a.centre, a.radius, cross(sub(p, a.centre), sub(q, a.centre)) > 0.0))
    };
    let same = |a: &Option<(P, f64, bool)>, b: &Option<(P, f64, bool)>| match (a, b) {
        (Some(a), Some(b)) => a.2 == b.2 && dist(a.0, b.0) < ROUNDED && (a.1 - b.1).abs() < ROUNDED,
        _ => false,
    };
    let sides: Vec<_> = (0..n).map(on).collect();
    let Some(start) = (0..n).find(|&i| !same(&sides[(i + n - 1) % n], &sides[i])) else {
        let (centre, radius, _) = sides[0].expect("sides on the same circle");
        return Traced::Circle { centre, radius };
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let k = (start + i) % n;
        let mut len = 1;
        while i + len < n && same(&sides[k], &sides[(k + len) % n]) {
            len += 1;
        }
        let (from, to) = (points[k], points[(k + len) % n]);
        let arc = sides[k].filter(|_| len > 1).and_then(|(c, _, way)| Arc::around(c, from, to, way));
        match arc {
            Some(a) => out.push(Piece::Arc(a)),
            None => out.extend((0..len).map(|j| Piece::Line([points[(k + j) % n], points[(k + j + 1) % n]]))),
        }
        i += len;
    }
    Traced::Path(out)
}

// ---------------------------------------------------------------------------------------------
// Milling

/// A place in a cut-out that the milling tool does not reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unreached {
    pub at: P,
    /// The radius there is; 0 for a sharp corner.
    pub radius: f64,
    /// It turns around in the space between two sides: a larger radius does not help there, more width does.
    pub narrow: bool,
}

/// Inner corners of a cut-out that are sharper than a tool of this diameter.
pub fn unreached(ring: &Ring, cutter: f64) -> Vec<Unreached> {
    let path = ring.path();
    let tool = cutter / 2.0;
    let around = signed_area2(&points_of(&path)).signum();
    // What a larger circle leaves over in a bend of this angle and radius.
    let left = |turn: f64, r: f64| if turn >= std::f64::consts::PI - 1e-6 { f64::INFINITY } else { (tool - r) * (1.0 / (turn / 2.0).cos() - 1.0) };
    let n = path.len();
    // Arcs of one circle that follow each other are one bend.
    let goes_on = |i: usize| match (&path[i % n], &path[(i + 1) % n]) {
        (Piece::Arc(a), Piece::Arc(b)) => dist(a.centre, b.centre) < 1e-4 && (a.radius - b.radius).abs() < 1e-4 && a.angle * b.angle > 0.0,
        _ => false,
    };
    let mut out = Vec::new();
    for i in 0..n {
        let next = &path[(i + 1) % n];
        let turn = Meeting::new(&path[i], next).turn * around;
        if turn > 0.0 && left(turn, 0.0) > LEFT_IN_CORNER {
            out.push(Unreached { at: next.from(), radius: 0.0, narrow: false });
        }
        if let Piece::Arc(a) = &path[i] {
            let first = !goes_on(i + n - 1) || i == 0 && (0..n).all(goes_on);
            let bend = path.iter().cycle().skip(i).zip(0..n).take_while(|(_, k)| *k == 0 || goes_on(i + k - 1)).map(|(p, _)| if let Piece::Arc(a) = p { a.angle.abs() } else { 0.0 });
            let bend = bend.sum::<f64>().to_radians();
            if first && a.angle * around > 0.0 && a.radius < tool - 1e-4 && left(bend, a.radius) > LEFT_IN_ARC {
                out.push(Unreached { at: a.middle(), radius: a.radius, narrow: bend >= std::f64::consts::PI - 1e-6 });
            }
        }
    }
    out
}

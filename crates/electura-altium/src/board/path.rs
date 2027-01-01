//! Outlines and arcs: from corners and pieces to polygons.

use crate::record::Props;
use electura_core::shape::{self, Drawn};
use electura_core::{ArcSide, Track};
use std::collections::{HashMap, VecDeque};

pub type P = [f64; 2];

/// Round to a nanometre.
pub fn r6(v: f64) -> f64 {
    let r = (v * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}

pub fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// A corner of an outline; `arc` says that the way to the next corner is an arc.
#[derive(Clone, Copy, Debug, Default)]
pub struct Corner {
    pub arc: bool,
    pub at: P,
    pub c: P,
    pub r: f64,
    /// Counter-clockwise, y up.
    pub from: f64,
    pub to: f64,
}

/// Points of an arc from `from` to `to`, counter-clockwise with y up as Altium has it. They are
/// close enough together to stray less than 5 µm.
pub fn arc_points(c: P, r: f64, from: f64, to: f64) -> Vec<P> {
    let sweep = match (to - from).rem_euclid(360.0) {
        s if s < 1e-6 => 360.0,
        s => s,
    };
    let step = if r > 0.005 { 2.0 * (1.0 - 0.005 / r).clamp(-1.0, 1.0).acos().to_degrees() } else { 90.0 };
    let n = (sweep / step.clamp(1.0, 45.0)).ceil() as usize;
    (0..=n)
        .map(|i| {
            let (s, k) = (from + sweep * i as f64 / n as f64).to_radians().sin_cos();
            [c[0] + r * k, c[1] - r * s]
        })
        .collect()
}

/// The same arc as its ends and how far it turns, in parts that are no more than half a circle.
pub fn bends(c: P, r: f64, from: f64, to: f64) -> Vec<(P, P, f64)> {
    let sweep = match (to - from).rem_euclid(360.0) {
        s if s < 1e-6 => 360.0,
        s => s,
    };
    let at = |a: f64| [c[0] + r * a.to_radians().cos(), c[1] - r * a.to_radians().sin()];
    let n = (sweep / 180.0 - 1e-9).ceil().max(1.0);
    (0..n as usize).map(|i| (at(from + sweep * i as f64 / n), at(from + sweep * (i + 1) as f64 / n), -sweep / n)).collect()
}

/// The polygon of an outline.
pub fn outline(corners: &[Corner]) -> Vec<P> {
    let mut out: Vec<P> = Vec::new();
    for (i, k) in corners.iter().enumerate() {
        out.push(k.at);
        if k.arc && k.r > 0.0 {
            let next = corners[(i + 1) % corners.len()].at;
            let mut pts = arc_points(k.c, k.r, k.from, k.to);
            // The angles always run counter-clockwise; the outline may go the other way round.
            if dist(pts[0], k.at) + dist(pts[pts.len() - 1], next) > dist(pts[0], next) + dist(pts[pts.len() - 1], k.at) {
                pts.reverse();
            }
            pts.pop();
            out.extend(pts.into_iter().skip(1));
        }
    }
    tidy(out)
}

/// The outline with its arcs as arcs.
pub fn drawn(corners: &[Corner]) -> Drawn {
    let mut path: Vec<shape::Piece> = Vec::new();
    for (i, k) in corners.iter().enumerate() {
        let next = corners[(i + 1) % corners.len()].at;
        let sweep = (k.to - k.from).rem_euclid(360.0);
        if !k.arc || k.r <= 0.0 {
            path.push(shape::Piece::Line([k.at, next]));
        } else if dist(k.at, next) < 1e-6 {
            path.extend(Drawn::circle(k.c, 2.0 * k.r).ring().path());
        } else {
            // The angles always run counter-clockwise, y up; the outline may go the other way round.
            let end = |a: f64| [k.c[0] + k.r * a.to_radians().cos(), k.c[1] - k.r * a.to_radians().sin()];
            let (a, b) = (end(k.from), end(k.to));
            let back = dist(a, k.at) + dist(b, next) > dist(a, next) + dist(b, k.at);
            path.push(shape::Piece::new(k.at, next, if back { sweep } else { -sweep }));
        }
    }
    let mut ring = Drawn::from_path(&path);
    ring.pts.iter_mut().for_each(|p| *p = p.map(r6));
    ring
}

/// Without points that come twice in a row, and rounded.
pub fn tidy(pts: Vec<P>) -> Vec<P> {
    let mut pts: Vec<P> = pts.into_iter().map(|p| [r6(p[0]), r6(p[1])]).collect();
    pts.dedup_by(|a, b| dist(*a, *b) < 1e-6);
    while pts.len() > 1 && dist(pts[0], pts[pts.len() - 1]) < 1e-6 {
        pts.pop();
    }
    pts
}

/// The outline in the properties of a polygon.
pub fn from_props(p: &Props) -> Vec<P> {
    outline(&corners(p))
}

/// The corners in the properties of a board or a polygon: `KIND0`, `VX0`, `VY0`, `CX0` and on.
pub fn corners(p: &Props) -> Vec<Corner> {
    let mut corners = Vec::new();
    for i in 0..100_000 {
        let at = |x: &str, y: &str| Some([p.mm(&format!("{x}{i}"))?, -p.mm(&format!("{y}{i}"))?]);
        let Some(v) = at("VX", "VY") else { break };
        let angle = |k: &str| p.number(&format!("{k}{i}")).unwrap_or(0.0);
        corners.push(Corner {
            arc: p.int(&format!("KIND{i}")) == 1,
            at: v,
            c: at("CX", "CY").unwrap_or(v),
            r: p.mm(&format!("R{i}")).unwrap_or(0.0),
            from: angle("SA"),
            to: angle("EA"),
        });
    }
    // The first one comes again at the end.
    if corners.len() > 2 && dist(corners[0].at, corners[corners.len() - 1].at) < 1e-6 {
        corners.pop();
    }
    corners
}

/// A rectangle turned about its middle, counter-clockwise with y up.
pub fn turned_box(a: P, b: P, rot: f64) -> Vec<P> {
    let c = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let (w, h) = ((a[0] - b[0]).abs() / 2.0, (a[1] - b[1]).abs() / 2.0);
    let (s, k) = (-rot).to_radians().sin_cos();
    tidy([[-w, -h], [w, -h], [w, h], [-w, h]].iter().map(|p| [c[0] + p[0] * k - p[1] * s, c[1] + p[0] * s + p[1] * k]).collect())
}

/// The outline of a line of some width, with straight ends that reach half the width further.
pub fn thick(a: P, b: P, width: f64) -> Vec<P> {
    let len = dist(a, b);
    let (dx, dy) = if len > 1e-9 { ((b[0] - a[0]) / len, (b[1] - a[1]) / len) } else { (1.0, 0.0) };
    let w = (width / 2.0).max(0.005);
    let at = |p: P, along: f64, side: f64| [p[0] + (dx * along - dy * side) * w, p[1] + (dy * along + dx * side) * w];
    tidy(vec![at(a, -1.0, -1.0), at(b, 1.0, -1.0), at(b, 1.0, 1.0), at(a, -1.0, 1.0)])
}

/// A straight or round piece of a track.
pub struct Piece {
    pub a: P,
    pub b: P,
    /// As [`ArcSide::angle`]; 0 is straight.
    pub angle: f64,
    pub width: f64,
    pub layer: usize,
    pub net: String,
    pub locked: bool,
}

type Kind<'a> = (&'a str, usize, i64, bool);

fn key(p: P) -> (i64, i64) {
    ((p[0] * 1e5).round() as i64, (p[1] * 1e5).round() as i64)
}

/// Join pieces that continue each other into tracks: where just two pieces of the same kind meet.
pub fn tracks(pieces: &[Piece]) -> Vec<Track> {
    fn kind(p: &Piece) -> Kind<'_> {
        (&p.net, p.layer, (p.width * 1e6).round() as i64, p.locked)
    }
    let mut ends: HashMap<(Kind, (i64, i64)), Vec<usize>> = HashMap::new();
    for (i, p) in pieces.iter().enumerate().filter(|(_, p)| key(p.a) != key(p.b)) {
        ends.entry((kind(p), key(p.a))).or_default().push(i);
        ends.entry((kind(p), key(p.b))).or_default().push(i);
    }
    let mut used = vec![false; pieces.len()];
    let mut out = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut pts = VecDeque::from([p.a, p.b]);
        let mut angles = VecDeque::from([p.angle]);
        if key(p.a) != key(p.b) {
            for forward in [true, false] {
                let mut last = i;
                loop {
                    let tip = if forward { pts[pts.len() - 1] } else { pts[0] };
                    let next = match ends[&(kind(p), key(tip))][..] {
                        [a, b] if a == last => b,
                        [a, b] if b == last => a,
                        _ => break,
                    };
                    if std::mem::replace(&mut used[next], true) {
                        break;
                    }
                    let n = &pieces[next];
                    let away = key(n.a) == key(tip);
                    let far = if away { n.b } else { n.a };
                    if forward {
                        pts.push_back(far);
                        angles.push_back(if away { n.angle } else { -n.angle });
                    } else {
                        pts.push_front(far);
                        angles.push_front(if away { -n.angle } else { n.angle });
                    }
                    last = next;
                }
            }
        }
        out.push(Track {
            id: format!("t{}", out.len() + 1),
            net: p.net.clone(),
            layer: p.layer,
            width: r6(p.width),
            pts: pts.into_iter().map(|p| [r6(p[0]), r6(p[1])]).collect(),
            arcs: angles.into_iter().enumerate().filter(|(_, a)| *a != 0.0).map(|(at, angle)| ArcSide { at, angle }).collect(),
            locked: p.locked,
            ..Default::default()
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_follows_its_arcs_either_way() {
        // A square of 10 mm with one round corner, given in both directions.
        let k = |x: f64, y: f64| Corner { at: [x, y], ..Default::default() };
        let round = |x: f64, y: f64| Corner { at: [x, y], arc: true, c: [8.0, -8.0], r: 2.0, from: 0.0, to: 90.0 };
        let one = outline(&[k(0.0, 0.0), k(10.0, 0.0), round(10.0, -8.0), k(8.0, -10.0), k(0.0, -10.0)]);
        let two = outline(&[k(0.0, 0.0), k(0.0, -10.0), round(8.0, -10.0), k(10.0, -8.0), k(10.0, 0.0)]);
        for o in [one, two] {
            let area = electura_core::geom::signed_area2(&o).abs() / 2.0;
            assert!((area - (100.0 - 4.0 + std::f64::consts::PI)).abs() < 0.02, "{area} {o:?}");
        }
    }

    #[test]
    fn pieces_become_one_track_up_to_a_branch() {
        let p = |a: P, b: P| Piece { a, b, angle: 0.0, width: 0.2, layer: 0, net: "A".into(), locked: false };
        let t = tracks(&[p([0., 0.], [1., 0.]), p([2., 0.], [1., 0.]), p([2., 0.], [3., 0.]), p([2., 0.], [2., 5.])]);
        assert_eq!(t.iter().map(|t| t.pts.len()).collect::<Vec<_>>(), [3, 2, 2]);
    }
}

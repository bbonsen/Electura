//! Lines as other programs store them, put together: arcs from three points, tracks from segments. What
//! the importers for the different file formats share. Outlines are in [`crate::shape`].

use std::collections::{HashMap, VecDeque};

use crate::model::{ArcSide, Track};

/// A circular arc in the y-down frame: centre, radius and the canvas-convention angles
/// (`a1` → `a2` with increasing angle, `a1` in `[0, 360)`, `a2` in `(a1, a1 + 360]`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcGeom {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub a1: f64,
    pub a2: f64,
}

/// An angle in degrees as `[0, 360)`.
fn norm(a: f64) -> f64 {
    let r = a.rem_euclid(360.0);
    if r >= 360.0 {
        0.0
    } else {
        r
    }
}

/// The arc from `s` through `m` to `e` (y-down coordinates). `None` when the points are
/// collinear or coincide.
pub fn arc_through(s: (f64, f64), m: (f64, f64), e: (f64, f64)) -> Option<ArcGeom> {
    // Circumcentre of the triangle s, m, e.
    let d = 2.0 * (s.0 * (m.1 - e.1) + m.0 * (e.1 - s.1) + e.0 * (s.1 - m.1));
    let scale = (s.0 - e.0).hypot(s.1 - e.1).max((s.0 - m.0).hypot(s.1 - m.1));
    if scale == 0.0 || d.abs() < 1e-9 * scale * scale {
        return None;
    }
    let (ss, mm, ee) = (s.0 * s.0 + s.1 * s.1, m.0 * m.0 + m.1 * m.1, e.0 * e.0 + e.1 * e.1);
    let cx = (ss * (m.1 - e.1) + mm * (e.1 - s.1) + ee * (s.1 - m.1)) / d;
    let cy = (ss * (e.0 - m.0) + mm * (s.0 - e.0) + ee * (m.0 - s.0)) / d;
    let r = (s.0 - cx).hypot(s.1 - cy);
    let ang = |p: (f64, f64)| (p.1 - cy).atan2(p.0 - cx).to_degrees();
    // With y down, a positive cross product means turning toward +y: increasing canvas angle.
    let cross = (m.0 - s.0) * (e.1 - m.1) - (m.1 - s.1) * (e.0 - m.0);
    let (from, to) = if cross > 0.0 { (ang(s), ang(e)) } else { (ang(e), ang(s)) };
    let a1 = norm(from);
    let mut a2 = norm(to);
    if a2 <= a1 {
        a2 += 360.0;
    }
    Some(ArcGeom { cx, cy, r, a1, a2 })
}

/// Points along the arc from `s` through `m` to `e`, both ends included, close enough together
/// that the polyline strays less than 5 µm from the arc.
pub fn arc_points(s: (f64, f64), m: (f64, f64), e: (f64, f64)) -> Vec<[f64; 2]> {
    let Some(g) = arc_through(s, m, e) else {
        return vec![[s.0, s.1], [e.0, e.1]];
    };
    // `arc_through` gives the arc with increasing angle; it may run from `e` to `s`.
    let at = |a: f64| (g.cx + g.r * a.to_radians().cos(), g.cy + g.r * a.to_radians().sin());
    let first = at(g.a1);
    let forward = (first.0 - s.0).hypot(first.1 - s.1) <= (first.0 - e.0).hypot(first.1 - e.1);
    let sweep = g.a2 - g.a1;
    let step = 2.0 * (1.0 - (0.005 / g.r).min(0.5)).acos().to_degrees();
    let n = ((sweep / step.max(0.5)).ceil() as usize).clamp(2, 720);
    let mut pts: Vec<[f64; 2]> = (0..=n)
        .map(|i| {
            let p = at(g.a1 + sweep * i as f64 / n as f64);
            [p.0, p.1]
        })
        .collect();
    if !forward {
        pts.reverse();
    }
    // The ends are exactly the points the file gives, so that neighbours still meet.
    pts[0] = [s.0, s.1];
    pts[n] = [e.0, e.1];
    pts
}

/// A run of points, or a shape that is closed by itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub pts: Vec<[f64; 2]>,
    pub closed: bool,
}

/// One piece of a track, as most file formats have it: a straight line or an arc.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Segment {
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// How far it turns on its way, as [`ArcSide::angle`]; 0 is a straight line.
    pub angle: f64,
    pub width: f64,
    pub layer: usize,
    pub net: String,
    pub locked: bool,
}

/// Nanometre grid key of a point.
fn key(p: [f64; 2]) -> (i64, i64) {
    ((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64)
}

/// Join segments into tracks: segments of the same net, layer, width and lock state that meet
/// end to end, where exactly two of them meet, become one polyline. Returns the tracks and the
/// number of zero-length segments that were dropped.
pub fn chain_tracks(segments: Vec<Segment>) -> (Vec<Track>, usize) {
    // Segments that may join share a group.
    let mut groups: HashMap<(String, usize, i64, bool), usize> = HashMap::new();
    let mut group_of: Vec<usize> = Vec::with_capacity(segments.len());
    for s in &segments {
        let next = groups.len();
        group_of.push(*groups.entry((s.net.clone(), s.layer, (s.width * 1e6).round() as i64, s.locked)).or_insert(next));
    }
    let zero = |s: &Segment| key(s.a) == key(s.b);
    // (group, point) → the segments that end there.
    let mut ends: HashMap<(usize, (i64, i64)), Vec<usize>> = HashMap::new();
    for (i, s) in segments.iter().enumerate() {
        if !zero(s) {
            ends.entry((group_of[i], key(s.a))).or_default().push(i);
            ends.entry((group_of[i], key(s.b))).or_default().push(i);
        }
    }
    let mut used = vec![false; segments.len()];
    let mut tracks = Vec::new();
    let mut dropped = 0;
    for i in 0..segments.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        if zero(&segments[i]) {
            dropped += 1;
            continue;
        }
        let group = group_of[i];
        let mut pts: VecDeque<[f64; 2]> = VecDeque::from([segments[i].a, segments[i].b]);
        let mut angles = VecDeque::from([segments[i].angle]);
        // Grow at the end, then at the start.
        for forward in [true, false] {
            let mut last = i;
            loop {
                let tip = if forward { pts[pts.len() - 1] } else { pts[0] };
                let here = &ends[&(group, key(tip))];
                if here.len() != 2 {
                    break;
                }
                let next = if here[0] == last { here[1] } else { here[0] };
                if used[next] {
                    break;
                }
                used[next] = true;
                let s = &segments[next];
                let away = key(s.a) == key(tip);
                let far = if away { s.b } else { s.a };
                if forward {
                    pts.push_back(far);
                    angles.push_back(if away { s.angle } else { -s.angle });
                } else {
                    pts.push_front(far);
                    angles.push_front(if away { -s.angle } else { s.angle });
                }
                last = next;
            }
        }
        let s = &segments[i];
        tracks.push(Track {
            id: format!("t{}", tracks.len() + 1),
            net: s.net.clone(),
            layer: s.layer,
            width: s.width,
            pts: pts.into_iter().collect(),
            arcs: angles.into_iter().enumerate().filter(|(_, a)| *a != 0.0).map(|(at, angle)| ArcSide { at, angle }).collect(),
            locked: s.locked,
            ..Default::default()
        });
    }
    (tracks, dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arcs_become_polylines_that_keep_their_ends() {
        // A quarter circle of radius 10 around the origin, from (10, 0) to (0, 10).
        let h = 10.0 * std::f64::consts::FRAC_1_SQRT_2;
        let pts = arc_points((10.0, 0.0), (h, h), (0.0, 10.0));
        assert_eq!(pts.first(), Some(&[10.0, 0.0]));
        assert_eq!(pts.last(), Some(&[0.0, 10.0]));
        assert!(pts.len() > 8);
        assert!(pts.iter().all(|p| (p[0].hypot(p[1]) - 10.0).abs() < 1e-6));
        // In order: the angle grows along the way.
        assert!(pts.windows(2).all(|w| w[1][1].atan2(w[1][0]) > w[0][1].atan2(w[0][0])));
        // And the other way round.
        let back = arc_points((0.0, 10.0), (h, h), (10.0, 0.0));
        assert_eq!(back.first(), Some(&[0.0, 10.0]));
        assert_eq!(back.len(), pts.len());
    }

    #[test]
    fn segments_join_where_two_meet() {
        let seg = |a: [f64; 2], b: [f64; 2], layer: usize| Segment { a, b, width: 0.25, layer, net: "N".into(), ..Default::default() };
        let (tracks, dropped) = chain_tracks(vec![
            // Given out of order and against the direction of travel.
            seg([1.0, 0.0], [2.0, 0.0], 0),
            seg([1.0, 0.0], [0.0, 0.0], 0),
            seg([2.0, 0.0], [2.0, 1.0], 0),
            // Another layer: does not join.
            seg([2.0, 1.0], [3.0, 1.0], 1),
            // A T junction: three ends at one point stay three tracks.
            seg([5.0, 0.0], [6.0, 0.0], 0),
            seg([6.0, 0.0], [7.0, 0.0], 0),
            seg([6.0, 0.0], [6.0, 1.0], 0),
            seg([9.0, 9.0], [9.0, 9.0], 0),
        ]);
        assert_eq!(dropped, 1);
        assert_eq!(tracks.len(), 5);
        assert_eq!(tracks[0].pts, vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [2.0, 1.0]]);
        assert_eq!(tracks[0].id, "t1");
        assert!(tracks.iter().all(|t| t.net == "N"));
    }

    #[test]
    fn arcs_stay_arcs_whichever_way_they_are_given() {
        let seg = |a: [f64; 2], b: [f64; 2], angle: f64| Segment { a, b, angle, width: 0.25, net: "N".into(), ..Default::default() };
        // To the right, round a corner and down; then the same with the arc from its other end.
        for arc in [seg([1.0, 0.0], [2.0, 1.0], 90.0), seg([2.0, 1.0], [1.0, 0.0], -90.0)] {
            for first in 0..3 {
                let mut all = vec![seg([0.0, 0.0], [1.0, 0.0], 0.0), arc.clone(), seg([2.0, 1.0], [2.0, 2.0], 0.0)];
                all.rotate_left(first);
                let (tracks, _) = chain_tracks(all);
                assert_eq!(tracks.len(), 1);
                let t = &tracks[0];
                assert_eq!(t.arcs.len(), 1);
                assert!((t.length() - (2.0 + std::f64::consts::FRAC_PI_2)).abs() < 1e-9, "{t:?}");
                // The middle of the arc lies on the outside of the corner.
                let by = [1.0 + std::f64::consts::FRAC_1_SQRT_2, 1.0 - std::f64::consts::FRAC_1_SQRT_2];
                assert!(t.points().iter().any(|p| (p[0] - by[0]).hypot(p[1] - by[1]) < 1e-9), "{t:?}");
            }
        }
    }
}

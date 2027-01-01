//! Teardrops: copper that makes a track wider where it meets a pad or a via, so that a hole that is
//! drilled a little beside its place still leaves enough of it.
//!
//! They are not stored. The rules say which nets have them ([`DesignRules::teardrops`], or what the net
//! class says), and the rest follows from the tracks, so they are right again after every change. Where
//! one would come too close to copper of another net, a hole, the edge of the board or an area that is
//! kept free, it is smaller, and where that does not help there is none: a teardrop never breaks a
//! distance of the rules. Zones keep their distance from it as from a track.
//!
//! A teardrop is wide inside the pad, at the place nearest to its edge where the pad itself is as
//! wide, and gets as narrow as the track a given way outside it. It follows the track round its bends.

use std::collections::HashMap;

use serde::Serialize;

use crate::board::{rules_for, CopperItem, Owner, PlacedPad, Shape};
use crate::geom::{box_gap, clearance, overlaps_polygon, point_shape_distance, points_box, Grid};
use crate::lengths::clearance_between;
use crate::model::*;
use crate::pour::{hole_clearance, holes};
use crate::shape;

type P = [f64; 2];

/// The copper of one teardrop.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Teardrop {
    /// Id of the track.
    pub track: Id,
    pub net: String,
    pub layer: usize,
    /// Where the track leaves the pad or via.
    pub at: P,
    pub outline: Vec<P>,
    /// The same in convex pieces.
    #[serde(skip)]
    pub pieces: Vec<Vec<P>>,
}

/// A track wider than this part of its pad has no use for a teardrop.
const WIDE: f64 = 0.9;
/// It ends at a corner that turns further than this, in degrees.
const TURN: f64 = 50.0;
/// Shorter than this is nothing.
const SHORT: f64 = 0.05;
/// Kept on top of every distance, so that rounding never eats into one.
const SPARE: f64 = 1e-4;
/// Sizes that are tried, as a part of the full one.
const SIZES: [f64; 4] = [1.0, 0.75, 0.5, 0.3];

/// The teardrops a net gets, if it gets any.
pub fn settings<'a>(rules: &'a DesignRules, net: &str) -> Option<&'a Teardrops> {
    let class = rules.classes.get(&rules_for(rules, net).class);
    class.and_then(|c| c.teardrops.as_ref()).or(rules.teardrops.as_ref()).filter(|t| !t.off && t.length > 0.0 && t.width > 0.0)
}

/// Whether any net may have teardrops.
pub fn any(rules: &DesignRules) -> bool {
    rules.teardrops.iter().chain(rules.classes.values().filter_map(|c| c.teardrops.as_ref())).any(|t| !t.off)
}

/// All teardrops of a project's board.
pub fn teardrops(project: &Project, netlist: &crate::netlist::Netlist) -> Vec<Teardrop> {
    let Some(board) = project.board.as_ref().filter(|b| any(&b.rules)) else { return Vec::new() };
    let pads = crate::board::placed_pads(project, netlist);
    let items = crate::board::copper_items(project, netlist);
    let items: Vec<CopperItem> = items.into_iter().filter(|i| !is_teardrop(i)).collect();
    of_board(board, &pads, &items).into_iter().map(|t| t.1).collect()
}

/// Whether a copper item is a piece of a teardrop: those of a track are lines.
pub fn is_teardrop(item: &CopperItem) -> bool {
    matches!(item.owner, Owner::Track { .. }) && item.shape.pts.len() > 2
}

/// Something a track can end in.
struct Land {
    shapes: Vec<Shape>,
    bounds: [f64; 4],
    at: P,
    /// Its smaller side.
    size: f64,
    layers: [usize; 2],
}

impl Land {
    fn holds(&self, p: P) -> bool {
        self.shapes.iter().any(|s| point_shape_distance(p, s) <= 1e-9)
    }
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn along(p: P, d: P, t: f64) -> P {
    [p[0] + d[0] * t, p[1] + d[1] * t]
}

fn dist(a: P, b: P) -> f64 {
    let d = sub(a, b);
    (d[0] * d[0] + d[1] * d[1]).sqrt()
}

fn unit(a: P, b: P) -> Option<P> {
    let l = dist(a, b);
    (l > 1e-9).then(|| [(b[0] - a[0]) / l, (b[1] - a[1]) / l])
}

/// With each the place of its track in the list. `items` is the copper of the board without them.
pub(crate) fn of_board(board: &Board, pads: &[PlacedPad], items: &[CopperItem]) -> Vec<(usize, Teardrop)> {
    let rules = &board.rules;
    let mut wanted: HashMap<&str, Option<&Teardrops>> = HashMap::new();
    let mut lands: HashMap<&str, Vec<Land>> = HashMap::new();
    for t in &board.tracks {
        wanted.entry(t.net.as_str()).or_insert_with(|| settings(rules, &t.net).filter(|_| !t.net.is_empty()));
    }
    let asks = |net: &str| wanted.get(net).is_some_and(Option::is_some);
    for p in pads.iter().filter(|p| p.kind != PadKind::Npth && asks(&p.net)) {
        let shapes = p.outlines();
        let boxes: Vec<P> = shapes.iter().map(Shape::bbox).flat_map(|b| [[b[0], b[1]], [b[2], b[3]]]).collect();
        lands.entry(p.net.as_str()).or_default().push(Land { shapes, bounds: points_box(&boxes), at: [p.x, p.y], size: p.w.min(p.h), layers: [p.first_layer, p.last_layer] });
    }
    for v in board.vias.iter().filter(|v| asks(&v.net)) {
        let shape = Shape::circle(v.x, v.y, v.diameter / 2.0);
        lands.entry(v.net.as_str()).or_default().push(Land { bounds: shape.bbox(), shapes: vec![shape], at: [v.x, v.y], size: v.diameter, layers: [v.from.min(v.to), v.from.max(v.to)] });
    }
    if lands.is_empty() {
        return Vec::new();
    }
    let room = Room::new(board, pads, items);
    let mut done = Done::default();
    let mut out = Vec::new();
    for (n, t) in board.tracks.iter().enumerate() {
        let (Some(Some(how)), Some(lands)) = (wanted.get(t.net.as_str()), lands.get(t.net.as_str())) else { continue };
        let pts = t.points();
        let area = points_box(&pts);
        for land in lands.iter().filter(|l| l.layers[0] <= t.layer && t.layer <= l.layers[1] && box_gap(&l.bounds, &area) <= 0.0) {
            if t.width <= 0.0 || t.width > WIDE * land.size {
                continue;
            }
            for way in ways_out(&pts, land) {
                let made = SIZES.iter().filter_map(|size| drop(&way, land, t.width / 2.0, how, *size)).find(|(_, pieces)| room.free(pieces, &t.net, t.layer) && done.free(rules, pieces, &t.net, t.layer));
                if let Some((outline, pieces)) = made {
                    done.add(&pieces, &t.net, t.layer);
                    out.push((n, Teardrop { track: t.id.clone(), net: t.net.clone(), layer: t.layer, at: way.edge, outline, pieces }));
                }
            }
        }
    }
    out
}

/// The middle of a track where it leaves a pad: inwards to the place nearest to the middle of the
/// pad, and outwards to its end.
struct WayOut {
    edge: P,
    /// From the edge of the pad inwards.
    inside: Vec<P>,
    /// From the edge outwards.
    outside: Vec<P>,
}

fn ways_out(pts: &[P], land: &Land) -> Vec<WayOut> {
    // The line with the points nearest to the middle of the pad, so that one that only passes over it
    // has a point inside too.
    let mut line: Vec<(P, bool)> = Vec::with_capacity(pts.len() + 2);
    for (i, &p) in pts.iter().enumerate() {
        if let Some(&q) = i.checked_sub(1).and_then(|i| pts.get(i)) {
            let near = crate::geom::closest_on_segment(land.at, q, p);
            if dist(near, q) > 1e-6 && dist(near, p) > 1e-6 && box_gap(&points_box(&[q, p]), &land.bounds) <= 0.0 && land.holds(near) {
                line.push((near, true));
            }
        }
        line.push((p, land.holds(p)));
    }
    let mut out = Vec::new();
    for i in 1..line.len() {
        if line[i - 1].1 == line[i].1 {
            continue;
        }
        let (mut a, mut b) = if line[i].1 { (line[i].0, line[i - 1].0) } else { (line[i - 1].0, line[i].0) };
        for _ in 0..30 {
            let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            if land.holds(m) { a = m } else { b = m }
        }
        let (mut inside, mut outside) = (vec![a], vec![a]);
        let (before, after) = (line[..i].iter().rev(), line[i..].iter());
        let (inner, outer): (Vec<_>, Vec<_>) = if line[i].1 { (after.collect(), before.collect()) } else { (before.collect(), after.collect()) };
        inside.extend(inner.into_iter().take_while(|p| p.1).map(|p| p.0));
        outside.extend(outer.into_iter().map(|p| p.0));
        // No further than the place nearest to the middle.
        let nearest = (0..inside.len()).min_by(|&x, &y| dist(inside[x], land.at).total_cmp(&dist(inside[y], land.at))).unwrap_or(0);
        inside.truncate(nearest + 1);
        for l in [&mut inside, &mut outside] {
            l.dedup_by(|p, q| dist(*p, *q) < 1e-7);
        }
        out.push(WayOut { edge: a, inside, outside });
    }
    out
}

/// How far the pad reaches from a point inside it in a direction, at most `most`.
fn reach(land: &Land, p: P, dir: P, most: f64) -> f64 {
    if land.holds(along(p, dir, most)) {
        return most;
    }
    let (mut a, mut b) = (0.0, most);
    for _ in 0..18 {
        let m = (a + b) / 2.0;
        if land.holds(along(p, dir, m)) { a = m } else { b = m }
    }
    a
}

/// The outline and the pieces of a teardrop of `size` times the full one.
fn drop(way: &WayOut, land: &Land, half: f64, how: &Teardrops, size: f64) -> Option<(Vec<P>, Vec<Vec<P>>)> {
    let long = (land.size * how.length).min(how.max_length) * size;
    let full = (land.size * how.width).min(how.max_width) / 2.0;
    let wide = half + (full - half) * size;
    if wide <= half * 1.02 || long < SHORT {
        return None;
    }
    // Where it is wide, for each side by itself: the first place from the edge inwards where the pad is as
    // wide, or else where it is widest.
    let mut ends = [(0.0, 0.0, [0.0; 2]); 2];
    let mut behind = 0.0;
    for s in way.inside.windows(2) {
        let (Some(u), l) = (unit(s[1], s[0]), dist(s[0], s[1])) else { continue };
        let steps = ((l / land.size * 12.0).ceil() as usize).clamp(1, 12);
        for k in 1..=steps {
            let t = l * k as f64 / steps as f64;
            let p = along(s[0], u, -t);
            for (side, end) in ends.iter_mut().enumerate() {
                if end.1 < wide - 1e-6 {
                    let n = if side == 0 { [u[1], -u[0]] } else { [-u[1], u[0]] };
                    let r = reach(land, p, n, wide);
                    if r > end.1 + 1e-6 {
                        *end = (behind + t, r, along(p, n, r));
                    }
                }
            }
        }
        behind += l;
    }
    if ends.iter().all(|e| e.1 <= half * 1.02) {
        return None;
    }
    // What is narrower than the track at one side is the edge of the track there.
    let first = unit(*way.outside.first()?, *way.outside.get(1)?)?;
    for (side, e) in ends.iter_mut().enumerate() {
        if e.1 < half {
            let n = if side == 0 { [first[1], -first[0]] } else { [-first[1], first[0]] };
            *e = (0.0, half, along(way.edge, n, half));
        }
    }
    // Its way outside: to where it is long enough, or to a sharp corner.
    let mut line = vec![way.outside[0]];
    let mut left = long;
    for (i, s) in way.outside.windows(2).enumerate() {
        let (Some(u), l) = (unit(s[0], s[1]), dist(s[0], s[1])) else { continue };
        if i > 0 {
            let before = unit(way.outside[i - 1], s[0])?;
            if before[0] * u[0] + before[1] * u[1] < TURN.to_radians().cos() {
                break;
            }
        }
        line.push(if l > left { along(s[0], u, left) } else { s[1] });
        left -= l;
        if left <= 1e-9 {
            break;
        }
    }
    let total: f64 = line.windows(2).map(|s| dist(s[0], s[1])).sum();
    if total < SHORT.max(0.2 * long) {
        return None;
    }
    // Places along the line, with the distance from the edge of the pad.
    let mut places: Vec<(P, f64)> = vec![(line[0], 0.0)];
    let mut at = 0.0;
    let fine = if how.curved { total / 5.0 } else { f64::INFINITY };
    for s in line.windows(2) {
        let l = dist(s[0], s[1]);
        let n = (l / fine).ceil().max(1.0) as usize;
        places.extend((1..=n).map(|k| (if k == n { s[1] } else { [s[0][0] + (s[1][0] - s[0][0]) * k as f64 / n as f64, s[0][1] + (s[1][1] - s[0][1]) * k as f64 / n as f64] }, at + l * k as f64 / n as f64)));
        at += l;
    }
    // Half its width at a distance from the edge of the pad. With hollow sides it leaves the pad as steeply
    // as a straight one of half the length would, and ends along the track.
    let widths = |end: (f64, f64, P), s: f64| {
        let (x, w) = (end.0 + s, end.1);
        let whole = end.0 + total;
        if !how.curved {
            return half + (w - half) * (1.0 - x / whole);
        }
        // A curve through the wide place, with its turning point on the edge of the track.
        let bow = end.0 + 0.3 * total;
        let (a, b) = (whole - 2.0 * bow, 2.0 * bow);
        let u = if a.abs() < 1e-9 { x / b } else { ((b * b + 4.0 * a * x).max(0.0).sqrt() - b) / (2.0 * a) };
        half + (w - half) * (1.0 - u.clamp(0.0, 1.0)).powi(2)
    };
    let count = places.len();
    let mut sides = [vec![ends[0].2], vec![ends[1].2]];
    let mut ways = vec![first];
    for (i, &(p, s)) in places.iter().enumerate() {
        // Straight on from the pad the edge of the pad is no corner of it.
        if i == 0 && !how.curved && count == 2 {
            continue;
        }
        let before = i.checked_sub(1).and_then(|j| unit(places[j].0, p));
        let after = places.get(i + 1).and_then(|q| unit(p, q.0));
        let (u, v) = (before.or(after)?, after.or(before)?);
        let m = [u[0] + v[0], u[1] + v[1]];
        // At a bend both sides meet on the line that halves it.
        let k = (m[0] * u[0] + m[1] * u[1]).max(0.5);
        let n = [m[1] / k, -m[0] / k];
        sides[0].push(along(p, n, widths(ends[0], s)));
        sides[1].push(along(p, n, -widths(ends[1], s)));
        ways.push(m);
    }
    sides.iter_mut().for_each(|side| unfold(side, &ways));
    let round = |p: P| p.map(|v| (v * 1e6).round() / 1e6 + 0.0);
    let sides = sides.map(|s| s.into_iter().map(round).collect::<Vec<P>>());
    let mut pieces: Vec<Vec<P>> = Vec::new();
    for i in 1..sides[0].len() {
        let four = [sides[0][i - 1], sides[0][i], sides[1][i], sides[1][i - 1]];
        let ring = crate::geom::convex_hull(&four);
        if ring.len() >= 3 {
            pieces.push(ring);
        }
    }
    let mut outline = sides[0].clone();
    outline.extend(sides[1].iter().rev());
    outline.dedup();
    (!pieces.is_empty()).then_some((outline, pieces))
}

/// Where the track bends tighter than the teardrop is wide, its side runs back on the inside of the bend.
/// Those points go to the last one before them, so that the side goes straight on. `ways` are the
/// directions of the track there.
fn unfold(side: &mut [P], ways: &[P]) {
    let ahead = |a: P, b: P, way: P| (b[0] - a[0]) * way[0] + (b[1] - a[1]) * way[1] >= 0.0;
    let last = side.len() - 1;
    for i in 1..last {
        if !ahead(side[i - 1], side[i], ways[i]) {
            side[i] = side[i - 1];
        }
    }
    // The end is on the edge of the track and stays; what is beyond it does not.
    let (end, way) = (side[last], ways[last]);
    for i in (1..last).rev().take_while(|&i| !ahead(side[i], end, way)).collect::<Vec<_>>() {
        side[i] = end;
    }
}

/// What teardrops have to keep clear of.
struct Room<'a> {
    board: &'a Board,
    items: &'a [CopperItem],
    near: Grid,
    widest: f64,
    holes: Vec<crate::pour::Hole>,
    near_holes: Grid,
    /// The edge of the board and of its cut-outs.
    edges: Vec<[P; 2]>,
    near_edges: Grid,
}

impl<'a> Room<'a> {
    fn new(board: &'a Board, pads: &[PlacedPad], items: &'a [CopperItem]) -> Room<'a> {
        let rules = &board.rules;
        let boxes: Vec<[f64; 4]> = items.iter().map(|i| i.shape.bbox()).collect();
        let holes = holes(board, pads);
        let hole_boxes: Vec<[f64; 4]> = holes.iter().map(|h| h.shape.bbox()).collect();
        let outline = shape::outline(board);
        let cutouts = shape::cutouts(board);
        let rings = std::iter::once(&outline).chain(&cutouts).filter(|r| r.len() >= 3);
        let edges: Vec<[P; 2]> = rings.flat_map(|r| (0..r.len()).map(|i| [r[i], r[(i + 1) % r.len()]]).collect::<Vec<_>>()).collect();
        let edge_boxes: Vec<[f64; 4]> = edges.iter().map(|e| points_box(e)).collect();
        let widest = rules.classes.values().filter_map(|c| c.clearance).fold(rules.clearance, f64::max).max(0.0);
        Room { board, items, near: Grid::new(&boxes, 0.0), widest, holes, near_holes: Grid::new(&hole_boxes, 0.0), edges, near_edges: Grid::new(&edge_boxes, 0.0) }
    }

    fn free(&self, pieces: &[Vec<P>], net: &str, layer: usize) -> bool {
        let rules = &self.board.rules;
        let to_hole = hole_clearance(rules) + SPARE;
        let to_edge = rules.edge_clearance.max(0.0) + SPARE;
        pieces.iter().all(|piece| {
            let piece = Shape { pts: piece.clone(), r: 0.0 };
            let b = piece.bbox();
            let grown = |by: f64| [b[0] - by, b[1] - by, b[2] + by, b[3] + by];
            let mut free = true;
            self.near.query(grown(self.widest + SPARE), |k| {
                let other = &self.items[k];
                if free && other.net != net && other.on_layer(layer) {
                    free = clearance(&piece, &other.shape) >= clearance_between(rules, net, &other.net).max(0.0) + SPARE;
                }
            });
            self.near_holes.query(grown(to_hole), |k| {
                let hole = &self.holes[k];
                if free && !(hole.plated && hole.net == net) && hole.first_layer <= layer && layer <= hole.last_layer {
                    free = clearance(&piece, &hole.shape) >= to_hole;
                }
            });
            self.near_edges.query(grown(to_edge), |k| {
                if free {
                    free = clearance(&piece, &Shape { pts: self.edges[k].to_vec(), r: 0.0 }) >= to_edge;
                }
            });
            free && !self.board.keepouts.iter().any(|k| k.tracks && k.outline.len() >= 3 && (k.layers.is_empty() || k.layers.contains(&layer)) && box_gap(&b, &points_box(&k.outline)) <= 0.0 && overlaps_polygon(&piece, &k.outline))
        })
    }
}

/// The teardrops that are there already, by squares of the board.
#[derive(Default)]
struct Done {
    pieces: Vec<(Shape, String, usize)>,
    squares: HashMap<(i64, i64), Vec<usize>>,
}

const SQUARE: f64 = 2.0;

fn squares(b: [f64; 4]) -> impl Iterator<Item = (i64, i64)> {
    let [x1, y1, x2, y2] = b.map(|v| (v / SQUARE).floor() as i64);
    (x1..=x2).flat_map(move |x| (y1..=y2).map(move |y| (x, y)))
}

impl Done {
    fn free(&self, rules: &DesignRules, pieces: &[Vec<P>], net: &str, layer: usize) -> bool {
        pieces.iter().all(|piece| {
            let piece = Shape { pts: piece.clone(), r: 0.0 };
            let most = rules.classes.values().filter_map(|c| c.clearance).fold(rules.clearance, f64::max).max(0.0) + SPARE;
            let b = piece.bbox();
            squares([b[0] - most, b[1] - most, b[2] + most, b[3] + most]).filter_map(|q| self.squares.get(&q)).flatten().all(|&k| {
                let (other, name, on) = &self.pieces[k];
                *on != layer || name == net || clearance(&piece, other) >= clearance_between(rules, net, name).max(0.0) + SPARE
            })
        })
    }

    fn add(&mut self, pieces: &[Vec<P>], net: &str, layer: usize) {
        for piece in pieces {
            let shape = Shape { pts: piece.clone(), r: 0.0 };
            for q in squares(shape.bbox()) {
                self.squares.entry(q).or_default().push(self.pieces.len());
            }
            self.pieces.push((shape, net.to_string(), layer));
        }
    }
}

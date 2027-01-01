//! Components that run into each other.
//!
//! The design check looks at the board from above and keeps components apart by their courtyards. This
//! looks at their bodies: a chip under a module that stands on pins is fine as long as it is low enough,
//! and the pins of a part can run into what is mounted on the other side.

use super::{mm, Loop, Placed, Solid};
use crate::board::Shape;
use crate::geom::{box_gap, clearance, closest_points, convex_hull, convex_pieces, Grid};
use crate::{shape, BoardSide};
use serde::Serialize;

/// Bodies that touch by less than this do not collide: their sizes are not known any better.
const TOUCH: f64 = 0.02;

/// Two components whose bodies need the same room.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Collision {
    pub a: String,
    pub b: String,
    /// How far they reach into each other in height.
    pub height: f64,
    /// The middle of the place, in board coordinates (y down), and from where to where in height.
    pub x: f64,
    pub y: f64,
    pub z: [f64; 2],
    pub message: String,
}

/// A solid from above, and how high it is.
struct Block {
    shapes: Vec<Shape>,
    bbox: [f64; 4],
    z: [f64; 2],
}

fn block(s: &Solid) -> Block {
    let [lo, hi] = s.extent();
    let at = |p: [f64; 2], t: f64| {
        let q = s.frame.at(p, t);
        [q[0], q[1]]
    };
    let shapes = match (&s.profile.outline, s.upright()) {
        (Loop::Circle { at: c, r }, true) => vec![Shape { pts: vec![at(*c, 0.0)], r: *r }],
        (Loop::Slot { a, b, r }, true) => vec![Shape { pts: vec![at(*a, 0.0), at(*b, 0.0)], r: *r }],
        (Loop::Path(p), true) => convex_pieces(&shape::points_of(p).iter().map(|p| at(*p, 0.0)).collect::<Vec<_>>()).into_iter().map(|pts| Shape { pts, r: 0.0 }).collect(),
        (Loop::Points(p), true) => convex_pieces(&p.iter().map(|p| at(*p, 0.0)).collect::<Vec<_>>()).into_iter().map(|pts| Shape { pts, r: 0.0 }).collect(),
        // Lying down: the box its profile needs, drawn out.
        (l, false) => {
            let corners: Vec<[f64; 2]> = match l {
                Loop::Points(p) => p.clone(),
                Loop::Path(p) => shape::points_of(p),
                Loop::Circle { at, r } => [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].iter().map(|k| [at[0] + k[0] * r, at[1] + k[1] * r]).collect(),
                Loop::Slot { a, b, r } => [a, b].iter().flat_map(|p| [[p[0] - r, p[1] - r], [p[0] + r, p[1] + r], [p[0] - r, p[1] + r], [p[0] + r, p[1] - r]]).collect(),
            };
            vec![Shape { pts: convex_hull(&corners.iter().flat_map(|p| [at(*p, 0.0), at(*p, s.length)]).collect::<Vec<_>>()), r: 0.0 }]
        }
    };
    Block { shapes, bbox: [lo[0], lo[1], hi[0], hi[1]], z: [lo[2], hi[2]] }
}

/// Every pair that collides, the deepest first.
pub fn collisions(parts: &[Placed]) -> Vec<Collision> {
    let blocks: Vec<Vec<Block>> = parts.iter().map(|p| p.body.solids.iter().map(|s| block(&p.place.solid(s))).collect()).collect();
    let boxes: Vec<[f64; 4]> = blocks
        .iter()
        .map(|b| b.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |o, b| [o[0].min(b.bbox[0]), o[1].min(b.bbox[1]), o[2].max(b.bbox[2]), o[3].max(b.bbox[3])]))
        .collect();
    let mut out = Vec::new();
    for (i, j) in Grid::new(&boxes, 0.0).pairs() {
        // The deepest place of the two: how deep, the box around the middles of it, and its height.
        let mut worst: Option<(f64, [f64; 4], [f64; 2])> = None;
        for a in &blocks[i] {
            for b in &blocks[j] {
                let z = [a.z[0].max(b.z[0]), a.z[1].min(b.z[1])];
                let deep = z[1] - z[0];
                if deep < TOUCH || box_gap(&a.bbox, &b.bbox) > 0.0 || worst.is_some_and(|w| w.0 > deep + 1e-6) {
                    continue;
                }
                let hit = a.shapes.iter().flat_map(|s| b.shapes.iter().map(move |t| (s, t))).find(|(s, t)| clearance(s, t) < -TOUCH);
                if let Some((s, t)) = hit {
                    let [x, y] = middle(s, t);
                    worst = Some(match worst {
                        Some((d, w, z)) if deep < d + 1e-6 => (d, [w[0].min(x), w[1].min(y), w[2].max(x), w[3].max(y)], z),
                        _ => (deep, [x, y, x, y], z),
                    });
                }
            }
        }
        if let Some((height, at, z)) = worst {
            out.push(Collision {
                a: parts[i].comp.reference.clone(),
                b: parts[j].comp.reference.clone(),
                height,
                x: (at[0] + at[2]) / 2.0,
                y: -(at[1] + at[3]) / 2.0,
                z,
                message: message(&parts[i], &parts[j], height),
            });
        }
    }
    out.sort_by(|p, q| q.height.total_cmp(&p.height).then_with(|| (&p.a, &p.b).cmp(&(&q.a, &q.b))));
    out
}

/// A point both shapes have.
fn middle(a: &Shape, b: &Shape) -> [f64; 2] {
    let (p, q) = closest_points(a, b);
    let (x, y) = (a.bbox(), b.bbox());
    // The middle of the common box, as long as that is where they meet.
    let c = [(x[0].max(y[0]) + x[2].min(y[2])) / 2.0, (x[1].max(y[1]) + x[3].min(y[3])) / 2.0];
    let there = Shape { pts: vec![c], r: 0.0 };
    if clearance(&there, a) <= 0.0 && clearance(&there, b) <= 0.0 {
        return c;
    }
    [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]
}

fn message(a: &Placed, b: &Placed, height: f64) -> String {
    let name = |p: &Placed| p.comp.reference.clone();
    if a.comp.side != b.comp.side {
        // The one whose pins come through is the one that is not where they meet.
        let (through, under) = if a.body.below > b.body.below { (a, b) } else { (b, a) };
        let side = if under.comp.side == BoardSide::Bottom { "bottom" } else { "top" };
        return format!("The pins of {} come through the board and run into {} on the {side} side.", name(through), name(under));
    }
    for (over, low) in [(a, b), (b, a)] {
        if let Some(room) = over.body.room.filter(|r| low.body.room.is_none() && low.body.height > *r && height < over.body.height - r + TOUCH) {
            return format!("{} is {} mm high, and under {} there is room for {} mm.", name(low), mm(low.body.height), name(over), mm(room));
        }
    }
    format!("{} and {} stand in the same place, up to {} mm above the board.", name(a), name(b), mm(a.body.height.min(b.body.height)))
}

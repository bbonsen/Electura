//! Small moves that could make room for a connection that stayed open.
//!
//! What matters are the components around the ends of the connection and around what is in its way,
//! the nearest and simplest first. Each is tried a little further away from there, to the sides, and
//! further still; a part with two or three pads also the other way round. Where one component alone
//! does not help, the placer shifts all that are close by.

use super::{board, PlaceRequest, Open};
use crate::board::{component_box, copper_items, Owner};
use crate::connectivity::TOUCH;
use crate::geom::{box_gap, clearance, Grid};
use crate::netlist::Netlist;
use crate::{PadKind, Project};
use std::collections::BTreeSet;

/// Something to try, with what is said about it meanwhile.
pub struct Attempt {
    pub kind: Kind,
    pub text: String,
}

pub enum Kind {
    /// One component by so many millimetres, turned by so many degrees.
    Move { reference: String, by: [f64; 2], turn: f64 },
    /// Several at once, by the placer.
    Shift(PlaceRequest),
}

/// How near a component has to be to count, in millimetres.
const NEAR: f64 = 3.5;
/// Components to move one by one, and to shift together, at most.
const SINGLE: usize = 6;
const TOGETHER: usize = 12;
/// Moves in one plan at most.
const MOST: usize = 80;
/// Open connections to look at in one plan.
const WIRES: usize = 4;
const STEPS: [f64; 7] = [0.25, 0.5, 1.0, 2.0, 3.5, 5.0, 8.0];
const DIAGONAL: f64 = std::f64::consts::FRAC_1_SQRT_2;
const DIRECTIONS: [([f64; 2], &str); 8] = [
    ([1.0, 0.0], "right"),
    ([DIAGONAL, DIAGONAL], "down and right"),
    ([0.0, 1.0], "down"),
    ([-DIAGONAL, DIAGONAL], "down and left"),
    ([-1.0, 0.0], "left"),
    ([-DIAGONAL, -DIAGONAL], "up and left"),
    ([0.0, -1.0], "up"),
    ([DIAGONAL, -DIAGONAL], "up and right"),
];

struct Candidate {
    reference: String,
    pads: usize,
    /// From the nearest place that matters to the component.
    distance: f64,
    away: [f64; 2],
    /// It turns around its own middle.
    centred: bool,
}

/// What to try, the most promising first.
pub fn plan(project: &Project, open: &[Open], movable: &BTreeSet<String>, within: f64) -> Vec<Attempt> {
    if within <= 0.0 || open.is_empty() {
        return Vec::new();
    }
    let mut wires: Vec<&Open> = open.iter().collect();
    wires.sort_by(|a, b| length(a).total_cmp(&length(b)));
    let spots: Vec<[f64; 2]> = wires.iter().take(WIRES).flat_map(|o| [o.from, o.to].into_iter().chain(o.blockers.iter().map(|b| b.at))).collect();

    let mut near: Vec<Candidate> = Vec::new();
    for c in board(project).components.iter().filter(|c| movable.contains(&c.reference)) {
        let Some(fp) = project.footprints.get(&c.footprint) else { continue };
        let Some(b) = component_box(c, fp) else { continue };
        let middle = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let gap = |p: &[f64; 2]| box_gap(&[p[0], p[1], p[0], p[1]], &b).max(0.0);
        // The nearest one; among those the component stands on, the one closest to its middle.
        let far = |p: &[f64; 2]| (p[0] - middle[0]).hypot(p[1] - middle[1]);
        let Some(spot) = spots.iter().min_by(|p, q| gap(p).total_cmp(&gap(q)).then(far(p).total_cmp(&far(q)))) else { continue };
        if gap(spot) > NEAR {
            continue;
        }
        near.push(Candidate {
            reference: c.reference.clone(),
            pads: fp.pads.iter().filter(|p| p.kind != PadKind::Npth).count(),
            distance: gap(spot),
            away: [middle[0] - spot[0], middle[1] - spot[1]],
            centred: (middle[0] - c.x).hypot(middle[1] - c.y) < 0.1,
        });
    }
    // Every pad is a track that has to follow.
    near.sort_by(|a, b| (a.distance + 0.2 * a.pads as f64).total_cmp(&(b.distance + 0.2 * b.pads as f64)));

    let mut steps: Vec<f64> = STEPS.into_iter().filter(|s| *s < within - 0.05).collect();
    steps.push(within);
    let mut out: Vec<(f64, Attempt)> = Vec::new();
    for (i, c) in near.iter().take(SINGLE).enumerate() {
        let mut order: Vec<&([f64; 2], &str)> = DIRECTIONS.iter().collect();
        order.sort_by(|(a, _), (b, _)| (b[0] * c.away[0] + b[1] * c.away[1]).total_cmp(&(a[0] * c.away[0] + a[1] * c.away[1])));
        for (k, step) in steps.iter().enumerate() {
            // The least step where it is most likely to do, the others to the sides as well.
            for (j, (d, word)) in order.iter().take(if k == 0 { 3 } else { 5 }).enumerate() {
                let text = format!("trying {} {step} mm further {word}", c.reference);
                out.push((i as f64 + 0.7 * k as f64 + 0.4 * j as f64, Attempt { kind: Kind::Move { reference: c.reference.clone(), by: [d[0] * step, d[1] * step], turn: 0.0 }, text }));
            }
        }
        if c.pads <= 3 && c.centred {
            let text = format!("trying {} the other way round", c.reference);
            out.push((i as f64 + 1.5, Attempt { kind: Kind::Move { reference: c.reference.clone(), by: [0.0, 0.0], turn: 180.0 }, text }));
        }
    }
    let together: Vec<String> = near.iter().take(TOGETHER).map(|c| c.reference.clone()).collect();
    if !together.is_empty() {
        for (seed, room) in [1.5, 2.5, 1.0, 3.0].into_iter().enumerate() {
            // The placer allows that much to the side and as much up and down.
            let request = PlaceRequest { components: together.clone(), within: Some(within * DIAGONAL), seed: seed as u64, room, effort: 0.05 };
            let text = format!("trying {} with more room between them", if together.len() == 1 { together[0].clone() } else { format!("{} components nearby", together.len()) });
            out.push((2.0 + 1.5 * seed as f64, Attempt { kind: Kind::Shift(request), text }));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, a)| a).take(MOST).collect()
}

fn length(o: &Open) -> f64 {
    (o.from[0] - o.to[0]).hypot(o.from[1] - o.to[1])
}

/// Components with a track or via on one of their pads that the router may not lay anew.
pub fn held(project: &Project, netlist: &Netlist) -> BTreeSet<String> {
    let items = copper_items(&super::bare(project), netlist);
    let boxes: Vec<[f64; 4]> = items.iter().map(|i| i.shape.bbox()).collect();
    let mut out = BTreeSet::new();
    for (i, j) in Grid::new(&boxes, TOUCH).pairs() {
        let (a, b) = (&items[i], &items[j]);
        let reference = match (&a.owner, &b.owner) {
            (Owner::Pad { .. }, Owner::Pad { .. }) => continue,
            (Owner::Pad { reference, .. }, _) | (_, Owner::Pad { reference, .. }) => reference,
            _ => continue,
        };
        if a.shares_layer(b) && clearance(&a.shape, &b.shape) <= TOUCH {
            out.insert(reference.clone());
        }
    }
    out
}

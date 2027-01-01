//! How long the copper of a net is, the nets that are to have the same length, and the distance
//! within a differential pair.
//!
//! The length of a net is that of all its tracks along their middle, and the way through the board in
//! every via that joins two layers. Pads count for nothing.

use serde::Serialize;

use crate::board::{rules_for, PlacedPad};
use crate::connectivity::TOUCH;
use crate::geom::{point_segment_distance, point_shape_distance};
use crate::model::*;

/// The clearance between copper of two nets: the larger one of their two classes, except within a
/// differential pair, where the gap of the pair counts if it is smaller.
pub fn clearance_between(rules: &DesignRules, a: &str, b: &str) -> f64 {
    let usual = rules_for(rules, a).clearance.max(rules_for(rules, b).clearance);
    pair_gap(rules, a, b).map_or(usual, |gap| usual.min(gap))
}

/// The gap of the differential pair these two nets make, if they do.
pub fn pair_gap(rules: &DesignRules, a: &str, b: &str) -> Option<f64> {
    let is = |p: &DiffPair| !a.is_empty() && !b.is_empty() && a != b && p.nets.iter().any(|n| n == a) && p.nets.iter().any(|n| n == b);
    rules.pairs.iter().find(|p| is(p)).map(|p| p.gap.max(0.0))
}

/// Length of a line through these points.
pub fn along(pts: &[[f64; 2]]) -> f64 {
    pts.windows(2).map(|s| (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1])).sum()
}

/// Distance between the middle of two copper layers, taking them as evenly spread.
pub fn depth(stackup: &Stackup, from: usize, to: usize) -> f64 {
    let last = stackup.copper.len().max(2) - 1;
    stackup.thickness.max(0.0) * from.abs_diff(to) as f64 / last as f64
}

/// What the vias of a net add: from the uppermost to the lowest layer on which a track or pad of the
/// net meets the via.
fn through(board: &Board, pads: &[PlacedPad], via: &Via) -> f64 {
    let (first, last) = (via.from.min(via.to), via.from.max(via.to));
    let r = via.diameter / 2.0;
    let p = [via.x, via.y];
    let mut met: Vec<usize> = board
        .tracks
        .iter()
        .filter(|t| t.net == via.net && t.points().windows(2).any(|s| point_segment_distance(p, s[0], s[1]) <= r + t.width / 2.0 + TOUCH))
        .map(|t| t.layer)
        .collect();
    // A pad on several layers is joined on each of them already.
    met.extend(pads.iter().filter(|q| q.net == via.net && q.first_layer == q.last_layer && q.outlines().iter().any(|s| point_shape_distance(p, s) <= r)).map(|q| q.first_layer));
    met.retain(|l| (first..=last).contains(l));
    match (met.iter().min(), met.iter().max()) {
        (Some(a), Some(b)) => depth(&board.stackup, *a, *b),
        _ => 0.0,
    }
}

/// The length of a net's copper.
pub fn of_net(board: &Board, pads: &[PlacedPad], net: &str) -> f64 {
    let tracks: f64 = board.tracks.iter().filter(|t| t.net == net).map(Track::length).sum();
    tracks + board.vias.iter().filter(|v| v.net == net).map(|v| through(board, pads, v)).sum::<f64>()
}

/// One net of a [`LengthRule`].
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetLength {
    pub net: String,
    pub length: f64,
    /// How much longer than the target it is; negative when it is shorter.
    pub off: f64,
    pub ok: bool,
}

/// A [`LengthRule`] and what the board makes of it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Matched {
    /// The length asked for: as given, else that of the longest net.
    pub target: f64,
    pub tolerance: f64,
    pub nets: Vec<NetLength>,
}

/// Every length rule of the board, in their order.
pub fn matched(board: &Board, pads: &[PlacedPad]) -> Vec<Matched> {
    let one = |rule: &LengthRule| {
        let lengths: Vec<(String, f64)> = rule.nets.iter().map(|n| (n.clone(), of_net(board, pads, n))).collect();
        let target = rule.target.unwrap_or_else(|| lengths.iter().map(|l| l.1).fold(0.0, f64::max));
        let tolerance = rule.tolerance.max(0.0);
        let nets = lengths.into_iter().map(|(net, length)| NetLength { net, length, off: length - target, ok: (length - target).abs() <= tolerance + 1e-4 }).collect();
        Matched { target, tolerance, nets }
    };
    board.rules.lengths.iter().map(one).collect()
}

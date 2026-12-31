//! Comparing boards pad by pad.
#![allow(dead_code)]

use electura_core::board::{placed_pads, PlacedPad};
use electura_core::netlist::netlist;
use electura_core::{PadKind, PadShape, Project};
use std::collections::BTreeMap;

/// The pads of the board of a project, moved so that the outline starts at the origin.
pub fn pads(p: &Project) -> Vec<PlacedPad> {
    let b = p.board.as_ref().expect("a board");
    let corner = if b.outline.is_empty() { [0.0; 4] } else { electura_core::geom::points_box(&b.outline) };
    let mut out = placed_pads(p, &netlist(p));
    for q in &mut out {
        q.x -= corner[0];
        q.y -= corner[1];
    }
    out
}

/// What is different between pads, in words: place, size, turn, hole and layers. `nets`: also
/// whether the same pads are on one net, whatever its name.
pub fn difference(a: &[PlacedPad], b: &[PlacedPad], tol: f64, nets: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut left: BTreeMap<(&str, &str), Vec<&PlacedPad>> = BTreeMap::new();
    for q in b {
        left.entry((&q.reference, &q.number)).or_default().push(q);
    }
    let mut names: BTreeMap<&str, &str> = BTreeMap::new();
    for p in a {
        let list = left.entry((&p.reference, &p.number)).or_default();
        let far = |q: &PlacedPad| (p.x - q.x).hypot(p.y - q.y);
        let Some(i) = (0..list.len()).min_by(|i, j| far(list[*i]).total_cmp(&far(list[*j]))) else {
            out.push(format!("{}.{} is missing", p.reference, p.number));
            continue;
        };
        let q = list.swap_remove(i);
        let turned = (p.rot - q.rot).rem_euclid(180.0);
        let round = |p: &PlacedPad| matches!(p.shape, PadShape::Round | PadShape::Oval) && (p.w - p.h).abs() < tol;
        let quarter = (turned - 90.0).abs() < 0.1;
        let size = |w: f64, h: f64| (p.w - w).abs() < tol && (p.h - h).abs() < tol;
        let same_size = if quarter { size(q.h, q.w) } else { size(q.w, q.h) };
        let same_turn = round(p) || quarter || turned.min(180.0 - turned) < 0.1;
        let hole = |p: &PlacedPad| (p.drill.unwrap_or(0.0), p.slot.unwrap_or(0.0));
        let ((d1, s1), (d2, s2)) = (hole(p), hole(q));
        let same_hole = (d1 - d2).abs() < tol && (s1 - s2).abs() < tol;
        let same_layers = p.kind == q.kind && (p.kind == PadKind::Npth || (p.first_layer, p.last_layer) == (q.first_layer, q.last_layer));
        let free = p.shape == PadShape::Polygon || q.shape == PadShape::Polygon;
        if far(q) > tol || !same_hole || !same_layers || !free && !(same_size && same_turn) {
            out.push(format!("{}.{}: {} vs {}", p.reference, p.number, show(p), show(q)));
        }
        if nets && !(p.net.is_empty() && q.net.is_empty()) {
            let to = *names.entry(&p.net).or_insert(&q.net);
            if to != q.net || p.net.is_empty() != q.net.is_empty() {
                out.push(format!("{}.{}: net '{}' vs '{}'", p.reference, p.number, p.net, q.net));
            }
        }
    }
    // Areas of copper that belong to a pad are pads of the same name in KiCad.
    let free = |q: &PlacedPad| a.iter().any(|p| p.shape == PadShape::Polygon && p.reference == q.reference && (p.number == q.number || q.number.is_empty()));
    out.extend(left.values().flatten().filter(|q| !free(q)).map(|q| format!("{}.{} is new", q.reference, q.number)));
    out
}

fn show(p: &PlacedPad) -> String {
    format!("{:.4},{:.4} {:.3}x{:.3} {:?} @{} {:?}/{:?} {:?} {}..{}", p.x, p.y, p.w, p.h, p.shape, p.rot, p.drill, p.slot, p.kind, p.first_layer, p.last_layer)
}

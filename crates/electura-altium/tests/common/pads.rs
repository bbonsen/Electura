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
/// whether the same pads are on one net, whatever its name: no net is split and none are joined.
pub fn difference(a: &[PlacedPad], b: &[PlacedPad], tol: f64, nets: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut left: BTreeMap<(&str, &str), Vec<&PlacedPad>> = BTreeMap::new();
    // A hole without copper is no pin: what it is called, and how large the copper is that it has
    // not, is each program's own affair.
    fn key(p: &PlacedPad) -> (&str, &str) {
        (&p.reference, if p.kind == PadKind::Npth { "(hole)" } else { &p.number })
    }
    for q in b {
        left.entry(key(q)).or_default().push(q);
    }
    let (one, two) = (shared(a), shared(b));
    let (mut names, mut back): (BTreeMap<&str, &str>, BTreeMap<&str, &str>) = Default::default();
    for p in a {
        let list = left.entry(key(p)).or_default();
        let far = |q: &PlacedPad| (p.x - q.x).hypot(p.y - q.y);
        let near = |i: &usize| far(list[*i]) + if list[*i].kind == p.kind { 0.0 } else { 1e3 };
        let Some(i) = (0..list.len()).min_by(|i, j| near(i).total_cmp(&near(j))) else {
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
        let free = p.shape == PadShape::Polygon || q.shape == PadShape::Polygon || p.kind == PadKind::Npth;
        if far(q) > tol || !same_hole || !same_layers || !free && !(same_size && same_turn) {
            out.push(format!("{}.{}: {} vs {}", p.reference, p.number, show(p), show(q)));
        }
        let (m, n) = (one.get(p.net.as_str()).copied().unwrap_or(""), two.get(q.net.as_str()).copied().unwrap_or(""));
        if nets && (*names.entry(m).or_insert(n) != n || *back.entry(n).or_insert(m) != m || m.is_empty() != n.is_empty()) {
            out.push(format!("{}.{}: net '{}' vs '{}'", p.reference, p.number, p.net, q.net));
        }
    }
    // Areas of copper that belong to a pad are pads of the same name in KiCad.
    let free = |q: &PlacedPad| a.iter().any(|p| p.shape == PadShape::Polygon && p.reference == q.reference && (p.number == q.number || q.number.is_empty()));
    out.extend(left.values().flatten().filter(|q| !free(q)).map(|q| format!("{}.{} is new", q.reference, q.number)));
    out
}

/// The nets that connect something. A pin that is alone has a made-up name in one program, one of its
/// own in another and none in a third.
fn shared(pads: &[PlacedPad]) -> BTreeMap<&str, &str> {
    let mut pins: BTreeMap<&str, std::collections::BTreeSet<(&str, &str)>> = BTreeMap::new();
    for p in pads {
        pins.entry(&p.net).or_default().insert((&p.reference, &p.number));
    }
    pins.into_iter().filter(|(n, p)| !n.is_empty() && p.len() > 1).map(|(n, _)| (n, n)).collect()
}

fn show(p: &PlacedPad) -> String {
    format!("{:.4},{:.4} {:.3}x{:.3} {:?} @{} {:?}/{:?} {:?} {}..{}", p.x, p.y, p.w, p.h, p.shape, p.rot, p.drill, p.slot, p.kind, p.first_layer, p.last_layer)
}

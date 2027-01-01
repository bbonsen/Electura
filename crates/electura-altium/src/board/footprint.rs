//! Footprints. A board keeps what belongs to a component at its place on the board, a library
//! keeps it around the origin; both become the same footprint.

use super::path::{arc_points, dist, r6, thick, turned_box, P};
use super::raw::{self, is_copper, layer, Item, Land, What};
use crate::notes::Notes;
use electura_core::geom::point_in_polygon;
use electura_core::{BoardSide, Fill, Footprint, FootprintGraphic, Graphic, Pad, PadKind, PadShape, Paste};
use std::collections::BTreeMap;

/// Where a component stands, as [`electura_core::BoardComponent`] has it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Place {
    pub at: P,
    /// Clockwise.
    pub rot: f64,
    pub bottom: bool,
}

impl Place {
    /// A place on the board as it is in the footprint.
    pub fn local(&self, p: P) -> P {
        let (dx, dy) = (p[0] - self.at[0], p[1] - self.at[1]);
        let (s, c) = self.rot.to_radians().sin_cos();
        let x = dx * c + dy * s;
        [r6(if self.bottom { -x } else { x }), r6(dy * c - dx * s)]
    }

    /// The clockwise turn in the footprint of what is turned counter-clockwise by `ccw` on the board.
    pub fn local_turn(&self, ccw: f64) -> f64 {
        let t = -ccw - self.rot;
        turn(if self.bottom { -t } else { t })
    }

    /// The layer of something, as it would be with the component on the top side.
    fn layer(&self, l: u8) -> u8 {
        match (self.bottom, l) {
            (true, layer::TOP) => layer::BOTTOM,
            (true, layer::BOTTOM) => layer::TOP,
            (true, 33..=38) => l - 1 + 2 * (l % 2),
            _ => l,
        }
    }
}

/// Degrees from 0 to 360, to a thousandth.
pub fn turn(a: f64) -> f64 {
    let r = (a.rem_euclid(360.0) * 1000.0).round() / 1000.0;
    // Adding zero takes the sign from a zero.
    if r >= 360.0 { 0.0 } else { r + 0.0 }
}

/// The copper of a pad as a polygon around the hole, before the pad is turned.
fn land_outline(l: &Land) -> Vec<P> {
    let (w, h) = (l.w / 2.0, l.h / 2.0);
    let r = match l.shape {
        1 => w.min(h),
        9 => w.min(h) * f64::from(l.radius) / 100.0,
        _ => 0.0,
    };
    let pts: Vec<P> = if l.shape == 3 {
        let c = w.min(h) / 2.0;
        vec![[-w + c, -h], [w - c, -h], [w, -h + c], [w, h - c], [w - c, h], [-w + c, h], [-w, h - c], [-w, -h + c]]
    } else if r > 1e-6 {
        let corner = |x: f64, y: f64, from: f64| arc_points([x, y], r, from, from + 90.0);
        // Counter-clockwise with y up.
        [corner(w - r, -h + r, 0.0), corner(-w + r, -h + r, 90.0), corner(-w + r, h - r, 180.0), corner(w - r, h - r, 270.0)].concat()
    } else {
        vec![[-w, -h], [w, -h], [w, h], [-w, h]]
    };
    super::path::tidy(pts.into_iter().map(|p| [p[0] + l.offset[0], p[1] + l.offset[1]]).collect())
}

/// A pad of the file as a pad of the footprint. `None` when it is on no copper.
pub fn pad(p: &raw::Pad, on: u8, place: &Place, notes: &mut Notes) -> Option<Pad> {
    let on = place.layer(on);
    let through = p.hole > 0.0;
    if !through && !matches!(on, layer::TOP | layer::BOTTOM | layer::MULTI) {
        notes.lost.add("pads on inner or other layers");
        return None;
    }
    let kind = match (through, p.plated) {
        (false, _) => PadKind::Smd,
        (true, true) => PadKind::Through,
        (true, false) => PadKind::Npth,
    };
    // Of a pad that differs from layer to layer, the side with the component counts.
    let seen_from_below = place.bottom != (on == layer::BOTTOM && !through);
    let land = if seen_from_below { p.bottom } else { p.top };
    if through && (p.middle_differs || p.top != p.bottom) {
        notes.simpler.add("pads whose copper differs from layer to layer (all layers got that of the component's side)");
    }
    let same = (land.w - land.h).abs() < 1e-6;
    let mut out = Pad {
        number: p.name.trim().to_string(),
        kind,
        w: r6(land.w),
        h: r6(land.h),
        rot: place.local_turn(p.rot),
        side: if on == layer::BOTTOM && !through { BoardSide::Bottom } else { BoardSide::Top },
        ..Default::default()
    };
    [out.x, out.y] = place.local(p.at);
    let moved = land.offset[0].hypot(land.offset[1]) > 1e-6;
    out.shape = match land.shape {
        _ if moved => PadShape::Polygon,
        1 if same => PadShape::Round,
        1 => PadShape::Oval,
        3 => PadShape::Polygon,
        9 if land.radius > 0 => PadShape::RoundRect,
        _ => PadShape::Rect,
    };
    if out.shape == PadShape::RoundRect {
        out.radius = Some(r6(f64::from(land.radius) / 200.0));
    }
    if out.shape == PadShape::Polygon {
        let side = if place.bottom { -1.0 } else { 1.0 };
        out.polygons = vec![land_outline(&land).into_iter().map(|q| [r6(q[0] * side), q[1]]).collect()];
        out.fit_polygons();
        if moved && !through {
            // The middle of the pad is that of its copper, where there is no hole to say otherwise.
            let (s, c) = p.rot.to_radians().sin_cos();
            let o = land.offset;
            [out.x, out.y] = place.local([p.at[0] + o[0] * c + o[1] * s, p.at[1] + o[1] * c - o[0] * s]);
            for q in out.polygons.iter_mut().flatten() {
                *q = [r6(q[0] - o[0] * side), r6(q[1] - o[1])];
            }
        }
    }
    if through {
        out.drill = Some(r6(p.hole));
        match p.hole_shape {
            2 if p.slot > p.hole + 1e-6 => {
                out.slot = Some(r6(p.slot));
                // A slot runs along the longer side of the pad in Electura.
                let along = (p.slot_rot.rem_euclid(180.0) / 45.0).round() as i64;
                let upright = along == 2;
                if same && upright {
                    out.rot = turn(out.rot + 90.0);
                } else if along % 2 != 0 || (!same && upright != (out.h > out.w)) {
                    notes.simpler.add("slots that do not run along their pad (they do here)");
                }
            }
            1 => notes.simpler.add("square holes (round here)"),
            _ => {}
        }
        if kind == PadKind::Npth {
            out.w = out.w.max(p.hole);
            out.h = out.h.max(p.hole);
        }
    } else {
        out.paste = p.paste.and_then(|e| {
            let (w, h) = (land.w + 2.0 * e, land.h + 2.0 * e);
            if w <= 1e-6 || h <= 1e-6 {
                return Some(Paste::NONE);
            }
            let coverage = (w * h / (land.w * land.h)).min(1.0);
            (coverage < 0.999).then_some(Paste { coverage: (coverage * 1000.0).round() / 1000.0, cols: 1, rows: 1 })
        });
    }
    out.mask_margin = p.mask.filter(|m| m.abs() < 5.0).map(r6);
    Some(out)
}

/// What a layer is called in a footprint; `None` for one that Electura does not draw.
fn drawn_layer(l: u8, names: &BTreeMap<u8, String>) -> Option<&'static str> {
    match l {
        layer::TOP_SILK => Some("silk"),
        layer::BOTTOM_SILK => Some("silk-bottom"),
        layer::FIRST_MECHANICAL..=layer::LAST_MECHANICAL => {
            let name = names.get(&l).map_or(String::new(), |n| n.to_lowercase());
            if name.contains("courtyard") {
                Some("courtyard")
            } else if name.contains("assembly") {
                Some("fab")
            } else {
                None
            }
        }
        _ => None,
    }
}

/// A line, an arc or an area as a drawing; `at` takes its places to where they are drawn.
pub fn drawing(what: &What, at: &dyn Fn(P) -> P, mirrored: bool) -> Option<(Graphic, f64)> {
    let line = |pts: Vec<P>, closed: bool| Graphic::Line { pts: pts.into_iter().map(at).collect(), closed, fill: if closed { Fill::Solid } else { Fill::None }, unit: 0 };
    Some(match what {
        What::Track { a, b, width } => (line(vec![*a, *b], false), *width),
        What::Arc { c, r, from, to, width } => {
            let m = at(*c);
            let sweep = (to - from).rem_euclid(360.0);
            if !(1e-6..=360.0 - 1e-6).contains(&sweep) {
                return Some((Graphic::Circle { cx: m[0], cy: m[1], r: r6(*r), fill: Fill::None, unit: 0 }, *width));
            }
            let angle = |a: f64| {
                let (s, k) = a.to_radians().sin_cos();
                let p = at([c[0] + 100.0 * k, c[1] - 100.0 * s]);
                turn((p[1] - m[1]).atan2(p[0] - m[0]).to_degrees())
            };
            // Counter-clockwise with y up is the way of falling angles here, unless it is mirrored.
            let a1 = if mirrored { angle(*from) } else { angle(*to) };
            (Graphic::Arc { cx: m[0], cy: m[1], r: r6(*r), a1, a2: ((a1 + sweep) * 1000.0).round() / 1000.0, unit: 0 }, *width)
        }
        What::Fill { a, b, rot } => (line(turned_box(*a, *b, *rot), true), 0.0),
        What::Region(r) if r.outline.len() >= 3 => (line(r.outline.clone(), true), 0.0),
        _ => return None,
    })
}

/// On the back of the board a text is mirrored about the place it stands on, so that it starts
/// at the other side of it.
pub fn seen_from_behind(mut g: Graphic) -> Graphic {
    if let Graphic::Text { anchor, .. } = &mut g {
        *anchor = match anchor.as_str() {
            "start" => "end".into(),
            "end" => "start".into(),
            _ => return g,
        };
    }
    g
}

/// Width of a letter in Electura, in parts of its height; in Altium's letters of lines it is 0.8.
const LETTER: f64 = 0.93;

/// Size of the letters of a text here, and how wide and high it is in Altium. The height of a font
/// is that of a whole line, and its letters are narrower: the text gets the size at which it is as
/// wide as in Altium.
fn letters(t: &raw::Text, longest: usize) -> (f64, [f64; 2]) {
    let n = longest as f64;
    if !t.font || longest == 0 {
        return (t.height, [n * t.height * 0.8, t.height]);
    }
    let seen = t.extent.filter(|e| e[0] > 0.0 && e[1] > 0.0 && e[0] < 2.0 * t.height * longest as f64 && e[1] < 2.0 * t.height);
    match seen {
        Some([w, h]) => ((w / (n * LETTER)).clamp(t.height * 0.2, t.height), [w, h]),
        None => (t.height * 0.6, [n * t.height * 0.6 * LETTER, t.height]),
    }
}

/// A text as a drawing.
pub fn text(t: &raw::Text, at: &dyn Fn(P) -> P, notes: &mut Notes) -> Vec<Graphic> {
    let (s, c) = t.rot.to_radians().sin_cos();
    let lines: Vec<&str> = t.text.lines().filter(|l| !l.trim().is_empty()).collect();
    let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let (size, [width, high]) = letters(t, longest);
    if t.font {
        notes.simpler.add("texts in a font of the computer (letters of lines here, as wide)");
    }
    // It starts at the lower left corner; texts here stand on the middle of their height.
    let up = [-s * high / 2.0, -c * high / 2.0];
    let turned = (t.rot.rem_euclid(180.0) - 90.0).abs() < 89.0;
    if turned && !lines.is_empty() {
        notes.simpler.add("turned texts on the board");
    }
    let side = if t.mirrored { -1.0 } else { 1.0 };
    // What is not drawn along the x axis is put with its middle where the middle of the text is.
    let half = [c * width / 2.0 * side, -s * width / 2.0 * side];
    let place = if turned { at([t.at[0] + up[0] + half[0], t.at[1] + up[1] + half[1]]) } else { at([t.at[0] + up[0], t.at[1] + up[1]]) };
    let far = at([t.at[0] + up[0] + half[0] * 2.0, t.at[1] + up[1] + half[1] * 2.0]);
    let anchor = if turned { "middle" } else if far[0] >= place[0] { "start" } else { "end" };
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| Graphic::Text { x: r6(place[0]), y: r6(place[1] + i as f64 * size * 1.5), text: l.trim_end().to_string(), size: r6(size), anchor: anchor.into(), unit: 0 })
        .collect()
}

/// Copper of a component that is not in its pads, to be put on the board itself.
pub struct Made {
    pub footprint: Footprint,
    pub loose: Vec<Item>,
}

/// Make a footprint of the items of a component.
pub fn footprint(id: String, name: &str, items: &[&Item], place: &Place, names: &BTreeMap<u8, String>, notes: &mut Notes) -> Made {
    let mut out = Footprint { id, name: name.to_string(), ..Default::default() };
    let mut loose = Vec::new();
    let at = |p: P| place.local(p);
    // The pads first: areas of copper may belong to them.
    let mut nets: Vec<(Option<usize>, u8)> = Vec::new();
    for i in items {
        if let What::Pad(p) = &i.what {
            if let Some(pad) = pad(p, i.layer, place, notes) {
                out.pads.push(pad);
                nets.push((i.net, i.layer));
            }
        }
    }
    for i in items {
        let on = place.layer(i.layer);
        match &i.what {
            What::Pad(_) | What::Body | What::Other => {}
            What::Region(r) if is_copper(i.layer) && !i.keepout && r.kind == 0 && !r.board_cutout => {
                let poly: Vec<P> = r.outline.iter().map(|p| at(*p)).collect();
                let owner = out.pads.iter().zip(&nets).position(|(p, n)| {
                    n.0 == i.net && (n.1 == i.layer || n.1 == layer::MULTI) && r.holes.is_empty() && (point_in_polygon([p.x, p.y], &poly) || meets(p, &poly))
                });
                match owner {
                    Some(n) => join(&mut out.pads[n], &poly),
                    None => loose.push((*i).clone()),
                }
            }
            _ if is_copper(i.layer) || i.keepout || i.layer == layer::KEEPOUT || i.layer == layer::MULTI => loose.push((*i).clone()),
            What::Via { .. } => loose.push((*i).clone()),
            What::Text(t) => {
                if t.is_designator || t.is_comment || t.text.starts_with('.') {
                    continue;
                }
                match drawn_layer(on, names) {
                    Some(l) => out.graphics.extend(text(t, &at, notes).into_iter().map(|g| FootprintGraphic::new(l, g))),
                    None => notes.lost.add("texts of footprints on mechanical and other layers"),
                }
            }
            What::Region(r) if r.board_cutout => loose.push((*i).clone()),
            what => match (drawn_layer(on, names), drawing(what, &at, place.bottom)) {
                (Some(l), Some((g, width))) => {
                    let mut g = FootprintGraphic::new(l, g);
                    g.width = (width > 0.0).then(|| r6(width));
                    out.graphics.push(g);
                }
                (None, _) if matches!(on, 35..=38) => notes.lost.add("openings of solder mask and paste drawn by hand"),
                _ => notes.lost.add("lines and areas of footprints on mechanical and other layers"),
            },
        }
    }
    Made { footprint: out, loose }
}

/// In a library the vias of a footprint are pads: of the one they are in, or without a number.
pub fn vias_to_pads(made: &mut Made) {
    let lands = made.footprint.pads.len();
    for i in std::mem::take(&mut made.loose) {
        match i.what {
            What::Via { at, diameter, hole, layers: [layer::TOP, layer::BOTTOM], .. } if hole > 0.0 && diameter > hole => {
                let [x, y] = [r6(at[0]), r6(at[1])];
                let inside = |p: &&Pad| {
                    let [x1, y1, x2, y2] = p.extent();
                    (x1..=x2).contains(&x) && (y1..=y2).contains(&y)
                };
                let number = made.footprint.pads[..lands].iter().find(inside).map(|p| p.number.clone()).unwrap_or_default();
                let d = r6(diameter);
                made.footprint.pads.push(Pad { number, kind: PadKind::Through, shape: PadShape::Round, x, y, w: d, h: d, drill: Some(r6(hole)), ..Default::default() });
            }
            _ => made.loose.push(i),
        }
    }
}

/// Whether a corner of an area lies on a pad.
fn meets(p: &Pad, poly: &[P]) -> bool {
    // Areas often begin right at the edge.
    const NEAR: f64 = 1e-3;
    let [x1, y1, x2, y2] = p.extent();
    poly.iter().any(|q| q[0] > x1 - NEAR && q[0] < x2 + NEAR && q[1] > y1 - NEAR && q[1] < y2 + NEAR)
}

/// Add an area to the copper of a pad.
fn join(p: &mut Pad, poly: &[P]) {
    if p.shape != PadShape::Polygon {
        let land = Land { w: p.w, h: p.h, shape: match p.shape { PadShape::Round | PadShape::Oval => 1, PadShape::RoundRect => 9, _ => 2 }, radius: (p.radius.unwrap_or(0.0) * 200.0).round() as u8, offset: [0.0; 2] };
        p.polygons = vec![land_outline(&land)];
        p.shape = PadShape::Polygon;
        p.radius = None;
    }
    let (s, c) = (-p.rot).to_radians().sin_cos();
    p.polygons.push(poly.iter().map(|q| {
        let (x, y) = (q[0] - p.x, q[1] - p.y);
        [r6(x * c - y * s), r6(x * s + y * c)]
    }).collect());
    p.fit_polygons();
}

/// Whether two footprints are the same but for what turning them back has rounded.
pub fn same(a: &Footprint, b: &Footprint) -> bool {
    const NEAR: f64 = 2e-3;
    let near = |a: f64, b: f64| (a - b).abs() < NEAR;
    let near_opt = |a: Option<f64>, b: Option<f64>| near(a.unwrap_or(-1.0), b.unwrap_or(-1.0));
    let pts = |a: &[P], b: &[P]| a.len() == b.len() && a.iter().zip(b).all(|(p, q)| dist(*p, *q) < NEAR);
    let pad = |a: &Pad, b: &Pad| {
        let turned = (a.rot - b.rot).rem_euclid(180.0);
        a.number == b.number
            && (a.shape, a.kind, a.side) == (b.shape, b.kind, b.side)
            && near(a.x, b.x)
            && near(a.y, b.y)
            && near(a.w, b.w)
            && near(a.h, b.h)
            && (a.shape == PadShape::Round || turned.min(180.0 - turned) < 0.1)
            && near_opt(a.drill, b.drill)
            && near_opt(a.slot, b.slot)
            && near_opt(a.radius, b.radius)
            && near_opt(a.mask_margin, b.mask_margin)
            && a.paste == b.paste
            && a.polygons.len() == b.polygons.len()
            && a.polygons.iter().zip(&b.polygons).all(|(p, q)| pts(p, q))
    };
    let shape = |a: &FootprintGraphic, b: &FootprintGraphic| {
        a.layer == b.layer
            && match (&a.shape, &b.shape) {
                (Graphic::Line { pts: p, closed: c, .. }, Graphic::Line { pts: q, closed: d, .. }) => c == d && pts(p, q),
                (Graphic::Circle { cx, cy, r, .. }, Graphic::Circle { cx: x, cy: y, r: s, .. }) => near(*cx, *x) && near(*cy, *y) && near(*r, *s),
                (Graphic::Arc { cx, cy, r, a1, a2, .. }, Graphic::Arc { cx: x, cy: y, r: s, a1: b1, a2: b2, .. }) => {
                    let d = (a1 - b1).rem_euclid(360.0);
                    near(*cx, *x) && near(*cy, *y) && near(*r, *s) && d.min(360.0 - d) < 0.1 && (a2 - a1 - b2 + b1).abs() < 0.1
                }
                // A text is upright on the board whichever way the component is turned.
                (Graphic::Text { text: t, .. }, Graphic::Text { text: u, .. }) => t == u,
                _ => false,
            }
    };
    a.pads.len() == b.pads.len() && a.graphics.len() == b.graphics.len() && a.pads.iter().zip(&b.pads).all(|(p, q)| pad(p, q)) && a.graphics.iter().zip(&b.graphics).all(|(p, q)| shape(p, q))
}

/// The outline of a line or an arc of copper, for areas that keep other things out.
pub fn outlines(what: &What) -> Vec<Vec<P>> {
    match what {
        What::Track { a, b, width } => vec![thick(*a, *b, *width)],
        What::Arc { c, r, from, to, width } => {
            let pts = arc_points(*c, *r, *from, *to);
            // Few pieces are enough for an area that is only kept clear.
            let step = pts.len().div_ceil(16).max(1);
            let mut few: Vec<P> = pts.iter().copied().step_by(step).collect();
            few.push(pts[pts.len() - 1]);
            few.windows(2).filter(|w| dist(w[0], w[1]) > 1e-6).map(|w| thick(w[0], w[1], *width)).collect()
        }
        What::Fill { a, b, rot } => vec![turned_box(*a, *b, *rot)],
        What::Region(r) => vec![r.outline.clone()],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_on_the_back_runs_to_the_left_from_its_start() {
        let t = raw::Text { at: [10.0, 0.0], height: 1.0, mirrored: true, text: "AB".into(), ..Default::default() };
        let g = text(&t, &|p| p, &mut Notes::default()).remove(0);
        // From 10 to the left: it ends at 10 as one looks through the board, and starts there from behind.
        assert!(matches!(&g, Graphic::Text { x, anchor, .. } if *x == 10.0 && anchor == "end"));
        assert!(matches!(seen_from_behind(g), Graphic::Text { anchor, .. } if anchor == "start"));
    }

    #[test]
    fn a_text_in_a_font_is_as_wide_as_in_altium() {
        let t = |font, extent| raw::Text { height: 4.0, font, extent, ..Default::default() };
        assert_eq!(letters(&t(false, Some([7.2, 2.1])), 6).0, 4.0);
        let (size, drawn) = letters(&t(true, Some([7.2, 2.1])), 6);
        assert!((size * LETTER * 6.0 - 7.2).abs() < 1e-9 && drawn == [7.2, 2.1]);
        // Nothing of use in the file.
        for extent in [None, Some([-1.0, 900.0])] {
            assert!((letters(&t(true, extent), 6).0 - 2.4).abs() < 1e-9);
        }
    }
}

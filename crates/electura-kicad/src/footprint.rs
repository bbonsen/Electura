//! KiCad footprints (`.kicad_mod`) → Electura [`Footprint`]s.
//!
//! Footprint coordinates are millimetres with y down in both programs, so positions are taken
//! over unchanged (rounded to 0.1 µm). KiCad measures angles counter-clockwise, Electura
//! clockwise: pad rotations change sign.
//!
//! Converted: copper pads (SMD, through-hole, non-plated holes; round, rectangular, oval,
//! rounded-rectangle and custom shapes, round and slotted drills), their solder paste (as a
//! coverage and a grid of windows) and solder mask margin, and the silkscreen, fabrication,
//! courtyard and board-edge drawings of the front side with their line widths. Not converted:
//! texts, 3D models, zones and drawings on other layers. Trapezoid pads and chamfered corners
//! become plain rectangles.

use crate::symbols::arc_through;
use crate::board::export::{graphic_nodes, pad_nodes, text_property, Placement};
use crate::util::{atom, node, norm_deg, nums, string, uuid_from};
use electura_core::board::footprint_box;
use electura_core::geom::{margin_inside, signed_area2};
use electura_core::board::Shape;
use electura_core::sexpr::{self, Sexpr};
use electura_core::{BoardSide, Fill, Footprint, FootprintGraphic, Graphic, Pad, PadKind, PadShape, Paste};

/// Round to 0.1 µm and normalise `-0.0`.
fn r4(v: f64) -> f64 {
    let r = (v * 10_000.0).round() / 10_000.0;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// How a footprint node is to be read: as a library footprint, or as one placed on a board.
///
/// A footprint in a board file keeps its drawings and pad positions in its own, unrotated frame,
/// but pad angles include the footprint's rotation, and a footprint on the back of the board is
/// stored flipped: y negated, the front and back layers swapped, pad angles negated. [`convert`]
/// undoes both, so the result is the footprint as it is in a library (seen on the top side).
#[derive(Clone, Copy)]
pub(crate) struct Frame {
    /// Rotation of the footprint on the board, degrees counter-clockwise (KiCad's `at` angle).
    pub angle: f64,
    /// The footprint is on the back of the board.
    pub back: bool,
    /// Rounding applied to every length and angle.
    pub round: fn(f64) -> f64,
}

impl Frame {
    /// A footprint as it is stored in a `.kicad_mod` file.
    pub(crate) const LIBRARY: Frame = Frame { angle: 0.0, back: false, round: r4 };
}

/// Parse a `.kicad_mod` footprint. `lib_name` is the library nickname (the `.pretty` folder
/// name without its extension); the id becomes `kicad:<lib_name>:<footprint name>`.
pub fn import_footprint(text: &str, lib_name: &str) -> Result<Footprint, String> {
    let root = sexpr::parse(text).map_err(|e| format!("footprint in '{lib_name}': {e}"))?;
    // KiCad 5 called the top-level node `module`.
    if !matches!(root.tag(), Some("footprint") | Some("module")) {
        return Err(format!(
            "footprint in '{lib_name}': not a KiCad footprint (expected '(footprint …', found '({} …')",
            root.tag().unwrap_or("?")
        ));
    }
    let name = root.arg_text(0).ok_or_else(|| format!("footprint in '{lib_name}': the footprint has no name"))?;
    // Inside a board file the name carries the library nickname.
    let short = name.rsplit(':').next().unwrap_or(name);
    Ok(convert(&root, format!("kicad:{lib_name}:{short}"), short.to_string(), &Frame::LIBRARY))
}

/// Convert a `(footprint …)` node, from a library or from a board, to a footprint with the given
/// id and name. See [`Frame`] for what is undone for a footprint taken from a board.
pub(crate) fn convert(root: &Sexpr, id: String, name: String, frame: &Frame) -> Footprint {
    let mut fp = Footprint { id, name, description: root.child_text("descr").unwrap_or("").trim().to_string(), ..Default::default() };
    // Paste openings that are pads of their own in KiCad: `[x, y, w, h]`, and the side.
    let mut windows: Vec<([f64; 4], BoardSide)> = Vec::new();
    for item in root.args() {
        match item.tag() {
            Some("pad") => match pad(item, frame) {
                Some(p) => fp.pads.push(p),
                None => windows.extend(paste_window(item, frame)),
            },
            Some("fp_line") | Some("fp_rect") | Some("fp_circle") | Some("fp_arc") | Some("fp_poly") => {
                if let Some(layer) = graphic_layer(item, frame.back) {
                    if let Some(shape) = graphic(item, frame.round) {
                        let shape = if frame.back { mirror_y(shape, frame.round) } else { shape };
                        fp.graphics.push(FootprintGraphic { width: line_width(item, layer, frame.round), ..FootprintGraphic::new(layer, shape) });
                    }
                }
            }
            _ => {}
        }
    }
    for pad in fp.pads.iter_mut().filter(|p| p.kind == PadKind::Smd && p.paste == Some(Paste::NONE)) {
        pad.paste = Some(paste_from_windows(pad, &windows));
    }
    fp
}

/// The width of a drawing's line when it is not the usual one of its layer.
fn line_width(item: &Sexpr, layer: &str, round: fn(f64) -> f64) -> Option<f64> {
    let width = item.child("stroke").and_then(|s| s.child_f64("width")).or_else(|| item.child_f64("width"))?;
    (width > 0.0 && (width - FootprintGraphic::default_width(layer)).abs() > 1e-6).then(|| round(width))
}

/// A pad without copper that only opens the paste stencil, in footprint coordinates.
fn paste_window(item: &Sexpr, frame: &Frame) -> Option<([f64; 4], BoardSide)> {
    let on = layers(item);
    let (own, other) = if frame.back { ("B.Paste", "F.Paste") } else { ("F.Paste", "B.Paste") };
    let side = if on.contains(&own) {
        BoardSide::Top
    } else if on.contains(&other) {
        BoardSide::Bottom
    } else {
        return None;
    };
    let (at, size) = (item.child("at")?, item.child("size")?);
    let y = at.arg_f64(1)?;
    let (mut w, mut h) = (size.arg_f64(0)?, size.arg_f64(1)?);
    if (((at.arg_f64(2).unwrap_or(0.0) - frame.angle) / 90.0).round() as i64).rem_euclid(2) == 1 {
        std::mem::swap(&mut w, &mut h);
    }
    Some(([at.arg_f64(0)?, if frame.back { -y } else { y }, w, h], side))
}

/// Paste of a pad whose own paste is switched off, from the separate openings that lie on it.
fn paste_from_windows(pad: &Pad, windows: &[([f64; 4], BoardSide)]) -> Paste {
    let e = pad.extent();
    let on: Vec<[f64; 4]> = windows.iter().filter(|(w, side)| *side == pad.side && w[0] > e[0] && w[0] < e[2] && w[1] > e[1] && w[1] < e[3]).map(|(w, _)| *w).collect();
    let area = pad.w * pad.h;
    if on.is_empty() || area <= 0.0 {
        return Paste::NONE;
    }
    if pad.shape == PadShape::Polygon {
        return Paste { coverage: 1.0, cols: 1, rows: 1 };
    }
    let distinct = |axis: usize| {
        let mut v: Vec<f64> = on.iter().map(|w| w[axis]).collect();
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        v.len() as u32
    };
    let (mut cols, mut rows) = (distinct(0), distinct(1));
    if (cols * rows) as usize != on.len() {
        // Not a plain grid: as many windows in a square one.
        cols = (on.len() as f64).sqrt().round().max(1.0) as u32;
        rows = (on.len() as u32).div_ceil(cols);
    }
    if ((pad.rot / 90.0).round() as i64).rem_euclid(2) == 1 {
        std::mem::swap(&mut cols, &mut rows);
    }
    let coverage = on.iter().map(|w| w[2] * w[3]).sum::<f64>() / area;
    Paste { coverage: ((coverage * 1000.0).round() / 1000.0).clamp(0.0, 1.0), cols, rows }
}

/// Write a footprint as a `.kicad_mod` file (KiCad 8 and later).
pub fn export_footprint(fp: &Footprint) -> String {
    let name = fp.id.strip_prefix("kicad:").unwrap_or(&fp.id).rsplit(':').next().filter(|n| !n.is_empty()).unwrap_or(&fp.name);
    let place = Placement { back: false, angle: 0.0 };
    let uuid = |what: String| node("uuid", vec![string(&uuid_from(&format!("{}|{what}", fp.id)))]);
    let mut items = vec![
        string(name),
        nums("version", &[20_240_108.0]),
        node("generator", vec![string("electura")]),
        node("generator_version", vec![string("8.0")]),
        node("layer", vec![string("F.Cu")]),
    ];
    if !fp.description.is_empty() {
        items.push(node("descr", vec![string(&fp.description)]));
    }
    let extent = footprint_box(fp).unwrap_or([-1.0, -1.0, 1.0, 1.0]);
    items.push(text_property("Reference", "REF**", &place, extent[1] - 1.2, "F.SilkS", uuid("Reference".into())));
    items.push(text_property("Value", name, &place, extent[3] + 1.2, "F.Fab", uuid("Value".into())));
    if fp.pads.iter().any(|p| p.kind == PadKind::Through) {
        items.push(node("attr", vec![atom("through_hole")]));
    } else if fp.pads.iter().any(|p| p.kind == PadKind::Smd) {
        items.push(node("attr", vec![atom("smd")]));
    }
    for (i, g) in fp.graphics.iter().enumerate() {
        items.extend(graphic_nodes(g, &place, |part: usize| uuid(format!("g{i}|{part}"))));
    }
    for (i, pad) in fp.pads.iter().enumerate() {
        items.extend(pad_nodes(pad, &place, None, |part: usize| uuid(format!("pad{i}|{part}"))));
    }
    sexpr::to_string(&node("footprint", items))
}

/// A drawing mirrored top to bottom (y negated), which is how KiCad stores a flipped footprint.
fn mirror_y(shape: Graphic, r4: fn(f64) -> f64) -> Graphic {
    match shape {
        Graphic::Line { pts, closed, fill, unit } => {
            Graphic::Line { pts: pts.into_iter().map(|p| [p[0], r4(-p[1])]).collect(), closed, fill, unit }
        }
        Graphic::Rect { x, y, w, h, fill, unit } => Graphic::Rect { x, y: r4(-(y + h)), w, h, fill, unit },
        Graphic::Circle { cx, cy, r, fill, unit } => Graphic::Circle { cx, cy: r4(-cy), r, fill, unit },
        Graphic::Arc { cx, cy, r, a1, a2, unit } => {
            // Angles change sign, so the arc that ran from a1 to a2 now runs from -a2 to -a1.
            let start = r4(norm_deg(-a2));
            Graphic::Arc { cx, cy: r4(-cy), r, a1: start, a2: r4(start + (a2 - a1)), unit }
        }
        Graphic::Text { x, y, text, size, anchor, unit } => Graphic::Text { x, y: r4(-y), text, size, anchor, unit },
    }
}

fn xy(parent: &Sexpr, tag: &str) -> Option<(f64, f64)> {
    let n = parent.child(tag)?;
    Some((n.arg_f64(0)?, n.arg_f64(1)?))
}

/// Layer names of `(layer "F.SilkS")` or `(layers "F.Cu" "F.Mask")`.
fn layers(item: &Sexpr) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for tag in ["layer", "layers"] {
        if let Some(n) = item.child(tag) {
            out.extend(n.args().iter().filter_map(|a| a.text()));
        }
    }
    out
}

/// The Electura layer a footprint drawing belongs to, or `None` for layers that are not kept:
/// the front layers of a footprint on the front, the back layers of one that is flipped.
fn graphic_layer(item: &Sexpr, back: bool) -> Option<&'static str> {
    layers(item).into_iter().find_map(|l| match (l, back) {
        ("F.SilkS" | "F.Silkscreen", false) | ("B.SilkS" | "B.Silkscreen", true) => Some("silk"),
        ("F.Fab", false) | ("B.Fab", true) => Some("fab"),
        ("F.CrtYd" | "F.Courtyard", false) | ("B.CrtYd" | "B.Courtyard", true) => Some("courtyard"),
        ("Edge.Cuts", _) => Some("edge"),
        _ => None,
    })
}

fn is_filled(item: &Sexpr) -> Fill {
    let fill = item.child("fill");
    let value = fill.and_then(|f| f.arg_text(0)).or_else(|| fill.and_then(|f| f.child_text("type")));
    match value {
        Some("yes") | Some("solid") => Fill::Solid,
        _ => Fill::None,
    }
}

fn graphic(item: &Sexpr, r4: fn(f64) -> f64) -> Option<Graphic> {
    match item.tag()? {
        "fp_line" => {
            let (s, e) = (xy(item, "start")?, xy(item, "end")?);
            Some(Graphic::Line { pts: vec![[r4(s.0), r4(s.1)], [r4(e.0), r4(e.1)]], closed: false, fill: Fill::None, unit: 0 })
        }
        "fp_rect" => {
            let (s, e) = (xy(item, "start")?, xy(item, "end")?);
            let (x0, y0) = (s.0.min(e.0), s.1.min(e.1));
            Some(Graphic::Rect {
                x: r4(x0),
                y: r4(y0),
                w: r4((s.0 - e.0).abs()),
                h: r4((s.1 - e.1).abs()),
                fill: is_filled(item),
                unit: 0,
            })
        }
        "fp_circle" => {
            // `end` is a point on the circle.
            let (c, e) = (xy(item, "center")?, xy(item, "end")?);
            Some(Graphic::Circle { cx: r4(c.0), cy: r4(c.1), r: r4((e.0 - c.0).hypot(e.1 - c.1)), fill: is_filled(item), unit: 0 })
        }
        "fp_arc" => {
            let (s, e) = (xy(item, "start")?, xy(item, "end")?);
            let (cx, cy, r, a1, a2) = if let Some(m) = xy(item, "mid") {
                let g = arc_through(s, m, e)?;
                (g.cx, g.cy, g.r, g.a1, g.a2)
            } else {
                // KiCad 5: `start` is the centre, `end` the first point, `angle` the sweep
                // (positive = clockwise on screen, which is increasing angle with y down).
                let sweep = item.child_f64("angle")?;
                let from = (e.1 - s.1).atan2(e.0 - s.0).to_degrees();
                let (lo, hi) = if sweep >= 0.0 { (from, from + sweep) } else { (from + sweep, from) };
                let a1 = norm_deg(lo);
                (s.0, s.1, (e.0 - s.0).hypot(e.1 - s.1), a1, a1 + (hi - lo))
            };
            Some(Graphic::Arc { cx: r4(cx), cy: r4(cy), r: r4(r), a1: r4(a1), a2: r4(a2), unit: 0 })
        }
        "fp_poly" => {
            let pts: Vec<[f64; 2]> = item
                .child("pts")?
                .children("xy")
                .filter_map(|p| Some([r4(p.arg_f64(0)?), r4(p.arg_f64(1)?)]))
                .collect();
            if pts.len() < 2 {
                return None;
            }
            Some(Graphic::Line { pts, closed: true, fill: is_filled(item), unit: 0 })
        }
        _ => None,
    }
}

/// Convert a pad. Returns `None` for pads without copper (paste or mask apertures).
fn pad(item: &Sexpr, frame: &Frame) -> Option<Pad> {
    let r4 = frame.round;
    let kind = match item.arg_text(1)? {
        "thru_hole" => PadKind::Through,
        "np_thru_hole" => PadKind::Npth,
        // `smd`, and `connect` (an SMD pad without paste, e.g. an edge connector finger).
        _ => PadKind::Smd,
    };
    let pad_layers = layers(item);
    let on = |name: &str| pad_layers.contains(&name);
    let front = on("F.Cu") || on("*.Cu") || on("F&B.Cu");
    let back = on("B.Cu") || on("*.Cu") || on("F&B.Cu");
    if kind == PadKind::Smd && !front && !back {
        return None;
    }
    let at = item.child("at")?;
    let (x, y) = (at.arg_f64(0)?, at.arg_f64(1)?);
    // The pad's angle within the footprint.
    let angle = at.arg_f64(2).unwrap_or(0.0) - frame.angle;
    let size = item.child("size")?;
    let (w, h) = (size.arg_f64(0)?, size.arg_f64(1).unwrap_or(size.arg_f64(0)?));

    let mut radius = None;
    let mut polygons = Vec::new();
    let shape = match item.arg_text(2).unwrap_or("rect") {
        "circle" => PadShape::Round,
        "oval" => PadShape::Oval,
        "roundrect" => {
            radius = Some(r4(item.child_f64("roundrect_rratio").unwrap_or(0.25)));
            PadShape::RoundRect
        }
        "custom" => {
            polygons = custom_outlines(item, w, h);
            for p in polygons.iter_mut().flatten() {
                *p = [r4(p[0]), r4(if frame.back { -p[1] } else { p[1] })];
            }
            if polygons.is_empty() {
                PadShape::Rect
            } else {
                PadShape::Polygon
            }
        }
        // `rect`, `trapezoid` and anything newer: the bounding rectangle.
        _ => PadShape::Rect,
    };

    // (drill d), (drill oval dx dy), each optionally followed by (offset x y).
    let (mut drill, mut slot) = (None, None);
    if let Some(d) = item.child("drill") {
        let numbers: Vec<f64> = d.args().iter().filter_map(|a| a.as_f64()).collect();
        match numbers.as_slice() {
            [a, b] if (a - b).abs() > 1e-9 => {
                drill = Some(r4(a.min(*b)));
                slot = Some(r4(a.max(*b)));
            }
            [a, ..] if *a > 0.0 => drill = Some(r4(*a)),
            _ => {}
        }
    }
    // A flipped footprint: y and the pad angle are negated, and its own side is the back.
    let (y, rot, own_side) = if frame.back { (-y, angle, back) } else { (y, -angle, front) };
    let side = if own_side || kind != PadKind::Smd { BoardSide::Top } else { BoardSide::Bottom };
    let mut pad = Pad {
        number: item.arg_text(0).unwrap_or("").to_string(),
        shape,
        kind,
        x: r4(x),
        y: r4(y),
        w: r4(w),
        h: r4(h),
        rot: r4(norm_deg(rot)),
        drill,
        slot,
        radius,
        side,
        polygons,
        paste: None,
        mask_margin: item.child_f64("solder_mask_margin").filter(|m| *m != 0.0).map(r4),
    };
    if shape == PadShape::Polygon {
        pad.fit_polygons();
        (pad.w, pad.h) = (r4(pad.w), r4(pad.h));
    }
    if kind == PadKind::Smd {
        let paste = if (side == BoardSide::Bottom) != frame.back { "B.Paste" } else { "F.Paste" };
        if !on(paste) && !on("*.Paste") && !on("F&B.Paste") {
            pad.paste = Some(Paste::NONE);
        } else if shape != PadShape::Polygon {
            // KiCad moves each edge of the opening by the margin plus the ratio times the size.
            let (margin, ratio) = (item.child_f64("solder_paste_margin").unwrap_or(0.0), item.child_f64("solder_paste_margin_ratio").unwrap_or(0.0));
            if (margin != 0.0 || ratio != 0.0) && w > 0.0 && h > 0.0 {
                let open = |v: f64| (v + 2.0 * (margin + ratio * v)).max(0.0);
                let coverage = (open(w) * open(h) / (w * h)).min(1.0);
                pad.paste = Some(Paste { coverage: (coverage * 1000.0).round() / 1000.0, cols: 1, rows: 1 });
            }
        }
    }
    Some(pad)
}

/// The outlines of a custom pad in the pad's own frame: its primitives, and its anchor pad
/// (`w` x `h` around the origin) unless that lies inside one of them.
fn custom_outlines(item: &Sexpr, w: f64, h: f64) -> Vec<Vec<[f64; 2]>> {
    let mut out: Vec<Vec<[f64; 2]>> = Vec::new();
    for p in item.child("primitives").map(|p| p.args()).unwrap_or_default() {
        let half = p.child_f64("width").unwrap_or(0.0) / 2.0;
        match p.tag() {
            Some("gr_poly") => {
                let pts: Vec<[f64; 2]> =
                    p.child("pts").map(|pts| pts.children("xy").filter_map(|q| Some([q.arg_f64(0)?, q.arg_f64(1)?])).collect()).unwrap_or_default();
                if pts.len() >= 3 {
                    out.push(grown(pts, half));
                }
            }
            Some("gr_rect") => {
                if let (Some(a), Some(b)) = (xy(p, "start"), xy(p, "end")) {
                    let (x0, x1, y0, y1) = (a.0.min(b.0) - half, a.0.max(b.0) + half, a.1.min(b.1) - half, a.1.max(b.1) + half);
                    out.push(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
                }
            }
            Some("gr_circle") => {
                if let (Some(c), Some(e)) = (xy(p, "center"), xy(p, "end")) {
                    out.push(circle((c.0, c.1), (e.0 - c.0).hypot(e.1 - c.1) + half));
                }
            }
            Some("gr_line") => {
                if let (Some(a), Some(b)) = (xy(p, "start"), xy(p, "end")) {
                    out.extend(stroke_outline(a, b, half));
                }
            }
            Some("gr_arc") => {
                if let (Some(a), Some(m), Some(b)) = (xy(p, "start"), xy(p, "mid"), xy(p, "end")) {
                    if let Some(g) = arc_through(a, m, b) {
                        let steps = (((g.a2 - g.a1).abs() / 15.0).ceil() as usize).max(1);
                        let at = |i: usize| {
                            let t = (g.a1 + (g.a2 - g.a1) * i as f64 / steps as f64).to_radians();
                            (g.cx + g.r * t.cos(), g.cy + g.r * t.sin())
                        };
                        out.extend((0..steps).filter_map(|i| stroke_outline(at(i), at(i + 1), half)));
                    }
                }
            }
            _ => {}
        }
    }
    let round = item.child("options").and_then(|o| o.child_text("anchor")) == Some("circle");
    let anchor = if round { Shape::circle(0.0, 0.0, w / 2.0) } else { Shape { pts: vec![[-w / 2.0, -h / 2.0], [w / 2.0, -h / 2.0], [w / 2.0, h / 2.0], [-w / 2.0, h / 2.0]], r: 0.0 } };
    if w > 0.0 && !out.iter().any(|poly| margin_inside(&anchor, poly) >= -1e-3) {
        out.push(if round { circle((0.0, 0.0), w / 2.0) } else { anchor.pts });
    }
    out
}

fn circle(c: (f64, f64), r: f64) -> Vec<[f64; 2]> {
    (0..32).map(|i| (i as f64 * std::f64::consts::PI / 16.0).sin_cos()).map(|(s, k)| [c.0 + r * k, c.1 + r * s]).collect()
}

/// The outline of a line drawn with a round pen.
fn stroke_outline(a: (f64, f64), b: (f64, f64), half: f64) -> Option<Vec<[f64; 2]>> {
    if half <= 0.0 {
        return None;
    }
    let dir = (b.1 - a.1).atan2(b.0 - a.0);
    let cap = |c: (f64, f64), from: f64| (0..=8).map(move |i| from + i as f64 * std::f64::consts::PI / 8.0).map(move |t| [c.0 + half * t.cos(), c.1 + half * t.sin()]);
    Some(cap(b, dir - std::f64::consts::FRAC_PI_2).chain(cap(a, dir + std::f64::consts::FRAC_PI_2)).collect())
}

/// A polygon with every edge moved outward by `by`, the width of the line it is drawn with.
fn grown(pts: Vec<[f64; 2]>, by: f64) -> Vec<[f64; 2]> {
    if by <= 0.0 {
        return pts;
    }
    let sign = if signed_area2(&pts) >= 0.0 { 1.0 } else { -1.0 };
    let n = pts.len();
    // Outward normal of the edge that starts at point `i`.
    let normal = |i: usize| {
        let (a, b) = (pts[i % n], pts[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy).max(1e-12);
        (sign * dy / len, -sign * dx / len)
    };
    (0..n)
        .map(|i| {
            let ((ax, ay), (bx, by_)) = (normal(i + n - 1), normal(i));
            // Mitre, limited so that a needle point does not shoot out.
            let k = by / (1.0 + ax * bx + ay * by_).max(0.25);
            [pts[i][0] + (ax + bx) * k, pts[i][1] + (ay + by_) * k]
        })
        .collect()
}

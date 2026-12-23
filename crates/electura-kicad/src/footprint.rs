//! KiCad footprints (`.kicad_mod`) → Electura [`Footprint`]s.
//!
//! Footprint coordinates are millimetres with y down in both programs, so positions are taken
//! over unchanged (rounded to 0.1 µm). KiCad measures angles counter-clockwise, Electura
//! clockwise: pad rotations change sign.
//!
//! Imported: copper pads (SMD, through-hole, non-plated holes; round, rectangular, oval and
//! rounded-rectangle shapes, round and slotted drills) and the silkscreen, fabrication,
//! courtyard and board-edge drawings of the front side. Not imported: texts, 3D models, zones,
//! solder mask/paste overrides, paste-only apertures, and drawings on other layers.

use crate::symbols::arc_through;
use crate::util::norm_deg;
use electura_core::sexpr::{self, Sexpr};
use electura_core::{BoardSide, Fill, Footprint, FootprintGraphic, Graphic, Pad, PadKind, PadShape};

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
    for item in root.args() {
        match item.tag() {
            Some("pad") => fp.pads.extend(pad(item, frame)),
            Some("fp_line") | Some("fp_rect") | Some("fp_circle") | Some("fp_arc") | Some("fp_poly") => {
                if let Some(layer) = graphic_layer(item, frame.back) {
                    if let Some(shape) = graphic(item, frame.round) {
                        let shape = if frame.back { mirror_y(shape, frame.round) } else { shape };
                        fp.graphics.push(FootprintGraphic { layer: layer.to_string(), shape });
                    }
                }
            }
            _ => {}
        }
    }
    fp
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
    let (mut x, mut y) = (at.arg_f64(0)?, at.arg_f64(1)?);
    // The pad's angle within the footprint.
    let angle = at.arg_f64(2).unwrap_or(0.0) - frame.angle;
    let size = item.child("size")?;
    let (mut w, mut h) = (size.arg_f64(0)?, size.arg_f64(1).unwrap_or(size.arg_f64(0)?));

    let mut radius = None;
    let shape = match item.arg_text(2).unwrap_or("rect") {
        "circle" => PadShape::Round,
        "oval" => PadShape::Oval,
        "roundrect" => {
            radius = Some(r4(item.child_f64("roundrect_rratio").unwrap_or(0.25)));
            PadShape::RoundRect
        }
        "custom" => {
            // A free-form pad: use the bounding rectangle of its copper.
            if let Some((cx, cy, bw, bh)) = custom_extent(item, w, h) {
                // The box centre is given in the pad's own (rotated) frame.
                let rad = (-angle).to_radians();
                x += cx * rad.cos() - cy * rad.sin();
                y += cx * rad.sin() + cy * rad.cos();
                (w, h) = (bw, bh);
            }
            PadShape::Rect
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
    Some(Pad {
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
        side: if own_side || kind != PadKind::Smd { BoardSide::Top } else { BoardSide::Bottom },
    })
}

/// Bounding box of a custom pad's copper in the pad's own frame: `(centre x, centre y, w, h)`.
/// It covers the anchor pad (`w` × `h` around the origin) and all primitives.
fn custom_extent(item: &Sexpr, w: f64, h: f64) -> Option<(f64, f64, f64, f64)> {
    let prims = item.child("primitives")?;
    let mut b = (-w / 2.0, -h / 2.0, w / 2.0, h / 2.0);
    let mut add = |x: f64, y: f64, grow: f64| {
        b = (b.0.min(x - grow), b.1.min(y - grow), b.2.max(x + grow), b.3.max(y + grow));
    };
    for p in prims.args() {
        let half_width = p.child_f64("width").unwrap_or(0.0) / 2.0;
        match p.tag() {
            Some("gr_poly") => {
                for pt in p.child("pts").map(|pts| pts.children("xy").collect::<Vec<_>>()).unwrap_or_default() {
                    if let (Some(x), Some(y)) = (pt.arg_f64(0), pt.arg_f64(1)) {
                        add(x, y, half_width);
                    }
                }
            }
            Some("gr_circle") => {
                if let (Some(c), Some(e)) = (xy(p, "center"), xy(p, "end")) {
                    add(c.0, c.1, (e.0 - c.0).hypot(e.1 - c.1) + half_width);
                }
            }
            Some("gr_line") | Some("gr_rect") | Some("gr_arc") => {
                for tag in ["start", "mid", "end"] {
                    if let Some(pt) = xy(p, tag) {
                        add(pt.0, pt.1, half_width);
                    }
                }
            }
            _ => {}
        }
    }
    Some(((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0, b.2 - b.0, b.3 - b.1))
}

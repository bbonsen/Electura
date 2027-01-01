//! KiCad footprints (`.kicad_mod`) → Electura [`Footprint`]s.
//!
//! Footprint coordinates are millimetres with y down in both programs, so positions are taken
//! over unchanged (to KiCad's nanometre). KiCad measures angles counter-clockwise, Electura
//! clockwise: pad rotations change sign.
//!
//! Converted: copper pads (SMD, through-hole, non-plated holes; round, rectangular, oval,
//! rounded-rectangle and custom shapes, round and slotted drills), their solder paste (as a
//! coverage and a grid of windows) and solder mask margin, and the silkscreen, fabrication,
//! courtyard and board-edge drawings of the front side with their line widths. Trapezoid pads and
//! chamfered corners become plain rectangles. Texts, 3D models, areas, drawings on other layers and
//! what else a pad can have are kept for the way back to KiCad, see [`crate::kept`].

use std::collections::BTreeMap;

use electura_core::trace::arc_through;
use crate::board::export::{graphic_nodes, pad_layers, pad_nodes, text_property};
use crate::board::r6;
use crate::kept::{self, Place};
use crate::util::{atom, node, norm_deg, num, nums, string, uuid_from};
use electura_core::board::footprint_box;
use electura_core::geom::{margin_inside, signed_area2};
use electura_core::board::Shape;
use electura_core::sexpr::{self, Sexpr};
use electura_core::{BoardSide, Fill, Footprint, FootprintGraphic, FootprintModel, Graphic, Pad, PadKind, PadShape, Paste};

/// How a footprint node is to be read: as a library footprint, or as one placed on a board.
///
/// A footprint in a board file keeps its drawings and pad positions in its own, unrotated frame,
/// but pad angles include the footprint's rotation, and a footprint on the back of the board is
/// stored flipped: y negated, the front and back layers swapped, pad angles negated. [`convert`]
/// undoes both, so the result is the footprint as it is in a library (seen on the top side).
#[derive(Clone, Copy)]
pub(crate) struct Frame {
    /// Where it is on the board.
    pub place: Place,
    /// Rounding applied to every length and angle.
    pub round: fn(f64) -> f64,
}

impl Frame {
    /// A footprint as it is stored in a `.kicad_mod` file.
    pub(crate) const LIBRARY: Frame = Frame { place: Place::LIBRARY, round: r6 };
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

/// Every footprint of one or more library folders, given as path → text. The library of a footprint
/// is the folder it is in (`Resistor_SMD.pretty/R_0603.kicad_mod`), or `library` for a file without
/// one. Other files are passed over. Returns the footprints, by library and name, and a note for
/// each file that could not be read.
pub fn import_footprints(files: &BTreeMap<String, String>, library: &str) -> (Vec<Footprint>, Vec<String>) {
    let (mut out, mut notes) = (Vec::new(), Vec::new());
    for (path, text) in files.iter().filter(|(p, _)| p.ends_with(".kicad_mod")) {
        let folder = path.rsplit(['/', '\\']).nth(1).filter(|f| !f.is_empty()).unwrap_or(library);
        match import_footprint(text, folder.strip_suffix(".pretty").unwrap_or(folder)) {
            Ok(fp) => out.push(fp),
            Err(e) => notes.push(format!("{path}: {e}")),
        }
    }
    (out, notes)
}

/// Convert a `(footprint …)` node, from a library or from a board, to a footprint with the given
/// id and name. See [`Frame`] for what is undone for a footprint taken from a board.
pub(crate) fn convert(root: &Sexpr, id: String, name: String, frame: &Frame) -> Footprint {
    let mut fp = Footprint { id, name, description: root.child_text("descr").unwrap_or("").trim().to_string(), ..Default::default() };
    // Paste openings that are pads of their own in KiCad: `[x, y, w, h]`, and the side.
    let mut windows: Vec<([f64; 4], BoardSide)> = Vec::new();
    let library = |item: &Sexpr| frame.place.to_library(&kept::clean(item, false));
    let mut kept_items: Vec<Sexpr> = Vec::new();
    let mut openings: Vec<(Option<[f64; 4]>, Sexpr)> = Vec::new();
    let mut kept_pads: Vec<(usize, Sexpr)> = Vec::new();
    for item in root.args() {
        match item.tag() {
            Some("pad") => match pad(item, frame) {
                Some(p) => {
                    if item.child("padstack").is_none() && is_simpler(item, &p, frame) {
                        kept_pads.push((fp.pads.len(), library(item)));
                    }
                    fp.pads.push(p);
                }
                None => {
                    let window = paste_window(item, frame);
                    openings.push((window.map(|w| w.0), library(item)));
                    windows.extend(window);
                }
            },
            Some("fp_line") | Some("fp_rect") | Some("fp_circle") | Some("fp_arc") | Some("fp_poly") => {
                match graphic_layer(item, frame.place.back).and_then(|layer| Some((layer, graphic(item, frame.round)?))) {
                    Some((layer, shape)) => {
                        let shape = if frame.place.back { mirror_y(shape, frame.round) } else { shape };
                        fp.graphics.push(FootprintGraphic { width: line_width(item, layer, frame.round), ..FootprintGraphic::new(layer, shape) });
                    }
                    None => kept_items.push(library(item)),
                }
            }
            // The name and value are fields of the component.
            Some("fp_text") if item.arg_text(0) != Some("user") => {}
            Some(tag) if KEPT.contains(&tag) => kept_items.push(library(item)),
            _ => {}
        }
    }
    for pad in fp.pads.iter_mut().filter(|p| p.kind == PadKind::Smd && p.paste == Some(Paste::NONE)) {
        pad.paste = Some(paste_from_windows(pad, &windows));
    }
    // Openings that are the paste of a pad come back with the pad.
    let of_a_pad = |w: &[f64; 4]| {
        fp.pads.iter().any(|p| {
            let e = p.extent();
            p.paste.is_some_and(|x| x != Paste::NONE) && w[0] > e[0] && w[0] < e[2] && w[1] > e[1] && w[1] < e[3]
        })
    };
    kept_items.extend(openings.into_iter().filter(|(w, _)| !w.as_ref().is_some_and(of_a_pad)).map(|o| o.1));
    let words: Vec<String> = words_of(root.child("attr")).into_iter().filter(|w| w != "dnp" && w != "board_only").collect();
    let sorted = |mut w: Vec<String>| {
        w.sort();
        w
    };
    if root.child("attr").is_some() && sorted(words.clone()) != sorted(attributes(&fp)) {
        kept_items.push(node("attr", words.iter().map(|w| atom(w)).collect()));
    }
    let kept_pads: Vec<Sexpr> = kept_pads.into_iter().filter(|(i, item)| pad(item, &Frame { round: frame.round, ..Frame::LIBRARY }).is_some_and(|p| same_pad(&p, &fp.pads[*i]))).map(|k| k.1).collect();
    kept::write(&mut fp.foreign, kept::KICAD, &kept_items);
    kept::write(&mut fp.foreign, kept::PADS, &kept_pads);
    fp
}

/// Items of a footprint that are kept for KiCad; the ones KiCad 8 knows.
const KEPT: [&str; 18] = [
    "tags", "model", "fp_text", "fp_text_box", "fp_curve", "zone", "image", "solder_mask_margin", "solder_paste_margin", "solder_paste_ratio",
    "solder_paste_margin_ratio", "clearance", "zone_connect", "thermal_width", "thermal_gap", "net_tie_pad_groups", "private_layers", "dimension",
];

/// How a note names the kept items of a footprint that would be seen on the board.
pub(crate) fn named(item: &Sexpr) -> Option<&'static str> {
    let on = layers(item);
    Some(match item.tag()? {
        // The name of the component once more, which every footprint of KiCad's libraries has.
        "fp_text" if matches!(item.arg_text(1), Some("${REFERENCE}" | "%R")) => return None,
        "fp_text" | "fp_text_box" => "texts of footprints",
        "zone" => "areas of footprints",
        "image" => "images of footprints",
        "dimension" => "dimensions of footprints",
        "pad" => "openings in solder mask or paste without copper",
        t if t.starts_with("fp_") && on.iter().any(|l| l.ends_with(".Cu")) => "copper drawings of footprints",
        t if t.starts_with("fp_") => "drawings of footprints on other layers",
        _ => return None,
    })
}

fn words_of(attr: Option<&Sexpr>) -> Vec<String> {
    attr.map(|a| a.args().iter().filter_map(|w| w.text()).map(str::to_string).collect()).unwrap_or_default()
}

/// KiCad's attributes of a footprint: what was kept, or what its pads say.
pub(crate) fn attributes(fp: &Footprint) -> Vec<String> {
    let kept = kept::read(&fp.foreign, kept::KICAD);
    if let Some(attr) = kept.iter().find(|i| i.tag() == Some("attr")) {
        return words_of(Some(attr));
    }
    let has = |kind: PadKind| fp.pads.iter().any(|p| p.kind == kind);
    let kind = if has(PadKind::Through) { Some("through_hole") } else { has(PadKind::Smd).then_some("smd") };
    kind.map(str::to_string).into_iter().collect()
}

/// Whether a pad has more to it in KiCad than [`Pad`] can say.
fn is_simpler(item: &Sexpr, p: &Pad, frame: &Frame) -> bool {
    const MORE: [&str; 13] = [
        "zone_connect", "thermal_width", "thermal_gap", "thermal_bridge_width", "thermal_bridge_angle", "clearance", "die_length", "solder_paste_margin", "property",
        "chamfer", "rect_delta", "teardrops", "tenting",
    ];
    let polygons_only = item.child("primitives").is_none_or(|l| l.args().iter().all(|g| g.tag() == Some("gr_poly") && g.child_f64("width").unwrap_or(0.0) == 0.0));
    let shape = item.arg_text(2).unwrap_or("rect");
    let round_anchor = item.child("options").and_then(|o| o.child_text("anchor")) == Some("circle");
    let mut on: Vec<&str> = layers(item);
    on.sort();
    let mut written: Vec<&str> = pad_layers(p, frame.place.back).to_vec();
    written.sort();
    MORE.iter().any(|t| item.child(t).is_some())
        || item.child_text("remove_unused_layers") == Some("yes")
        || item.child("drill").is_some_and(|d| d.child("offset").is_some())
        || !matches!(shape, "rect" | "circle" | "oval" | "roundrect" | "custom")
        || (shape == "custom" && !(polygons_only && round_anchor))
        || on != written
}

fn near_opt(a: Option<f64>, b: Option<f64>) -> bool {
    a.is_some() == b.is_some() && (a.unwrap_or(0.0) - b.unwrap_or(0.0)).abs() <= 1e-4
}

/// Two pads that nobody told apart: rounding aside, the same.
fn same_pad(a: &Pad, b: &Pad) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-4;
    let turn = (a.rot - b.rot).rem_euclid(360.0);
    let paste = |p: &Pad| p.paste.unwrap_or(Paste { coverage: 1.0, cols: 1, rows: 1 });
    a.number == b.number
        && (a.shape, a.kind, a.side) == (b.shape, b.kind, b.side)
        && [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h), (paste(a).coverage, paste(b).coverage)].iter().all(|(a, b)| near(*a, *b))
        && turn.min(360.0 - turn) <= 1e-4
        && [(a.drill, b.drill), (a.slot, b.slot), (a.radius, b.radius), (a.mask_margin, b.mask_margin)].iter().all(|(a, b)| near_opt(*a, *b))
        && (paste(a).cols, paste(a).rows) == (paste(b).cols, paste(b).rows)
        && a.polygons.len() == b.polygons.len()
        && a.polygons.iter().zip(&b.polygons).all(|(p, q)| p.len() == q.len() && p.iter().zip(q).all(|(a, b)| near(a[0], b[0]) && near(a[1], b[1])))
}

/// Everything a footprint is made of, as KiCad has it at `place`. `different` are the kept items
/// of a component that has others than its footprint. `net` gives the net of a pad by its number,
/// `uuid` the id of a part of the footprint.
pub(crate) fn contents<'a>(
    fp: &Footprint,
    different: Option<Vec<Sexpr>>,
    place: &Place,
    net: impl Fn(&str) -> Option<(usize, &'a str)>,
    uuid: impl Fn(&str) -> Sexpr,
) -> Vec<Sexpr> {
    let mut items = Vec::new();
    for (i, g) in fp.graphics.iter().enumerate() {
        items.extend(graphic_nodes(g, place, |part: usize| uuid(&format!("g{i}|{part}"))));
    }
    let mut kept_pads: Vec<(Pad, Sexpr)> = kept::read(&fp.foreign, kept::PADS).into_iter().filter_map(|item| Some((pad(&item, &Frame { round: r6, ..Frame::LIBRARY })?, item))).collect();
    for (i, p) in fp.pads.iter().enumerate() {
        let on = net(&p.number).filter(|_| p.kind != PadKind::Npth);
        // The pad as KiCad had it, unless somebody changed it here.
        if let Some(k) = kept_pads.iter().position(|(k, _)| same_pad(k, p)) {
            let mut own = place.to_board(&kept_pads.swap_remove(k).1).items().to_vec();
            if let Some((code, name)) = on {
                own.push(node("net", vec![num(code as f64), string(name)]));
            }
            own.push(uuid(&format!("pad{i}")));
            items.push(Sexpr::List(own));
        } else {
            items.extend(pad_nodes(p, place, on, |part: usize| uuid(&if part == 0 { format!("pad{i}") } else { format!("pad{i}|{part}") })));
        }
    }
    let mut kept = different.unwrap_or_else(|| kept::read(&fp.foreign, kept::KICAD));
    if let Some(chosen) = &fp.models {
        // In Electura someone chose others, or none.
        kept.retain(|i| i.tag() != Some("model"));
        kept.extend(chosen.iter().map(model_node));
    }
    for (i, item) in kept.iter().filter(|i| i.tag() != Some("attr")).enumerate() {
        let mut own = place.to_board(item).items().to_vec();
        if own.iter().any(|i| i.tag() == Some("layer") || i.tag() == Some("layers")) {
            own.push(uuid(&format!("kept{i}")));
        }
        items.push(Sexpr::List(own));
    }
    items
}

/// A 3D model with the name KiCad finds it by. One that is not from a library of KiCad's is named as
/// it is: KiCad looks for it in the folder of the project.
fn model_node(m: &FootprintModel) -> Sexpr {
    let file = if m.file.contains(".3dshapes/") { format!("${{KICAD8_3DMODEL_DIR}}/{}", m.file) } else { format!("${{KIPRJMOD}}/{}", m.file) };
    let triple = |tag: &str, v: [f64; 3]| node(tag, vec![nums("xyz", &v)]);
    node("model", vec![string(&file), triple("offset", m.offset), triple("scale", m.scale), triple("rotate", m.rotate)])
}

/// The width of a drawing's line when it is not the usual one of its layer.
fn line_width(item: &Sexpr, layer: &str, round: fn(f64) -> f64) -> Option<f64> {
    let width = item.child("stroke").and_then(|s| s.child_f64("width")).or_else(|| item.child_f64("width"))?;
    (width > 0.0 && (width - FootprintGraphic::default_width(layer)).abs() > 1e-6).then(|| round(width))
}

/// A pad without copper that only opens the paste stencil, in footprint coordinates.
fn paste_window(item: &Sexpr, frame: &Frame) -> Option<([f64; 4], BoardSide)> {
    let on = layers(item);
    let (own, other) = if frame.place.back { ("B.Paste", "F.Paste") } else { ("F.Paste", "B.Paste") };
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
    if (((at.arg_f64(2).unwrap_or(0.0) - frame.place.angle) / 90.0).round() as i64).rem_euclid(2) == 1 {
        std::mem::swap(&mut w, &mut h);
    }
    Some(([at.arg_f64(0)?, if frame.place.back { -y } else { y }, w, h], side))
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
    let place = Place::LIBRARY;
    let uuid = |what: &str| node("uuid", vec![string(&uuid_from(&format!("{}|{what}", fp.id)))]);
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
    items.push(text_property("Reference", "REF**", &place, extent[1] - 1.2, "F.SilkS", false, uuid("Reference")));
    items.push(text_property("Value", name, &place, extent[3] + 1.2, "F.Fab", false, uuid("Value")));
    let attr = attributes(fp);
    if !attr.is_empty() {
        items.push(node("attr", attr.iter().map(|w| atom(w)).collect()));
    }
    items.extend(contents(fp, None, &place, |_| None, uuid));
    sexpr::to_string(&node("footprint", items))
}

/// A drawing mirrored top to bottom (y negated), which is how KiCad stores a flipped footprint.
fn mirror_y(shape: Graphic, round: fn(f64) -> f64) -> Graphic {
    match shape {
        Graphic::Line { pts, closed, fill, unit } => {
            Graphic::Line { pts: pts.into_iter().map(|p| [p[0], round(-p[1])]).collect(), closed, fill, unit }
        }
        Graphic::Rect { x, y, w, h, fill, unit } => Graphic::Rect { x, y: round(-(y + h)), w, h, fill, unit },
        Graphic::Circle { cx, cy, r, fill, unit } => Graphic::Circle { cx, cy: round(-cy), r, fill, unit },
        Graphic::Arc { cx, cy, r, a1, a2, unit } => {
            // Angles change sign, so the arc that ran from a1 to a2 now runs from -a2 to -a1.
            let start = round(norm_deg(-a2));
            Graphic::Arc { cx, cy: round(-cy), r, a1: start, a2: round(start + (a2 - a1)), unit }
        }
        Graphic::Text { x, y, text, size, anchor, unit } => Graphic::Text { x, y: round(-y), text, size, anchor, unit },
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

/// Angles that come from points in nanometres are no finer than this.
fn degrees(v: f64) -> f64 {
    (v * 1e4).round() / 1e4 + 0.0
}

pub(crate) fn graphic(item: &Sexpr, round: fn(f64) -> f64) -> Option<Graphic> {
    match item.tag()? {
        "fp_line" => {
            let (s, e) = (xy(item, "start")?, xy(item, "end")?);
            Some(Graphic::Line { pts: vec![[round(s.0), round(s.1)], [round(e.0), round(e.1)]], closed: false, fill: Fill::None, unit: 0 })
        }
        "fp_rect" => {
            let (s, e) = (xy(item, "start")?, xy(item, "end")?);
            let (x0, y0) = (s.0.min(e.0), s.1.min(e.1));
            Some(Graphic::Rect {
                x: round(x0),
                y: round(y0),
                w: round((s.0 - e.0).abs()),
                h: round((s.1 - e.1).abs()),
                fill: is_filled(item),
                unit: 0,
            })
        }
        "fp_circle" => {
            // `end` is a point on the circle.
            let (c, e) = (xy(item, "center")?, xy(item, "end")?);
            Some(Graphic::Circle { cx: round(c.0), cy: round(c.1), r: round((e.0 - c.0).hypot(e.1 - c.1)), fill: is_filled(item), unit: 0 })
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
            Some(Graphic::Arc { cx: round(cx), cy: round(cy), r: round(r), a1: degrees(a1), a2: degrees(a2), unit: 0 })
        }
        "fp_poly" => {
            let pts: Vec<[f64; 2]> = item
                .child("pts")?
                .children("xy")
                .filter_map(|p| Some([round(p.arg_f64(0)?), round(p.arg_f64(1)?)]))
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
    let round = frame.round;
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
    let angle = at.arg_f64(2).unwrap_or(0.0) - frame.place.angle;
    let size = item.child("size")?;
    let (w, h) = (size.arg_f64(0)?, size.arg_f64(1).unwrap_or(size.arg_f64(0)?));

    let mut radius = None;
    let mut polygons = Vec::new();
    let shape = match item.arg_text(2).unwrap_or("rect") {
        "circle" => PadShape::Round,
        "oval" => PadShape::Oval,
        "roundrect" => {
            radius = Some(round(item.child_f64("roundrect_rratio").unwrap_or(0.25)));
            PadShape::RoundRect
        }
        "custom" => {
            polygons = custom_outlines(item, w, h);
            for p in polygons.iter_mut().flatten() {
                *p = [round(p[0]), round(if frame.place.back { -p[1] } else { p[1] })];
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
                drill = Some(round(a.min(*b)));
                slot = Some(round(a.max(*b)));
            }
            [a, ..] if *a > 0.0 => drill = Some(round(*a)),
            _ => {}
        }
    }
    // A flipped footprint: y and the pad angle are negated, and its own side is the back.
    let (y, rot, own_side) = if frame.place.back { (-y, angle, back) } else { (y, -angle, front) };
    let side = if own_side || kind != PadKind::Smd { BoardSide::Top } else { BoardSide::Bottom };
    let mut pad = Pad {
        number: item.arg_text(0).unwrap_or("").to_string(),
        shape,
        kind,
        x: round(x),
        y: round(y),
        w: round(w),
        h: round(h),
        rot: round(norm_deg(rot)),
        drill,
        slot,
        radius,
        side,
        polygons,
        paste: None,
        mask_margin: item.child_f64("solder_mask_margin").filter(|m| *m != 0.0).map(round),
    };
    if shape == PadShape::Polygon {
        pad.fit_polygons();
        (pad.w, pad.h) = (round(pad.w), round(pad.h));
    }
    if kind == PadKind::Smd {
        let paste = if (side == BoardSide::Bottom) != frame.place.back { "B.Paste" } else { "F.Paste" };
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

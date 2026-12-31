//! Texts and lines on the board itself: KiCad's `gr_…` items ⇄ [`Drawing`]s.

use super::r6;
use crate::board::export::graphic_nodes;
use crate::board::import::{is_locked, outline_path};
use crate::footprint::graphic;
use crate::kept::Place;
use crate::util::{atom, is_hidden, node, nums, string};
use electura_core::sexpr::Sexpr;
use electura_core::{Drawing, Fill, FootprintGraphic, Graphic};

/// Width of a character of board text, in parts of its height; like the check in the core.
const CHARACTER: f64 = 0.93;
/// Distance of two lines of a text, in parts of its height.
const LINE_PITCH: f64 = 1.62;

/// KiCad's layer and Electura's name of it.
const LAYERS: [(&str, &str); 3] = [("F.SilkS", "silk-top"), ("B.SilkS", "silk-bottom"), ("F.Fab", "fab")];

/// What an item of a KiCad board becomes.
pub(crate) struct Converted {
    pub drawings: Vec<Drawing>,
    /// What the drawings lack of the item, for a note; `None` when they are all of it.
    pub simpler: Option<&'static str>,
}

/// The drawings of a text or line on a layer Electura draws on. They have no id yet.
pub(crate) fn convert(item: &Sexpr) -> Option<Converted> {
    let layer = item.child_text("layer")?;
    let layer = LAYERS.iter().find(|l| l.0 == layer)?.1;
    let locked = is_locked(item).then_some("a lock");
    if item.tag()? == "gr_text" {
        return text(item, layer).map(|c| Converted { simpler: c.simpler.or(locked), ..c });
    }
    let line = item.child("stroke");
    let width = line.and_then(|s| s.child_f64("width")).or_else(|| item.child_f64("width")).unwrap_or(0.0);
    let dashed = line.and_then(|s| s.child_text("type")).is_some_and(|t| t != "solid" && t != "default");
    let mut simpler = if dashed { Some("dashes") } else { locked };
    let same_name = |tag: &str| Sexpr::List(std::iter::once(atom(tag)).chain(item.args().iter().cloned()).collect());
    let shape = match item.tag()? {
        "gr_line" => graphic(&same_name("fp_line"), r6)?,
        "gr_rect" => {
            if item.child_f64("radius").is_some_and(|r| r > 0.0) {
                simpler = Some("round corners");
            }
            graphic(&same_name("fp_rect"), r6)?
        }
        "gr_circle" => graphic(&same_name("fp_circle"), r6)?,
        "gr_arc" => graphic(&same_name("fp_arc"), r6)?,
        "gr_poly" => {
            if item.child("pts")?.child("arc").is_some() {
                simpler = Some("curves");
            }
            match graphic(&same_name("fp_poly"), r6)? {
                Graphic::Line { closed, fill, unit, .. } => Graphic::Line { pts: outline_path(item)?.pts, closed, fill, unit },
                other => other,
            }
        }
        "gr_curve" | "gr_bezier" => {
            simpler = Some("curves");
            let pts = outline_path(item)?.pts.into_iter().map(|p| [r6(p[0]), r6(p[1])]).collect();
            Graphic::Line { pts, closed: false, fill: Fill::None, unit: 0 }
        }
        _ => return None,
    };
    if item.child_text("fill").is_some_and(|f| f.contains("hatch")) {
        simpler = Some("hatching");
    }
    Some(Converted { drawings: vec![drawing(layer, width, shape)], simpler })
}

/// A drawing whose width is left out when it is the usual one.
fn drawing(layer: &str, width: f64, shape: Graphic) -> Drawing {
    let mut d = Drawing { id: String::new(), layer: layer.to_string(), width: None, shape };
    if width > 0.0 && (width - d.line_width()).abs() > 1e-6 {
        d.width = Some(r6(width));
    }
    d
}

fn text(item: &Sexpr, layer: &str) -> Option<Converted> {
    let at = item.child("at")?;
    let (x, y, angle) = (at.arg_f64(0)?, at.arg_f64(1)?, at.arg_f64(2).unwrap_or(0.0).rem_euclid(360.0));
    let effects = item.child("effects");
    let font = effects.and_then(|e| e.child("font"));
    // KiCad gives the height first.
    let size = font.and_then(|f| f.child("size")).map(|s| (s.arg_f64(0).unwrap_or(1.0), s.arg_f64(1).unwrap_or(1.0))).unwrap_or((1.0, 1.0));
    let thickness = font.and_then(|f| f.child_f64("thickness")).unwrap_or(0.0);
    let justify = |word: &str| effects.and_then(|e| e.child("justify")).is_some_and(|j| j.has_flag(word));
    if is_hidden(item) || effects.is_some_and(is_hidden) {
        return Some(Converted { drawings: Vec::new(), simpler: Some("hidden text") });
    }

    let back = layer == "silk-bottom";
    let flag = |word: &str| font.is_some_and(|f| f.has_flag(word) || f.child_text(word) == Some("yes"));
    let content = item.arg_text(0)?.replace("\\n", "\n");
    let simpler = [
        (content.lines().count() > 1, "texts of several lines"),
        (angle != 0.0, "turned text"),
        (font.is_some_and(|f| f.child("face").is_some()), "fonts"),
        (flag("bold") || flag("italic") || (size.0 - size.1).abs() > 1e-6, "styles of text"),
        (justify("mirror") != back, "mirrored text"),
        (item.child("layer").is_some_and(|l| l.has_flag("knockout")), "text cut out of an area"),
    ]
    .into_iter()
    .find_map(|(yes, what)| yes.then_some(what));

    let lines: Vec<&str> = content.lines().map(str::trim_end).collect();
    let anchor = if justify("left") { "start" } else if justify("right") { "end" } else { "middle" };
    let height = size.0;
    let pitch = height * LINE_PITCH;
    // From the anchor down to the middle of the first line.
    let block = pitch * (lines.len().max(1) - 1) as f64;
    let first = if justify("top") { height / 2.0 } else if justify("bottom") { -height / 2.0 - block } else { -block / 2.0 };
    let (sin, cos) = angle.to_radians().sin_cos();
    let mut drawings = Vec::new();
    for (i, line) in lines.iter().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let down = first + pitch * i as f64;
        let (mut tx, mut ty, mut from) = (x, y + down, anchor);
        if angle != 0.0 {
            // Upright, with its middle where the middle of the turned text is.
            let half = line.chars().count() as f64 * CHARACTER * height / 2.0;
            let along = match anchor {
                "start" => half,
                "end" => -half,
                _ => 0.0,
            } * if justify("mirror") { -1.0 } else { 1.0 };
            (tx, ty, from) = (x + along * cos + down * sin, y - along * sin + down * cos, "middle");
        }
        drawings.push(drawing(layer, thickness, Graphic::Text { x: r6(tx), y: r6(ty), text: line.to_string(), size: r6(height), anchor: from.to_string(), unit: 0 }));
    }
    Some(Converted { drawings, simpler })
}

/// The KiCad items of a drawing. KiCad has the same shapes as in a footprint under other names.
pub(crate) fn nodes(d: &Drawing, id: impl Fn(usize) -> Sexpr) -> Vec<Sexpr> {
    let Some((layer, _)) = LAYERS.iter().find(|l| l.1 == d.layer) else { return Vec::new() };
    let back = d.layer == "silk-bottom";
    if let Graphic::Text { x, y, text, size, anchor, .. } = &d.shape {
        let mut effects = vec![node("font", vec![nums("size", &[r6(*size), r6(*size)]), nums("thickness", &[r6(d.line_width())])])];
        // Text on the back is mirrored about its anchor.
        let mut justify = match anchor.as_str() {
            "start" => vec![atom("left")],
            "end" => vec![atom("right")],
            _ => Vec::new(),
        };
        if back {
            justify.push(atom("mirror"));
        }
        if !justify.is_empty() {
            effects.push(node("justify", justify));
        }
        return vec![node("gr_text", vec![string(text), nums("at", &[r6(*x), r6(*y)]), node("layer", vec![string(layer)]), id(0), node("effects", effects)])];
    }
    // On the board itself nothing is flipped: only the layer is the one of the back.
    let kind = d.layer.split('-').next().unwrap_or("");
    let g = FootprintGraphic { layer: kind.to_string(), width: Some(d.line_width()), shape: d.shape.clone() };
    let rename = |s: Sexpr| match s {
        Sexpr::List(items) => Sexpr::List(
            items
                .into_iter()
                .map(|i| match i {
                    Sexpr::Atom(a) if a.starts_with("fp_") => Sexpr::Atom(a.replacen("fp_", "gr_", 1)),
                    Sexpr::List(l) if back && l.first() == Some(&atom("layer")) => node("layer", vec![string("B.SilkS")]),
                    other => other,
                })
                .collect(),
        ),
        other => other,
    };
    graphic_nodes(&g, &Place::LIBRARY, id).into_iter().map(rename).collect()
}

/// The same drawing, whatever its id.
pub(crate) fn same(a: &Drawing, b: &Drawing) -> bool {
    a.layer == b.layer && a.width == b.width && a.shape == b.shape
}

/// Join lines that follow each other in the file end to end: Electura writes a line with corners as
/// one KiCad line per piece.
pub(crate) fn join(drawings: Vec<Drawing>) -> Vec<Drawing> {
    let mut out: Vec<Drawing> = Vec::new();
    for d in drawings {
        if let (Some(last), Graphic::Line { pts: next, closed: false, .. }) = (out.last_mut(), &d.shape) {
            if last.layer == d.layer && last.width == d.width {
                if let Graphic::Line { pts, closed: false, .. } = &mut last.shape {
                    // Not across the point where a line came back to its start.
                    if pts.last() == next.first() && (pts.len() < 3 || pts.first() != pts.last()) {
                        pts.extend(&next[1..]);
                        continue;
                    }
                }
            }
        }
        out.push(d);
    }
    out
}

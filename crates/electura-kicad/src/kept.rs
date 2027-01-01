//! What a KiCad file holds and Electura has no counterpart for: texts and 3D models of footprints,
//! dimensions, drawings on other layers. It travels with the board, the component or the footprint
//! in its `foreign` field, as KiCad's own text, and goes back into the file on export.
//!
//! | Where | Key | Holds |
//! |---|---|---|
//! | [`electura_core::Board::foreign`] | [`KICAD`] | whole items of the board, in board coordinates |
//! | | [`DRAWINGS`] | texts and lines that Electura shows in a simpler form |
//! | | [`EDGES`] | the lines and curves the outline and the cut-outs are made of |
//! | | [`ARCS`] | tracks that are arcs in KiCad and short lines here: boards that came in before tracks had arcs |
//! | | [`PROJECT`] | the project file, as JSON |
//! | | [`RULES`] | custom design rules, one by one |
//! | [`electura_core::Footprint::foreign`] | [`KICAD`] | items of the footprint |
//! | | [`PADS`] | pads that Electura shows in a simpler form |
//! | [`electura_core::BoardComponent::foreign`] | [`KICAD`] | where its name, value and other fields stand, and its attributes |
//! | | [`FOOTPRINT`] | items of its footprint, where they differ from those of the project's footprint |
//!
//! Items of a footprint are kept as they are in a library: seen from the front, not turned. The
//! simpler forms are found again by converting what was kept: when that still gives the drawing,
//! outline, track or pad the project has, nobody changed it, and KiCad gets its own one back.

use std::collections::BTreeMap;

use crate::board::r6;
use crate::util::{atom, node, norm_deg, num, nums, string};
use electura_core::sexpr::{self, Sexpr};

pub(crate) const KICAD: &str = "kicad";
pub(crate) const DRAWINGS: &str = "kicad-drawings";
pub(crate) const EDGES: &str = "kicad-edges";
pub(crate) const ARCS: &str = "kicad-arcs";
pub(crate) const PROJECT: &str = "kicad-project";
pub(crate) const RULES: &str = "kicad-rules";
pub(crate) const PADS: &str = "kicad-pads";
pub(crate) const FOOTPRINT: &str = "kicad-footprint";

pub(crate) type Foreign = BTreeMap<String, Vec<String>>;

/// The kept items under `key`, in order.
pub(crate) fn read(foreign: &Foreign, key: &str) -> Vec<Sexpr> {
    foreign.get(key).map(|list| list.iter().filter_map(|t| sexpr::parse(t).ok()).collect()).unwrap_or_default()
}

pub(crate) fn write(foreign: &mut Foreign, key: &str, items: &[Sexpr]) {
    if items.is_empty() {
        foreign.remove(key);
    } else {
        foreign.insert(key.to_string(), items.iter().map(line).collect());
    }
}

/// An item as one line of text.
pub(crate) fn line(item: &Sexpr) -> String {
    fn put(item: &Sexpr, out: &mut String) {
        match item {
            Sexpr::List(items) => {
                out.push('(');
                for (i, x) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(' ');
                    }
                    put(x, out);
                }
                out.push(')');
            }
            Sexpr::Atom(a) => out.push_str(a),
            text => out.push_str(sexpr::to_string(text).trim_end()),
        }
    }
    let mut out = String::new();
    put(item, &mut out);
    out
}

/// The same items in any order, up to a tenth of a micrometre.
pub(crate) fn same(a: &[Sexpr], b: &[Sexpr]) -> bool {
    let keys = |list: &[Sexpr]| {
        let mut keys: Vec<String> = list.iter().map(|i| line(&with_numbers(i, &|v| (v * 1e4).round() / 1e4 + 0.0))).collect();
        keys.sort();
        keys
    };
    a.len() == b.len() && keys(a) == keys(b)
}

fn with_numbers(item: &Sexpr, change: &dyn Fn(f64) -> f64) -> Sexpr {
    match item {
        Sexpr::Atom(a) => a.parse::<f64>().map_or_else(|_| item.clone(), |v| num(change(v))),
        Sexpr::List(items) => Sexpr::List(items.iter().map(|i| with_numbers(i, change)).collect()),
        other => other.clone(),
    }
}

/// The item with every list it holds put through `change`, from the inside out; `None` drops one.
pub(crate) fn rewrite(item: &Sexpr, change: &dyn Fn(Sexpr) -> Option<Sexpr>) -> Option<Sexpr> {
    match item {
        Sexpr::List(items) => change(Sexpr::List(items.iter().filter_map(|i| rewrite(i, change)).collect())),
        other => Some(other.clone()),
    }
}

/// An item without what belongs to one place in one file (ids, and the net when `net` says so), in
/// the words KiCad 8 knows.
pub(crate) fn clean(item: &Sexpr, net: bool) -> Sexpr {
    let change = |i: Sexpr| match i.tag() {
        Some("uuid" | "tstamp" | "tedit" | "render_cache" | "filled_polygon" | "embedded_fonts") => None,
        Some("net" | "net_name" | "pinfunction" | "pintype") if !net => None,
        // KiCad 9 and later write yes and no for the older solid and none.
        Some("fill") if matches!(i.args(), [Sexpr::Atom(a)] if a == "no") => Some(node("fill", vec![atom("none")])),
        Some("fill") if matches!(i.args(), [Sexpr::Atom(a)] if a == "yes") && item.tag() != Some("pad") => Some(node("fill", vec![atom("solid")])),
        // The filled part of a zone is made again by KiCad.
        Some("fill") if item.tag() == Some("zone") && i.has_flag("yes") => {
            Some(Sexpr::List(i.items().iter().filter(|a| !matches!(a, Sexpr::Atom(a) if a == "yes")).cloned().collect()))
        }
        _ => Some(i),
    };
    rewrite(item, &change).unwrap_or_else(|| Sexpr::List(Vec::new()))
}

/// The layer on the other side of the board.
fn other_side(layer: &str) -> String {
    match (layer.strip_prefix("F."), layer.strip_prefix("B.")) {
        (Some(rest), _) => format!("B.{rest}"),
        (_, Some(rest)) => format!("F.{rest}"),
        _ => layer.to_string(),
    }
}

/// True for items whose angle is that of a text: it reads the other way round from the back.
fn is_text(item: &Sexpr) -> bool {
    matches!(item.tag(), Some("property" | "fp_text" | "fp_text_box"))
}

/// A footprint item flipped top to bottom, which is how KiCad stores it on the back of the board:
/// y negated, the front and back layers swapped, texts mirrored. Flipping twice gives the item back.
/// Its own angle is left to the caller.
fn flipped(item: &Sexpr) -> Sexpr {
    // A 3D model has a frame of its own, which KiCad flips itself.
    if item.tag() == Some("model") {
        return item.clone();
    }
    let change = |i: Sexpr| {
        let Some(tag) = i.tag().map(str::to_string) else { return Some(i) };
        let mut items = i.items().to_vec();
        match tag.as_str() {
            "at" | "start" | "mid" | "end" | "center" | "xy" | "offset" => {
                if let Some(y) = items.get(2).and_then(Sexpr::as_f64) {
                    items[2] = num(r6(-y));
                }
            }
            "layer" | "layers" => {
                for l in items.iter_mut().skip(1) {
                    if let Some(name) = l.text() {
                        *l = string(&other_side(name));
                    }
                }
            }
            // `(rect_delta dy dx)` of a trapezoid.
            "rect_delta" => {
                if let Some(dy) = items.get(1).and_then(Sexpr::as_f64) {
                    items[1] = num(r6(-dy));
                }
            }
            "chamfer" => {
                for c in items.iter_mut().skip(1) {
                    if let Some(name) = c.text().map(str::to_string) {
                        *c = atom(&if name.starts_with("top") { name.replacen("top", "bottom", 1) } else { name.replacen("bottom", "top", 1) });
                    }
                }
            }
            _ => {}
        }
        Some(Sexpr::List(items))
    };
    let item = rewrite(item, &change).unwrap_or_else(|| item.clone());
    if is_text(&item) {
        mirrored_text(item)
    } else {
        item
    }
}

/// A text with `mirror` added to its justification, or taken away.
fn mirrored_text(item: Sexpr) -> Sexpr {
    let mut items = item.items().to_vec();
    if !items.iter().any(|i| i.tag() == Some("effects")) {
        items.push(node("effects", vec![node("font", vec![node("size", vec![num(1.27), num(1.27)])])]));
    }
    for effects in items.iter_mut().filter(|i| i.tag() == Some("effects")) {
        let mut parts = effects.items().to_vec();
        let mut words: Vec<Sexpr> = effects.child("justify").map(|j| j.args().to_vec()).unwrap_or_default();
        let before = words.len();
        words.retain(|w| w.text() != Some("mirror"));
        if words.len() == before {
            words.push(atom("mirror"));
        }
        parts.retain(|p| p.tag() != Some("justify"));
        if !words.is_empty() {
            // Between the font and what else there is, as KiCad has it.
            parts.insert(2.min(parts.len()), node("justify", words));
        }
        *effects = Sexpr::List(parts);
    }
    Sexpr::List(items)
}

/// The item with the angle of its `(at x y angle)` put through `turn`.
fn turned(item: Sexpr, turn: impl Fn(f64) -> f64) -> Sexpr {
    if !(is_text(&item) || item.tag() == Some("pad")) {
        return item;
    }
    let items = item.items().iter().map(|i| {
        if i.tag() != Some("at") {
            return i.clone();
        }
        let mut at: Vec<Sexpr> = i.items().iter().filter(|a| !matches!(a, Sexpr::Atom(a) if a == "unlocked")).take(3).cloned().collect();
        let angle = r6(norm_deg(turn(i.arg_f64(2).unwrap_or(0.0))));
        if angle != 0.0 {
            at.push(num(angle));
        }
        Sexpr::List(at)
    });
    Sexpr::List(items.collect())
}

/// Where a zone of a footprint is: KiCad stores its corners in board coordinates.
fn moved_zone(item: &Sexpr, to: &dyn Fn(f64, f64) -> (f64, f64)) -> Sexpr {
    let change = |i: Sexpr| {
        if i.tag() != Some("xy") {
            return Some(i);
        }
        let (x, y) = to(i.arg_f64(0).unwrap_or(0.0), i.arg_f64(1).unwrap_or(0.0));
        Some(node("xy", vec![num(r6(x)), num(r6(y))]))
    };
    rewrite(item, &change).unwrap_or_else(|| item.clone())
}

/// The place of a footprint in a board file: position, angle counter-clockwise, and whether it is
/// on the back.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub back: bool,
}

impl Place {
    pub(crate) const LIBRARY: Place = Place { x: 0.0, y: 0.0, angle: 0.0, back: false };

    /// A footprint on the back is stored flipped top to bottom.
    pub(crate) fn flip(self, y: f64) -> f64 {
        if self.back {
            -y
        } else {
            y
        }
    }

    pub(crate) fn xy(self, tag: &str, x: f64, y: f64) -> Sexpr {
        nums(tag, &[r6(x), r6(self.flip(y))])
    }

    /// An item of a footprint on a board, as it would be in a library.
    pub(crate) fn to_library(self, item: &Sexpr) -> Sexpr {
        let (s, c) = self.angle.to_radians().sin_cos();
        let item = if item.tag() == Some("zone") {
            moved_zone(item, &|x, y| {
                let (x, y) = (x - self.x, y - self.y);
                (x * c - y * s, x * s + y * c)
            })
        } else {
            item.clone()
        };
        let text = is_text(&item);
        let item = if self.back { flipped(&item) } else { item };
        turned(item, |a| match (self.back, text) {
            (false, _) => a - self.angle,
            (true, true) => 180.0 + self.angle - a,
            (true, false) => self.angle - a,
        })
    }

    /// The reverse of [`Place::to_library`].
    pub(crate) fn to_board(self, item: &Sexpr) -> Sexpr {
        let text = is_text(item);
        let item = if self.back { flipped(item) } else { item.clone() };
        if item.tag() == Some("zone") {
            let (s, c) = self.angle.to_radians().sin_cos();
            return moved_zone(&item, &|x, y| (self.x + x * c + y * s, self.y - x * s + y * c));
        }
        turned(item, |a| match (self.back, text) {
            (false, _) => a + self.angle,
            (true, true) => 180.0 + self.angle - a,
            (true, false) => self.angle - a,
        })
    }
}

/// Things that are named in a note, with how many there are.
#[derive(Default)]
pub(crate) struct Count(BTreeMap<&'static str, usize>);

impl Count {
    pub(crate) fn add(&mut self, what: &'static str) {
        *self.0.entry(what).or_default() += 1;
    }

    /// `3 texts, 1 dimensions`
    pub(crate) fn list(&self) -> Option<String> {
        (!self.0.is_empty()).then(|| self.0.iter().map(|(what, n)| format!("{n} {what}")).collect::<Vec<_>>().join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The footprint of the test as KiCad 10 itself writes it: at (100, 50), turned and flipped.
    #[test]
    fn items_come_from_the_board_and_go_back_as_kicad_has_them() {
        let library = [
            r#"(fp_text user "T" (at 3 1 90) (layer "F.SilkS") (effects (font (size 1 1)) (justify left bottom)))"#,
            r#"(fp_text user "K" (at 3 2) (layer "F.Fab") (effects (font (size 1 1))))"#,
            r#"(pad "1" smd rect (at 1 3 30) (size 1 2) (layers "F.Cu" "F.Mask"))"#,
            r#"(zone (layer "F.Cu") (polygon (pts (xy 4 4) (xy 6 4) (xy 6 7))))"#,
            r#"(model "x.step" (offset (xyz 1 2 3)))"#,
        ];
        let turned = [
            r#"(fp_text user "T" (at 3 1 120) (layer "F.SilkS") (effects (font (size 1 1)) (justify left bottom)))"#,
            r#"(fp_text user "K" (at 3 2 30) (layer "F.Fab") (effects (font (size 1 1))))"#,
            r#"(pad "1" smd rect (at 1 3 60) (size 1 2) (layers "F.Cu" "F.Mask"))"#,
            r#"(zone (layer "F.Cu") (polygon (pts (xy 105.464102 51.464102) (xy 107.196152 50.464102) (xy 108.696152 53.062178))))"#,
            library[4],
        ];
        let flipped = [
            r#"(fp_text user "T" (at 3 -1 120) (layer "B.SilkS") (effects (font (size 1 1)) (justify left bottom mirror)))"#,
            r#"(fp_text user "K" (at 3 -2 210) (layer "B.Fab") (effects (font (size 1 1)) (justify mirror)))"#,
            r#"(pad "1" smd rect (at 1 -3) (size 1 2) (layers "B.Cu" "B.Mask"))"#,
            r#"(zone (layer "B.Cu") (polygon (pts (xy 101.464102 44.535898) (xy 103.196152 43.535898) (xy 101.696152 40.937822))))"#,
            library[4],
        ];
        for (back, placed) in [(false, turned), (true, flipped)] {
            let place = Place { x: 100.0, y: 50.0, angle: 30.0, back };
            for (lib, board) in library.iter().zip(placed) {
                let (lib, board) = (sexpr::parse(lib).unwrap(), sexpr::parse(board).unwrap());
                assert_eq!(line(&place.to_board(&lib)), line(&board));
                assert!(same(&[place.to_library(&board)], std::slice::from_ref(&lib)), "{}", line(&place.to_library(&board)));
            }
        }
    }

    #[test]
    fn kept_items_have_no_ids_and_compare_in_any_order() {
        let item = sexpr::parse(r#"(gr_line (start 0 0) (end 1 0) (net "GND") (fill no) (uuid "a"))"#).unwrap();
        assert_eq!(line(&clean(&item, false)), "(gr_line (start 0 0) (end 1 0) (fill none))");
        assert_eq!(line(&clean(&item, true)), r#"(gr_line (start 0 0) (end 1 0) (net "GND") (fill none))"#);
        let (a, b) = (sexpr::parse("(a 1 0.99999999)").unwrap(), sexpr::parse(r#"(b "x\"y")"#).unwrap());
        assert!(same(&[a.clone(), b.clone()], &[b.clone(), sexpr::parse("(a 1 1)").unwrap()]));
        let mut foreign = Foreign::new();
        write(&mut foreign, KICAD, &[a.clone(), b.clone()]);
        assert_eq!(read(&foreign, KICAD), [a, b]);
        write(&mut foreign, KICAD, &[]);
        assert!(foreign.is_empty());
    }
}

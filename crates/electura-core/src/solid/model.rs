//! Which 3D models a footprint has, and where they stand on it.
//!
//! A project keeps the names of its models and not the models. What a name leads to is for the host to
//! find: in the folder of KiCad's models, or among those the user chose. Nothing here reads a file.
//!
//! In this order: the models chosen in Electura, those of the KiCad file that the component or its
//! footprint came from, and else the one KiCad's library names like the footprint.

use super::{Body, Frame, Loop, Material, Placement, Profile, Solid};
use crate::sexpr::{self, Sexpr};
use crate::{BoardComponent, Footprint, FootprintModel};
use std::collections::BTreeMap;

/// Models on one footprint.
const MOST: usize = 16;

/// The models that `comp` shows, or its footprint when it has none of its own. An empty list stands for
/// the simple body.
pub fn models(fp: &Footprint, comp: Option<&BoardComponent>) -> Vec<FootprintModel> {
    if let Some(own) = &fp.models {
        return own.iter().take(MOST).filter(|m| numbers(m)).cloned().collect();
    }
    // What came from KiCad keeps its models in KiCad's own words (`electura-kicad`).
    if let Some(list) = comp.and_then(|c| c.foreign.get("kicad-footprint")) {
        return kept(list);
    }
    let imported = kept_in(&fp.foreign, "kicad");
    if !imported.is_empty() {
        return imported;
    }
    let mut id = fp.id.strip_prefix("kicad:").unwrap_or(&fp.id).split(':');
    match (id.next(), id.next(), id.next()) {
        (Some(library), Some(name), None) if !fp.id.starts_with("user:") => clean(&format!("{library}.3dshapes/{name}.step")).map(FootprintModel::new).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn kept_in(foreign: &BTreeMap<String, Vec<String>>, key: &str) -> Vec<FootprintModel> {
    foreign.get(key).map(|l| kept(l)).unwrap_or_default()
}

fn kept(list: &[String]) -> Vec<FootprintModel> {
    list.iter().filter(|t| t.starts_with("(model")).take(MOST).filter_map(|t| of_node(&sexpr::parse(t).ok()?)).collect()
}

/// A `(model …)` item of a KiCad footprint. One that is hidden there is none.
pub fn of_node(node: &Sexpr) -> Option<FootprintModel> {
    if node.child_text("hide") == Some("yes") || node.has_flag("hide") {
        return None;
    }
    let triple = |name: &str| -> Option<[f64; 3]> {
        let v: Vec<f64> = node.child(name)?.child("xyz")?.args().iter().filter_map(Sexpr::as_f64).collect();
        v.try_into().ok()
    };
    let m = FootprintModel {
        file: clean(node.arg_text(0)?)?,
        // KiCad 5 had inches here, under another name.
        offset: triple("offset").or_else(|| triple("at").map(|v| v.map(|c| c * 25.4))).unwrap_or([0.0; 3]),
        rotate: triple("rotate").unwrap_or([0.0; 3]),
        scale: triple("scale").unwrap_or([1.0; 3]),
    };
    numbers(&m).then_some(m)
}

fn numbers(m: &FootprintModel) -> bool {
    let fine = |v: &[f64; 3], most: f64| v.iter().all(|c| c.abs() <= most);
    fine(&m.offset, 1e4) && fine(&m.rotate, 1e6) && fine(&m.scale, 1e3) && m.scale.iter().all(|s| *s != 0.0)
}

/// The name of a model as a path within a folder of models, whatever a file says in front of it:
/// `${KICAD9_3DMODEL_DIR}/Package_SO.3dshapes/SO-8.wrl` is `Package_SO.3dshapes/SO-8.step`. A file
/// elsewhere goes by its own name. `None` for what is no model that can be read.
pub fn clean(path: &str) -> Option<String> {
    let mut parts = path.rsplit(['/', '\\']);
    let file = parts.next()?;
    let (name, ending) = file.rsplit_once('.')?;
    let ending = match ending.to_ascii_lowercase().as_str() {
        // The same model as a picture.
        "wrl" | "step" | "stpz" | "wrz" => "step",
        "stp" => "stp",
        _ => return None,
    };
    let fine = |t: &str| !t.is_empty() && !t.starts_with('.') && t.len() <= 200 && !t.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c));
    let folder = parts.next().filter(|f| f.ends_with(".3dshapes"));
    (fine(name) && folder.is_none_or(fine)).then(|| folder.map_or(String::new(), |f| format!("{f}/")) + name + "." + ending)
}

/// How a model stands on its footprint, apart from its scale.
pub fn placement(m: &FootprintModel) -> Placement {
    let [a, b, c] = m.rotate.map(|d| -d.to_radians());
    let turn = |v: [f64; 3]| {
        let [x, y, z] = v;
        let (y, z) = (y * a.cos() - z * a.sin(), y * a.sin() + z * a.cos());
        let (x, z) = (x * b.cos() + z * b.sin(), z * b.cos() - x * b.sin());
        [x * c.cos() - y * c.sin(), x * c.sin() + y * c.cos(), z]
    };
    Placement { o: m.offset, x: turn([1.0, 0.0, 0.0]), y: turn([0.0, 1.0, 0.0]) }
}

/// The box around a model where it stands on its footprint; `size` is that of its file.
pub fn extent(m: &FootprintModel, size: [[f64; 3]; 2]) -> [[f64; 3]; 2] {
    let place = placement(m);
    let corners = (0..8).map(|k| place.point(std::array::from_fn(|i| size[k >> i & 1][i] * m.scale[i])));
    corners.fold([[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]], |[lo, hi], p| [std::array::from_fn(|i| lo[i].min(p[i])), std::array::from_fn(|i| hi[i].max(p[i]))])
}

/// A block for a model on a footprint that has no body of its own, such as a mounting hole.
pub(super) fn block([lo, hi]: [[f64; 3]; 2]) -> Option<Body> {
    if !(0..3).all(|i| hi[i] - lo[i] > 1e-3) {
        return None;
    }
    let points = vec![[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]];
    let solid = Solid { frame: Frame::level(lo[2]), profile: Profile { outline: Loop::Points(points), holes: Vec::new() }, length: hi[2] - lo[2], material: Material::Epoxy };
    Some(Body { solids: vec![solid], height: hi[2].max(0.0), below: (-lo[2]).max(0.0), basis: super::body::Basis::Model, room: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lead_to_a_file_within_a_folder() {
        assert_eq!(clean("${KICAD9_3DMODEL_DIR}/Package_SO.3dshapes/SO-8.wrl").as_deref(), Some("Package_SO.3dshapes/SO-8.step"));
        assert_eq!(clean("C:\\parts\\My Part.STP").as_deref(), Some("My Part.stp"));
        assert_eq!(clean("/a/b/c.step").as_deref(), Some("c.step"));
        for bad in ["", "x", "../..", "a/..step", "x.3dshapes/", "x.3dshapes/a:b.step", "x.exe", "a\n.step"] {
            assert_eq!(clean(bad), None, "{bad}");
        }
        assert_eq!(clean("../../x.3dshapes/../etc.step").as_deref(), Some("etc.step"));
    }

    #[test]
    fn models_in_their_order() {
        let mut fp = Footprint { id: "kicad:Package_SO:SO-8".into(), ..Default::default() };
        let files = |fp: &Footprint, c: Option<&BoardComponent>| models(fp, c).into_iter().map(|m| m.file).collect::<Vec<_>>();
        assert_eq!(files(&fp, None), ["Package_SO.3dshapes/SO-8.step"]);
        fp.foreign.insert("kicad".into(), vec!["(tags \"x\")".into(), "(model \"${X}/A.3dshapes/B.wrl\" (offset (xyz 1 2 3)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 90)))".into(), "(model \"b.step\" (hide yes))".into()]);
        assert_eq!(models(&fp, None), [FootprintModel { offset: [1.0, 2.0, 3.0], rotate: [0.0, 0.0, 90.0], ..FootprintModel::new("A.3dshapes/B.step") }]);
        let mut comp = BoardComponent::default();
        comp.foreign.insert("kicad-footprint".into(), vec!["(model \"c.step\")".into()]);
        assert_eq!(files(&fp, Some(&comp)), ["c.step"]);
        fp.models = Some(vec![]);
        assert!(files(&fp, Some(&comp)).is_empty(), "the simple body was asked for");
    }

    #[test]
    fn a_model_is_turned_as_in_kicad() {
        let m = FootprintModel { offset: [1.0, 0.0, 0.0], rotate: [0.0, 0.0, 90.0], scale: [2.0, 1.0, 1.0], ..FootprintModel::new("x.step") };
        // Clockwise from above: what pointed to the right points down.
        let [lo, hi] = extent(&m, [[0.0; 3], [1.0, 0.5, 3.0]]);
        assert!([lo[0] - 1.0, lo[1] + 2.0, lo[2], hi[0] - 1.5, hi[1], hi[2] - 3.0].iter().all(|v| v.abs() < 1e-9), "{lo:?} {hi:?}");
    }
}

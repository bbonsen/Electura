//! The shape of the board through the commands, and in everything that is made of it.

use electura_api::{call, run_job};
use serde_json::{json, Value};

/// 60 × 40 mm with round corners, one of them cut off, a bent side, a round hole and a slot.
fn board() -> Value {
    let mut p: Value = serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap();
    p["board"] = json!({ "outline": [[0, 0], [60, 0], [60, 40], [0, 40]], "components": [], "tracks": [], "vias": [], "zones": [] });
    let edits = json!([{ "do": "fillet", "radius": 4 }, { "do": "chamfer", "length": 3, "corners": [2] }, { "do": "arc", "side": 3, "angle": 40 }]);
    let p = call("shape.edit", &json!({ "project": p, "of": "outline", "edits": edits })).unwrap()["project"].take();
    let p = call("shape.make", &json!({ "project": p, "kind": "circle", "at": [20, 20], "d": 6 })).unwrap()["project"].take();
    call("shape.make", &json!({ "project": p, "kind": "slot", "from": [30, 20], "to": [40, 20], "d": 2 })).unwrap()["project"].take()
}

#[test]
fn a_corner_is_changed_and_says_what_it_got() {
    let p = board();
    assert_eq!(p["board"]["outlineShape"], json!({ "corners": [{ "at": 0, "fillet": 4.0 }, { "at": 1, "fillet": 4.0 }, { "at": 2, "chamfer": 3.0 }, { "at": 3, "fillet": 4.0 }], "arcs": [{ "at": 3, "angle": 40.0 }] }));
    let rings = call("shape.read", &json!({ "project": p })).unwrap()["rings"].take();
    assert_eq!(rings.as_array().unwrap().len(), 3);
    assert_eq!(rings[1]["circle"], json!({ "at": [20.0, 20.0], "d": 6.0 }));
    assert_eq!(rings[2]["slot"]["d"], 2.0);
    // A radius that does not fit is kept as asked, and limited.
    let r = call("shape.edit", &json!({ "ring": { "pts": [[0, 0], [60, 0], [60, 40], [0, 40]] }, "edits": [{ "do": "fillet", "radius": 50 }] })).unwrap();
    assert_eq!(r["corners"][0]["cut"], json!({ "fillet": 50.0 }));
    assert!((r["corners"][0]["size"].as_f64().unwrap() - 20.0).abs() < 1e-9);
    // By one cut-out; taking the shape off leaves no trace in the file.
    let r = call("shape.edit", &json!({ "project": p, "of": "outline", "edits": [{ "do": "sharp" }, { "do": "straight", "side": 3 }] })).unwrap();
    assert!(r["project"]["board"].get("outlineShape").is_none());
}

#[test]
fn what_is_wrong_is_said() {
    let p = board();
    let said = |args: Value| call("shape.edit", &args).unwrap_err();
    assert!(said(json!({ "project": p, "of": 7, "edits": [] })).contains("there is no cut-out 7"));
    assert!(said(json!({ "project": p, "of": "zone", "edits": [] })).contains("'of' is 'outline'"));
    assert!(said(json!({ "project": p, "of": "outline", "edits": [{ "do": "sharp" }, { "do": "fillet", "radius": -1 }] })).starts_with("edit 2: the radius has to be larger than 0"));
    assert!(call("shape.make", &json!({ "kind": "circle", "at": [0, 0], "d": 0 })).is_err());
    assert!(call("shape.make", &json!({ "kind": "rect", "from": [0, 0], "to": [0, 5] })).is_err());
}

/// The 3D view, the STEP file and the fabrication files have the curve.
#[test]
fn what_is_made_has_the_curve() {
    let p = board();
    let step = call("export.step", &json!({ "project": p })).unwrap();
    let text = step["text"].as_str().unwrap();
    let radii: Vec<f64> = text.lines().filter_map(|l| l.split_once("CYLINDRICAL_SURFACE(")?.1.trim_end_matches(");").rsplit(',').next()?.parse().ok()).collect();
    for (r, n) in [(4.0, 3), (3.0, 1), (1.0, 2)] {
        assert!(radii.iter().filter(|x| (*x - r).abs() < 1e-4).count() >= n, "{n} of radius {r}: {radii:?}");
    }
    let built = run_job("solid.board", &json!({ "project": p }), |_| {}).unwrap();
    assert!(built["box"][0].as_f64().unwrap() < -3.0, "the bent side reaches out: {}", built["box"]);
}

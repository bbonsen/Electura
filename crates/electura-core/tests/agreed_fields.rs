//! The model fields agreed in ARCHITECTURE.md, section 4: they survive opening and saving, and a
//! project that does not use them does not mention them.

#![recursion_limit = "256"]

use electura_core::{erc, Project};
use serde_json::{json, Value};

/// Every agreed field, set to something other than its default.
fn full() -> Value {
    json!({
        "format": "electura-project", "version": 1, "name": "Fields", "root": "s1",
        "sheets": [{
            "id": "s1", "name": "Main", "wires": [], "labels": [], "blocks": [], "flags": [], "texts": [
                { "id": "x1", "x": 1.0, "y": 2.0, "text": "Plain", "size": 5.0 },
                { "id": "x2", "x": 1.0, "y": 2.0, "text": "Up", "size": 6.9, "rot": 270, "align": "middle", "valign": "end", "bold": true, "italic": true, "color": "#c20000", "lineHeight": 1.17, "foreign": { "kicad": ["(href \"x\")"] } }
            ],
            "drawings": [
                { "id": "q1", "t": "line", "pts": [[0.0, 0.0], [9.0, 9.0]] },
                { "id": "q2", "t": "line", "pts": [[0.0, 0.0], [9.0, 9.0], [0.0, 9.0]], "closed": true, "width": 2.0, "dash": "dashDotDot", "color": "#00783c80", "fill": "solid", "fillColor": "#ffff00", "foreign": { "kicad": ["(locked yes)"] } },
                { "id": "q3", "t": "curve", "pts": [[0.0, 0.0], [1.0, 1.0], [2.0, 1.0], [3.0, 0.0]], "dash": "dot" },
                { "id": "q4", "t": "rect", "x": 0.0, "y": 0.0, "w": 9.0, "h": 5.0, "r": 1.0, "fill": "hatchBack" },
                { "id": "q5", "t": "circle", "cx": 0.0, "cy": 0.0, "r": 9.0, "width": 0.0, "fill": "body" },
                { "id": "q6", "t": "arc", "cx": 0.0, "cy": 0.0, "r": 9.0, "a1": 0.0, "a2": 90.0 },
                { "id": "q7", "t": "box", "x": 0.0, "y": 0.0, "w": 90.0, "h": 50.0, "words": { "text": "Boxed", "size": 6.9, "align": "middle", "valign": "middle", "rot": 270, "bold": true, "italic": true, "color": "#c20000", "margins": [1.0, 2.0, 3.0, 4.0], "foreign": { "kicad": ["(x)"] } } },
                { "id": "q8", "t": "table", "x": 0.0, "y": 0.0, "cols": [20.0, 30.0], "rows": [10.0], "border": true, "header": true, "rowLines": true, "colLines": true, "inner": { "width": 0.5, "dash": "dash", "color": "#c20000" }, "cells": [{ "text": "Both", "size": 5.0, "span": [2, 1], "fill": "solid", "fillColor": "#ffff00" }, { "size": 5.0, "span": [0, 0] }] },
                { "id": "q9", "t": "picture", "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0, "picture": "0123" }
            ],
            "parts": [{
                "id": "p1", "symbol": "x:U", "x": 0.0, "y": 0.0, "rot": 0, "mirror": false, "unit": 1, "ref": "U1", "value": "",
                "props": { "power": "0.5", "rth": "40", "current": "0.12", "model": "BC547", "modelPins": "1=3, 2=2, 3=1", "modelValues": "gain=300" }
            }]
        }],
        "symbols": {}, "footprints": {
            "x:Hole": { "id": "x:Hole", "name": "Hole", "pads": [], "graphics": [], "models": [{ "file": "X.3dshapes/Hole.step", "offset": [1.0, 0.0, 0.5], "rotate": [0.0, 0.0, 90.0], "scale": [2.0, 1.0, 1.0] }, { "file": "Plain.step" }] },
            "x:Plain": { "id": "x:Plain", "name": "Plain", "pads": [], "graphics": [], "models": [] }
        },
        "pictures": { "0123": { "kind": "png", "data": "iVBORw0KGgo=" } },
        "meta": { "repository": "owner/name", "fab": "jlcpcb" },
        "safety": {
            "standard": "iec61508",
            "goals": [{ "id": "g1", "name": "Stops in time", "target": "2", "lowDemand": true, "element": "A", "architecture": "1oo2", "beta": 7.0, "betaDetected": 3.0 }],
            "mission": { "environment": "fixed", "quality": "military", "lifetime": 20000.0, "proofTest": 4380.0, "repair": 24.0, "restoration": 12.0 },
            "mechanisms": [{ "id": "m1", "name": "Watchdog", "coverage": 90.0, "latentCoverage": 60.0 }],
            "parts": { "/|p1": {
                "class": "ic-linear-100", "rate": 12.5, "basis": "own", "source": "Maker",
                "modes": [{ "name": "No output", "share": 100.0, "effects": { "g1": { "kind": "violates", "mechanism": "m1", "reportedBy": "m1", "note": "Why", "suggested": true } } }],
                "checked": { "value": "x", "mpn": "ABC", "footprint": "a:b" }
            } }
        },
        "simulation": {
            "sources": [
                { "id": "sim1", "name": "V1", "at": "/|p1|1", "to": "/|p1|2", "offset": [-20.0, 0.0], "wave": { "kind": "steady", "value": 5.0 }, "resistance": 0.5, "off": true },
                { "id": "sim2", "name": "I1", "at": "/|p1|1", "current": true, "wave": { "kind": "sine", "offset": 1.0, "amplitude": 2.0, "frequency": 50.0, "phase": 90.0, "delay": 0.1 } },
                { "id": "sim3", "name": "V2", "at": "/|p1|1", "wave": { "kind": "square", "low": 0.0, "high": 5.0, "frequency": 1000.0, "duty": 25.0, "delay": 0.1, "edge": 1e-6 } },
                { "id": "sim4", "name": "V3", "at": "/|p1|1", "wave": { "kind": "step", "from": 0.0, "to": 5.0, "at": 0.001, "edge": 1e-6 } },
                { "id": "sim5", "name": "V4", "at": "/|p1|1", "wave": { "kind": "points", "points": [[0.0, 0.0], [1.0, 5.0]] } }
            ],
            "probes": [{ "id": "sim6", "name": "Supply", "at": "/|p1|1", "to": "/|p1|2", "offset": [10.0, 0.0], "current": true }],
            "models": { "BC547": { "file": "bc547.lib", "text": ".model BC547 NPN(BF=300)" } },
            "run": {
                "kind": "frequency",
                "time": { "length": 0.01, "step": 1e-5, "fromOff": true },
                "sweep": { "what": "sim1", "from": 1.0, "to": 10.0, "points": 50, "log": true },
                "frequency": { "from": 10.0, "to": 1e5, "perDecade": 20, "input": "sim1" },
                "temperature": 60.0, "ground": "AGND"
            }
        },
        "layouts": [{ "id": "l1", "board": {
            "name": "Small", "outline": [],
            "stackup": { "copper": [{ "name": "Top", "thicknessUm": 35.0 }], "thickness": 0.8 },
            "rules": {
                "clearance": 0.2, "trackWidth": 0.25, "minTrackWidth": 0.15, "viaDiameter": 0.6, "viaDrill": 0.3, "minDrill": 0.3,
                "minAnnularRing": 0.13, "edgeClearance": 0.3, "componentClearance": 0.25
            },
            "components": [], "tracks": [], "vias": [], "zones": []
        } }],
        "configurations": [{ "id": "g1", "name": "Full" }, { "id": "g2", "name": "Small, no U1", "layout": "l1", "fitted": { "/|p1": false }, "foreign": { "kicad": { "/|p1": ["(in_bom no)"] } } }],
        "board": {
            "name": "Large", "omitted": ["/|p1"],
            "outline": [[0.0, 0.0], [50.0, 0.0], [50.0, 40.0], [0.0, 40.0]],
            "cutouts": [[[10.0, 10.0], [20.0, 10.0], [20.0, 20.0]]],
            "outlineShape": { "corners": [{ "at": 0, "fillet": 3.0 }, { "at": 2, "chamfer": 1.5 }], "arcs": [{ "at": 1, "angle": 90.0 }] },
            "cutoutShapes": [{ "corners": [{ "at": 1, "fillet": 0.5 }] }],
            "keepouts": [{ "id": "k1", "layers": [0, 1], "outline": [[1.0, 1.0], [5.0, 1.0], [5.0, 5.0]], "tracks": true, "vias": true, "copper": true, "components": true }],
            "drawings": [
                { "id": "d1", "layer": "silk-top", "width": 0.2, "t": "line", "pts": [[1.0, 1.0], [2.0, 2.0]] },
                { "id": "d2", "layer": "silk-bottom", "t": "text", "x": 3.0, "y": 4.0, "text": "Rev A", "size": 1.5, "anchor": "start" }
            ],
            "stackup": { "copper": [{ "name": "Top", "thicknessUm": 35.0 }, { "name": "Bottom", "thicknessUm": 35.0 }], "thickness": 1.6 },
            "rules": {
                "clearance": 0.2, "trackWidth": 0.25, "minTrackWidth": 0.15, "viaDiameter": 0.6, "viaDrill": 0.3, "minDrill": 0.3,
                "minAnnularRing": 0.13, "edgeClearance": 0.3, "componentClearance": 0.25,
                "holeClearance": 0.25, "silkClearance": 0.1, "cutter": 0.8,
                "pairs": [{ "name": "USB", "nets": ["D+", "D-"], "width": 0.2, "gap": 0.15 }],
                "lengths": [{ "nets": ["CLK", "DATA"], "target": 42.0, "tolerance": 0.5 }, { "nets": ["A", "B"], "tolerance": 1.0 }],
                "teardrops": { "length": 0.5, "maxLength": 1.0, "width": 1.0, "maxWidth": 2.0 },
                "classes": { "Power": { "nets": ["V*"], "teardrops": { "off": true, "length": 0.5, "maxLength": 1.0, "width": 1.0, "maxWidth": 2.0, "curved": true } } }
            },
            "components": [{ "ref": "H1", "footprint": "x:Hole", "x": 3.0, "y": 3.0, "rot": 0.0, "side": "top", "free": true }],
            "tracks": [{ "id": "t1", "net": "CLK", "layer": 0, "width": 0.25, "pts": [[1.0, 1.0], [2.0, 1.0]], "arcs": [{ "at": 0, "angle": -90.0 }], "auto": true }],
            "vias": [{ "id": "v1", "net": "CLK", "x": 2.0, "y": 1.0, "diameter": 0.6, "drill": 0.3, "from": 0, "to": 1, "auto": true }],
            "zones": [{
                "id": "z1", "net": "GND", "layer": 1, "outline": [[0.0, 0.0], [9.0, 0.0], [9.0, 9.0]],
                "clearance": 0.3, "priority": 2, "thermal": { "gap": 0.25, "bridge": 0.4 }, "locked": true
            }]
        }
    })
}

#[test]
fn every_agreed_field_is_kept_when_a_file_is_opened_and_saved() {
    let file = full();
    let project: Project = serde_json::from_value(file.clone()).unwrap();
    assert_eq!(serde_json::to_value(&project).unwrap(), file);
    let _ = erc::check(&project); // and does not get in the way of anything
}

#[test]
fn a_file_without_arcs_in_tracks_is_saved_byte_for_byte_as_it_was() {
    let mut old = full();
    old["board"]["tracks"][0].as_object_mut().unwrap().remove("arcs");
    let text = serde_json::to_string(&serde_json::from_value::<Project>(old).unwrap()).unwrap();
    assert!(text.contains(r#""pts":[[1.0,1.0],[2.0,1.0]],"auto":true}"#), "{text}");
    assert_eq!(serde_json::to_string(&serde_json::from_str::<Project>(&text).unwrap()).unwrap(), text);
}

#[test]
fn fields_that_are_not_used_stay_out_of_the_file() {
    let agreed = ["cutouts", "outlineShape", "cutoutShapes", "cutter", "keepouts", "drawings", "free", "priority", "thermal", "locked", "auto", "arcs", "teardrops", "pairs", "lengths", "holeClearance", "silkClearance", "meta", "layouts", "configurations", "omitted", "simulation", "pictures", "rot", "align", "valign", "bold", "italic", "color", "lineHeight", "foreign"];
    // A file from before the fields existed.
    let mut old = full();
    fn strip(v: &mut Value, keys: &[&str]) {
        match v {
            Value::Object(o) => {
                o.retain(|k, _| !keys.contains(&k.as_str()));
                o.values_mut().for_each(|v| strip(v, keys));
            }
            Value::Array(a) => a.iter_mut().for_each(|v| strip(v, keys)),
            _ => {}
        }
    }
    strip(&mut old, &agreed);
    old["sheets"][0]["parts"][0]["rot"] = json!(0); // parts always had one
    old["board"]["components"][0]["rot"] = json!(0.0);
    old["board"]["zones"][0].as_object_mut().unwrap().remove("clearance");
    old["board"].as_object_mut().unwrap().remove("name");
    let project: Project = serde_json::from_value(old.clone()).expect("older files keep opening");
    assert_eq!(serde_json::to_value(&project).unwrap(), old, "and are saved without the new fields");
}

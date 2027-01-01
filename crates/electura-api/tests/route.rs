//! Interactive routing through the command surface.

use electura_api::call;
use serde_json::{json, Value};

/// A board with a track of A, one of B above it, and a layout of its own for `lite`.
fn project() -> Value {
    let track = |id: &str, net: &str, y: f64| json!({ "id": id, "net": net, "layer": 0, "width": 0.25, "pts": [[10.0, y], [40.0, y]] });
    let board = json!({
        "outline": [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]],
        "tracks": [track("t1", "A", 20.0), track("t2", "B", 22.0)],
    });
    let mut p = call("project.new", &json!({ "title": "Routing" })).unwrap();
    p["board"] = board.clone();
    p["layouts"] = json!([{ "id": "l1", "board": board }]);
    p["configurations"] = json!([{ "id": "lite", "name": "Lite", "layout": "l1" }]);
    p
}

#[test]
fn a_track_step_by_step() {
    let p = project();
    let s = call("route.begin", &json!({ "project": p, "kind": "track", "at": [40.0, 20.0], "net": "A", "layer": 0 })).unwrap();
    assert_eq!((&s["at"], &s["layer"], &s["nets"], &s["lengths"]), (&json!([[40.0, 20.0]]), &json!(0), &json!(["A"]), &json!([30.0])));
    let step = |more: Value| {
        let mut args = json!({ "session": s["session"] });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        call("route.step", &args).unwrap()
    };
    let first = step(json!({ "to": [45.0, 20.0], "via": true, "place": true }));
    assert_eq!((&first["blocked"], &first["layer"], &first["placed"]), (&Value::Null, &json!(1), &json!(1)));
    let second = step(json!({ "to": [45.0, 30.0], "place": true }));
    assert_eq!(second["patch"]["tracks"].as_array().unwrap().len(), 2);
    let back = call("route.back", &json!({ "session": s["session"] })).unwrap();
    assert_eq!((back["placed"].as_u64(), back["patch"]["tracks"].as_array().unwrap().len()), (Some(1), 1));
    let done = call("route.finish", &json!({ "session": s["session"] })).unwrap();
    assert_eq!(done["patch"]["vias"].as_array().unwrap().len(), 1);
    let gone = call("route.step", &json!({ "session": s["session"], "to": [1, 1] })).unwrap_err();
    assert!(gone.starts_with("there is no session"), "{gone}");
}

#[test]
fn a_whole_track_in_one_call_and_in_a_layout() {
    let p = project();
    let args = json!({ "project": p, "config": "lite", "kind": "track", "at": [10.0, 20.0], "net": "A", "path": [{ "to": [20.0, 21.6] }, { "to": [30.0, 30.0], "via": true }] });
    let r = call("route.run", &args).unwrap();
    assert_eq!(r["blocked"], Value::Null);
    assert_eq!(r["project"]["board"]["tracks"], p["board"]["tracks"], "the first layout is not touched");
    let board = &r["project"]["layouts"][0]["board"];
    assert_eq!(r["made"].as_array().unwrap().len(), 2, "a track and a via");
    assert_eq!(board["vias"].as_array().unwrap().len(), 1);
    let lengths = call("route.lengths", &json!({ "project": r["project"], "config": "lite" })).unwrap();
    assert!((lengths["nets"]["A"].as_f64().unwrap() - r["lengths"][0].as_f64().unwrap()).abs() < 1e-6);

    let long = call("route.run", &json!({ "project": p, "kind": "tune", "id": "t1", "target": 33.5, "at": [10.0, 20.0], "path": [{ "to": [40.0, 20.0] }] })).unwrap();
    assert!((long["lengths"][0].as_f64().unwrap() - 33.5).abs() < 1e-4);
    let moved = call("route.run", &json!({ "project": p, "kind": "drag", "id": "t2", "at": [25.0, 22.0], "path": [{ "to": [25.0, 25.0] }] })).unwrap();
    assert_eq!(moved["project"]["board"]["tracks"][1]["pts"][1], json!([13.0, 25.0]));
}

#[test]
fn what_is_in_the_way_is_said_and_nothing_changes() {
    let mut p = project();
    p["board"]["tracks"][1]["locked"] = json!(true);
    p["board"]["tracks"][1]["pts"] = json!([[0.3, 22.0], [59.7, 22.0]]);
    let r = call("route.run", &json!({ "project": p, "kind": "track", "at": [10.0, 20.0], "net": "A", "path": [{ "to": [20.0, 19.0] }, { "to": [20.0, 30.0] }] })).unwrap();
    assert_eq!((&r["blocked"]["why"], &r["blocked"]["step"], &r["blocked"]["items"][0]["item"]), (&json!("A locked track on B is in the way."), &json!(1), &json!("t:t2")));
    assert_eq!(r["project"]["board"]["tracks"], p["board"]["tracks"]);
    let bad = |args: Value| call("route.begin", &args).unwrap_err();
    assert_eq!(bad(json!({ "project": p, "kind": "drag", "at": [0, 0], "id": "t2" })), "the track is locked");
    assert_eq!(bad(json!({ "project": p, "kind": "pair", "at": [0, 0], "net": "A" })), "'A' is not part of a differential pair");
    assert_eq!(bad(json!({ "project": p, "kind": "fly", "at": [0, 0] })), "unknown kind 'fly': track, pair, drag or tune");
}

#[test]
fn corners_get_a_radius_and_what_does_not_fit_is_told() {
    let mut p = project();
    p["board"]["tracks"] = json!([
        { "id": "t1", "net": "N", "layer": 0, "width": 0.25, "pts": [[10, 30], [20, 30], [20, 31], [30, 31]] },
        { "id": "t2", "net": "N", "layer": 1, "width": 0.25, "pts": [[10, 35], [20, 35], [20, 38]], "locked": true },
    ]);
    let r = call("route.round", &json!({ "project": p, "ids": ["t1", "t2"], "radius": 2 })).unwrap();
    assert_eq!(r["locked"], json!(["t2"]));
    assert_eq!(r["round"], 2);
    let limited = r["limited"].as_array().unwrap();
    assert_eq!(limited.len(), 2);
    assert!(limited.iter().all(|l| l["asked"] == 2.0 && (l["got"].as_f64().unwrap() - 0.5).abs() < 1e-3), "{limited:?}");
    let round = &r["project"];
    assert_eq!(round["board"]["tracks"][0]["arcs"].as_array().unwrap().len(), 2);
    assert_eq!(round["board"]["tracks"][1], call("route.round", &json!({ "project": p, "ids": [], "radius": 2 })).unwrap()["project"]["board"]["tracks"][1]);
    // And back to what it was.
    let sharp = call("route.round", &json!({ "project": round, "ids": ["t1"], "radius": 0 })).unwrap();
    assert_eq!(sharp["project"]["board"]["tracks"][0].get("arcs"), None);
    assert!(call("route.round", &json!({ "project": p, "ids": ["t1"], "radius": -1 })).is_err());
}

#[test]
fn teardrops_come_with_the_check_and_on_their_own() {
    let mut p = project();
    p["board"]["vias"] = json!([{ "id": "v1", "net": "N", "x": 10, "y": 30, "diameter": 0.8, "drill": 0.4, "from": 0, "to": 1 }]);
    p["board"]["tracks"] = json!([{ "id": "t1", "net": "N", "layer": 0, "width": 0.25, "pts": [[10, 30], [20, 30]] }]);
    assert_eq!(call("board.teardrops", &json!({ "project": p })).unwrap(), json!([]));
    p["board"]["rules"] = json!({ "clearance": 0.2, "trackWidth": 0.25, "minTrackWidth": 0.15, "viaDiameter": 0.6, "viaDrill": 0.3, "minDrill": 0.3, "minAnnularRing": 0.13, "edgeClearance": 0.3, "componentClearance": 0.25 });
    p["board"]["rules"]["teardrops"] = json!({ "length": 0.5, "maxLength": 1, "width": 1, "maxWidth": 2 });
    let drops = call("board.teardrops", &json!({ "project": p })).unwrap();
    assert_eq!(drops.as_array().unwrap().len(), 1);
    assert_eq!((&drops[0]["track"], &drops[0]["layer"]), (&json!("t1"), &json!(0)));
    assert_eq!(call("board.drc", &json!({ "project": p, "copper": true })).unwrap()["teardrops"], drops);
    assert_eq!(call("board.drc", &json!({ "project": p })).unwrap().get("teardrops"), None);
}

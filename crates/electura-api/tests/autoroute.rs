//! Routing through the command surface.

use electura_api::{call, run_job};
use serde_json::{json, Value};

/// The example, placed on a board of 60 by 40 mm.
fn example() -> Value {
    let text = include_str!("../../../ui/examples/blinky.electura");
    let mut project: Value = serde_json::from_str(text).unwrap();
    project["board"] = json!({ "outline": [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]] });
    let project = call("board.sync", &json!({ "project": project })).unwrap()["project"].clone();
    run_job("place.run", &json!({ "project": project, "effort": 0.05 }), |_| {}).unwrap()["project"].clone()
}

fn open(project: &Value, config: Value) -> u64 {
    call("board.drc", &json!({ "project": project, "config": config })).unwrap()["ratsnest"]["unrouted"].as_u64().unwrap()
}

#[test]
fn the_board_is_routed_and_the_proposal_applies() {
    let project = example();
    let mut seen = Vec::new();
    let result = run_job("autoroute.run", &json!({ "project": project, "nets": null }), |s| {
        assert!(s["message"].is_string(), "{s}");
        seen.push(s["preview"].clone());
    })
    .unwrap();
    assert!(open(&project, Value::Null) > 0);
    assert_eq!((open(&result["project"], Value::Null), &result["report"]["open"]), (0, &json!([])));
    assert!(seen.iter().filter(|p| p.is_object()).all(|p| p["lines"].is_array() && p["vias"].is_array()), "{seen:?}");
    let applied = call("proposal.apply", &json!({ "project": project, "proposal": result, "base": project })).unwrap();
    assert_eq!(applied, json!({ "project": result["project"], "skipped": [] }));
}

#[test]
fn a_configuration_gets_its_own_layout_routed() {
    let mut project = example();
    let second = project["board"].clone();
    project["layouts"] = json!([{ "id": "l1", "board": second }]);
    project["configurations"] = json!([{ "id": "lite", "name": "Lite", "layout": "l1" }]);
    let result = run_job("autoroute.run", &json!({ "project": project, "config": "lite" }), |_| {}).unwrap();
    let applied = call("proposal.apply", &json!({ "project": project, "proposal": result, "base": project, "config": "lite" })).unwrap()["project"].clone();
    assert_eq!(applied["board"], project["board"], "the first layout is not touched");
    assert_eq!((open(&applied, json!("lite")), open(&applied, Value::Null)), (0, open(&project, Value::Null)));
}

#[test]
fn bad_arguments_are_said_in_words() {
    let start = |args: Value| call("job.start", &json!({ "cmd": "autoroute.run", "args": args })).unwrap_err();
    assert_eq!(start(json!({})), "missing argument 'project'");
    assert!(start(json!({ "project": example(), "redo": "yes" })).starts_with("options: "));
    assert!(start(json!({ "project": example(), "nets": ["NOPE"] })).contains("no net 'NOPE'"));
    assert!(start(json!({ "project": example(), "components": ["R77"] })).contains("no component 'R77'"));
}

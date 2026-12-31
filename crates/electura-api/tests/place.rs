//! Placement through the command surface.

use electura_api::{call, run_job};
use serde_json::{json, Value};

/// The example with a board of 60 by 40 mm and everything parked below it.
fn example() -> Value {
    let text = include_str!("../../../ui/examples/blinky.electura");
    let mut project: Value = serde_json::from_str(text).unwrap();
    project["board"] = json!({ "outline": [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]] });
    call("board.sync", &json!({ "project": project })).unwrap()["project"].clone()
}

#[test]
fn the_board_is_placed_and_the_proposal_applies() {
    let project = example();
    let before = call("place.measure", &json!({ "project": project })).unwrap();
    let mut steps = 0;
    let args = json!({ "project": project, "components": null, "seed": 3, "effort": 0.05 });
    let result = run_job("place.run", &args, |s| {
        steps += 1;
        assert!(s["message"].is_string(), "{s}");
    })
    .unwrap();
    assert!(steps > 0);
    assert_eq!((&result["report"]["before"], &result["report"]["after"]["outside"]), (&before, &json!(0)));
    let count = project["board"]["components"].as_array().unwrap().len();
    assert_eq!(result["changes"].as_array().unwrap().len(), count);
    let applied = call("proposal.apply", &json!({ "project": project, "proposal": result, "base": project })).unwrap();
    assert_eq!(applied, json!({ "project": result["project"], "skipped": [] }));
}

#[test]
fn a_configuration_gets_its_own_layout_placed() {
    let mut project = example();
    let second = project["board"].clone();
    project["layouts"] = json!([{ "id": "l1", "board": second }]);
    project["configurations"] = json!([{ "id": "lite", "name": "Lite", "layout": "l1" }, { "id": "all", "name": "All" }]);
    let place = |config: &str| run_job("place.run", &json!({ "project": project, "config": config, "effort": 0.05 }), |_| {}).unwrap();
    let apply = |p: &Value, config: &str| call("proposal.apply", &json!({ "project": project, "proposal": p, "base": project, "config": config })).unwrap()["project"].clone();

    let lite = apply(&place("lite"), "lite");
    assert_eq!(lite["board"], project["board"], "the first layout is not touched");
    assert_ne!(lite["layouts"][0]["board"]["components"], second["components"]);
    let measured = |p: &Value, config: Value| call("place.measure", &json!({ "project": p, "config": config })).unwrap()["outside"].as_u64().unwrap();
    assert!(measured(&lite, json!("lite")) == 0 && measured(&lite, Value::Null) > 0);

    let all = apply(&place("all"), "all");
    assert_eq!(all["layouts"][0]["board"], second);
    assert!(measured(&all, json!("lite")) > 0 && measured(&all, json!("all")) == 0);
}

#[test]
fn bad_arguments_are_said_in_words() {
    let start = |args: Value| call("job.start", &json!({ "cmd": "place.run", "args": args })).unwrap_err();
    assert_eq!(start(json!({})), "missing argument 'project'");
    assert!(start(json!({ "project": example(), "start": "later" })).starts_with("options: "));
    assert!(start(json!({ "project": example(), "components": ["R77"] })).contains("no component 'R77'"));
    assert!(start(json!({ "project": example(), "config": "nope" })).contains("no configuration 'nope'"));
}

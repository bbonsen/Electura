//! Voltage drop through the command surface.

use electura_api::{call, run_job};
use serde_json::{json, Value};

/// The example with everything on the board and one track from the connector to the first part on the
/// supply net.
fn example() -> (Value, String, String) {
    let text = include_str!("../../../ui/examples/blinky.electura");
    let mut project: Value = serde_json::from_str(text).unwrap();
    project["board"] = json!({ "outline": [[0.0, 0.0], [90.0, 0.0], [90.0, 60.0], [0.0, 60.0]] });
    let mut project = call("board.sync", &json!({ "project": project })).unwrap()["project"].clone();
    let pads = call("board.pads", &json!({ "project": project })).unwrap();
    let on: Vec<&Value> = pads.as_array().unwrap().iter().filter(|p| p["net"] == "+5V").collect();
    let (a, b) = (on[0], on.iter().find(|p| p["ref"] != on[0]["ref"]).unwrap());
    project["board"]["tracks"] = json!([{ "id": "t1", "net": "+5V", "layer": 0, "width": 0.3, "pts": [[a["x"], a["y"]], [b["x"], b["y"]]] }]);
    (project, a["ref"].as_str().unwrap().into(), b["ref"].as_str().unwrap().into())
}

fn give(project: &Value, part: &str, kind: Value, value: f64, config: Value) -> Value {
    call("sim.assign", &json!({ "project": project, "config": config, "ref": part, "net": "+5V", "kind": kind, "value": value })).unwrap()["project"].clone()
}

fn feeds(project: &Value) -> usize {
    call("sim.feeds", &json!({ "project": project })).unwrap()["feeds"].as_array().unwrap().len()
}

#[test]
fn sources_and_loads_are_given_and_the_net_is_analysed() {
    let (plain, from, to) = example();
    let p = give(&give(&plain, &from, json!("source"), 5.0, Value::Null), &to, json!("load"), 0.5, Value::Null);
    assert_eq!(feeds(&p), 2);
    assert_eq!(call("sim.feeds", &json!({ "project": p })).unwrap()["grounds"], json!(["GND"]));
    let r = run_job("sim.run", &json!({ "project": p, "net": "+5V", "rise": null, "temperature": 20 }), |s| assert!(s["message"].is_string())).unwrap();
    assert!(r["drop"]["volts"].as_f64().unwrap() > 0.0 && r["power"].as_f64().unwrap() > 0.0, "{}", r["drop"]);
    assert_eq!((&r["options"]["rise"], &r["options"]["temperature"], &r["reference"]), (&json!(10.0), &json!(20.0), &json!(5.0)));
    assert!(r["assumptions"].as_array().unwrap().len() > 4 && r["heat"].is_null());
    assert_eq!(r["carriers"][0]["item"], "t:t1");
    // Taken away again, the project is what it was.
    assert_eq!(give(&give(&p, &from, Value::Null, 0.0, Value::Null), &to, Value::Null, 0.0, Value::Null), call("board.sync", &json!({ "project": plain })).unwrap()["project"]);
}

#[test]
fn a_configuration_has_its_own_layout_and_parts() {
    let (plain, from, to) = example();
    let mut p = give(&give(&plain, &from, json!("source"), 5.0, Value::Null), &to, json!("load"), 0.5, Value::Null);
    let mut second = p["board"].clone();
    second["tracks"][0]["width"] = json!(0.6);
    let source = second["components"].as_array().unwrap().iter().find(|c| c["ref"] == to.as_str()).unwrap()["source"].as_str().unwrap().to_string();
    p["layouts"] = json!([{ "id": "l1", "board": second }]);
    p["configurations"] = json!([{ "id": "wide", "name": "Wide", "layout": "l1" }, { "id": "bare", "name": "Bare", "fitted": { source: false } }]);
    let drop = |config: Value| run_job("sim.run", &json!({ "project": p, "config": config, "net": "+5V" }), |_| {}).unwrap()["drop"]["volts"].as_f64().unwrap();
    let (narrow, wide) = (drop(Value::Null), drop(json!("wide")));
    assert!(wide < narrow * 0.6 && wide > narrow * 0.4, "{narrow} and {wide}");
    let bare = call("job.start", &json!({ "cmd": "sim.run", "args": { "project": p, "config": "bare", "net": "+5V" } })).unwrap_err();
    assert!(bare.contains("+5V has no load"), "{bare}");
    // Changing it as a configuration sees it leaves the boards alone.
    let changed = give(&p, &to, json!("load"), 0.7, json!("wide"));
    assert_eq!((&changed["board"], &changed["layouts"]), (&p["board"], &p["layouts"]));
    assert_ne!(changed["sheets"], p["sheets"]);
}

#[test]
fn bad_arguments_are_said_in_words() {
    let (p, from, _) = example();
    let start = |args: Value| call("job.start", &json!({ "cmd": "sim.run", "args": args })).unwrap_err();
    assert_eq!(start(json!({ "project": p })), "missing argument 'net'");
    assert_eq!(start(json!({ "net": "+5V" })), "missing argument 'project'");
    assert!(start(json!({ "project": p, "net": "+5V", "rise": "much" })).starts_with("options: "));
    assert!(start(json!({ "project": p, "net": "+5V" })).starts_with("+5V has no source"));
    let assign = |args: Value| call("sim.assign", &args).unwrap_err();
    assert!(assign(json!({ "project": p, "ref": from })).contains("net"));
    assert!(assign(json!({ "project": p, "ref": from, "net": "+5V", "kind": "battery" })).starts_with("assignment: "));
}

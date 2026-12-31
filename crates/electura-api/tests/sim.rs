//! Voltage drop and heat through the command surface.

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

fn warm(project: &Value, part: &str, more: Value) -> Value {
    let mut args = json!({ "project": project, "ref": part });
    args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    call("sim.assignHeat", &args).unwrap()["project"].clone()
}

fn heat(args: Value) -> Value {
    let r = run_job("sim.heat", &args, |s| assert!(s["message"].is_string())).unwrap();
    assert!(r["failed"].is_null(), "{r}");
    r
}

/// The example with an outline around everything: until it is placed, what is new lies beside the board.
fn around() -> (Value, String, String) {
    let (mut p, a, b) = example();
    p["board"]["outline"] = json!([[-20.0, -20.0], [220.0, -20.0], [220.0, 120.0], [-20.0, 120.0]]);
    (p, a, b)
}

fn kelvin(r: &Value) -> f64 {
    r["hottest"]["temperature"].as_f64().unwrap() - r["options"]["air"].as_f64().unwrap()
}

#[test]
fn parts_and_copper_warm_the_board() {
    let (plain, from, to) = around();
    assert!(call("job.start", &json!({ "cmd": "sim.heat", "args": { "project": plain } })).unwrap_err().starts_with("Nothing on this board gives heat yet"));
    let p = warm(&plain, "U1", json!({ "power": 0.4, "rth": 20 }));
    let given = call("sim.heatParts", &json!({ "project": p })).unwrap();
    assert_eq!((&given["parts"][0]["ref"], &given["parts"][0]["power"], &given["parts"][0]["rth"]), (&json!("U1"), &json!(0.4), &json!(20.0)));
    let r = heat(json!({ "project": p, "air": 40, "cooling": "upright", "speed": null }));
    assert_eq!((&r["options"]["air"], &r["options"]["cooling"], &r["hottest"]["causes"][0]["name"]), (&json!(40.0), &json!("upright"), &json!("U1")));
    let part = &r["parts"][0];
    assert!((part["inside"].as_f64().unwrap() - part["board"].as_f64().unwrap() - 8.0).abs() < 1e-9);
    let said = r["assumptions"].to_string();
    assert!(said.contains("stands upright in still air of 40 °C") && said.contains("No dissipation is given for"), "{said}");
    assert_eq!(r["fields"].as_array().unwrap().len(), 2);
    // With a current in +5V it gets warmer, and both are named.
    let both = give(&give(&p, &from, json!("source"), 5.0, Value::Null), &to, json!("load"), 1.0, Value::Null);
    let more = heat(json!({ "project": both, "air": 40, "cooling": "upright" }));
    assert!(more["power"]["copper"].as_f64().unwrap() > 0.0 && more["nets"][0]["net"] == "+5V");
    assert!(more["mean"].as_f64() > r["mean"].as_f64());
    // A heat sink takes most of it straight to the air.
    let sink = warm(&p, "U1", json!({ "rair": 30 }));
    assert_eq!(call("sim.heatParts", &json!({ "project": sink })).unwrap()["parts"][0]["rair"], 30.0);
    let cooler = heat(json!({ "project": sink, "air": 40, "cooling": "upright" }));
    let (aside, board) = (cooler["parts"][0]["aside"].as_f64().unwrap(), cooler["parts"][0]["board"].as_f64().unwrap());
    assert!(aside > 0.1 && aside < 0.4 && cooler["power"]["aside"] == cooler["parts"][0]["aside"] && kelvin(&cooler) < kelvin(&r));
    // The chip is as warm by the one way as by the other.
    assert!((aside * 30.0 - (board - 40.0 + (0.4 - aside) * 20.0)).abs() < 1e-6);
    assert!(part["aside"].is_null() && r["power"]["aside"] == 0.0);
    assert_eq!(warm(&sink, "U1", json!({ "rair": 0 })), p);
    // Taken away again, the project is what it was; what is not named stays.
    assert_eq!(call("sim.heatParts", &json!({ "project": warm(&p, "U1", json!({ "power": 0 })) })).unwrap()["parts"][0]["rth"], 20.0);
    assert_eq!(warm(&p, "U1", json!({ "power": 0, "rth": 0 })), call("board.sync", &json!({ "project": plain })).unwrap()["project"]);
}

#[test]
fn what_is_not_fitted_gives_no_heat() {
    let (plain, _, to) = around();
    let mut p = warm(&warm(&plain, "U1", json!({ "power": 0.4 })), &to, json!({ "power": 0.3 }));
    let source = p["board"]["components"].as_array().unwrap().iter().find(|c| c["ref"] == "U1").unwrap()["source"].as_str().unwrap().to_string();
    p["configurations"] = json!([{ "id": "bare", "name": "Bare", "fitted": { source: false } }]);
    let (all, bare) = (heat(json!({ "project": p })), heat(json!({ "project": p, "config": "bare" })));
    assert!((all["power"]["parts"].as_f64().unwrap() - 0.7).abs() < 1e-9 && (bare["power"]["parts"].as_f64().unwrap() - 0.3).abs() < 1e-9);
    assert!(kelvin(&bare) > 0.0 && bare["mean"].as_f64() < all["mean"].as_f64());
    let not = bare["findings"].as_array().unwrap().iter().find(|f| f["code"] == "not-fitted").unwrap();
    assert_eq!(not["message"], "U1 is not fitted, so its 400 mW are left out.");
    assert_eq!(call("sim.heatParts", &json!({ "project": p, "config": "bare" })).unwrap()["notFitted"][0]["ref"], "U1");
}

#[test]
fn bad_heat_is_said_in_words() {
    let (p, ..) = example();
    let beside = heat(json!({ "project": warm(&p, "U1", json!({ "power": 0.4 })) }));
    assert_eq!((&beside["findings"][0]["code"], &beside["findings"][0]["severity"], kelvin(&beside)), (&json!("part-not-on-board"), &json!("error"), 0.0));
    let assign = |args: Value| call("sim.assignHeat", &args).unwrap_err();
    assert!(assign(json!({ "project": p, "ref": "U99", "power": 1 })).contains("no part U99"));
    assert!(assign(json!({ "project": p, "ref": "U1", "power": -1 })).contains("not below zero"));
    assert!(assign(json!({ "project": p, "ref": "U1", "power": 1, "pins": ["99"] })).contains("no pin 99"));
    let p = warm(&p, "U1", json!({ "power": 0.4 }));
    let start = |args: Value| call("job.start", &json!({ "cmd": "sim.heat", "args": args })).unwrap_err();
    assert!(start(json!({ "project": p, "cooling": "ice" })).starts_with("options: "));
    assert!(start(json!({ "project": p, "air": 900 })).contains("temperature of the air has to be from"));
}

//! Board configurations through the command surface, on the example with two layouts.

use electura_api::call;
use serde_json::{json, Value};

fn example() -> Value {
    serde_json::from_str(include_str!("../../../ui/examples/configurations.electura")).unwrap()
}

fn run(name: &str, args: Value) -> Value {
    call(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn the_example_has_two_layouts_and_three_products() {
    let project = example();
    let view = run("config.overview", json!({ "project": project }));
    let configs = view["configurations"].as_array().unwrap();
    assert_eq!(configs.iter().map(|c| c["notFitted"].as_u64().unwrap()).collect::<Vec<_>>(), [0, 0, 4]);
    assert_eq!(configs[1]["layout"], configs[2]["layout"]);
    assert_ne!(view["layouts"][0]["size"], view["layouts"][1]["size"]);
    for c in configs {
        let drc = run("board.drc", json!({ "project": project, "config": c["id"] }));
        assert_eq!((&drc["errors"], &drc["warnings"], &drc["ratsnest"]["unrouted"]), (&json!(0), &json!(0), &json!(0)), "{}", c["name"]);
    }
    let bom = |i: usize| run("export.bomCsv", json!({ "project": project, "config": configs[i]["id"], "style": "generic" }));
    assert_eq!(bom(0), bom(1));
    assert_ne!(bom(1), bom(2));
    // The two that share a layout are the same board.
    let board = |i: usize| run("export.kicadPcb", json!({ "project": project, "config": configs[i]["id"] }));
    let copper = |v: Value| v.to_string().matches("(segment").count();
    assert_eq!(copper(board(1)), copper(board(2)));
    assert!(copper(board(1)) > 0);
}

#[test]
fn a_new_part_reaches_every_layout_and_one_that_is_left_out_is_not_missed() {
    let mut project = example();
    let sheet = project["sheets"].as_array_mut().unwrap().iter_mut().find(|s| s["parts"].as_array().unwrap().iter().any(|p| p["ref"] == "R1")).unwrap();
    let parts = sheet["parts"].as_array_mut().unwrap();
    let mut new = parts.iter().find(|p| p["ref"] == "R1").unwrap().clone();
    (new["id"], new["ref"], new["x"]) = (json!("p900"), json!("R9"), json!(4000));
    parts.push(new);

    // A layout that misses a part nobody left out says so; without a part that is left out, nothing.
    let codes = |project: &Value, config: &str| {
        let drc = run("board.drc", json!({ "project": project, "config": config }));
        drc["issues"].as_array().unwrap().iter().filter(|i| i["code"] == "not-placed").count()
    };
    assert_eq!((codes(&project, "c1"), codes(&project, "c2")), (1, 1));
    let synced = run("config.sync", json!({ "project": project }));
    assert_eq!(synced["layouts"].as_array().unwrap().iter().map(|l| l["report"]["added"].clone()).collect::<Vec<_>>(), [json!(["R9"]), json!(["R9"])]);
    let left = run("config.leaveOut", json!({ "project": synced["project"], "layout": "l1", "components": ["R9"], "out": true }));
    assert_eq!((codes(&left["project"], "c1"), codes(&left["project"], "c2")), (0, 0));
    let again = run("config.sync", json!({ "project": left["project"] }));
    assert_eq!(again["project"], left["project"], "it stays out");
}

#[test]
fn a_project_from_before_stays_as_it_is_until_the_first_configuration() {
    let old: Value = serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap();
    let old = run("board.sync", json!({ "project": old }))["project"].clone();
    assert!(old.get("configurations").is_none() && old.get("layouts").is_none(), "nothing is added to the file");
    let new = run("config.add", json!({ "project": old, "name": "Lite" }));
    assert_eq!(new["project"]["board"], old["board"]);
    let names: Vec<_> = new["project"]["configurations"].as_array().unwrap().iter().map(|c| c["name"].clone()).collect();
    assert_eq!(names, ["Standard", "Lite"]);
    assert!(call("config.add", &json!({ "project": new["project"], "name": "lite" })).is_err());
}

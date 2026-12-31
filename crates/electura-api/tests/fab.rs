//! Fabrication files through the command surface.

use electura_api::call;
use electura_fab::{base64, zip};
use serde_json::{json, Value};

fn example() -> Value {
    let project: Value = serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap();
    let mut project = call("board.sync", &json!({ "project": project })).unwrap()["project"].take();
    let source = project["board"]["components"].as_array().unwrap().iter().find(|c| c["ref"] == "R1").unwrap()["source"].as_str().unwrap().to_string();
    let mut large = project["board"].clone();
    large["outline"] = json!([[0, 0], [90, 0], [90, 70], [0, 70]]);
    project["layouts"] = json!([{ "id": "l2", "board": large }]);
    project["configurations"] = json!([
        { "id": "c1", "name": "Basic", "fitted": { source: false } },
        { "id": "c2", "name": "Large / EU", "layout": "l2" },
        { "id": "c3", "name": "large_/_eu" },
    ]);
    project
}

fn names(set: &Value) -> Vec<&str> {
    set["uploads"].as_array().unwrap().iter().map(|u| u["name"].as_str().unwrap()).collect()
}

#[test]
fn every_configuration_gets_files_under_its_own_name() {
    let project = example();
    let base = project["name"].as_str().unwrap().replace(' ', "_");
    let reply = call("fab.export", &json!({ "project": project, "preset": "jlcpcb", "all": true, "bundle": true })).unwrap();
    let sets = reply["sets"].as_array().unwrap();
    let all: Vec<&str> = sets.iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(all, [format!("{base}-Basic"), format!("{base}-Large___EU"), format!("{base}-large___eu-2")]);
    assert!(names(&sets[0]).contains(&format!("{base}-Basic-jlcpcb.zip").as_str()), "{:?}", names(&sets[0]));

    // What is not fitted in one is still in the others.
    let bom = |set: &Value| {
        let upload = set["uploads"].as_array().unwrap().iter().find(|u| u["kind"] == "bom").unwrap().clone();
        String::from_utf8(base64::decode(upload["data"].as_str().unwrap()).unwrap()).unwrap()
    };
    let has = |set: &Value| bom(set).split([',', '"', '\n']).any(|f| f == "R1");
    assert_eq!([has(&sets[0]), has(&sets[1])], [false, true]);

    let bundle = zip::read(&base64::decode(reply["bundle"]["data"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(bundle.len(), sets.iter().map(|s| names(s).len()).sum::<usize>());
    assert!(bundle.iter().any(|f| f.0 == format!("{base}-Basic/{base}-Basic-jlcpcb.zip")));

    // One of them, on its own layout.
    let one = call("fab.export", &json!({ "project": project, "preset": "jlcpcb", "config": "c2" })).unwrap();
    let read = call("fab.read", &json!({ "data": one["sets"][0]["uploads"][0]["data"] })).unwrap();
    let outline = read["files"].as_array().unwrap().iter().find(|f| f["name"].as_str().unwrap().ends_with("GKO")).unwrap().clone();
    let right = outline["image"]["box"][2].as_f64().unwrap();
    assert!((right - 90.05).abs() < 1e-6, "{right}");
    assert!(one.get("bundle").is_none());
}

#[test]
fn the_house_chosen_for_the_project_is_used() {
    let mut project = example();
    let preset = |p: &Value| call("fab.export", &json!({ "project": p })).unwrap()["preset"].clone();
    assert_eq!(preset(&project), "generic");
    project["meta"] = json!({ "fab": "eurocircuits/pool" });
    assert_eq!(preset(&project), "eurocircuits");
    assert!(call("fab.export", &json!({ "project": project, "preset": "nobody" })).unwrap_err().contains("jlcpcb"));
}

#[test]
fn rules_change_the_layout_of_the_configuration() {
    let mut project = example();
    project["layouts"][0]["board"]["rules"]["clearance"] = json!(0.05);
    let reply = call("fab.rules", &json!({ "project": project, "preset": "jlcpcb", "config": "c2" })).unwrap();
    assert!(!reply["changes"].as_array().unwrap().is_empty());
    assert_eq!(reply["project"]["layouts"][0]["board"]["rules"]["clearance"], 0.1);
    assert_eq!(reply["project"]["board"], call("fab.rules", &json!({ "project": project, "preset": "generic" })).unwrap()["project"]["board"]);
}

#[test]
fn what_is_not_an_archive_is_refused() {
    assert!(call("fab.read", &json!({ "data": "AAAA" })).is_err());
    assert!(call("fab.read", &json!({ "data": "?" })).is_err());
    assert_eq!(call("fab.presets", &json!({})).unwrap().as_array().unwrap().len(), 4);
}

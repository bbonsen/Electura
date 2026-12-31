//! Finding and plotting through the commands, as the interface and the command line use them.

use electura_api::call;
use electura_fab::base64;
use serde_json::{json, Value};

fn example() -> Value {
    serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap()
}

#[test]
fn find_tells_where_to_go() {
    let found = call("schematic.find", &json!({ "project": example(), "query": "r4" })).unwrap();
    assert_eq!(found["total"], 1);
    let hit = &found["hits"][0];
    assert_eq!((&hit["kind"], &hit["text"], &hit["path"], &hit["sheet"]), (&json!("part"), &json!("R4"), &json!("/blkB"), &json!("ind")));
    assert!(hit["x"].is_number() && hit["item"].is_string());
    let some = call("schematic.find", &json!({ "project": example(), "query": "gnd", "limit": 1 })).unwrap();
    assert_eq!((some["hits"].as_array().unwrap().len(), &some["total"]), (1, &json!(3)));
}

#[test]
fn sheets_as_svg_and_pdf() {
    let svg = call("plot.svg", &json!({ "project": example() })).unwrap();
    let names: Vec<&str> = svg["pages"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Blinky-1-Main.svg", "Blinky-2-LED_A.svg", "Blinky-3-LED_B.svg"]);
    assert!(svg["pages"][0]["svg"].as_str().unwrap().contains("</svg>"));
    let pdf = call("plot.pdf", &json!({ "project": example(), "options": { "paper": "A3", "sheet": "/blkA", "date": "2026-12-30" } })).unwrap();
    assert_eq!((&pdf["name"], &pdf["notes"], &pdf["pages"][0]["paper"], &pdf["pages"][0]["number"]), (&json!("Blinky.pdf"), &json!([]), &json!("A3"), &json!(2)));
    assert!(base64::decode(pdf["data"].as_str().unwrap()).unwrap().starts_with(b"%PDF-"));
    assert!(call("plot.papers", &json!({})).unwrap().as_array().unwrap().iter().any(|p| p["name"] == "A0"));
}

/// A configuration decides what is crossed out.
#[test]
fn a_configuration_counts() {
    let mut p = example();
    let part = p["sheets"].as_array().unwrap().iter().find(|s| s["id"] == "main").unwrap()["parts"][0].clone();
    p["configurations"] = json!([{ "id": "c1", "name": "Short", "fitted": { format!("/|{}", part["id"].as_str().unwrap()): false } }]);
    let crosses = |config: Value| {
        let svg = call("plot.svg", &json!({ "project": p, "config": config, "options": { "sheet": "/" } })).unwrap();
        svg["pages"][0]["svg"].as_str().unwrap().matches("stroke=\"#dc2626\"").count()
    };
    assert_eq!((crosses(Value::Null), crosses(json!("c1"))), (0, 2));
}

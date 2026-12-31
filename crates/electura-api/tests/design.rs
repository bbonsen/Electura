//! The commands that read and change a design by its parts, pins and nets.

use electura_api::call;
use serde_json::{json, Value};

fn example() -> Value {
    serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap()
}

#[test]
fn a_design_is_described_in_few_words() {
    let p = example();
    let o = call("design.overview", &json!({ "project": p })).unwrap();
    assert_eq!(o["sheets"][0]["top"], true);
    assert!(o["sheets"][0]["parts"].as_array().unwrap().iter().any(|x| x.as_str().unwrap().starts_with("R1 | ")), "{o}");
    assert_eq!(o["sheets"][1]["uses"], 2);
    assert!(o["netsOnAllSheets"].as_array().unwrap().contains(&json!("+5V")));
    assert!(o.to_string().len() < p.to_string().len() / 5);
}

#[test]
fn nets_and_parts_are_looked_up_by_name() {
    let p = example();
    let n = call("design.nets", &json!({ "project": p, "names": ["+5V"] })).unwrap();
    assert_eq!(n["nets"].as_array().unwrap().len(), 1);
    assert!(n["nets"][0]["pins"].as_array().unwrap().iter().any(|x| x.as_str().unwrap().starts_with("U1.8")), "{n}");
    assert!(call("design.nets", &json!({ "project": p, "names": ["+12V"] })).unwrap_err().contains("+12V"));
    let r = call("design.parts", &json!({ "project": p, "refs": ["u1"] })).unwrap();
    assert_eq!(r["parts"][0]["ref"], "U1");
    assert!(r["parts"][0]["pins"].as_array().unwrap().iter().any(|x| x["pin"] == "8" && x["net"] == "+5V"), "{r}");
    let s = call("design.sheet", &json!({ "project": p, "sheet": "main" })).unwrap();
    assert!(s["parts"].as_array().unwrap().iter().any(|x| x["ref"] == "U1" && x["at"].is_array()), "{s}");
}

#[test]
fn edits_find_their_symbols_in_the_library() {
    let p = example();
    let crystal = json!([{ "op": "add_part", "symbol": "builtin:Crystal", "pins": { "1": "XIN", "2": "XOUT" } }]);
    let r = call("design.edit", &json!({ "project": p, "edits": crystal })).unwrap();
    assert!(r["project"]["symbols"]["builtin:Crystal"].is_object());
    let own = json!([{ "op": "add_part", "symbol": "mine:X", "value": "x", "pins": { "1": "GND" } }]);
    assert!(call("design.edit", &json!({ "project": p, "edits": own })).unwrap_err().contains("mine:X"));
    let mut symbol = p["symbols"]["builtin:R"].clone();
    symbol["id"] = json!("mine:X");
    let r = call("design.edit", &json!({ "project": p, "edits": own, "symbols": [symbol] })).unwrap();
    assert!(r["project"]["symbols"]["mine:X"].is_object());
    assert_eq!(r["did"].as_array().unwrap().len(), 1);
    let e = call("design.edit", &json!({ "project": p, "edits": [{ "op": "explode" }] })).unwrap_err();
    assert!(e.starts_with("edit 1: ") && e.contains("add_part"), "{e}");
}

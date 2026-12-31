//! Comparing and merging through the command surface.

use electura_api::call;
use serde_json::{json, Value};

fn example() -> Value {
    serde_json::from_str(include_str!("../../../ui/examples/configurations.electura")).unwrap()
}

fn with(change: impl Fn(&mut Value)) -> Value {
    let mut p = example();
    change(&mut p);
    p
}

#[test]
fn versions_are_compared_in_words_and_items() {
    let after = with(|p| {
        p["sheets"][0]["parts"][1]["value"] = json!("2k2");
        p["layouts"][0]["board"]["components"][0]["x"] = json!(1.0);
    });
    let d = call("diff.projects", &json!({ "project": after, "before": example() })).unwrap();
    assert_eq!(d["changes"][0]["text"], "R1: value 1k → 2k2");
    assert_eq!(d["changes"][0]["place"]["name"], "Main");
    assert_eq!(d["changes"][0]["items"], json!([{ "list": "parts", "id": "p2", "sheet": "main" }]));
    assert_eq!((&d["changes"][1]["place"], &d["changes"][1]["items"][0]["layout"]), (&json!({ "kind": "board", "id": "l1", "name": "Small" }), &json!("l1")));
    assert_eq!((d["changes"].as_array().unwrap().len(), &d["connections"]), (2, &json!([])));
    assert!(d["summary"].as_str().unwrap().starts_with("R1: value 1k → 2k2; "));
    let same = call("diff.projects", &json!({ "project": example(), "before": example() })).unwrap();
    assert_eq!(same, json!({ "changes": [], "connections": [], "summary": "No changes" }));
}

#[test]
fn copies_are_merged_with_the_choices_given() {
    let mine = with(|p| p["sheets"][0]["parts"][1]["value"] = json!("2k2"));
    let theirs = with(|p| {
        p["sheets"][0]["parts"][1]["value"] = json!("4k7");
        p["sheets"][0]["parts"][2]["value"] = json!("33k");
    });
    let ask = |choose: Value| call("diff.merge", &json!({ "project": mine, "base": example(), "theirs": theirs, "choose": choose, "check": true }));
    let m = ask(json!(null)).unwrap();
    assert_eq!((&m["open"], &m["notes"], &m["findings"]), (&json!(1), &json!([]), &json!([])));
    let values = |m: &Value| [1, 2].map(|i| m["project"]["sheets"][0]["parts"][i]["value"].as_str().unwrap().to_string());
    assert_eq!(values(&m), ["2k2", "33k"]);
    let question = m["changes"].as_array().unwrap().iter().find(|c| c["by"] == "both").unwrap();
    assert_eq!((&question["choice"], &question["options"]), (&Value::Null, &json!(["mine", "theirs"])));
    let m = ask(json!({ question["id"].as_str().unwrap(): "theirs" })).unwrap();
    assert_eq!((&m["open"], values(&m)), (&json!(0), ["4k7".to_string(), "33k".to_string()]));
    assert_eq!(ask(json!({ "x": "mine" })).unwrap_err(), "there is no change 'x'");
    assert!(ask(json!({ "x": "ours" })).unwrap_err().starts_with("argument 'choose'"));
}

//! The FMEDA of the example through the command surface.

use electura_api::call;
use electura_fab::{base64, zip};
use serde_json::{json, Value};

fn example() -> Value {
    serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap()
}

fn verdicts(project: &Value, config: Value) -> Vec<(String, String)> {
    let r = call("fmeda.calculate", &json!({ "project": project, "config": config })).unwrap();
    r["goals"].as_array().unwrap().iter().map(|g| (g["id"].as_str().unwrap().into(), g["verdict"].as_str().unwrap().into())).collect()
}

fn codes(project: &Value) -> Vec<String> {
    let r = call("fmeda.check", &json!({ "project": project })).unwrap();
    r["issues"].as_array().unwrap().iter().filter(|i| i["severity"] == "error").map(|i| i["code"].as_str().unwrap().into()).collect()
}

fn part<'a>(project: &'a mut Value, reference: &str) -> &'a mut Value {
    project["sheets"].as_array_mut().unwrap().iter_mut().flat_map(|s| s["parts"].as_array_mut().unwrap()).find(|p| p["ref"] == reference).unwrap()
}

#[test]
fn the_example_reaches_one_target_and_misses_the_other() {
    let p = example();
    assert_eq!(codes(&p), Vec::<String>::new());
    assert_eq!(verdicts(&p, Value::Null), [("light".into(), "missed".into()), ("heat".into(), "reached".into())]);
    let r = call("fmeda.calculate", &json!({ "project": p })).unwrap();
    let light = &r["goals"][0];
    assert!(light["inTheWay"].as_u64().unwrap() > 1);
    assert_eq!((light["contributors"][0]["ref"].as_str(), light["contributors"][0]["mode"].as_str()), (Some("C1"), Some("Short")));
    // The lights are on a sheet that is used twice: each has an entry of its own.
    assert_eq!(r["parts"].as_array().unwrap().iter().filter(|x| x["value"] == "LED").count(), 2);
}

#[test]
fn a_change_of_the_design_shows_at_once() {
    let mut p = example();
    part(&mut p, "C1")["value"] = json!("22u");
    assert_eq!(codes(&p), ["part-changed"]);
    assert!(verdicts(&p, Value::Null).iter().all(|v| v.1 == "incomplete"));
    let p = call("fmeda.confirm", &json!({ "project": p, "refs": ["C1"] })).unwrap()["project"].clone();
    assert_eq!(codes(&p), Vec::<String>::new());

    let mut p = example();
    let source = part(&mut p, "C2")["id"].clone();
    for s in p["sheets"].as_array_mut().unwrap() {
        s["parts"].as_array_mut().unwrap().retain(|x| x["id"] != source);
    }
    assert_eq!(codes(&p), ["part-gone"]);
    let done = call("fmeda.draft", &json!({ "project": p, "tidy": true, "refs": null })).unwrap();
    assert_eq!((done["removed"].as_u64(), codes(&done["project"])), (Some(1), vec![]));
}

#[test]
fn a_configuration_without_a_part_has_its_own_numbers() {
    let mut p = example();
    let id = part(&mut p, "C3")["id"].as_str().unwrap().to_string();
    let source = format!("/|{id}");
    p["configurations"] = json!([{ "id": "full", "name": "Full" }, { "id": "bare", "name": "Without C3", "fitted": { source: false } }]);
    let total = |config: &str| call("fmeda.calculate", &json!({ "project": p, "config": config })).unwrap()["goals"][1]["total"].as_f64().unwrap();
    assert!((total("full") - total("bare") - 530.0).abs() < 1e-6, "{} {}", total("full"), total("bare"));
    let r = call("fmeda.report", &json!({ "project": p, "config": "bare", "format": "csv" })).unwrap();
    assert!(r["name"].as_str().unwrap().ends_with("Without_C3-FMEDA.csv"), "{}", r["name"]);
    let text = String::from_utf8(base64::decode(r["data"].as_str().unwrap()).unwrap()).unwrap();
    assert!(text.contains(",C1,") && !text.contains(",C3,"));
    // Changing entries as a configuration sees them gives the whole project back.
    let q = call("fmeda.draft", &json!({ "project": p, "config": "bare", "again": true })).unwrap();
    assert_eq!(q["project"]["configurations"], p["configurations"]);
    assert_eq!(q["filled"].as_array().unwrap().len(), 10);
}

#[test]
fn the_workbook_has_formulas_and_survives_any_name() {
    let mut p = example();
    p["safety"]["goals"][0]["name"] = json!("<A & \"B\"> [x]/y: \u{1}a name that is longer than a sheet may have");
    p["safety"]["goals"][1]["name"] = json!("Mechanisms");
    let r = call("fmeda.report", &json!({ "project": p, "date": "2026-12-31T10:00:00+01:00" })).unwrap();
    assert!(r["name"].as_str().unwrap().ends_with("-FMEDA.xlsx"));
    let files = zip::read(&base64::decode(r["data"].as_str().unwrap()).unwrap()).unwrap();
    let file = |name: &str| String::from_utf8(files.iter().find(|f| f.0 == name).unwrap_or_else(|| panic!("no {name}")).1.clone()).unwrap();
    let book = file("xl/workbook.xml");
    assert!(book.contains("name=\"Summary\"") && book.contains("name=\"Mechanisms\"") && book.contains("name=\"Mechanisms 2\""), "{book}");
    assert!(file("xl/worksheets/sheet1.xml").contains("&lt;A &amp; &quot;B&quot;&gt; [x]/y: a name"));
    let goal = file("xl/worksheets/sheet2.xml");
    assert!(goal.contains("<f>") && goal.contains("SUM(") && !goal.contains('\u{1}'));
    assert!(call("fmeda.report", &json!({ "project": p, "format": "pdf" })).is_err());
}

#[test]
fn the_report_tells_suggestions_from_decisions() {
    let judge = json!({ "project": example(), "refs": ["C3"], "goal": "light", "mode": "Open", "kind": "safe", "note": "Why", "suggested": true });
    let p = call("fmeda.judge", &judge).unwrap()["project"].clone();
    assert_eq!(codes(&p), ["not-accepted"]);
    let r = call("fmeda.report", &json!({ "project": p, "format": "csv" })).unwrap();
    let text = String::from_utf8(base64::decode(r["data"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(text.matches("Suggested, not accepted: Why").count(), 1);
}

#[test]
fn rates_from_a_table_and_the_kinds_of_components() {
    let done = call("import.failureRates", &json!({ "project": example(), "text": "class,rate\nled,0.5\nfuse,1\n", "name": "own.csv" })).unwrap();
    assert_eq!((&done["filled"], &done["unused"]), (&json!(["D1", "D2"]), &json!(["fuse"])));
    let r = call("fmeda.calculate", &json!({ "project": done["project"] })).unwrap();
    assert_eq!(r["parts"].as_array().unwrap().iter().find(|x| x["ref"] == "D1").unwrap()["rate"], 0.5);

    let rate = |mission: Value| {
        let all = call("fmeda.classes", &json!({ "mission": mission })).unwrap();
        all.as_array().unwrap().iter().find(|c| c["id"] == "resistor-film").unwrap()["rate"].as_f64().unwrap()
    };
    assert_eq!((rate(json!({ "environment": "benign" })), rate(Value::Null)), (37.0, 700.0));
}

#[test]
fn a_project_without_an_fmeda_has_one_open_point() {
    let mut p = example();
    p.as_object_mut().unwrap().remove("safety");
    assert_eq!(codes(&p), ["no-goals", "no-entry"]);
    // What does not use it does not mention it.
    let again = call("fmeda.draft", &json!({ "project": p, "refs": ["nothing"] }));
    assert!(again.unwrap_err().contains("nothing"));
}

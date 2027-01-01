//! Simulation of the circuit through the command surface.

use electura_api::{call, run_job};
use serde_json::{json, Value};

fn example() -> Value {
    serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap()
}

/// f = 1.44 / ((R1 + 2 R2) C1), which the note in the example gives as about 1.5 Hz.
#[test]
fn the_example_blinks_at_the_frequency_it_says() {
    let p = example();
    let r = run_job("spice.run", &json!({ "project": p }), |s| assert!(s["message"].is_string())).unwrap();
    assert!(r["failed"].is_null(), "{}", r["failed"]);
    assert_eq!((&r["findings"], &r["leftOut"]), (&json!([]), &json!([])));
    let out = r["signals"].as_array().unwrap().iter().find(|s| s["name"] == "OUT").unwrap();
    let f = out["measures"]["frequency"].as_f64().unwrap();
    let formula = 1.44 / ((1e3 + 2.0 * 47e3) * 10e-6);
    assert!((f - formula).abs() < 0.015 * formula, "{f} and not {formula}");
    let table = call("spice.csv", &json!({ "result": r, "signals": [out["id"]] })).unwrap();
    assert!(table.as_str().unwrap().starts_with("Time (s),OUT (V)\n0,"), "{table}");
}

#[test]
fn a_check_accounts_for_every_part() {
    let p = example();
    let r = call("spice.check", &json!({ "project": p })).unwrap();
    let refs: Vec<&str> = r["parts"].as_array().unwrap().iter().map(|p| p["ref"].as_str().unwrap()).collect();
    assert_eq!(refs, ["C1", "C2", "C3", "D1", "D2", "J1", "R1", "R2", "R3", "R4", "U1"]);
    assert!(r["parts"].as_array().unwrap().iter().all(|p| p["status"] != "missing" && p["as"] != ""));
    let text = call("spice.netlist", &json!({ "project": p })).unwrap();
    assert!(text.as_str().unwrap().contains("\n.tran ") && text.as_str().unwrap().ends_with(".end\n"), "{text}");
}

#[test]
fn a_part_that_is_not_fitted_is_not_there() {
    let mut p = example();
    p["configurations"] = json!([{ "id": "bare", "name": "Bare", "fitted": { "/|p2": false } }]);
    let r = call("spice.check", &json!({ "project": p, "config": "bare" })).unwrap();
    assert_eq!(r["parts"].as_array().unwrap().iter().filter(|p| p["status"] == "notFitted").count(), 1);
}

#[test]
fn models_are_read() {
    let file = "* a file\n.model DX D(IS=1n)\n.model DY D(IS=2n)\n.subckt AMP 1 2\nD1 1 2 DX\n.ends\n";
    let all = call("spice.readModel", &json!({ "text": file })).unwrap();
    assert_eq!(all["models"].as_array().unwrap().len(), 3);
    let one = call("spice.readModel", &json!({ "text": file, "name": "AMP" })).unwrap()["text"].as_str().unwrap().to_string();
    assert!(one.contains("DX") && !one.contains("DY"), "{one}");
    assert!(call("spice.readModel", &json!({ "text": "hello" })).unwrap_err().contains(".SUBCKT"));
}

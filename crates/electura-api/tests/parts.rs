//! The commands for suppliers and costs.

use electura_api::call;
use serde_json::{json, Value};

const MOUSER: &str = include_str!("../../electura-parts/tests/replies/mouser.json");

fn example() -> Value {
    let mut p: Value = serde_json::from_str(include_str!("../../../ui/examples/configurations.electura")).unwrap();
    for part in p["sheets"][0]["parts"].as_array_mut().unwrap() {
        if part["value"] == "NE555" {
            part["props"]["mpn"] = json!("NE555DR-X");
        }
    }
    p
}

#[test]
fn from_a_design_to_its_cost() {
    let asked = call("parts.lookup", &json!({ "project": example(), "config": "c1", "source": "mouser" })).unwrap();
    assert_eq!(asked["numbers"], 1);
    assert!(asked["requests"][0]["body"].as_str().unwrap().contains("NE555DR-X"));
    let read = call("parts.read", &json!({ "source": "mouser", "status": 200, "body": MOUSER, "date": "2026-12-31", "all": true })).unwrap();
    assert_eq!(read["parts"][0]["props"], json!({ "mpn": "NE555DR-X", "manufacturer": "Example Semiconductors", "mouser": "999-NE555DR-X", "datasheet": "https://example.com/datasheets/xq555.pdf" }));
    // Ten at 0.286.
    let args = json!({ "project": example(), "config": "c1", "offers": read["parts"], "boards": 10 });
    let report = call("parts.cost", &args).unwrap();
    assert_eq!(report["totals"], json!([{ "currency": "EUR", "total": 2.86, "perBoard": 0.29, "lines": 1 }]));
    assert!(!call("export.costCsv", &args).unwrap().as_str().unwrap().contains("2.86"), "Mouser's prices go into no file");
}

#[test]
fn a_problem_is_an_answer_and_a_closed_source_an_error() {
    let read = call("parts.read", &json!({ "source": "digikey", "status": 429, "body": "", "retryAfter": "30" })).unwrap();
    assert_eq!((read["problem"]["kind"].as_str(), read["problem"]["retryAfter"].as_u64()), (Some("limit"), Some(30)));
    assert!(call("parts.search", &json!({ "source": "octopart", "query": "NE555" })).unwrap_err().contains("agree"));
    assert!(call("parts.search", &json!({ "source": "mouser", "query": " " })).is_err());
}

#[test]
fn the_users_own_symbols_are_offered_first() {
    let own = json!({ "id": "user:my555", "name": "My timer", "pins": [], "props": { "mpn": "NE555DR-X", "footprint": "mine:SO8" } });
    let part = json!({ "mpn": "NE555DR-X", "description": "Timer", "package": "" });
    let fit = call("parts.fit", &json!({ "part": part, "symbols": [own], "symbol": "user:my555" })).unwrap();
    assert_eq!(fit["symbols"][0]["id"], "user:my555");
    assert_eq!(fit["symbols"][1]["id"], "builtin:NE555");
    assert_eq!(fit["footprints"][0]["id"], "mine:SO8");
}

#[test]
fn the_lcsc_commands_answer_as_before() {
    let json = json!({ "components": [{ "lcsc": 1234501, "mfr": "XR0603-10K", "package": "0603", "is_basic": true, "description": "10kΩ", "stock": 5, "price": 0.0052 }] });
    let hits = call("lcsc.parseSearch", &json!({ "json": json })).unwrap();
    assert_eq!(hits, json!([{ "lcsc": "C1234501", "mpn": "XR0603-10K", "description": "10kΩ", "package": "0603", "manufacturer": "", "stock": 5, "price": 0.0052, "basic": true }]));
    assert!(call("lcsc.parseSearch", &json!({ "json": { "error": "D1 query failed", "message": "busy" } })).unwrap_err().contains("busy"));
}

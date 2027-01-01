//! A check of one's own: can every part be ordered?
//!
//! Electura asks for the findings whenever the design has changed, with `{"event": "check"}`, and shows
//! what comes back in the list "Plugin checks". A click on a finding leads to its part.

use electura_plugin::guest::host;
use serde_json::{json, Value};

electura_plugin::plugin!("plugin.json", answer);

/// Any of these is enough to order a part by.
const NUMBERS: [&str; 4] = ["mpn", "lcsc", "mouser", "digikey"];

fn answer(_event: &Value) -> Result<Value, String> {
    // The parts list, as Electura itself makes it: one line for all parts that are alike, without
    // those that are not fitted.
    let list = host("bom", json!({}))?;
    let mut findings = Vec::new();
    for line in list.as_array().into_iter().flatten() {
        let has = |field: &str| line[field].as_str().is_some_and(|text| !text.is_empty());
        let (severity, lacks) = match (has("footprint"), NUMBERS.iter().any(|n| has(n))) {
            (false, _) => ("error", "has no footprint, so it cannot be on the board"),
            (true, false) => ("warning", "has no part number to order it by"),
            (true, true) => continue,
        };
        for part in line["refs"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let value = line["value"].as_str().unwrap_or("");
            findings.push(json!({ "severity": severity, "part": part, "message": format!("{part} ({value}) {lacks}.") }));
        }
    }
    Ok(json!({ "findings": findings }))
}

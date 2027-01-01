//! A parts list in another format: a Markdown table.
//!
//! The menu entry sends `{"event": "command", "id": "export"}`. A plugin cannot write files. It gives
//! the text back with `next: {save}`; Electura asks the user where to put it, and then tells the plugin
//! how that went with `{"event": "saved"}`.

use electura_plugin::guest::host;
use serde_json::{json, Value};

electura_plugin::plugin!("plugin.json", answer);

fn answer(event: &Value) -> Result<Value, String> {
    if event["event"] == "saved" {
        // `name` is null when the user changed their mind.
        return Ok(match event["name"].as_str() {
            Some(name) => json!({ "message": format!("The parts list is in {name}.") }),
            None => json!({}),
        });
    }
    let name = host("design", json!({}))?["name"].as_str().unwrap_or("Parts").to_string();
    let list = host("bom", json!({}))?;
    Ok(json!({ "next": { "save": { "name": format!("{name} parts.md"), "text": table(&name, &list) } } }))
}

fn table(name: &str, list: &Value) -> String {
    let mut out = format!("# {}\n\n| Quantity | Parts | Value | Footprint | Part number |\n|---:|---|---|---|---|\n", cell(name));
    for line in list.as_array().into_iter().flatten() {
        let text = |field: &str| cell(line[field].as_str().unwrap_or(""));
        let parts: Vec<&str> = line["refs"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        out += &format!("| {} | {} | {} | {} | {} |\n", line["qty"], cell(&parts.join(", ")), text("value"), text("footprint"), text("mpn"));
    }
    out
}

/// A bar would end the cell.
fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

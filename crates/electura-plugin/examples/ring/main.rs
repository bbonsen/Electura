//! A generator: places components evenly on a circle.
//!
//! Electura asks what the panel shows with `{"event": "panel", "values": {…}}`, where `values` is what
//! the user has entered so far, and says that a button was pressed with `{"event": "press", "button"}`.
//! The plugin moves nothing itself. It gives back the changed design as `propose`; the user sees on the
//! board what would change, and accepts it or not.

use electura_plugin::guest::host;
use serde_json::{json, Value};

electura_plugin::plugin!("plugin.json", answer);

struct Ring {
    parts: String,
    x: f64,
    y: f64,
    radius: f64,
    start: f64,
    turn: bool,
}

fn answer(event: &Value) -> Result<Value, String> {
    let design = host("design", json!({}))?;
    if !design["board"].is_object() {
        return Ok(json!({ "view": [{ "kind": "text", "tone": "muted", "text": "There is no board yet. Make one with Update from schematic." }] }));
    }
    let ring = Ring::from(&event["values"], &design["board"]);
    if event["event"] == "press" {
        return ring.propose(design);
    }
    let count = ring.names().len();
    Ok(json!({ "view": [
        { "kind": "text", "text": "Places components evenly on a circle, clockwise, in the order you name them." },
        { "kind": "line", "id": "parts", "label": "Components", "value": ring.parts },
        { "kind": "number", "id": "x", "label": "Middle, x", "value": ring.x, "unit": "mm" },
        { "kind": "number", "id": "y", "label": "Middle, y", "value": ring.y, "unit": "mm" },
        { "kind": "number", "id": "radius", "label": "Radius", "value": ring.radius, "unit": "mm", "min": 0.1 },
        { "kind": "number", "id": "start", "label": "First one at", "value": ring.start, "unit": "°" },
        { "kind": "switch", "id": "turn", "label": "Turn with the circle", "value": ring.turn },
        { "kind": "button", "id": "place", "label": format!("Propose places for {count}"), "primary": true },
    ] }))
}

impl Ring {
    /// What the user entered, or else the middle of the board and the two-pin parts on it.
    fn from(values: &Value, board: &Value) -> Ring {
        let corners: Vec<(f64, f64)> = board["outline"].as_array().into_iter().flatten().filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?))).collect();
        let middle = |of: fn(&(f64, f64)) -> f64| {
            let (low, high) = corners.iter().map(of).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
            if low <= high { (low + high) / 2.0 } else { 0.0 }
        };
        let number = |field: &str, usual: f64| values[field].as_f64().unwrap_or(usual);
        let lights = || board["components"].as_array().into_iter().flatten().filter_map(|c| c["ref"].as_str()).filter(|r| r.starts_with('D')).collect::<Vec<_>>().join(" ");
        Ring {
            parts: values["parts"].as_str().map_or_else(lights, str::to_string),
            x: number("x", middle(|p| p.0)),
            y: number("y", middle(|p| p.1)),
            radius: number("radius", 10.0),
            start: number("start", 0.0),
            turn: values["turn"].as_bool().unwrap_or(true),
        }
    }

    fn names(&self) -> Vec<&str> {
        self.parts.split([' ', ',', ';']).filter(|name| !name.is_empty()).collect()
    }

    fn propose(&self, design: Value) -> Result<Value, String> {
        let names = self.names();
        if names.is_empty() {
            return Err("Name the components to place, such as D1 D2 D3.".into());
        }
        let edits: Vec<Value> = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                // 0° is at the top; on the board y points down, so this runs clockwise.
                let degrees = self.start + 360.0 * i as f64 / names.len() as f64;
                let (sin, cos) = degrees.to_radians().sin_cos();
                let mut edit = json!({ "op": "move_on_board", "ref": name, "x": round(self.x + self.radius * sin), "y": round(self.y - self.radius * cos) });
                if self.turn {
                    edit["rot"] = json!(round(degrees.rem_euclid(360.0)));
                }
                edit
            })
            .collect();
        // The same command that the assistant and scripts use. It knows which components may move.
        let mut changed = host("design.edit", json!({ "project": design, "edits": edits }))?;
        Ok(json!({ "propose": {
            "title": format!("Place {} components on a circle", names.len()),
            "summary": format!("Radius {} mm around ({}, {}).", self.radius, self.x, self.y),
            "project": changed["project"].take(),
        } }))
    }
}

/// To a thousandth, as the board editor shows it.
fn round(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

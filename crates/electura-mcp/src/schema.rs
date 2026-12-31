//! Arguments against the JSON Schema of a tool: the part of JSON Schema the tools use. What is not
//! known here is left to the command, which checks its arguments itself.

use serde_json::{Map, Value};

/// Check `value`; the message names the place, such as `edits[2].op`.
pub fn check(schema: &Value, value: &Value) -> Result<(), String> {
    at(schema, value, "")
}

fn at(schema: &Value, value: &Value, place: &str) -> Result<(), String> {
    let here = if place.is_empty() { "the arguments" } else { place };
    let types: Vec<&str> = match &schema["type"] {
        Value::String(t) => vec![t],
        Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
        _ => vec![],
    };
    if !types.is_empty() && !types.iter().any(|t| is(t, value)) {
        return Err(format!("{here} must be of type {}, not {}", types.join(" or "), type_of(value)));
    }
    if let Some(allowed) = schema["enum"].as_array().filter(|a| !a.contains(value)) {
        return Err(format!("{here} is {value}, but must be one of {}", list(allowed.iter().map(Value::to_string))));
    }
    let within = |size: f64, least: &str, most: &str, what: &str| {
        if let Some(m) = schema[least].as_f64().filter(|m| size < *m) {
            return Err(format!("{here} must {what} at least {m}"));
        }
        match schema[most].as_f64().filter(|m| size > *m) {
            Some(m) => Err(format!("{here} must {what} at most {m}")),
            None => Ok(()),
        }
    };
    match value {
        Value::Number(n) => within(n.as_f64().unwrap_or(0.0), "minimum", "maximum", "be"),
        Value::String(s) => within(s.chars().count() as f64, "minLength", "maxLength", "have a length of"),
        Value::Array(items) => {
            within(items.len() as f64, "minItems", "maxItems", "have a length of")?;
            items.iter().enumerate().try_for_each(|(i, v)| at(&schema["items"], v, &format!("{place}[{i}]")))
        }
        Value::Object(members) => object(schema, members, place),
        _ => Ok(()),
    }
}

fn object(schema: &Value, members: &Map<String, Value>, place: &str) -> Result<(), String> {
    let path = |key: &str| if place.is_empty() { key.to_string() } else { format!("{place}.{key}") };
    if let Some(key) = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| !members.contains_key(*k)) {
        return Err(format!("'{}' is missing", path(key)));
    }
    let known = schema["properties"].as_object();
    for (key, v) in members {
        match (known.and_then(|k| k.get(key)), &schema["additionalProperties"]) {
            (Some(s), _) => at(s, v, &path(key))?,
            (None, Value::Bool(false)) => {
                let names = list(known.into_iter().flat_map(|k| k.keys().cloned()));
                return Err(format!("'{}' is not an argument here; {}", path(key), if names.is_empty() { "there are none".into() } else { format!("there are {names}") }));
            }
            (None, s) => at(s, v, &path(key))?,
        }
    }
    Ok(())
}

fn list(names: impl Iterator<Item = String>) -> String {
    names.collect::<Vec<_>>().join(", ")
}

fn is(kind: &str, value: &Value) -> bool {
    match kind {
        "integer" => value.as_f64().is_some_and(|n| n.fract() == 0.0),
        "number" => value.is_number(),
        _ => kind == type_of(value),
    }
}

fn type_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

#[cfg(test)]
mod tests {
    use super::check;
    use serde_json::json;

    #[test]
    fn a_wrong_argument_is_named_with_its_place() {
        let schema = json!({
            "type": "object",
            "properties": {
                "edits": { "type": "array", "minItems": 1, "items": {
                    "type": "object",
                    "properties": { "op": { "type": "string", "enum": ["add", "set"] }, "pins": { "type": "object", "additionalProperties": { "type": "string" } }, "n": { "type": "integer", "maximum": 4 } },
                    "required": ["op"],
                } },
                "name": { "type": "string", "maxLength": 3 },
            },
            "required": ["edits"],
            "additionalProperties": false,
        });
        assert_eq!(check(&schema, &json!({ "edits": [{ "op": "add", "pins": { "1": "GND" }, "n": 2, "more": [] }], "name": "µµµ" })), Ok(()));
        for (value, message) in [
            (json!([]), "the arguments must be of type object, not array"),
            (json!({}), "'edits' is missing"),
            (json!({ "edits": [] }), "edits must have a length of at least 1"),
            (json!({ "edits": [{ "op": "add" }, {}] }), "'edits[1].op' is missing"),
            (json!({ "edits": [{ "op": "burn" }] }), "edits[0].op is \"burn\", but must be one of \"add\", \"set\""),
            (json!({ "edits": [{ "op": "add", "pins": { "1": 5 } }] }), "edits[0].pins.1 must be of type string, not number"),
            (json!({ "edits": [{ "op": "add", "n": 1.5 }] }), "edits[0].n must be of type integer, not number"),
            (json!({ "edits": [{ "op": "add", "n": 5 }] }), "edits[0].n must be at most 4"),
            (json!({ "edits": [{ "op": "add" }], "name": "long" }), "name must have a length of at most 3"),
            (json!({ "edits": [{ "op": "add" }], "file": "x" }), "'file' is not an argument here; there are edits, name"),
        ] {
            assert_eq!(check(&schema, &value).unwrap_err(), message);
        }
    }
}

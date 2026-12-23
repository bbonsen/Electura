//! Small parsing helpers shared by the converters.

use serde_json::Value;

/// Parse a finite number from a `~` field.
pub(crate) fn num(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

pub(crate) fn num_or(s: Option<&&str>, default: f64) -> f64 {
    s.and_then(|s| num(s)).unwrap_or(default)
}

/// A JSON value that is a number or a numeric string (the API uses both for the same field).
pub(crate) fn value_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64().filter(|v| v.is_finite()),
        Value::String(s) => num(s),
        _ => None,
    }
}

/// A JSON value as trimmed text; numbers are formatted, everything else is `None`.
pub(crate) fn value_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
    .filter(|s| !s.is_empty())
}

/// `x1 y1 x2 y2 ...` (spaces and/or commas) -> points. A trailing odd number is dropped.
pub(crate) fn split_points(s: &str) -> Vec<[f64; 2]> {
    let vals: Vec<f64> = s.split(|c: char| c.is_whitespace() || c == ',').filter(|t| !t.is_empty()).filter_map(num).collect();
    vals.chunks_exact(2).map(|c| [c[0], c[1]]).collect()
}

/// Round to 3 decimals (schematic units).
pub(crate) fn r3(v: f64) -> f64 {
    let r = (v * 1e3).round() / 1e3;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// Round to 4 decimals (0.1 um, footprint millimetres).
pub(crate) fn r4(v: f64) -> f64 {
    let r = (v * 1e4).round() / 1e4;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

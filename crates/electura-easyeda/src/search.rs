//! Part search through the community JLCPCB parts index at `jlcsearch.tscircuit.com`.

use crate::util::{value_f64, value_text};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One row of a part search.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    /// LCSC part number with its `C` prefix, e.g. `C25804`.
    pub lcsc: String,
    /// Manufacturer part number.
    pub mpn: String,
    pub description: String,
    pub package: String,
    /// Empty when the search service does not report it (the default search does not).
    pub manufacturer: String,
    pub stock: Option<u64>,
    /// Unit price in USD at the smallest quantity break.
    pub price: Option<f64>,
    /// JLCPCB basic part (no extended-part assembly fee).
    pub basic: bool,
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// URL of a part search. `query` is free text (part number, value, package, LCSC number);
/// `limit` is the maximum number of rows (at least 1).
pub fn search_url(query: &str, limit: u32) -> String {
    format!("https://jlcsearch.tscircuit.com/api/search?q={}&limit={}", percent_encode(query.trim()), limit.max(1))
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|v| v != 0.0).unwrap_or(false),
        Some(Value::String(s)) => matches!(s.trim(), "1" | "true" | "yes"),
        _ => false,
    }
}

/// A price is a number, or price breaks as `1-49:0.1138,50-149:0.0904,...` (first break wins).
fn price_of(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::String(s) => {
            let first = s.split(',').next()?.trim();
            let p = first.rsplit(':').next()?.trim();
            p.parse::<f64>().ok()
        }
        other => value_f64(other),
    }
    .filter(|p| p.is_finite() && *p >= 0.0)
}

/// Parse the body of a search response: `{"components": [{"lcsc": 25804, "mfr": "...", ...}]}`.
/// A response of the form `{"error": ..., "message": ...}` becomes an `Err`.
pub fn parse_search(json: &Value) -> Result<Vec<SearchHit>, String> {
    if let Some(err) = json.get("error") {
        let detail = json.get("message").and_then(value_text).or_else(|| value_text(err)).unwrap_or_else(|| "unknown error".into());
        return Err(format!("part search failed: {detail}"));
    }
    let rows = json
        .get("components")
        .and_then(|c| c.as_array())
        .or_else(|| json.as_array())
        .ok_or("not a part search response (no `components` list)")?;
    let mut hits = Vec::with_capacity(rows.len());
    for row in rows {
        // `lcsc` is the number without its C prefix.
        let lcsc = match row.get("lcsc") {
            Some(Value::Number(n)) => n.as_u64().map(|n| format!("C{n}")),
            Some(Value::String(s)) => {
                let d = s.trim().trim_start_matches(['C', 'c']);
                (!d.is_empty() && d.len() <= 12 && d.bytes().all(|b| b.is_ascii_digit())).then(|| format!("C{d}"))
            }
            _ => None,
        };
        let Some(lcsc) = lcsc else { continue };
        let text = |key: &str| row.get(key).and_then(value_text).unwrap_or_default();
        hits.push(SearchHit {
            lcsc,
            mpn: text("mfr"),
            description: text("description"),
            package: text("package"),
            manufacturer: text("manufacturer"),
            stock: row.get("stock").and_then(value_f64).filter(|s| *s >= 0.0).map(|s| s as u64),
            price: price_of(row.get("price")),
            basic: truthy(row.get("is_basic")),
        });
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn search_url_encodes_the_query() {
        assert_eq!(search_url("74HC595", 20), "https://jlcsearch.tscircuit.com/api/search?q=74HC595&limit=20");
        assert_eq!(search_url(" 10k 0603 ", 5), "https://jlcsearch.tscircuit.com/api/search?q=10k%200603&limit=5");
        assert_eq!(search_url("a&limit=9#x/ü", 0), "https://jlcsearch.tscircuit.com/api/search?q=a%26limit%3D9%23x%2F%C3%BC&limit=1");
    }

    #[test]
    fn parses_the_api_search_shape() {
        let body = json!({"components": [
            {"lcsc": 1234501, "mfr": "XR0603-10K", "package": "0603", "is_basic": true, "is_preferred": false,
             "description": "100mW 10kΩ Thick Film Resistor ±1% 0603", "stock": 123456, "price": 0.0052},
            {"lcsc": 1234502, "mfr": "XQ-LOGIC-595", "package": "SOIC-16", "is_basic": false, "is_preferred": false,
             "description": "", "stock": 0, "price": 0.1138, "is_standard_only": false, "stock_checked_at": "2026-01-01T00:00:00.000Z"}
        ]});
        let hits = parse_search(&body).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(
            hits[0],
            SearchHit {
                lcsc: "C1234501".into(),
                mpn: "XR0603-10K".into(),
                description: "100mW 10kΩ Thick Film Resistor ±1% 0603".into(),
                package: "0603".into(),
                manufacturer: "".into(),
                stock: Some(123456),
                price: Some(0.0052),
                basic: true,
            }
        );
        assert!(!hits[1].basic);
        assert_eq!(hits[1].stock, Some(0));
        let v = serde_json::to_value(&hits[0]).unwrap();
        assert_eq!(v["lcsc"], "C1234501");
        assert!(v.get("mpn").is_some() && v.get("basic").is_some());
    }

    #[test]
    fn parses_the_list_json_shape_with_price_breaks() {
        let body = json!({"components": [
            {"lcsc": 1234503, "mfr": "XQ-LOGIC-595", "package": "SOIC-16", "description": "Shift register", "stock": 42,
             "price": "1-49:0.1138,50-149:0.0904,150-:0.0782", "category": "Logic", "subcategory": "Shift Registers",
             "is_basic": true, "is_preferred": false},
            {"lcsc": "C77", "mfr": "X", "package": "", "description": "", "stock": null, "price": null, "is_basic": 0},
            {"mfr": "no number"}
        ]});
        let hits = parse_search(&body).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].price, Some(0.1138));
        assert_eq!(hits[1].lcsc, "C77");
        assert_eq!(hits[1].stock, None);
        assert_eq!(hits[1].price, None);
    }

    #[test]
    fn empty_and_error_responses() {
        assert!(parse_search(&json!({"components": []})).unwrap().is_empty());
        let e = parse_search(&json!({"error": "D1 query failed", "message": "D1_ERROR: busy"})).unwrap_err();
        assert!(e.contains("D1_ERROR: busy"));
        assert!(parse_search(&json!({"something": "else"})).is_err());
    }
}

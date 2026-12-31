//! Parts at LCSC / JLCPCB, through the community's index at <https://jlcsearch.tscircuit.com>.
//!
//! The index needs no key and states no terms. It has two addresses: the search gives the price at the
//! smallest quantity only, the list gives all price steps, as `1-49:0.1138,50-149:0.0904,150-:0.0782`.
//! Symbols and footprints of these parts come from EasyEDA (`electura-easyeda`).

use serde_json::Value;

use super::{count, percent_encode, text, Access, Auth, Info, Kind, Place, Problem, Request, Source};
use crate::part::{Found, PriceStep};

pub struct Lcsc;

const INFO: Info = Info {
    id: "lcsc",
    name: "LCSC",
    about: "Part search by jlcsearch, an index of the parts at LCSC and JLCPCB. Its prices are taken to be in US dollars and are a day old at most.",
    closed: None,
    access: Access { origin: "https://jlcsearch.tscircuit.com", path: "/", auth: Auth::None },
    key: &[],
    steps: &[],
    key_page: "",
    place: false,
    per_minute: 60,
    per_day: None,
    keep: true,
    terms: "Symbols and footprints come from the EasyEDA / JLCEDA library and remain subject to its terms.",
    terms_page: "https://easyeda.com",
};

/// Address of a search. `query` is free text: part number, value, package, LCSC number.
pub fn search_url(query: &str, limit: u32) -> String {
    format!("https://jlcsearch.tscircuit.com/api/search?q={}&limit={}", percent_encode(query.trim()), limit.max(1))
}

impl Source for Lcsc {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn search(&self, query: &str, _: &Place) -> Request {
        Request::get(search_url(query, 50))
    }

    fn lookup(&self, numbers: &[String], _: &Place) -> Vec<Request> {
        numbers.iter().map(|n| Request::get(format!("https://jlcsearch.tscircuit.com/components/list.json?search={}&full=true", percent_encode(n)))).collect()
    }

    fn problem(&self, status: u16, json: &Value) -> Option<Problem> {
        if status == 429 {
            return None;
        }
        let error = json.get("error")?;
        // It wants one word of at least three letters or digits.
        if json["error_code"] == "invalid_search" {
            return Some(Problem::new(Kind::Failed, "LCSC: give one word of at least three letters, or an exact part number."));
        }
        let said = [&json["message"], error].into_iter().map(text).find(|t| !t.is_empty()).unwrap_or_else(|| "no reason given".into());
        Some(Problem::new(Kind::Failed, format!("The LCSC part search failed: {said}")))
    }

    fn read(&self, json: &Value, _: bool) -> Result<Vec<Found>, Problem> {
        let rows = json["components"].as_array().or_else(|| json.as_array());
        let rows = rows.ok_or_else(|| Problem::new(Kind::Failed, "LCSC answered with something that is not a list of parts."))?;
        Ok(rows.iter().filter_map(part).collect())
    }
}

fn part(row: &Value) -> Option<Found> {
    // The number comes without its C.
    let digits = text(&row["lcsc"]);
    let digits = digits.trim_start_matches(['C', 'c']);
    if digits.is_empty() || digits.len() > 12 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = format!("C{digits}");
    let prices = prices(&row["price"]);
    Some(Found {
        seller: INFO.name.into(),
        mpn: text(&row["mfr"]),
        manufacturer: text(&row["manufacturer"]),
        description: text(&row["description"]),
        package: text(&row["package"]),
        stock: count(&row["stock"]),
        currency: if prices.is_empty() { String::new() } else { "USD".into() },
        prices,
        page: format!("https://www.lcsc.com/product-detail/{number}.html"),
        basic: match &row["is_basic"] {
            Value::Bool(b) => *b,
            other => matches!(text(other).as_str(), "1" | "true" | "yes"),
        },
        number,
        ..Found::default()
    })
}

/// One price, or steps as text, or steps as JSON within text: the index has had all three.
fn prices(v: &Value) -> Vec<PriceStep> {
    let one = |price: f64| vec![PriceStep { quantity: 1, price }];
    match v {
        Value::Number(n) => n.as_f64().map(one).unwrap_or_default(),
        Value::Array(steps) => {
            steps.iter().filter_map(|s| Some(PriceStep { quantity: count(&s["qFrom"]).or_else(|| count(&s["min_qty"]))?, price: s["price"].as_f64().or_else(|| text(&s["price"]).parse().ok())? })).collect()
        }
        Value::String(s) if s.trim_start().starts_with('[') => serde_json::from_str::<Value>(s).map(|v| prices(&v)).unwrap_or_default(),
        Value::String(s) if s.contains(':') => {
            let step = |s: &str| {
                let (range, price) = s.trim().split_once(':')?;
                Some(PriceStep { quantity: range.split('-').next()?.trim().parse().ok()?, price: price.trim().parse().ok()? })
            };
            s.split(',').filter_map(step).collect()
        }
        Value::String(s) => s.trim().parse().map(one).unwrap_or_default(),
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_address_has_the_query_encoded() {
        assert_eq!(search_url("74HC595", 20), "https://jlcsearch.tscircuit.com/api/search?q=74HC595&limit=20");
        assert_eq!(search_url(" 10k 0603 ", 5), "https://jlcsearch.tscircuit.com/api/search?q=10k%200603&limit=5");
        assert_eq!(search_url("a&limit=9#x/ü", 0), "https://jlcsearch.tscircuit.com/api/search?q=a%26limit%3D9%23x%2F%C3%BC&limit=1");
    }

    #[test]
    fn prices_in_all_their_forms() {
        let p = |q, p| PriceStep { quantity: q, price: p };
        assert_eq!(prices(&json!(0.0052)), [p(1, 0.0052)]);
        assert_eq!(prices(&json!("0.0052")), [p(1, 0.0052)]);
        assert_eq!(prices(&json!("1-49:0.1138,50-149:0.0904, 150-:0.0782")), [p(1, 0.1138), p(50, 0.0904), p(150, 0.0782)]);
        assert_eq!(prices(&json!("[{\"qFrom\":1,\"qTo\":9,\"price\":0.2},{\"qFrom\":10,\"qTo\":null,\"price\":0.1}]")), [p(1, 0.2), p(10, 0.1)]);
        assert!(prices(&json!("")).is_empty() && prices(&json!(null)).is_empty());
    }

    #[test]
    fn rows_without_a_number_are_left_out() {
        let found = Lcsc.read(&json!({ "components": [{ "lcsc": "C77", "mfr": "X", "stock": null, "is_basic": 1 }, { "mfr": "no number" }] }), false).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].number.as_str(), found[0].stock, found[0].basic), ("C77", None, true));
        assert!(Lcsc.read(&json!({ "something": "else" }), false).is_err());
    }
}

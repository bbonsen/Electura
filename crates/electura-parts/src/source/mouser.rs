//! Mouser's Search API, version 1: <https://api.mouser.com/api/docs/ui/index>.
//!
//! Prices come in the currency and in the way of writing of the account the key belongs to: `$0.10`,
//! `0,10 €`. A request that is refused can have status 200 and say so in `Errors`.

use serde_json::{json, Value};

use super::{count, cut, list, text, Access, Auth, Info, KeyField, Kind, Place, Problem, Request, Source};
use crate::part::{Found, PriceStep};

pub struct Mouser;

const INFO: Info = Info {
    id: "mouser",
    name: "Mouser",
    about: "Data from Mouser Electronics, asked with your own key. Prices are in the currency of your Mouser account.",
    closed: None,
    access: Access { origin: "https://api.mouser.com", path: "/api/v1/search/", auth: Auth::Query { name: "apiKey" } },
    key: &[KeyField { name: "secret", label: "Search API key" }],
    steps: &[
        "Sign in at mouser.com, or make a free account there.",
        "Open the page of the Search API and fill in the request form. Name Electura as the application.",
        "Mouser sends the key by e-mail. It must be the key for the Search API; the one for orders is another.",
        "Enter it here.",
    ],
    key_page: "https://www.mouser.com/api-search/",
    place: false,
    per_minute: 30,
    per_day: Some(1000),
    keep: false,
    terms: "Your key is yours alone. As far as is known, Mouser does not allow its data to be stored, so prices stay in memory and are not written to files. Read the terms before you use the key.",
    terms_page: "https://www.mouser.com/apiterms/",
};

/// Numbers in one request, and the shortest and longest it takes.
const AT_ONCE: usize = 10;
const SHORTEST: usize = 3;
const LONGEST: usize = 40;

impl Source for Mouser {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn search(&self, query: &str, _: &Place) -> Request {
        let body = json!({ "SearchByKeywordRequest": { "keyword": cut(query, 200), "records": 50, "startingRecord": 0, "searchOptions": "None", "searchWithYourSignUpLanguage": "false" } });
        Request::post("https://api.mouser.com/api/v1/search/keyword", &body)
    }

    fn lookup(&self, numbers: &[String], _: &Place) -> Vec<Request> {
        let good: Vec<&str> = numbers.iter().map(String::as_str).filter(|n| !n.contains('|') && (SHORTEST..=LONGEST).contains(&n.chars().count())).collect();
        let ask = |some: &[&str]| {
            Request::post("https://api.mouser.com/api/v1/search/partnumber", &json!({ "SearchByPartRequest": { "mouserPartNumber": some.join("|"), "partSearchOptions": "Exact" } }))
        };
        good.chunks(AT_ONCE).map(ask).collect()
    }

    fn problem(&self, status: u16, json: &Value) -> Option<Problem> {
        let first = list(&json["Errors"]).first()?;
        let said = text(&first["Message"]);
        let code = format!("{} {} {} {said}", text(&first["Code"]), text(&first["ResourceKey"]), text(&first["PropertyName"])).to_lowercase();
        Some(if code.contains("toomanyrequests") || code.contains("maxcall") || status == 429 {
            Problem::new(Kind::Limit, if code.contains("perday") { "Mouser takes no more requests today: 1,000 a day are allowed." } else { "Mouser takes no more requests for now: 30 a minute are allowed." })
        } else if code.contains("api key") || code.contains("apikey") || status == 401 {
            Problem::new(Kind::Key, "Mouser does not accept the key. It must be the one for the Search API, and new keys can take a while to work.")
        } else {
            Problem::new(Kind::Failed, format!("Mouser refuses the search: {}", if said.is_empty() { "it gives no reason." } else { &said }))
        })
    }

    fn read(&self, json: &Value, _: bool) -> Result<Vec<Found>, Problem> {
        let parts = json["SearchResults"]["Parts"].as_array();
        // Nothing found can come as `SearchResults: null`.
        let parts = match (parts, json.get("SearchResults")) {
            (Some(p), _) => p.as_slice(),
            (None, Some(_)) => &[],
            (None, None) => return Err(Problem::new(Kind::Failed, "Mouser answered with something that is not a list of parts.")),
        };
        Ok(parts.iter().map(part).collect())
    }
}

fn part(p: &Value) -> Found {
    let attribute = |name: &str| list(&p["ProductAttributes"]).iter().filter(|a| text(&a["AttributeName"]).eq_ignore_ascii_case(name)).map(|a| text(&a["AttributeValue"])).collect::<Vec<_>>().join(", ");
    let steps = list(&p["PriceBreaks"]);
    let mut notes: Vec<String> = Vec::new();
    let restriction = text(&p["RestrictionMessage"]);
    if !restriction.is_empty() {
        notes.push(restriction);
    }
    notes.extend(list(&p["SurchargeMessages"]).iter().map(|m| text(&m["message"])).filter(|m| !m.is_empty()));
    let lifecycle = text(&p["LifecycleStatus"]);
    let replacement = text(&p["SuggestedReplacement"]);
    if !replacement.is_empty() {
        notes.push(format!("Mouser suggests {replacement} in its place."));
    }
    Found {
        seller: INFO.name.into(),
        // Parts Mouser does not sell have "N/A" for a number.
        number: Some(text(&p["MouserPartNumber"])).filter(|n| n != "N/A").unwrap_or_default(),
        mpn: text(&p["ManufacturerPartNumber"]),
        manufacturer: text(&p["Manufacturer"]),
        description: text(&p["Description"]),
        package: attribute("Package / Case"),
        packaging: attribute("Packaging"),
        // Without `AvailabilityInStock` the sentence begins with the number: "2,648 In Stock".
        stock: count(&p["AvailabilityInStock"]).or_else(|| {
            let said = text(&p["Availability"]);
            said.to_lowercase().contains("in stock").then(|| count(&json!(said.split_whitespace().next()?))).flatten()
        }),
        currency: steps.first().map(|s| currency(&text(&s["Currency"]))).unwrap_or_default(),
        prices: steps
            .iter()
            .filter_map(|s| {
                let raw = s["RawPrice"].as_f64().filter(|p| *p > 0.0);
                Some(PriceStep { quantity: count(&s["Quantity"])?, price: raw.or_else(|| price(&text(&s["Price"])))? })
            })
            .collect(),
        minimum: count(&p["Min"]).filter(|n| *n > 0),
        multiple: count(&p["Mult"]).filter(|n| *n > 0),
        datasheet: text(&p["DataSheetUrl"]),
        page: text(&p["ProductDetailUrl"]),
        lifecycle: if lifecycle.is_empty() && text(&p["IsDiscontinued"]).eq_ignore_ascii_case("true") { "Discontinued".into() } else { lifecycle },
        notes,
        ..Found::default()
    }
}

fn currency(code: &str) -> String {
    let code = code.to_uppercase();
    if code == "RMB" { "CNY".into() } else { code }
}

/// An amount as people write it, in any country: `$1,234.50`, `1.234,50 €`, `CHF 1'234.50`, `0,016 €`.
fn price(written: &str) -> Option<f64> {
    let kept: String = written.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect();
    // A dot of an abbreviation ("Rs.120") is no part of the number.
    let kept = kept.trim_matches(|c| c == '.' || c == ',');
    // With both, the last one is the decimal sign. One that occurs twice groups thousands. A single one is
    // the decimal sign: Mouser writes whole amounts with decimals, so "1,234 €" is not a thousand.
    let (dot, comma) = (kept.rfind('.'), kept.rfind(','));
    let decimal = match (dot, comma) {
        (Some(d), Some(c)) => Some(d.max(c)),
        (Some(d), None) => (kept.matches('.').count() == 1).then_some(d),
        (None, Some(c)) => (kept.matches(',').count() == 1).then_some(c),
        (None, None) => None,
    };
    let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
    match decimal {
        Some(at) => format!("{}.{}", digits(&kept[..at]), digits(&kept[at + 1..])),
        None => digits(kept),
    }
    .parse()
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_of_all_countries() {
        for (written, wanted) in [
            ("$0.10", 0.10),
            ("0,016 €", 0.016),
            ("6,85 €", 6.85),
            ("$1,234.50", 1234.5),
            ("1.234,50 €", 1234.5),
            ("CHF 1'234.50", 1234.5),
            ("1\u{a0}234,50 kr", 1234.5),
            ("Rs.120.50", 120.5),
            ("£12", 12.0),
            ("1,234,567.00", 1234567.0),
            ("1,234 €", 1.234),
        ] {
            assert_eq!(price(written), Some(wanted), "{written}");
        }
        assert_eq!(price("Quote"), None);
    }
}

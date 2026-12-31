//! Octopart, through the Nexar API: <https://nexar.com/api>. Closed for now, see [`INFO`].
//!
//! The query asks for the fields that every plan has. Datasheets, packages and lifecycle belong to
//! dearer plans, and asking for them without one is an error. Every part in a reply counts against the
//! plan, which has 100 parts in all for a free account, so few are asked for.

use serde_json::{json, Value};

use super::{count, cut, list, text, Access, Auth, Info, KeyField, Kind, Place, Problem, Request, Source};
use crate::part::{Found, PriceStep};

pub struct Octopart;

const INFO: Info = Info {
    id: "octopart",
    name: "Octopart",
    about: "Data from Octopart, asked with your own key. Every part found counts against your plan.",
    closed: Some("Nexar, which runs Octopart, does not allow its data in software that competes with its own, and its owner Altium makes a program for circuit boards. It has to agree first."),
    access: Access {
        origin: "https://api.nexar.com",
        path: "/graphql",
        auth: Auth::Token { url: "https://identity.nexar.com/connect/token", scope: Some("supply.domain"), id_header: None },
    },
    key: &[KeyField { name: "id", label: "Client ID" }, KeyField { name: "secret", label: "Client Secret" }],
    steps: &[
        "Make an account at portal.nexar.com and create or join an organization.",
        "Under Apps, open the evaluation app or create one with the scope Supply. A new app needs a plan first.",
        "Its Client ID and Client Secret are on the tab Authorization. Enter both here.",
    ],
    key_page: "https://portal.nexar.com",
    place: true,
    per_minute: 60,
    per_day: None,
    keep: false,
    terms: "Data may be kept for 24 hours at most, so prices stay in memory and are not written to files. The page at Octopart has to be linked.",
    terms_page: "https://nexar.com/api/legal",
};

const ADDRESS: &str = "https://api.nexar.com/graphql";
const PART: &str = "part { mpn shortDescription octopartUrl manufacturer { name } sellers(authorizedOnly: false) { company { name } isAuthorized offers { sku inventoryLevel moq orderMultiple packaging clickUrl prices { quantity price currency } } } }";

fn ask(words: &str, limit: u32, place: &Place) -> Request {
    let query = format!("query Parts($q: String!, $limit: Int, $country: String!, $currency: String!) {{ supSearchMpn(q: $q, limit: $limit, country: $country, currency: $currency) {{ hits results {{ {PART} }} }} }}");
    let variables = json!({ "q": cut(words, 200), "limit": limit, "country": place.country().unwrap_or_else(|| "US".into()), "currency": place.currency().unwrap_or_else(|| "USD".into()) });
    Request::post(ADDRESS, &json!({ "query": query, "variables": variables }))
}

impl Source for Octopart {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn search(&self, query: &str, place: &Place) -> Request {
        ask(query, 5, place)
    }

    fn lookup(&self, numbers: &[String], place: &Place) -> Vec<Request> {
        numbers.iter().map(|n| ask(n, 1, place)).collect()
    }

    fn problem(&self, _: u16, json: &Value) -> Option<Problem> {
        let first = list(&json["errors"]).first()?;
        // A part of the answer can be there all the same.
        if json["data"]["supSearchMpn"]["results"].is_array() {
            return None;
        }
        let said = text(&first["message"]);
        let code = text(&first["extensions"]["code"]);
        Some(if said.contains("exceeded your part limit") {
            Problem::new(Kind::Limit, "The parts of your Nexar plan are used up.")
        } else if code.starts_with("Auth") {
            Problem::new(Kind::Key, "Nexar does not accept the key.")
        } else {
            Problem::new(Kind::Failed, format!("Octopart refuses the search: {said}"))
        })
    }

    fn read(&self, json: &Value, all: bool) -> Result<Vec<Found>, Problem> {
        let found = &json["data"]["supSearchMpn"];
        if found.is_null() {
            return Err(Problem::new(Kind::Failed, "Octopart answered with something that is not a list of parts."));
        }
        let mut out = Vec::new();
        for part in list(&found["results"]).iter().map(|r| &r["part"]) {
            let mut offers = offers(part);
            if !all {
                offers.sort_by_key(|f| (f.prices.is_empty(), f.stock == Some(0), f.minimum.unwrap_or(1)));
                offers.truncate(1);
            }
            out.extend(offers);
        }
        Ok(out)
    }
}

fn offers(part: &Value) -> Vec<Found> {
    let general = Found {
        mpn: text(&part["mpn"]),
        manufacturer: text(&part["manufacturer"]["name"]),
        description: text(&part["shortDescription"]),
        // The terms want this link rather than the one to the seller.
        page: text(&part["octopartUrl"]),
        ..Found::default()
    };
    let mut out = Vec::new();
    for seller in list(&part["sellers"]) {
        for offer in list(&seller["offers"]) {
            let steps = list(&offer["prices"]);
            // An offer can be in more than one currency; the first one is the seller's own.
            let currency = steps.first().map(|s| text(&s["currency"])).unwrap_or_default();
            let stock = offer["inventoryLevel"].as_i64();
            out.push(Found {
                seller: text(&seller["company"]["name"]),
                number: text(&offer["sku"]),
                packaging: text(&offer["packaging"]),
                // Below zero stands for a stock that is not known in numbers.
                stock: stock.and_then(|s| u64::try_from(s).ok()),
                prices: steps.iter().filter(|s| text(&s["currency"]) == currency).filter_map(|s| Some(PriceStep { quantity: count(&s["quantity"])?, price: s["price"].as_f64()? })).collect(),
                currency,
                minimum: count(&offer["moq"]).filter(|n| *n > 0),
                multiple: count(&offer["orderMultiple"]).filter(|n| *n > 0),
                notes: if seller["isAuthorized"].as_bool() == Some(false) { vec!["The seller is not authorized by the manufacturer.".into()] } else { vec![] },
                ..general.clone()
            });
        }
    }
    if out.is_empty() { vec![general] } else { out }
}

//! Digi-Key's Product Information API, version 4:
//! <https://developer.digikey.com/products/product-information-v4/productsearch/keywordsearch>.
//!
//! Costs are looked up with the keyword search too: the addresses for a single product want the number
//! of a customer account as well. Its prices can be up to a day old, which the interface says.

use serde_json::{json, Value};

use super::{count, cut, list, text, Access, Auth, Info, KeyField, Kind, Place, Problem, Request, Source};
use crate::part::{Found, PriceStep};

pub struct DigiKey;

const INFO: Info = Info {
    id: "digikey",
    name: "Digi-Key",
    about: "Data from DigiKey, asked with your own key. Prices and stock can be up to a day old.",
    closed: None,
    access: Access {
        origin: "https://api.digikey.com",
        path: "/products/v4/search/",
        auth: Auth::Token { url: "https://api.digikey.com/v1/oauth2/token", scope: None, id_header: Some("x-digikey-client-id") },
    },
    key: &[KeyField { name: "id", label: "Client ID" }, KeyField { name: "secret", label: "Client Secret" }],
    steps: &[
        "Sign in at developer.digikey.com with your DigiKey account, or make one there.",
        "Under Organizations, create an organization. Any name will do.",
        "In it, open Production Apps and choose Create Production App. For the OAuth callback fill in https://localhost, which is not used.",
        "Tick Product Information, version 4, and add the app.",
        "Open the app. Its Client ID and Client Secret are on the View tab. Enter both here.",
    ],
    key_page: "https://developer.digikey.com",
    place: true,
    per_minute: 120,
    per_day: Some(1000),
    keep: true,
    terms: "Your key is yours alone. DigiKey allows its data to be used for your own purchasing. It may not become a database of your own or be given to others, so do not publish a list with DigiKey prices.",
    terms_page: "https://developer.digikey.com/api-user-agreement",
};

const ADDRESS: &str = "https://api.digikey.com/products/v4/search/keyword";

fn ask(words: &str, limit: u32, place: &Place) -> Request {
    let mut request = Request::post(ADDRESS, &json!({ "Keywords": cut(words, 250), "Limit": limit, "Offset": 0 }));
    // The names of the parameters are translated, so the language stays English.
    request.headers.push(("x-digikey-locale-language".into(), "en".into()));
    request.headers.extend(place.country().map(|c| ("x-digikey-locale-site".into(), c)));
    request.headers.extend(place.currency().map(|c| ("x-digikey-locale-currency".into(), c)));
    request
}

impl Source for DigiKey {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn search(&self, query: &str, place: &Place) -> Request {
        ask(query, 50, place)
    }

    fn lookup(&self, numbers: &[String], place: &Place) -> Vec<Request> {
        numbers.iter().map(|n| ask(n, 10, place)).collect()
    }

    fn problem(&self, status: u16, json: &Value) -> Option<Problem> {
        if (200..300).contains(&status) || matches!(status, 401 | 429 | 500..) {
            return None;
        }
        if status == 403 {
            // The same status stands for a key without this right and for a pause of ten minutes.
            return Some(Problem::new(Kind::Key, "Digi-Key refuses the request. Either the app has no access to Product Information, or there were too many requests at once; then it works again after ten minutes."));
        }
        // Two forms are documented.
        let said = [&json["detail"], &json["ErrorDetails"], &json["ErrorMessage"], &json["title"]].into_iter().map(text).find(|t| !t.is_empty())?;
        Some(Problem::new(Kind::Failed, format!("Digi-Key refuses the search: {said}")))
    }

    fn read(&self, json: &Value, all: bool) -> Result<Vec<Found>, Problem> {
        if !json["Products"].is_array() && !json["ExactMatches"].is_array() {
            return Err(Problem::new(Kind::Failed, "Digi-Key answered with something that is not a list of parts."));
        }
        // A currency the site does not have is replaced without a word; this is the one that counts.
        let currency = text(&json["SearchLocaleUsed"]["Currency"]).to_uppercase();
        let mut out: Vec<Found> = Vec::new();
        for product in list(&json["ExactMatches"]).iter().chain(list(&json["Products"])) {
            let mut ways = offers(product, &currency);
            if !all {
                ways.sort_by_key(|f| (f.stock == Some(0), f.minimum.unwrap_or(1)));
                ways.truncate(1);
            }
            // The exact ones are among the others again.
            ways.retain(|f| !out.iter().any(|o| o.number == f.number && o.mpn == f.mpn && o.manufacturer == f.manufacturer));
            out.append(&mut ways);
        }
        Ok(out)
    }
}

/// The ways a product is packed, each with its own number and prices.
fn offers(p: &Value, currency: &str) -> Vec<Found> {
    let parameter = |name: &str| list(&p["Parameters"]).iter().find(|x| text(&x["ParameterText"]).eq_ignore_ascii_case(name)).map(|x| text(&x["ValueText"])).filter(|v| v != "-");
    let yes = |k: &str| p[k].as_bool() == Some(true);
    let mut lifecycle = text(&p["ProductStatus"]["Status"]);
    if lifecycle.is_empty() || lifecycle.eq_ignore_ascii_case("active") {
        lifecycle = if yes("Discontinued") { "Discontinued".into() } else if yes("EndOfLife") { "End of life".into() } else { lifecycle };
    }
    let described = &p["Description"];
    let product = Found {
        seller: INFO.name.into(),
        mpn: text(&p["ManufacturerProductNumber"]),
        manufacturer: text(&p["Manufacturer"]["Name"]),
        description: Some(text(&described["ProductDescription"])).filter(|d| !d.is_empty()).unwrap_or_else(|| text(&described["DetailedDescription"])),
        package: parameter("Package / Case").or_else(|| parameter("Supplier Device Package")).unwrap_or_default(),
        stock: count(&p["QuantityAvailable"]),
        currency: currency.into(),
        datasheet: text(&p["DatasheetUrl"]),
        page: text(&p["ProductUrl"]),
        lifecycle,
        ..Found::default()
    };
    let ways = list(&p["ProductVariations"]);
    if ways.is_empty() {
        return vec![product];
    }
    let read = |v: &Value| {
        let packaging = text(&v["PackageType"]["Name"]);
        let minimum = count(&v["MinimumOrderQuantity"]).filter(|n| *n > 0);
        let whole = count(&v["StandardPackage"]).filter(|n| *n > 1);
        let mut notes = Vec::new();
        let mut seller = INFO.name.to_string();
        if v["MarketPlace"].as_bool() == Some(true) {
            let by = text(&v["Supplier"]["Name"]);
            notes.push(format!("Sold by {} through Digi-Key's marketplace, with postage of its own.", if by.is_empty() { "another company" } else { &by }));
            seller = if by.is_empty() { "Digi-Key Marketplace".into() } else { by };
        }
        if v["TariffActive"].as_bool() == Some(true) {
            notes.push("A tariff may come on top.".into());
        }
        Found {
            seller,
            number: text(&v["DigiKeyProductNumber"]),
            stock: count(&v["QuantityAvailableforPackageType"]).or(product.stock),
            prices: list(&v["StandardPricing"]).iter().filter_map(|s| Some(PriceStep { quantity: count(&s["BreakQuantity"])?, price: s["UnitPrice"].as_f64()? })).collect(),
            minimum,
            // Whole reels and trays go by the reel or tray; of cut tape any number can be had, and there
            // the size of the reel says nothing.
            multiple: whole.filter(|w| minimum.is_some_and(|m| m >= *w)),
            packaging,
            notes,
            ..product.clone()
        }
    };
    // A Digi-Reel is cut tape on a reel, for a fee that no price per piece shows.
    let own_reel = |v: &&Value| text(&v["PackageType"]["Name"]).to_lowercase().contains("digi-reel");
    let kept: Vec<Found> = ways.iter().filter(|v| !own_reel(v)).map(read).collect();
    if kept.is_empty() { ways.iter().map(read).collect() } else { kept }
}

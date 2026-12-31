//! Requests as the services document them, and replies made up in the documented form (`replies/`).

use electura_parts::source::{may_keep, read, source, Auth, Kind, Place, Reply, SOURCES};
use electura_parts::{Found, PriceStep};
use serde_json::{json, Value};

const MOUSER: &str = include_str!("replies/mouser.json");
const MOUSER_LIMIT: &str = include_str!("replies/mouser-limit.json");
const DIGIKEY: &str = include_str!("replies/digikey.json");
const OCTOPART: &str = include_str!("replies/octopart.json");
const LCSC_SEARCH: &str = include_str!("replies/lcsc-search.json");
const LCSC_LIST: &str = include_str!("replies/lcsc-list.json");

fn reply(status: u16, body: &str, all: bool) -> Reply {
    Reply { status, body: body.into(), retry_after: None, date: "2026-12-31T12:00:00Z".into(), all }
}

fn parts(id: &str, body: &str, all: bool) -> Vec<Found> {
    read(source(id).unwrap(), &reply(200, body, all)).unwrap()
}

fn step(quantity: u64, price: f64) -> PriceStep {
    PriceStep { quantity, price }
}

fn here() -> Place {
    Place { country: Some("nl".into()), currency: Some("eur".into()) }
}

#[test]
fn every_request_goes_to_the_address_the_key_belongs_to() {
    for s in SOURCES {
        let info = s.info();
        let asked = std::iter::once(s.search("10k 0603 & more", &here())).chain(s.lookup(&["A-1".into(), "B/2".into()], &here()));
        for r in asked {
            assert!(r.url.starts_with(&format!("{}{}", info.access.origin, info.access.path)), "{}", r.url);
            assert!(r.body.as_deref().is_none_or(|b| serde_json::from_str::<Value>(b).is_ok()));
        }
        if let Auth::Token { url, .. } = info.access.auth {
            assert!(url.starts_with("https://"));
        }
        // Whoever needs a key says how to get one.
        assert_eq!(info.key.is_empty(), info.steps.is_empty(), "{}", info.id);
        assert_eq!(info.key.is_empty(), info.key_page.is_empty(), "{}", info.id);
    }
}

#[test]
fn mouser_is_asked_for_ten_numbers_at_once() {
    let mouser = source("mouser").unwrap();
    let r = mouser.search(" NE555 ", &here());
    assert_eq!((r.method.as_str(), r.url.as_str()), ("POST", "https://api.mouser.com/api/v1/search/keyword"));
    let body: Value = serde_json::from_str(r.body.as_deref().unwrap()).unwrap();
    assert_eq!(body["SearchByKeywordRequest"]["keyword"], "NE555");
    assert_eq!(body["SearchByKeywordRequest"]["records"], 50);
    let mut numbers: Vec<String> = (0..12).map(|i| format!("999-A{i}")).collect();
    numbers.push("A|B".into());
    let asked = mouser.lookup(&numbers, &here());
    assert_eq!(asked.len(), 2);
    let body: Value = serde_json::from_str(asked[1].body.as_deref().unwrap()).unwrap();
    assert_eq!(body, json!({ "SearchByPartRequest": { "mouserPartNumber": "999-A10|999-A11", "partSearchOptions": "Exact" } }));
}

#[test]
fn mouser_replies() {
    let found = parts("mouser", MOUSER, false);
    assert_eq!(found.len(), 3);
    let a = &found[0];
    assert_eq!((a.source.as_str(), a.seller.as_str(), a.number.as_str(), a.mpn.as_str()), ("mouser", "Mouser", "999-NE555DR-X", "NE555DR-X"));
    assert_eq!((a.stock, a.minimum, a.multiple, a.currency.as_str()), (Some(2648), Some(1), Some(1), "EUR"));
    assert_eq!(a.prices, [step(1, 0.41), step(10, 0.286), step(1000, 0.143)]);
    assert_eq!((a.packaging.as_str(), a.lifecycle.as_str(), a.date.as_str()), ("Reel, Cut Tape", "", "2026-12-31T12:00:00Z"));
    let b = &found[1];
    assert_eq!(b.stock, None, "a stock nobody states is not a stock of zero");
    assert_eq!(b.prices, [step(5000, 0.0021)], "the plain number counts before the written one");
    assert_eq!((b.datasheet.as_str(), b.page.as_str()), ("", "https://example.com/ProductDetail/998-XR0603-10K"), "only web addresses");
    assert_eq!(b.notes.len(), 3);
    assert_eq!(found[2].number, "", "what Mouser does not sell has no number");
    assert!(parts("mouser", r#"{"Errors":[],"SearchResults":null}"#, false).is_empty());
}

#[test]
fn digikey_asks_for_the_country_and_reads_the_currency_from_the_reply() {
    let dk = source("digikey").unwrap();
    let r = dk.search("NE555", &here());
    assert!(r.headers.contains(&("x-digikey-locale-site".into(), "NL".into())) && r.headers.contains(&("x-digikey-locale-currency".into(), "EUR".into())));
    assert_eq!(serde_json::from_str::<Value>(r.body.as_deref().unwrap()).unwrap(), json!({ "Keywords": "NE555", "Limit": 50, "Offset": 0 }));
    let odd = dk.search("NE555", &Place { country: Some("N\r\nx".into()), currency: Some("€".into()) });
    assert_eq!(odd.headers.len(), 2, "what is no code goes into no header");
    let found = parts("digikey", DIGIKEY, false);
    assert_eq!(found.len(), 2);
    assert_eq!((found[0].number.as_str(), found[0].currency.as_str(), found[0].stock), ("999-NE555DR-XCT-ND", "EUR", Some(8123)));
    assert_eq!((found[0].package.as_str(), found[0].datasheet.as_str()), ("8-SOIC (0.154\", 3.90mm Width)", "https://example.com/datasheets/ne555.pdf"));
    assert_eq!(found[1].seller, "Example Trading");
    assert_eq!((found[1].lifecycle.as_str(), found[1].description.as_str()), ("Obsolete", "10 kOhms Chip Resistor 0603"));
}

#[test]
fn digikey_offers_reels_and_cut_tape_but_no_reel_with_a_fee() {
    let found = parts("digikey", DIGIKEY, true);
    let ways: Vec<(&str, Option<u64>, Option<u64>)> = found.iter().take(2).map(|f| (f.packaging.as_str(), f.minimum, f.multiple)).collect();
    assert_eq!(ways, [("Tape & Reel (TR)", Some(2500), Some(2500)), ("Cut Tape (CT)", Some(1), None)]);
    assert_eq!(found.len(), 3);
}

#[test]
fn octopart_lists_the_offers_of_all_sellers() {
    let found = parts("octopart", OCTOPART, true);
    assert_eq!(found.len(), 2);
    assert_eq!((found[0].seller.as_str(), found[0].currency.as_str()), ("Mouser", "EUR"));
    assert_eq!(found[0].prices, [step(1, 0.41), step(10, 0.286)], "one currency per offer");
    assert_eq!((found[1].stock, found[1].notes.len()), (None, 1));
    assert_eq!(found[0].props()["mouser"], "999-NE555DR-X", "the number belongs to the shop");
    assert_eq!(parts("octopart", OCTOPART, false).len(), 1);
    let spent = r#"{"errors":[{"message":"You have exceeded your part limit of 100."}],"data":{"supSearchMpn":null}}"#;
    assert_eq!(read(source("octopart").unwrap(), &reply(200, spent, false)).unwrap_err().kind, Kind::Limit);
}

#[test]
fn octopart_is_closed_and_the_others_are_not() {
    let closed: Vec<&str> = SOURCES.iter().filter(|s| s.info().closed.is_some()).map(|s| s.info().id).collect();
    assert_eq!(closed, ["octopart"]);
    assert_eq!(["lcsc", "digikey", "list", "mouser", "octopart"].map(may_keep), [true, true, true, false, false]);
}

#[test]
fn lcsc_replies() {
    let found = parts("lcsc", LCSC_SEARCH, false);
    assert_eq!((found[0].number.as_str(), found[0].mpn.as_str(), found[0].stock, found[0].basic), ("C1234501", "XR0603-10K", Some(123456), true));
    assert_eq!(found[0].prices, [step(1, 0.0052)]);
    assert_eq!(parts("lcsc", LCSC_LIST, true)[0].prices, [step(1, 0.1138), step(50, 0.0904), step(150, 0.0782)]);
    assert_eq!(found[0].props().into_iter().collect::<Vec<_>>(), [("lcsc".to_string(), "C1234501".to_string()), ("mpn".into(), "XR0603-10K".into())]);
}

#[test]
fn problems_are_told_apart() {
    let ask = |id: &str, r: Reply| read(source(id).unwrap(), &r).unwrap_err();
    let day = ask("mouser", reply(403, MOUSER_LIMIT, false));
    assert_eq!(day.kind, Kind::Limit);
    assert!(day.message.contains("today"), "{}", day.message);
    let wrong = r#"{"Errors":[{"Id":0,"Code":"Invalid","Message":"Invalid unique identifier.","ResourceKey":"InvalidIdentifier","PropertyName":"API Key"}],"SearchResults":null}"#;
    assert_eq!(ask("mouser", reply(200, wrong, false)).kind, Kind::Key, "said with status 200");
    assert_eq!(ask("mouser", reply(500, "<html>", false)).kind, Kind::Failed);
    assert_eq!(ask("mouser", reply(200, "<html>", false)).kind, Kind::Failed);
    assert_eq!(ask("digikey", reply(401, r#"{"title":"Unauthorized","status":401}"#, false)).kind, Kind::Key);
    let wait = ask("digikey", Reply { retry_after: Some("41".into()), ..reply(429, r#"{"StatusCode":429,"ErrorMessage":"BurstLimit exceeded"}"#, false) });
    assert_eq!((wait.kind, wait.retry_after), (Kind::Limit, Some(41)));
    assert!(wait.message.ends_with("Try again in 41 seconds."), "{}", wait.message);
    assert!(ask("digikey", reply(400, r#"{"detail":"Keywords is too long"}"#, false)).message.contains("too long"));
    assert!(ask("lcsc", reply(400, r#"{"error":"Invalid search","error_code":"invalid_search","message":"Add another"}"#, false)).message.contains("three letters"));
    assert_eq!(ask("lcsc", reply(429, r#"{"error":"Too many requests"}"#, false)).kind, Kind::Limit);
    assert!(ask("lcsc", reply(200, r#"{"error":"D1 query failed","message":"busy"}"#, false)).message.contains("busy"));
}

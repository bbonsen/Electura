//! The cost of a design, against amounts worked out by hand.

use std::collections::BTreeMap;

use electura_core::{config, netlist::netlist, Project};
use electura_parts::cost::{cost, csv, needs, More, Need, Options, Report, State};
use electura_parts::source::numbers;
use electura_parts::{Found, PriceStep};
use serde_json::{json, Value};

/// The example with three configurations, its parts with part numbers. The third configuration leaves
/// out the two lights, each a resistor (p39) and an LED (p40).
fn design(configuration: &str) -> Vec<Need> {
    let mut project: Value = serde_json::from_str(include_str!("../../../ui/examples/configurations.electura")).unwrap();
    let props = [("NE555", json!({ "mpn": "NE555P" })), ("1k", json!({ "mpn": "RES-1K" })), ("47k", json!({ "mpn": "RES-47K" })), ("330", json!({ "mpn": "RES-330", "manufacturer": "Example Passives" })), ("LED", json!({ "digikey": "77-LED-ND" }))];
    for part in project["sheets"].as_array_mut().unwrap().iter_mut().flat_map(|s| s["parts"].as_array_mut().unwrap()) {
        if let Some((_, more)) = props.iter().find(|(value, _)| part["value"] == *value) {
            part["props"].as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        }
    }
    let project: Project = serde_json::from_value(project).unwrap();
    needs(&netlist(&config::resolve(&project, configuration).unwrap()))
}

fn offer(source: &str, number: &str, mpn: &str, currency: &str, prices: &[(u64, f64)]) -> Found {
    Found {
        source: source.into(),
        seller: source.into(),
        number: number.into(),
        mpn: mpn.into(),
        currency: currency.into(),
        stock: Some(5000),
        prices: prices.iter().map(|&(quantity, price)| PriceStep { quantity, price }).collect(),
        date: "2026-12-31".into(),
        ..Found::default()
    }
}

fn offers() -> Vec<Found> {
    vec![
        offer("digikey", "1-RES-330-ND", "RES-330", "EUR", &[(1, 0.10), (10, 0.04), (100, 0.011)]),
        Found { minimum: Some(20), multiple: Some(20), ..offer("digikey", "77-LED-ND", "LED-G", "EUR", &[(20, 0.15), (100, 0.12)]) },
        Found { minimum: Some(25), multiple: Some(25), ..offer("digikey", "1-NE555P-ND", "NE555P", "EUR", &[(25, 0.42), (100, 0.31)]) },
        offer("lcsc", "C1", "RES-1K", "USD", &[(1, 0.02)]),
        Found { stock: Some(10), ..offer("digikey", "1-RES-47K-ND", "RES-47K", "EUR", &[(1, 0.05)]) },
        offer("digikey", "1-RES-331-ND", "RES-331", "EUR", &[(1, 0.0001)]),
    ]
}

fn boards(n: u64) -> Options {
    Options { boards: Some(n), ..Options::default() }
}

fn totals(r: &Report) -> Vec<(&str, f64, f64, usize)> {
    r.totals.iter().map(|t| (t.currency.as_str(), t.total, t.per_board, t.lines)).collect()
}

fn line<'a>(r: &'a Report, mpn_or_ref: &str) -> &'a electura_parts::cost::Line {
    r.lines.iter().find(|l| l.need.mpn == mpn_or_ref || l.need.refs.iter().any(|x| x == mpn_or_ref)).unwrap()
}

/// Thirty boards:
///
/// | Part | Needed | Bought | Price | Amount |
/// |---|---|---|---|---|
/// | RES-330, 2 per board | 60 | 100, as 60 × 0.04 = 2.40 is more | 0.011 | 1.10 EUR |
/// | LED, 2 per board | 60 = 3 × 20; 100 × 0.12 = 12.00 is more | 60 | 0.15 | 9.00 EUR |
/// | NE555P | 30 | 50 = 2 × 25 | 0.42 | 21.00 EUR |
/// | RES-47K | 30, only 10 in stock | 30 | 0.05 | 1.50 EUR |
/// | RES-1K | 30 | 30 | 0.02 | 0.60 USD |
///
/// Together 32.60 EUR and 0.60 USD. The capacitors and the connector have no part number.
#[test]
fn thirty_boards_worked_out_by_hand() {
    let r = cost(design("c1"), &offers(), &boards(30));
    assert_eq!(totals(&r), [("EUR", 32.60, 1.09, 4), ("USD", 0.60, 0.02, 1)]);
    let bought = |mpn: &str| line(&r, mpn).buy.as_ref().map(|b| (b.buy, b.more, b.price, b.total)).unwrap();
    assert_eq!(bought("RES-330"), (100, Some(More::Cheaper), 0.011, 1.10));
    assert_eq!(bought("NE555P"), (50, Some(More::Pack), 0.42, 21.00));
    assert_eq!(bought("RES-47K"), (30, None, 0.05, 1.50));
    let led = r.lines.iter().find(|l| l.need.numbers.contains_key("digikey")).unwrap();
    assert_eq!((led.needed, led.buy.as_ref().unwrap().total), (60, 9.00));
    assert_eq!(line(&r, "RES-47K").state, State::Short);
    assert_eq!((r.unpriced, r.short, r.currency.as_str()), (4, 1, "EUR"));
    assert_eq!(line(&r, "C1").state, State::NoNumber);
}

/// Without the lights: 21.00 + 1.50 EUR and 0.60 USD.
#[test]
fn what_a_configuration_does_not_fit_is_not_bought() {
    let r = cost(design("c3"), &offers(), &boards(30));
    assert_eq!(totals(&r), [("EUR", 22.50, 0.75, 2), ("USD", 0.60, 0.02, 1)]);
    assert!(r.lines.iter().all(|l| l.need.mpn != "RES-330" && l.need.numbers.is_empty()));
}

/// One board: 2 × 0.10, 20 × 0.15, 25 × 0.42, 1 × 0.05 = 0.20 + 3.00 + 10.50 + 0.05.
#[test]
fn one_board_pays_for_the_smallest_quantities() {
    let r = cost(design("c1"), &offers(), &Options::default());
    assert_eq!(totals(&r)[0], ("EUR", 13.75, 13.75, 4));
}

/// Eight boards: apart, three times 8 × 0.10 = 2.40; together 24 × 0.05 = 1.20.
#[test]
fn one_part_is_bought_together_whatever_numbers_its_components_have() {
    let props = [json!({ "mpn": "A-1" }), json!({ "mpn": "a-1", "digikey": "D1" }), json!({ "mpn": "A-1", "digikey": "D2" }), json!({ "mpn": "A-1", "manufacturer": "Other" })];
    let parts: Vec<Value> = props.iter().enumerate().map(|(i, p)| json!({ "id": format!("p{i}"), "symbol": "x:R", "x": i * 100, "y": 0, "ref": format!("R{}", i + 1), "value": "1k", "props": p })).collect();
    let project: Project = serde_json::from_value(json!({
        "name": "x", "root": "s1", "symbols": { "x:R": { "id": "x:R", "name": "R", "pins": [] } }, "sheets": [{ "id": "s1", "name": "Main", "parts": parts }]
    })).unwrap();
    let lines = needs(&netlist(&project));
    let refs: Vec<String> = lines.iter().map(|l| l.refs.join(" ")).collect();
    assert_eq!(refs, ["R1 R2 R4", "R3"], "D1 and D2 are two things to buy");
    let r = cost(vec![lines[0].clone()], &[offer("list", "", "A-1", "EUR", &[(1, 0.10), (20, 0.05)])], &boards(8));
    assert_eq!(totals(&r), [("EUR", 1.20, 0.15, 1)]);
}

fn need(mpn: &str, qty: u64) -> Need {
    Need { key: "R1".into(), refs: vec!["R1".into()], qty, mpn: mpn.into(), ..Need::default() }
}

#[test]
fn currencies_are_never_compared_or_added() {
    let list = [offer("lcsc", "C1", "A", "USD", &[(1, 0.01)]), offer("mouser", "M1", "A", "EUR", &[(1, 5.0)]), offer("mouser", "M2", "B", "EUR", &[(1, 1.0)])];
    let two = || vec![need("A", 1), Need { key: "R2".into(), ..need("B", 1) }];
    let r = cost(two(), &list, &Options::default());
    assert_eq!(totals(&r), [("EUR", 6.0, 6.0, 2)], "euros, as both lines can be had in them");
    assert_eq!(r.currencies, ["EUR", "USD"]);
    let r = cost(two(), &list, &Options { currency: Some("USD".into()), ..Options::default() });
    assert_eq!(totals(&r), [("EUR", 1.0, 1.0, 1), ("USD", 0.01, 0.01, 1)]);
}

#[test]
fn a_person_can_choose_another_offer() {
    let list = [offer("mouser", "M1", "A", "EUR", &[(1, 5.0)]), offer("digikey", "D1", "A", "EUR", &[(1, 1.0)])];
    let r = cost(vec![need("A", 1)], &list, &Options { choose: BTreeMap::from([("R1".into(), "mouser|mouser|M1".into())]), ..Options::default() });
    assert_eq!(totals(&r), [("EUR", 5.0, 5.0, 1)]);
    assert_eq!(r.lines[0].offers.len(), 2);
}

#[test]
fn what_is_in_stock_comes_before_what_is_cheap() {
    let list = [Found { stock: Some(0), ..offer("digikey", "D1", "A", "EUR", &[(1, 1.0)]) }, offer("mouser", "M1", "A", "EUR", &[(1, 5.0)])];
    assert_eq!(cost(vec![need("A", 1)], &list, &Options::default()).lines[0].buy.as_ref().unwrap().number, "M1");
    // A larger quantity is no bargain when there is not that much.
    let list = [Found { stock: Some(60), ..offer("mouser", "M1", "A", "EUR", &[(1, 1.0), (100, 0.1)]) }];
    let r = cost(vec![need("A", 50)], &list, &Options::default());
    assert_eq!((r.lines[0].buy.as_ref().unwrap().buy, r.short), (50, 0));
}

#[test]
fn what_has_no_price_is_said_and_not_free() {
    let list = [offer("mouser", "M1", "A", "EUR", &[]), offer("mouser", "M9", "A-2", "EUR", &[(1, 1.0)])];
    let r = cost(vec![need("A", 1), Need { key: "R2".into(), ..need("C", 1) }], &list, &Options::default());
    assert_eq!(r.lines.iter().map(|l| l.state).collect::<Vec<_>>(), [State::NoPrice, State::NotFound], "A-2 is another part than A");
    assert!(r.totals.is_empty());
    assert_eq!(r.unpriced, 2);
}

#[test]
fn a_number_that_leads_to_another_part_is_noted() {
    let mut n = need("A", 1);
    n.numbers.insert("mouser".into(), "M9".into());
    let list = [offer("mouser", "M9", "B", "EUR", &[(1, 1.0)]), offer("mouser", "M1", "A", "EUR", &[(1, 0.5)])];
    let r = cost(vec![n], &list, &Options::default());
    let buy = r.lines[0].buy.as_ref().unwrap();
    assert_eq!(buy.number, "M9", "the order number in the design counts");
    assert_eq!(buy.notes, ["M9 is B there, and A in the design."]);
}

#[test]
fn each_number_is_asked_for_once() {
    let mut with = need("LED-G", 1);
    with.numbers.insert("digikey".into(), "77-LED-ND".into());
    let all = [with, need("A", 1), need("a ", 2), need("", 1)];
    assert_eq!(numbers("digikey", &all), ["77-LED-ND", "A"]);
    assert_eq!(numbers("mouser", &all), ["LED-G", "A"]);
}

#[test]
fn the_file_has_the_prices_that_may_be_stored() {
    let list = [offer("digikey", "D1", "A", "EUR", &[(1, 1.25)]), offer("mouser", "=M1", "B", "EUR", &[(1, 7.77)])];
    let r = cost(vec![need("A", 1), Need { key: "R2".into(), refs: vec!["R2".into()], ..need("B", 1) }, Need { key: "R3".into(), ..need("", 1) }], &list, &boards(2));
    assert_eq!(totals(&r), [("EUR", 18.04, 9.02, 2)], "on screen both count");
    let text = csv(&r);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[1].contains("1.25,2.50,EUR,5000"), "{}", lines[1]);
    assert!(!text.contains("7.77") && !text.contains("15.54") && !text.contains("18.04"), "{text}");
    assert!(lines[2].contains("'=M1") && lines[2].contains("terms of Mouser"), "{}", lines[2]);
    assert!(lines[4].starts_with("Total for 2 boards,,,,,,,,,,,2.50,EUR"), "{}", lines[4]);
    assert_eq!(lines[5].split(',').next().unwrap(), "Not in the total: what comes from Mouser");
    assert!(lines[6].starts_with("Not in the total: 1 without a price"));
}

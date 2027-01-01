//! Changing a design by naming parts, pins and nets.

use electura_core::edit::{edit, Edit};
use electura_core::model::*;
use electura_core::netlist::{analyze, netlist, Netlist};
use electura_core::{erc, proposal, Project};
use serde_json::json;

fn example() -> Project {
    serde_json::from_str(include_str!("../../../ui/examples/blinky.electura")).unwrap()
}

/// The symbols of the example, and an LED: enough of a library for these tests.
fn library(id: &str) -> Option<Symbol> {
    example().symbols.get(id).cloned()
}

fn edits(v: serde_json::Value) -> Vec<Edit> {
    serde_json::from_value(v).unwrap()
}

fn run(p: &Project, v: serde_json::Value) -> Result<(Project, Vec<String>), String> {
    edit(p, &edits(v), &library)
}

fn net<'a>(n: &'a Netlist, pin: &str) -> &'a str {
    let (r, p) = pin.split_once('.').unwrap();
    n.nets.iter().find(|n| n.nodes.iter().any(|x| x.reference == r && x.pin == p)).map_or("", |n| &n.name)
}

fn power_led() -> serde_json::Value {
    json!([
        { "op": "add_part", "symbol": "builtin:R", "value": "1k", "pins": { "1": "+5V", "2": "PWR_LED" } },
        { "op": "add_part", "symbol": "builtin:LED", "value": "green", "pins": { "A": "PWR_LED", "K": "GND" } }
    ])
}

#[test]
fn a_power_led_on_the_supply() {
    let p = example();
    let before = erc::check(&p).issues.len();
    let (q, did) = run(&p, power_led()).unwrap();
    let n = netlist(&q);
    assert_eq!(did.len(), 2, "{did:?}");
    let (r, d) = ("R5", "D3");
    assert!(did[0].contains(r) && did[1].contains(d), "{did:?}");
    assert_eq!([net(&n, "R5.1"), net(&n, "R5.2"), net(&n, "D3.2"), net(&n, "D3.1")], ["+5V", "PWR_LED", "PWR_LED", "GND"]);
    let issues = erc::check(&q).issues;
    assert_eq!(issues.len(), before, "{issues:?}");
    // The rest of the drawing is as it was, and the change can be taken as a proposal.
    let all = proposal::between("Power LED", "", &p, q);
    assert!(all.changes.iter().all(|c| c.text.starts_with("Add")), "{:?}", all.changes);
}

/// The same as when the user places it: `placeClick` in `ui/src/editor.js`.
#[test]
fn a_part_takes_along_what_its_symbol_knows() {
    let known = ["lcsc", "mouser", "digikey", "mpn", "manufacturer", "datasheet", "height"];
    let mut p = example();
    let led = &mut p.symbols.get_mut("builtin:LED").unwrap().props;
    led.extend(known.iter().map(|k| (k.to_string(), format!("of {k}"))));
    led.insert("keywords".into(), "led".into());
    let (q, _) = run(&p, json!([{ "op": "add_part", "symbol": "builtin:LED", "pins": { "K": "GND" } }])).unwrap();
    let d = q.sheets.iter().flat_map(|s| &s.parts).find(|p| p.reference == "D3").unwrap();
    for k in known {
        assert_eq!(d.props.get(k), Some(&format!("of {k}")));
    }
    assert!(!d.props.contains_key("keywords"));
}

#[test]
fn a_second_part_is_drawn_in_line_with_the_first() {
    let (q, _) = run(&example(), power_led()).unwrap();
    let s = q.sheet("main").unwrap();
    let find = |r: &str| s.parts.iter().find(|p| p.reference == r).unwrap();
    let (r, d) = (find("R5"), find("D3"));
    assert_eq!(r.x, d.x, "one below the other: {r:?} {d:?}");
    assert!(d.y > r.y);
    assert_eq!(s.labels.iter().filter(|l| l.text == "PWR_LED").count(), 1);
}

#[test]
fn either_all_edits_are_made_or_none() {
    let e = run(&example(), json!([{ "op": "set", "ref": "R1", "value": "2k" }, { "op": "set", "ref": "R99", "value": "2k" }])).unwrap_err();
    assert_eq!(e, "edit 2: There is no part R99.");
}

#[test]
fn mistakes_are_explained() {
    let p = example();
    let err = |v| run(&p, v).unwrap_err();
    assert!(err(json!([{ "op": "add_part", "symbol": "builtin:Nope" }])).contains("no symbol 'builtin:Nope'"));
    assert!(err(json!([{ "op": "add_part", "symbol": "builtin:R", "pins": { "3": "GND" } }])).contains("Its pins: 1, 2."));
    assert!(err(json!([{ "op": "add_part", "symbol": "builtin:GND" }])).contains("supply symbol"));
    assert!(err(json!([{ "op": "add_part", "symbol": "builtin:R", "ref": "R1" }])).contains("R1 is taken"));
    assert!(err(json!([{ "op": "add_part", "symbol": "builtin:R", "sheet": "Nowhere" }])).contains("no sheet 'Nowhere'"));
    assert!(err(json!([{ "op": "connect", "pin": "R1.7", "to": "GND" }])).contains("R1 has no pin '7'"));
    assert!(err(json!([{ "op": "connect", "pin": "R1.1", "to": "D[0..3]" }])).contains("is a bus"));
    assert!(err(json!([{ "op": "connect", "pin": "R1.1", "to": "R3.1" }])).contains("another sheet"));
    assert!(err(json!([{ "op": "move_on_board", "ref": "R1", "x": 1, "y": 1 }])).contains("no board"));
    assert!(serde_json::from_value::<Edit>(json!({ "op": "set", "ref": "R1", "valeu": "2k" })).is_err(), "a misspelt member is not ignored");
}

#[test]
fn parts_can_be_connected_to_pins() {
    let p = example();
    // A capacitor across R1, by naming the pins of R1.
    let (q, did) = run(&p, json!([{ "op": "add_part", "symbol": "builtin:C", "value": "100n", "near": "R1", "pins": { "1": "R1.1", "2": "R1.2" } }])).unwrap();
    let n = netlist(&q);
    let c = did[0].split_whitespace().nth(1).unwrap();
    assert_eq!(net(&n, &format!("{c}.1")), net(&n, "R1.1"));
    assert_eq!(net(&n, &format!("{c}.2")), net(&n, "R1.2"));
    assert_ne!(net(&n, "R1.1"), net(&n, "R1.2"));
}

#[test]
fn loose_parts_are_connected_afterwards() {
    let p = example();
    let (q, _) = run(&p, json!([
        { "op": "add_part", "symbol": "builtin:R", "value": "1k" },
        { "op": "add_part", "symbol": "builtin:R", "value": "2k" },
        { "op": "connect", "pin": "R5.2", "to": "R6.1" },
        { "op": "connect", "pin": "R5.1", "to": "+5V" },
        { "op": "connect", "pin": "R6.2", "to": "GND" }
    ])).unwrap();
    let n = netlist(&q);
    assert_eq!([net(&n, "R5.1"), net(&n, "R6.2")], ["+5V", "GND"]);
    assert!(!net(&n, "R5.2").is_empty() && net(&n, "R5.2") == net(&n, "R6.1"));
}

#[test]
fn a_part_on_a_sheet_that_is_used_twice_gets_a_number_for_each() {
    let p = example();
    let (q, did) = run(&p, json!([{ "op": "add_part", "symbol": "builtin:R", "value": "10k", "near": "R3", "pins": { "1": "GND", "2": "D1.A" } }])).unwrap();
    assert!(did[0].starts_with("Added R5 and R6"), "{did:?}");
    let n = netlist(&q);
    assert_eq!([net(&n, "R5.1"), net(&n, "R6.1")], ["GND", "GND"]);
    assert_eq!([net(&n, "R5.2"), net(&n, "R6.2")], [net(&n, "D1.2"), net(&n, "D2.2")]);
}

#[test]
fn facts_of_a_part() {
    let (q, did) = run(&example(), json!([{ "op": "set", "ref": "r1", "value": "4k7", "footprint": "X", "dnp": true, "props": { "mpn": "ABC" } }])).unwrap();
    let c = netlist(&q).components.into_iter().find(|c| c.reference == "R1").unwrap();
    assert_eq!((c.value.as_str(), c.footprint.as_str(), c.dnp, c.props["mpn"].as_str()), ("4k7", "X", true, "ABC"));
    assert!(did[0].contains("4k7") && did[0].contains("not fitted"));
}

#[test]
fn what_hung_on_a_removed_part_alone_goes_with_it() {
    let p = example();
    let (added, did) = run(&p, power_led()).unwrap();
    let names: Vec<&str> = did.iter().map(|d| d.split_whitespace().nth(1).unwrap()).collect();
    let (q, _) = run(&added, json!([{ "op": "remove", "items": names }])).unwrap();
    let (a, b) = (p.sheet("main").unwrap(), q.sheet("main").unwrap());
    assert_eq!((a.parts.len(), a.wires.len(), a.labels.len()), (b.parts.len(), b.wires.len(), b.labels.len()));
    // What others still use stays.
    let (q, _) = run(&p, json!([{ "op": "remove", "items": ["R1"] }])).unwrap();
    let (x, y) = (netlist(&p), netlist(&q));
    for pin in ["U1.8", "U1.1", "C1.1", "R2.2"] {
        assert_eq!(net(&x, pin).is_empty(), net(&y, pin).is_empty(), "{pin}");
    }
}

#[test]
fn a_locked_component_stays_where_it_is() {
    let mut p = example();
    let c = BoardComponent { reference: "R1".into(), x: 1.0, y: 2.0, ..Default::default() };
    p.board = Some(Board { components: vec![c.clone(), BoardComponent { reference: "R2".into(), locked: true, ..c }], ..Default::default() });
    let (q, _) = run(&p, json!([{ "op": "move_on_board", "ref": "R1", "x": 5, "y": 6.5, "rot": 450, "side": "bottom" }])).unwrap();
    let c = &q.board.unwrap().components[0];
    assert_eq!((c.x, c.y, c.rot, c.side), (5.0, 6.5, 90.0, BoardSide::Bottom));
    assert!(run(&p, json!([{ "op": "move_on_board", "ref": "R2", "x": 5, "y": 6 }])).unwrap_err().contains("locked"));
}

/// Many parts one after the other: no net is ever joined to another one by where things land.
#[test]
fn a_crowded_sheet_stays_correct() {
    let mut p = example();
    let nets = ["+5V", "GND", "A", "B", "C", "U1.3", "R1.2", "TRIG"];
    for i in 0..40 {
        let (x, y) = (nets[i % nets.len()], nets[(i * 3 + 1) % nets.len()]);
        if x == y {
            continue;
        }
        let part = ["builtin:R", "builtin:C", "builtin:LED"][i % 3];
        let near = ["R1", "U1", "R2", "C1"][i % 4];
        let (q, did) = run(&p, json!([{ "op": "add_part", "symbol": part, "near": near, "pins": { "1": x, "2": y } }])).unwrap_or_else(|e| panic!("{i}: {e}"));
        let r = did[0].split_whitespace().nth(1).unwrap().to_string();
        let a = analyze(&q);
        let of = |pin: String| net(&a.netlist, &pin).to_string();
        for (pin, to) in [("1", x), ("2", y)] {
            let want = if to.contains('.') { of(to.into()) } else { to.to_string() };
            assert_eq!(of(format!("{r}.{pin}")), want, "{i}: {}", did[0]);
        }
        p = q;
    }
}

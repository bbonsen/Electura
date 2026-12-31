//! The flag that marks a net as supplied, on its way to KiCad's `PWR_FLAG` and back.

mod common;

use electura_core::{erc, netlist, LabelKind, Label, Part, Pin, PinDir, PinType, Project, Symbol};
use electura_kicad::{export_schematic, import_schematic};
use electura_library::supplied_flag;

/// A chip whose two supply pins hang on nothing but a net name, and a flag on one of them.
fn project() -> Project {
    let mut p = Project::new("Flag");
    let pin = |number: &str, name: &str, y: f64| Pin { number: number.into(), name: name.into(), x: 0.0, y, length: 10.0, dir: PinDir::Right, kind: PinType::PowerIn, ..Default::default() };
    let chip = Symbol { id: "t:CHIP".into(), name: "CHIP".into(), prefix: "U".into(), units: 1, pins: vec![pin("1", "VA", 0.0), pin("2", "VB", 50.0)], ..Default::default() };
    let flag = supplied_flag();
    let s = &mut p.sheets[0];
    let part = |id: &str, symbol: &str, reference: &str, value: &str, y: f64| Part { id: id.into(), symbol: symbol.into(), reference: reference.into(), value: value.into(), x: 400.0, y, unit: 1, ..Default::default() };
    s.parts.push(part("p1", "t:CHIP", "U1", "CHIP", 300.0));
    s.parts.push(part("p2", "builtin:Supplied", "#FLG1", "Supplied", 300.0));
    for (id, text, y) in [("l1", "VA", 300.0), ("l2", "VB", 350.0)] {
        s.labels.push(Label { id: id.into(), x: 400.0, y, rot: 180, text: text.into(), kind: LabelKind::Local, ..Default::default() });
    }
    p.symbols.insert(chip.id.clone(), chip);
    p.symbols.insert(flag.id.clone(), flag);
    p
}

/// The names of the nets that nothing supplies.
fn unsupplied(p: &Project) -> Vec<String> {
    erc::check(p).issues.into_iter().filter(|i| i.code == "power-unsupplied").map(|i| i.message.split('\'').nth(1).unwrap_or("").to_string()).collect()
}

#[test]
fn the_flag_takes_kicads_name_and_gets_its_own_back() {
    let p = project();
    assert_eq!(unsupplied(&p), ["VB"]);
    let files = export_schematic(&p).unwrap();
    let text = &files[0].1;
    assert!(text.contains("(lib_id \"power:PWR_FLAG\")") && text.contains("(property \"Value\" \"PWR_FLAG\""));
    assert!(!text.contains("Supplied\"") && !text.contains("builtin:"), "nothing of the name in Electura is left");
    let back = import_schematic(text, "Flag", &|_| None).unwrap().project;
    let flag = back.sheets[0].parts.iter().find(|x| x.reference == "#FLG1").unwrap();
    assert_eq!((flag.symbol.as_str(), flag.value.as_str()), ("builtin:Supplied", "Supplied"));
    assert_eq!(back.symbols["builtin:Supplied"], supplied_flag());
    assert_eq!(unsupplied(&back), ["VB"]);
}

/// A flag from a KiCad library beside Electura's own: both are the one symbol KiCad knows.
#[test]
fn kicads_own_flag_stays_and_the_other_joins_it() {
    let mut p = project();
    let theirs = Symbol { id: "kicad:power:PWR_FLAG".into(), name: "PWR_FLAG".into(), graphics: vec![], ..supplied_flag() };
    p.symbols.insert(theirs.id.clone(), theirs.clone());
    p.sheets[0].parts.push(Part { id: "p3".into(), symbol: theirs.id.clone(), reference: "#FLG2".into(), value: "PWR_FLAG".into(), x: 400.0, y: 350.0, unit: 1, ..Default::default() });
    assert!(unsupplied(&p).is_empty());
    let text = &export_schematic(&p).unwrap()[0].1;
    assert_eq!(text.matches("(symbol \"power:PWR_FLAG\"").count(), 1);
    assert_eq!(text.matches("(lib_id \"power:PWR_FLAG\")").count(), 2);
    let back = import_schematic(text, "Flag", &|_| None).unwrap().project;
    assert!(back.symbols.contains_key("kicad:power:PWR_FLAG") && !back.symbols.contains_key("builtin:Supplied"));
    assert!(unsupplied(&back).is_empty());
}

/// KiCad's own check: only the net without the flag lacks a source, the flag is on the power symbol
/// list of KiCad's library, and it is no component.
#[test]
#[ignore]
fn kicad_takes_the_flag_for_its_own() {
    let cli = common::kicad_cli().expect("kicad-cli not found (set KICAD_CLI)");
    let dir = common::scratch_dir("flag");
    let erc = |p: &Project, name: &str| {
        let dir = dir.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let files = export_schematic(p).unwrap();
        for (file, text) in &files {
            std::fs::write(dir.join(file), text).unwrap();
        }
        let report = dir.join("erc.json");
        let sheet = dir.join(&files[0].0);
        common::run_cli(&cli, &["sch", "erc", "--severity-all", "--format", "json", "-o", report.to_str().unwrap(), sheet.to_str().unwrap()]);
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(report).unwrap()).unwrap();
        let found: Vec<(String, String)> = v["sheets"].as_array().unwrap().iter().flat_map(|s| s["violations"].as_array().unwrap())
            .map(|x| (x["type"].as_str().unwrap().to_string(), x["items"].to_string())).collect();
        (found, common::kicad_netlist(&cli, &sheet))
    };
    let undriven = |found: &[(String, String)]| found.iter().filter(|(t, _)| t == "power_pin_not_driven").map(|(_, i)| i.contains("Pin 1")).collect::<Vec<_>>();
    let with = project();
    let mut without = project();
    without.sheets[0].parts.pop();
    let (found, list) = erc(&with, "with");
    println!("KiCad finds: {found:#?}");
    assert_eq!(undriven(&found), [false], "only pin 2 has no source");
    assert_eq!(undriven(&erc(&without, "without").0).len(), 2, "without the flag neither has one");
    assert_eq!(list.components.iter().map(|c| c.reference.as_str()).collect::<Vec<_>>(), ["U1"]);
    // KiCad knows the library and finds the symbol in it.
    assert!(!found.iter().any(|(t, i)| t == "lib_symbol_issues" && i.contains("#FLG1")), "{found:?}");
    assert_eq!(netlist::netlist(&with).components.len(), 1);
}

//! End-to-end tests of connectivity, ERC, annotation and exports on small hand-built projects.

use electura_core::annotate::annotate;
use electura_core::bom::{bom, bom_csv};
use electura_core::erc::check;
use electura_core::export::kicad_netlist;
use electura_core::netlist::{netlist, Netlist};
use electura_core::*;

fn pin(number: &str, name: &str, x: f64, y: f64, kind: PinType) -> Pin {
    Pin { number: number.into(), name: name.into(), x, y, length: 10.0, kind, ..Default::default() }
}

fn symbols() -> std::collections::BTreeMap<String, Symbol> {
    let mut m = std::collections::BTreeMap::new();
    let r = Symbol {
        id: "t:R".into(),
        name: "R".into(),
        prefix: "R".into(),
        units: 1,
        pins: vec![pin("1", "", 0.0, -20.0, PinType::Passive), pin("2", "", 0.0, 20.0, PinType::Passive)],
        ..Default::default()
    };
    let gnd = Symbol {
        id: "t:GND".into(),
        name: "GND".into(),
        prefix: "#PWR".into(),
        units: 1,
        power: true,
        pins: vec![pin("1", "GND", 0.0, 0.0, PinType::PowerIn)],
        ..Default::default()
    };
    // A buffer: input on the left, output on the right, supply on top.
    let buf = Symbol {
        id: "t:BUF".into(),
        name: "BUF".into(),
        prefix: "U".into(),
        units: 1,
        pins: vec![
            pin("1", "A", -30.0, 0.0, PinType::Input),
            pin("2", "Y", 30.0, 0.0, PinType::Output),
            pin("3", "VCC", 0.0, -20.0, PinType::PowerIn),
        ],
        ..Default::default()
    };
    // Dual gate: unit 1 has pins 1/2, unit 2 has pins 3/4.
    let dual = Symbol {
        id: "t:DUAL".into(),
        name: "DUAL".into(),
        prefix: "U".into(),
        units: 2,
        pins: vec![
            Pin { unit: 1, ..pin("1", "A", -20.0, 0.0, PinType::Input) },
            Pin { unit: 1, ..pin("2", "Y", 20.0, 0.0, PinType::Output) },
            Pin { unit: 2, ..pin("3", "A", -20.0, 0.0, PinType::Input) },
            Pin { unit: 2, ..pin("4", "Y", 20.0, 0.0, PinType::Output) },
        ],
        ..Default::default()
    };
    for s in [r, gnd, buf, dual] {
        m.insert(s.id.clone(), s);
    }
    m
}

fn part(id: &str, symbol: &str, reference: &str, x: f64, y: f64) -> Part {
    Part { id: id.into(), symbol: symbol.into(), reference: reference.into(), x, y, unit: 1, value: String::new(), ..Default::default() }
}

fn wire(id: &str, x1: f64, y1: f64, x2: f64, y2: f64) -> Wire {
    Wire { id: id.into(), x1, y1, x2, y2, bus: false }
}

fn bus(id: &str, x1: f64, y1: f64, x2: f64, y2: f64) -> Wire {
    Wire { id: id.into(), x1, y1, x2, y2, bus: true }
}

fn label(id: &str, text: &str, x: f64, y: f64, kind: LabelKind) -> Label {
    Label { id: id.into(), text: text.into(), x, y, kind, ..Default::default() }
}

fn project() -> Project {
    let mut p = Project::new("Test");
    p.symbols = symbols();
    p
}

/// Net name -> sorted "REF.PIN" list.
fn nets(n: &Netlist) -> std::collections::BTreeMap<String, Vec<String>> {
    n.nets
        .iter()
        .filter(|net| !net.nodes.is_empty())
        .map(|net| (net.name.clone(), net.nodes.iter().map(|x| format!("{}.{}", x.reference, x.pin)).collect()))
        .collect()
}

fn codes(p: &Project) -> Vec<String> {
    check(p).issues.iter().map(|i| i.code.clone()).collect()
}

#[test]
fn divider_with_power_symbols_and_label() {
    let mut p = project();
    let s = &mut p.sheets[0];
    s.parts.push(part("p1", "t:R", "R1", 0.0, 0.0));
    s.parts.push(part("p2", "t:R", "R2", 0.0, 60.0));
    s.parts.push(Part { value: "VCC".into(), ..part("p3", "t:GND", "#PWR", 0.0, -20.0) });
    s.parts.push(Part { value: "GND".into(), ..part("p4", "t:GND", "#PWR", 0.0, 80.0) });
    s.wires.push(wire("w1", 0.0, 20.0, 0.0, 40.0));
    s.labels.push(label("l1", "OUT", 0.0, 30.0, LabelKind::Local));
    let n = netlist(&p);
    let got = nets(&n);
    assert_eq!(got["VCC"], ["R1.1"]);
    assert_eq!(got["OUT"], ["R1.2", "R2.1"]);
    assert_eq!(got["GND"], ["R2.2"]);
    assert_eq!(n.components.len(), 2, "power symbols are not components");
    assert_eq!(n.item_nets["/|w1"], n.item_nets["/|p1|2"]);
    assert!(codes(&p).is_empty(), "{:?}", check(&p).issues);
}

#[test]
fn crossing_wires_do_not_connect_but_tees_do() {
    let mut p = project();
    let s = &mut p.sheets[0];
    // R1..R4 around a cross centred on (100, 100).
    s.parts.push(part("p1", "t:R", "R1", 100.0, 40.0)); // pin 2 at (100, 60)
    s.parts.push(part("p2", "t:R", "R2", 100.0, 160.0)); // pin 1 at (100, 140)
    s.parts.push(Part { rot: 90, ..part("p3", "t:R", "R3", 40.0, 100.0) }); // rot 90: pin 1 at (60,100)
    s.parts.push(Part { rot: 90, ..part("p4", "t:R", "R4", 160.0, 100.0) }); // pin 2 at (140,100)
    s.wires.push(wire("w1", 100.0, 60.0, 100.0, 140.0));
    s.wires.push(wire("w2", 60.0, 100.0, 140.0, 100.0));
    let got = nets(&netlist(&p));
    assert!(got.values().any(|v| v == &["R1.2", "R2.1"]), "{got:?}");
    assert!(got.values().any(|v| v == &["R3.1", "R4.2"]), "{got:?}");

    // Replace the horizontal wire by two that end on the vertical one: now all four join.
    let s = &mut p.sheets[0];
    s.wires.pop();
    s.wires.push(wire("w2", 60.0, 100.0, 100.0, 100.0));
    s.wires.push(wire("w3", 100.0, 100.0, 140.0, 100.0));
    let got = nets(&netlist(&p));
    assert!(got.values().any(|v| v == &["R1.2", "R2.1", "R3.1", "R4.2"]), "{got:?}");
}

/// A child sheet with one resistor between ports IN and OUT, used by two blocks in series.
fn hierarchical() -> Project {
    let mut p = project();
    let mut child = Sheet::new("s2", "Stage");
    child.parts.push(part("c1", "t:R", "R1", 100.0, 100.0));
    child.wires.push(wire("cw1", 100.0, 80.0, 60.0, 80.0));
    child.wires.push(wire("cw2", 100.0, 120.0, 140.0, 120.0));
    child.labels.push(Label { dir: PortDir::In, ..label("cl1", "IN", 60.0, 80.0, LabelKind::Port) });
    child.labels.push(Label { dir: PortDir::Out, ..label("cl2", "OUT", 140.0, 120.0, LabelKind::Port) });
    p.sheets.push(child);
    let pins = vec![
        BlockPin { name: "IN".into(), side: Side::Left, pos: 20.0 },
        BlockPin { name: "OUT".into(), side: Side::Right, pos: 20.0 },
    ];
    let root = &mut p.sheets[0];
    root.blocks.push(Block { id: "b1".into(), x: 100.0, y: 0.0, w: 60.0, h: 40.0, name: "A".into(), sheet: "s2".into(), pins: pins.clone() });
    root.blocks.push(Block { id: "b2".into(), x: 200.0, y: 0.0, w: 60.0, h: 40.0, name: "B".into(), sheet: "s2".into(), pins });
    // source resistor -> A -> B -> load resistor
    root.parts.push(Part { rot: 90, ..part("p1", "t:R", "R10", 60.0, 20.0) }); // pins at (80,20) and (40,20)
    root.wires.push(wire("w1", 80.0, 20.0, 100.0, 20.0));
    root.wires.push(wire("w2", 160.0, 20.0, 200.0, 20.0));
    root.wires.push(wire("w3", 260.0, 20.0, 300.0, 20.0));
    root.labels.push(label("l1", "MID", 180.0, 20.0, LabelKind::Local));
    root.parts.push(Part { rot: 90, ..part("p2", "t:R", "R11", 320.0, 20.0) }); // pin 2 at (300,20)
    p
}

#[test]
fn ports_connect_through_blocks_and_instances_get_own_refs() {
    let mut p = hierarchical();
    assert!(codes(&p).contains(&"duplicate-ref".to_string()), "two instances share R1 before annotation");
    let changed = annotate(&mut p, false);
    assert_eq!(changed, 1, "only the second instance needs a new reference");
    assert_eq!(p.instance_refs["/b1"]["c1"], "R1");
    assert_eq!(p.instance_refs["/b2"]["c1"], "R2");
    assert_eq!(annotate(&mut p, false), 0, "annotation is stable");

    let n = netlist(&p);
    let got = nets(&n);
    // rot 90 maps pin 1 (0,-20) to (20,0): R10.1 is at (80,20), R11.2 at (300,20).
    assert_eq!(got["MID"], ["R1.2", "R2.1"], "{got:?}");
    assert!(got.values().any(|v| v == &["R1.1", "R10.1"]), "{got:?}");
    assert!(got.values().any(|v| v == &["R2.2", "R11.2"]), "{got:?}");
    assert_eq!(n.instances.len(), 3);
    assert_eq!(n.instances[1].name, "/A");
    let c = codes(&p);
    assert!(!c.contains(&"duplicate-ref".to_string()), "{c:?}");
}

#[test]
fn net_names_prefer_the_shallowest_label() {
    let mut p = hierarchical();
    annotate(&mut p, false);
    // The first stage's input has no name on the root sheet, so the child's port names it.
    let n = netlist(&p);
    assert!(n.nets.iter().any(|net| net.name == "/A/IN"), "{:?}", n.nets.iter().map(|n| &n.name).collect::<Vec<_>>());
    // MID on the root wins over /A/OUT and /B/IN.
    assert!(!n.nets.iter().any(|net| net.name == "/A/OUT" || net.name == "/B/IN"));
}

#[test]
fn recursive_sheets_are_reported_not_followed() {
    let mut p = hierarchical();
    p.sheets[1].blocks.push(Block { id: "b9".into(), name: "Self".into(), sheet: "s2".into(), w: 40.0, h: 40.0, x: 300.0, y: 300.0, pins: vec![] });
    let c = codes(&p);
    assert!(c.contains(&"recursive-sheet".to_string()), "{c:?}");
}

#[test]
fn buses_connect_members_by_name_and_through_hierarchy_by_position() {
    let mut p = project();
    // Child: bus port D[0..1]; its members D0 and D1 each go to a resistor.
    let mut child = Sheet::new("s2", "Sink");
    child.labels.push(label("cl0", "D[0..1]", 0.0, 0.0, LabelKind::Port));
    child.parts.push(part("c1", "t:R", "R1", 100.0, 100.0));
    child.parts.push(part("c2", "t:R", "R2", 200.0, 100.0));
    child.labels.push(label("cl1", "D0", 100.0, 80.0, LabelKind::Local));
    child.labels.push(label("cl2", "D1", 200.0, 80.0, LabelKind::Local));
    p.sheets.push(child);

    let root = &mut p.sheets[0];
    root.blocks.push(Block {
        id: "b1".into(),
        x: 200.0,
        y: 0.0,
        w: 60.0,
        h: 40.0,
        name: "Sink".into(),
        sheet: "s2".into(),
        pins: vec![BlockPin { name: "D[0..1]".into(), side: Side::Left, pos: 20.0 }],
    });
    // A bus named differently on the root: members map by position (ADDR3 -> D0, ADDR4 -> D1).
    root.wires.push(bus("bw1", 100.0, 20.0, 200.0, 20.0));
    root.labels.push(label("l0", "ADDR[3..4]", 150.0, 20.0, LabelKind::Local));
    // Two taps from resistors.
    root.parts.push(part("p1", "t:R", "R10", 120.0, 60.0)); // pin 1 at (120, 40)
    root.parts.push(part("p2", "t:R", "R11", 140.0, 60.0)); // pin 1 at (140, 40)
    root.wires.push(wire("w1", 120.0, 40.0, 120.0, 20.0));
    root.wires.push(wire("w2", 140.0, 40.0, 140.0, 20.0));
    root.labels.push(label("l1", "ADDR3", 120.0, 30.0, LabelKind::Local));
    root.labels.push(label("l2", "ADDR4", 140.0, 30.0, LabelKind::Local));

    let got = nets(&netlist(&p));
    assert_eq!(got["ADDR3"], ["R1.1", "R10.1"], "{got:?}");
    assert_eq!(got["ADDR4"], ["R2.1", "R11.1"], "{got:?}");
    let c = codes(&p);
    assert!(!c.iter().any(|c| c.starts_with("bus")), "{:?}", check(&p).issues);

    // A tap whose net is not a member of the bus is an error.
    p.sheets[0].labels[2].text = "OTHER".into();
    assert!(codes(&p).contains(&"bus-tap-unknown".to_string()));

    // A bus of the wrong width on a block pin is an error.
    p.sheets[0].labels[0].text = "ADDR[0..7]".into();
    assert!(codes(&p).contains(&"bus-width-mismatch".to_string()));
}

#[test]
fn erc_finds_the_usual_mistakes() {
    let mut p = project();
    let s = &mut p.sheets[0];
    s.parts.push(part("p1", "t:BUF", "U1", 100.0, 100.0)); // A (70,100) Y (130,100) VCC (100,80)
    s.parts.push(part("p2", "t:BUF", "U2", 300.0, 100.0)); // A (270,100) Y (330,100)
    // Both outputs tied together.
    s.wires.push(wire("w1", 130.0, 100.0, 130.0, 140.0));
    s.wires.push(wire("w2", 130.0, 140.0, 330.0, 140.0));
    s.wires.push(wire("w3", 330.0, 140.0, 330.0, 100.0));
    // A wire that goes nowhere from U1's input.
    s.wires.push(wire("w4", 70.0, 100.0, 40.0, 100.0));
    let report = check(&p);
    let c: Vec<&str> = report.issues.iter().map(|i| i.code.as_str()).collect();
    assert!(c.contains(&"output-conflict"), "{c:?}");
    assert!(c.contains(&"wire-dangling"), "{c:?}");
    assert_eq!(c.iter().filter(|c| **c == "pin-unconnected").count(), 3, "U2.A and both VCC pins: {c:?}");
    assert!(report.errors >= 1 && report.warnings >= 4);
    let conflict = report.issues.iter().find(|i| i.code == "output-conflict").unwrap();
    assert!(conflict.x.is_some() && conflict.sheet == "s1");

    // A no-connect flag silences the unconnected input.
    p.sheets[0].flags.push(NoConnect { id: "f1".into(), x: 270.0, y: 100.0 });
    let c = codes(&p);
    assert_eq!(c.iter().filter(|c| *c == "pin-unconnected").count(), 2, "{c:?}");

    // Same reference twice.
    p.sheets[0].parts[1].reference = "U1".into();
    assert!(codes(&p).contains(&"duplicate-ref".to_string()));
    p.sheets[0].parts[1].reference = "U?".into();
    assert!(codes(&p).contains(&"unannotated".to_string()));
    annotate(&mut p, false);
    assert_eq!(p.sheets[0].parts[1].reference, "U2");
}

#[test]
fn power_net_without_a_source_is_flagged_but_a_connector_counts() {
    let mut p = project();
    let s = &mut p.sheets[0];
    s.parts.push(part("p1", "t:BUF", "U1", 100.0, 100.0));
    s.parts.push(Part { value: "+5V".into(), ..part("p2", "t:GND", "#PWR", 100.0, 80.0) });
    assert!(codes(&p).contains(&"power-unsupplied".to_string()));
    // A passive part on the rail (a connector pin, a fuse ...) can supply it.
    let s = &mut p.sheets[0];
    s.parts.push(part("p3", "t:R", "R1", 200.0, 60.0)); // pin 2 at (200, 80)
    s.wires.push(wire("w1", 100.0, 80.0, 200.0, 80.0));
    assert!(!codes(&p).contains(&"power-unsupplied".to_string()));
}

/// A flag that marks a net as supplied, drawn the way KiCad's own arrives.
fn flag() -> Symbol {
    Symbol { id: "t:FLAG".into(), name: "FLAG".into(), prefix: "#FLG".into(), units: 1, pins: vec![pin("1", "", 0.0, 0.0, PinType::PowerOut)], ..Default::default() }
}

#[test]
fn a_flag_marks_a_net_as_supplied() {
    let mut p = project();
    p.symbols.insert("t:FLAG".into(), flag());
    let s = &mut p.sheets[0];
    s.parts.push(part("p1", "t:BUF", "U1", 100.0, 100.0));
    s.parts.push(Part { value: "+5V".into(), ..part("p2", "t:GND", "#PWR", 100.0, 60.0) });
    s.wires.push(wire("w1", 100.0, 80.0, 100.0, 60.0));
    let found = check(&p).issues.into_iter().find(|i| i.code == "power-unsupplied").expect("nothing supplies +5V");
    assert!(found.message.contains("'Supplied'"), "the finding says what helps: {}", found.message);
    p.sheets[0].parts.push(part("p3", "t:FLAG", "#FLG1", 100.0, 70.0));
    assert!(!codes(&p).contains(&"power-unsupplied".to_string()));
    // It is on the net, but it is no component and leaves the net's name and pins alone.
    let n = netlist(&p);
    assert_eq!(nets(&n)["+5V"], ["U1.3"]);
    assert_eq!(n.components.len(), 1);
    assert_eq!(n.item_nets["/|p3|1"], n.item_nets["/|w1"]);
    // Whatever its reference is.
    p.sheets[0].parts[2].reference = "FLAG".into();
    assert_eq!(netlist(&p).components.len(), 1);
}

#[test]
fn a_flag_is_no_output_and_stands_on_something() {
    let mut p = project();
    p.symbols.insert("t:FLAG".into(), flag());
    let s = &mut p.sheets[0];
    // On the output of U1 it does not count as a second output, and it drives the input of U2.
    s.parts.push(part("p1", "t:BUF", "U1", 0.0, 0.0));
    s.parts.push(part("p2", "t:FLAG", "#FLG1", 30.0, 0.0));
    s.parts.push(part("p3", "t:BUF", "U2", 200.0, 0.0));
    s.parts.push(part("p4", "t:FLAG", "#FLG2", 170.0, 0.0));
    s.labels.push(label("l1", "IN", 170.0, 0.0, LabelKind::Local));
    for code in ["output-conflict", "input-undriven", "net-single-pin", "supply-flag-unconnected", "duplicate-ref"] {
        assert!(!codes(&p).contains(&code.to_string()), "{code}");
    }
    p.sheets[0].parts.push(part("p5", "t:FLAG", "#FLG3", 500.0, 500.0));
    let found: Vec<_> = check(&p).issues.into_iter().filter(|i| i.items == ["p5"]).map(|i| i.code).collect();
    assert_eq!(found, ["supply-flag-unconnected"]);
}

#[test]
fn a_device_is_left_out_as_a_whole() {
    let mut p = project();
    let s = &mut p.sheets[0];
    s.parts.push(Part { unit: 1, ..part("p1", "t:DUAL", "U1", 0.0, 0.0) });
    s.parts.push(Part { unit: 2, dnp: true, ..part("p2", "t:DUAL", "U1", 0.0, 100.0) });
    s.parts.push(Part { unit: 1, ..part("p3", "t:DUAL", "U2", 0.0, 200.0) });
    let n = netlist(&p);
    assert_eq!(n.components.iter().map(|c| c.dnp).collect::<Vec<_>>(), [true, false]);
}

#[test]
fn units_share_a_reference_and_annotate_groups_them() {
    let mut p = project();
    let s = &mut p.sheets[0];
    s.parts.push(Part { unit: 1, ..part("p1", "t:DUAL", "U?", 0.0, 0.0) });
    s.parts.push(Part { unit: 2, ..part("p2", "t:DUAL", "U?", 0.0, 100.0) });
    s.parts.push(Part { unit: 1, ..part("p3", "t:DUAL", "U?", 0.0, 200.0) });
    annotate(&mut p, false);
    let refs: Vec<&str> = p.sheets[0].parts.iter().map(|p| p.reference.as_str()).collect();
    assert_eq!(refs, ["U1", "U1", "U2"]);
    let n = netlist(&p);
    assert_eq!(n.components.len(), 2);
    assert_eq!(n.components[0].units.len(), 2);
    assert!(!codes(&p).contains(&"duplicate-ref".to_string()));
    // Pins belong to their own unit only.
    let all: Vec<String> = n.nets.iter().flat_map(|net| net.nodes.iter().map(|x| format!("{}.{}", x.reference, x.pin))).collect();
    assert!(all.contains(&"U1.3".to_string()) && all.contains(&"U1.1".to_string()));
    assert!(!all.contains(&"U2.3".to_string()));
}

#[test]
fn bom_and_kicad_netlist() {
    let mut p = project();
    let s = &mut p.sheets[0];
    for (i, x) in [0.0, 100.0, 200.0].iter().enumerate() {
        let mut r = part(&format!("p{i}"), "t:R", &format!("R{}", i + 1), *x, 0.0);
        r.value = if i < 2 { "10k".into() } else { "1k, 1%".into() };
        r.props.insert("footprint".into(), "kicad:Resistor_SMD:R_0603_1608Metric".into());
        if i < 2 {
            r.props.insert("lcsc".into(), "C25804".into());
        }
        s.parts.push(r);
    }
    s.parts[2].dnp = true;
    s.wires.push(wire("w1", 0.0, 20.0, 100.0, 20.0));
    let n = netlist(&p);
    let rows = bom(&n);
    assert_eq!(rows.len(), 1, "DNP parts are left out");
    assert_eq!(rows[0].refs, ["R1", "R2"]);
    let csv = bom_csv(&rows, "jlcpcb");
    assert_eq!(csv, "Comment,Designator,Footprint,LCSC Part #\n10k,\"R1,R2\",R_0603_1608Metric,C25804\n");
    assert!(bom_csv(&rows, "generic").starts_with("Qty,References"));

    let text = kicad_netlist(&n, "Test");
    let parsed = electura_core::sexpr::parse(&text).unwrap();
    let comps = parsed.child("components").unwrap();
    assert_eq!(comps.children("comp").count(), 3);
    let first = comps.child("comp").unwrap();
    assert_eq!(first.child_text("footprint"), Some("Resistor_SMD:R_0603_1608Metric"));
    let nets = parsed.child("nets").unwrap();
    let joined = nets.children("net").find(|n| n.children("node").count() == 2).unwrap();
    assert_eq!(joined.child_text("name"), Some("Net-(R1-2)"));
}

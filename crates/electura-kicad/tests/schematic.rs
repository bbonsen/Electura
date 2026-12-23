//! Schematic import and export on fixtures written for these tests (no KiCad needed).
//!
//! `fixtures/hier` is a small hierarchical KiCad project: a root sheet, a channel sheet that is
//! used twice, and a power sheet in a sub-folder that contains a nested filter sheet. The
//! expected nets below are the ones `kicad-cli sch export netlist` reports for it (the
//! `#[ignore]`d tests in `kicad_installed.rs` check that against a live KiCad).

mod common;

use electura_core::{LabelKind, PortDir, Project, Side};
use electura_kicad::{export_schematic, import_schematic, ImportResult};
use std::collections::BTreeSet;

fn import_hier() -> ImportResult {
    let read = |rel: &str| std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hier").join(rel)).ok();
    import_schematic(&common::fixture("hier/hier.kicad_sch"), "hier", &read).expect("import hier")
}

/// The nets KiCad computes for the fixture (pins of real components only).
fn hier_nets() -> BTreeSet<BTreeSet<String>> {
    [
        vec!["Q1.1", "R30.1", "R5.2"],                              // +5V
        vec!["R3.2"],                                               // /CROSS_H
        vec!["R4.1"],                                               // /CROSS_V
        vec!["R1.2", "R10.2"],                                      // /Chan A/IN
        vec!["R11.1", "R12.1"],                                     // /Chan A/LOCAL
        vec!["Q1.2", "Q10.1", "Q20.1"],                             // /Chan A/~{EN}
        vec!["R21.1", "R22.1"],                                     // /Chan B/LOCAL
        vec!["R12.2", "R22.2"],                                     // /D0
        vec!["R11.2", "R21.2", "R5.1"],                             // /D2
        vec!["Q10.2", "R10.1", "R20.2"],                            // /MID
        vec!["Q20.2", "R2.1", "R20.1"],                             // /OUT_B
        vec!["R40.1", "R41.1"],                                     // /SENSE
        vec!["Q1.3", "Q10.3", "Q20.3", "R2.2", "R4.2", "R40.2"],    // GND
        vec!["R1.1", "R30.2", "R41.2"],                             // VREF
        vec!["R3.1"],                                               // unconnected
    ]
    .into_iter()
    .map(|net| net.into_iter().map(String::from).collect())
    .collect()
}

fn sheet<'a>(project: &'a Project, name: &str) -> &'a electura_core::Sheet {
    project.sheets.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no sheet '{name}'"))
}

#[test]
fn imports_the_sheet_hierarchy() {
    let ImportResult { project, warnings } = import_hier();
    assert_eq!(project.name, "hier");
    assert_eq!(project.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Main", "channel", "power", "filter"]);
    assert_eq!(project.root, project.sheets[0].id);
    assert_eq!(project.meta.get("title").map(String::as_str), Some("Hierarchy fixture"));
    assert_eq!(project.meta.get("revision").map(String::as_str), Some("B"));
    assert_eq!(warnings, ["Sheet 'Main': 1 graphic shapes not imported (Electura has no counterpart yet)."]);

    // The channel file is used twice: one sheet, two blocks.
    let root = &project.sheets[0];
    let channel = sheet(&project, "channel");
    assert_eq!(root.blocks.iter().map(|b| (b.name.as_str(), b.sheet.as_str())).collect::<Vec<_>>(), [
        ("Chan A", channel.id.as_str()),
        ("Chan B", channel.id.as_str()),
        ("Power", sheet(&project, "power").id.as_str()),
    ]);
    let a = &root.blocks[0];
    // 101.6 mm = 400 units, 40.64 mm = 160 units, 25.4 x 20.32 mm = 100 x 80 units.
    assert_eq!((a.x, a.y, a.w, a.h), (400.0, 160.0, 100.0, 80.0));
    let pins: Vec<_> = a.pins.iter().map(|p| (p.name.as_str(), p.side, p.pos)).collect();
    assert_eq!(pins, [("IN", Side::Left, 20.0), ("OUT", Side::Right, 20.0), ("D[0..3]", Side::Left, 60.0), ("~EN", Side::Top, 50.0)]);
    let power = &root.blocks[2];
    assert_eq!(power.pins.iter().map(|p| (p.name.as_str(), p.side, p.pos)).collect::<Vec<_>>(), [("VOUT", Side::Left, 20.0), ("SENSE", Side::Bottom, 50.0)]);
    // The nested sheet is found relative to the folder of the sheet that refers to it.
    assert_eq!(sheet(&project, "power").blocks[0].sheet, sheet(&project, "filter").id);
    assert_eq!(sheet(&project, "filter").parts.len(), 3);

    // Ids are unique across the project.
    let mut ids = BTreeSet::new();
    for s in &project.sheets {
        assert!(ids.insert(s.id.clone()));
        for id in s.parts.iter().map(|p| &p.id).chain(s.wires.iter().map(|w| &w.id)).chain(s.labels.iter().map(|l| &l.id)).chain(s.blocks.iter().map(|b| &b.id)).chain(s.flags.iter().map(|f| &f.id)).chain(s.texts.iter().map(|t| &t.id)) {
            assert!(ids.insert(id.clone()), "duplicate id {id}");
        }
    }
}

#[test]
fn imports_parts_labels_and_symbols() {
    let ImportResult { project, .. } = import_hier();
    let root = &project.sheets[0];
    assert_eq!(project.symbols.keys().map(String::as_str).collect::<Vec<_>>(), ["kicad:T:Q", "kicad:T:R", "kicad:power:+5V", "kicad:power:GND"]);
    assert!(project.symbols["kicad:power:GND"].power);

    let part = |reference: &str| root.parts.iter().find(|p| p.reference == reference).unwrap_or_else(|| panic!("no {reference}"));
    // R1 is rotated 90° counter-clockwise in KiCad: 270° clockwise here.
    let r1 = part("R1");
    assert_eq!((r1.symbol.as_str(), r1.x, r1.y, r1.rot, r1.mirror, r1.value.as_str()), ("kicad:T:R", 320.0, 180.0, 270, false, "1k"));
    // Q1 is mirrored about the y axis without rotation.
    let q1 = part("Q1");
    assert_eq!((q1.rot, q1.mirror), (0, true));
    // Pin 1 of T:Q is at (-20, 0) in the symbol; mirrored it lands right of the part.
    assert_eq!(q1.transform(-20.0, 0.0), (q1.x + 20.0, q1.y));
    // Well-known properties get lowercase keys, others keep their name; empty and "~" are dropped.
    let r2 = part("R2");
    assert_eq!(r2.props.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>(), [("Tolerance", "1%"), ("lcsc", "C25879")]);
    // Power symbols keep their value as the net name.
    let rails: BTreeSet<&str> = root.parts.iter().filter(|p| project.symbols[&p.symbol].power).map(|p| p.value.as_str()).collect();
    assert_eq!(rails, BTreeSet::from(["+5V", "GND"]));

    let label = |text: &str| root.labels.iter().find(|l| l.text == text).unwrap_or_else(|| panic!("no label {text}"));
    assert_eq!((label("MID").kind, label("MID").x, label("MID").y, label("MID").rot), (LabelKind::Local, 430.0, 260.0, 0));
    assert_eq!((label("VREF").kind, label("VREF").dir, label("VREF").rot), (LabelKind::Global, PortDir::In, 180));
    // KiCad's 90° (reading upward) is 270° clockwise.
    assert_eq!(label("CROSS_V").rot, 270);
    assert_eq!(label("D[0..3]").kind, LabelKind::Local);

    let channel = sheet(&project, "channel");
    let ports: Vec<_> = channel.labels.iter().filter(|l| l.kind == LabelKind::Port).map(|l| (l.text.as_str(), l.dir)).collect();
    assert_eq!(ports, [("IN", PortDir::In), ("OUT", PortDir::Out), ("~EN", PortDir::In), ("D[0..3]", PortDir::Bidir)]);

    assert_eq!(root.flags.len(), 1);
    assert_eq!((root.flags[0].x, root.flags[0].y), (205.0, 390.0));
    assert_eq!(root.texts.len(), 1);
    assert_eq!((root.texts[0].text.as_str(), root.texts[0].size), ("Hierarchy fixture", 10.0));
}

#[test]
fn imports_wires_buses_and_junctions() {
    let ImportResult { project, .. } = import_hier();
    let root = &project.sheets[0];
    assert_eq!(root.wires.iter().filter(|w| w.bus).count(), 3);
    // The bus entry became a diagonal wire from the member wire's end to the bus.
    let entry = root.wires.iter().find(|w| !w.bus && w.x1 != w.x2 && w.y1 != w.y2).expect("diagonal wire");
    assert_eq!((entry.x1, entry.y1, entry.x2, entry.y2), (370.0, 270.0, 380.0, 280.0));
    // The junction at (144.78, 45.72) mm = (570, 180) split the vertical wire that passed through it.
    let ends_at = |x: f64, y: f64| root.wires.iter().filter(|w| (w.x1, w.y1) == (x, y) || (w.x2, w.y2) == (x, y)).count();
    assert_eq!(ends_at(570.0, 180.0), 3);
    // The crossing without a junction at (66.04, 99.06) mm = (260, 390) was left alone.
    assert_eq!(ends_at(260.0, 390.0), 0);
}

#[test]
fn imports_per_instance_references() {
    let ImportResult { project, .. } = import_hier();
    let root = &project.sheets[0];
    let channel = sheet(&project, "channel");
    // The part's own reference is the one of the first instance.
    let mut own: Vec<&str> = channel.parts.iter().map(|p| p.reference.as_str()).collect();
    own.sort();
    assert_eq!(own, ["#PWR010", "Q10", "R10", "R11", "R12"]);
    // Only the sheet that is used twice gets per-instance references, keyed by block ids.
    let key_a = electura_core::path_key(&[root.blocks[0].id.clone()]);
    let key_b = electura_core::path_key(&[root.blocks[1].id.clone()]);
    assert_eq!(project.instance_refs.keys().cloned().collect::<Vec<_>>(), [key_a.clone(), key_b.clone()]);
    let refs = |key: &str| {
        let mut v: Vec<&str> = project.instance_refs[key].values().map(String::as_str).collect();
        v.sort();
        v
    };
    assert_eq!(refs(&key_a), ["#PWR010", "Q10", "R10", "R11", "R12"]);
    assert_eq!(refs(&key_b), ["#PWR020", "Q20", "R20", "R21", "R22"]);
    // Parts of sheets used once carry their reference themselves, also two levels down.
    assert!(sheet(&project, "filter").parts.iter().any(|p| p.reference == "R41"));
}

#[test]
fn imported_connectivity_matches_kicad() {
    let ImportResult { project, .. } = import_hier();
    let actual = common::electura_groups(&project, 1);
    let expected = hier_nets();
    assert!(actual == expected, "nets differ from KiCad's:\n{}", common::group_difference(&expected, &actual));
}

#[test]
fn export_writes_one_file_per_sheet() {
    let ImportResult { project, .. } = import_hier();
    let files = export_schematic(&project).expect("export");
    assert_eq!(files.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), [
        "hier.kicad_sch",
        "channel.kicad_sch",
        "power.kicad_sch",
        "filter.kicad_sch",
        "hier.kicad_pro",
    ]);
    assert_eq!(files, export_schematic(&project).expect("export again"), "export must be deterministic");
    let root = &files[0].1;
    assert!(root.starts_with("(kicad_sch"));
    for needle in ["(generator \"electura\")", "(title \"Hierarchy fixture\")", "\"Sheetfile\" \"channel.kicad_sch\"", "\"Sheetname\" \"Chan B\"", "(bus_entry", "(junction", "(no_connect", "(global_label \"VREF\"", "(sheet_instances"] {
        assert!(root.contains(needle), "root file lacks {needle}");
    }
    // KiCad markup is restored in net names.
    assert!(root.contains("(pin \"~{EN}\" input"));
    assert!(files[1].1.contains("(hierarchical_label \"~{EN}\""));
    // The shared sheet lists a reference for each of its two instances.
    assert!(files[1].1.contains("(reference \"R10\")") && files[1].1.contains("(reference \"R20\")"));
    let pro: serde_json::Value = serde_json::from_str(&files[4].1).expect("project file is JSON");
    assert_eq!(pro["meta"]["filename"], "hier.kicad_pro");
    assert_eq!(pro["sheets"].as_array().map(Vec::len), Some(5));
}

#[test]
fn export_then_import_keeps_the_design() {
    let ImportResult { project, .. } = import_hier();
    let files = export_schematic(&project).expect("export");
    let read = |rel: &str| files.iter().find(|(name, _)| name == rel).map(|(_, text)| text.clone());
    let ImportResult { project: back, warnings } = import_schematic(&files[0].1, "hier", &read).expect("re-import");
    assert!(warnings.is_empty(), "{warnings:?}");
    // Same connectivity …
    let (expected, actual) = (hier_nets(), common::electura_groups(&back, 1));
    assert!(actual == expected, "nets changed in the round trip:\n{}", common::group_difference(&expected, &actual));
    // … and the same drawing: sheets, parts, wires, labels, blocks and references.
    assert_eq!(back.sheets.len(), project.sheets.len());
    for (a, b) in project.sheets.iter().zip(&back.sheets) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.parts, b.parts, "parts of '{}'", a.name);
        assert_eq!(a.wires, b.wires, "wires of '{}'", a.name);
        assert_eq!(a.labels, b.labels, "labels of '{}'", a.name);
        assert_eq!(a.blocks, b.blocks, "blocks of '{}'", a.name);
        assert_eq!(a.flags, b.flags, "flags of '{}'", a.name);
        assert_eq!(a.texts, b.texts, "texts of '{}'", a.name);
    }
    assert_eq!(back.instance_refs, project.instance_refs);
    assert_eq!(back.symbols, project.symbols);
    assert_eq!(back.meta, project.meta);
}

#[test]
fn reports_missing_and_broken_input() {
    assert!(import_schematic("EESchema Schematic File Version 4", "x", &|_| None).unwrap_err().contains("KiCad 6+"));
    assert!(import_schematic("(kicad_pcb (version 1))", "x", &|_| None).unwrap_err().contains("not a KiCad schematic"));
    // A sub-sheet that cannot be read is a warning, not an error; the block still exists.
    let result = import_schematic(&common::fixture("hier/hier.kicad_sch"), "hier", &|_| None).expect("import without sub-sheets");
    assert_eq!(result.project.sheets[0].blocks.len(), 3);
    assert!(result.warnings.iter().any(|w| w.contains("channel.kicad_sch") && w.contains("not found")), "{:?}", result.warnings);
    // A sheet that includes itself is an error.
    let looping = common::fixture("hier/hier.kicad_sch").replace("sub/power.kicad_sch", "loop.kicad_sch");
    let text = looping.clone();
    let read = move |rel: &str| (rel == "loop.kicad_sch").then(|| text.clone());
    assert!(import_schematic(&looping, "x", &read).is_err());

    let mut project = Project::new("broken");
    project.root = "missing".to_string();
    assert!(export_schematic(&project).unwrap_err().contains("root sheet"));
}

#[test]
fn handmade_project_exports_and_reimports() {
    let (project, expected) = common::handmade_project();
    // The fixture itself is right: Electura computes the nets it was designed to have.
    let own = common::electura_groups(&project, 1);
    assert!(own == expected, "the hand-made project does not have the intended nets:\n{}", common::group_difference(&expected, &own));

    let files = export_schematic(&project).expect("export");
    assert_eq!(files.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["Hand made.kicad_sch", "Stage.kicad_sch", "Hand made.kicad_pro"]);
    let root = &files[0].1;
    // Junctions exactly where Electura connects to the middle of a wire: the pin and the wire
    // end. The plain crossing gets none. (The drawing is moved onto the page, so count them.)
    assert_eq!(root.matches("(junction").count(), 2);
    // Unannotated power symbols are numbered.
    assert!(root.contains("\"#PWR01\"") && root.contains("\"#PWR02\"") && root.contains("\"#PWR03\""));
    assert!(!root.contains("#PWR?"));
    // The diagonal tap in the sub-sheet is written as a bus entry.
    assert_eq!(files[1].1.matches("(bus_entry").count(), 1);

    let read = |rel: &str| files.iter().find(|(name, _)| name == rel).map(|(_, text)| text.clone());
    let back = import_schematic(root, "Hand made", &read).expect("re-import");
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    let actual = common::electura_groups(&back.project, 1);
    assert!(actual == expected, "nets changed in the round trip:\n{}", common::group_difference(&expected, &actual));
}

#[test]
fn warns_where_kicad_and_electura_connect_differently() {
    // A wire that ends on the middle of another wire, without a junction dot.
    let text = r#"(kicad_sch (version 20231120) (generator "test") (uuid "00000000-0000-4000-8000-000000000000") (paper "A4")
        (wire (pts (xy 25.4 25.4) (xy 50.8 25.4)) (stroke (width 0) (type default)) (uuid "00000000-0000-4000-8000-000000000001"))
        (wire (pts (xy 38.1 25.4) (xy 38.1 38.1)) (stroke (width 0) (type default)) (uuid "00000000-0000-4000-8000-000000000002")))"#;
    let result = import_schematic(text, "t", &|_| None).expect("import");
    assert_eq!(result.warnings.len(), 1);
    assert!(result.warnings[0].contains("(150, 100)") && result.warnings[0].contains("without a junction"), "{:?}", result.warnings);
    // With the junction there is nothing to warn about, and the horizontal wire is split.
    let with_junction = text.replacen("(wire", "(junction (at 38.1 25.4) (diameter 0) (uuid \"00000000-0000-4000-8000-000000000003\"))\n(wire", 1);
    let result = import_schematic(&with_junction, "t", &|_| None).expect("import");
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(result.project.sheets[0].wires.len(), 3);
}

/// `fixtures/orient.kicad_sch` (KiCad 6 format) holds an asymmetric three-pin symbol in all
/// twelve orientations KiCad can write (four angles × no mirror / mirror x / mirror y) and a
/// two-unit device, with a label `<ref>_<pin>` exactly on every pin. KiCad puts every pin on the
/// net of its label (checked against a live KiCad in `kicad_installed.rs`); so must the import.
#[test]
fn every_orientation_puts_the_pins_where_kicad_does() {
    let result = import_schematic(&common::fixture("orient.kicad_sch"), "orient", &|_| None).expect("import");
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    let project = &result.project;
    let orientations: Vec<(i32, bool)> = project.sheets[0].parts.iter().filter(|p| p.symbol == "kicad:T:Q").map(|p| (p.rot, p.mirror)).collect();
    assert_eq!(
        orientations,
        [
            // angle 0, 90, 180, 270 without mirror: clockwise rotation is the opposite angle.
            (0, false), (270, false), (180, false), (90, false),
            // mirror x (top ↔ bottom): mirror plus a half turn.
            (180, true), (270, true), (0, true), (90, true),
            // mirror y (left ↔ right).
            (0, true), (90, true), (180, true), (270, true),
        ]
    );
    let nets = electura_core::netlist::netlist(project);
    let mut pins = 0;
    for net in &nets.nets {
        for node in &net.nodes {
            assert_eq!(net.name, format!("{}_{}", node.reference, node.pin), "{}.{} is on the wrong net", node.reference, node.pin);
            pins += 1;
        }
        assert_eq!(net.nodes.len(), 1, "net {} joins several pins", net.name);
    }
    assert_eq!(pins, 12 * 3 + 4);

    // The two units of U7 share the reference, which comes from KiCad 6's instance table.
    let units: Vec<_> = project.sheets[0].parts.iter().filter(|p| p.symbol == "kicad:T:Dual").map(|p| (p.reference.as_str(), p.unit, p.rot, p.dnp)).collect();
    assert_eq!(units, [("U7", 1, 0, false), ("U7", 2, 270, true)]);
    assert_eq!(project.symbols["kicad:T:Dual"].units, 2);
}

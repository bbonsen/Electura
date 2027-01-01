//! Project files and custom rules: what goes out comes back, and what KiCad alone knows stays.

mod common;

use electura_core::{Board, DiffPair, Label, LabelKind, LengthRule, NetClass, Part, Pin, Project, Symbol, Wire};
use electura_core::{BoardComponent, Configuration, Footprint, Layout, Pad};
use electura_kicad::{export_board, export_project, import_custom_rules, import_project, import_project_file};
use std::collections::BTreeMap;
use serde_json::{json, Value};

/// A sheet with one pin on each of these nets; a name with `!` in front is a global one.
fn with_nets(names: &[&str]) -> Project {
    let mut p = Project::new("Rules");
    let pins = (0..names.len()).map(|i| Pin { number: (i + 1).to_string(), y: 10.0 * i as f64, length: 10.0, ..Default::default() }).collect();
    p.symbols.insert("t:X".into(), Symbol { id: "t:X".into(), name: "X".into(), prefix: "X".into(), units: 1, pins, ..Default::default() });
    let sheet = &mut p.sheets[0];
    sheet.parts.push(Part { id: "p1".into(), symbol: "t:X".into(), x: 200.0, y: 200.0, unit: 1, reference: "X1".into(), ..Default::default() });
    for (i, name) in names.iter().enumerate() {
        let y = 200.0 + 10.0 * i as f64;
        let kind = if name.starts_with('!') { LabelKind::Global } else { LabelKind::Local };
        sheet.wires.push(Wire { id: format!("w{i}"), x1: 200.0, y1: y, x2: 150.0, y2: y, ..Default::default() });
        sheet.labels.push(Label { id: format!("l{i}"), x: 150.0, y, rot: 0, text: name.trim_start_matches('!').into(), kind, dir: Default::default() });
    }
    p.board = Some(Board { outline: vec![[0.0, 0.0], [50.0, 0.0], [50.0, 50.0], [0.0, 50.0]], ..Default::default() });
    p
}

fn file(project: &Project, end: &str) -> Option<String> {
    export_project(project).unwrap().into_iter().find(|(n, _)| n.ends_with(end)).map(|(_, t)| t)
}

fn pro(project: &Project) -> Value {
    serde_json::from_str(&file(project, ".kicad_pro").unwrap()).unwrap()
}

/// The project after its rules went to KiCad and back into a board that has none.
fn there_and_back(project: &Project) -> (Project, Vec<String>) {
    let mut back = project.clone();
    let board = back.board.as_mut().unwrap();
    board.rules = Default::default();
    board.foreign.clear();
    let mut notes = import_project_file(&file(project, ".kicad_pro").unwrap(), &mut back).unwrap();
    notes.extend(import_custom_rules(&file(project, ".kicad_dru").unwrap_or_default(), &mut back).unwrap());
    (back, notes)
}

fn class(nets: &[&str], clearance: Option<f64>, track_width: Option<f64>) -> NetClass {
    NetClass { nets: nets.iter().map(|n| n.to_string()).collect(), clearance, track_width, ..Default::default() }
}

#[test]
fn rules_round_trip() {
    let mut p = with_nets(&["!+5V", "!+3V3", "DATA0", "DATA1", "CLK", "USB_P", "USB_N", "~RST", "A/B"]);
    let r = &mut p.board.as_mut().unwrap().rules;
    (r.clearance, r.track_width, r.min_track_width, r.via_diameter, r.via_drill) = (0.18, 0.22, 0.12, 0.7, 0.35);
    (r.min_drill, r.min_annular_ring, r.edge_clearance, r.component_clearance) = (0.28, 0.14, 0.4, 0.33);
    (r.hole_clearance, r.silk_clearance) = (Some(0.27), Some(0.1));
    r.classes.insert("Bus".into(), class(&["DATA*", "~RST", "A/B"], Some(0.15), None));
    r.classes.insert("Power".into(), class(&["+*"], None, Some(0.8)));
    r.classes.insert("Unused".into(), class(&["VCC*"], Some(0.3), Some(0.5)));
    r.pairs = vec![DiffPair { name: "USB".into(), nets: ["USB_P".into(), "USB_N".into()], width: 0.2, gap: 0.15 }, DiffPair { name: "Odd".into(), nets: ["CLK".into(), "DATA0".into()], width: 0.3, gap: 0.2 }];
    r.lengths = vec![LengthRule { nets: vec!["DATA0".into(), "DATA1".into()], target: Some(40.0), tolerance: 0.5 }, LengthRule { nets: vec!["USB_P".into(), "USB_N".into()], target: None, tolerance: 0.1 }];
    let (back, notes) = there_and_back(&p);
    assert_eq!(back.board.as_ref().unwrap().rules, p.board.as_ref().unwrap().rules);
    assert_eq!(notes.len(), 1, "{notes:?}");

    // A second time nothing is different, and KiCad has the nets under its own names.
    assert_eq!(pro(&back)["net_settings"], pro(&p)["net_settings"]);
    let patterns = pro(&p)["net_settings"]["netclass_patterns"].clone();
    for (class, pattern) in [("Bus", "/DATA*"), ("Bus", "/~{RST}"), ("Bus", "/A{slash}B"), ("Power", "+*"), ("Pair USB", "/USB_P"), ("Pair Odd", "/CLK")] {
        assert!(patterns.as_array().unwrap().contains(&json!({ "netclass": class, "pattern": pattern })), "{class} {pattern}: {patterns}");
    }
}

/// A net in several classes: the first by name counts here, and KiCad must not take the rest from
/// the others.
#[test]
fn a_net_is_in_one_class_in_kicad_as_well() {
    let mut p = with_nets(&["A1", "A2", "B1"]);
    let r = &mut p.board.as_mut().unwrap().rules;
    r.classes.insert("First".into(), class(&["A1"], None, Some(0.5)));
    r.classes.insert("Second".into(), class(&["A*", "B1"], Some(0.4), None));
    assert_eq!(
        pro(&p)["net_settings"]["netclass_patterns"],
        json!([{ "netclass": "First", "pattern": "/A1" }, { "netclass": "Second", "pattern": "/A2" }, { "netclass": "Second", "pattern": "/B1" }])
    );
}

fn kicad_file() -> Value {
    json!({
        "board": { "design_settings": {
            "drc_exclusions": ["clearance|1|2|a|b"],
            "rule_severities": { "silk_overlap": "ignore" },
            "rules": { "min_clearance": 0.25, "min_copper_edge_clearance": 0.2, "min_hole_clearance": 0.3, "min_hole_to_hole": 0.4, "min_text_height": 0.9 }
        } },
        "meta": { "filename": "x.kicad_pro", "version": 3 },
        "net_settings": {
            "classes": [
                { "name": "Default", "clearance": 0.2, "track_width": 0.3, "via_diameter": 0.8, "via_drill": 0.4, "diff_pair_width": 0.2, "diff_pair_gap": 0.25, "priority": 2147483647, "pcb_color": "red" },
                { "name": "Wide", "track_width": 1.0, "priority": 1, "via_diameter": 1.2 },
                { "name": "High", "clearance": 2.0, "priority": 0 },
                { "name": "Fast", "diff_pair_width": 0.11, "diff_pair_gap": 0.13, "priority": 2 }
            ],
            "meta": { "version": 4 },
            "netclass_assignments": { "/L1": ["Wide"] },
            "netclass_patterns": [
                { "netclass": "High", "pattern": "/HV?" }, { "netclass": "Wide", "pattern": "/HV2" }, { "netclass": "Wide", "pattern": "GND" },
                { "netclass": "Fast", "pattern": "/D[+-]" }
            ]
        },
        "pcbnew": { "last_paths": { "gencad": "/home/someone/x.cad" } },
        "schematic": { "plot_directory": "/home/someone/out", "drawing": { "dashed_lines_gap_length_ratio": 3.0 } },
        "sheets": [["old", "Root"]],
        "text_variables": { "REV": "7" }
    })
}

#[test]
fn a_project_of_kicad_gives_its_rules_and_gets_the_rest_back() {
    let mut p = with_nets(&["!GND", "HV1", "HV2", "L1", "D+", "D-", "IN+", "IN-"]);
    p.board.as_mut().unwrap().rules.classes.insert("Wide".into(), NetClass { current: Some(3.0), ..Default::default() });
    let notes = import_project_file(&kicad_file().to_string(), &mut p).unwrap();
    let r = p.board.as_ref().unwrap().rules.clone();
    assert_eq!((r.clearance, r.track_width, r.via_diameter, r.via_drill), (0.25, 0.3, 0.8, 0.4), "the board's smallest clearance is larger than that of the class");
    assert_eq!((r.edge_clearance, r.hole_clearance), (0.2, Some(0.4)));
    // HV2 has the clearance of one class and the width of the other.
    let classes: Vec<_> = r.classes.iter().map(|(n, c)| (n.as_str(), &c.nets[..], c.clearance, c.track_width, c.current)).collect();
    let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        classes,
        [
            ("Fast", &s(&["D+", "D-"])[..], None, None, None),
            ("High", &s(&["HV1"])[..], Some(2.0), None, None),
            ("High, Wide", &s(&["HV2"])[..], Some(2.0), Some(1.0), None),
            ("Wide", &s(&["GND", "L1"])[..], None, Some(1.0), Some(3.0)),
        ]
    );
    assert_eq!(r.pairs, [DiffPair { name: "D".into(), nets: ["D+".into(), "D-".into()], width: 0.11, gap: 0.13 }]);
    for part in ["0.3 mm between holes and copper", "listed one by one", "Net class Wide has vias", "not pairs here: IN", "1 findings that were set aside"] {
        assert!(notes.iter().any(|n| n.contains(part)), "no note with '{part}': {notes:#?}");
    }

    // Unchanged, KiCad's own values and patterns stay.
    let (was, is) = (kicad_file(), pro(&p));
    assert_eq!(is["net_settings"], was["net_settings"]);
    assert_eq!(is["board"]["design_settings"]["rules"], was["board"]["design_settings"]["rules"]);
    assert_eq!((&is["text_variables"], &is["board"]["design_settings"]["rule_severities"]), (&was["text_variables"], &was["board"]["design_settings"]["rule_severities"]));
    assert!(!is.to_string().contains("someone") && is["meta"]["filename"] == "Rules.kicad_pro" && is["sheets"][0][1] == "Root" && is["sheets"][0][0] != "old");
    assert!(is["board"]["design_settings"].get("drc_exclusions").is_none());

    // A change goes in, and nothing else is touched.
    let mut one = p.clone();
    one.board.as_mut().unwrap().rules.edge_clearance = 0.5;
    let rules = pro(&one)["board"]["design_settings"]["rules"].clone();
    assert_eq!((&rules["min_copper_edge_clearance"], &rules["min_hole_clearance"], &rules["min_text_height"]), (&json!(0.5), &json!(0.3), &json!(0.9)));
    assert_eq!(pro(&one)["net_settings"], was["net_settings"]);

    let mut two = p.clone();
    two.board.as_mut().unwrap().rules.classes.get_mut("Wide").unwrap().track_width = Some(1.5);
    let nets = pro(&two)["net_settings"].clone();
    let wide = nets["classes"].as_array().unwrap().iter().find(|c| c["name"] == "Wide").unwrap();
    assert_eq!((&wide["track_width"], &wide["via_diameter"]), (&json!(1.5), &json!(1.2)));
    let (back, _) = there_and_back(&two);
    assert_eq!(back.board.unwrap().rules.classes["Wide"].nets, ["GND", "L1"]);
    let mut again = two.clone();
    import_project_file(&pro(&two).to_string(), &mut again).unwrap();
    assert_eq!(again.board.unwrap().rules, two.board.unwrap().rules);
}

#[test]
fn custom_rules_are_read_or_kept() {
    let mut p = with_nets(&["CK", "D0"]);
    let text = r#"(version 1)
# (rule off (constraint clearance (min 9mm)))
(rule "parts" (constraint courtyard_clearance (min 10mil)))
(rule bus (condition "A.NetName == '/CK' || A.NetName == '/D0'") (constraint length (min 1in) (opt 26mm) (max 27.4mm)))
(rule "near \"it\"" (layer outer) (condition "A.NetClass == 'X'") (constraint clearance (min 1mm)))
(rule same (constraint skew (max 1mm)) (condition "A.NetName == '/CK*'"))
"#;
    let notes = import_custom_rules(text, &mut p).unwrap();
    let r = &p.board.as_ref().unwrap().rules;
    assert_eq!(r.component_clearance, 0.254);
    assert_eq!(r.lengths, [LengthRule { nets: vec!["CK".into(), "D0".into()], target: Some(26.4), tolerance: 1.0 }]);
    assert!(notes.len() == 1 && notes[0].starts_with("2 custom rules"), "{notes:?}");
    let out = file(&p, ".kicad_dru").unwrap();
    assert!(out.starts_with("(version 1)\n") && out.contains(r#"(rule "near \"it\"" (layer outer)"#) && out.contains("0.254mm") && !out.contains("9mm"), "{out}");
    let mut again = p.clone();
    import_custom_rules(&out, &mut again).unwrap();
    assert_eq!(again, p);
}

#[test]
fn a_file_of_something_else_is_refused() {
    let mut p = with_nets(&["A"]);
    let before = p.clone();
    assert!(import_project_file("(kicad_pcb)", &mut p).unwrap_err().contains("not a KiCad project file"));
    assert!(import_project_file("{\"a\": 1}", &mut p).unwrap_err().contains("not a KiCad project file"));
    assert_eq!(p, before);
}

/// Every layout is a board with rules of its own.
#[test]
fn further_layouts_are_files_of_their_own() {
    let mut p = with_nets(&["A"]);
    let mut small = p.board.clone().unwrap();
    small.name = Some("Small".into());
    small.rules.clearance = 0.1;
    small.rules.component_clearance = 0.0;
    p.layouts.push(electura_core::Layout { id: "b2".into(), board: small.clone() });
    p.layouts.push(electura_core::Layout { id: "b3".into(), board: Board { name: None, ..small } });
    let names: Vec<String> = export_project(&p).unwrap().into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["Rules.kicad_sch", "Rules.kicad_dru", "Rules.kicad_pro", "Rules.kicad_pcb", "Rules-Small.kicad_pcb", "Rules-Small.kicad_pro", "Rules-b3.kicad_pcb", "Rules-b3.kicad_pro"]);
    let of: Value = serde_json::from_str(&file(&p, "Small.kicad_pro").unwrap()).unwrap();
    assert_eq!(of["net_settings"]["classes"][0]["clearance"], 0.1);
}

/// Two parts, one of them of two units, on a sheet that is there twice; three configurations and a
/// further layout.
fn product() -> Project {
    let mut p = with_nets(&["A", "B"]);
    let symbol = |id: &str, prefix: &str, units: u32| Symbol {
        id: id.into(),
        name: id.rsplit(':').next().unwrap().into(),
        prefix: prefix.into(),
        units,
        pins: (1..=units).map(|u| Pin { number: u.to_string(), length: 10.0, unit: u, ..Default::default() }).collect(),
        ..Default::default()
    };
    p.symbols.insert("t:R".into(), symbol("t:R", "R", 1));
    p.symbols.insert("t:U".into(), symbol("t:U", "U", 2));
    p.footprints.insert("t:F".into(), Footprint { id: "t:F".into(), name: "F".into(), pads: vec![Pad { number: "1".into(), w: 1.0, h: 1.0, ..Default::default() }], ..Default::default() });
    let part = |id: &str, symbol: &str, x: f64, unit: u32, reference: &str| Part { id: id.into(), symbol: symbol.into(), x, y: 400.0, unit, reference: reference.into(), ..Default::default() };
    let mut sub = electura_core::Sheet::new("s2", "Channel");
    sub.parts.push(part("p5", "t:R", 300.0, 1, "R5"));
    p.sheets.push(sub);
    let root = &mut p.sheets[0];
    root.parts.extend([part("p2", "t:R", 300.0, 1, "R1"), part("p3", "t:U", 400.0, 1, "U1"), part("p4", "t:U", 500.0, 2, "U1"), Part { dnp: true, ..part("p6", "t:R", 600.0, 1, "R2") }]);
    for (id, y) in [("b1", 600.0), ("b2", 800.0)] {
        root.blocks.push(electura_core::Block { id: id.into(), name: id.to_uppercase(), sheet: "s2".into(), x: 300.0, y, w: 100.0, h: 100.0, ..Default::default() });
    }
    p.instance_refs.insert("/b1".into(), [("p5".to_string(), "R5".to_string())].into());
    p.instance_refs.insert("/b2".into(), [("p5".to_string(), "R6".to_string())].into());
    let fitted = |list: &[(&str, bool)]| list.iter().map(|(s, f)| (s.to_string(), *f)).collect::<BTreeMap<_, _>>();
    p.configurations = vec![
        Configuration { id: "c1".into(), name: "Default".into(), layout: None, fitted: BTreeMap::new(), ..Default::default() },
        Configuration { id: "c2".into(), name: "Lite".into(), layout: None, fitted: fitted(&[("/|p2", false), ("/|p3", false), ("/b2|p5", false)]), ..Default::default() },
        Configuration { id: "c3".into(), name: "Pro".into(), layout: Some("board2".into()), fitted: fitted(&[("/|p6", true)]), ..Default::default() },
    ];
    let board = p.board.as_mut().unwrap();
    let all = [("X1", "/|p1"), ("R1", "/|p2"), ("U1", "/|p3"), ("R2", "/|p6"), ("R5", "/b1|p5"), ("R6", "/b2|p5")];
    board.components = all.iter().enumerate().map(|(i, (r, s))| BoardComponent { reference: r.to_string(), footprint: "t:F".into(), x: 5.0 + 5.0 * i as f64, y: 5.0, source: s.to_string(), ..Default::default() }).collect();
    let mut wide = board.clone();
    wide.name = Some("Wide".into());
    wide.outline[1][0] = 80.0;
    wide.outline[2][0] = 80.0;
    p.layouts.push(Layout { id: "board2".into(), board: wide });
    p
}

/// The configurations by name, with the names of the components instead of ids.
fn told(p: &Project) -> Vec<(String, Option<String>, BTreeMap<String, bool>)> {
    let components = electura_core::netlist::netlist(p).components;
    let name = |s: &str| components.iter().find(|c| c.sources().iter().any(|x| x == s)).map(|c| c.reference.clone()).unwrap();
    let mut list: Vec<_> = p.configurations.iter().map(|c| (c.name.clone(), c.layout.clone(), c.fitted.iter().map(|(s, f)| (name(s), *f)).collect())).collect();
    list.sort();
    list
}

#[test]
fn configurations_are_variants() {
    let p = product();
    let files: BTreeMap<String, String> = export_project(&p).unwrap().into_iter().collect();
    // R6 is the part of R5 in the second use of the sheet: only there it is left out.
    let sub = &files["Channel.kicad_sch"];
    assert_eq!(sub.matches("(variant").count(), 1);
    let root = &files["Rules.kicad_sch"];
    assert_eq!(root.matches(r#"(name "Lite")"#).count(), 3, "R1 and both units of U1");
    let (main, wide) = (&files["Rules.kicad_pcb"], &files["Rules-Wide.kicad_pcb"]);
    assert!(main.contains(r#"(name "Lite")"#) && main.contains(r#"(name "Default configuration")"#) && !main.contains(r#""Pro""#));
    assert!(wide.contains(r#"(name "Pro")"#) && !wide.contains(r#""Lite""#));

    let back = import_project(&files, "Rules.kicad_sch").unwrap();
    assert_eq!(told(&back.project), told(&p));
    let layout = &back.project.layouts[0];
    assert_eq!((layout.board.name.as_deref(), &layout.board.outline, layout.board.components.len()), (Some("Wide"), &p.layouts[0].board.outline, 6));
    assert!(back.warnings.iter().any(|w| w.contains("KiCad's design without a variant")), "{:?}", back.warnings);
    // The board as one configuration sees it names the configurations it is for.
    let pro = electura_core::config::resolve(&p, "c3").unwrap();
    let text = export_board(&pro).unwrap();
    assert!(text.contains(r#"(name "Pro")"#) && !text.contains(r#""Lite""#) && !text.contains("dnp"), "R2 is fitted in it");

    // Without configurations there is nothing that would need KiCad 10.
    let mut plain = p.clone();
    plain.configurations.clear();
    assert!(export_project(&plain).unwrap().iter().all(|(_, t)| !t.contains("variant")));
}

#[test]
fn what_a_layout_leaves_out_is_not_fitted_in_its_variants() {
    let mut p = product();
    p.layouts[0].board.components.retain(|c| c.reference != "R1");
    p.layouts[0].board.omitted = vec!["/|p2".into()];
    let files: BTreeMap<String, String> = export_project(&p).unwrap().into_iter().collect();
    let back = import_project(&files, "Rules.kicad_sch").unwrap().project;
    let mut expected = told(&p);
    expected.iter_mut().find(|c| c.0 == "Pro").unwrap().2.insert("R1".into(), false);
    assert_eq!(told(&back), expected);
}

#[test]
fn what_a_configuration_cannot_say_is_named() {
    let mut files: BTreeMap<String, String> = export_project(&product()).unwrap().into_iter().collect();
    let root = files.get_mut("Rules.kicad_sch").unwrap();
    *root = root.replacen("(variant (name \"Lite\") (dnp yes))", "(variant (name \"Lite\") (in_bom no) (field (name \"Value\") (value \"9k\")))", 1);
    files.insert("notes.txt".into(), String::new());
    // A project of its own beside this one.
    files.insert("Other.kicad_sch".into(), "(kicad_sch)".into());
    files.insert("Other.kicad_pcb".into(), files["Rules.kicad_pcb"].clone());
    let back = import_project(&files, "Rules.kicad_sch").unwrap();
    assert_eq!(back.project.layouts.len(), 1);
    assert!(back.warnings.iter().any(|w| w.contains("in Lite R1 is in the parts list and has the value 9k.")), "{:?}", back.warnings);
    assert!(back.warnings.iter().any(|w| w == "Not used: Other.kicad_pcb, notes.txt."));
}

/// KiCad's parts list and placement of every variant have the components the configuration fits.
#[test]
#[ignore]
fn kicad_builds_the_configurations() {
    let cli = common::kicad_cli().expect("kicad-cli not found (set KICAD_CLI)");
    let dir = common::scratch_dir("variants");
    let p = product();
    for (name, text) in export_project(&p).unwrap() {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let at = |name: &str| dir.join(name).to_str().unwrap().to_string();
    for (variant, board, id) in [("Default configuration", "Rules", "c1"), ("Lite", "Rules", "c2"), ("Pro", "Rules-Wide", "c3")] {
        let seen = electura_core::config::resolve(&p, id).unwrap();
        let mut fitted: Vec<String> = electura_core::netlist::netlist(&seen).components.into_iter().filter(|c| !c.dnp).map(|c| c.reference).collect();
        fitted.sort();
        let (bom, pos) = (at("bom.csv"), at("pos.csv"));
        let said = common::run_cli(&cli, &["sch", "export", "bom", "--variant", variant, "--exclude-dnp", "--fields", "Reference", "--labels", "", "-o", &bom, &at("Rules.kicad_sch")]);
        let list = |text: String| {
            let mut refs: Vec<String> = text.lines().map(|l| l.split(',').next().unwrap().trim_matches('"').to_string()).filter(|r| !r.is_empty() && r != "Ref" && r != "Reference").collect();
            refs.sort();
            refs
        };
        assert_eq!(list(std::fs::read_to_string(&bom).unwrap()), fitted, "parts list of {variant}: {said}");
        let said = common::run_cli(&cli, &["pcb", "export", "pos", "--variant", variant, "--exclude-dnp", "--format", "csv", "-o", &pos, &at(&format!("{board}.kicad_pcb"))]);
        assert_eq!(list(std::fs::read_to_string(&pos).unwrap()), fitted, "placement of {variant}: {said}");
        println!("{variant}: {}", fitted.join(" "));
    }
    // KiCad's own form of the files says the same.
    for name in ["Rules.kicad_sch", "Channel.kicad_sch"] {
        common::run_cli(&cli, &["sch", "upgrade", "--force", &at(name)]);
    }
    for name in ["Rules.kicad_pcb", "Rules-Wide.kicad_pcb"] {
        common::run_cli(&cli, &["pcb", "upgrade", "--force", &at(name)]);
    }
    let end = [".kicad_sch", ".kicad_pcb", ".kicad_pro", ".kicad_dru"];
    let files: BTreeMap<String, String> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| end.iter().any(|e| n.ends_with(e))).map(|n| (n.clone(), std::fs::read_to_string(dir.join(&n)).unwrap())).collect();
    assert!(!files["Rules.kicad_pcb"].contains("20240108"), "KiCad saved it");
    let back = import_project(&files, "Rules.kicad_sch").unwrap();
    assert_eq!(told(&back.project), told(&p));
}

//! Tests against a local KiCad installation. They are `#[ignore]`d: run them with
//! `cargo test -p electura-kicad --release -- --ignored --nocapture`.

mod common;

use electura_kicad::{export_schematic, export_symbol_lib, import_footprint, import_schematic, import_symbol_lib};
use std::time::Instant;

fn symbol_libs() -> Vec<std::path::PathBuf> {
    let share = common::kicad_share().expect("KiCad is not installed (set KICAD_SHARE)");
    let mut files: Vec<_> = std::fs::read_dir(share.join("symbols"))
        .expect("read symbols folder")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "kicad_sym"))
        .collect();
    files.sort();
    files
}

/// Every library of the installed KiCad parses, and re-importing our own export of it gives the
/// same symbols.
#[test]
#[ignore]
fn all_installed_symbol_libraries_import_and_round_trip() {
    let files = symbol_libs();
    let (mut symbols, mut pins, mut graphics, mut multi_unit, mut power) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let (mut bytes, mut round_trip_diffs, mut exact_matches) = (0usize, 0usize, 0usize);
    let (mut t_import, mut t_export) = (0.0f64, 0.0f64);
    for file in &files {
        let lib = file.file_stem().and_then(|s| s.to_str()).expect("file stem");
        let text = std::fs::read_to_string(file).expect("read library");
        bytes += text.len();
        let t = Instant::now();
        let syms = import_symbol_lib(&text, lib).unwrap_or_else(|e| panic!("{lib}: {e}"));
        t_import += t.elapsed().as_secs_f64();
        assert!(!syms.is_empty(), "{lib}: no symbols");
        for s in &syms {
            assert!(s.id.starts_with(&format!("kicad:{lib}:")), "{}", s.id);
            assert!(!s.prefix.is_empty(), "{}: empty prefix", s.id);
            pins += s.pins.len();
            graphics += s.graphics.len();
            multi_unit += usize::from(s.units > 1);
            power += usize::from(s.power);
            assert!(s.pins.iter().all(|p| p.unit <= s.units), "{}: pin unit out of range", s.id);
        }
        symbols += syms.len();
        let t = Instant::now();
        let exported = export_symbol_lib(&syms);
        t_export += t.elapsed().as_secs_f64();
        let back = import_symbol_lib(&exported, lib).unwrap_or_else(|e| panic!("{lib} (re-import): {e}"));
        assert_eq!(back.len(), syms.len(), "{lib}: symbol count changed in the round trip");
        for (a, b) in syms.iter().zip(&back) {
            // The exporter fills an empty Value with the symbol name, as KiCad's own libraries do.
            let mut b = b.clone();
            if !a.props.contains_key("value") && b.props.get("value") == Some(&a.name) {
                b.props.remove("value");
            }
            let b = &b;
            exact_matches += usize::from(a == b);
            // Geometry may move by a rounding step (0.01 unit) in the round trip.
            if let Some(diff) = common::symbol_difference(a, b, 0.05) {
                round_trip_diffs += 1;
                if round_trip_diffs <= 10 {
                    let short: String = diff.chars().take(600).collect();
                    eprintln!("round-trip difference in {}: {short}", a.id);
                }
            }
        }
    }
    println!(
        "{} libraries, {:.1} MB, {symbols} symbols ({multi_unit} multi-unit, {power} power), {pins} pins, {graphics} graphics; \
         import {t_import:.2} s, export {t_export:.2} s; {exact_matches} symbols identical after export + re-import, {round_trip_diffs} differ by more than 0.05 unit",
        files.len(),
        bytes as f64 / 1e6
    );
    assert_eq!(round_trip_diffs, 0);
}

/// KiCad itself accepts the libraries we export: `kicad-cli sym upgrade` re-saves them, and the
/// re-saved libraries still hold the same symbols.
#[test]
#[ignore]
fn kicad_cli_accepts_exported_symbol_libraries() {
    let cli = common::kicad_cli().expect("kicad-cli not found (set KICAD_CLI)");
    let share = common::kicad_share().expect("KiCad is not installed (set KICAD_SHARE)");
    let dir = common::scratch_dir("sym-upgrade");
    let mut checked = 0usize;
    let mut sources: Vec<(String, String)> = vec![("demo".to_string(), common::fixture("demo.kicad_sym"))];
    for lib in ["Device", "power", "74xx", "Amplifier_Operational", "Connector", "Graphic", "MCU_Microchip_ATmega", "Transistor_FET"] {
        let text = std::fs::read_to_string(share.join("symbols").join(format!("{lib}.kicad_sym"))).expect("read library");
        sources.push((lib.to_string(), text));
    }
    for (lib, text) in &sources {
        let syms = import_symbol_lib(text, lib).expect("import");
        let exported = dir.join(format!("{lib}.kicad_sym"));
        let upgraded = dir.join(format!("{lib}_upgraded.kicad_sym"));
        std::fs::write(&exported, export_symbol_lib(&syms)).expect("write");
        let out = common::run_cli(&cli, &["sym", "upgrade", "--force", "-o", upgraded.to_str().unwrap(), exported.to_str().unwrap()]);
        let resaved = std::fs::read_to_string(&upgraded).unwrap_or_else(|e| panic!("{lib}: KiCad wrote no library ({e}); output:\n{out}"));
        let back = import_symbol_lib(&resaved, lib).expect("import the library KiCad re-saved");
        assert_eq!(back.len(), syms.len(), "{lib}: KiCad kept a different number of symbols");
        // KiCad sorts the symbols when it saves: compare by id.
        for a in &syms {
            let mut b = back.iter().find(|b| b.id == a.id).unwrap_or_else(|| panic!("{}: missing after KiCad re-saved it", a.id)).clone();
            if !a.props.contains_key("value") && b.props.get("value") == Some(&a.name) {
                b.props.remove("value");
            }
            if let Some(diff) = common::symbol_difference_unordered(a, &b, 0.05) {
                panic!("{}: differs after KiCad re-saved it: {}", a.id, diff.chars().take(800).collect::<String>());
            }
            checked += 1;
        }
    }
    println!("kicad-cli re-saved {} exported libraries; {checked} symbols unchanged", sources.len());
}

fn template_schematics() -> Vec<std::path::PathBuf> {
    let share = common::kicad_share().expect("KiCad is not installed (set KICAD_SHARE)");
    let mut files = Vec::new();
    for dir in std::fs::read_dir(share.join("template")).expect("read template folder").filter_map(|e| e.ok()) {
        if let Ok(entries) = std::fs::read_dir(dir.path()) {
            files.extend(entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "kicad_sch")));
        }
    }
    files.sort();
    files
}

/// Import KiCad's project templates and compare the connectivity Electura computes for the
/// imported project with the netlist KiCad computes for the original file.
#[test]
#[ignore]
fn imported_templates_have_the_connectivity_kicad_computes() {
    let cli = common::kicad_cli().expect("kicad-cli not found (set KICAD_CLI)");
    let dir = common::scratch_dir("template-import");
    let (mut files, mut parts, mut nets, mut warnings) = (0usize, 0usize, 0usize, 0usize);
    let (mut labelled_pins, mut same_name) = (0usize, 0usize);
    for file in template_schematics() {
        let name = file.file_stem().and_then(|s| s.to_str()).expect("file stem").to_string();
        let text = std::fs::read_to_string(&file).expect("read template");
        let folder = file.parent().expect("template folder").to_path_buf();
        let read = move |rel: &str| std::fs::read_to_string(folder.join(rel)).ok();
        let result = import_schematic(&text, &name, &read).unwrap_or_else(|e| panic!("{name}: {e}"));
        for w in &result.warnings {
            println!("{name}: warning: {w}");
        }
        warnings += result.warnings.len();
        // kicad-cli writes next to its input: work on a copy.
        let copy = dir.join(format!("{name}.kicad_sch"));
        std::fs::write(&copy, &text).expect("copy template");
        let kicad = common::kicad_netlist(&cli, &copy);
        let expected = kicad.groups(2);
        let actual = common::electura_groups(&result.project, 2);
        assert!(expected == actual, "{name}: connectivity differs\n{}", common::group_difference(&expected, &actual));
        // Every pin KiCad lists exists in Electura's netlist too.
        assert_eq!(kicad.groups(1).iter().flatten().count(), common::electura_groups(&result.project, 1).iter().flatten().count(), "{name}: pin count");
        // Pins on nets KiCad names after a label or power symbol must sit on a named net in
        // Electura as well: this pins down the position of every labelled pin, also the many
        // that are alone on their net.
        let ours = electura_core::netlist::netlist(&result.project);
        for net in kicad.nets.iter().filter(|n| !n.name.starts_with("Net-(") && !n.name.starts_with("unconnected-(")) {
            for (reference, pin) in &net.nodes {
                let found = ours.nets.iter().find(|n| n.nodes.iter().any(|node| &node.reference == reference && &node.pin == pin));
                let found = found.unwrap_or_else(|| panic!("{name}: {reference}.{pin} is missing from Electura's netlist"));
                assert!(found.named, "{name}: {reference}.{pin} is on '{}' in KiCad but on the unnamed net '{}' in Electura", net.name, found.name);
                labelled_pins += 1;
                same_name += usize::from(found.name.trim_start_matches('/') == net.name.trim_start_matches('/').replace("{slash}", "/").replace("~{RESET}", "~RESET"));
            }
        }
        files += 1;
        parts += result.project.sheets.iter().map(|s| s.parts.len()).sum::<usize>();
        nets += expected.len();
    }
    println!(
        "{files} template schematics imported: {parts} parts, {nets} multi-pin nets identical to KiCad's netlist, \
         {labelled_pins} pins on label/power-named nets all on named nets ({same_name} with the same net name), {warnings} import warnings"
    );
}

/// Import each KiCad template, export it again, and let KiCad compute the netlist of the
/// exported files: it must have the same nets (and net names) as the netlist of the original.
#[test]
#[ignore]
fn templates_survive_import_and_export() {
    let cli = common::kicad_cli().expect("kicad-cli not found (set KICAD_CLI)");
    let dir = common::scratch_dir("template-round-trip");
    let (mut files, mut nets) = (0usize, 0usize);
    for file in template_schematics() {
        let name = file.file_stem().and_then(|s| s.to_str()).expect("file stem").to_string();
        let text = std::fs::read_to_string(&file).expect("read template");
        let result = import_schematic(&text, &name, &|_| None).unwrap_or_else(|e| panic!("{name}: {e}"));
        let original_dir = dir.join("original");
        let exported_dir = dir.join("exported").join(&name);
        std::fs::create_dir_all(&original_dir).expect("mkdir");
        std::fs::create_dir_all(&exported_dir).expect("mkdir");
        let original = original_dir.join(format!("{name}.kicad_sch"));
        std::fs::write(&original, &text).expect("copy template");
        let exported = export_schematic(&result.project).unwrap_or_else(|e| panic!("{name}: export: {e}"));
        for (file_name, content) in &exported {
            std::fs::write(exported_dir.join(file_name), content).expect("write export");
        }
        let expected = common::kicad_netlist(&cli, &original);
        let actual = common::kicad_netlist(&cli, &exported_dir.join(&exported[0].0));
        let (e, a) = (expected.groups(1), actual.groups(1));
        assert!(e == a, "{name}: KiCad sees different nets after the round trip\n{}", common::group_difference(&e, &a));
        let names = |nl: &electura_kicad::netlist::KicadNetlist| {
            nl.nets.iter().filter(|n| !n.name.starts_with("Net-(") && !n.name.starts_with("unconnected-(")).map(|n| (n.name.clone(), n.nodes.clone())).collect::<std::collections::BTreeSet<_>>()
        };
        assert_eq!(names(&expected), names(&actual), "{name}: net names changed in the round trip");
        let comps = |nl: &electura_kicad::netlist::KicadNetlist| {
            nl.components.iter().map(|c| (c.reference.clone(), c.value.clone(), c.footprint.clone())).collect::<std::collections::BTreeSet<_>>()
        };
        assert_eq!(comps(&expected), comps(&actual), "{name}: components changed in the round trip");
        // A second import of the exported file gives the same connectivity in Electura as well.
        let again = import_schematic(&exported[0].1, &name, &|_| None).expect("re-import");
        assert_eq!(common::electura_groups(&again.project, 1), common::electura_groups(&result.project, 1), "{name}: re-import");
        files += 1;
        nets += e.len();
    }
    println!("{files} template schematics: import → export → kicad-cli netlist identical to the original's ({nets} nets incl. single-pin, names and components equal)");
}

fn write_files(dir: &std::path::Path, files: &[(String, String)]) {
    for (name, content) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, content).expect("write");
    }
}

fn named_nets(nl: &electura_kicad::netlist::KicadNetlist) -> std::collections::BTreeSet<(String, Vec<(String, String)>)> {
    nl.nets.iter().filter(|n| !n.name.starts_with("Net-(") && !n.name.starts_with("unconnected-(")).map(|n| (n.name.clone(), n.nodes.clone())).collect()
}

/// The hierarchical fixture: KiCad's netlist of the fixture is the one the normal tests expect,
/// Electura computes the same for the imported project, and KiCad computes the same again for
/// the files we export.
#[test]
#[ignore]
fn hierarchical_fixture_round_trips_through_kicad() {
    let cli = common::kicad_cli().expect("kicad-cli not found (set KICAD_CLI)");
    let dir = common::scratch_dir("hier");
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hier");
    let names = ["hier.kicad_sch", "channel.kicad_sch", "sub/power.kicad_sch", "sub/filter.kicad_sch"];
    let originals: Vec<(String, String)> = names.iter().map(|n| (n.to_string(), std::fs::read_to_string(fixtures.join(n)).expect("fixture"))).collect();
    write_files(&dir.join("original"), &originals);
    let expected = common::kicad_netlist(&cli, &dir.join("original/hier.kicad_sch"));

    let fixtures2 = fixtures.clone();
    let read = move |rel: &str| std::fs::read_to_string(fixtures2.join(rel)).ok();
    let imported = import_schematic(&originals[0].1, "hier", &read).expect("import");
    let ours = common::electura_groups(&imported.project, 1);
    assert!(ours == expected.groups(1), "import differs from KiCad:\n{}", common::group_difference(&expected.groups(1), &ours));

    let exported = export_schematic(&imported.project).expect("export");
    write_files(&dir.join("exported"), &exported);
    let actual = common::kicad_netlist(&cli, &dir.join("exported").join(&exported[0].0));
    assert!(actual.groups(1) == expected.groups(1), "export differs from the original:\n{}", common::group_difference(&expected.groups(1), &actual.groups(1)));
    assert_eq!(named_nets(&actual), named_nets(&expected), "net names");
    let comps = |nl: &electura_kicad::netlist::KicadNetlist| nl.components.iter().map(|c| (c.reference.clone(), c.value.clone())).collect::<Vec<_>>();
    assert_eq!(comps(&actual), comps(&expected), "components");
    // KiCad re-saves the exported files in its newest format, and that imports again with the
    // same nets and the same per-instance references.
    let upgraded = dir.join("upgraded");
    write_files(&upgraded, &exported);
    let mut newest = String::new();
    for (name, _) in exported.iter().filter(|(n, _)| n.ends_with(".kicad_sch")) {
        common::run_cli(&cli, &["sch", "upgrade", "--force", upgraded.join(name).to_str().unwrap()]);
    }
    let root_text = std::fs::read_to_string(upgraded.join(&exported[0].0)).expect("read upgraded root");
    if let Some(v) = root_text.split("(version ").nth(1).and_then(|r| r.split(')').next()) {
        newest = v.to_string();
    }
    let upgraded2 = upgraded.clone();
    let read = move |rel: &str| std::fs::read_to_string(upgraded2.join(rel)).ok();
    let again = import_schematic(&root_text, "hier", &read).expect("import the files KiCad re-saved");
    let ours_again = common::electura_groups(&again.project, 1);
    assert!(ours_again == expected.groups(1), "re-import of KiCad's re-save differs:\n{}", common::group_difference(&expected.groups(1), &ours_again));
    assert_eq!(again.project.instance_refs.len(), 2, "per-instance references after KiCad's re-save");
    println!(
        "hierarchical fixture: {} components, {} nets; KiCad(original) = Electura(import) = KiCad(export) = Electura(import of KiCad's re-save in format {newest}), net names equal",
        expected.components.len(),
        expected.nets.len()
    );
}

/// A project drawn in Electura's model (never seen by KiCad before): KiCad's netlist of the
/// exported files equals the netlist Electura computes.
#[test]
#[ignore]
fn handmade_project_has_the_same_nets_in_kicad() {
    let cli = common::kicad_cli().expect("kicad-cli not found (set KICAD_CLI)");
    let dir = common::scratch_dir("handmade");
    let (project, expected) = common::handmade_project();
    let exported = export_schematic(&project).expect("export");
    write_files(&dir, &exported);
    let kicad = common::kicad_netlist(&cli, &dir.join(&exported[0].0));
    assert!(kicad.groups(1) == expected, "KiCad sees other nets than Electura:\n{}", common::group_difference(&expected, &kicad.groups(1)));
    // Net names from labels and power symbols arrive too.
    let names: std::collections::BTreeSet<&str> = kicad.nets.iter().map(|n| n.name.as_str()).collect();
    for name in ["GND", "VCC", "SIG_IN", "/MIDNET", "/D1", "/Q5_2"] {
        assert!(names.contains(name), "net {name} missing; KiCad has {names:?}");
    }
    // KiCad's ERC loads the project as well and finds no error that points at a broken file.
    let report = dir.join("erc.rpt");
    let out = std::process::Command::new(&cli)
        .args(["sch", "erc", "--severity-all", "-o", report.to_str().unwrap(), dir.join(&exported[0].0).to_str().unwrap()])
        .output()
        .expect("run kicad-cli");
    assert!(out.status.success(), "kicad-cli sch erc failed");
    let erc = std::fs::read_to_string(&report).expect("ERC report");
    let kinds: std::collections::BTreeSet<&str> = erc.lines().filter(|l| l.starts_with('[')).map(|l| l.split(']').next().unwrap_or("")).collect();
    println!("hand-made project: {} nets identical in KiCad and Electura; ERC violation kinds: {kinds:?}", expected.len());
    for bad in ["[duplicate_reference", "[unannotated", "[hier_label_mismatch", "[pin_to_pin", "[bus_to_net_conflict", "[net_not_bus_member", "[bus_entry_needed", "[wire_dangling", "[unresolved_variable"] {
        assert!(!kinds.contains(bad), "ERC reports {bad}:\n{erc}");
    }
}

/// A device with two units and two ground pins, and nets that only pins can name.
fn unnamed_nets() -> electura_core::Project {
    use electura_core::{Part, Pin, PinDir, Project, Symbol, Wire};
    let mut project = Project::new("Unnamed");
    let pin = |number: &str, name: &str, y: f64, unit: u32| Pin { number: number.into(), name: name.into(), x: -20.0, y, dir: PinDir::Right, length: 10.0, unit, ..Default::default() };
    let symbol = |id: &str, prefix: &str, units: u32, pins: Vec<Pin>| Symbol { id: format!("t:{id}"), name: id.into(), prefix: prefix.into(), units, pins, ..Default::default() };
    let dual = symbol("DUAL", "U", 2, vec![pin("1", "OUT", 0.0, 1), pin("2", "~IN", 10.0, 1), pin("4", "GND", 20.0, 1), pin("5", "GND", 30.0, 1), pin("6", "OUT", 0.0, 2), pin("7", "IN/A", 10.0, 2)]);
    let two = symbol("TWO", "R", 1, vec![pin("1", "", 0.0, 1), pin("2", "~", 10.0, 1), pin("3", "3", 20.0, 1)]);
    let diode = symbol("DIODE", "D", 1, vec![pin("1", "K", 0.0, 1), pin("2", "A", 10.0, 1)]);
    let mut wires = Vec::new();
    let mut parts = Vec::new();
    // Rows of parts; pins at the same height are joined by a wire to the part on their left.
    for (i, (id, reference, unit)) in [("TWO", "R1", 1), ("DUAL", "U1", 1), ("DUAL", "U1", 2), ("DIODE", "D1", 1), ("TWO", "R2", 1), ("DIODE", "D10", 1)].into_iter().enumerate() {
        parts.push(Part { id: format!("p{i}"), symbol: format!("t:{id}"), x: 200.0 + 100.0 * i as f64, y: 200.0, unit, reference: reference.into(), value: id.into(), ..Default::default() });
    }
    let mut join = |a: usize, b: usize, y: f64| {
        let (x1, x2) = (180.0 + 100.0 * a as f64, 180.0 + 100.0 * b as f64);
        // Below the parts, so that the wire meets no other pin.
        let under = 300.0 + 10.0 * wires.len() as f64;
        for (xa, ya, xb, yb) in [(x1, y, x1 - 5.0 * (1.0 + y / 100.0), y), (x1 - 5.0 * (1.0 + y / 100.0), y, x1 - 5.0 * (1.0 + y / 100.0), under), (x1 - 5.0 * (1.0 + y / 100.0), under, x2 - 5.0 * (1.0 + y / 100.0), under), (x2 - 5.0 * (1.0 + y / 100.0), under, x2 - 5.0 * (1.0 + y / 100.0), y), (x2 - 5.0 * (1.0 + y / 100.0), y, x2, y)] {
            wires.push(Wire { id: format!("w{}", wires.len()), x1: xa, y1: ya, x2: xb, y2: yb, ..Default::default() });
        }
    };
    join(0, 1, 200.0);
    join(2, 3, 210.0);
    join(1, 4, 220.0);
    join(4, 5, 200.0);
    project.symbols = [dual, two, diode].into_iter().map(|s| (s.id.clone(), s)).collect();
    project.sheets[0].parts = parts;
    project.sheets[0].wires = wires;
    project
}

/// KiCad's netlist of an exported project has the names [`electura_kicad::net_names`] gives.
#[test]
#[ignore]
fn nets_are_called_what_kicad_calls_them() {
    let cli = common::kicad_cli().expect("kicad-cli not found (set KICAD_CLI)");
    let dir = common::scratch_dir("net-names");
    let mut projects = vec![common::handmade_project().0, unnamed_nets()];
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/examples/blinky.electura");
    projects.push(serde_json::from_str(&std::fs::read_to_string(example).expect("read example")).expect("example"));
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hier");
    let read = move |rel: &str| std::fs::read_to_string(folder.join(rel)).ok();
    projects.push(import_schematic(&common::fixture("hier/hier.kicad_sch"), "hier", &read).expect("import").project);
    for file in template_schematics() {
        let name = file.file_stem().and_then(|s| s.to_str()).expect("file stem");
        projects.push(import_schematic(&std::fs::read_to_string(&file).expect("read template"), name, &|_| None).expect("import").project);
    }
    let (mut compared, mut wrong) = (0, Vec::new());
    for (i, project) in projects.iter().enumerate() {
        let to = dir.join(i.to_string());
        let files = export_schematic(project).expect("export");
        write_files(&to, &files);
        let kicad = common::kicad_netlist(&cli, &to.join(&files[0].0));
        let names = electura_kicad::net_names(project);
        for net in electura_core::netlist::netlist(project).nets.iter().filter(|n| !n.nodes.is_empty()) {
            let node = (net.nodes[0].reference.clone(), net.nodes[0].pin.clone());
            let theirs = kicad.nets.iter().find(|n| n.nodes.contains(&node)).map(|n| n.name.as_str());
            compared += 1;
            if theirs != names.get(&net.name).map(String::as_str) {
                wrong.push(format!("{}: {} is {theirs:?} in KiCad, not {:?}", project.name, net.name, names.get(&net.name)));
            }
        }
    }
    println!("{compared} nets of {} projects compared", projects.len());
    assert!(wrong.is_empty(), "{} of {compared} names differ:\n{}", wrong.len(), wrong.join("\n"));
}

/// Gates of KiCad's own library in their De Morgan form: KiCad reads the exported schematic with
/// the pins where Electura has them, and gives the same back.
#[test]
#[ignore]
fn body_styles_are_the_same_in_kicad() {
    let cli = common::kicad_cli().expect("kicad-cli not found (set KICAD_CLI)");
    let share = common::kicad_share().expect("KiCad is not installed (set KICAD_SHARE)");
    let dir = common::scratch_dir("body-styles");
    let library = import_symbol_lib(&std::fs::read_to_string(share.join("symbols/74xx.kicad_sym")).expect("read library"), "74xx").expect("import");
    let alternates: Vec<_> = library.iter().filter(|s| s.id.ends_with("/2")).collect();
    assert!(alternates.len() >= 20, "{}", alternates.len());
    let mut project = electura_core::Project::new("styles");
    let sheet = &mut project.sheets[0];
    for (i, alternate) in alternates.iter().enumerate() {
        let base = library.iter().find(|s| Some(s.id.as_str()) == alternate.id.strip_suffix("/2")).expect("the normal body");
        let y = 500.0 + 300.0 * i as f64;
        for (k, symbol) in [base, *alternate].into_iter().enumerate() {
            let part = electura_core::Part { id: format!("p{i}{k}"), symbol: symbol.id.clone(), x: 500.0 + 400.0 * k as f64, y, unit: 1, reference: format!("U{}", 2 * i + k + 1), value: base.name.clone(), ..Default::default() };
            // A label on every pin tells the pins apart by where they are.
            for pin in symbol.pins.iter().filter(|p| p.unit <= 1) {
                let (x, y) = part.transform(pin.x, pin.y);
                sheet.labels.push(electura_core::Label { id: format!("l{}", sheet.labels.len()), x, y, rot: 0, text: format!("N{i}_{}", pin.number), kind: electura_core::LabelKind::Local, dir: Default::default() });
            }
            sheet.parts.push(part);
        }
        project.symbols.insert(base.id.clone(), base.clone());
        project.symbols.insert(alternate.id.clone(), (*alternate).clone());
    }
    let files = export_schematic(&project).expect("export");
    write_files(&dir, &files);
    let path = dir.join(&files[0].0);
    let (kicad, ours) = (common::kicad_netlist(&cli, &path).groups(2), common::electura_groups(&project, 2));
    assert!(!ours.is_empty() && kicad == ours, "{}", common::group_difference(&kicad, &ours));
    common::run_cli(&cli, &["sch", "upgrade", "--force", path.to_str().unwrap()]);
    let resaved = std::fs::read_to_string(&path).expect("read");
    assert!(resaved.contains("(body_style 2)") && resaved.contains("(body_styles demorgan)"));
    let back = import_schematic(&resaved, "styles", &|_| None).expect("import");
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    let used = |p: &electura_core::Project| p.sheets[0].parts.iter().map(|p| (p.reference.clone(), p.symbol.clone())).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(used(&back.project), used(&project));
    assert_eq!(common::electura_groups(&back.project, 2), ours);
    println!("{} gates in both forms: {} nets the same in KiCad", alternates.len(), ours.len());
}

/// The premise of `every_orientation_puts_the_pins_where_kicad_does`: in KiCad, every pin of
/// the orientation fixture is alone on the net named after it — and it still is after an
/// import and export.
#[test]
#[ignore]
fn orientation_fixture_is_what_kicad_sees() {
    let cli = common::kicad_cli().expect("kicad-cli not found (set KICAD_CLI)");
    let dir = common::scratch_dir("orient");
    let text = common::fixture("orient.kicad_sch");
    std::fs::write(dir.join("orient.kicad_sch"), &text).expect("write");
    let project = import_schematic(&text, "orient_out", &|_| None).expect("import").project;
    let exported = export_schematic(&project).expect("export");
    write_files(&dir, &exported);
    for file in ["orient.kicad_sch", "orient_out.kicad_sch"] {
        let netlist = common::kicad_netlist(&cli, &dir.join(file));
        let mut pins = 0;
        for net in &netlist.nets {
            assert_eq!(net.nodes.len(), 1, "{file}: net {} joins {:?}", net.name, net.nodes);
            let (reference, pin) = &net.nodes[0];
            assert_eq!(net.name, format!("/{reference}_{pin}"), "{file}");
            pins += 1;
        }
        assert_eq!(pins, 12 * 3 + 4, "{file}");
    }
    println!("orientation fixture: 40 pins in 12 orientations + 2 units sit on their labels in KiCad, before and after import + export");
}

/// Every footprint of the installed KiCad parses.
#[test]
#[ignore]
fn all_installed_footprints_import() {
    let share = common::kicad_share().expect("KiCad is not installed (set KICAD_SHARE)");
    let mut libs: Vec<_> = std::fs::read_dir(share.join("footprints"))
        .expect("read footprints folder")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "pretty"))
        .collect();
    libs.sort();
    let (mut count, mut pads, mut graphics, mut bytes, mut without_pads) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut kinds = std::collections::BTreeMap::new();
    let mut seconds = 0.0;
    for lib in &libs {
        let nick = lib.file_stem().and_then(|s| s.to_str()).expect("library name");
        let mut files: Vec<_> = std::fs::read_dir(lib).expect("read library").filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "kicad_mod")).collect();
        files.sort();
        for file in files {
            let text = std::fs::read_to_string(&file).expect("read footprint");
            bytes += text.len();
            let t = Instant::now();
            let fp = import_footprint(&text, nick).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            seconds += t.elapsed().as_secs_f64();
            assert_eq!(Some(fp.name.as_str()), file.file_stem().and_then(|s| s.to_str()), "{}", file.display());
            for p in &fp.pads {
                assert!(p.w > 0.0 && p.h > 0.0, "{}: pad '{}' has no size", fp.id, p.number);
                assert!(p.x.is_finite() && p.y.is_finite(), "{}", fp.id);
                assert!(p.kind == electura_core::PadKind::Smd || p.drill.is_some(), "{}: pad '{}' has a hole kind but no drill", fp.id, p.number);
                *kinds.entry(format!("{:?}/{:?}", p.kind, p.shape)).or_insert(0usize) += 1;
            }
            without_pads += usize::from(fp.pads.is_empty());
            pads += fp.pads.len();
            graphics += fp.graphics.len();
            count += 1;
        }
    }
    println!(
        "{} footprint libraries, {count} footprints ({:.1} MB) imported in {seconds:.2} s: {pads} pads, {graphics} graphics, {without_pads} footprints without pads; pads by kind/shape: {kinds:?}",
        libs.len(),
        bytes as f64 / 1e6
    );
}

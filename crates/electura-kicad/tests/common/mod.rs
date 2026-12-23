//! Helpers shared by the integration tests.
#![allow(dead_code)]

pub mod board_fixture;

use std::path::{Path, PathBuf};
use std::process::Command;

/// KiCad's shared data folder (`symbols/`, `footprints/`, `template/`), when KiCad is installed.
/// Override with the `KICAD_SHARE` environment variable.
pub fn kicad_share() -> Option<PathBuf> {
    let candidates = [
        std::env::var("KICAD_SHARE").unwrap_or_default(),
        "/Applications/KiCad/KiCad.app/Contents/SharedSupport".to_string(),
        "/usr/share/kicad".to_string(),
        "/usr/local/share/kicad".to_string(),
        "C:/Program Files/KiCad/9.0/share/kicad".to_string(),
        "C:/Program Files/KiCad/8.0/share/kicad".to_string(),
    ];
    candidates.iter().filter(|c| !c.is_empty()).map(PathBuf::from).find(|p| p.join("symbols").is_dir())
}

/// The `kicad-cli` executable, when KiCad is installed. Override with `KICAD_CLI`.
pub fn kicad_cli() -> Option<PathBuf> {
    let candidates = [
        std::env::var("KICAD_CLI").unwrap_or_default(),
        "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli".to_string(),
        "/usr/bin/kicad-cli".to_string(),
        "/usr/local/bin/kicad-cli".to_string(),
    ];
    candidates.iter().filter(|c| !c.is_empty()).map(PathBuf::from).find(|p| p.is_file())
}

/// A fresh, empty scratch directory for one test.
pub fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("electura-kicad-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// Run `kicad-cli` and return its combined output; panics with that output when it fails.
pub fn run_cli(cli: &Path, args: &[&str]) -> String {
    let out = Command::new(cli).args(args).output().expect("run kicad-cli");
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "kicad-cli {args:?} failed:\n{text}");
    text
}

pub fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read fixture {}: {e}", path.display()))
}

// ---------------------------------------------------------------------------------------------
// Tolerant symbol comparison
// ---------------------------------------------------------------------------------------------

use electura_core::{Graphic, Symbol};

/// Describe the first difference between two symbols, comparing geometry within `tol` schematic
/// units (arcs by their end and middle points). `None` when they match.
pub fn symbol_difference(a: &Symbol, b: &Symbol, tol: f64) -> Option<String> {
    let mut a0 = a.clone();
    let mut b0 = b.clone();
    a0.graphics.clear();
    b0.graphics.clear();
    if a0 != b0 {
        if a0.pins != b0.pins {
            let i = a0.pins.iter().zip(&b0.pins).position(|(x, y)| x != y);
            return Some(format!("pins differ at {i:?}: {:?} vs {:?}", i.map(|i| &a0.pins[i]), i.map(|i| &b0.pins[i])));
        }
        a0.pins.clear();
        b0.pins.clear();
        return Some(format!("fields differ: {a0:?} vs {b0:?}"));
    }
    if a.graphics.len() != b.graphics.len() {
        return Some(format!("{} vs {} graphics", a.graphics.len(), b.graphics.len()));
    }
    a.graphics.iter().zip(&b.graphics).find(|(x, y)| !graphics_close(x, y, tol)).map(|(x, y)| format!("{x:?} vs {y:?}"))
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn arc_points(cx: f64, cy: f64, r: f64, a1: f64, a2: f64) -> [(f64, f64); 3] {
    [a1, (a1 + a2) / 2.0, a2].map(|a| (cx + r * a.to_radians().cos(), cy + r * a.to_radians().sin()))
}

pub fn graphics_close(a: &Graphic, b: &Graphic, tol: f64) -> bool {
    match (a, b) {
        (Graphic::Line { pts: p, closed: c, fill: f, unit: u }, Graphic::Line { pts: p2, closed: c2, fill: f2, unit: u2 }) => {
            c == c2 && f == f2 && u == u2 && p.len() == p2.len() && p.iter().zip(p2).all(|(x, y)| close(x[0], y[0], tol) && close(x[1], y[1], tol))
        }
        (Graphic::Rect { x, y, w, h, fill, unit }, Graphic::Rect { x: x2, y: y2, w: w2, h: h2, fill: f2, unit: u2 }) => {
            fill == f2 && unit == u2 && close(*x, *x2, tol) && close(*y, *y2, tol) && close(*w, *w2, tol) && close(*h, *h2, tol)
        }
        (Graphic::Circle { cx, cy, r, fill, unit }, Graphic::Circle { cx: cx2, cy: cy2, r: r2, fill: f2, unit: u2 }) => {
            fill == f2 && unit == u2 && close(*cx, *cx2, tol) && close(*cy, *cy2, tol) && close(*r, *r2, tol)
        }
        (Graphic::Arc { cx, cy, r, a1, a2, unit }, Graphic::Arc { cx: cx2, cy: cy2, r: r2, a1: b1, a2: b2, unit: u2 }) => {
            let p = arc_points(*cx, *cy, *r, *a1, *a2);
            let q = arc_points(*cx2, *cy2, *r2, *b1, *b2);
            unit == u2 && p.iter().zip(&q).all(|(x, y)| close(x.0, y.0, tol) && close(x.1, y.1, tol))
        }
        (Graphic::Text { x, y, text, size, anchor, unit }, Graphic::Text { x: x2, y: y2, text: t2, size: s2, anchor: an2, unit: u2 }) => {
            text == t2 && anchor == an2 && unit == u2 && close(*x, *x2, tol) && close(*y, *y2, tol) && close(*size, *s2, tol)
        }
        _ => false,
    }
}

/// Like [`symbol_difference`], but ignores the order of pins and graphics (KiCad sorts them when
/// it saves a library).
pub fn symbol_difference_unordered(a: &Symbol, b: &Symbol, tol: f64) -> Option<String> {
    let (mut a, mut b) = (a.clone(), b.clone());
    let key = |p: &electura_core::Pin| (p.unit, p.number.clone(), (p.x * 100.0) as i64, (p.y * 100.0) as i64);
    a.pins.sort_by_key(key);
    b.pins.sort_by_key(key);
    if a.graphics.len() == b.graphics.len() {
        // Greedy matching: reorder b's graphics to follow a's.
        let mut rest = std::mem::take(&mut b.graphics);
        for g in &a.graphics {
            match rest.iter().position(|h| graphics_close(g, h, tol)) {
                Some(i) => b.graphics.push(rest.remove(i)),
                None => return Some(format!("no counterpart for {g:?} among {rest:?}")),
            }
        }
    }
    symbol_difference(&a, &b, tol)
}

// ---------------------------------------------------------------------------------------------
// Connectivity comparison
// ---------------------------------------------------------------------------------------------

use std::collections::BTreeSet;

/// Connectivity of an Electura project as pin groups (`REF.PIN` sets), computed by Electura's
/// own netlister. Virtual parts (references starting with `#`, such as KiCad's power flags) are
/// left out, as KiCad leaves them out of its netlists.
pub fn electura_groups(project: &electura_core::Project, min_nodes: usize) -> BTreeSet<BTreeSet<String>> {
    electura_core::netlist::netlist(project)
        .nets
        .iter()
        .map(|n| {
            n.nodes.iter().filter(|node| !node.reference.starts_with('#')).map(|node| format!("{}.{}", node.reference, node.pin)).collect::<BTreeSet<String>>()
        })
        .filter(|g| g.len() >= min_nodes)
        .collect()
}

/// Run `kicad-cli sch export netlist` on a schematic file and parse the result.
pub fn kicad_netlist(cli: &Path, schematic: &Path) -> electura_kicad::netlist::KicadNetlist {
    let out = schematic.with_extension("net");
    run_cli(cli, &["sch", "export", "netlist", "--format", "kicadsexpr", "-o", out.to_str().unwrap(), schematic.to_str().unwrap()]);
    let text = std::fs::read_to_string(&out).unwrap_or_else(|e| panic!("kicad-cli wrote no netlist for {}: {e}", schematic.display()));
    electura_kicad::netlist::parse_netlist(&text).expect("parse KiCad netlist")
}

/// Describe how two sets of pin groups differ (empty when they are equal).
pub fn group_difference(expected: &BTreeSet<BTreeSet<String>>, actual: &BTreeSet<BTreeSet<String>>) -> String {
    let mut out = String::new();
    for g in expected.difference(actual).take(6) {
        out.push_str(&format!("  only in expected: {g:?}\n"));
    }
    for g in actual.difference(expected).take(6) {
        out.push_str(&format!("  only in actual:   {g:?}\n"));
    }
    out
}

// ---------------------------------------------------------------------------------------------
// A project built by hand (not imported from KiCad)
// ---------------------------------------------------------------------------------------------

use electura_core::{Block, BlockPin, Fill, Label, LabelKind, Part, Pin, PinDir, PinType, PortDir, Project, Sheet, Side, Wire};

fn pin(number: &str, name: &str, x: f64, y: f64, dir: PinDir, kind: PinType) -> Pin {
    Pin { number: number.into(), name: name.into(), x, y, length: 5.0, dir, kind, ..Default::default() }
}

fn test_symbols() -> Vec<Symbol> {
    let resistor = Symbol {
        id: "test:R".into(),
        name: "R".into(),
        prefix: "R".into(),
        units: 1,
        hide_pin_names: true,
        hide_pin_numbers: true,
        pins: vec![pin("1", "", 0.0, -15.0, PinDir::Down, PinType::Passive), pin("2", "", 0.0, 15.0, PinDir::Up, PinType::Passive)],
        graphics: vec![Graphic::Rect { x: -4.0, y: -10.0, w: 8.0, h: 20.0, fill: Fill::None, unit: 0 }],
        ..Default::default()
    };
    // Deliberately asymmetric, so that every rotation and mirror puts the pins somewhere else.
    let transistor = Symbol {
        id: "test:Q".into(),
        name: "Q".into(),
        prefix: "Q".into(),
        units: 1,
        pins: vec![
            pin("1", "B", -20.0, 0.0, PinDir::Right, PinType::Input),
            pin("2", "C", 10.0, -20.0, PinDir::Down, PinType::Passive),
            pin("3", "E", 10.0, 20.0, PinDir::Up, PinType::Passive),
        ],
        graphics: vec![Graphic::Rect { x: -10.0, y: -10.0, w: 20.0, h: 20.0, fill: Fill::Body, unit: 0 }],
        ..Default::default()
    };
    let power = |name: &str, dir: PinDir, tip: f64| Symbol {
        id: format!("test:{name}"),
        name: name.into(),
        prefix: "#PWR".into(),
        units: 1,
        power: true,
        hide_pin_names: true,
        hide_pin_numbers: true,
        pins: vec![Pin { number: "1".into(), name: name.into(), length: 0.0, dir, kind: PinType::PowerIn, hidden: true, ..Default::default() }],
        graphics: vec![Graphic::Line { pts: vec![[0.0, 0.0], [0.0, tip]], closed: false, fill: Fill::None, unit: 0 }],
        props: [("value".to_string(), name.to_string())].into(),
        ..Default::default()
    };
    vec![resistor, transistor, power("GND", PinDir::Down, 10.0), power("VCC", PinDir::Up, -10.0)]
}

/// A two-sheet project drawn directly in Electura's model. It exercises what an exporter has
/// to get right: all eight orientations, connections Electura makes without a junction object
/// (pin on the middle of a wire, wire end on the middle of a wire), a plain crossing,
/// unannotated power symbols, a sheet used twice with per-instance references, a bus through
/// the hierarchy with taps, and negative coordinates.
///
/// Returns the project and the nets it must have (as `REF.PIN` groups).
pub fn handmade_project() -> (Project, BTreeSet<BTreeSet<String>>) {
    let mut project = Project::new("Hand made");
    for s in test_symbols() {
        project.symbols.insert(s.id.clone(), s);
    }
    let mut expected: Vec<Vec<String>> = Vec::new();
    let mut n = 0;
    let mut id = |prefix: &str| {
        n += 1;
        format!("{prefix}{n}")
    };
    let part = |id: String, symbol: &str, reference: &str, value: &str, x: f64, y: f64| Part {
        id,
        symbol: format!("test:{symbol}"),
        x,
        y,
        unit: 1,
        reference: reference.into(),
        value: value.into(),
        ..Default::default()
    };
    let wire = |id: String, x1: f64, y1: f64, x2: f64, y2: f64, bus: bool| Wire { id, x1, y1, x2, y2, bus };
    let label = |id: String, text: &str, x: f64, y: f64, kind: LabelKind, dir: PortDir| Label { id, x, y, rot: 0, text: text.into(), kind, dir };

    let mut root = Sheet::new("s1", "Main");
    // --- every orientation, each pin named by a label right on it; partly at negative x ---
    let mut i = 0;
    for mirror in [false, true] {
        for rot in [0, 90, 180, 270] {
            i += 1;
            let mut q = part(id("p"), "Q", &format!("Q{i}"), "BC847", -200.0 + 80.0 * f64::from(i), 60.0);
            q.rot = rot;
            q.mirror = mirror;
            for (number, x, y) in [("1", -20.0, 0.0), ("2", 10.0, -20.0), ("3", 10.0, 20.0)] {
                let (px, py) = q.transform(x, y);
                root.labels.push(label(id("l"), &format!("Q{i}_{number}"), px, py, LabelKind::Local, PortDir::Passive));
                expected.push(vec![format!("Q{i}.{number}")]);
            }
            root.parts.push(q);
        }
    }
    // --- a pin on the middle of a wire ---
    root.wires.push(wire(id("w"), 0.0, 300.0, 100.0, 300.0, false));
    root.labels.push(label(id("l"), "MIDNET", 0.0, 300.0, LabelKind::Local, PortDir::Passive));
    root.parts.push(part(id("p"), "R", "R1", "1k", 50.0, 315.0)); // pin 1 at (50, 300): wire interior
    root.parts.push(part(id("p"), "R", "R2", "1k", 100.0, 315.0)); // pin 1 at the wire end
    root.parts.push(part(id("p"), "GND", "", "GND", 50.0, 330.0)); // unannotated power symbols
    root.parts.push(part(id("p"), "GND", "", "GND", 100.0, 330.0));
    expected.push(vec!["R1.1".into(), "R2.1".into()]);
    // --- a wire end on the middle of a wire ---
    root.wires.push(wire(id("w"), 0.0, 400.0, 100.0, 400.0, false));
    root.wires.push(wire(id("w"), 50.0, 400.0, 50.0, 450.0, false));
    root.parts.push(part(id("p"), "R", "R3", "2k", 0.0, 415.0));
    root.parts.push(part(id("p"), "R", "R4", "2k", 100.0, 415.0));
    root.parts.push(part(id("p"), "R", "R5", "2k", 50.0, 465.0));
    root.parts.push(part(id("p"), "VCC", "#PWR?", "VCC", 0.0, 430.0));
    expected.push(vec!["R3.1".into(), "R4.1".into(), "R5.1".into()]);
    expected.push(vec!["R3.2".into()]); // VCC
    expected.push(vec!["R4.2".into()]);
    expected.push(vec!["R5.2".into()]);
    // --- two wires that only cross ---
    root.wires.push(wire(id("w"), 200.0, 500.0, 300.0, 500.0, false));
    root.wires.push(wire(id("w"), 250.0, 480.0, 250.0, 520.0, false));
    root.parts.push(part(id("p"), "R", "R6", "3k", 200.0, 515.0));
    root.parts.push(part(id("p"), "R", "R7", "3k", 300.0, 515.0));
    root.parts.push(part(id("p"), "R", "R8", "3k", 250.0, 465.0));
    root.parts.push(part(id("p"), "R", "R9", "3k", 250.0, 535.0));
    expected.push(vec!["R6.1".into(), "R7.1".into()]);
    expected.push(vec!["R8.2".into(), "R9.1".into()]);
    for single in ["R6.2", "R7.2", "R8.1", "R9.2"] {
        expected.push(vec![single.into()]);
    }
    // --- the same sheet twice, chained, with a bus between the two instances ---
    let block = |id: String, name: &str, x: f64| Block {
        id,
        x,
        y: 300.0,
        w: 80.0,
        h: 60.0,
        name: name.into(),
        sheet: "s2".into(),
        pins: vec![
            BlockPin { name: "IN".into(), side: Side::Left, pos: 20.0 },
            BlockPin { name: "OUT".into(), side: Side::Right, pos: 20.0 },
            BlockPin { name: "D[0..1]".into(), side: Side::Bottom, pos: 40.0 },
        ],
    };
    let (b1, b2) = (block("b1".into(), "Stage 1", 400.0), block("b2".into(), "Stage 2", 560.0));
    root.wires.push(wire(id("w"), 480.0, 320.0, 560.0, 320.0, false)); // b1.OUT → b2.IN
    root.wires.push(wire(id("w"), 440.0, 360.0, 440.0, 400.0, true));
    root.wires.push(wire(id("w"), 440.0, 400.0, 600.0, 400.0, true));
    root.wires.push(wire(id("w"), 600.0, 400.0, 600.0, 360.0, true));
    root.labels.push(label(id("l"), "D[0..1]", 500.0, 400.0, LabelKind::Local, PortDir::Passive));
    root.labels.push(label(id("l"), "SIG_IN", 400.0, 320.0, LabelKind::Global, PortDir::In));
    root.parts.push(part(id("p"), "R", "R10", "10k", 640.0, 335.0)); // pin 1 on b2.OUT at (640, 320)
    root.blocks.push(b1);
    root.blocks.push(b2);
    expected.push(vec!["RA.1".into(), "RB.2".into()]); // stage 1 OUT → stage 2 IN
    expected.push(vec!["RB.1".into(), "R10.1".into()]); // stage 2 OUT
    expected.push(vec!["R10.2".into()]);

    let mut stage = Sheet::new("s2", "Stage");
    stage.labels.push(label(id("l"), "IN", 0.0, 0.0, LabelKind::Port, PortDir::In));
    stage.labels.push(label(id("l"), "OUT", 60.0, 0.0, LabelKind::Port, PortDir::Out));
    let mut series = part("pa".into(), "R", "RA", "100", 30.0, 0.0);
    series.rot = 90; // lying down: pin 1 at (45, 0) toward OUT, pin 2 at (15, 0) toward IN
    stage.parts.push(series);
    stage.wires.push(wire(id("w"), 0.0, 0.0, 15.0, 0.0, false));
    stage.wires.push(wire(id("w"), 45.0, 0.0, 60.0, 0.0, false));
    stage.labels.push(label(id("l"), "D[0..1]", 0.0, 100.0, LabelKind::Port, PortDir::Bidir));
    stage.wires.push(wire(id("w"), 0.0, 100.0, 80.0, 100.0, true));
    stage.wires.push(wire(id("w"), 40.0, 100.0, 50.0, 90.0, false)); // bus tap
    stage.wires.push(wire(id("w"), 50.0, 90.0, 50.0, 70.0, false));
    stage.labels.push(label(id("l"), "D1", 50.0, 80.0, LabelKind::Local, PortDir::Passive));
    stage.parts.push(part("pc".into(), "R", "RC", "470", 50.0, 55.0)); // pin 2 at (50, 70)
    stage.parts.push(part(id("p"), "GND", "", "GND", 50.0, 40.0)); // on pin 1
    // The global input reaches the first stage only; in the second it comes from stage 1.
    expected.push(vec!["RA.2".into()]); // SIG_IN
    expected.push(vec!["RC.2".into(), "RD.2".into()]); // D1, joined through the bus
    expected.push(vec!["R1.2".into(), "R2.2".into(), "RC.1".into(), "RD.1".into()]); // GND
    project.sheets = vec![root, stage];
    // The second instance has its own reference designators.
    project.instance_refs.insert("/b2".into(), [("pa".to_string(), "RB".to_string()), ("pc".to_string(), "RD".to_string())].into());

    let expected = expected.into_iter().map(|g| g.into_iter().collect()).collect();
    (project, expected)
}

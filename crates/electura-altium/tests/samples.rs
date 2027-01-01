//! Public designs, see `samples.md`. They are not in this repository:
//! `ELECTURA_ALTIUM_SAMPLES=<folder> cargo test --release -p electura-altium --test samples -- --ignored --nocapture`.

mod common;

use common::judge::{align, converted, read, scratch};
use common::pads::{difference, pads};
use electura_altium::{import_library, import_project, File};
use electura_core::board::PlacedPad;
use std::path::{Path, PathBuf};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match e.file_type() {
            Ok(t) if t.is_dir() => walk(&e.path(), out),
            Ok(t) if t.is_file() => out.push(e.path()),
            _ => {}
        }
    }
    out.sort();
}

/// Texts in a font that do not lie where KiCad has them, as seen from the first of them.
fn texts(b: &electura_core::Board, theirs: &[(String, [f64; 2], f64)]) -> Vec<String> {
    let mut pairs = Vec::new();
    for d in &b.drawings {
        let electura_core::Graphic::Text { x, y, text, size, anchor, .. } = &d.shape else { continue };
        let same: Vec<_> = theirs.iter().filter(|t| t.0 == *text).collect();
        let [their] = same[..] else { continue };
        let width = text.chars().count() as f64 * size * 0.93;
        let along = match anchor.as_str() {
            "start" => 0.5,
            "end" => -0.5,
            _ => 0.0,
        } * if d.layer == "silk-bottom" { -1.0 } else { 1.0 };
        pairs.push((text, [x + along * width, *y], width, their));
    }
    println!("    {} texts in a font compared", pairs.len());
    let Some(first) = pairs.first().map(|p| [p.1[0] - p.3 .1[0], p.1[1] - p.3 .1[1]]) else { return Vec::new() };
    let mut off = Vec::new();
    for (text, at, width, (_, place, long)) in pairs {
        if (width - long).abs() > 0.02 || (0..2).any(|i| (at[i] - place[i] - first[i]).abs() > 0.02) {
            off.push(format!("{text}: {at:?} {width:.3}, KiCad {place:?} {long:.3}"));
        }
    }
    off
}

fn samples(endings: &[&str]) -> Vec<PathBuf> {
    let root = std::env::var("ELECTURA_ALTIUM_SAMPLES").expect("set ELECTURA_ALTIUM_SAMPLES to the folder of the designs");
    let mut all = Vec::new();
    walk(Path::new(&root), &mut all);
    all.retain(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| endings.iter().any(|w| e.eq_ignore_ascii_case(w))));
    assert!(!all.is_empty(), "no such files in {root}");
    all
}

fn name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn told(what: &str, list: &[String]) {
    println!("    {what}: {}", list.len());
    list.iter().take(25).for_each(|l| println!("        {}", l.chars().take(260).collect::<String>()));
}

/// Every pad of every board is where KiCad's importer finds it, on the same net.
#[test]
#[ignore = "needs the designs and kicad-cli"]
fn boards_are_as_kicad_reads_them() {
    let dir = scratch("samples");
    let mut bad = Vec::new();
    for path in samples(&["PcbDoc"]) {
        let data = std::fs::read(&path).unwrap();
        println!("{}", name(&path));
        let ours = match import_project(&[File { name: &name(&path), data: &data }], None) {
            Ok(r) => r,
            Err(e) => {
                println!("    not read: {e}");
                if !e.contains("text form") {
                    bad.push(format!("{}: {e}", name(&path)));
                }
                continue;
            }
        };
        told("notes", &ours.warnings);
        let mut theirs = match converted(&path, &dir) {
            Ok(t) => read(&t),
            Err(e) => {
                println!("    KiCad: {}", e.chars().take(300).collect::<String>());
                continue;
            }
        };
        // Pads without a component have a name that each program makes up.
        let free: Vec<&str> = ours.project.board.iter().flat_map(|b| &b.components).filter(|c| c.free).map(|c| c.reference.as_str()).collect();
        let mine: Vec<PlacedPad> = pads(&ours.project).into_iter().filter(|p| !free.contains(&p.reference.as_str())).collect();
        theirs.pads.retain(|p| !p.reference.is_empty() && !free.contains(&p.reference.as_str()));
        align(&mine, &mut theirs.pads);
        // KiCad makes a pad of a via in a component; here it stays a via.
        let b = ours.project.board.as_ref().unwrap();
        let corner = electura_core::geom::points_box(if b.outline.is_empty() { &[[0.0; 2]] } else { &b.outline });
        let all = theirs.pads.len();
        theirs.pads.retain(|p| {
            let same = |v: &electura_core::Via| (v.x - corner[0] - p.x).hypot(v.y - corner[1] - p.y) < 2e-3 && (v.diameter - p.w).abs() < 2e-3 && p.drill.is_some_and(|d| (d - v.drill).abs() < 2e-3) && v.net == p.net;
            p.kind != electura_core::PadKind::Through || !b.vias.iter().any(same)
        });
        let inside = all - theirs.pads.len();
        let diff = difference(&mine, &theirs.pads, 2e-3, true);
        let length: f64 = b.tracks.iter().flat_map(|t| t.pts.windows(2)).map(|w| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1])).sum();
        println!("    {} pads, KiCad {}; {} vias, KiCad {} and {inside} in pads; {length:.1} mm of straight tracks and arcs, KiCad {:.1} without arcs; {} zones, KiCad {}", mine.len(), theirs.pads.len(), b.vias.len(), theirs.vias, theirs.tracks, b.zones.len(), theirs.zones);
        told("different pads", &diff);
        // That board is of an older Altium, which did not keep the sizes of its texts.
        let off = if name(&path).starts_with("NODEMCU") { Vec::new() } else { texts(b, &theirs.boxes) };
        told("texts in a font at another place or of another width", &off);
        bad.extend(off);
        if !diff.is_empty() {
            bad.push(format!("{}: {} pads", name(&path), diff.len()));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The nets of the sheets are those that Altium itself gave to the pads of the board.
#[test]
#[ignore = "needs the designs"]
fn sheets_have_the_nets_of_their_board() {
    let mut bad = Vec::new();
    for path in samples(&["PrjPcb"]) {
        println!("{}", name(&path));
        let dir = path.parent().unwrap();
        let mut all = Vec::new();
        walk(dir, &mut all);
        let data: Vec<(String, Vec<u8>)> = all.iter().filter(|p| !p.components().any(|c| c.as_os_str() == "History")).filter_map(|p| Some((p.strip_prefix(dir).ok()?.to_string_lossy().into_owned(), std::fs::read(p).ok()?))).collect();
        let files: Vec<File> = data.iter().map(|(n, d)| File { name: n, data: d }).collect();
        let res = match import_project(&files, Some(&name(&path))) {
            Ok(r) => r,
            Err(e) => {
                println!("    {e}");
                bad.push(format!("{}: {e}", name(&path)));
                continue;
            }
        };
        told("notes", &res.warnings);
        let p = &res.project;
        println!("    {} sheets, {} symbols, {} footprints, {} layouts", p.sheets.len(), p.symbols.len(), p.footprints.len(), p.layouts.len());
        let Some(b) = data.iter().find(|(n, d)| n.to_lowercase().ends_with(".pcbdoc") && import_project(&[File { name: n, data: d }], None).is_ok()) else { continue };
        if p.board.is_none() {
            continue;
        }
        let alone = import_project(&[File { name: &b.0, data: &b.1 }], None).unwrap();
        let sync = electura_core::board::sync(&mut p.clone(), &|_| None);
        println!("    \"Update board\" would add {:?}, remove {:?}, change {:?}", sync.added, sync.removed, sync.changed);
        let known = |r: &str| p.sheets.is_empty() || electura_core::netlist::netlist(p).components.iter().any(|c| c.reference == r);
        let mut list: std::collections::BTreeMap<String, bool> = Default::default();
        let mut on_sheet = |r: &str| *list.entry(r.to_string()).or_insert_with(|| known(r));
        let mine: Vec<PlacedPad> = pads(p).into_iter().filter(|q| on_sheet(&q.reference)).collect();
        let theirs: Vec<PlacedPad> = pads(&alone.project).into_iter().filter(|q| on_sheet(&q.reference)).collect();
        let diff: Vec<String> = difference(&mine, &theirs, 1e-2, true).into_iter().filter(|d| d.contains("net '")).collect();
        println!("    {} pads", mine.len());
        told("pads on another net than in Altium's board", &diff);
        if !diff.is_empty() {
            bad.push(format!("{}: {} pads", name(&path), diff.len()));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The test files of AltiumSharp have beside them what a script in Altium itself read from them: every
/// pad and every pin is where Altium has it.
#[test]
#[ignore = "needs the designs"]
fn libraries_are_as_altium_says() {
    // Some of these files have a comma before the end of a list.
    let parsed = |p: &Path| -> Option<serde_json::Value> {
        let text = String::from_utf8_lossy(&std::fs::read(p).ok()?).into_owned();
        let mut out = String::new();
        for c in text.chars() {
            if matches!(c, '}' | ']') && out.trim_end().ends_with(',') {
                out.truncate(out.trim_end().len() - 1);
            }
            out.push(c);
        }
        serde_json::from_str(&out).map_err(|e| println!("{} is not valid and not compared: {e}", name(p))).ok()
    };
    let (mut bad, mut pads, mut pins) = (Vec::new(), 0, 0);
    for path in samples(&["SchLib", "PcbLib"]) {
        let Some(truth) = parsed(&path.with_extension("json")) else { continue };
        let file = name(&path);
        let data = std::fs::read(&path).unwrap();
        let (symbols, footprints) = match import_library(&File { name: &file, data: &data }) {
            Ok(l) => (l.symbols, l.footprints),
            Err(e) if e.contains("that Electura can use") => Default::default(),
            Err(e) => panic!("{file}: {e}"),
        };
        let list = |v: &serde_json::Value, kinds: &[&str]| -> Vec<serde_json::Value> {
            v["primitives"].as_array().into_iter().flatten().filter(|p| kinds.iter().any(|k| p["objectType"] == *k)).cloned().collect()
        };
        for t in truth["footprints"].as_array().into_iter().flatten() {
            let mm = |p: &serde_json::Value, k: &str| p[k]["mm"].as_f64().unwrap_or_else(|| panic!("{file}: {k}"));
            let mut want: Vec<String> = Vec::new();
            for p in list(t, &["Pad"]) {
                let hole = mm(&p, "holeSize");
                let side = if p["layer"] == 32 { "bottom" } else if p["layer"] == 1 { "top" } else { "all" };
                want.push(shown(p["name"].as_str().unwrap(), [mm(&p, "x") - 1270.0, 1270.0 - mm(&p, "y")], [mm(&p, "topXSize"), mm(&p, "topYSize")], -p["rotation"].as_f64().unwrap(), hole, side));
            }
            for v in list(t, &["Via"]).iter().filter(|v| v["lowLayer"] == 1 && v["highLayer"] == 32) {
                want.push(shown("", [mm(v, "x") - 1270.0, 1270.0 - mm(v, "y")], [mm(v, "size"); 2], 0.0, mm(v, "holeSize"), "all"));
            }
            let fp = footprints.iter().find(|f| f.name == t["name"].as_str().unwrap());
            let mut have: Vec<String> = fp.iter().flat_map(|f| &f.pads).map(|p| {
                let side = match (p.drill, p.side) { (Some(_), _) => "all", (_, electura_core::BoardSide::Bottom) => "bottom", _ => "top" };
                shown(&p.number, [p.x, p.y], [p.w, p.h], p.rot, p.drill.unwrap_or(0.0), side)
            }).collect();
            want.sort();
            have.sort();
            pads += want.len();
            if want != have {
                bad.push(format!("{file}:\n  Altium {want:#?}\n  here {have:#?}"));
            }
        }
        for t in truth["symbols"].as_array().into_iter().flatten() {
            let show = |n: &str, d: &str, x: f64, y: f64, unit: i64| format!("{d} '{n}' {:.2},{:.2} unit {unit}", x + 0.0, y + 0.0);
            let mut want: Vec<String> = list(t, &["Pin"]).iter().map(|p| {
                let n = |k: &str| p[k].as_f64().unwrap_or_else(|| panic!("{file}: {k}")) / 100_000.0;
                let (dx, dy) = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)][p["orientation"].as_u64().unwrap() as usize % 4];
                show(p["name"].as_str().unwrap(), p["designator"].as_str().unwrap(), n("x") + dx * n("pinLength"), -n("y") - dy * n("pinLength"), p["ownerPartId"].as_i64().unwrap_or(1))
            }).collect();
            let symbol = symbols.iter().find(|s| s.name == t["libReference"].as_str().unwrap());
            let mut have: Vec<String> = symbol.iter().flat_map(|s| &s.pins).map(|p| show(&p.name, &p.number, p.x, p.y, i64::from(p.unit))).collect();
            want.sort();
            have.sort();
            pins += want.len();
            if want != have {
                bad.push(format!("{file}:\n  Altium {want:#?}\n  here {have:#?}"));
            }
        }
    }
    println!("{pads} pads and {pins} pins");
    assert!(bad.is_empty() && pads > 0 && pins > 0, "{}", bad.join("\n"));
}

/// Libraries as KiCad converts them. Names with characters it does not allow are left out.
#[test]
#[ignore = "needs the designs and kicad-cli"]
fn libraries_are_as_kicad_reads_them() {
    let dir = scratch("libraries");
    let mut bad = Vec::new();
    for (n, path) in samples(&["SchLib", "PcbLib"]).into_iter().filter(|p| !p.with_extension("json").is_file()).enumerate() {
        let data = std::fs::read(&path).unwrap();
        let Ok(ours) = import_library(&File { name: &name(&path), data: &data }) else { continue };
        let drawn = ours.footprints.is_empty();
        let out = dir.join(format!("l{n}.{}", if drawn { "kicad_sym" } else { "pretty" }));
        let res = std::process::Command::new(common::judge::cli()).args([if drawn { "sym" } else { "fp" }, "upgrade", "--force", "-o"]).arg(&out).arg(&path).output().unwrap();
        assert!(out.exists(), "{}", String::from_utf8_lossy(&res.stderr));
        let (mut all, mut same, mut other) = (0, 0, Vec::new());
        let mut compare = |name: &str, mut a: Vec<String>, mut b: Vec<String>| {
            a.sort();
            b.sort();
            all += a.len();
            if a == b {
                same += 1;
            } else {
                let only = |x: &[String], y: &[String]| x.iter().filter(|p| !y.contains(p)).take(4).cloned().collect::<Vec<_>>();
                other.push(format!("{name}: {} and {}; only here {:?}, only KiCad {:?}", a.len(), b.len(), only(&a, &b), only(&b, &a)));
            }
        };
        if drawn {
            let text = std::fs::read_to_string(&out).unwrap();
            let theirs = electura_kicad::import_symbol_lib(&text, "x").unwrap();
            let pins = |s: &electura_core::Symbol| s.pins.iter().map(|p| format!("{} {:.1},{:.1} unit {}", p.number, p.x + 0.0, p.y + 0.0, if s.units > 1 { p.unit } else { 1 })).collect::<Vec<_>>();
            for s in &ours.symbols {
                // A part that can be drawn in two ways is two symbols in KiCad; here it is drawn in the first.
                let first = format!("{} (Altium Display 1)", s.name);
                if let Some(t) = theirs.iter().find(|t| t.name == s.name || t.name == first) {
                    compare(&s.name, pins(s), pins(t));
                }
            }
        } else {
            let pads = |f: &electura_core::Footprint| {
                let side = |p: &electura_core::Pad| match (p.drill, p.side) { (Some(_), _) => "all", (_, electura_core::BoardSide::Bottom) => "bottom", _ => "top" };
                f.pads.iter().filter(|p| p.shape != electura_core::PadShape::Polygon && p.kind != electura_core::PadKind::Npth).map(|p| shown(&p.number, [p.x, p.y], [p.w, p.h], p.rot, p.drill.unwrap_or(0.0), side(p))).collect::<Vec<_>>()
            };
            for f in &ours.footprints {
                let Ok(text) = std::fs::read_to_string(out.join(format!("{}.kicad_mod", f.name))) else { continue };
                // Copper of a free form is kept in other ways by the two programs.
                let mut theirs = electura_kicad::import_footprint(&text, "x").unwrap();
                theirs.pads.retain(|p| !f.pads.iter().any(|o| o.shape == electura_core::PadShape::Polygon && o.number == p.number));
                compare(&f.name, pads(f), pads(&theirs));
            }
        }
        println!("{}: {same} the same with {all} pins or pads, of {}", name(&path), ours.symbols.len() + ours.footprints.len());
        told("different", &other);
        bad.extend(other);
    }
    assert!(bad.is_empty(), "{} different", bad.len());
}

/// A pad in words. Turned by half or, with its sides exchanged, by a quarter it is the same.
fn shown(number: &str, at: [f64; 2], size: [f64; 2], turn: f64, hole: f64, side: &str) -> String {
    let round = |v: f64| (v * 200.0).round() / 200.0 + 0.0;
    let (mut size, mut turn) = (size.map(round), turn.rem_euclid(180.0) + 0.0);
    if (turn - 90.0).abs() < 0.01 {
        size.swap(0, 1);
        turn = 0.0;
    }
    format!("{number} at {},{} {}x{} @{turn:.1} hole {} {side}", round(at[0]), round(at[1]), size[0], size[1], round(hole))
}

#[test]
#[ignore = "needs the designs"]
fn libraries_are_read() {
    let mut bad = Vec::new();
    for path in samples(&["SchLib", "PcbLib"]) {
        let data = std::fs::read(&path).unwrap();
        match import_library(&File { name: &name(&path), data: &data }) {
            Ok(l) => {
                println!("{}: {} symbols, {} footprints", name(&path), l.symbols.len(), l.footprints.len());
                l.warnings.iter().for_each(|w| println!("    {}", w.chars().take(260).collect::<String>()));
            }
            // Some of AltiumSharp's test files have only copper lines, which are no footprint.
            Err(e) if e.contains("that Electura can use") => println!("{}: {e}", name(&path)),
            Err(e) => bad.push(format!("{}: {e}", name(&path))),
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

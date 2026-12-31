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
    list.iter().take(8).for_each(|l| println!("        {}", l.chars().take(260).collect::<String>()));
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
        let diff = difference(&mine, &theirs.pads, 2e-3, true);
        let b = ours.project.board.as_ref().unwrap();
        let length: f64 = b.tracks.iter().flat_map(|t| t.pts.windows(2)).map(|w| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1])).sum();
        println!("    {} pads, KiCad {}; {} vias, KiCad {}; {length:.1} mm of straight tracks and arcs, KiCad {:.1} without arcs; {} zones, KiCad {}", mine.len(), theirs.pads.len(), b.vias.len(), theirs.vias, theirs.tracks, b.zones.len(), theirs.zones);
        told("different pads", &diff);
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
            Err(e) => bad.push(format!("{}: {e}", name(&path))),
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

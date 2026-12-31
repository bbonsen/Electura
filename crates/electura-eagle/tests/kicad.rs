//! KiCad as an independent judge: it reads Eagle boards itself. Its nets and the places of its
//! pads are held against ours, for the original files and for the ones Electura writes.
//!
//! ```text
//! ELECTURA_EAGLE_SAMPLES=~/eagle cargo test --release -p electura-eagle --test kicad -- --ignored
//! ```
//!
//! `KICAD_CLI` names the program when it is not in its usual place. While KiCad is open, give it
//! settings of its own with `KICAD_CONFIG_HOME` and `KICAD_DOCUMENTS_HOME`.

mod common;

use common::*;
use electura_core::sexpr::{parse, Sexpr};
use electura_core::Project;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

fn kicad_cli() -> PathBuf {
    let usual = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";
    std::env::var("KICAD_CLI").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(if Path::new(usual).exists() { usual } else { "kicad-cli" }))
}

/// A pad of KiCad: component, pad, net, place.
type Pad = (String, String, String, [f64; 2]);

/// Let KiCad read an Eagle board, and read what it makes of it.
fn pads_of_kicad(folder: &Path, name: &str, brd: &str) -> Vec<Pad> {
    let (from, to) = (folder.join(format!("{name}.brd")), folder.join(format!("{name}.kicad_pcb")));
    std::fs::write(&from, brd).unwrap();
    let run = Command::new(kicad_cli()).args(["pcb", "import", "--format", "eagle", "-o"]).arg(&to).arg(&from).output().expect("kicad-cli runs");
    let text = std::fs::read_to_string(&to).unwrap_or_else(|_| panic!("KiCad did not read {name}: {}", String::from_utf8_lossy(&run.stderr)));
    let board = parse(&text).unwrap();
    let number = |s: &Sexpr, i: usize| s.arg_f64(i).unwrap_or(0.0);
    let mut out = Vec::new();
    for f in board.children("footprint") {
        let at = f.child("at").unwrap();
        let (x, y, turn) = (number(at, 0), number(at, 1), number(at, 2).to_radians());
        let reference = f.children("property").find(|p| p.arg_text(0) == Some("Reference")).and_then(|p| p.arg_text(1)).unwrap_or("").to_string();
        for p in f.children("pad") {
            let at = p.child("at").unwrap();
            let (px, py) = (number(at, 0), number(at, 1));
            let (s, c) = turn.sin_cos();
            // KiCad turns counter-clockwise with y down.
            let place = [x + px * c + py * s, y - px * s + py * c];
            let net = p.child("net").and_then(|n| n.arg_text(1).or(n.arg_text(0))).unwrap_or("").to_string();
            out.push((reference.clone(), p.arg_text(0).unwrap_or("").to_string(), net, place));
        }
    }
    out
}

/// What KiCad and Electura do not agree on.
fn compare(kicad: &[Pad], p: &Project) -> Vec<String> {
    let mut out = Vec::new();
    // Nets as groups of pads: KiCad changes some names.
    let mut theirs: BTreeMap<&str, BTreeSet<(String, String)>> = BTreeMap::new();
    for (r, pad, net, _) in kicad.iter().filter(|k| !k.2.is_empty() && !k.1.is_empty()) {
        theirs.entry(net).or_default().insert((r.clone(), pad.clone()));
    }
    let mut ours: BTreeMap<&str, BTreeSet<(String, String)>> = BTreeMap::new();
    // KiCad puts a 0 behind a reference without a number.
    let named = |r: &str| if r.ends_with(|c: char| c.is_ascii_digit()) { r.to_string() } else { format!("{r}0") };
    let pads: BTreeMap<(String, String), _> = project_pads(p).into_iter().map(|((r, n), at)| ((named(&r), n), at)).collect();
    let nets = project_nets(p);
    for (net, list) in &nets {
        // Only pads that are on the board.
        ours.insert(net, list.iter().map(|(r, n)| (named(r), n.clone())).filter(|k| pads.contains_key(k)).collect());
    }
    let several = |l: BTreeMap<&str, BTreeSet<(String, String)>>| l.into_values().filter(|n| n.len() > 1).collect::<BTreeSet<_>>();
    let (theirs, ours) = (several(theirs), several(ours));
    out.extend(theirs.difference(&ours).map(|n| format!("only KiCad has the net {n:?}")));
    out.extend(ours.difference(&theirs).map(|n| format!("only Electura has the net {n:?}")));
    // Places, but for where the board is on the page.
    let mut placed: BTreeMap<(String, String), Vec<[f64; 2]>> = BTreeMap::new();
    for (r, pad, _, at) in kicad.iter().filter(|k| !k.1.is_empty()) {
        placed.entry((r.clone(), pad.clone())).or_default().push(*at);
    }
    let mut shift: Option<[f64; 2]> = None;
    let mut found = 0;
    for (key, at) in &pads {
        let Some(theirs) = placed.get(key).filter(|t| t.len() == 1 && at.len() == 1) else { continue };
        let d = [theirs[0][0] - at[0][0], theirs[0][1] - at[0][1]];
        let s = *shift.get_or_insert(d);
        found += 1;
        // KiCad writes six decimals, and turns pads itself.
        if (d[0] - s[0]).hypot(d[1] - s[1]) > 2e-3 {
            out.push(format!("{} pad {} is {:.4} mm off", key.0, key.1, (d[0] - s[0]).hypot(d[1] - s[1])));
        }
    }
    println!("  {} nets and {found} of {} pads held against KiCad", ours.len(), pads.len());
    if found * 10 < pads.len() * 9 {
        out.push(format!("only {found} of {} pads found in KiCad's board", pads.len()));
    }
    out
}

/// The sizes of the vias and of the pads with one hole: `via 0.60/0.30`, and how many there are.
fn sizes_of_kicad(folder: &Path, name: &str) -> BTreeMap<String, usize> {
    let board = parse(&std::fs::read_to_string(folder.join(format!("{name}.kicad_pcb"))).unwrap()).unwrap();
    let mut out = BTreeMap::new();
    for v in board.children("via") {
        *out.entry(format!("via {:.2}/{:.2}", v.child_f64("size").unwrap(), v.child_f64("drill").unwrap())).or_default() += 1;
    }
    for p in board.children("footprint").flat_map(|f| f.children("pad")).filter(|p| p.arg_text(1) == Some("thru_hole")) {
        let size = p.child("size").unwrap();
        let least = size.arg_f64(0).unwrap().min(size.arg_f64(1).unwrap());
        *out.entry(format!("pad {least:.2}/{:.2}", p.child_f64("drill").unwrap_or(0.0))).or_default() += 1;
    }
    out
}

fn our_sizes(p: &Project) -> BTreeMap<String, usize> {
    let board = p.board.as_ref().unwrap();
    let mut out = BTreeMap::new();
    for v in &board.vias {
        *out.entry(format!("via {:.2}/{:.2}", v.diameter, v.drill)).or_default() += 1;
    }
    for pad in board.components.iter().flat_map(|c| &p.footprints[&c.footprint].pads).filter(|p| p.kind == electura_core::PadKind::Through) {
        *out.entry(format!("pad {:.2}/{:.2}", pad.w.min(pad.h), pad.drill.unwrap_or(0.0))).or_default() += 1;
    }
    out
}

fn check(name: &str, brd: &str, p: &Project) -> Vec<String> {
    let folder = std::env::temp_dir().join(format!("electura-eagle-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // KiCad only sees the board, and Eagle's two files do not always agree.
    let alone = electura_eagle::import_project(None, Some(brd), name).unwrap().project;
    let mut wrong: Vec<String> = compare(&pads_of_kicad(&folder, "original", brd), &alone).into_iter().map(|w| format!("{name}: {w}")).collect();
    let written = electura_eagle::export_project(p, &|_| None).files;
    wrong.extend(compare(&pads_of_kicad(&folder, "written", &written[1].1), p).into_iter().map(|w| format!("{name}, as written: {w}")));
    // Where a file gives a diameter that is too small for the ring of its rules, Eagle takes the ring
    // it calculates, and KiCad the smallest that is allowed. In our files there is no such size.
    for file in ["original", "written"] {
        let (theirs, ours) = (sizes_of_kicad(&folder, file), our_sizes(p));
        let differ: Vec<String> = theirs.keys().chain(ours.keys()).collect::<BTreeSet<_>>().into_iter().filter(|k| theirs.get(*k) != ours.get(*k)).map(|k| format!("{k}: KiCad {:?}, Electura {:?}", theirs.get(k), ours.get(k))).collect();
        println!("  {file}: {} sizes of vias and pads, {} differ {differ:?}", ours.len(), differ.len());
        wrong.extend(differ.into_iter().filter(|_| file == "written").map(|d| format!("{name}, as written: {d}")));
    }
    std::fs::remove_dir_all(&folder).unwrap();
    wrong
}

#[test]
#[ignore = "needs KiCad"]
fn kicad_reads_the_test_design_the_same() {
    let (s, b) = (include_str!("fixtures/module.sch"), include_str!("fixtures/module.brd"));
    let p = electura_eagle::import_project(Some(s), Some(b), "module").unwrap().project;
    assert_eq!(check("module", b, &p), Vec::<String>::new());
}

#[test]
#[ignore = "needs KiCad and a folder with Eagle designs"]
fn kicad_reads_real_designs_the_same() {
    let folder = std::env::var("ELECTURA_EAGLE_SAMPLES").expect("ELECTURA_EAGLE_SAMPLES names the folder with the designs");
    let mut wrong = Vec::new();
    for sch in std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "sch")) {
        let name = sch.file_stem().unwrap().to_string_lossy().to_string();
        let (s, b) = (std::fs::read_to_string(&sch).unwrap(), std::fs::read_to_string(sch.with_extension("brd")).unwrap());
        let p = electura_eagle::import_project(Some(&s), Some(&b), &name).unwrap().project;
        println!("{name}");
        wrong.extend(check(&name, &b, &p));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

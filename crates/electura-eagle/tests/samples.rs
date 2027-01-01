//! Real designs, which are not in the repository: they carry copies of Eagle's own libraries.
//! `ELECTURA_EAGLE_SAMPLES` names a folder with them; `tests/samples.md` says where they are from.
//!
//! ```text
//! ELECTURA_EAGLE_SAMPLES=~/eagle cargo test --release -p electura-eagle --test samples -- --ignored
//! ```

mod common;

use common::*;
use std::path::PathBuf;

/// The names of the designs, and the folder.
fn designs() -> Vec<PathBuf> {
    let folder = std::env::var("ELECTURA_EAGLE_SAMPLES").expect("ELECTURA_EAGLE_SAMPLES names the folder with the designs");
    let mut out: Vec<PathBuf> = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "sch")).collect();
    out.sort();
    assert!(!out.is_empty(), "there is no .sch file in the folder");
    out
}

#[test]
#[ignore = "needs a folder with Eagle designs"]
fn every_net_and_every_pad_is_as_the_files_say() {
    let mut wrong = Vec::new();
    for sch in designs() {
        let name = sch.file_stem().unwrap().to_string_lossy().to_string();
        let (s, b) = (std::fs::read_to_string(&sch).unwrap(), std::fs::read_to_string(sch.with_extension("brd")).unwrap());
        let start = std::time::Instant::now();
        let r = electura_eagle::import_project(Some(&s), Some(&b), &name).unwrap();
        let took = start.elapsed();
        let (stated, on_board) = (schematic_nets(&s), board_nets(&b));
        let mut bad = differences(&stated, &r.project);
        let board = r.project.board.as_ref().unwrap();
        println!(
            "\n{name}: {} sheets, {} nets, {} components, {} tracks, {} vias, {} zones, {} drawings, outline {} in {took:?}",
            r.project.sheets.len(), stated.len(), board.components.len(), board.tracks.len(), board.vias.len(), board.zones.len(), board.drawings.len(), board.outline.len()
        );
        r.warnings.iter().for_each(|w| println!("  - {w}"));
        // The board as well, where Eagle's two files agree with each other.
        let differ: Vec<_> = on_board.iter().filter(|(n, pads)| stated.get(*n) != Some(pads)).map(|(n, _)| n.clone()).collect();
        println!("  nets that differ between the files: {}", differ.len());
        bad.extend(differences(&on_board, &r.project).into_iter().filter(|_| differ.is_empty()));
        match pads_apart(&b, &r.project) {
            Ok(d) if d < 1e-4 => {}
            other => bad.push(format!("pads: {other:?}")),
        }
        wrong.extend(bad.into_iter().map(|w| format!("{name}: {w}")));
        let _ = side(board.components[0].side);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Out to Eagle and in again, twice: the same project.
#[test]
#[ignore = "needs a folder with Eagle designs"]
fn every_design_comes_back_the_same() {
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let runs: Vec<_> = designs().into_iter().map(|sch| scope.spawn(move || there_and_back(&sch))).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn there_and_back(sch: &std::path::Path) -> Vec<String> {
    let name = sch.file_stem().unwrap().to_string_lossy().to_string();
    let (s, b) = (std::fs::read_to_string(sch).unwrap(), std::fs::read_to_string(sch.with_extension("brd")).unwrap());
    let first = electura_eagle::import_project(Some(&s), Some(&b), &name).unwrap();
    let start = std::time::Instant::now();
    let out = electura_eagle::export_project(&first.project, &|_| None);
    let took = start.elapsed();
    if let Ok(folder) = std::env::var("ELECTURA_EAGLE_OUT") {
        out.files.iter().for_each(|(n, t)| std::fs::write(PathBuf::from(&folder).join(n), t).unwrap());
    }
    let back = electura_eagle::import_project(Some(&out.files[0].1), Some(&out.files[1].1), &name).unwrap();
    let mut said = vec![format!("\n{name}: written in {took:?}")];
    said.extend(out.warnings.iter().map(|w| format!("  - {w}")));
    said.extend(back.warnings.iter().map(|w| format!("  back: {w}")));
    println!("{}", said.join("\n"));
    let mut bad = changes(&first.project, &back.project);
    // The files written are right by themselves too.
    let (stated, on_board) = (schematic_nets(&out.files[0].1), board_nets(&out.files[1].1));
    bad.extend(differences(&stated, &first.project).into_iter().map(|d| format!("written schematic: {d}")));
    bad.extend(differences(&on_board, &first.project).into_iter().map(|d| format!("written board: {d}")));
    if stated != on_board {
        let of = |n: &Nets, o: &Nets| n.iter().filter(|(k, v)| o.get(*k) != Some(v)).take(5).map(|(k, v)| format!("{k}: {v:?} / {:?}", o.get(k))).collect::<Vec<_>>();
        bad.extend(of(&stated, &on_board).into_iter().chain(of(&on_board, &stated)).map(|d| format!("the two files differ: {d}")));
    }
    // And once more: nothing moves a little each time.
    let again = electura_eagle::export_project(&back.project, &|_| None);
    let third = electura_eagle::import_project(Some(&again.files[0].1), Some(&again.files[1].1), &name).unwrap();
    bad.extend(changes(&back.project, &third.project).into_iter().map(|c| format!("the second time: {c}")));
    bad.into_iter().map(|w| format!("{name}: {w}")).collect()
}

/// The libraries in the folder, and each once more after a way through a file of ours.
#[test]
#[ignore = "needs a folder with Eagle libraries"]
fn libraries_come_back_the_same() {
    let folder = std::env::var("ELECTURA_EAGLE_SAMPLES").expect("ELECTURA_EAGLE_SAMPLES names the folder");
    for lbr in std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "lbr")) {
        let l = electura_eagle::import_library(&std::fs::read_to_string(&lbr).unwrap(), "x").unwrap();
        println!("{}: {} symbols, {} footprints, {:#?}", lbr.display(), l.symbols.len(), l.footprints.len(), l.warnings);
        assert!(!l.symbols.is_empty() && !l.footprints.is_empty());
        let (text, notes) = electura_eagle::export_library(&l.symbols, &l.footprints);
        let back = electura_eagle::import_library(&text, "x").unwrap();
        assert_eq!(notes, Vec::<String>::new());
        assert_eq!(l.symbols, back.symbols);
        assert_eq!(l.footprints.iter().map(|f| (&f.id, &f.pads, &f.graphics)).collect::<Vec<_>>(), back.footprints.iter().map(|f| (&f.id, &f.pads, &f.graphics)).collect::<Vec<_>>());
    }
}

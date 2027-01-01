//! The index of libraries says what reading them in full says.

use electura_kicad::index::{excerpt, footprint, join, symbols, FootprintRow, SymbolRow};
use electura_kicad::{import_footprint, import_symbol_lib};
use std::path::{Path, PathBuf};
use std::time::Instant;

const LIBRARY: &str = r#"(kicad_symbol_lib (version 20231120) (generator "x")
  (symbol "AMP (dual)" (property "Reference" "U" (at 0 0 0)) (property "Value" "AMP (dual)" (at 0 0 0))
    (property "Footprint" "Package_SO:SO-8" (at 0 0 0)) (property "Description" "Says \"hello\", 100 µV\\" (at 0 0 0)) (property "ki_keywords" "op amp" (at 0 0 0))
    (symbol "AMP (dual)_0_1" (rectangle (start 0 0) (end 1 1)))
    (symbol "AMP (dual)_1_1" (pin input line (at 0 0 0) (length 1) (name "A" (effects (font (size 1 1)))) (number "1" (effects))) (pin output line (at 0 0 0) (length 1) (name "B") (number "2")))
    (symbol "AMP (dual)_1_2" (pin input line (at 0 0 0) (length 1) (name "A") (number "1")))
    (symbol "AMP (dual)_2_1" (pin input line (at 0 0 0) (length 1) (name "A") (number "3"))))
  (symbol "AMP2" (extends "AMP (dual)") (property "Value" "AMP-II" (at 0 0 0)) (property "Footprint" "" (at 0 0 0)))
  (symbol "AMP3" (extends "AMP2") (property "Value" "AMP3" (at 0 0 0)) (property "Description" "Third" (at 0 0 0)))
  (symbol "FLAG" (power) (symbol "FLAG_1_1" (pin power_out line (at 0 0 0) (length 0) (name "") (number "1"))))
  (symbol "+5V" (power) (property "Value" "+5V" (at 0 0 0)) (symbol "+5V_1_1" (pin power_in line (at 0 0 0) (length 0) (name "") (number "1")))))"#;

#[allow(clippy::too_many_arguments)] // One for each column.
fn row(name: &str, about: &str, keywords: &str, footprint: &str, pins: u32, units: u32, power: u8, value: &str) -> SymbolRow {
    SymbolRow(name.into(), about.into(), keywords.into(), footprint.into(), pins, units, power, value.into())
}

#[test]
fn symbols_and_what_they_inherit() {
    assert_eq!(symbols(LIBRARY).unwrap(), [
        row("AMP (dual)", "Says \"hello\", 100 µV\\", "op amp", "Package_SO:SO-8", 3, 2, 0, ""),
        row("AMP2", "Says \"hello\", 100 µV\\", "op amp", "", 3, 2, 0, "AMP-II"),
        row("AMP3", "Third", "op amp", "", 3, 2, 0, ""),
        row("FLAG", "", "", "", 1, 1, 0, ""),
        row("+5V", "", "", "", 1, 1, 1, ""),
    ]);
}

#[test]
fn one_symbol_is_cut_out_with_its_parents() {
    let small = excerpt(LIBRARY, "AMP3").unwrap();
    assert!(!small.contains("+5V"));
    let all = import_symbol_lib(LIBRARY, "L").unwrap();
    let one = import_symbol_lib(&small, "L").unwrap();
    for name in ["AMP (dual)", "AMP3"] {
        let of = |list: &[electura_core::Symbol]| serde_json::to_value(list.iter().find(|s| s.name == name)).unwrap();
        assert_eq!(of(&one), of(&all));
        assert!(!of(&one).is_null());
    }
    assert!(excerpt(LIBRARY, "AMP4").unwrap_err().contains("AMP4"));
    let round = r#"(kicad_symbol_lib (symbol "A" (extends "B")) (symbol "B" (extends "A")))"#;
    assert!(excerpt(round, "A").unwrap_err().contains("itself"));
    assert_eq!(symbols(round).unwrap().len(), 2, "and the index comes to an end");
}

#[test]
fn a_library_in_many_files() {
    let files: Vec<String> = ["AMP (dual)", "+5V"].iter().map(|n| excerpt(LIBRARY, n).unwrap()).collect();
    let whole = join(files.iter().map(String::as_str)).unwrap();
    assert_eq!(symbols(&whole).unwrap().iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["AMP (dual)", "+5V"]);
    assert!(join(["nothing"]).is_err());
}

#[test]
fn footprints() {
    let text = r#"(footprint "inside" (descr "Two pads") (tags "a b") (pad "1" smd rect (at 0 0)) (pad "1" smd rect (at 1 0)) (pad "" np_thru_hole circle) (pad A1 smd rect))"#;
    assert_eq!(footprint("outside", text).unwrap(), FootprintRow("outside".into(), "Two pads".into(), "a b".into(), 2));
}

/// Files that are cut off, no library at all, or made to do harm end in an error and nothing else.
#[test]
fn damaged_files() {
    for cut in 0..LIBRARY.len() {
        if LIBRARY.is_char_boundary(cut) {
            assert!(symbols(&LIBRARY[..cut]).is_err(), "cut at {cut}");
        }
    }
    let deep = format!("(kicad_symbol_lib {}", "(a ".repeat(1_000_000));
    assert!(symbols(&deep).unwrap_err().contains("deep"));
    assert!(import_symbol_lib(&deep, "L").unwrap_err().contains("deep"));
    for bad in ["", "x", ")", "(footprint)", "(kicad_symbol_lib (symbol))", "(kicad_symbol_lib (symbol \"a\\", "(kicad_symbol_lib \u{1}"] {
        assert!(symbols(bad).is_err(), "{bad}");
    }
    assert!(footprint("a", "(footprint \"x\" (descr").is_err());
}

fn share() -> PathBuf {
    std::env::var("KICAD_SHARE").unwrap_or_else(|_| "/Applications/KiCad/KiCad.app/Contents/SharedSupport".into()).into()
}
fn files(dir: &Path, ending: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == ending)).collect();
    out.sort();
    out
}
fn stem(path: &Path) -> String {
    path.file_stem().unwrap().to_string_lossy().into_owned()
}

/// Every symbol of KiCad's libraries, against the import that builds a whole tree.
#[test]
#[ignore = "needs KiCad"]
fn all_symbols_of_kicad() {
    let (mut count, mut index_ms) = (0, 0.0);
    for path in files(&share().join("symbols"), "kicad_sym") {
        let text = std::fs::read_to_string(&path).unwrap();
        let start = Instant::now();
        let rows = symbols(&text).unwrap();
        index_ms += start.elapsed().as_secs_f64() * 1e3;
        // Further body styles are symbols of their own after a full import.
        let full = import_symbol_lib(&text, "L").unwrap();
        let full: Vec<_> = full.iter().filter(|s| !(s.id.ends_with("/2") && s.name.ends_with(')'))).collect();
        assert_eq!(rows.len(), full.len(), "{}", path.display());
        for (r, s) in rows.iter().zip(full) {
            let prop = |k: &str| s.props.get(k).cloned().unwrap_or_default();
            assert_eq!((&r.0, r.4 as usize, r.5, r.6 == 1), (&s.name, s.pins.len(), s.units.max(1), s.power), "{}: {}", path.display(), s.name);
            assert_eq!(r.3, prop("footprint"), "{}", s.name);
        }
        count += rows.len();
    }
    println!("{count} symbols, indexed in {index_ms:.0} ms");
    assert!(count > 20_000);
}

#[test]
#[ignore = "needs KiCad"]
fn all_footprints_of_kicad() {
    let (mut count, mut index_ms) = (0, 0.0);
    for folder in files(&share().join("footprints"), "pretty") {
        for path in files(&folder, "kicad_mod") {
            let text = std::fs::read_to_string(&path).unwrap();
            let start = Instant::now();
            let row = footprint(&stem(&path), &text).unwrap();
            index_ms += start.elapsed().as_secs_f64() * 1e3;
            count += 1;
            if count % 10 == 0 {
                let full = import_footprint(&text, "L").unwrap();
                let mut numbers: Vec<&str> = full.pads.iter().map(|p| p.number.as_str()).filter(|n| !n.is_empty()).collect();
                numbers.sort_unstable();
                numbers.dedup();
                assert_eq!(row.3 as usize, numbers.len(), "{}", path.display());
            }
        }
    }
    println!("{count} footprints, indexed in {index_ms:.0} ms");
    assert!(count > 10_000);
}

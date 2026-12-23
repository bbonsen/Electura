//! Manual verification against real API responses. Not run by default: the responses are not
//! part of the repository (see the crate README).
//!
//! ```sh
//! EASYEDA_RAW_DIR=/path/to/responses EASYEDA_OUT_DIR=/path/to/out \
//!     cargo test -p electura-easyeda --test real_parts -- --ignored --nocapture
//! ```
//!
//! `EASYEDA_RAW_DIR` holds one `C<number>.json` per part, as returned by the component endpoint.
//! The test converts each, checks the invariants below, prints a summary table and writes
//! `<id>.symbol.svg` / `<id>.footprint.svg` plus the converted JSON to `EASYEDA_OUT_DIR`.

mod common;

use electura_core::Graphic;
use electura_easyeda::convert_component;
use std::collections::BTreeSet;
use std::path::PathBuf;

fn finite(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Null => false, // serde_json writes NaN and infinity as null
        serde_json::Value::Array(a) => a.iter().all(finite),
        serde_json::Value::Object(o) => o.values().all(finite),
        _ => true,
    }
}

#[test]
#[ignore = "needs EASYEDA_RAW_DIR with downloaded component responses"]
fn convert_real_parts() {
    let raw = PathBuf::from(std::env::var("EASYEDA_RAW_DIR").expect("set EASYEDA_RAW_DIR"));
    let out = std::env::var("EASYEDA_OUT_DIR").ok().map(PathBuf::from);
    if let Some(o) = &out {
        std::fs::create_dir_all(o).unwrap();
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&raw)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|e| e == "json").unwrap_or(false) && p.file_name().unwrap().to_string_lossy().starts_with('C'))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no C*.json files in {}", raw.display());

    println!("| part | name | prefix | units | pins | pads | pad numbers | pins without pad | pads without pin | off-grid pins | symbol bbox | footprint bbox (mm) | warnings |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    let mut failures = Vec::new();
    for f in files {
        let stem = f.file_stem().unwrap().to_string_lossy().to_string();
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
        let imp = match convert_component(&json) {
            Ok(i) => i,
            Err(e) => {
                failures.push(format!("{stem}: {e}"));
                continue;
            }
        };
        let sym = &imp.symbol;
        let fp = imp.footprint.as_ref();

        // No NaN or infinity anywhere.
        let as_json = serde_json::to_value(&imp).unwrap();
        let fp_ok = fp.is_none() || (finite(&as_json["footprint"]["pads"]) && finite(&as_json["footprint"]["graphics"]));
        if !finite(&as_json["symbol"]["pins"]) || !finite(&as_json["symbol"]["graphics"]) || !fp_ok {
            failures.push(format!("{stem}: non-finite number in the output"));
        }
        let off_grid = sym.pins.iter().filter(|p| p.x.rem_euclid(10.0) != 0.0 || p.y.rem_euclid(10.0) != 0.0).count();
        let pin_numbers: BTreeSet<&str> = sym.pins.iter().map(|p| p.number.as_str()).collect();
        let pad_numbers: BTreeSet<&str> = fp.map(|f| f.pads.iter().map(|p| p.number.as_str()).filter(|n| !n.is_empty()).collect()).unwrap_or_default();
        let no_pad: Vec<&str> = pin_numbers.difference(&pad_numbers).copied().collect();
        let no_pin: Vec<&str> = pad_numbers.difference(&pin_numbers).copied().collect();

        let mut sbb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for u in 1..=sym.units.max(1) {
            let b = common::symbol_bbox(sym, if sym.units <= 1 { 0 } else { u });
            sbb = [sbb[0].min(b[0]), sbb[1].min(b[1]), sbb[2].max(b[2]), sbb[3].max(b[3])];
        }
        if !(sbb[0] <= 0.0 && sbb[2] >= 0.0 && sbb[1] <= 0.0 && sbb[3] >= 0.0) {
            failures.push(format!("{stem}: the symbol does not surround the origin: {sbb:?}"));
        }
        if sbb[2] - sbb[0] > 1000.0 || sbb[3] - sbb[1] > 1000.0 {
            failures.push(format!("{stem}: implausible symbol size {sbb:?}"));
        }
        let fbb = fp.map(common::footprint_bbox);
        if let Some(b) = fbb {
            if !(b[0] < 0.0 && b[2] > 0.0 && b[1] < 0.0 && b[3] > 0.0) || b[2] - b[0] > 100.0 || b[3] - b[1] > 100.0 {
                failures.push(format!("{stem}: implausible footprint extent {b:?}"));
            }
        }
        for g in &sym.graphics {
            if let Graphic::Arc { a1, a2, r, .. } = g {
                if !(*a1 >= 0.0 && *a1 < 360.0 && *a2 > *a1 && *a2 <= *a1 + 360.0 && *r > 0.0) {
                    failures.push(format!("{stem}: arc angles out of range: {a1} {a2}"));
                }
            }
        }

        println!(
            "| {stem} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {:.0},{:.0}..{:.0},{:.0} | {} | {} |",
            sym.name,
            sym.prefix,
            sym.units,
            sym.pins.len(),
            fp.map(|f| f.pads.len()).unwrap_or(0),
            pad_numbers.len(),
            if no_pad.is_empty() { "-".to_string() } else { no_pad.join(" ") },
            if no_pin.is_empty() { "-".to_string() } else { no_pin.join(" ") },
            off_grid,
            sbb[0],
            sbb[1],
            sbb[2],
            sbb[3],
            fbb.map(|b| format!("{:.2},{:.2}..{:.2},{:.2}", b[0], b[1], b[2], b[3])).unwrap_or_else(|| "-".into()),
            imp.warnings.len(),
        );
        for w in &imp.warnings {
            println!("|  | warning: {w} |");
        }

        if let Some(o) = &out {
            std::fs::write(o.join(format!("{stem}.symbol.svg")), common::symbol_svg(sym)).unwrap();
            if let Some(fp) = fp {
                std::fs::write(o.join(format!("{stem}.footprint.svg")), common::footprint_svg(fp)).unwrap();
            }
            std::fs::write(o.join(format!("{stem}.json")), serde_json::to_string_pretty(&imp).unwrap()).unwrap();
        }
    }
    assert!(failures.is_empty(), "failures:\n{}", failures.join("\n"));
}

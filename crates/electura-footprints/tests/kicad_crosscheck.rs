//! Cross-check of the generated footprints against the KiCad footprint library.
//!
//! Needs a KiCad installation, so the tests are ignored by default:
//!
//! ```text
//! cargo test -p electura-footprints --test kicad_crosscheck -- --ignored --nocapture
//! ```
//!
//! The footprint directory (the one holding the `*.pretty` folders) is taken from the
//! environment variable `KICAD_FOOTPRINT_DIR`, by default that of the macOS application.
//!
//! Compared per pad: the set of pad numbers, pad kind (SMD, through-hole, non-plated), centre
//! (0.02 mm), size (0.05 mm), drill (0.02 mm), slot length and copper side. Differences that are accepted
//! are listed in [`ACCEPTED`] with their reason; anything else fails the test.

use electura_core::{BoardSide, Footprint, Pad, PadKind};
use electura_footprints::{catalog, generate};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

const CENTRE: f64 = 0.02;
const SIZE: f64 = 0.05;
const DRILL: f64 = 0.02;

fn kicad_dir() -> PathBuf {
    std::env::var_os("KICAD_FOOTPRINT_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/Applications/KiCad/KiCad.app/Contents/SharedSupport/footprints"))
}

/// The KiCad footprint `Library:Name`, if the library has one of that name.
fn kicad(id: &str) -> Option<Footprint> {
    let (lib, name) = id.split_once(':')?;
    let text = std::fs::read_to_string(kicad_dir().join(format!("{lib}.pretty")).join(format!("{name}.kicad_mod"))).ok()?;
    Some(electura_kicad::import_footprint(&text, lib).unwrap_or_else(|e| panic!("{id}: {e}")))
}

/// Pad size along x and y on the board, whatever the pad's own rotation.
fn extent(p: &Pad) -> (f64, f64) {
    if ((p.rot / 90.0).round() as i64).rem_euclid(2) == 1 {
        (p.h, p.w)
    } else {
        (p.w, p.h)
    }
}

/// One accepted class of difference: a test on the footprint name, tolerances that replace the
/// defaults for it, whether additional KiCad pads with a number we also have are accepted,
/// and why.
struct Accepted {
    applies: fn(&str) -> bool,
    centre: f64,
    size: f64,
    drill: f64,
    extra_pads: bool,
    /// Pads of ours with the same number are compared as one pad, their bounding rectangle.
    joined: bool,
    reason: &'static str,
}

const ACCEPTED: &[Accepted] = &[
    Accepted {
        applies: |n| n.starts_with("ESP32-"),
        centre: CENTRE,
        size: SIZE,
        drill: DRILL,
        extra_pads: true,
        joined: false,
        reason: "KiCad splits the module's ground pad into paste windows and adds thermal vias (same pad number); one solid ground pad here",
    },
    Accepted {
        applies: |n| n == "Relay_SPDT_SANYOU_SRD_Series_Form_C",
        centre: 0.08,
        size: SIZE,
        drill: DRILL,
        extra_pads: false,
        joined: false,
        reason: "KiCad's pads are up to 0.07 mm off the datasheet grid (coil 2.0/±6.0 mm, contacts 14.2/±6.0 mm); the datasheet positions are used",
    },
    Accepted {
        applies: |n| n == "SOT-23-8",
        centre: CENTRE,
        size: 0.11,
        drill: DRILL,
        extra_pads: false,
        joined: false,
        reason: "KiCad's 0.5 mm wide pads at 0.65 mm pitch leave a 0.15 mm gap; 0.4 mm wide pads here (the width KiCad uses for 0.65 mm pitch TSSOP)",
    },
    Accepted {
        applies: |n| n == "SOT-89-3",
        centre: CENTRE,
        size: SIZE,
        drill: DRILL,
        extra_pads: false,
        joined: true,
        reason: "KiCad's pad 2 is a custom shape (lead and tab land), which the importer reads as its bounding rectangle; here it is two rectangular pads numbered 2, compared by their bounding rectangle",
    },
];

/// Compares a generated footprint with KiCad's. Returns the differences beyond the default
/// tolerances, and of those the ones not covered by `accepted`.
fn compare(ours: &Footprint, theirs: &Footprint, accepted: Option<&Accepted>) -> (Vec<String>, Vec<String>) {
    let mut all = Vec::new();
    let mut open = Vec::new();
    let our_numbers: BTreeSet<&str> = ours.pads.iter().map(|p| p.number.as_str()).collect();
    let their_numbers: BTreeSet<&str> = theirs.pads.iter().map(|p| p.number.as_str()).collect();
    if our_numbers != their_numbers {
        let d = format!("pad numbers differ: ours {:?}, KiCad {:?}", our_numbers.difference(&their_numbers).collect::<Vec<_>>(), their_numbers.difference(&our_numbers).collect::<Vec<_>>());
        all.push(d.clone());
        open.push(d);
    }
    let (centre, size, drill) = accepted.map(|a| (a.centre, a.size, a.drill)).unwrap_or((CENTRE, SIZE, DRILL));
    let mut used = vec![false; theirs.pads.len()];
    let mut our_pads = ours.pads.clone();
    if accepted.is_some_and(|a| a.joined) {
        let mut merged: Vec<Pad> = Vec::new();
        for p in our_pads {
            match merged.iter_mut().find(|m| m.number == p.number) {
                Some(m) => {
                    let (x0, x1) = ((m.x - m.w / 2.0).min(p.x - p.w / 2.0), (m.x + m.w / 2.0).max(p.x + p.w / 2.0));
                    let (y0, y1) = ((m.y - m.h / 2.0).min(p.y - p.h / 2.0), (m.y + m.h / 2.0).max(p.y + p.h / 2.0));
                    (m.x, m.y, m.w, m.h) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, x1 - x0, y1 - y0);
                    all.push(format!("pad {} is two joined pads here", p.number));
                }
                None => merged.push(p),
            }
        }
        our_pads = merged;
    }
    for p in &our_pads {
        // The nearest unused KiCad pad of the same number and kind; of several at one place
        // (a ground pad and its paste windows) the one closest in size.
        let key = |t: &Pad| {
            let (ow, oh) = extent(p);
            let (tw, th) = extent(t);
            (((t.x - p.x).hypot(t.y - p.y) * 1000.0).round(), (ow - tw).abs() + (oh - th).abs())
        };
        let best = theirs.pads.iter().enumerate().filter(|(i, t)| !used[*i] && t.number == p.number && t.kind == p.kind).min_by(|a, b| {
            let (ka, kb) = (key(a.1), key(b.1));
            ka.0.total_cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
        });
        let Some((i, t)) = best else {
            if their_numbers.contains(p.number.as_str()) {
                let d = format!("pad {}: no KiCad pad of the same kind ({:?})", p.number, p.kind);
                all.push(d.clone());
                open.push(d);
            }
            continue;
        };
        used[i] = true;
        let mut check = |what: &str, delta: f64, base: f64, allowed: f64, detail: String| {
            if delta > base + 1e-9 {
                let d = format!("pad {} {what} differs by {delta:.4} mm ({detail})", p.number);
                if delta > allowed + 1e-9 {
                    open.push(d.clone());
                }
                all.push(d);
            }
        };
        let dist = (t.x - p.x).abs().max((t.y - p.y).abs());
        check("centre", dist, CENTRE, centre, format!("ours {},{} KiCad {},{}", p.x, p.y, t.x, t.y));
        let (ow, oh) = extent(p);
        let (tw, th) = extent(t);
        check("size", (ow - tw).abs().max((oh - th).abs()), SIZE, size, format!("ours {ow}x{oh} KiCad {tw}x{th}"));
        match (p.drill, t.drill) {
            (None, None) => {}
            (Some(a), Some(b)) => check("drill", (a - b).abs(), DRILL, drill, format!("ours {a} KiCad {b}")),
            (a, b) => {
                let d = format!("pad {} drill: ours {a:?}, KiCad {b:?}", p.number);
                all.push(d.clone());
                open.push(d);
            }
        }
        if p.kind == PadKind::Smd && p.side != t.side {
            let d = format!("pad {} is on {:?}, KiCad's on {:?}", p.number, p.side, t.side);
            all.push(d.clone());
            open.push(d);
        }
        if p.slot != t.slot {
            let d = format!("pad {} slot: ours {:?}, KiCad {:?}", p.number, p.slot, t.slot);
            all.push(d.clone());
            open.push(d);
        }
    }
    // KiCad pads we have no counterpart for.
    let extra: Vec<&Pad> = theirs.pads.iter().enumerate().filter(|(i, _)| !used[*i]).map(|(_, t)| t).collect();
    if !extra.is_empty() {
        let numbers: BTreeSet<&str> = extra.iter().map(|t| t.number.as_str()).collect();
        let d = format!("KiCad has {} more pad(s), numbered {:?}", extra.len(), numbers);
        // Acceptable only when they lie on a pad of ours with the same number.
        let covered = extra.iter().all(|t| {
            ours.pads.iter().any(|p| p.number == t.number && (t.x - p.x).abs() <= p.w / 2.0 + 1e-6 && (t.y - p.y).abs() <= p.h / 2.0 + 1e-6 && p.side == BoardSide::Top)
        });
        if !(covered && accepted.is_some_and(|a| a.extra_pads)) {
            open.push(d.clone());
        }
        all.push(d);
    }
    (all, open)
}

#[test]
#[ignore = "needs the KiCad footprint library"]
fn catalog_and_builtin_footprints_match_kicad() {
    assert!(kicad_dir().is_dir(), "KiCad footprint directory {} not found; set KICAD_FOOTPRINT_DIR", kicad_dir().display());
    let mut ids: BTreeSet<String> = catalog().into_iter().map(|e| e.id).collect();
    let mut builtin = 0;
    for symbol in electura_library::builtin() {
        if let Some(fp) = symbol.props.get("footprint").filter(|f| !f.is_empty()) {
            builtin += usize::from(ids.insert(fp.clone()));
        }
    }
    let total = ids.len();
    let (mut compared, mut identical, mut no_counterpart) = (0, 0, Vec::new());
    let mut accepted: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    let mut failures = Vec::new();
    for id in &ids {
        let ours = generate(id).unwrap_or_else(|| panic!("{id} does not generate"));
        let Some(theirs) = kicad(id) else {
            no_counterpart.push(id.clone());
            continue;
        };
        compared += 1;
        let rule = ACCEPTED.iter().find(|a| (a.applies)(&ours.name));
        let (all, open) = compare(&ours, &theirs, rule);
        if all.is_empty() {
            identical += 1;
        } else if open.is_empty() {
            accepted.entry(rule.expect("accepted without a rule").reason).or_default().push(format!("{id}: {} pad(s), e.g. {}", all.len(), all[0]));
        } else {
            failures.push(format!("{id}: {} differences, e.g.\n    {}", open.len(), open.iter().take(4).cloned().collect::<Vec<_>>().join("\n    ")));
        }
    }
    println!("{total} footprints ({} catalogue entries and {builtin} more from the built-in symbol library)", total - builtin);
    println!("{compared} have a KiCad footprint of the same name and were compared");
    println!("{identical} identical within {CENTRE} mm (centre), {SIZE} mm (size), {DRILL} mm (drill)");
    println!("{} with accepted differences:", accepted.values().map(Vec::len).sum::<usize>());
    for (reason, list) in &accepted {
        println!("  {reason}:");
        for line in list {
            let short: String = line.chars().take(300).collect();
            println!("    {short}");
        }
    }
    println!("{} without a KiCad footprint of the same name: {:?}", no_counterpart.len(), no_counterpart);
    assert!(failures.is_empty(), "{} footprints differ from KiCad:\n{}", failures.len(), failures.join("\n"));
    // The catalogue is meant to use KiCad names throughout.
    assert!(no_counterpart.is_empty(), "catalogue names without a KiCad counterpart: {no_counterpart:?}");
}

/// Every footprint of the KiCad library whose name this crate accepts is compared too, to see
/// how far the family generators agree outside the catalogue. Pad numbers and kinds must agree
/// for all of them; geometry differences are reported per library.
#[test]
#[ignore = "needs the KiCad footprint library"]
fn every_kicad_name_we_accept() {
    let mut libs: Vec<PathBuf> = std::fs::read_dir(kicad_dir()).expect("KiCad footprint directory").filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|e| e == "pretty")).collect();
    libs.sort();
    let (mut seen, mut compared, mut identical) = (0, 0, 0);
    let mut different: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut per_lib: BTreeMap<String, usize> = BTreeMap::new();
    let mut wrong = Vec::new();
    for lib in &libs {
        let lib_name = lib.file_stem().unwrap().to_string_lossy().to_string();
        let mut names: Vec<String> = std::fs::read_dir(lib).unwrap().filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".kicad_mod").map(str::to_string)).collect();
        names.sort();
        for name in names {
            seen += 1;
            let id = format!("{lib_name}:{name}");
            let Some(ours) = generate(&id) else { continue };
            let theirs = kicad(&id).expect("listed footprint");
            compared += 1;
            *per_lib.entry(lib_name.clone()).or_default() += 1;
            let rule = ACCEPTED.iter().find(|a| (a.applies)(&ours.name));
            let (all, open) = compare(&ours, &theirs, rule);
            if all.is_empty() {
                identical += 1;
                continue;
            }
            if open.iter().any(|d| d.starts_with("pad numbers differ") || d.contains("no KiCad pad of the same kind") || d.contains("drill: ours") || d.contains("KiCad has")) {
                wrong.push(format!("{id}: {}", open.iter().take(2).cloned().collect::<Vec<_>>().join("; ")));
            }
            if !open.is_empty() {
                different.entry(lib_name.clone()).or_default().push(format!("{name}: {}", open[0]));
            }
        }
    }
    println!("{seen} KiCad footprints, {compared} have a name this crate generates, {identical} of those identical within tolerance");
    println!("compared per library: {per_lib:?}");
    for (lib, list) in &different {
        println!("{lib}: {} of {} differ", list.len(), per_lib[lib]);
        for line in list.iter().take(if std::env::var_os("CROSSCHECK_ALL").is_some() { usize::MAX } else { 6 }) {
            let short: String = line.chars().take(220).collect();
            println!("    {short}");
        }
    }
    assert!(wrong.is_empty(), "{} footprints differ in pad numbers, kinds or holes:\n{}", wrong.len(), wrong.join("\n"));
}

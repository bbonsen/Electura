//! Files that are cut off, changed at random or made to do harm: an error or a project, never a
//! crash, and never a long wait.

use electura_eagle::{export_project, import_library, import_project};
use std::time::{Duration, Instant};

const FILES: [(&str, &str); 3] = [("sch", include_str!("fixtures/module.sch")), ("brd", include_str!("fixtures/module.brd")), ("lbr", include_str!("fixtures/test.lbr"))];

/// Read it as what it was, and write what comes of it.
fn read(kind: &str, text: &str) {
    let project = match kind {
        "sch" => import_project(Some(text), None, "x").map(|r| r.project),
        "brd" => import_project(None, Some(text), "x").map(|r| r.project),
        _ => return drop(import_library(text, "x")),
    };
    if let Ok(p) = project {
        export_project(&p, &|_| None);
    }
}

/// A small generator of numbers, the same in each run.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

#[test]
fn a_file_that_is_cut_off_is_an_error() {
    for (kind, text) in FILES {
        for at in (0..text.len() - 20).step_by(211).filter(|i| text.is_char_boundary(*i)) {
            assert!(match kind {
                "sch" => import_project(Some(&text[..at]), None, "x").is_err(),
                "brd" => import_project(None, Some(&text[..at]), "x").is_err(),
                _ => import_library(&text[..at], "x").is_err(),
            });
        }
    }
}

#[test]
fn values_changed_at_random_do_not_crash() {
    const VALUES: [&str; 20] = ["", "0", "-1", "1e308", "-1e308", "NaN", "inf", "1e-300", "99999999999999999999", "R45", "MR270", "SMR1e9", "\u{fffd}", "GND", "R1", "1-16", "16", "N$1", "&gt;NAME", "yes"];
    let mut random = Numbers(0x2545_f491_4f6c_dd1d);
    for (kind, text) in FILES {
        let values: Vec<(usize, usize)> = text.match_indices("=\"").map(|(i, _)| i + 2).filter_map(|i| Some((i, i + text[i..].find('"')?))).collect();
        for _ in 0..250 {
            let mut changed = text.to_string();
            let mut at: Vec<usize> = (0..1 + random.below(12)).map(|_| random.below(values.len())).collect();
            at.sort_unstable();
            at.dedup();
            for i in at.into_iter().rev() {
                changed.replace_range(values[i].0..values[i].1, VALUES[random.below(VALUES.len())]);
            }
            read(kind, &changed);
        }
    }
}

#[test]
fn lines_that_are_missing_or_doubled_do_not_crash() {
    let mut random = Numbers(0x9e37_79b9_7f4a_7c15);
    for (kind, text) in FILES {
        // Only elements of one line, so that the file still is XML.
        let lines: Vec<&str> = text.lines().collect();
        let whole: Vec<usize> = (0..lines.len()).filter(|i| lines[*i].starts_with('<') && lines[*i].ends_with("/>") && lines[*i].matches('<').count() == 1).collect();
        for _ in 0..150 {
            let mut changed = lines.clone();
            for _ in 0..1 + random.below(10) {
                let (i, j) = (whole[random.below(whole.len())], whole[random.below(whole.len())]);
                changed[i] = if random.below(2) == 0 { "" } else { lines[j] };
            }
            read(kind, &changed.join("\n"));
        }
    }
}

fn quick(what: &str, text: &str, kind: &str) {
    let start = Instant::now();
    read(kind, text);
    println!("{what}: {:?}", start.elapsed());
    assert!(start.elapsed() < Duration::from_secs(20), "{what} took {:?}", start.elapsed());
}

fn file(content: &str) -> String {
    format!("<?xml version=\"1.0\"?><eagle version=\"9\"><drawing>{content}</drawing></eagle>")
}

#[test]
fn files_made_to_do_harm_stay_small_and_quick() {
    // Entities that grow, or that fetch something.
    let bomb = "<?xml version=\"1.0\"?><!DOCTYPE eagle [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;&a;&a;&a;&a;\">]><eagle><drawing><schematic>&b;</schematic></drawing></eagle>";
    assert!(import_project(Some(bomb), None, "x").is_err());
    let fetch = "<?xml version=\"1.0\"?><!DOCTYPE eagle [<!ENTITY a SYSTEM \"file:///etc/passwd\">]><eagle><drawing><schematic>&a;</schematic></drawing></eagle>";
    assert!(import_project(Some(fetch), None, "x").is_err());
    assert!(import_project(Some(&"<eagle>".repeat(100_000)), None, "x").is_err());

    // A module that contains itself, and modules that double at each level.
    let own = file(r#"<schematic><modules><module name="A" dx="10" dy="10"><ports/><parts/><sheets><sheet><moduleinsts><moduleinst name="X" module="A" x="0" y="0"/><moduleinst name="Y" module="A" x="50" y="0"/></moduleinsts></sheet></sheets></module></modules><sheets><sheet><moduleinsts><moduleinst name="X" module="A" x="0" y="0"/></moduleinsts></sheet></sheets></schematic>"#);
    quick("a module in itself", &own, "sch");
    let level = |i: usize| {
        let inner: String = (0..10).map(|k| format!(r#"<moduleinst name="X{k}" module="M{}" x="{}" y="0"/>"#, i + 1, k * 50)).collect();
        format!(r#"<module name="M{i}" dx="10" dy="10"><ports/><parts/><sheets><sheet><moduleinsts>{inner}</moduleinsts></sheet></sheets></module>"#)
    };
    let modules: String = (0..12).map(level).collect();
    quick("modules in modules", &file(&format!(r#"<schematic><modules>{modules}</modules><sheets><sheet><moduleinsts><moduleinst name="X" module="M0" x="0" y="0"/></moduleinsts></sheet></sheets></schematic>"#)), "sch");

    // A great many of one thing.
    let wires: String = (0..60_000).map(|i| format!(r#"<wire x1="{i}" y1="0" x2="{i}" y2="50" width="0.1" layer="91"/>"#)).collect();
    quick("lines on a sheet", &file(&format!(r#"<schematic><sheets><sheet><nets><net name="A"><segment>{wires}</segment></net></nets></sheet></sheets></schematic>"#)), "sch");
    let edges: String = (0..60_000).map(|i| format!(r#"<wire x1="{i}" y1="{}" x2="{}" y2="{}" width="0" layer="20"/>"#, i % 7, i + 1, (i + 1) % 7)).collect();
    quick("an outline of many lines", &file(&format!("<board><plain>{edges}</plain></board>")), "brd");
    let tracks: String = (0..3_000).map(|i| format!(r#"<wire x1="{}" y1="{}" x2="{}" y2="{}" width="0.2" layer="1" curve="180"/>"#, i % 170, i / 170, i % 170 + 1, i / 170)).collect();
    quick("curved tracks", &file(&format!(r#"<board><signals><signal name="A">{tracks}</signal></signals></board>"#)), "brd");
    let many: String = (0..30_000).map(|i| format!(r#"<wire x1="{i}" y1="0" x2="{i}" y2="9" width="0.2" layer="1" curve="359"/>"#)).collect();
    let start = Instant::now();
    let answer = import_project(None, Some(&file(&format!(r#"<board><signals><signal name="A">{many}</signal></signals></board>"#))), "x");
    assert!(answer.unwrap_err().contains("more than"));
    assert!(start.elapsed() < Duration::from_secs(20));
}

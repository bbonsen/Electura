//! Files that are cut off or changed: they may be refused or read in part, but never crash or hang.

#[path = "../../electura-kicad/tests/common/mod.rs"]
mod kicad;

use electura_altium::{export_project, import_library, import_project, File};
use kicad::board_fixture::{asym3, free_form, odd, routed_project};
use std::time::{Duration, Instant};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n.max(1)
    }
}

fn attack(name: &str, data: &[u8], tries: usize) {
    let read = |d: &[u8]| {
        let start = Instant::now();
        let file = File { name, data: d };
        let _ = import_project(&[file], None);
        let _ = import_library(&file);
        assert!(start.elapsed() < Duration::from_secs(20), "{name} took {:?}", start.elapsed());
    };
    let mut dice = Dice(7);
    for i in 0..tries {
        read(&data[..data.len() * i / tries]);
    }
    for i in 0..tries * 3 {
        let mut d = data.to_vec();
        for _ in 0..1 + dice.roll(12) {
            let at = dice.roll(d.len());
            // Large and small numbers do more harm than any others.
            match i % 3 {
                0 => d[at] = dice.roll(256) as u8,
                1 => d[at] = [0, 0xFF, 0x7F, 0x80][dice.roll(4)],
                _ => {
                    let end = (at + 4).min(d.len());
                    d[at..end].fill(0xFF);
                }
            }
        }
        read(&d);
    }
}

#[test]
fn damaged_sheets_do_no_harm() {
    let (project, _) = kicad::handmade_project();
    for (name, data) in export_project(&project, &|_| None).files {
        attack(&name, &data, 60);
    }
}

#[test]
fn damaged_boards_do_no_harm() {
    let project = routed_project("Board", &[asym3(), odd(), free_form()], 4);
    let files = export_project(&project, &|_| None).files;
    let (name, data) = files.iter().find(|f| f.0.ends_with(".PcbDoc")).unwrap();
    attack(name, data, 40);
}

#[test]
fn other_files_are_refused_in_words() {
    for (data, word) in [(&b""[..], ""), (&b"hello"[..], ""), (&[0u8; 4096][..], "")] {
        let why = import_project(&[File { name: "x.PcbDoc", data }], None).unwrap_err();
        assert!(!why.is_empty() && why.contains(word), "{why}");
        assert!(import_library(&File { name: "x.SchLib", data }).is_err());
    }
    let text = b"|RECORD=Board|FILENAME=x|RECORD=Net|NAME=GND";
    let why = import_project(&[File { name: "x.PcbDoc", data: text }], None).unwrap_err();
    assert!(why.contains("text form"), "{why}");
}

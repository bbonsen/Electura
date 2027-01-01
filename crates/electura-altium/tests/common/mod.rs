//! Small schematics in the text form of Altium, written here by hand.
#![allow(dead_code)]

pub mod judge;
pub mod pads;

use electura_altium::{import_project, File, ImportResult};
use electura_core::netlist::netlist;
use electura_core::Project;
use std::collections::BTreeSet;

/// A sheet that is being written.
pub struct Draft {
    text: String,
    count: usize,
    /// The records of harnesses, which Altium keeps in a list of their own.
    more: Vec<String>,
}

impl Draft {
    pub fn new() -> Draft {
        let mut d = Draft { text: "|HEADER=Protel for Windows - Schematic Capture Ascii File Version 5.0\n".into(), count: 0, more: Vec::new() };
        d.add("RECORD=31|FONTIDCOUNT=1|SIZE1=10|SHEETSTYLE=0");
        d
    }

    /// Add a record and return its number.
    pub fn add(&mut self, record: &str) -> usize {
        self.text += &format!("|{record}\n");
        self.count += 1;
        self.count - 1
    }

    pub fn add_more(&mut self, record: &str) {
        self.more.push(record.to_string());
    }

    /// A box with pins to the left (1, 2, ...) at steps of 10, 20 long; the pins connect at x - 20.
    pub fn part(&mut self, reference: &str, x: i32, y: i32, pins: &[&str]) -> usize {
        let c = self.add(&format!("RECORD=1|LIBREFERENCE=BOX{0}|PARTCOUNT=2|CURRENTPARTID=1|LOCATION.X={x}|LOCATION.Y={y}|UNIQUEID=U{reference}", pins.len()));
        self.add(&format!("RECORD=14|OWNERINDEX={c}|OWNERPARTID=1|LOCATION.X={x}|LOCATION.Y={}|CORNER.X={}|CORNER.Y={}", y - 10 * pins.len() as i32, x + 40, y + 10));
        for (i, name) in pins.iter().enumerate() {
            self.add(&format!("RECORD=2|OWNERINDEX={c}|OWNERPARTID=1|ELECTRICAL=4|PINCONGLOMERATE=26|PINLENGTH=20|LOCATION.X={x}|LOCATION.Y={}|NAME={name}|DESIGNATOR={}", y - 10 * i as i32, i + 1));
        }
        self.add(&format!("RECORD=34|OWNERINDEX={c}|TEXT={reference}|NAME=Designator"));
        c
    }

    pub fn wire(&mut self, pts: &[(i32, i32)]) {
        self.line(27, pts);
    }

    pub fn line(&mut self, kind: i32, pts: &[(i32, i32)]) {
        let list: String = pts.iter().enumerate().map(|(i, p)| format!("|X{0}={1}|Y{0}={2}", i + 1, p.0, p.1)).collect();
        self.add(&format!("RECORD={kind}|LOCATIONCOUNT={}{list}", pts.len()));
    }

    pub fn label(&mut self, name: &str, x: i32, y: i32) {
        self.add(&format!("RECORD=25|TEXT={name}|LOCATION.X={x}|LOCATION.Y={y}"));
    }

    pub fn power(&mut self, name: &str, x: i32, y: i32) {
        self.add(&format!("RECORD=17|STYLE=2|ORIENTATION=1|TEXT={name}|LOCATION.X={x}|LOCATION.Y={y}"));
    }

    pub fn port(&mut self, name: &str, x: i32, y: i32, more: &str) {
        self.add(&format!("RECORD=18|WIDTH=50|NAME={name}|LOCATION.X={x}|LOCATION.Y={y}{more}"));
    }

    /// A sheet symbol, 100 wide, with entries on the left at steps of 10.
    pub fn sheet(&mut self, name: &str, file: &str, x: i32, y: i32, entries: &[&str]) -> usize {
        let s = self.add(&format!("RECORD=15|LOCATION.X={x}|LOCATION.Y={y}|XSIZE=100|YSIZE=80|UNIQUEID=S{}", name.replace(['(', ')', ','], "")));
        for (i, e) in entries.iter().enumerate() {
            self.add(&format!("RECORD=16|OWNERINDEX={s}|DISTANCEFROMTOP={}|NAME={e}", i + 1));
        }
        self.add(&format!("RECORD=32|OWNERINDEX={s}|TEXT={name}"));
        self.add(&format!("RECORD=33|OWNERINDEX={s}|TEXT={file}"));
        s
    }

    pub fn bytes(&self) -> Vec<u8> {
        if self.more.is_empty() {
            return self.text.clone().into_bytes();
        }
        // The binary form: every record with its length in front.
        let blocks = |list: &mut dyn Iterator<Item = &str>| -> Vec<u8> {
            list.flat_map(|l| {
                let text = [l.as_bytes(), &[0]].concat();
                [(text.len() as u32).to_le_bytes().to_vec(), text].concat()
            })
            .collect()
        };
        let mut c = electura_altium::cfb::Builder::default();
        c.add(&["FileHeader"], blocks(&mut self.text.lines()));
        let more: Vec<String> = self.more.iter().map(|m| format!("|{m}")).collect();
        c.add(&["Additional"], blocks(&mut std::iter::once("|HEADER=Protel for Windows - Schematic Capture Binary File Version 5.0").chain(more.iter().map(String::as_str))));
        c.finish()
    }
}

pub fn import(files: &[(&str, &Draft)]) -> ImportResult {
    let data: Vec<(String, Vec<u8>)> = files.iter().map(|(n, d)| (n.to_string(), d.bytes())).collect();
    let list: Vec<File> = data.iter().map(|(n, d)| File { name: n, data: d }).collect();
    import_project(&list, None).unwrap_or_else(|e| panic!("{e}"))
}

/// The nets as sets of `R1.2`, without those of a single pin.
pub fn nets(p: &Project) -> BTreeSet<String> {
    let list = netlist(p);
    list.nets
        .iter()
        .map(|n| n.nodes.iter().map(|x| format!("{}.{}", x.reference, x.pin)).filter(|x| !x.starts_with('#')).collect::<BTreeSet<_>>())
        .filter(|n| n.len() > 1)
        .map(|n| n.into_iter().collect::<Vec<_>>().join(" "))
        .collect()
}

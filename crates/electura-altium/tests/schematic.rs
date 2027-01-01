//! How the nets of Altium's sheets come over, with sheets written by hand.

mod common;

use common::{import, nets, Draft};
use electura_altium::{import_project, File};
use electura_core::LabelKind;

fn set(list: &[&str]) -> std::collections::BTreeSet<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn wires_join_at_their_ends_and_at_junctions() {
    let mut d = Draft::new();
    d.part("R1", 300, 500, &["a", "b", "c"]);
    d.part("R2", 600, 500, &["a", "b", "c"]);
    // R1.1 to R2.1, crossed by a wire from R1.2 to R2.2; then a second crossing with a junction.
    d.wire(&[(280, 500), (200, 500), (200, 700), (580, 700), (580, 500)]);
    d.wire(&[(280, 490), (240, 490), (240, 750), (560, 750), (560, 490), (580, 490)]);
    d.wire(&[(280, 480), (180, 480), (180, 650), (260, 650)]);
    let crossed = import(&[("a.SchDoc", &d)]);
    assert_eq!(nets(&crossed.project), set(&["R1.1 R2.1", "R1.2 R2.2"]));
    d.add("RECORD=29|LOCATION.X=240|LOCATION.Y=650");
    d.add("RECORD=29|LOCATION.X=200|LOCATION.Y=650");
    assert_eq!(nets(&import(&[("a.SchDoc", &d)]).project), set(&["R1.1 R1.2 R1.3 R2.1 R2.2"]));
}

#[test]
fn a_turned_part_keeps_its_pins_and_its_symbol() {
    let mut d = Draft::new();
    d.part("R1", 300, 500, &["a", "b"]);
    // The same box turned a quarter to the left (y up): (x, y) -> (-y, x).
    let c = d.add("RECORD=1|LIBREFERENCE=BOX2|PARTCOUNT=2|CURRENTPARTID=1|LOCATION.X=600|LOCATION.Y=500|ORIENTATION=1|UNIQUEID=UR2");
    d.add(&format!("RECORD=14|OWNERINDEX={c}|OWNERPARTID=1|LOCATION.X=620|LOCATION.Y=500|CORNER.X=590|CORNER.Y=540"));
    for i in 0..2 {
        d.add(&format!("RECORD=2|OWNERINDEX={c}|OWNERPARTID=1|ELECTRICAL=4|PINCONGLOMERATE=27|PINLENGTH=20|LOCATION.X={}|LOCATION.Y=500|NAME={}|DESIGNATOR={}", 600 + 10 * i, ["a", "b"][i], i + 1));
    }
    d.add(&format!("RECORD=34|OWNERINDEX={c}|TEXT=R2"));
    d.wire(&[(280, 500), (260, 500), (260, 480), (600, 480)]);
    let r = import(&[("a.SchDoc", &d)]);
    assert_eq!(nets(&r.project), set(&["R1.1 R2.1"]));
    assert_eq!(r.project.symbols.len(), 1, "{:?}", r.project.symbols.keys());
}

#[test]
fn a_net_label_joins_its_sheet_and_the_power_port_of_its_name() {
    let mut a = Draft::new();
    a.part("R1", 300, 500, &["a", "b", "c"]);
    a.part("R2", 600, 500, &["a", "b", "c"]);
    a.label("SIG", 280, 500);
    a.label("sig", 580, 500);
    a.label("VCC", 280, 490);
    a.power("VCC", 580, 490);
    let mut b = Draft::new();
    b.part("R3", 300, 500, &["a", "b", "c"]);
    b.label("SIG", 280, 500);
    b.power("VCC", 280, 490);
    b.port("LINK", 280, 480, "");
    a.port("LINK", 230, 480, "");
    let r = import(&[("a.SchDoc", &a), ("b.SchDoc", &b)]);
    // Ports and no sheet entries: ports join all sheets, labels one.
    assert_eq!(nets(&r.project), set(&["R1.1 R2.1", "R1.2 R2.2 R3.2", "R1.3 R3.3"]));
    assert_eq!(r.project.sheets.len(), 3);
    assert!(r.warnings.iter().any(|w| w.contains("sig")), "{:?}", r.warnings);
}

#[test]
fn the_project_file_sets_how_far_names_reach() {
    let sheet = |reference: &str| {
        let mut d = Draft::new();
        d.part(reference, 300, 500, &["a", "b"]);
        d.label("SIG", 280, 500);
        d.bytes()
    };
    let (a, b) = (sheet("R1"), sheet("R2"));
    let run = |mode: i32| {
        let prj = format!("[Design]\r\nHierarchyMode={mode}\r\n[Document1]\r\nDocumentPath=a.SchDoc\r\n[Document2]\r\nDocumentPath=sub\\b.SchDoc\r\n[Document3]\r\nDocumentPath=gone.SchDoc\r\n[ProjectVariant1]\r\nDescription=Small\r\nVariation1=Designator=R2|UniqueId=\\UR2|Kind=1\r\n");
        let files = [File { name: "x.PrjPcb", data: prj.as_bytes() }, File { name: "a.SchDoc", data: &a }, File { name: "sub/b.SchDoc", data: &b }, File { name: "other.SchDoc", data: b"no" }];
        import_project(&files, Some("x.PrjPcb")).unwrap()
    };
    assert_eq!(nets(&run(3).project), set(&["R1.1 R2.1"]));
    let flat = run(1);
    assert_eq!(nets(&flat.project), set(&[]));
    assert!(flat.warnings.iter().any(|w| w.contains("gone.SchDoc")), "{:?}", flat.warnings);
    let small = electura_core::config::resolve(&flat.project, &flat.project.configurations[0].id).unwrap();
    let list = electura_core::netlist::netlist(&small);
    assert_eq!(list.components.iter().map(|c| c.dnp).collect::<Vec<_>>(), [false, true]);
}

#[test]
fn sheets_in_sheets_join_through_their_entries() {
    let mut top = Draft::new();
    top.part("R1", 300, 500, &["a", "b"]);
    top.sheet("Left", "sub.SchDoc", 500, 510, &["IN", "OUT"]);
    top.sheet("Right", "sub.SchDoc", 500, 310, &["IN", "OUT"]);
    top.wire(&[(280, 500), (280, 520), (400, 520), (400, 500), (500, 500)]);
    top.wire(&[(500, 490), (450, 490), (450, 300), (500, 300)]);
    let mut sub = Draft::new();
    sub.part("R5", 300, 500, &["a", "b", "c"]);
    // The port connects at its right end, and a label of its name elsewhere is another net.
    sub.port("IN", 230, 500, "|IOTYPE=2");
    sub.port("OUT", 230, 490, "|IOTYPE=1");
    sub.label("IN", 280, 480);
    let r = import(&[("top.SchDoc", &top), ("sub.SchDoc", &sub)]);
    assert_eq!(nets(&r.project), set(&["R1.1 R5_Left.1", "R5_Left.2 R5_Right.1"]));
    let sheet = r.project.sheets.iter().find(|s| s.name == "sub").unwrap();
    assert_eq!(sheet.labels.iter().filter(|l| l.kind == LabelKind::Port).count(), 2);
    assert!(r.warnings.iter().any(|w| w.contains("_net")), "{:?}", r.warnings);
}

#[test]
fn a_repeated_sheet_is_a_block_for_every_channel() {
    let mut top = Draft::new();
    top.part("R1", 300, 500, &["a", "b", "c"]);
    top.sheet("Repeat(CH,1,2)", "sub.SchDoc", 700, 510, &["Repeat(X)", "COMMON"]);
    top.line(26, &[(600, 500), (700, 500)]);
    top.label("Q[1..2]", 620, 500);
    top.wire(&[(280, 480), (280, 440), (700, 440), (700, 490)]);
    top.label("Q1", 280, 500);
    top.label("Q2", 280, 490);
    let mut sub = Draft::new();
    sub.part("R5", 300, 500, &["a", "b"]);
    sub.port("X", 230, 500, "");
    sub.port("COMMON", 230, 490, "");
    let r = import(&[("top.SchDoc", &top), ("sub.SchDoc", &sub)]);
    assert_eq!(nets(&r.project), set(&["R1.1 R5_CH1.1", "R1.2 R5_CH2.1", "R1.3 R5_CH1.2 R5_CH2.2"]));
}

#[test]
fn buses_and_harnesses_carry_their_members() {
    let mut top = Draft::new();
    top.part("R1", 300, 500, &["a", "b"]);
    top.sheet("Sub", "sub.SchDoc", 700, 510, &["D[0..1]", "SPI1"]);
    let entry = top.add("RECORD=16|OWNERINDEX=0|DISTANCEFROMTOP=3|NAME=none");
    assert!(entry > 0);
    top.line(26, &[(600, 500), (700, 500)]);
    top.label("D[0..1]", 620, 500);
    top.label("D0", 280, 500);
    top.label("D1", 280, 490);
    let mut sub = Draft::new();
    sub.part("R5", 300, 500, &["a", "b", "c", "d"]);
    sub.line(26, &[(250, 600), (250, 540)]);
    sub.port("D[0..1]", 200, 600, "");
    sub.label("D[0..1]", 250, 560);
    sub.label("D0", 280, 500);
    sub.label("D1", 280, 490);
    // Two connectors of a harness, one line between them.
    for (x, owner) in [(400, ""), (600, "|OWNERINDEX=4")] {
        sub.add_more(&format!("RECORD=215|LOCATION.X={x}|LOCATION.Y=300|XSIZE=50|YSIZE=50|PRIMARYCONNECTIONPOSITION=30"));
        // The number of the first connector is zero, and Altium leaves that out.
        let owner = format!("OWNERINDEXADDITIONALLIST=T{owner}");
        sub.add_more(&format!("RECORD=216|{owner}|NAME=CK|DISTANCEFROMTOP=1"));
        sub.add_more(&format!("RECORD=216|{owner}|NAME=DA|DISTANCEFROMTOP=2"));
        sub.add_more(&format!("RECORD=217|{owner}|TEXT=SPI"));
    }
    sub.line(218, &[(450, 270), (500, 270), (500, 200), (650, 200), (650, 270)]);
    sub.wire(&[(280, 480), (200, 480), (200, 290), (400, 290)]);
    sub.wire(&[(280, 470), (220, 470), (220, 100), (560, 100), (560, 290), (600, 290)]);
    let r = import(&[("top.SchDoc", &top), ("sub.SchDoc", &sub)]);
    assert_eq!(nets(&r.project), set(&["R1.1 R5.1", "R1.2 R5.2", "R5.3 R5.4"]));
}

#[test]
fn a_hidden_pin_is_on_its_net() {
    let mut d = Draft::new();
    d.part("R1", 300, 500, &["a", "b"]);
    d.power("GND", 280, 500);
    let c = d.part("U1", 600, 500, &["a"]);
    d.add(&format!("RECORD=2|OWNERINDEX={c}|OWNERPARTID=1|ELECTRICAL=7|PINCONGLOMERATE=4|LOCATION.X=600|LOCATION.Y=400|NAME=VSS|DESIGNATOR=7|HIDDENNETNAME=GND"));
    d.add(&format!("RECORD=2|OWNERINDEX={c}|OWNERPARTID=1|ELECTRICAL=7|PINCONGLOMERATE=4|LOCATION.X=600|LOCATION.Y=390|NAME=GND|DESIGNATOR=8"));
    let r = import(&[("a.SchDoc", &d)]);
    assert_eq!(nets(&r.project), set(&["R1.1 U1.7"]));
}

#[test]
fn a_part_shows_one_of_its_units() {
    let mut d = Draft::new();
    for (unit, y) in [(1, 500), (2, 300)] {
        let c = d.add(&format!("RECORD=1|LIBREFERENCE=DUAL|PARTCOUNT=3|CURRENTPARTID={unit}|LOCATION.X=300|LOCATION.Y={y}|UNIQUEID=A{unit}"));
        for of in 1..=2 {
            d.add(&format!("RECORD=2|OWNERINDEX={c}|OWNERPARTID={of}|ELECTRICAL=2|PINLENGTH=20|PINCONGLOMERATE=24|LOCATION.X=300|LOCATION.Y={y}|NAME=O|DESIGNATOR={of}"));
        }
        d.add(&format!("RECORD=34|OWNERINDEX={c}|TEXT=U1"));
    }
    d.wire(&[(320, 500), (320, 300)]);
    let r = import(&[("a.SchDoc", &d)]);
    assert_eq!(nets(&r.project), set(&["U1.1 U1.2"]));
    let s = r.project.symbols.values().next().unwrap();
    assert_eq!((r.project.symbols.len(), s.units, s.pins.len()), (1, 2, 2));
}

#[test]
fn sheets_that_show_each_other_end() {
    let mut a = Draft::new();
    a.sheet("B", "b.SchDoc", 500, 500, &["X"]);
    let mut b = Draft::new();
    b.sheet("A", "a.SchDoc", 500, 500, &["X"]);
    b.sheet("A2", "a.SchDoc", 500, 300, &["X"]);
    b.sheet("B", "b.SchDoc", 100, 300, &["X"]);
    let r = import(&[("a.SchDoc", &a), ("b.SchDoc", &b)]);
    assert!(r.project.sheets.len() >= 2);
    // Every sheet shows the next one twice.
    let many: Vec<(String, Draft)> = (0..40)
        .map(|i| {
            let mut d = Draft::new();
            for y in [500, 300] {
                d.sheet(&format!("n{y}"), &format!("s{}.SchDoc", i + 1), 500, y, &[]);
            }
            (format!("s{i}.SchDoc"), d)
        })
        .collect();
    let data: Vec<(String, Vec<u8>)> = many.iter().map(|(n, d)| (n.clone(), d.bytes())).collect();
    let files: Vec<File> = data.iter().map(|(n, d)| File { name: n, data: d }).collect();
    assert!(import_project(&files, None).unwrap_err().contains("times"));
}

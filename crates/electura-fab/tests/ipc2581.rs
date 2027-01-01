//! A board as IPC-2581: every text survives, what is not fitted says so, and the file shows what the
//! Gerber files show. The comparison with KiCad's file of the same boards is in `kicad.rs`.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::routed_example;
use electura_core::shape::Drawn;
use electura_core::xml::{parse, Element};
use electura_core::{CopperLayer, Project, Via};
use electura_fab::ipc2581::read::{is_ipc2581, read, Reading};
use electura_fab::preset::find;
use electura_fab::read::{Form, Image};
use electura_fab::set::{write_ipc2581, Set};

fn set(project: &Project) -> Set {
    let (preset, service) = find("generic", 2).unwrap();
    write_ipc2581(project, preset, service, "blinky", Some("2026-12-30T12:00:00+01:00")).unwrap()
}

fn text(set: &Set) -> String {
    String::from_utf8(set.uploads[0].data.clone()).unwrap()
}

fn reading(project: &Project) -> Reading {
    let r = read(&text(&set(project))).unwrap();
    for (name, image) in &r.layers {
        assert!(image.notes.is_empty(), "{name}: {:?}", image.notes);
    }
    r
}

fn layers(r: &Reading) -> BTreeMap<String, &Image> {
    r.layers.iter().map(|(_, i)| (i.attributes["FileFunction"].join(","), i)).collect()
}

/// Every element, however deep.
fn every<'a>(e: &'a Element, name: &str, out: &mut Vec<&'a Element>) {
    if e.name == name {
        out.push(e);
    }
    e.children.iter().for_each(|c| every(c, name, out));
}

fn all<'a>(root: &'a Element, name: &str) -> Vec<&'a Element> {
    let mut out = Vec::new();
    every(root, name, &mut out);
    out
}

/// A change to the part with this reference in the schematic.
fn change(p: &mut Project, reference: &str, f: impl FnOnce(&mut electura_core::Part)) {
    f(p.sheets.iter_mut().flat_map(|s| &mut s.parts).find(|x| x.reference == reference).unwrap());
}

#[test]
fn every_text_comes_back_as_it_was() {
    const ODD: &str = "5\" <b> & 'été' µΩ : 中 ]]> &amp;";
    let mut p = routed_example();
    change(&mut p, "U1", |u| {
        u.value = ODD.into();
        for key in ["manufacturer", "mpn", "lcsc"] {
            u.props.insert(key.into(), format!("{key} {ODD}"));
        }
    });
    for l in p.sheets.iter_mut().flat_map(|s| &mut s.labels).filter(|l| l.text == "DIS") {
        l.text = "<D&\"é:S>".into();
    }
    let b = p.board.as_mut().unwrap();
    b.tracks.iter_mut().filter(|t| t.net == "DIS").for_each(|t| t.net = "<D&\"é:S>".into());
    b.stackup.copper[0].name = "Kupfer \"oben\" <&é>".into();
    b.stackup.copper[1].name = "SOLDERMASK_TOP".into();
    let set = set(&p);
    let text = text(&set);
    assert!(is_ipc2581(&text));
    let r = read(&text).unwrap();
    let u1 = r.parts.iter().find(|x| x.reference == "U1").unwrap();
    assert_eq!(u1.value, ODD);
    let fact = |k: &str| u1.facts.iter().find(|f| f.0 == k).unwrap().1.clone();
    assert_eq!([fact("Manufacturer"), fact("MPN"), fact("LCSC")], ["manufacturer", "mpn", "lcsc"].map(|k| format!("{k} {ODD}")));
    // A colon has its own meaning in names of this format.
    assert!(r.nets.contains_key("<D&\"é_S>"), "{:?}", r.nets.keys());
    let names: Vec<&str> = r.stack.iter().map(|l| l.name.as_str()).collect();
    assert!(names.contains(&"Kupfer \"oben\" <&é>"));
    assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), names.len(), "no name twice: {names:?}");
}

#[test]
fn characters_xml_cannot_hold_do_not_spoil_the_file() {
    let mut p = routed_example();
    change(&mut p, "U1", |u| u.value = "NE\u{1}555\u{b}\n\u{fffe}x".into());
    let text = text(&set(&p));
    assert!(!text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) && !text.contains('\u{fffe}'));
    let r = read(&text).unwrap();
    assert!(r.parts.iter().any(|x| x.value.starts_with("NE") && x.value.contains("555")));
}

/// Whatever one element names is there, once.
#[test]
fn every_reference_has_what_it_refers_to() {
    let mut p = routed_example();
    // Two libraries with a footprint of one name.
    let twin = p.board.as_ref().unwrap().components.iter().find(|c| c.reference == "R1").unwrap().footprint.clone();
    let mut other = p.footprints[&twin].clone();
    other.id = format!("other:{}", twin.split(':').nth(1).unwrap());
    change(&mut p, "R1", |r| drop(r.props.insert("footprint".into(), other.id.clone())));
    p.board.as_mut().unwrap().components.iter_mut().find(|c| c.reference == "R1").unwrap().footprint = other.id.clone();
    p.footprints.insert(other.id.clone(), other);
    let root = parse(&text(&set(&p))).unwrap();
    let named = |element: &str, attr: &str| -> BTreeSet<String> {
        let names: Vec<String> = all(&root, element).iter().map(|e| e.get(attr).to_string()).collect();
        let set: BTreeSet<String> = names.iter().cloned().collect();
        assert_eq!(set.len(), names.len(), "a name of {element} is there twice");
        assert!(!set.contains(""));
        set
    };
    let (layers, packages, parts) = (named("Layer", "name"), named("Package", "name"), named("Component", "refDes"));
    assert_eq!(packages.iter().filter(|n| n.starts_with("R_0603")).count(), 2);
    let (stacks, standard, user) = (named("PadStackDef", "name"), named("EntryStandard", "id"), named("EntryUser", "id"));
    let (specs, items, makers) = (named("Spec", "name"), named("BomItem", "OEMDesignNumberRef"), named("Enterprise", "id"));
    for (element, attr, known) in [
        ("LayerRef", "name", &layers),
        ("LayerFeature", "layerRef", &layers),
        ("StackupLayer", "layerOrGroupRef", &layers),
        ("PadstackPadDef", "layerRef", &layers),
        ("Component", "layerRef", &layers),
        ("RefDes", "layerRef", &layers),
        ("RefDes", "packageRef", &packages),
        ("RefDes", "name", &parts),
        ("Component", "packageRef", &packages),
        ("Component", "part", &items),
        ("PinRef", "componentRef", &parts),
        ("Pad", "padstackDefRef", &stacks),
        ("StandardPrimitiveRef", "id", &standard),
        ("UserPrimitiveRef", "id", &user),
        ("SpecRef", "id", &specs),
        ("AvlItem", "OEMDesignNumber", &items),
        ("AvlVendor", "enterpriseRef", &makers),
    ] {
        for e in all(&root, element) {
            assert!(known.contains(e.get(attr)), "{element} names '{}', which is not there", e.get(attr));
        }
    }
    for e in all(&root, "LayerRef").iter().chain(&all(&root, "Pad")) {
        assert!(!e.attrs.is_empty());
    }
}

#[test]
fn a_part_that_is_not_fitted_says_so() {
    let mut p = routed_example();
    change(&mut p, "R1", |r| {
        r.value = "47k".into();
        r.dnp = true;
    });
    let set = set(&p);
    assert_eq!(set.report.notes[0], "In the file, and marked there as not fitted: R1.");
    let text = text(&set);
    let r = read(&text).unwrap();
    for part in &r.parts {
        assert_eq!(part.fitted, part.reference != "R1", "{}", part.reference);
    }
    // R1 and R2 are one line of the parts list, of which one is bought; words say which not.
    let root = parse(&text).unwrap();
    let items = all(&root, "BomItem");
    let item = items.iter().find(|i| i.all("RefDes").any(|r| r.get("name") == "R1")).unwrap();
    assert_eq!((item.get("quantity"), item.all("RefDes").count()), ("1", 2));
    let words = all(item, "Textual").into_iter().find(|t| t.get("textualCharacteristicName") == "Not fitted").unwrap();
    assert_eq!(words.get("textualCharacteristicValue"), "R1");
    // Its pads are still there.
    let image = reading(&routed_example());
    let (a, b) = (layers(&r)["Copper,L1,Top"].items.len(), layers(&image)["Copper,L1,Top"].items.len());
    assert_eq!(a, b);
    assert!(layers(&r).contains_key("NotFitted,Top") && !layers(&image).contains_key("NotFitted,Top"));
}

#[test]
fn a_part_without_a_place_on_the_board_is_named() {
    let mut p = routed_example();
    p.board.as_mut().unwrap().components.retain(|c| c.reference != "C1");
    let set = set(&p);
    assert!(set.report.notes.iter().any(|n| n == "Not in the file, as the board has no place for it: C1."), "{:?}", set.report.notes);
    assert!(read(&text(&set)).unwrap().parts.iter().all(|x| x.reference != "C1"));
}

#[test]
fn what_is_cut_out_is_in_the_profile() {
    let mut p = routed_example();
    p.board.as_mut().unwrap().add_cutout(Drawn::circle([46.0, 36.0], 4.0));
    let root = parse(&text(&set(&p))).unwrap();
    let profile = all(&root, "Profile");
    assert_eq!((profile.len(), profile[0].all("Polygon").count(), profile[0].all("Cutout").count()), (1, 1, 1));
    let hole = profile[0].child("Cutout").unwrap();
    assert!(!all(hole, "PolyStepCurve").is_empty(), "a circle stays one");
    assert!(all(hole, "PolyStepSegment").is_empty());
}

/// The routed example with four layers and a via from the first to the second.
fn four_layers() -> Project {
    let mut p = routed_example();
    let b = p.board.as_mut().unwrap();
    for (i, name) in ["In1.Cu", "In2.Cu"].iter().enumerate() {
        b.stackup.copper.insert(i + 1, CopperLayer { name: name.to_string(), ..b.stackup.copper[0].clone() });
    }
    b.tracks.iter_mut().filter(|t| t.layer == 1).for_each(|t| t.layer = 3);
    b.vias.iter_mut().for_each(|v| v.to = 3);
    b.zones.iter_mut().for_each(|z| z.layer = 3);
    b.vias.push(Via { id: "blind".into(), net: "GND".into(), x: 48.0, y: 20.0, diameter: 0.6, drill: 0.3, from: 0, to: 1, ..Default::default() });
    p
}

#[test]
fn holes_that_end_inside_the_board_have_a_layer_of_their_own() {
    let p = four_layers();
    let r = reading(&p);
    let l = layers(&r);
    let Form::Dot { x, y, r: radius } = l["Plated,1,2"].items[0].form else { panic!("a round hole") };
    assert_eq!((l["Plated,1,2"].items.len(), [x, y].map(|v| v.round()), radius), (1, [48.0, 22.0], 0.15));
    assert!(l["Plated,1,4"].items.len() > 10 && l.contains_key("Copper,L2,Inr"));
    // The stack is as thick as the board.
    let thick: f64 = r.stack.iter().map(|l| l.thickness).sum();
    assert!((thick - p.board.as_ref().unwrap().stackup.thickness).abs() < 1e-5, "{thick}");
}

#[test]
fn the_same_board_gives_the_same_file() {
    let p = routed_example();
    assert_eq!(text(&set(&p)), text(&set(&p)));
    assert_eq!(set(&p).uploads[0].name, "blinky-ipc2581.xml");
}

#[test]
fn a_file_needs_a_date() {
    let (preset, service) = find("generic", 2).unwrap();
    for date in [None, Some("yesterday"), Some("2026-12-30")] {
        let e = write_ipc2581(&routed_example(), preset, service, "blinky", date).err().unwrap();
        assert!(e.contains("when it was made"), "{e}");
    }
}

/// Needs `xmllint` and the schema of revision C, which is not ours to give away: its path goes in
/// `IPC2581_SCHEMA`. Without it there is nothing to test.
#[test]
#[ignore]
fn files_keep_to_the_schema() {
    let Ok(schema) = std::env::var("IPC2581_SCHEMA") else { return println!("IPC2581_SCHEMA is not set: nothing was tested") };
    let mut not_fitted = routed_example();
    change(&mut not_fitted, "R1", |r| {
        r.dnp = true;
        r.value = String::new();
        r.props.insert("lcsc".into(), "C 1\" <&é>".into());
        r.props.insert("mpn".into(), "x\ny".into());
    });
    let mut cut = routed_example();
    cut.board.as_mut().unwrap().add_cutout(Drawn::slot([30.0, 38.5], [38.0, 38.5], 1.5));
    cut.board.as_mut().unwrap().stackup.copper[0].name = String::new();
    let mut no_outline = routed_example();
    no_outline.board.as_mut().unwrap().outline.clear();
    let mut no_parts = routed_example();
    no_parts.board.as_mut().unwrap().components.clear();
    let mut nothing = no_parts.clone();
    let b = nothing.board.as_mut().unwrap();
    (b.tracks, b.vias, b.zones) = (vec![], vec![], vec![]);
    let dir = std::env::temp_dir().join(format!("electura-schema-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut wrong = String::new();
    for (name, p) in [("plain", routed_example()), ("four layers", four_layers()), ("not fitted", not_fitted), ("cut out", cut), ("no outline", no_outline), ("no parts", no_parts), ("nothing", nothing)] {
        let file = dir.join(format!("{name}.xml"));
        std::fs::write(&file, text(&set(&p))).unwrap();
        let out = std::process::Command::new("xmllint").args(["--noout", "--schema", &schema]).arg(&file).output().unwrap();
        if !out.status.success() {
            wrong += &format!("{name}:\n{}\n", String::from_utf8_lossy(&out.stderr));
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(wrong.is_empty(), "{wrong}");
}

#[test]
fn a_damaged_or_foreign_file_is_refused_with_words() {
    let whole = text(&set(&routed_example()));
    for (what, wrong) in [
        ("cut short", whole[..whole.len() / 2].to_string()),
        ("another format", "<svg/>".into()),
        ("a unit nobody knows", whole.replace("MILLIMETER", "FURLONG")),
        ("no number", whole.replacen("diameter=\"", "diameter=\"x", 1)),
    ] {
        let e = read(&wrong).expect_err(what);
        assert!(!e.is_empty(), "{what}");
    }
}

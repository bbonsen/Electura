//! Libraries, made here byte by byte.

use electura_altium::{cfb::Builder, import_library, File, Library};
use electura_core::{PadKind, PadShape, PinDir, PinType};

fn block(data: &[u8]) -> Vec<u8> {
    [&(data.len() as u32).to_le_bytes(), data].concat()
}

fn props(text: &str) -> Vec<u8> {
    block(&[text.as_bytes(), &[0]].concat())
}

fn pascal(text: &str) -> Vec<u8> {
    [&[text.len() as u8], text.as_bytes()].concat()
}

#[allow(clippy::too_many_arguments)]
/// A pin in its binary form. `flags`: the quarter it points to, 8 name shown, 16 number shown.
fn pin(unit: i16, mode: u8, electrical: u8, flags: u8, length: i16, at: [i16; 2], name: &str, number: &str) -> Vec<u8> {
    let mut b = vec![2, 0, 0, 0, 0];
    b.extend(unit.to_le_bytes());
    b.extend([mode, 0, 0, 0, 0]);
    b.extend(pascal(""));
    b.extend([1, electrical, flags]);
    [length, at[0], at[1]].iter().for_each(|v| b.extend(v.to_le_bytes()));
    b.extend([0; 4]);
    [name, number, "", "", ""].iter().for_each(|t| b.extend(pascal(t)));
    // The kind of the block is in the top byte of its length.
    let mut out = (b.len() as u32 | 1 << 24).to_le_bytes().to_vec();
    out.extend(b);
    out
}

fn read(c: Builder, name: &str) -> Library {
    import_library(&File { name, data: &c.finish() }).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_symbol_with_two_units_and_two_views() {
    let mut c = Builder::default();
    c.add(&["FileHeader"], props("|HEADER=Protel for Windows - Schematic Library Editor Binary File Version 5.0|WEIGHT=9|FONTIDCOUNT=1|SIZE1=10|FONTNAME1=Arial|COMPCOUNT=1|LIBREF0=OPA2"));
    let data = [
        props("|RECORD=1|LIBREFERENCE=OPA2|COMPONENTDESCRIPTION=Two amplifiers|PARTCOUNT=3|DISPLAYMODECOUNT=2|OWNERPARTID=-1"),
        pin(1, 0, 0, 2 | 8 | 16, 20, [-10, 0], "IN", "3"),
        pin(1, 0, 2, 8 | 16, 20, [30, 0], "OUT", "1"),
        pin(2, 0, 0, 2 | 8 | 16, 20, [-10, 0], "IN", "5"),
        pin(1, 1, 0, 2 | 8 | 16, 20, [-40, 0], "IN", "3"),
        props("|RECORD=14|OWNERPARTID=1|LOCATION.X=-10|LOCATION.Y=-20|CORNER.X=30|CORNER.Y=20|LINEWIDTH=1|ISSOLID=T|AREACOLOR=11599871"),
        props("|RECORD=34|OWNERPARTID=-1|TEXT=U?|NAME=Designator"),
        props("|RECORD=41|OWNERPARTID=-1|TEXT=LM358|NAME=Comment"),
        props("|RECORD=44"),
        props("|RECORD=45|OWNERINDEX=8|MODELNAME=SOIC8|MODELTYPE=PCBLIB|ISCURRENT=T"),
    ];
    c.add(&["OPA2", "Data"], data.concat());
    let l = read(c, "amps.SchLib");
    assert_eq!(l.symbols.len(), 2, "one for every view: {:?}", l.warnings);
    let s = &l.symbols[0];
    assert_eq!((s.id.as_str(), s.units, s.prefix.as_str(), s.description.as_str()), ("altium:OPA2", 2, "U", "Two amplifiers"));
    assert_eq!((s.props["value"].as_str(), s.props["footprint"].as_str()), ("LM358", "altium:SOIC8"));
    let of = |n: &str| s.pins.iter().find(|p| p.number == n).unwrap();
    // The end that is connected: 20 beyond the body.
    assert_eq!((of("3").x, of("3").y, of("3").dir, of("3").kind, of("3").unit), (-30.0, 0.0, PinDir::Right, PinType::Input, 1));
    assert_eq!((of("1").x, of("1").dir, of("1").kind), (50.0, PinDir::Left, PinType::Output));
    assert_eq!(of("5").unit, 2);
    assert_eq!(l.symbols[1].pins[0].x, -60.0);
}

fn mm(v: f64) -> [u8; 4] {
    ((v / 2.54e-6).round() as i32).to_le_bytes()
}

/// A pad with x to the right and y up.
fn pad(name: &str, on: u8, at: [f64; 2], size: [f64; 2], hole: f64, shape: u8, rot: f64) -> Vec<u8> {
    let mut b = vec![on, 0x0C, 0];
    b.extend([0xFF; 10]);
    [at[0], at[1], size[0], size[1], size[0], size[1], size[0], size[1], hole].iter().for_each(|v| b.extend(mm(*v)));
    b.extend([shape; 3]);
    b.extend(rot.to_le_bytes());
    b.extend([1, 0]);
    b.resize(114, 0);
    [vec![2], block(&pascal(name)), block(&[0]), block(&pascal("|&|0")), block(&[0]), block(&b), block(&[])].concat()
}

fn track(on: u8, a: [f64; 2], b: [f64; 2], width: f64) -> Vec<u8> {
    let mut r = vec![on, 0x0C, 0];
    r.extend([0xFF; 10]);
    [a[0], a[1], b[0], b[1], width].iter().for_each(|v| r.extend(mm(*v)));
    r.resize(49, 0);
    [vec![4], block(&r)].concat()
}

#[test]
fn a_footprint() {
    let mut c = Builder::default();
    c.add(&["FileHeader"], block(&pascal("PCB 6.0 Binary Library File")));
    c.add(&["Library", "Header"], vec![1, 0, 0, 0]);
    c.add(&["Library", "Data"], [props("|KIND=Protel_Advanced_PCB_Library|LAYER57NAME=Top Courtyard"), vec![1, 0, 0, 0], block(&pascal("DIL"))].concat());
    c.add(&["DIL", "Parameters"], props("|PATTERN=DIL|HEIGHT=100mil|DESCRIPTION=Two pins"));
    let data = [
        block(&pascal("DIL")),
        pad("1", 74, [-2.54, 1.0], [1.5, 1.5], 0.8, 2, 0.0),
        pad("2", 74, [2.54, 1.0], [2.0, 1.5], 0.8, 1, 90.0),
        pad("3", 1, [0.0, -3.0], [1.0, 0.5], 0.0, 2, 0.0),
        track(33, [-1.0, 0.0], [1.0, 0.0], 0.2),
        track(57, [-4.0, -4.0], [4.0, -4.0], 0.05),
    ];
    c.add(&["DIL", "Data"], data.concat());
    let l = read(c, "x.PcbLib");
    let fp = &l.footprints[0];
    assert_eq!((fp.id.as_str(), fp.description.as_str(), fp.pads.len()), ("altium:DIL", "Two pins", 3), "{:?}", l.warnings);
    let near = |a: f64, b: f64| (a - b).abs() < 1e-5;
    let [a, b, s] = &fp.pads[..] else { panic!() };
    assert!(near(a.x, -2.54) && near(a.y, -1.0) && near(a.drill.unwrap(), 0.8) && a.shape == PadShape::Rect && a.kind == PadKind::Through);
    assert!(b.shape == PadShape::Oval && near(b.rot.rem_euclid(180.0), 90.0) && near(b.w, 2.0));
    assert!(s.kind == PadKind::Smd && near(s.y, 3.0));
    let layers: Vec<&str> = fp.graphics.iter().map(|g| g.layer.as_str()).collect();
    assert_eq!(layers, ["silk", "courtyard"]);
}

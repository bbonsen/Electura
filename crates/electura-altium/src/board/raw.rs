//! What is in a board or in a library of footprints, as it stands in the file. Places are in
//! millimetres with y down; angles are Altium's: counter-clockwise, in degrees.

use crate::cfb::Compound;
use crate::notes::Notes;
use crate::record::{short_text, Blocks, Fields, Props, MM};
use std::collections::HashMap;

/// Most things on one board.
const MAX_ITEMS: usize = 1_000_000;
/// Most corners of one region.
const MAX_CORNERS: usize = 200_000;

pub mod layer {
    pub const TOP: u8 = 1;
    pub const BOTTOM: u8 = 32;
    pub const TOP_SILK: u8 = 33;
    pub const BOTTOM_SILK: u8 = 34;
    pub const FIRST_PLANE: u8 = 39;
    pub const LAST_PLANE: u8 = 54;
    pub const KEEPOUT: u8 = 56;
    pub const FIRST_MECHANICAL: u8 = 57;
    pub const LAST_MECHANICAL: u8 = 72;
    pub const MULTI: u8 = 74;
}

pub fn is_copper(l: u8) -> bool {
    (layer::TOP..=layer::BOTTOM).contains(&l) || is_plane(l)
}

pub fn is_plane(l: u8) -> bool {
    (layer::FIRST_PLANE..=layer::LAST_PLANE).contains(&l)
}

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub layer: u8,
    pub net: Option<usize>,
    /// The polygon this is a piece of.
    pub polygon: Option<usize>,
    pub component: Option<usize>,
    pub locked: bool,
    pub keepout: bool,
    /// What a keepout keeps out: 1 vias, 2 tracks, 4 the copper of polygons, 8 and 16 pads.
    pub keeps: u8,
    pub what: What,
}

#[derive(Clone, Debug, Default)]
pub enum What {
    /// Something that is only counted.
    #[default]
    Other,
    Track { a: [f64; 2], b: [f64; 2], width: f64 },
    Arc { c: [f64; 2], r: f64, from: f64, to: f64, width: f64 },
    Via { at: [f64; 2], diameter: f64, hole: f64, layers: [u8; 2], stacked: bool },
    Fill { a: [f64; 2], b: [f64; 2], rot: f64 },
    Text(Text),
    Region(Region),
    Pad(Box<Pad>),
    Body,
}

#[derive(Clone, Debug, Default)]
pub struct Text {
    pub at: [f64; 2],
    pub height: f64,
    pub rot: f64,
    pub mirrored: bool,
    pub stroke: f64,
    pub text: String,
    pub is_designator: bool,
    pub is_comment: bool,
    /// A font of the computer instead of Altium's own letters of lines.
    pub font: bool,
    /// Width and height of the text as Altium drew it.
    pub extent: Option<[f64; 2]>,
}

#[derive(Clone, Debug, Default)]
pub struct Region {
    pub outline: Vec<[f64; 2]>,
    /// The same with its arcs, of a cut-out of the board.
    pub drawn: Option<electura_core::shape::Drawn>,
    pub holes: Vec<Vec<[f64; 2]>>,
    /// 0 copper, 1 a hole in polygons, 2 dashed, 4 a cavity.
    pub kind: i64,
    pub board_cutout: bool,
}

/// One layer of a pad.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Land {
    pub w: f64,
    pub h: f64,
    /// 1 round, 2 rectangular, 3 octagonal, 9 rounded.
    pub shape: u8,
    /// Per cent of half the shorter side.
    pub radius: u8,
    /// The middle of the copper as seen from the hole, before the pad is turned; y down.
    pub offset: [f64; 2],
}

#[derive(Clone, Debug, Default)]
pub struct Pad {
    pub name: String,
    pub at: [f64; 2],
    pub rot: f64,
    pub top: Land,
    pub bottom: Land,
    /// The layers in between differ from the top.
    pub middle_differs: bool,
    pub hole: f64,
    pub plated: bool,
    /// 0 round, 1 square, 2 slot.
    pub hole_shape: u8,
    pub slot: f64,
    pub slot_rot: f64,
    /// Set by hand: how far paste and mask reach beyond the copper.
    pub paste: Option<f64>,
    pub mask: Option<f64>,
}

/// The items of a stream, whatever kinds they are.
pub fn items(data: &[u8], wide: &HashMap<usize, String>, notes: &mut Notes) -> Vec<Item> {
    let mut out = Vec::new();
    let mut b = Blocks::new(data);
    while let Some(kind) = b.byte() {
        if out.len() >= MAX_ITEMS {
            notes.say("There are more than a million things in one list of this board; the rest was not read.");
            break;
        }
        let item = match kind {
            2 => pad(&mut b),
            5 => {
                let body = b.next().map(|x| x.1);
                let after = b.text();
                body.and_then(|x| text(Fields(x), after.unwrap_or_default(), wide))
            }
            1 | 3 | 4 | 6 | 11 | 12 => b.next().and_then(|(_, x)| {
                let f = Fields(x);
                match kind {
                    1 => arc(f),
                    3 => via(f),
                    4 => track(f),
                    6 => fill(f),
                    11 => region(x, false),
                    _ => Some(Item { what: What::Body, ..common(f)? }),
                }
            }),
            _ => {
                b.cut = true;
                None
            }
        };
        match item {
            Some(i) => out.push(i),
            None if b.cut => break,
            None => notes.lost.add("damaged records of the board"),
        }
    }
    if b.cut {
        notes.say("A list of the board is cut off or has something unknown in it; what came before was read.");
    }
    out
}

/// The regions that keep the arcs of their outline.
pub fn shape_regions(data: &[u8], notes: &mut Notes) -> Vec<Item> {
    let mut out = Vec::new();
    let mut b = Blocks::new(data);
    while let Some(kind) = b.byte().filter(|_| out.len() < MAX_ITEMS) {
        match b.next().filter(|_| kind == 11) {
            Some((_, x)) => match region(x, true) {
                Some(i) => out.push(i),
                None => notes.lost.add("damaged records of the board"),
            },
            None => break,
        }
    }
    out
}

/// Older files do not say what a keepout keeps out: everything.
const KEEPS_ALL: u8 = 31;

/// What the keepout `f` keeps out, if it says so.
fn keeps(f: Fields, at: usize) -> u8 {
    f.u8(at).filter(|k| (1..=KEEPS_ALL).contains(k)).unwrap_or(KEEPS_ALL)
}

/// What all things begin with.
fn common(f: Fields) -> Option<Item> {
    let flags = f.u16(1)?;
    Some(Item {
        layer: f.u8(0)?,
        net: f.index(3),
        polygon: f.index(5),
        component: f.index(7),
        locked: flags & 0x04 == 0,
        keepout: flags & 0x200 != 0,
        keeps: KEEPS_ALL,
        what: What::Other,
    })
}

fn track(f: Fields) -> Option<Item> {
    Some(Item { what: What::Track { a: f.point(13)?, b: f.point(21)?, width: f.mm(29)? }, keeps: keeps(f, 45), ..common(f)? })
}

fn arc(f: Fields) -> Option<Item> {
    Some(Item { what: What::Arc { c: f.point(13)?, r: f.mm(21)?.abs(), from: f.f64(25)?, to: f.f64(33)?, width: f.mm(41)? }, keeps: keeps(f, 56), ..common(f)? })
}

fn via(f: Fields) -> Option<Item> {
    let diameter = f.mm(21)?;
    let stacked = f.u8(74).is_some_and(|m| m != 0) && (0..32).filter_map(|i| f.mm(75 + 4 * i)).any(|d| (d - diameter).abs() > 1e-6);
    Some(Item { what: What::Via { at: f.point(13)?, diameter, hole: f.mm(25)?, layers: [f.u8(29)?, f.u8(30)?], stacked }, ..common(f)? })
}

fn fill(f: Fields) -> Option<Item> {
    Some(Item { what: What::Fill { a: f.point(13)?, b: f.point(21)?, rot: f.f64(29)? }, ..common(f)? })
}

fn text(f: Fields, plain: String, wide: &HashMap<usize, String>) -> Option<Item> {
    let index = f.u32(115).map(|n| n as usize);
    let text = index.and_then(|i| wide.get(&i)).filter(|t| !t.is_empty()).cloned().unwrap_or(plain);
    let what = What::Text(Text {
        at: f.point(13)?,
        height: f.mm(21)?,
        rot: f.f64(27)?,
        mirrored: f.u8(35)? != 0,
        stroke: f.mm(36)?,
        text,
        is_comment: f.u8(40).unwrap_or(0) != 0,
        is_designator: f.u8(41).unwrap_or(0) != 0,
        font: f.u8(43) == Some(1),
        // Older records, which are shorter, have what was left there by another text.
        extent: f.u8(251).and(f.mm(124)).zip(f.mm(128)).map(|(w, h)| [w, h]),
    });
    Some(Item { what, ..common(f)? })
}

/// `round`: the corners are written with the arcs between them.
fn region(x: &[u8], round: bool) -> Option<Item> {
    let f = Fields(x);
    let mut item = common(f)?;
    let holes = usize::from(f.u16(14).unwrap_or(0));
    let size = f.u32(18)? as usize;
    let props = Props::parse(x.get(22..22usize.checked_add(size)?)?);
    let mut at = 22 + size;
    let board_cutout = props.yes("ISBOARDCUTOUT");
    let (outline, drawn) = if round {
        let n = f.u32(at)? as usize;
        at += 4;
        if n > MAX_CORNERS {
            return None;
        }
        // One more corner than there are: the first comes again at the end.
        let corners = (0..=n)
            .map(|i| {
                let p = at + 37 * i;
                Some(super::path::Corner { arc: f.u8(p)? != 0, at: f.point(p + 1)?, c: f.point(p + 9)?, r: f.mm(p + 17)?, from: f.f64(p + 21)?, to: f.f64(p + 29)? })
            })
            .collect::<Option<Vec<_>>>()?;
        at += 37 * (n + 1);
        // The last one is the first again.
        (super::path::outline(&corners), board_cutout.then(|| super::path::drawn(&corners[..n])))
    } else {
        (corners(f, &mut at)?, None)
    };
    let holes = (0..holes).map_while(|_| corners(f, &mut at)).filter(|h| h.len() >= 3).collect();
    if let Some(l) = props.get("V7_LAYER").and_then(layer_by_name) {
        item.layer = l;
    }
    item.keepout |= props.yes("KEEPOUT") || props.has("KEEPOUTRESTRICTIONS") && item.layer == layer::KEEPOUT;
    item.keeps = u8::try_from(props.int("KEEPOUTRESTRICTIONS")).ok().filter(|k| (1..=KEEPS_ALL).contains(k)).unwrap_or(KEEPS_ALL);
    item.what = What::Region(Region { outline, drawn, holes, kind: props.int("KIND"), board_cutout });
    Some(item)
}

fn corners(f: Fields, at: &mut usize) -> Option<Vec<[f64; 2]>> {
    let n = f.u32(*at)? as usize;
    if n > MAX_CORNERS {
        return None;
    }
    let from = *at + 4;
    *at = from + 16 * n;
    (0..n).map(|i| Some([f.f64(from + 16 * i)? * MM, -f.f64(from + 16 * i + 8)? * MM])).collect()
}

fn pad(b: &mut Blocks) -> Option<Item> {
    let name = short_text(b.next()?.1);
    b.next()?;
    b.next()?;
    b.next()?;
    let f = Fields(b.next()?.1);
    let more = Fields(b.next()?.1);
    let land = |w: usize, s: usize| Some(Land { w: f.mm(w)?, h: f.mm(w + 4)?, shape: f.u8(s)?, ..Default::default() });
    let (mut top, mut middle, mut bottom) = (land(21, 49)?, land(29, 50)?, land(37, 51)?);
    let mode = f.u8(62).unwrap_or(0);
    let mut inner_differs = false;
    if more.0.len() >= 596 {
        let offset = |i: usize| Some([more.mm(275 + 4 * i)?, -more.mm(403 + 4 * i)?]);
        let rounded = more.u8(531).unwrap_or(0) != 0;
        let add = |l: &mut Land, i: usize| {
            l.offset = offset(i).unwrap_or_default();
            if rounded && more.u8(532 + i) == Some(9) {
                (l.shape, l.radius) = (9, more.u8(564 + i).unwrap_or(0).min(100));
            }
        };
        add(&mut top, 0);
        add(&mut middle, 1);
        add(&mut bottom, 31);
        if mode == 2 {
            let inner = |i: usize| Some((more.mm(4 * i)?, more.mm(116 + 4 * i)?, more.u8(232 + i)?));
            inner_differs = (0..29).filter_map(inner).any(|(w, h, _)| (w - top.w).abs() > 1e-6 || (h - top.h).abs() > 1e-6);
        }
    }
    if mode == 0 {
        (middle, bottom) = (top, top);
    }
    let set = |mode: usize, value: usize| if f.u8(mode) == Some(2) { f.mm(value) } else { None };
    let pad = Pad {
        name,
        at: f.point(13)?,
        rot: f.f64(52)?,
        top,
        bottom,
        middle_differs: middle != top || inner_differs,
        hole: f.mm(45)?,
        plated: f.u8(60)? != 0,
        hole_shape: more.u8(262).unwrap_or(0),
        slot: more.mm(263).unwrap_or(0.0),
        slot_rot: more.f64(267).unwrap_or(0.0),
        paste: set(101, 86),
        mask: set(102, 90),
    };
    Some(Item { what: What::Pad(Box::new(pad)), ..common(f)? })
}

/// The number of a layer from its name in a property (`TOP`, `MID3`, `PLANE1`, `MECHANICAL13`).
pub fn layer_by_name(name: &str) -> Option<u8> {
    let name = name.trim().to_uppercase();
    let number = |p: &str| name.strip_prefix(p).and_then(|n| n.parse::<u8>().ok());
    Some(match name.as_str() {
        "TOP" => layer::TOP,
        "BOTTOM" => layer::BOTTOM,
        "TOPOVERLAY" => layer::TOP_SILK,
        "BOTTOMOVERLAY" => layer::BOTTOM_SILK,
        "TOPPASTE" => 35,
        "BOTTOMPASTE" => 36,
        "TOPSOLDER" => 37,
        "BOTTOMSOLDER" => 38,
        "DRILLGUIDE" => 55,
        "KEEPOUT" => layer::KEEPOUT,
        "DRILLDRAWING" => 73,
        "MULTILAYER" => layer::MULTI,
        _ => {
            if let Some(n) = number("MID").filter(|n| (1..=30).contains(n)) {
                n + 1
            } else if let Some(n) = number("PLANE").filter(|n| (1..=16).contains(n)) {
                layer::FIRST_PLANE + n - 1
            } else {
                // Higher ones have no number of the old kind; the last one stands for them.
                number("MECHANICAL").filter(|n| *n > 0).map(|n| layer::FIRST_MECHANICAL + n.min(16) - 1)?
            }
        }
    })
}

/// A board file.
#[derive(Default)]
pub struct Pcb {
    pub board: Props,
    pub nets: Vec<String>,
    pub components: Vec<Props>,
    pub polygons: Vec<Props>,
    pub classes: Vec<Props>,
    pub rules: Vec<Props>,
    pub pairs: Vec<Props>,
    pub items: Vec<Item>,
    pub dimensions: usize,
}

impl Pcb {
    pub fn read(data: &[u8], notes: &mut Notes) -> Result<Pcb, String> {
        if data.windows(8).take(64).any(|w| w == b"|RECORD=") || data.starts_with(b"|") {
            return Err("this board is in the text form of Altium. Save it as 'PCB Binary Files' there and import that file".into());
        }
        let c = Compound::open(data)?;
        let mut list = |name: &str, lead: usize| -> Result<Vec<Props>, String> {
            let Some(data) = c.data_of(name) else { return Ok(Vec::new()) };
            let data = data?;
            let mut blocks = Blocks::new(&data);
            let mut out = Vec::new();
            while !blocks.rest().is_empty() && out.len() < MAX_ITEMS {
                blocks.jump(lead);
                match blocks.next() {
                    Some((_, b)) => out.push(Props::parse(b)),
                    None => break,
                }
            }
            if blocks.cut {
                notes.say(format!("The list '{name}' of the board is cut off; what came before was read."));
            }
            Ok(out)
        };
        let board = list("Board6", 0)?.into_iter().reduce(|a, b| if a.is_empty() { b } else { a }).ok_or("there is no board in this file")?;
        let mut pcb = Pcb {
            board,
            nets: list("Nets6", 0)?.iter().map(|n| n.text("NAME").to_string()).collect(),
            components: list("Components6", 0)?,
            polygons: list("Polygons6", 0)?,
            classes: list("Classes6", 0)?,
            rules: list("Rules6", 2)?,
            pairs: list("DifferentialPairs6", 0)?,
            ..Default::default()
        };
        pcb.dimensions = c.stream(c.root(), "Dimensions6").map_or_else(|| c.folder(c.root(), "Dimensions6").and_then(|f| c.stream(f, "Header")), Some).and_then(Result::ok).and_then(|h| Fields(&h).u32(0)).unwrap_or(0) as usize;
        let wide = c.data_of("WideStrings6").transpose()?.map(|d| wide_strings(&d)).unwrap_or_default();
        for name in ["Pads6", "Vias6", "Tracks6", "Arcs6", "Fills6", "Texts6"] {
            if let Some(data) = c.data_of(name) {
                pcb.items.extend(items(&data?, &wide, notes));
            }
        }
        let regions = c.data_of("ShapeBasedRegions6").transpose()?.map(|d| shape_regions(&d, notes)).unwrap_or_default();
        if regions.is_empty() {
            if let Some(data) = c.data_of("Regions6") {
                pcb.items.extend(items(&data?, &wide, notes));
            }
        } else {
            pcb.items.extend(regions);
        }
        Ok(pcb)
    }

    pub fn net(&self, item: &Item) -> &str {
        item.net.and_then(|n| self.nets.get(n)).map_or("", String::as_str)
    }
}

/// Texts by their number: the number, how many bytes, and the characters.
fn wide_strings(data: &[u8]) -> HashMap<usize, String> {
    let mut out = HashMap::new();
    let mut at = 0;
    let f = Fields(data);
    while let (Some(index), Some(size)) = (f.u32(at), f.u32(at + 4)) {
        let Some(raw) = data.get(at + 8..at + 8 + size as usize) else { break };
        let units: Vec<u16> = raw.as_chunks().0.iter().map(|b| u16::from_le_bytes(*b)).take_while(|u| *u != 0).collect();
        out.insert(index as usize, String::from_utf16_lossy(&units));
        at += 8 + size as usize;
    }
    out
}

/// `ENCODEDTEXT0=82,49`: the same in a library.
pub fn encoded_texts(data: &[u8]) -> HashMap<usize, String> {
    let mut b = Blocks::new(data);
    let Some((_, block)) = b.next() else { return HashMap::new() };
    let props = Props::parse(block);
    let found = props.iter().filter_map(|(k, v)| Some((k.strip_prefix("ENCODEDTEXT")?.parse().ok()?, v)));
    found.map(|(i, v): (usize, &str)| (i, String::from_utf16_lossy(&v.split(',').filter_map(|n| n.trim().parse().ok()).collect::<Vec<u16>>()))).collect()
}

//! Libraries: symbols (.SchLib) and footprints (.PcbLib).

use crate::board::footprint::{self, Place};
use crate::board::raw::{self, layer};
use crate::cfb::{Compound, Folder};
use electura_core::inflate::unpack;
use crate::notes::Notes;
use crate::record::{short_text, Blocks, Fields, Props};
use crate::schematic::doc::kind;
use crate::schematic::{clean, graphics, prefix, symbol, Drawing, Frame, RawPin, Shape};
use crate::text;
use crate::{File, Library};
use std::collections::{BTreeMap, HashMap};

/// Most symbols or footprints that are taken from one library.
const MAX_ENTRIES: usize = 50_000;
/// Largest size of the side information of one pin.
const MAX_SIDE: usize = 1 << 16;

/// See [`crate::import_library`].
pub(crate) fn import(file: &File) -> Result<Library, String> {
    let c = Compound::open(file.data)?;
    let mut notes = Notes::default();
    let mut out = Library::default();
    if c.folder(c.root(), "Library").is_some() {
        footprints(&c, &mut out, &mut notes)?;
    } else if c.stream(c.root(), "FileHeader").is_some() {
        symbols(&c, &mut out, &mut notes)?;
    } else {
        return Err("this is not a library of Altium Designer (.SchLib or .PcbLib)".into());
    }
    if out.symbols.is_empty() && out.footprints.is_empty() {
        let why = notes.done().join(" ");
        return Err(format!("there is nothing in this library that Electura can use. {why}").trim_end().into());
    }
    out.warnings = notes.done();
    Ok(out)
}

fn symbols(c: &Compound, out: &mut Library, notes: &mut Notes) -> Result<(), String> {
    let header = c.stream(c.root(), "FileHeader").and_then(Result::ok).unwrap_or_default();
    let header = Blocks::new(&header).next().map(|(_, b)| Props::parse(b)).unwrap_or_default();
    if !header.text("HEADER").to_lowercase().contains("library") {
        return Err("this is a schematic (.SchDoc), not a library".into());
    }
    let font = |id: i64| (header.number(&format!("SIZE{}", id.max(1))).unwrap_or(10.0) * 0.8).clamp(1.0, 200.0);
    let (mut aliases, mut damaged) = (0, Vec::new());
    for (name, folder) in c.folders(c.root()).take(MAX_ENTRIES) {
        if c.stream(folder, "Redirection").is_some() {
            aliases += 1;
        }
        let Some(data) = c.stream(folder, "Data") else { continue };
        match data.ok().and_then(|d| one_symbol(c, folder, &d, &font, notes)) {
            Some(s) => out.symbols.extend(s),
            None => damaged.push(name.to_string()),
        }
    }
    notes.lost.many("second names of symbols", aliases);
    notes.about("Symbols that could not be read: ", &damaged, ".");
    Ok(())
}

/// The symbol of one folder, once for every way it can be shown.
fn one_symbol(c: &Compound, folder: Folder, data: &[u8], font: &dyn Fn(i64) -> f64, notes: &mut Notes) -> Option<Vec<electura_core::Symbol>> {
    let fractions = side(c, folder, "PinFrac");
    let texts = side(c, folder, "PinWideText");
    let mut head: Option<Props> = None;
    let mut modes: BTreeMap<i64, BTreeMap<u32, Drawing>> = BTreeMap::new();
    let (mut own, mut models): (Vec<(String, String)>, Vec<Props>) = Default::default();
    let mut reference = String::new();
    let mut pins = 0;
    let mut blocks = Blocks::new(data);
    let frame = Frame::default();
    for (mark, block) in blocks.by_ref() {
        if mark == 1 {
            let Some((mut pin, unit, mode)) = binary_pin(block) else {
                notes.lost.add("damaged pins");
                continue;
            };
            if let Some(f) = fractions.get(&pins).map(|f| Fields(f)) {
                let part = |at: usize| f64::from(f.i32(at).unwrap_or(0)) / 100_000.0;
                (pin.x, pin.y, pin.length) = (pin.x + part(0), pin.y + part(4), pin.length + part(8));
            }
            if let Some(t) = texts.get(&pins) {
                let units: Vec<u16> = t.as_chunks().0.iter().map(|p| u16::from_le_bytes(*p)).collect();
                let p = Props::parse(String::from_utf16_lossy(&units).as_bytes());
                if p.has("NAME") {
                    pin.name = String::from_utf8_lossy(&p.text("NAME").chars().filter_map(|c| u8::try_from(c).ok()).collect::<Vec<_>>()).into_owned();
                }
            }
            pins += 1;
            modes.entry(mode).or_default().entry(unit).or_default().add_pin(&pin, &frame, unit);
            continue;
        }
        let p = Props::parse(block);
        let (mode, unit) = (p.int("OWNERPARTDISPLAYMODE"), p.int("OWNERPARTID").clamp(0, 1000) as u32);
        match p.int("RECORD") {
            kind::COMPONENT if head.is_none() => head = Some(p),
            kind::DESIGNATOR => reference = p.text("TEXT").to_string(),
            kind::PARAMETER => own.push((p.text("NAME").to_string(), p.text("TEXT").to_string())),
            kind::IMPLEMENTATION if p.text("MODELTYPE").eq_ignore_ascii_case("PCBLIB") => models.push(p),
            kind::PIN => {
                pins += 1;
                modes.entry(mode).or_default().entry(unit).or_default().add_pin(&RawPin::from_props(&p), &frame, unit);
            }
            k => {
                let shown = |t| Some(t).filter(|t: &&str| !t.starts_with('='));
                let g = graphics(k, &p, &frame, unit, font(p.int("FONTID")), shown, &mut notes.simpler);
                if !g.is_empty() {
                    modes.entry(mode).or_default().entry(unit).or_default().graphics.extend(g);
                }
            }
        }
    }
    let head = head?;
    if blocks.cut {
        notes.say(format!("The symbol '{}' is cut off; what could be read is here.", head.text("LIBREFERENCE")));
    }
    let name = clean(head.text("LIBREFERENCE"));
    let own: Vec<(&str, &str)> = own.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let (value, mut props) = crate::schematic::values(&own, &name, &BTreeMap::new());
    if !value.is_empty() {
        props.insert("value".into(), value);
    }
    let model = models.iter().find(|m| m.yes("ISCURRENT")).or_else(|| models.first()).map(|m| m.text("MODELNAME").trim().to_string());
    if let Some(m) = model.filter(|m| !m.is_empty()) {
        props.insert("footprint".into(), crate::board::footprint_id(&m));
    }
    if modes.is_empty() {
        modes.insert(0, BTreeMap::new());
    }
    let first = modes.keys().next().copied().unwrap_or(0);
    let list = modes.into_iter().map(|(mode, drawings)| {
        let id = if mode == first { format!("altium:{name}") } else { format!("altium:{name} (view {})", mode + 1) };
        let shape = Shape {
            name: name.clone(),
            description: head.text("COMPONENTDESCRIPTION").to_string(),
            prefix: prefix(&reference),
            mode,
            units: (head.int("PARTCOUNT") - 1).clamp(1, 1000) as u32,
            drawings,
            ..Default::default()
        };
        let mut s = symbol(id, shape, &mut notes.simpler);
        s.category = String::new();
        s.props = props.clone();
        s
    });
    Some(list.collect())
}

/// What is kept of the pins beside them: a packed piece for every pin, by its number.
fn side(c: &Compound, folder: Folder, name: &str) -> HashMap<usize, Vec<u8>> {
    let mut out = HashMap::new();
    let Some(Ok(data)) = c.stream(folder, name) else { return out };
    for (_, block) in Blocks::new(&data).skip(1) {
        // A mark, the number as a text, and the packed bytes behind their length.
        let Some((0xD0, rest)) = block.split_first().map(|(m, r)| (*m, r)) else { continue };
        let id = short_text(rest);
        let at = 1 + usize::from(rest.first().copied().unwrap_or(0));
        let size = Fields(rest).u32(at).unwrap_or(0) as usize;
        let packed = rest.get(at + 4..at.saturating_add(4).saturating_add(size));
        if let (Ok(n), Some(plain)) = (id.trim().parse(), packed.and_then(|p| unpack(p, MAX_SIDE))) {
            out.insert(n, plain);
        }
    }
    out
}

/// A pin as numbers: the pin, its unit and the way of showing it belongs to.
fn binary_pin(block: &[u8]) -> Option<(RawPin, u32, i64)> {
    let f = Fields(block);
    if f.i32(0)? != 2 {
        return None;
    }
    let unit = f.i16(5)?.clamp(0, 1000) as u32;
    let mode = i64::from(f.u8(7)?);
    let mut at = 12;
    let mut next_text = || {
        let t = short_text(block.get(at..)?);
        at += 1 + usize::from(*block.get(at)?);
        Some((t, at))
    };
    let (_, after) = next_text()?;
    let [electrical, flags] = [f.u8(after + 1)?, f.u8(after + 2)?];
    let number = |n: usize| f.i16(after + 3 + 2 * n).map(f64::from);
    let (length, x, y) = (number(0)?, number(1)?, number(2)?);
    at = after + 13;
    let mut next_text = || {
        let t = short_text(block.get(at..)?);
        at += 1 + usize::from(*block.get(at)?);
        Some(t)
    };
    let (name, designator) = (next_text()?, next_text()?);
    let pin = RawPin {
        x,
        y,
        length,
        flags: i64::from(flags),
        electrical: i64::from(electrical),
        inner_edge: i64::from(f.u8(8)?),
        outer_edge: i64::from(f.u8(9)?),
        name,
        number: designator,
        hidden_net: String::new(),
    };
    Some((pin, unit, mode))
}

fn footprints(c: &Compound, out: &mut Library, notes: &mut Notes) -> Result<(), String> {
    // What the mechanical layers are called.
    let board = c.data_of("Library").transpose()?.unwrap_or_default();
    let props = Blocks::new(&board).next().map(|(_, b)| Props::parse(b)).unwrap_or_default();
    let names: BTreeMap<u8, String> = (1..=82).filter_map(|n| Some((n, props.get(&format!("LAYER{n}NAME"))?.to_string()))).collect();
    let (mut damaged, mut bare) = (Vec::new(), Vec::new());
    for (folder_name, folder) in c.folders(c.root()).take(MAX_ENTRIES) {
        if matches!(folder_name, "Library" | "FileVersionInfo" | "Textures" | "ModelsNoEmbed" | "Models" | "PadViaLibrary" | "LayerKindMapping" | "ComponentParamsTOC") {
            continue;
        }
        let Some(data) = c.stream(folder, "Data") else { continue };
        let Ok(data) = data else {
            damaged.push(folder_name.to_string());
            continue;
        };
        let params = c.stream(folder, "Parameters").and_then(Result::ok).and_then(|p| Blocks::new(&p).next().map(|(_, b)| Props::parse(b))).unwrap_or_default();
        let wide = c.stream(folder, "WideStrings").and_then(Result::ok).map(|w| raw::encoded_texts(&w)).unwrap_or_default();
        let mut blocks = Blocks::new(&data);
        let short = blocks.text().unwrap_or_default();
        let name = [params.text("PATTERN"), &short, folder_name].into_iter().map(str::trim).find(|n| !n.is_empty()).unwrap_or("unnamed").to_string();
        let items = raw::items(blocks.rest(), &wide, notes);
        let list: Vec<&raw::Item> = items.iter().collect();
        let mut made = footprint::footprint(crate::board::footprint_id(&name), &name, &list, &Place::default(), &names, notes);
        footprint::vias_to_pads(&mut made);
        let copper = made.loose.iter().filter(|i| raw::is_copper(i.layer) || i.layer == layer::MULTI).count();
        notes.lost.many("copper of footprints that is not part of a pad", copper);
        notes.lost.many("keepouts and cut-outs of footprints", made.loose.len() - copper);
        let mut fp = made.footprint;
        fp.description = text::name(params.text("DESCRIPTION"));
        if !fp.pads.is_empty() || !fp.graphics.is_empty() {
            out.footprints.push(fp);
        } else {
            bare.push(name);
        }
    }
    notes.about("Footprints without pads and without a drawing that Electura has, left out: ", &bare, ".");
    notes.about("Footprints that could not be read: ", &damaged, ".");
    Ok(())
}

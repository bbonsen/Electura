//! The symbols of a design. Altium keeps a full copy of the symbol with every part that is placed,
//! so equal ones have to be found again.

use super::shapes::{RawPin, Frame};
use crate::notes::Count;
use electura_core::{Graphic, Pin, PinType, Symbol};
use std::collections::BTreeMap;

/// What one unit of a symbol looks like.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub pins: Vec<Pin>,
    pub graphics: Vec<Graphic>,
    /// How many pins show their name and their number.
    pub names: usize,
    pub numbers: usize,
}

impl Drawing {
    pub fn add_pin(&mut self, raw: &RawPin, frame: &Frame, unit: u32) {
        self.pins.push(raw.pin(frame, unit));
        if !raw.is_hidden() {
            self.names += usize::from(raw.shows_name() && !raw.name.trim().is_empty());
            self.numbers += usize::from(raw.shows_number());
        }
    }

    fn same(&self, other: &Drawing) -> bool {
        self.pins == other.pins && self.graphics == other.graphics
    }
}

/// A symbol as one part or one library entry has it. Unit 0 is what all units share.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub name: String,
    pub library: String,
    pub description: String,
    pub prefix: String,
    pub mode: i64,
    pub units: u32,
    pub drawings: BTreeMap<u32, Drawing>,
}

struct Variant {
    id: String,
    shape: Shape,
    /// The units that some part shows. What a part keeps of the units it does not show may be old.
    seen: Vec<u32>,
}

#[derive(Default)]
pub struct Bank {
    by_key: BTreeMap<(String, i64), Vec<Variant>>,
}

/// A name for a part of an id.
pub fn clean(name: &str) -> String {
    let name: String = name.trim().chars().map(|c| if c.is_control() || c == ':' { '_' } else { c }).collect();
    if name.is_empty() { "unnamed".to_string() } else { name }
}

impl Bank {
    /// The id of the symbol that looks like `shape` where a part shows its `unit`.
    pub fn id(&mut self, shape: Shape, unit: u32) -> String {
        let name = clean(&shape.name);
        let list = self.by_key.entry((name.to_lowercase(), shape.mode)).or_default();
        let empty = Drawing::default();
        let of = |s: &Shape, u: u32| s.drawings.get(&u).cloned().unwrap_or_default();
        let fits = |v: &Variant| {
            of(&v.shape, 0).same(&of(&shape, 0)) && (!v.seen.contains(&unit) || v.shape.drawings.get(&unit).unwrap_or(&empty).same(shape.drawings.get(&unit).unwrap_or(&empty)))
        };
        if let Some(v) = list.iter_mut().find(|v| fits(v)) {
            if !v.seen.contains(&unit) {
                v.seen.push(unit);
                v.shape.drawings.insert(unit, of(&shape, unit));
            }
            v.shape.units = v.shape.units.max(shape.units);
            return v.id.clone();
        }
        let mode = if shape.mode == 0 { String::new() } else { format!(" (view {})", shape.mode + 1) };
        let more = if list.is_empty() { String::new() } else { format!("~{}", list.len() + 1) };
        let id = format!("altium:{name}{mode}{more}");
        list.push(Variant { id: id.clone(), shape, seen: vec![unit] });
        id
    }

    /// The nets that hidden pins of a symbol are on.
    pub fn hidden_nets(&self, id: &str) -> Vec<String> {
        let shapes = self.by_key.values().flatten().filter(|v| v.id == id).flat_map(|v| v.shape.drawings.values());
        shapes.flat_map(|d| &d.pins).filter(|p| p.hidden && p.kind == PinType::PowerIn).map(|p| p.name.clone()).collect()
    }

    pub fn finish(self, simpler: &mut Count) -> BTreeMap<String, Symbol> {
        self.by_key.into_values().flatten().map(|v| (v.id.clone(), symbol(v.id, v.shape, simpler))).collect()
    }
}

/// The finished symbol.
pub fn symbol(id: String, shape: Shape, simpler: &mut Count) -> Symbol {
    let drawings: Vec<Drawing> = shape.drawings.into_values().collect();
    let shown = drawings.iter().flat_map(|d| &d.pins).filter(|p| !p.hidden && !p.name.is_empty()).count();
    let (names, numbers) = drawings.iter().fold((0, 0), |(a, b), d| (a + d.names, b + d.numbers));
    let all = drawings.iter().flat_map(|d| &d.pins).filter(|p| !p.hidden).count();
    if names > 0 {
        simpler.many("pins that hide their name", shown.saturating_sub(names));
    }
    if numbers > 0 {
        simpler.many("pins that hide their number", all.saturating_sub(numbers));
    }
    let (mut pins, mut graphics) = (Vec::new(), Vec::new());
    for d in drawings {
        pins.extend(d.pins);
        graphics.extend(d.graphics);
    }
    Symbol {
        name: id.strip_prefix("altium:").unwrap_or(&id).to_string(),
        id,
        prefix: if shape.prefix.is_empty() { "U".into() } else { shape.prefix },
        description: shape.description,
        keywords: String::new(),
        category: clean(&shape.library),
        units: shape.units.max(1),
        power: false,
        hide_pin_names: names == 0,
        hide_pin_numbers: numbers == 0,
        pins,
        graphics,
        props: BTreeMap::new(),
    }
}

/// The letters a reference starts with.
pub fn prefix(reference: &str) -> String {
    reference.chars().take_while(|c| !c.is_ascii_digit() && *c != '?').collect::<String>().trim().to_string()
}

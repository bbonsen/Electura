//! A schematic for a board that comes without one. In Electura the schematic says what is
//! connected, so every component gets a box with its pads as pins and the names of their nets.

use super::raw::{Pcb, What};
use crate::notes::Notes;
use crate::schematic::prefix;
use electura_core::{Block, Fill, Graphic, Label, LabelKind, Part, Pin, PinDir, PinType, Project, Sheet, Symbol};
use std::collections::{BTreeMap, BTreeSet};

/// Components on one sheet.
const ON_A_SHEET: usize = 60;
const LENGTH: f64 = 20.0;
const WIDTH: f64 = 60.0;

pub fn schematic(pcb: &Pcb, project: &mut Project, notes: &mut Notes) {
    let names = super::import::known_names(pcb);
    let mut pads: Vec<BTreeMap<String, String>> = vec![BTreeMap::new(); pcb.components.len()];
    let mut unnamed = 0;
    for i in &pcb.items {
        let (What::Pad(p), Some(c)) = (&i.what, i.component) else { continue };
        let net = pcb.net(i);
        let number = p.name.trim();
        if number.is_empty() {
            unnamed += usize::from(!net.is_empty());
        } else if let Some(c) = pads.get_mut(c) {
            let old = c.entry(number.to_string()).or_default();
            if old.is_empty() {
                *old = net.to_string();
            }
        }
    }
    let mut taken = BTreeSet::new();
    let with_pads: Vec<usize> = (0..pads.len()).filter(|i| !pads[*i].is_empty() && !names[*i].is_empty() && taken.insert(names[*i].clone())).collect();
    let sheets = with_pads.len().div_ceil(ON_A_SHEET);
    let (mut parts, mut labels) = (0, 0);
    let mut made: Vec<Sheet> = Vec::new();
    for (n, group) in with_pads.chunks(ON_A_SHEET).enumerate() {
        let mut sheet = if sheets == 1 { Sheet::new("s1", "Main") } else { Sheet::new(&format!("s{}", n + 2), &format!("Components {}", n + 1)) };
        let (mut x, mut y, mut wide) = (200.0, 100.0, 0.0f64);
        for i in group {
            let c = &pcb.components[*i];
            let numbers: Vec<&String> = pads[*i].keys().collect();
            let symbol = boxed(&numbers, &names[*i]);
            let rows = numbers.len().div_ceil(2) as f64;
            if y + rows * 10.0 > 1100.0 && y > 100.0 {
                (x, y) = (x + wide, 100.0);
                wide = 0.0;
            }
            parts += 1;
            let part = Part {
                id: format!("p{parts}"),
                symbol: symbol.id.clone(),
                x,
                y,
                unit: 1,
                reference: names[*i].clone(),
                value: comment(pcb, *i),
                props: BTreeMap::from([("footprint".to_string(), super::footprint_id(c.text("PATTERN")))]),
                ..Default::default()
            };
            for pin in &symbol.pins {
                let net = crate::text::name(&pads[*i][&pin.number]);
                if !net.is_empty() {
                    labels += 1;
                    let (lx, ly) = part.transform(pin.x, pin.y);
                    let rot = if pin.dir == PinDir::Right { 180 } else { 0 };
                    sheet.labels.push(Label { id: format!("l{labels}"), x: lx, y: ly, rot, text: net, kind: LabelKind::Global, ..Default::default() });
                }
            }
            project.symbols.insert(symbol.id.clone(), symbol);
            sheet.parts.push(part);
            wide = wide.max(340.0);
            y += rows * 10.0 + 40.0;
        }
        made.push(sheet);
    }
    if sheets > 1 {
        let mut main = Sheet::new("s1", "Main");
        for (n, s) in made.iter().enumerate() {
            let (x, y) = (100.0 + 260.0 * (n % 4) as f64, 100.0 + 140.0 * (n / 4) as f64);
            main.blocks.push(Block { id: format!("b{}", n + 1), x, y, w: 180.0, h: 80.0, name: s.name.clone(), sheet: s.id.clone(), pins: Vec::new() });
        }
        made.insert(0, main);
    }
    if !made.is_empty() {
        project.sheets = made;
        project.root = "s1".into();
    }
    notes.say("There was no schematic with this board: one was made from it, with a box for every component and the nets as names, so that no connection is lost.");
    if unnamed > 0 {
        notes.lost.many("nets of pads without a number", unnamed);
    }
}

fn comment(pcb: &Pcb, component: usize) -> String {
    let texts = pcb.items.iter().filter(|i| i.component == Some(component));
    texts.filter_map(|i| if let What::Text(t) = &i.what { Some(t) } else { None }).find(|t| t.is_comment && !t.text.starts_with('.')).map_or(String::new(), |t| t.text.trim().to_string())
}

/// A box with these pins, half of them on each side.
fn boxed(numbers: &[&String], reference: &str) -> Symbol {
    let rows = numbers.len().div_ceil(2);
    // By the names of the pins, so that equal boxes are one symbol.
    let list = numbers.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(" ");
    let short: String = list.chars().take(40).collect();
    let sum = list.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    let name = if short.len() < list.len() { format!("Box {} pins {sum:08x}", numbers.len()) } else { format!("Box {short}") };
    let letters = prefix(reference);
    let pins = numbers
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let left = i < rows;
            let y = 10.0 * if left { i } else { i - rows } as f64;
            let (x, dir) = if left { (-LENGTH, PinDir::Right) } else { (WIDTH + LENGTH, PinDir::Left) };
            Pin { number: n.to_string(), name: String::new(), x, y, length: LENGTH, dir, kind: PinType::Passive, unit: 0, ..Default::default() }
        })
        .collect();
    Symbol {
        id: format!("altium-box:{letters}:{name}"),
        name,
        prefix: if letters.is_empty() { "U".into() } else { letters },
        units: 1,
        hide_pin_names: true,
        pins,
        graphics: vec![Graphic::Rect { x: 0.0, y: -10.0, w: WIDTH, h: rows as f64 * 10.0 + 10.0, fill: Fill::Body, unit: 0 }],
        ..Default::default()
    }
}

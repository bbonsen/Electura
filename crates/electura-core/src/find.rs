//! Finding things in the schematic: a part by reference, value or part number, a net by any of its
//! names, a note, a sub-sheet. Looks through every use of every sheet, so a part on a sheet that is
//! used twice is found by both of its references.

use crate::bus;
use crate::model::*;
use crate::netlist::{effective_ref, natural_cmp, netlist};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum HitKind {
    Part,
    Net,
    Sheet,
    Note,
}

/// Something that was found, with where to look for it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub kind: HitKind,
    /// What it is called: `R12`, `+5V`, the line of a note.
    pub text: String,
    /// What else tells it apart, such as the value of a part.
    pub detail: String,
    /// Sheet instance key (see [`path_key`]), and the readable name of that place.
    pub path: String,
    pub place: String,
    /// Sheet id.
    pub sheet: Id,
    pub x: f64,
    pub y: f64,
    /// The item to select there.
    pub item: Id,
    /// Name of the net, for a net.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// The best matches first.
    pub hits: Vec<Hit>,
    /// How many there are, when `hits` holds only the first of them.
    pub total: usize,
}

struct Query {
    text: String,
    words: Vec<String>,
}

impl Query {
    /// How well something matches: 0 is its whole name, 3 only something said about it. None when a
    /// word of the query is not in it.
    fn score(&self, names: &[&str], about: &[&str]) -> Option<u8> {
        let names: Vec<String> = names.iter().map(|s| s.to_lowercase()).collect();
        let about: Vec<String> = about.iter().map(|s| s.to_lowercase()).collect();
        if !self.words.iter().all(|w| names.iter().chain(&about).any(|s| s.contains(w))) {
            return None;
        }
        let best = |s: &String| match () {
            _ if *s == self.text => 0,
            _ if s.starts_with(&self.text) => 1,
            _ if s.contains(&self.text) => 2,
            _ => 3,
        };
        Some(names.iter().map(best).min().unwrap_or(3))
    }
}

/// Look for `query` on all sheets, without regard to case. With several words, all of them must
/// match, wherever they stand: `100n 0603` finds the capacitors of that value and size.
pub fn find(project: &Project, query: &str, limit: usize) -> Found {
    let text = query.trim().to_lowercase();
    let q = Query { words: text.split_whitespace().map(str::to_string).collect(), text };
    if q.words.is_empty() {
        return Found::default();
    }
    let list = netlist(project);
    // Per sheet instance and net the items on it, in the order of their keys.
    let mut on_net: BTreeMap<(&str, usize), Vec<&str>> = BTreeMap::new();
    for (key, &net) in &list.item_nets {
        let mut parts = key.split('|');
        if let (Some(path), Some(item)) = (parts.next(), parts.next()) {
            on_net.entry((path, net)).or_default().push(item);
        }
    }

    let mut out: Vec<(u8, usize, Hit)> = Vec::new();
    for (order, inst) in list.instances.iter().enumerate() {
        let Some(sheet) = project.sheet(&inst.sheet) else { continue };
        let mut add = |score: u8, kind, text: &str, detail: String, at: (f64, f64), item: &str, net: Option<String>| {
            let hit = Hit {
                kind,
                text: text.to_string(),
                detail,
                path: inst.key.clone(),
                place: inst.name.clone(),
                sheet: inst.sheet.clone(),
                x: at.0,
                y: at.1,
                item: item.to_string(),
                net,
            };
            out.push((score, order, hit));
        };

        for part in &sheet.parts {
            let sym = project.symbols.get(&part.symbol);
            if sym.is_some_and(|s| s.power) {
                continue; // it stands for its net
            }
            let own = effective_ref(project, &inst.key, part);
            // The '#' of a flag means nothing to a reader; its value does.
            let (name, value) = if own.starts_with('#') { (part.value.as_str(), "") } else { (own, part.value.as_str()) };
            let about: Vec<&str> = part.props.values().map(String::as_str).chain(sym.map(|s| s.name.as_str())).collect();
            let Some(score) = q.score(&[name, value], &about) else { continue };
            // Say what matched when neither the reference nor the value shows it.
            let because = part.props.values().filter(|_| score == 3).find(|v| q.words.iter().any(|w| v.to_lowercase().contains(w)));
            let detail: Vec<&str> = [value].into_iter().chain(because.map(String::as_str)).filter(|s| !s.is_empty()).collect();
            let unit = match sym {
                Some(s) if s.units > 1 => char::from_u32(64 + part.unit).map(String::from).unwrap_or_default(),
                _ => String::new(),
            };
            add(score, HitKind::Part, &format!("{name}{unit}"), detail.join(" · "), (part.x, part.y), &part.id, None);
        }

        for (&(_, index), items) in on_net.range((inst.key.as_str(), 0)..=(inst.key.as_str(), usize::MAX)) {
            let net = &list.nets[index];
            // What the net is called on this sheet, with where.
            let labels = sheet.labels.iter().filter(|l| items.contains(&l.id.as_str())).map(|l| (l.text.trim(), (l.x, l.y), l.id.as_str()));
            let supplies = sheet.parts.iter().filter(|p| items.contains(&p.id.as_str()) && project.symbols.get(&p.symbol).is_some_and(|s| s.power));
            let supplies = supplies.map(|p| (if p.value.trim().is_empty() { net.name.as_str() } else { p.value.trim() }, (p.x, p.y), p.id.as_str()));
            let named: Vec<(&str, (f64, f64), &str)> = labels.chain(supplies).collect();
            // A generated name repeats a part's: it only counts when it is asked for as such.
            if !net.named && !q.text.starts_with("net-") {
                continue;
            }
            let best = named.iter().filter_map(|n| Some((q.score(&[n.0], &[])?, *n))).min_by_key(|(score, _)| *score);
            let Some(score) = q.score(&[&net.name], &[]).into_iter().chain(best.map(|b| b.0)).min() else { continue };
            let spot = best.map(|b| b.1).or(named.first().copied()).or_else(|| {
                let wire = sheet.wires.iter().find(|w| items.contains(&w.id.as_str())).map(|w| ("", ((w.x1 + w.x2) / 2.0, (w.y1 + w.y2) / 2.0), w.id.as_str()));
                let part = || sheet.parts.iter().find(|p| items.contains(&p.id.as_str())).map(|p| ("", (p.x, p.y), p.id.as_str()));
                let block = || sheet.blocks.iter().find(|b| items.contains(&b.id.as_str())).map(|b| ("", (b.x, b.y), b.id.as_str()));
                wire.or_else(part).or_else(block)
            });
            let Some((label, at, item)) = spot else { continue };
            let pins = match net.nodes.len() {
                1 => "1 pin".to_string(),
                n => format!("{n} pins"),
            };
            let detail = if label.is_empty() || label == net.name { pins } else { format!("here {label} · {pins}") };
            add(score, HitKind::Net, &net.name, detail, at, item, Some(net.name.clone()));
        }

        // A bus is several nets, so it is on none of them.
        for l in sheet.labels.iter().filter(|l| bus::is_bus(l.text.trim())) {
            if let Some(score) = q.score(&[l.text.trim()], &[]) {
                add(score, HitKind::Net, l.text.trim(), "bus".into(), (l.x, l.y), &l.id, None);
            }
        }
        for b in &sheet.blocks {
            let child = project.sheet(&b.sheet).map_or("", |s| s.name.as_str());
            if let Some(score) = q.score(&[&b.name, child], &[]) {
                let detail = if child == b.name { "sub-sheet".to_string() } else { format!("sub-sheet {child}") };
                add(score, HitKind::Sheet, &b.name, detail, (b.x + b.w / 2.0, b.y + b.h / 2.0), &b.id, None);
            }
        }
        for t in &sheet.texts {
            if let Some(score) = q.score(&[&t.text], &[]) {
                let line = t.text.lines().find(|l| q.words.iter().any(|w| l.to_lowercase().contains(w))).unwrap_or(&t.text);
                add(score, HitKind::Note, line.trim(), "note".into(), (t.x, t.y), &t.id, None);
            }
        }
        for d in &sheet.drawings {
            let words = d.words();
            let Some((score, text)) = words.iter().filter_map(|w| Some((q.score(&[&w.text], &[])?, &w.text))).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)) else { continue };
            let line = text.lines().find(|l| q.words.iter().any(|w| l.to_lowercase().contains(w))).unwrap_or(text);
            let [x1, y1, x2, y2] = d.bounds();
            let what = if matches!(d.shape, crate::drawing::SheetShape::Table(_)) { "table" } else { "text box" };
            add(score, HitKind::Note, line.trim(), what.into(), ((x1 + x2) / 2.0, (y1 + y2) / 2.0), &d.id, None);
        }
    }
    out.sort_by(|a, b| (a.0, a.2.kind).cmp(&(b.0, b.2.kind)).then_with(|| natural_cmp(&a.2.text, &b.2.text)).then(a.1.cmp(&b.1)));
    let total = out.len();
    Found { hits: out.into_iter().take(limit).map(|x| x.2).collect(), total }
}

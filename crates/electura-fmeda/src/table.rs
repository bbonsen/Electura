//! Failure rates from a table of the user: of the manufacturer, or out of a handbook they own.
//!
//! CSV with a line of titles. Each line names what it is for in one of the columns `ref`, `part`
//! (manufacturer's part number, LCSC number or value) or `class` (a kind of component), the most
//! exact one that fits counts. `rate` is in FIT. `mode` and `share` give one failure mode; a line
//! without anything to say what it is for continues the one above it. `source` says where the
//! numbers are from.

use crate::classes::{class, CLASSES};
use crate::draft::{entry, fitted, identity};
use electura_core::netlist::{netlist, Component};
use electura_core::safety::*;
use electura_core::Project;
use serde::Serialize;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    /// References that got their numbers from the table.
    pub filled: Vec<String>,
    /// What the table has lines for that no part uses.
    pub unused: Vec<String>,
}

#[derive(Default, Debug)]
struct Entry {
    reference: String,
    part: String,
    class: String,
    rate: Option<f64>,
    source: String,
    modes: Vec<(String, f64)>,
}

/// Cells of a CSV file. The separator is what the line of titles has more of.
fn cells(text: &str) -> (Vec<Vec<String>>, char) {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or("");
    let count = |c: char| first.matches(c).count();
    let separator = [';', '\t', ','].into_iter().max_by_key(|c| count(*c)).unwrap_or(',');
    let (mut rows, mut row, mut field, mut quoted) = (vec![], vec![], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' if quoted || field.trim().is_empty() => quoted = !quoted,
            c if c == separator && !quoted => row.push(std::mem::take(&mut field).trim().to_string()),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut field).trim().to_string());
                rows.push(std::mem::take(&mut row));
            }
            c => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field.trim().to_string());
        rows.push(row);
    }
    (rows, separator)
}

fn number(text: &str, separator: char) -> Option<f64> {
    let text = text.trim().trim_end_matches('%').trim();
    // Where the comma does not separate cells, it may be the decimal sign.
    let text = if separator == ',' { text.to_string() } else { text.replace(',', ".") };
    text.parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0)
}

fn read(text: &str) -> Result<Vec<Entry>, String> {
    let (rows, separator) = cells(text);
    let head: Vec<String> = rows.first().ok_or("the table is empty")?.iter().map(|h| h.to_lowercase()).collect();
    let find = |names: &[&str]| head.iter().position(|h| names.contains(&h.split(['(', ',', '[']).next().unwrap_or("").trim()));
    let (by_ref, by_part, by_class) = (find(&["ref", "reference", "designator"]), find(&["part", "part number", "mpn", "value"]), find(&["class", "kind"]));
    let (rate, mode, share, source) = (find(&["rate", "fit", "failure rate"]), find(&["mode", "failure mode"]), find(&["share", "distribution"]), find(&["source"]));
    if by_ref.is_none() && by_part.is_none() && by_class.is_none() {
        return Err("the table needs a column 'ref', 'part' or 'class' in its first line".into());
    }
    if rate.is_none() && mode.is_none() {
        return Err("the table needs a column 'rate' (in FIT) or 'mode' in its first line".into());
    }
    if mode.is_some() != share.is_some() {
        return Err("the columns 'mode' and 'share' (in %) belong together".into());
    }
    let mut all: Vec<Entry> = vec![];
    for (i, row) in rows.iter().enumerate().skip(1) {
        let line = i + 1;
        let at = |c: Option<usize>| c.and_then(|c| row.get(c)).map_or("", String::as_str);
        if row.iter().all(String::is_empty) {
            continue;
        }
        let (r, p, c) = (at(by_ref), at(by_part), at(by_class));
        let new = !(r.is_empty() && p.is_empty() && c.is_empty());
        if new && all.last().is_none_or(|e| (e.reference.as_str(), e.part.as_str(), e.class.as_str()) != (r, p, c)) {
            let known = CLASSES.iter().find(|k| k.id == c || k.name.eq_ignore_ascii_case(c));
            if !c.is_empty() && known.is_none() {
                return Err(format!("line {line}: there is no kind of component '{c}'"));
            }
            all.push(Entry { reference: r.into(), part: p.into(), class: known.map_or(String::new(), |k| k.id.into()), ..Entry::default() });
        }
        let e = all.last_mut().ok_or_else(|| format!("line {line} does not say what it is for"))?;
        let read = |c: Option<usize>, what: &str| match at(c) {
            "" => Ok(None),
            t => number(t, separator).map(Some).ok_or_else(|| format!("line {line}: '{t}' is no {what}")),
        };
        if let Some(x) = read(rate, "failure rate")? {
            if e.rate.is_some_and(|old| old != x) {
                return Err(format!("line {line}: a second failure rate for the same part"));
            }
            e.rate = Some(x);
        }
        if !at(source).is_empty() {
            e.source = at(source).into();
        }
        if !at(mode).is_empty() {
            let x = read(share, "share")?.ok_or_else(|| format!("line {line}: the failure mode '{}' has no share", at(mode)))?;
            if e.modes.iter().any(|m| m.0.eq_ignore_ascii_case(at(mode))) {
                return Err(format!("line {line}: the failure mode '{}' is there twice", at(mode)));
            }
            e.modes.push((at(mode).into(), x));
        }
    }
    if all.is_empty() {
        return Err("the table has no lines below its titles".into());
    }
    Ok(all)
}

fn label(e: &Entry) -> String {
    [&e.reference, &e.part, &e.class].into_iter().find(|s| !s.is_empty()).cloned().unwrap_or_default()
}

/// How exactly a line fits a component; larger is better.
fn fits(e: &Entry, c: &Component, of: Option<&SafetyPart>) -> usize {
    let same = |key: &str| c.props.get(key).is_some_and(|v| v.eq_ignore_ascii_case(&e.part));
    if !e.reference.is_empty() {
        return if e.reference.eq_ignore_ascii_case(&c.reference) { 4 } else { 0 };
    }
    if !e.part.is_empty() {
        return if same("mpn") || same("lcsc") {
            3
        } else if c.value.eq_ignore_ascii_case(&e.part) {
            2
        } else {
            0
        };
    }
    usize::from(of.is_some_and(|p| p.class == e.class))
}

/// Take rates and failure modes from a table. `name` stands as their source where a line has none.
/// Failure modes that keep their name keep what was judged about them.
pub fn import(project: &mut Project, text: &str, name: &str) -> Result<Imported, String> {
    let table = read(text)?;
    let components = netlist(project).components;
    // Classes have to be known before lines can be found by them.
    crate::draft::draft(project, &crate::draft::DraftOptions::default())?;
    let safety = project.safety.as_mut().ok_or("no FMEDA")?;
    let mut out = Imported::default();
    let mut used = vec![false; table.len()];
    for c in fitted(&components) {
        let Some((key, part)) = entry(safety, c) else { continue };
        let best = table.iter().enumerate().map(|(i, e)| (fits(e, c, Some(part)), i)).filter(|b| b.0 > 0).max_by_key(|b| (b.0, std::cmp::Reverse(b.1)));
        let Some((_, i)) = best else { continue };
        used[i] = true;
        let e = &table[i];
        let part = safety.parts.get_mut(&key).ok_or("entry")?;
        if let Some(rate) = e.rate {
            part.rate = Some(rate);
        }
        if !e.modes.is_empty() {
            let before = std::mem::take(&mut part.modes);
            part.modes = e
                .modes
                .iter()
                .map(|(name, share)| FailureMode {
                    name: name.clone(),
                    share: *share,
                    effects: before.iter().find(|m| m.name.eq_ignore_ascii_case(name)).map(|m| m.effects.clone()).unwrap_or_default(),
                })
                .collect();
        }
        let source = if e.source.is_empty() { name } else { &e.source };
        // A table with only one of both leaves the other as it was, and says so.
        part.source = match (e.rate.is_some(), e.modes.is_empty(), class(&part.class)) {
            (true, true, Some(k)) if !k.modes_of.is_empty() && !part.modes.is_empty() => format!("{source}; failure modes: {}, \"{}\"", crate::classes::MODE_SOURCE, k.modes_of),
            (false, false, _) if part.rate.is_some() => {
                let start = format!("{source} (failure modes); rate: ");
                if part.source.starts_with(&start) { part.source.clone() } else { start + &part.source }
            }
            _ => source.to_string(),
        };
        // A rate that still comes from the handbook goes on following the mission.
        if e.rate.is_some() {
            part.basis = RateBasis::Table;
        }
        part.checked = identity(c);
        out.filled.push(c.reference.clone());
    }
    out.unused = table.iter().zip(used).filter(|(_, u)| !u).map(|(e, _)| label(e)).collect();
    Ok(out)
}

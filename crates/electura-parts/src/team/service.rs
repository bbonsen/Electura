//! A web service in the format of KiCad's HTTP libraries
//! (dev-docs.kicad.org/en/apis-and-binding/http-libraries).
//!
//! The service is asked for its categories, for the parts in each, and for each part that did not come
//! whole with that list. [`begin`] gives the first request, [`read`] reads a reply and says what to ask
//! next; the host sends the requests and adds the token.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{Approved, Collector, Column, Library, Manifest, MOST_PARTS};
use crate::source::{Kind, Problem};

const MOST_CATEGORIES: usize = 5_000;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum What {
    /// Is there such a service?
    Root,
    Categories,
    List,
    Part,
}

/// One request.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Ask {
    pub what: What,
    /// What comes after the address of the service.
    pub path: String,
    /// Name of the category a list or part belongs to.
    #[serde(default)]
    pub category: String,
}

/// What a reply brought.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub parts: Vec<Approved>,
    pub next: Vec<Ask>,
    pub notes: Vec<String>,
}

/// The address of a service as its requests need it, with the version at the end: people copy it with
/// and without.
pub fn address(text: &str) -> Result<String, String> {
    let bare = text.trim().trim_end_matches('/');
    let bare = bare.strip_suffix("/categories.json").unwrap_or(bare);
    let Some((_, host)) = bare.split_once("://").filter(|(s, h)| matches!(s.to_ascii_lowercase().as_str(), "https" | "http") && !h.is_empty() && !h.starts_with('/')) else {
        return Err("Give the address of the service, such as https://parts.example.com/kicad-api.".into());
    };
    if bare.contains(['?', '#', '\\']) || bare.contains(char::is_whitespace) {
        return Err("The address of the service ends before any ? or #.".into());
    }
    let version = host.rsplit_once('/').is_some_and(|(_, last)| last.strip_prefix('v').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())));
    Ok(if version { bare.to_string() } else { format!("{bare}/v1") })
}

pub fn begin() -> Vec<Ask> {
    vec![Ask { what: What::Root, path: String::new(), category: String::new() }]
}

/// An id as one step of an address. Dots alone would lead to another place.
fn step(id: &str) -> Option<String> {
    let fits = !id.is_empty() && id.len() <= 200 && !id.chars().all(|c| c == '.');
    fits.then(|| id.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect())
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn failed(message: impl Into<String>) -> Problem {
    Problem { kind: Kind::Failed, message: message.into(), retry_after: None }
}

/// Read a reply of the service.
pub fn read(ask: &Ask, status: u16, body: &str) -> Result<Answer, Problem> {
    match status {
        200 => {}
        401 | 403 => return Err(Problem { kind: Kind::Key, message: "The service wants a token, or does not accept the one it has.".into(), retry_after: None }),
        429 => return Err(Problem { kind: Kind::Limit, message: "The service takes no more requests for now.".into(), retry_after: None }),
        404 if ask.what == What::Root => return Err(failed("There is no library at this address. It should be what KiCad calls root_url.")),
        s => return Err(failed(format!("The service answered with {s}."))),
    }
    let other = || failed("What answers at this address is no library in KiCad's format.");
    let json: Value = serde_json::from_str(body).map_err(|_| other())?;
    let mut out = Answer::default();
    let list = || json.as_array().ok_or_else(other);
    match ask.what {
        What::Root => {
            if !json.as_object().is_some_and(|o| o.contains_key("categories") && o.contains_key("parts")) {
                return Err(other());
            }
            out.next.push(Ask { what: What::Categories, path: "categories.json".into(), category: String::new() });
        }
        What::Categories => {
            for c in list()?.iter().take(MOST_CATEGORIES) {
                match step(&text(c.get("id"))) {
                    Some(id) => out.next.push(Ask { what: What::List, path: format!("parts/category/{id}.json"), category: text(c.get("name")) }),
                    None => out.notes.push(format!("The category {} has no id and is left out.", text(c.get("name")))),
                }
            }
        }
        What::List => {
            for p in list()?.iter().take(MOST_PARTS) {
                let Some(id) = step(&text(p.get("id"))) else {
                    out.notes.push(format!("A part in {} has no id and is left out.", ask.category));
                    continue;
                };
                // Some services send whole parts with the list; then there is nothing more to ask.
                match p.as_object().filter(|o| o.contains_key("symbolIdStr") && o.get("fields").is_some_and(|f| f.as_object().is_some_and(|f| !f.is_empty()))) {
                    Some(whole) => out.parts.extend(part(whole, &ask.category)),
                    None => out.next.push(Ask { what: What::Part, path: format!("parts/{id}.json"), category: ask.category.clone() }),
                }
            }
        }
        What::Part => out.parts.push(json.as_object().and_then(|o| part(o, &ask.category)).ok_or_else(other)?),
    }
    Ok(out)
}

/// A part as the service describes it.
fn part(o: &Map<String, Value>, category: &str) -> Option<Approved> {
    let plan = Manifest::default();
    let id = text(o.get("id"));
    let mut cells: Vec<(Column, String)> = vec![
        (Column::Name, text(o.get("name"))),
        (Column::Symbol, text(o.get("symbolIdStr"))),
        (Column::Description, text(o.get("description"))),
        (Column::Keywords, text(o.get("keywords"))),
    ];
    let mut number = None;
    for (name, field) in o.get("fields").and_then(Value::as_object).into_iter().flatten().take(200) {
        let value = text(field.get("value").or(Some(field)));
        match Column::titled(name, &plan) {
            Column::Number => number = Some(value).filter(|v| !v.is_empty()),
            // What stands at the part itself counts before a field that repeats it.
            c @ (Column::Name | Column::Description | Column::Keywords | Column::Symbol) if cells.iter().any(|(k, t)| *k == c && !t.is_empty()) => {}
            c => cells.push((c, value)),
        }
    }
    // The number people know it by, else the one the service does.
    cells.push((Column::Number, number.unwrap_or(id)));
    let mut one = Collector::new("", &plan);
    one.add(cells.iter().map(|(c, t)| (c, t.as_str())), category, "").ok()?;
    one.library.parts.pop()
}

/// Put what the replies brought together: each number once.
pub fn join(name: &str, parts: Vec<Approved>, mut notes: Vec<String>) -> Result<Library, String> {
    if parts.is_empty() {
        return Err(format!("There are no parts in this library. {}", notes.first().map_or("", String::as_str)).trim_end().to_string());
    }
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    let mut kept = Vec::with_capacity(parts.len());
    for p in parts.into_iter().take(MOST_PARTS) {
        match seen.insert(crate::part::plain(&p.number), p.name.clone()) {
            None => kept.push(p),
            // The same part can stand in several categories.
            Some(first) if first == p.name => {}
            Some(first) => notes.push(format!("{first} and {} have the same number {}; the first one counts.", p.name, p.number)),
        }
    }
    notes.truncate(50);
    Ok(Library { name: name.trim().chars().take(100).collect(), parts: kept, notes })
}

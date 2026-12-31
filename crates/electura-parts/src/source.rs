//! One interface for every source: what it is, how it is asked, how its replies are read.
//!
//! Nothing here has a key in it. A [`Request`] is what the host sends, [`Access`] says to which address
//! a request may go and where the host puts the key.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cost::Need;
use crate::part::{plain, Found};

mod digikey;
mod lcsc;
mod mouser;
mod octopart;

pub use lcsc::search_url as lcsc_search_url;

/// The sources, in the order they are shown.
pub const SOURCES: &[&dyn Source] = &[&lcsc::Lcsc, &mouser::Mouser, &digikey::DigiKey, &octopart::Octopart];

/// The properties of a part that hold an order number; each has the id of its source.
pub const NUMBER_PROPS: &[&str] = &["lcsc", "mouser", "digikey"];

/// Offers the user has from elsewhere, see [`crate::list`].
pub const LIST: &str = "list";

pub fn source(id: &str) -> Result<&'static dyn Source, String> {
    SOURCES.iter().copied().find(|s| s.info().id == id).ok_or_else(|| format!("there is no part source '{id}'"))
}

/// The name of a source as people know it.
pub fn name_of(id: &str) -> &str {
    match SOURCES.iter().find(|s| s.info().id == id) {
        Some(s) => s.info().name,
        None if id == LIST => "Price list",
        None => id,
    }
}

/// May prices of this source be written to a file?
pub fn may_keep(id: &str) -> bool {
    source(id).map_or(true, |s| s.info().keep)
}

pub trait Source: Sync {
    fn info(&self) -> &'static Info;
    /// Look for parts by words or a part number.
    fn search(&self, query: &str, place: &Place) -> Request;
    /// Ask for the offers of these part numbers, in as few requests as the service allows.
    fn lookup(&self, numbers: &[String], place: &Place) -> Vec<Request>;
    /// Read a good reply. With `all` every way a part is packed is an offer of its own, for working out
    /// costs; without, each part is there once, for a list to choose from.
    fn read(&self, json: &Value, all: bool) -> Result<Vec<Found>, Problem>;
    /// What a reply says went wrong, when it says so in its own way.
    fn problem(&self, _status: u16, _json: &Value) -> Option<Problem> {
        None
    }
}

/// What a person has to know about a source. All of it is shown in the interface.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub id: &'static str,
    pub name: &'static str,
    /// Where a found part comes from, shown with the results.
    pub about: &'static str,
    /// Why it cannot be used yet; the interface leaves such a source out.
    pub closed: Option<&'static str>,
    pub access: Access,
    /// The fields of its key; none when it needs no key.
    pub key: &'static [KeyField],
    /// How to get a key, step by step.
    pub steps: &'static [&'static str],
    /// The page to begin at.
    pub key_page: &'static str,
    /// Prices depend on the country and currency asked for. Else the service decides.
    pub place: bool,
    pub per_minute: u32,
    pub per_day: Option<u32>,
    /// Its prices may be written to a file.
    pub keep: bool,
    /// What its terms ask of the user, in short, and where they are.
    pub terms: &'static str,
    pub terms_page: &'static str,
}

#[derive(Serialize, Debug)]
pub struct KeyField {
    /// `id` or `secret`, see [`Auth`].
    pub name: &'static str,
    pub label: &'static str,
}

/// Where requests with the key may go.
#[derive(Serialize, Debug, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct Access {
    /// Scheme and host. No request to another one gets the key.
    pub origin: &'static str,
    /// What the path begins with.
    pub path: &'static str,
    pub auth: Auth,
}

/// How a service wants its key.
#[derive(Serialize, Debug, Clone, Copy)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "kind")]
pub enum Auth {
    None,
    /// The secret is a parameter of the address.
    Query { name: &'static str },
    /// Id and secret are exchanged for a token that is good for a while (OAuth 2, client credentials).
    /// The token goes in the header `authorization`, the id in `id_header`.
    Token { url: &'static str, scope: Option<&'static str>, id_header: Option<&'static str> },
}

/// What the host sends. The host adds the key.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Request {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub body: Option<String>,
}

impl Request {
    fn get(url: String) -> Request {
        Request { method: "GET".into(), url, headers: vec![], body: None }
    }
    fn post(url: &str, body: &Value) -> Request {
        Request { method: "POST".into(), url: url.into(), headers: vec![("content-type".into(), "application/json".into())], body: Some(body.to_string()) }
    }
}

/// For whom the prices are.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct Place {
    /// ISO 3166 code of two letters.
    pub country: Option<String>,
    /// ISO 4217 code of three letters.
    pub currency: Option<String>,
}

impl Place {
    fn code(text: &Option<String>, letters: usize) -> Option<String> {
        text.as_deref().map(str::trim).filter(|c| c.len() == letters && c.bytes().all(|b| b.is_ascii_alphabetic())).map(str::to_uppercase)
    }
    fn country(&self) -> Option<String> {
        Place::code(&self.country, 2)
    }
    fn currency(&self) -> Option<String> {
        Place::code(&self.currency, 3)
    }
}

/// Why there are no parts, for the interface to say and to act on.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub kind: Kind,
    pub message: String,
    /// In seconds, when the service says so.
    pub retry_after: Option<u64>,
}

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// The service does not accept the key.
    Key,
    /// No more requests for now.
    Limit,
    Failed,
}

impl Problem {
    fn new(kind: Kind, message: impl Into<String>) -> Problem {
        Problem { kind, message: message.into(), retry_after: None }
    }
}

/// What the host got back.
#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub status: u16,
    #[serde(default)]
    pub body: String,
    /// The header `retry-after`.
    #[serde(default)]
    pub retry_after: Option<String>,
    /// The time, which only the host knows.
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub all: bool,
}

/// Read any reply of a source: the parts in it, or what went wrong in plain words.
pub fn read(source: &dyn Source, reply: &Reply) -> Result<Vec<Found>, Problem> {
    let info = source.info();
    let json: Option<Value> = serde_json::from_str(&reply.body).ok();
    let wait = reply.retry_after.as_deref().and_then(|s| s.trim().parse().ok());
    let own = json.as_ref().and_then(|j| source.problem(reply.status, j));
    if own.is_none() && (200..300).contains(&reply.status) {
        let json = json.ok_or_else(|| Problem::new(Kind::Failed, format!("{} answered with something that is not a list of parts.", info.name)))?;
        let mut parts = source.read(&json, reply.all)?;
        for p in &mut parts {
            *p = std::mem::take(p).tidy();
            p.source = info.id.into();
            p.date.clone_from(&reply.date);
        }
        return Ok(parts);
    }
    let mut problem = own.unwrap_or_else(|| match reply.status {
        401 => Problem::new(Kind::Key, format!("{} does not accept the key.", info.name)),
        403 if !info.key.is_empty() => Problem::new(Kind::Key, format!("{} refuses the request: the key may not be active yet, or not be meant for the part search.", info.name)),
        429 => Problem::new(Kind::Limit, format!("{} takes no more requests for now.", info.name)),
        s if s >= 500 => Problem::new(Kind::Failed, format!("{} has a problem of its own ({s}). Try again later.", info.name)),
        s => Problem::new(Kind::Failed, format!("{} refuses the request ({s}).", info.name)),
    });
    problem.retry_after = problem.retry_after.or(wait);
    if let (Kind::Limit, Some(s)) = (problem.kind, problem.retry_after) {
        problem.message += &match s {
            0..=90 => format!(" Try again in {s} seconds."),
            91..=5400 => format!(" Try again in {} minutes.", s.div_ceil(60)),
            _ => format!(" Try again in {} hours.", s.div_ceil(3600)),
        };
    }
    Err(problem)
}

/// What to ask a source for, so that every line has its offers: the order number where there is one,
/// else the manufacturer's part number. Each number once.
pub fn numbers(source: &str, needs: &[Need]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for need in needs {
        let number = need.numbers.get(source).or_else(|| Some(&need.mpn).filter(|m| !m.is_empty()));
        if let Some(n) = number.map(|n| n.trim()).filter(|n| !n.is_empty() && !out.iter().any(|o| plain(o) == plain(n))) {
            out.push(n.to_string());
        }
    }
    out
}

// ---- reading JSON ------------------------------------------------------------------------------------

/// Text or a number as text, trimmed; empty for everything else.
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// A count, given as a number or as digits with or without separators.
fn count(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64().or_else(|| n.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64)),
        Value::String(s) => {
            let digits: String = s.trim().chars().filter(|c| !matches!(c, ',' | '.' | ' ' | '\'' | '\u{a0}' | '\u{202f}')).collect();
            (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok()).flatten()
        }
        _ => None,
    }
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn percent_encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// At most so many characters.
fn cut(s: &str, most: usize) -> String {
    s.trim().chars().take(most).collect()
}

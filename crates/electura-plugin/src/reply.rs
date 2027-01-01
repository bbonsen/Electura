//! What a plugin gives back, checked before anything is done with it.
//!
//! An answer is an object; every field may be left out:
//!
//! | Field | What happens |
//! |---|---|
//! | `message` | a short note to the user |
//! | `findings` | the result of a check, or what a command found |
//! | `view` | what its panel shows, as a list of [`Control`]s |
//! | `propose` | `{title, summary?, project}`: a changed design, shown as a proposal |
//! | `next` | one of `{fetch}`, `{save}`, `{open}`: something only the host can do |
//! | `keep` | given back with the event that tells how `next` went |
//!
//! Text is text: it is shown letter by letter and never read as HTML.

use crate::manifest::{hidden, May};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Findings that are shown; further ones are counted.
const MOST_FINDINGS: usize = 500;
const MOST_CONTROLS: usize = 200;
const MOST_ROWS: usize = 1000;
const MOST_COLUMNS: usize = 20;
const MOST_OPTIONS: usize = 500;
/// Letters in a message, a cell, a label.
const LINE: usize = 400;
const PARAGRAPH: usize = 4000;
/// Bytes of a file to save, or of the body of a request.
const MOST_SAVED: usize = 32 * 1024 * 1024;
const MOST_SENT: usize = 4 * 1024 * 1024;
const MOST_KEPT: usize = 4 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Reply {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub findings: Option<Vec<Finding>>,
    /// How many findings were left out because there are too many.
    #[serde(skip_deserializing, skip_serializing_if = "is_zero")]
    pub more_findings: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<Vec<Control>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub propose: Option<Propose>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<Next>,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub keep: Value,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub severity: Severity,
    pub message: String,
    /// The reference of the part it is about: `R1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// Or the net.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// A piece of a panel. There is no other way to show something.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Control {
    Heading { text: String },
    Text {
        text: String,
        #[serde(default)]
        tone: Tone,
    },
    Table { columns: Vec<String>, rows: Vec<Vec<String>> },
    Number {
        id: String,
        label: String,
        value: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
    },
    Line { id: String, label: String, value: String },
    Switch { id: String, label: String, value: bool },
    Choice { id: String, label: String, value: String, options: Vec<Choose> },
    Button {
        id: String,
        label: String,
        /// The one most people will press.
        #[serde(default)]
        primary: bool,
    },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    #[default]
    Plain,
    Muted,
    Warning,
    Error,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Choose {
    pub value: String,
    pub label: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Propose {
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub project: Map<String, Value>,
}

/// Something the host does for the plugin, and then calls it again.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Next {
    Fetch(Fetch),
    Save(Save),
    Open(Open),
}

/// A request to one of the hosts the plugin may reach: a GET, or with a `body` a POST.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fetch {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// `accept`, `content-type` or `authorization`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<(String, String)>,
}

/// A text file for the user to save where they want.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Save {
    pub name: String,
    pub text: String,
}

/// A text file for the user to pick.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Open {
    /// Without the dot: `csv`.
    pub extensions: Vec<String>,
    /// What kind of file is wanted: "Table of positions".
    pub title: String,
}

/// Headers a request may have.
pub const HEADERS: &[&str] = &["accept", "content-type", "authorization"];

/// On whose account the plugin was called.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Cause {
    /// The user pressed something, or what came of that.
    User,
    /// The design changed, or a panel came into view. Nothing may open or happen on its own then.
    Change,
}

fn clean(text: &mut String, most: usize) {
    if text.chars().any(|c| hidden(c) && c != '\n') {
        *text = text.chars().map(|c| if c == '\t' { ' ' } else { c }).filter(|c| !hidden(*c) || *c == '\n').collect();
    }
    if let Some((at, _)) = text.char_indices().nth(most) {
        text.truncate(at);
        text.push('…');
    }
}

fn line(text: &mut String) {
    if text.contains(['\n', '\r']) {
        *text = text.split(['\n', '\r']).filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join(" ");
    }
    clean(text, LINE);
}

fn is_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 60 || !id.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)) {
        return Err(format!("the id '{}' has other characters than letters, digits, - _ and .", id.chars().take(60).collect::<String>().escape_debug()));
    }
    Ok(())
}

impl Control {
    fn check(&mut self) -> Result<(), String> {
        match self {
            Control::Heading { text } => line(text),
            Control::Text { text, .. } => clean(text, PARAGRAPH),
            Control::Table { columns, rows } => {
                if columns.len() > MOST_COLUMNS || rows.len() > MOST_ROWS || rows.iter().any(|r| r.len() > columns.len()) {
                    return Err(format!("a table has more than {MOST_COLUMNS} columns or {MOST_ROWS} rows, or a row that is longer than the heading"));
                }
                columns.iter_mut().chain(rows.iter_mut().flatten()).for_each(line);
            }
            Control::Number { id, label, unit, .. } => {
                is_id(id)?;
                line(label);
                unit.iter_mut().for_each(line);
            }
            Control::Line { id, label, value } => {
                is_id(id)?;
                line(label);
                line(value);
            }
            Control::Switch { id, label, .. } | Control::Button { id, label, .. } => {
                is_id(id)?;
                line(label);
            }
            Control::Choice { id, label, options, .. } => {
                is_id(id)?;
                line(label);
                if options.len() > MOST_OPTIONS {
                    return Err(format!("a choice has more than {MOST_OPTIONS} options"));
                }
                options.iter_mut().for_each(|o| line(&mut o.label));
            }
        }
        Ok(())
    }
}

impl Next {
    fn check(&mut self, may: &May) -> Result<(), String> {
        match self {
            Next::Fetch(f) => {
                if may.network.is_empty() {
                    return Err("it wants to use the internet, which it did not ask you for".into());
                }
                if f.url.len() > 8000 || f.body.as_ref().is_some_and(|b| b.len() > MOST_SENT) || f.headers.len() > HEADERS.len() {
                    return Err("its request is too large".into());
                }
                if let Some((h, _)) = f.headers.iter().find(|(n, v)| !HEADERS.contains(&n.to_ascii_lowercase().as_str()) || v.chars().any(char::is_control)) {
                    return Err(format!("its request has the header '{}', which plugins may not set", h.chars().take(40).collect::<String>().escape_debug()));
                }
            }
            Next::Save(s) => {
                if !may.files {
                    return Err("it wants to save a file, which it did not ask you for".into());
                }
                if s.text.len() > MOST_SAVED {
                    return Err("the file it wants to save is too large".into());
                }
                s.name = file_name(&s.name)?;
            }
            Next::Open(o) => {
                if !may.files {
                    return Err("it wants to open a file, which it did not ask you for".into());
                }
                line(&mut o.title);
                if o.extensions.is_empty() || o.extensions.len() > 10 || o.extensions.iter().any(|e| e.is_empty() || e.len() > 12 || !e.bytes().all(|c| c.is_ascii_alphanumeric())) {
                    return Err("it wants to open a file and does not say which kinds".into());
                }
            }
        }
        Ok(())
    }
}

/// A name to propose for a file: nothing of a path, and nothing a system starts as a program.
pub fn file_name(name: &str) -> Result<String, String> {
    let name: String = name.chars().filter(|c| !hidden(*c)).map(|c| if "/\\:*?\"<>|".contains(c) { '-' } else { c }).take(100).collect();
    let name = name.trim_matches([' ', '.', '-']).to_string();
    const TEXT: &[&str] = &["txt", "csv", "tsv", "md", "json", "xml", "html", "svg", "net", "dxf", "gbr", "drl", "ipc", "pos", "rpt", "log", "yaml", "yml", "toml", "ini", "tex", "cir", "lib", "electura"];
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && TEXT.contains(&ext.to_ascii_lowercase().as_str()) => Ok(name),
        _ => Err(format!("it wants to save '{name}'. A plugin may save text files only, with one of these endings: {}", TEXT.join(", "))),
    }
}

/// Check an answer against what the plugin may do. The result holds nothing that was not looked at.
pub fn check(reply: Value, may: &May, cause: Cause) -> Result<Reply, String> {
    let mut r: Reply = match reply {
        Value::Null => Reply::default(),
        v if !v.is_object() => return Err("it gave an answer that cannot be read: it is no object".into()),
        v => serde_json::from_value(v).map_err(|e| {
            let mut why = e.to_string();
            line(&mut why);
            format!("it gave an answer that cannot be read: {why}")
        })?,
    };
    if cause == Cause::Change && (r.message.is_some() || r.propose.is_some() || r.next.is_some()) {
        return Err("it wants to do something although nobody asked it to: messages, proposals, files and requests belong to a command or a button".into());
    }
    r.message.iter_mut().for_each(line);
    if let Some(list) = &mut r.findings {
        r.more_findings = list.len().saturating_sub(MOST_FINDINGS);
        list.truncate(MOST_FINDINGS);
        for f in list {
            line(&mut f.message);
            f.part.iter_mut().chain(f.net.iter_mut()).for_each(line);
        }
    }
    if let Some(view) = &mut r.view {
        if view.len() > MOST_CONTROLS {
            return Err(format!("its panel has more than {MOST_CONTROLS} pieces"));
        }
        view.iter_mut().try_for_each(Control::check)?;
    }
    if let Some(p) = &mut r.propose {
        if !may.propose {
            return Err("it wants to change the design, which it did not ask you for".into());
        }
        line(&mut p.title);
        clean(&mut p.summary, PARAGRAPH);
    }
    if let Some(n) = &mut r.next {
        n.check(may)?;
        if r.propose.is_some() {
            return Err("it gives a proposal and wants to go on at the same time".into());
        }
    }
    if !r.keep.is_null() && serde_json::to_string(&r.keep).map_or(true, |t| t.len() > MOST_KEPT) {
        return Err("it wants to keep too much".into());
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn may(v: Value) -> May {
        serde_json::from_value(v).unwrap()
    }
    fn refused(reply: Value, m: Value, why: &str) {
        let e = check(reply, &may(m), Cause::User).unwrap_err();
        assert!(e.contains(why), "{why}: {e}");
    }

    #[test]
    fn nothing_is_done_without_permission() {
        let all = json!({ "read": true, "propose": true, "files": true, "network": ["example.com"] });
        for (reply, lacks, why) in [
            (json!({ "propose": { "title": "x", "project": {} } }), "propose", "change the design"),
            (json!({ "next": { "save": { "name": "a.txt", "text": "" } } }), "files", "save a file"),
            (json!({ "next": { "open": { "extensions": ["csv"], "title": "x" } } }), "files", "open a file"),
            (json!({ "next": { "fetch": { "url": "https://example.com/" } } }), "network", "use the internet"),
        ] {
            check(reply.clone(), &may(all.clone()), Cause::User).unwrap();
            let mut less = all.clone();
            less.as_object_mut().unwrap().remove(lacks);
            refused(reply.clone(), less, why);
            assert!(check(reply, &may(all.clone()), Cause::Change).unwrap_err().contains("nobody asked"), "a check or a panel does nothing on its own");
        }
        assert!(check(json!({ "message": "Buy more!" }), &may(all), Cause::Change).is_err());
    }

    #[test]
    fn rubbish_is_refused_in_words() {
        for bad in [json!(7), json!("<script>"), json!([]), json!({ "html": "<b>" }), json!({ "view": [{ "kind": "html", "text": "x" }] }), json!({ "view": [{ "kind": "text", "text": "x", "onclick": "y" }] }),
            json!({ "findings": [{ "severity": "fatal", "message": "" }] }), json!({ "propose": { "title": "x", "project": 1 } }), json!({ "next": { "run": "x" } }), json!({ "moreFindings": 9 })]
        {
            refused(bad, json!({ "read": true, "propose": true }), "cannot be read");
        }
        assert_eq!(check(Value::Null, &May::default(), Cause::User), Ok(Reply::default()));
    }

    #[test]
    fn there_is_a_limit_to_everything() {
        let many = |n: usize| json!({ "findings": vec![json!({ "severity": "info", "message": "x" }); n] });
        let r = check(many(700), &May::default(), Cause::Change).unwrap();
        assert_eq!((r.findings.unwrap().len(), r.more_findings), (500, 200));
        refused(json!({ "view": vec![json!({ "kind": "heading", "text": "x" }); 201] }), json!({}), "more than 200");
        refused(json!({ "view": [{ "kind": "table", "columns": ["a"], "rows": [["1", "2"]] }] }), json!({}), "longer than the heading");
        refused(json!({ "view": [{ "kind": "button", "id": "a b", "label": "x" }] }), json!({}), "the id");
        let r = check(json!({ "message": "x".repeat(5000) }), &May::default(), Cause::User).unwrap();
        assert_eq!(r.message.unwrap().chars().count(), 401);
    }

    #[test]
    fn text_is_plain_and_keeps_to_its_place() {
        let r = check(json!({ "message": "a\n\n<b>b</b>\u{202E}\u{0007}", "view": [{ "kind": "text", "text": "1\n2\tµ" }] }), &May::default(), Cause::User).unwrap();
        assert_eq!(r.message.unwrap(), "a <b>b</b>", "as letters, on one line");
        assert_eq!(r.view.unwrap()[0], Control::Text { text: "1\n2 µ".into(), tone: Tone::Plain });
    }

    #[test]
    fn a_file_has_a_harmless_name() {
        assert_eq!(file_name("../../etc/a:b.csv").unwrap(), "etc-a-b.csv");
        assert_eq!(file_name("Parts list 1.2.md").unwrap(), "Parts list 1.2.md");
        for bad in ["run.command", "a.exe", "a.csv.bat", "", ".csv", "csv", "a.sh", "a.csv\u{202E}.exe", "a.desktop", "a.webloc"] {
            assert!(file_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_request_sets_few_headers() {
        let m = json!({ "network": ["example.com"] });
        let with = |name: &str, value: &str| json!({ "next": { "fetch": { "url": "https://example.com/", "headers": [[name, value]] } } });
        check(with("Authorization", "Bearer x"), &may(m.clone()), Cause::User).unwrap();
        refused(with("cookie", "x"), m.clone(), "the header 'cookie'");
        refused(with("accept", "x\r\nhost: y"), m, "the header");
    }
}

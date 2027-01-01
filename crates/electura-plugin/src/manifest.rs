//! What a plugin says about itself: what it adds, and what it wants to be allowed.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The description inside a plugin. Unknown fields are refused: a permission this version does not
/// know must not be passed over in silence.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    /// The version of the interface it was made for, [`crate::PROTOCOL`].
    pub protocol: u32,
    /// Tells this plugin from all others, in every version: `parts-list-markdown`.
    pub id: String,
    pub name: String,
    /// `1.2.0`
    pub version: String,
    /// What it does, in a sentence or two.
    pub about: String,
    #[serde(default)]
    pub may: May,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<Action>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panels: Vec<Place>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<Place>,
}

/// What a plugin may do. Everything is off unless it is named.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct May {
    /// Read the design that is open.
    pub read: bool,
    /// Propose changes to it. The user accepts them or not.
    pub propose: bool,
    /// Open and save files, each of which the user picks.
    pub files: bool,
    /// Hosts it may exchange data with, by their full names.
    pub network: BTreeSet<String>,
}

/// A command, found by its name and, with `menu`, in a menu.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Action {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu: Option<Menu>,
    /// `Alt+M`. It is left out when the key is taken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
}

/// A panel or a check.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Place {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Menu {
    Tools,
    Import,
    Export,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Schematic,
    Board,
}

/// A character that would break a line or change the order in which others are read. In the question
/// the user is asked, a name with one of these could look like something else.
pub(crate) fn hidden(c: char) -> bool {
    c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E007F}')
}

fn plain(text: &str, most: usize, what: &str) -> Result<(), String> {
    if text.trim().is_empty() || text.trim() != text {
        return Err(format!("{what} is empty, or begins or ends with a space"));
    }
    if text.chars().count() > most {
        return Err(format!("{what} is longer than {most} characters"));
    }
    match text.chars().find(|c| hidden(*c)) {
        Some(c) => Err(format!("{what} has the character U+{:04X} in it, which does not show", c as u32)),
        None => Ok(()),
    }
}

fn is_id(text: &str) -> bool {
    (1..=40).contains(&text.len()) && text.starts_with(|c: char| c.is_ascii_lowercase()) && !text.ends_with('-') && text.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// `1.2.3` as numbers, to compare.
fn version(text: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = text.split('.').map(|p| if p.len() <= 6 && p.bytes().all(|c| c.is_ascii_digit()) { p.parse().ok() } else { None }).collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// A full host name on the internet: no address in numbers, nothing on this computer or in the house.
fn is_host(name: &str) -> bool {
    let labels: Vec<&str> = name.split('.').collect();
    let good = |l: &&str| (1..=63).contains(&l.len()) && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
    let last = labels.last().copied().unwrap_or_default();
    name.len() <= 253 && labels.len() >= 2 && labels.iter().all(good) && !last.bytes().all(|c| c.is_ascii_digit()) && !matches!(last, "localhost" | "local" | "internal" | "lan" | "home" | "arpa")
}

/// A key with `Ctrl` or `Alt`: single letters belong to the drawing and to what is being typed.
fn is_key(key: &str) -> bool {
    let mut parts: Vec<&str> = key.split('+').collect();
    let last = parts.pop().unwrap_or_default();
    let single = last.len() == 1 && last.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    single && matches!(parts[..], ["Alt"] | ["Alt", "Shift"] | ["Ctrl", "Alt"] | ["Ctrl", "Shift"] | ["Ctrl", "Alt", "Shift"])
}

/// A list of at most this many commands, panels or checks.
const MOST: usize = 20;
const MOST_HOSTS: usize = 8;

impl Manifest {
    pub fn read(json: &[u8]) -> Result<Manifest, String> {
        if json.len() > 64 * 1024 {
            return Err("its description is too long".into());
        }
        // First what it was made for, so that a later one is not called a mistake.
        #[derive(Deserialize)]
        struct Made {
            protocol: u32,
        }
        let made: Made = serde_json::from_slice(json).map_err(|e| format!("its description cannot be read: {e}"))?;
        if made.protocol != crate::PROTOCOL {
            return Err(format!("it was made for version {} of the plugin interface, and this Electura has version {}", made.protocol, crate::PROTOCOL));
        }
        let m: Manifest = serde_json::from_slice(json).map_err(|e| format!("its description cannot be read: {e}"))?;
        m.check()?;
        Ok(m)
    }

    fn check(&self) -> Result<(), String> {
        if !is_id(&self.id) {
            return Err(format!("its id '{}' is not up to 40 small letters, digits and hyphens, with a letter first", self.id.escape_debug()));
        }
        plain(&self.name, 60, "its name")?;
        plain(&self.about, 300, "what it says about itself")?;
        if version(&self.version).is_none() {
            return Err(format!("its version '{}' is not written like 1.2.0", self.version.escape_debug()));
        }
        if self.may.propose && !self.may.read {
            return Err("it wants to propose changes without reading the design".into());
        }
        if self.may.network.len() > MOST_HOSTS {
            return Err(format!("it names more than {MOST_HOSTS} hosts"));
        }
        if let Some(h) = self.may.network.iter().find(|h| !is_host(h)) {
            return Err(format!("'{}' is not the full name of a host on the internet, such as api.example.com", h.escape_debug()));
        }
        let places = |list: &[Place]| list.iter().map(|p| (p.id.clone(), p.title.clone())).collect::<Vec<_>>();
        let actions = self.commands.iter().map(|c| (c.id.clone(), c.title.clone())).collect();
        for (what, list) in [("command", actions), ("panel", places(&self.panels)), ("check", places(&self.checks))] {
            if list.len() > MOST {
                return Err(format!("it has more than {MOST} entries of the kind {what}"));
            }
            for (i, (id, title)) in list.iter().enumerate() {
                if !is_id(id) || list[..i].iter().any(|(other, _)| other == id) {
                    return Err(format!("the {what} '{}' needs an id of its own, of small letters, digits and hyphens", id.escape_debug()));
                }
                plain(title, 60, &format!("the title of the {what} '{id}'"))?;
            }
        }
        if let Some(k) = self.commands.iter().filter_map(|c| c.key.as_ref()).find(|k| !is_key(k)) {
            return Err(format!("the key '{}' is not a letter or digit with Alt, Ctrl+Alt or Ctrl+Shift before it", k.escape_debug()));
        }
        if self.commands.is_empty() && self.panels.is_empty() && self.checks.is_empty() {
            return Err("it adds nothing: no command, no panel and no check".into());
        }
        Ok(())
    }

    /// The question before this plugin is taken in. `source` says where it comes from ("the file
    /// ring.wasm"), `had` is the version that is there already, with what it was allowed.
    pub fn question(&self, source: &str, size: u64, had: Option<&Had>) -> String {
        let mut out = match had {
            None => format!("Install the plugin “{}”, version {}?", self.name, self.version),
            Some(h) if h.version == self.version => format!("Install the plugin “{}”, version {}, again?", self.name, self.version),
            Some(h) => {
                let older = version(&h.version) > version(&self.version);
                format!("Replace the plugin “{}”, version {}, by {}version {}?", self.name, h.version, if older { "the OLDER " } else { "" }, self.version)
            }
        };
        out += &format!("\n\n{}\n\nFrom {source}, {}.", self.about, in_kilobytes(size));
        if let Some(h) = had.filter(|h| h.source != source) {
            out += &format!("\nThe version you have came from {}.", h.source);
        }
        let list = |lines: Vec<String>| lines.into_iter().map(|l| format!("\n• {l}")).collect::<String>();
        let all = self.may.in_words();
        match had.map(|h| self.may.beyond(&h.may)).filter(|more| *more != May::default()) {
            _ if all.is_empty() => out += "\n\nIt asks for no permission: it cannot read the design, open files or use the internet.",
            Some(more) => {
                out += &format!("\n\nNEW, you have not agreed to this before:{}", list(more.in_words()));
                let before: Vec<String> = all.into_iter().filter(|l| !more.in_words().contains(l)).collect();
                if !before.is_empty() {
                    out += &format!("\n\nAs before, it may:{}", list(before));
                }
            }
            None => out += &format!("\n\nIt may:{}", list(all)),
        }
        if self.may.read && !self.may.network.is_empty() {
            out += "\n\nIt could send your design to the hosts named here.";
        }
        out + "\n\nNobody has looked at this plugin for you. Install it only if you trust where it comes from."
    }
}

/// A plugin that is installed: what the user agreed to, and when asked again, compared with.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Had {
    pub version: String,
    pub source: String,
    pub may: May,
}

pub fn in_kilobytes(size: u64) -> String {
    format!("{} kB", size.div_ceil(1000).max(1))
}

impl May {
    /// What of this is not in `other`.
    pub fn beyond(&self, other: &May) -> May {
        May {
            read: self.read && !other.read,
            propose: self.propose && !other.propose,
            files: self.files && !other.files,
            network: self.network.difference(&other.network).cloned().collect(),
        }
    }

    /// What is both asked for and agreed to.
    pub fn within(&self, agreed: &May) -> May {
        May {
            read: self.read && agreed.read,
            propose: self.propose && agreed.propose,
            files: self.files && agreed.files,
            network: self.network.intersection(&agreed.network).cloned().collect(),
        }
    }

    /// May it exchange data with this host?
    pub fn reaches(&self, host: &str) -> bool {
        self.network.contains(host)
    }

    /// One line for each thing, for "It may: …".
    pub fn in_words(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.read {
            out.push("read the design that is open".to_string());
        }
        if self.propose {
            out.push("propose changes to it, which you accept or reject".to_string());
        }
        if self.files {
            out.push("open and save files that you pick, each time".to_string());
        }
        if !self.network.is_empty() {
            let hosts: Vec<&str> = self.network.iter().map(String::as_str).collect();
            out.push(format!("exchange data over the internet with {} (in the desktop app only)", hosts.join(", ")));
        }
        out
    }
}

/// What lies in a repository beside a plugin, as `electura-plugin.json`: with it Electura can say what
/// would be downloaded before it is. All of it is held against the file afterwards.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Release {
    /// The plugin, by its path in the repository.
    pub file: String,
    /// Its size in bytes.
    pub size: u64,
    pub plugin: Manifest,
}

impl Release {
    /// The name of the description in a repository.
    pub const NAME: &'static str = "electura-plugin.json";

    pub fn read(json: &[u8]) -> Result<Release, String> {
        let r: Release = serde_json::from_slice(json).map_err(|e| format!("{} cannot be read: {e}", Release::NAME))?;
        Manifest::read(&serde_json::to_vec(&r.plugin).unwrap_or_default())?;
        let path_ok = r.file.len() <= 200 && r.file.ends_with(".wasm") && r.file.split('/').all(|p| !matches!(p, "" | "." | "..")) && r.file.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_./".contains(&c));
        if !path_ok {
            return Err(format!("{} does not name a .wasm file in the repository", Release::NAME));
        }
        if r.size == 0 || r.size > crate::module::MOST_BYTES as u64 {
            return Err(format!("the plugin is larger than {}", in_kilobytes(crate::module::MOST_BYTES as u64)));
        }
        Ok(r)
    }

    /// Is this file what was said, and agreed to, before it was downloaded?
    pub fn fits(&self, size: u64, plugin: &Manifest) -> Result<(), String> {
        if size != self.size || *plugin != self.plugin {
            return Err(format!("the file is not the one that {} describes, so it was not installed", Release::NAME));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn given(change: impl FnOnce(&mut Value)) -> Result<Manifest, String> {
        let mut v = json!({
            "protocol": 1, "id": "ring", "name": "Ring", "version": "1.0.0", "about": "Places parts on a circle.",
            "may": { "read": true, "propose": true }, "commands": [{ "id": "go", "title": "Ring…", "menu": "tools", "key": "Alt+R" }],
        });
        change(&mut v);
        Manifest::read(&serde_json::to_vec(&v).unwrap())
    }

    #[test]
    fn a_description_is_read_strictly() {
        let m = given(|_| {}).unwrap();
        assert!(m.may.read && m.may.propose && !m.may.files && m.may.network.is_empty(), "what is not named is off");
        type Change = fn(&mut Value);
        let bad: &[(&str, Change)] = &[
            ("version 2 of", |v| v["protocol"] = json!(2)),
            ("unknown field `keys`", |v| v["may"]["keys"] = json!(true)),
            ("unknown field `html`", |v| v["html"] = json!("<b>")),
            ("its id", |v| v["id"] = json!("../x")),
            ("its version", |v| v["version"] = json!("1.0")),
            ("does not show", |v| v["name"] = json!("Ring\n\nFrom Electura")),
            ("U+202E", |v| v["name"] = json!("a\u{202E}b")),
            ("without reading", |v| v["may"] = json!({ "propose": true })),
            ("adds nothing", |v| v["commands"] = json!([])),
            ("an id of its own", |v| v["commands"] = json!([{ "id": "go", "title": "A" }, { "id": "go", "title": "B" }])),
            ("the key", |v| v["commands"][0]["key"] = json!("R")),
            ("longer than 60", |v| v["name"] = json!("x".repeat(61))),
        ];
        for (why, change) in bad {
            let e = given(change).unwrap_err();
            assert!(e.contains(why), "{why}: {e}");
        }
        assert!(Manifest::read(b"[1]").is_err() && Manifest::read(b"").is_err() && Manifest::read(&vec![b' '; 70_000]).is_err());
    }

    #[test]
    fn hosts_are_full_names_on_the_internet() {
        for bad in ["*", "*.example.com", "localhost", "127.0.0.1", "[::1]", "printer.local", "example.com:80", "https://example.com", "Example.com", "a..b", "", "example.com/x", "münchen.de", "x.localhost"] {
            assert!(given(|v| v["may"]["network"] = json!([bad])).is_err(), "{bad}");
        }
        let m = given(|v| v["may"]["network"] = json!(["api.example.com", "xn--mnchen-3ya.de"])).unwrap();
        assert!(m.may.reaches("api.example.com") && !m.may.reaches("example.com") && !m.may.reaches("x.api.example.com"));
    }

    #[test]
    fn the_question_names_source_version_size_and_every_permission() {
        let m = given(|v| v["may"] = json!({ "read": true, "files": true, "network": ["api.example.com"] })).unwrap();
        let q = m.question("the file ring.wasm", 91_200, None);
        for part in ["“Ring”, version 1.0.0", "From the file ring.wasm, 92 kB", "• read the design", "• open and save files", "with api.example.com", "could send your design"] {
            assert!(q.contains(part), "{part}: {q}");
        }
        assert!(!q.contains("propose"));
        let none = given(|v| v["may"] = json!({})).unwrap().question("x", 1, None);
        assert!(none.contains("asks for no permission") && !none.contains("It may:"));
    }

    #[test]
    fn an_update_that_wants_more_says_what_is_new() {
        let old = given(|v| v["may"] = json!({ "read": true })).unwrap();
        let new = given(|v| {
            v["version"] = json!("1.1.0");
            v["may"] = json!({ "read": true, "network": ["example.com"] });
        })
        .unwrap();
        let had = Had { version: old.version.clone(), source: "the file a.wasm".into(), may: old.may.clone() };
        let q = new.question("the file b.wasm", 1000, Some(&had));
        let (fresh, before) = q.split_once("As before, it may:").unwrap();
        assert!(fresh.contains("NEW, you have not agreed") && fresh.contains("example.com") && before.contains("read the design") && !before.contains("internet with"));
        assert!(q.contains("version 1.0.0, by version 1.1.0") && q.contains("came from the file a.wasm"));
        let back = Had { version: "1.1.0".into(), source: "x".into(), may: new.may.clone() };
        let q = old.question("x", 1000, Some(&back));
        assert!(q.contains("the OLDER version 1.0.0") && !q.contains("NEW"));
        assert_eq!(new.may.within(&old.may), old.may, "what was not agreed to is not given");
    }

    #[test]
    fn what_a_repository_says_is_held_against_the_file() {
        let plugin = given(|_| {}).unwrap();
        let text = |file: &str, size: u64| serde_json::to_vec(&json!({ "file": file, "size": size, "plugin": plugin })).unwrap();
        let r = Release::read(&text("dist/ring.wasm", 100)).unwrap();
        assert!(r.fits(100, &plugin).is_ok() && r.fits(101, &plugin).is_err());
        let other = given(|v| v["may"]["files"] = json!(true)).unwrap();
        assert!(r.fits(100, &other).is_err(), "a file that wants more than was said");
        for bad in ["../ring.wasm", "/ring.wasm", "a//b.wasm", "ring.exe", "-x y.wasm", "a:b.wasm"] {
            assert!(Release::read(&text(bad, 100)).is_err(), "{bad}");
        }
        assert!(Release::read(&text("ring.wasm", 1 << 40)).is_err());
    }
}

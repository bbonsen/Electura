//! The project file, and the drafts made from it.
//!
//! An agent works on a draft: the project in memory, under a name the agent gives with every call. The
//! protocol asks for that, because calls over one connection need not belong together. The file itself
//! changes only in [`Drafts::save`].

use electura_api::call;
use electura_core::model::{PROJECT_FORMAT, PROJECT_VERSION};
use electura_core::Project;
use serde::Serialize;
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// The one file the server works on.
pub struct ProjectFile {
    path: PathBuf,
}

impl ProjectFile {
    pub fn at(path: &str) -> Result<ProjectFile, String> {
        // In full, so that it stays the same file whatever becomes the current folder.
        let path = fs::canonicalize(path).map_err(|e| format!("cannot open {path}: {e}"))?;
        Ok(ProjectFile { path })
    }

    /// Its name without the folder. Replies go to a model, which has no use for where on the
    /// computer the file is.
    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    /// The text of the file and the project in it.
    pub fn read(&self) -> Result<(String, Value), String> {
        let name = self.name();
        let text = fs::read_to_string(&self.path).map_err(|e| format!("cannot read {name}: {e}"))?;
        let not = |why: String| format!("{name} is not an Electura project: {why}");
        let value: Value = serde_json::from_str(&text).map_err(|e| not(e.to_string()))?;
        if value["format"] != PROJECT_FORMAT {
            return Err(not(format!("its \"format\" is not \"{PROJECT_FORMAT}\"")));
        }
        if value["version"].as_u64().is_some_and(|v| v > PROJECT_VERSION.into()) {
            return Err(format!("{name} was made by a newer version of Electura; saving it with this one would lose what it does not know"));
        }
        // As the commands write it, so that a difference is always a change somebody made.
        let project: Project = serde_json::from_value(value).map_err(|e| not(e.to_string()))?;
        Ok((text, serde_json::to_value(project).map_err(|e| not(e.to_string()))?))
    }

    /// Write in place: a second file beside it to swap in would be a file nobody named.
    fn write(&self, text: &str) -> std::io::Result<()> {
        let mut file = OpenOptions::new().write(true).create(true).truncate(false).open(&self.path)?;
        file.write_all(text.as_bytes())?;
        file.set_len(text.len() as u64)?;
        file.sync_all()
    }
}

/// A project as the app writes it: indented by one space, whole numbers without a decimal point. A
/// version control system then shows what changed and nothing else.
fn text_of(project: &Value) -> Result<String, String> {
    let mut out = Vec::new();
    let mut project = project.clone();
    whole_numbers(&mut project);
    project.serialize(&mut Serializer::with_formatter(&mut out, PrettyFormatter::with_indent(b" "))).map_err(|e| e.to_string())?;
    out.push(b'\n');
    String::from_utf8(out).map_err(|e| e.to_string())
}

fn whole_numbers(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(whole_numbers),
        Value::Object(members) => members.values_mut().for_each(whole_numbers),
        // Up to 2^53 every whole number has a place of its own among the floating ones.
        Value::Number(n) if n.is_f64() => {
            if let Some(whole) = n.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 9.0e15) {
                *value = json!(whole as i64);
            }
        }
        _ => {}
    }
}

pub struct Draft {
    pub project: Value,
    /// What was done since the last save, in the words of the agent.
    pub steps: Vec<String>,
    /// The project as it is in the file, and the text it was read from or written as.
    saved: Value,
    text: String,
}

impl Draft {
    pub fn changed(&self) -> bool {
        self.project != self.saved
    }

    /// The items that are not as in the file, one line each.
    pub fn changes(&self) -> Result<Vec<Value>, String> {
        between(&self.saved, &self.project)
    }
}

/// What differs between two versions of a project, one line per item.
pub fn between(before: &Value, after: &Value) -> Result<Vec<Value>, String> {
    let mut proposal = call("proposal.between", &json!({ "title": "", "before": before, "after": after }))?;
    Ok(proposal["changes"].as_array_mut().into_iter().flatten().map(|c| c["text"].take()).collect())
}

/// Most drafts kept at a time. One is what an agent needs; more come from agents that forget theirs.
const MOST: usize = 8;

pub struct Drafts {
    file: ProjectFile,
    drafts: BTreeMap<String, Draft>,
    /// Start of every name: differs each time the server starts, so that a name from before is
    /// unknown and never means another draft.
    series: String,
    last: u32,
}

impl Drafts {
    pub fn of(file: ProjectFile) -> Drafts {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u32);
        Drafts { file, drafts: BTreeMap::new(), series: format!("{now:08x}"), last: 0 }
    }

    pub fn file_name(&self) -> String {
        self.file.name()
    }

    /// Read the file and start a draft from it.
    pub fn open(&mut self) -> Result<String, String> {
        let (text, project) = self.file.read()?;
        if self.drafts.len() >= MOST {
            match self.drafts.iter().find(|(_, d)| !d.changed()).map(|(name, _)| name.clone()) {
                Some(idle) => self.drafts.remove(&idle),
                None => return Err(format!("There are {MOST} drafts with changes that are not saved: {}. Save or close one first.", self.names())),
            };
        }
        self.last += 1;
        let name = format!("draft-{}-{:03}", self.series, self.last);
        self.drafts.insert(name.clone(), Draft { saved: project.clone(), project, text, steps: vec![] });
        Ok(name)
    }

    pub fn get(&mut self, name: &str) -> Result<&mut Draft, String> {
        let others = match self.drafts.is_empty() {
            true => "none is open".to_string(),
            false => format!("open are: {}", self.names()),
        };
        self.drafts.get_mut(name).ok_or_else(|| format!("There is no draft '{name}'; {others}. Drafts end when they are closed and when the server stops. Start one with open_project."))
    }

    pub fn close(&mut self, name: &str) -> Result<Draft, String> {
        self.get(name)?;
        self.drafts.remove(name).ok_or_else(|| "the draft is gone".into())
    }

    /// Drafts beside `name` with changes that are not in the file.
    pub fn others_unsaved(&self, name: &str) -> Vec<&String> {
        self.drafts.iter().filter(|(n, d)| *n != name && d.changed()).map(|(n, _)| n).collect()
    }

    fn names(&self) -> String {
        self.drafts.keys().cloned().collect::<Vec<_>>().join(", ")
    }

    /// Write a draft to the file. When the file is not as the draft knows it, somebody else has saved
    /// in between; their work is overwritten only on request.
    pub fn save(&mut self, name: &str, overwrite: bool) -> Result<(), String> {
        self.get(name)?;
        let file = &self.file;
        let draft = self.drafts.get_mut(name).ok_or("the draft is gone")?;
        let text = text_of(&draft.project)?;
        let now = fs::read_to_string(file.path.as_path());
        if !overwrite {
            match &now {
                Ok(now) if *now == draft.text => {}
                Ok(_) => {
                    return Err(format!(
                        "{} was changed by someone else since this draft was started, so nothing was saved. Start again from the file as it is now with open_project and repeat the changes, or ask the user whether to give up what is in the file and save with \"overwrite\": true.",
                        file.name()
                    ))
                }
                Err(e) => return Err(format!("{} cannot be read any more ({e}), so nothing was saved. With \"overwrite\": true it is written anew.", file.name())),
            }
        }
        if let Err(e) = file.write(&text) {
            let back = now.is_ok_and(|now| file.write(&now).is_ok());
            let state = if back { "The file is as it was." } else { "The file may be damaged now." };
            return Err(format!("{} could not be written: {e}. {state} The draft is still open.", file.name()));
        }
        draft.text = text;
        draft.saved = draft.project.clone();
        draft.steps.clear();
        Ok(())
    }
}

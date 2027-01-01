//! What is said to the user about what an Altium file has and Electura has not, or the other way.

use std::collections::BTreeMap;

/// How many of what.
#[derive(Clone, Debug, Default)]
pub(crate) struct Count(BTreeMap<String, usize>);

impl Count {
    pub fn add(&mut self, what: &str) {
        self.many(what, 1);
    }

    pub fn many(&mut self, what: &str, n: usize) {
        if n > 0 {
            *self.0.entry(what.to_string()).or_default() += n;
        }
    }

    fn list(&self) -> String {
        self.0.iter().map(|(what, n)| format!("{n} {what}")).collect::<Vec<_>>().join(", ")
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Notes {
    said: Vec<String>,
    /// Things that are there, but plainer than in the file.
    pub simpler: Count,
    /// Things that are not there any more.
    pub lost: Count,
}

impl Notes {
    /// Say something once.
    pub fn say(&mut self, note: impl Into<String>) {
        let note = note.into();
        if !self.said.contains(&note) {
            self.said.push(note);
        }
    }

    /// Say something about several things by name, when there are any.
    pub fn about<S: AsRef<str>>(&mut self, before: &str, names: &[S], after: &str) {
        if !names.is_empty() {
            self.say(format!("{before}{}{after}", some(names)));
        }
    }

    /// Everything there is to say.
    pub fn done(mut self) -> Vec<String> {
        for (before, count) in [("Shown in a simpler form than in Altium: ", &self.simpler), ("Not carried over: ", &self.lost)] {
            if !count.0.is_empty() {
                self.said.push(format!("{before}{}.", count.list()));
            }
        }
        self.said
    }
}

/// The first few names of a list.
pub(crate) fn some<S: AsRef<str>>(names: &[S]) -> String {
    let shown: Vec<&str> = names.iter().take(8).map(AsRef::as_ref).collect();
    let more = if names.len() > shown.len() { format!(" and {} more", names.len() - shown.len()) } else { String::new() };
    format!("{}{more}", shown.join(", "))
}

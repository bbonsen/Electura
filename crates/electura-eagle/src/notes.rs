//! What is said to the user about what an Eagle file has and Electura has not, or the other way.

use std::collections::BTreeMap;

/// How many of what: `3 × texts, 1 × dimensions`.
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
        self.0.iter().map(|(what, n)| format!("{n} × {what}")).collect::<Vec<_>>().join(", ")
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Notes {
    said: Vec<String>,
    /// Things that are there, but plainer than in the file.
    pub simpler: Count,
    /// Things that are kept in the project and go back into an Eagle file, but are not shown.
    pub kept: Count,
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
        for (before, count) in [
            ("Shown in a simpler form than in Eagle: ", &self.simpler),
            ("Not shown, but kept for the way back to Eagle: ", &self.kept),
            ("Not carried over: ", &self.lost),
        ] {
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

/// A text with the tags of HTML taken out; descriptions in Eagle have them.
pub(crate) fn plain_text(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars().take(20_000) {
        match c {
            '<' => tag = true,
            '>' if tag => {
                tag = false;
                out.push(' ');
            }
            c if !tag => out.push(if c.is_whitespace() { ' ' } else { c }),
            _ => {}
        }
    }
    let words = out.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&");
    words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(400).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_each_thing_once_and_counts_the_rest() {
        let mut n = Notes::default();
        n.say("A");
        n.say("A");
        n.about("Parts ", &(1..=10).map(|i| format!("R{i}")).collect::<Vec<_>>(), " differ.");
        n.about::<&str>("Nothing ", &[], "");
        n.lost.add("buses");
        n.lost.many("texts", 3);
        assert_eq!(n.done(), ["A", "Parts R1, R2, R3, R4, R5, R6, R7, R8 and 2 more differ.", "Not carried over: 1 × buses, 3 × texts."]);
    }

    #[test]
    fn descriptions_lose_their_tags() {
        assert_eq!(plain_text("<b>RESISTOR</b><p>\nwave&nbsp;soldering, 1 &lt; 2"), "RESISTOR wave soldering, 1 < 2");
    }
}

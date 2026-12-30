//! What the verbs share: arguments, reading and writing files.

use serde_json::Value;
use std::process::ExitCode;

/// How a verb ends: with an exit code, or a message for the user.
pub type Outcome = Result<ExitCode, String>;

pub struct Args {
    /// The verb these belong to.
    pub verb: String,
    pub positional: Vec<String>,
    /// The file given with `-o`.
    pub output: Option<String>,
    flags: Vec<String>,
}

impl Args {
    pub fn parse(verb: &str, raw: &[String]) -> Result<Args, String> {
        let mut a = Args { verb: verb.to_string(), positional: vec![], output: None, flags: vec![] };
        let mut it = raw.iter();
        while let Some(s) = it.next() {
            if s == "-o" || s == "--output" {
                a.output = Some(it.next().ok_or("-o needs a file name")?.clone());
            } else if s.starts_with("--") {
                a.flags.push(s.clone());
            } else {
                a.positional.push(s.clone());
            }
        }
        Ok(a)
    }

    pub fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|f| f == flag)
    }

    /// Positional argument `i`, or a message that says what the verb needs.
    pub fn need(&self, i: usize, what: &str) -> Result<&str, String> {
        self.positional.get(i).map(String::as_str).ok_or_else(|| format!("'{}' needs {what}.\n\n{}", self.verb, crate::usage()))
    }

    /// The file named first.
    pub fn file(&self) -> Result<&str, String> {
        self.need(0, "a file")
    }

    /// The project in the file named first.
    pub fn project(&self) -> Result<Value, String> {
        let path = self.file()?;
        serde_json::from_str(&read(path)?).map_err(|e| format!("{path} is not an Electura project: {e}"))
    }

    /// Write a result to the file given with `-o`, or print it.
    pub fn emit(&self, text: &str) -> Result<(), String> {
        match &self.output {
            Some(path) => write(path, text),
            None => {
                print!("{text}");
                Ok(())
            }
        }
    }

    /// Write a changed project to the file given with `-o`, or back to where it came from.
    pub fn save(&self, project: &Value) -> Result<(), String> {
        write(self.output.as_deref().unwrap_or(self.file()?), &pretty(project)?)
    }
}

pub fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))
}

pub fn write(path: &str, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("cannot write {path}: {e}"))
}

pub fn pretty(v: &Value) -> Result<String, String> {
    Ok(serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n")
}

/// The text of a result: as it is when it is text, else as JSON.
pub fn text_of(v: Value) -> String {
    match v {
        Value::String(s) => s,
        other => pretty(&other).unwrap_or_default(),
    }
}

/// The notes of an import, on standard error.
pub fn print_notes(result: &Value) {
    for w in result["warnings"].as_array().into_iter().flatten() {
        eprintln!("note: {}", w.as_str().unwrap_or(""));
    }
}

/// The findings of a check, one per line, `place` after each; fails when there are errors.
pub fn print_issues(report: &Value, code_width: usize, place: impl Fn(&Value) -> String, rest: &str) -> ExitCode {
    for i in report["issues"].as_array().into_iter().flatten() {
        let text = |k: &str| i[k].as_str().unwrap_or("").to_string();
        println!("{:7} {:code_width$} {}{}", text("severity"), text("code"), text("message"), place(i));
    }
    let count = |k: &str| report[k].as_u64().unwrap_or(0);
    println!("{} errors, {} warnings{rest}", count("errors"), count("warnings"));
    ExitCode::from(u8::from(count("errors") > 0))
}

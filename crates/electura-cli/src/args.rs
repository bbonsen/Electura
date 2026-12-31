//! What the verbs share: arguments, reading and writing files.

use electura_api::call;
use serde_json::{json, Value};
use std::process::ExitCode;

/// How a verb ends: with an exit code, or a message for the user.
pub type Outcome = Result<ExitCode, String>;

pub struct Args {
    /// The verb these belong to.
    pub verb: String,
    pub positional: Vec<String>,
    /// The file given with `-o`.
    pub output: Option<String>,
    /// The configuration given with `--config`, by its name or id.
    pub config: Option<String>,
    flags: Vec<String>,
}

impl Args {
    pub fn parse(verb: &str, raw: &[String]) -> Result<Args, String> {
        let mut a = Args { verb: verb.to_string(), positional: vec![], output: None, config: None, flags: vec![] };
        let mut it = raw.iter();
        while let Some(s) = it.next() {
            if s == "-o" || s == "--output" {
                a.output = Some(it.next().ok_or("-o needs a file name")?.clone());
            } else if s == "--config" {
                a.config = Some(it.next().ok_or("--config needs the name of a configuration")?.clone());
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

    /// The text given as `--name=text`.
    pub fn text(&self, name: &str) -> Option<&str> {
        self.flags.iter().find_map(|f| f.strip_prefix(name)?.strip_prefix('='))
    }

    /// The number given as `--name=1.5`.
    pub fn number(&self, name: &str) -> Result<Option<f64>, String> {
        self.text(name).map(|n| n.parse().map_err(|_| format!("{name} needs a number, not '{n}'"))).transpose()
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

    /// The arguments of a command that looks at the project as `--config` sees it, with `more`.
    pub fn request(&self, more: Value) -> Result<Value, String> {
        let project = self.project()?;
        let config = self.config.as_deref().map(|c| config_id(&project, c)).transpose()?;
        let mut request = json!({ "project": project, "config": config });
        if let (Some(all), Value::Object(more)) = (request.as_object_mut(), more) {
            all.extend(more);
        }
        Ok(request)
    }

    /// The whole project with everything a proposal has to say, for the request it came from.
    pub fn accept(&self, request: &Value, proposal: &Value) -> Result<Value, String> {
        if request["config"].is_null() {
            return Ok(proposal["project"].clone());
        }
        // In the proposal the board is the layout of the configuration.
        Ok(call("proposal.apply", &json!({ "project": request["project"], "config": request["config"], "proposal": proposal }))?["project"].take())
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

/// The id of a configuration that is given by its id or its name.
pub fn config_id(project: &Value, wanted: &str) -> Result<String, String> {
    let all = project["configurations"].as_array().map(Vec::as_slice).unwrap_or_default();
    let found = all.iter().find(|c| c["id"] == wanted).or_else(|| all.iter().find(|c| c["name"] == wanted));
    found.and_then(|c| c["id"].as_str()).map(str::to_string).ok_or_else(|| {
        let names: Vec<&str> = all.iter().filter_map(|c| c["name"].as_str()).collect();
        format!("the project has no configuration '{wanted}'{}", if names.is_empty() { String::new() } else { format!("; it has {}", names.join(", ")) })
    })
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

//! Any command of the core, by name.

use crate::args::{read, text_of, Args, Outcome};
use crate::Verb;
use electura_api::{call, commands, jobs, run_job};
use serde_json::Value;
use std::io::IsTerminal;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb {
    name: "call",
    usage: &[("<command> [json | @file]", "Run any core command with JSON arguments"), ("--list", "List the core commands")],
    run,
}];

fn run(args: &Args) -> Outcome {
    if args.has("--list") {
        for (name, about) in commands().map(|c| (c.name, c.about)).chain(jobs().map(|j| (j.name, j.about))) {
            println!("{name:26} {about}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let name = args.need(0, "the name of a command")?;
    let text = match args.positional.get(1) {
        None => "{}".to_string(),
        Some(s) if s.starts_with('@') => read(&s[1..])?,
        Some(s) => s.clone(),
    };
    let value: Value = serde_json::from_str(&text).map_err(|e| format!("arguments are not valid JSON: {e}"))?;
    let result = if jobs().any(|j| j.name == name) { run_job(name, &value, show)? } else { call(name, &value)? };
    args.emit(&text_of(result))?;
    Ok(ExitCode::SUCCESS)
}

/// How far a job is, on standard error where someone is looking.
fn show(step: &Value) {
    if std::io::stderr().is_terminal() {
        let percent = step["progress"].as_f64().unwrap_or(0.0) * 100.0;
        eprint!("\r\x1b[K{percent:3.0}%  {}{}", step["message"].as_str().unwrap_or(""), if step["done"] == true { "\n" } else { "" });
    }
}

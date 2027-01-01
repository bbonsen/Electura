//! Commands of the core for a script, one after the other, without starting anew for each.
//!
//! Every line that comes in is `{"cmd": …, "args": …}`, and every line that goes out is its
//! `{"ok": …}` or `{"error": …}`, in the same order. It ends when its input does. Nothing is read or
//! written by it: a script opens and saves its project itself
//! (`crates/electura-plugin/python/electura.py`).

use crate::args::{Args, Outcome};
use crate::Verb;
use electura_api::{call, jobs, run_job};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb { name: "serve", usage: &[("", "Core commands for a script: a line of JSON in, a line of JSON out")], run }];

fn run(_: &Args) -> Outcome {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| format!("the request cannot be read: {e}"))?;
        if line.trim().is_empty() {
            continue;
        }
        // Who asks has gone: that is an end like any other.
        if writeln!(out, "{}", reply(&line)).and_then(|()| out.flush()).is_err() {
            break;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn reply(line: &str) -> Value {
    // A fault in one command is not the end of the script.
    let done = catch_unwind(AssertUnwindSafe(|| {
        let request: Value = serde_json::from_str(line).map_err(|e| format!("this is not a request in JSON: {e}"))?;
        let name = request["cmd"].as_str().ok_or("a request needs the name of a command in 'cmd'")?;
        let args = request.get("args").cloned().unwrap_or_else(|| json!({}));
        if jobs().any(|j| j.name == name) { run_job(name, &args, |_| {}) } else { call(name, &args) }
    }));
    match done {
        Ok(Ok(v)) => json!({ "ok": v }),
        Ok(Err(e)) => json!({ "error": e }),
        Err(_) => json!({ "error": "this command broke off, which is a fault in Electura" }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_gets_one_reply() {
        assert_eq!(reply(r#"{"cmd": "version"}"#)["ok"], env!("CARGO_PKG_VERSION"));
        for bad in ["x", "{}", "[]", r#"{"cmd": "no.such"}"#, r#"{"cmd": "bom", "args": {}}"#, r#"{"cmd": "bom", "args": 7}"#] {
            let r = reply(bad);
            assert!(r["error"].as_str().is_some_and(|e| !e.is_empty()) && !r.to_string().contains('\n'), "{bad}: {r}");
        }
    }
}

//! Comparing versions and merging copies, also as the tools git calls for `*.electura` files.

use crate::args::{pretty, read, Args, Outcome};
use crate::Verb;
use electura_api::call;
use serde_json::{json, Value};
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[
    Verb { name: "diff", usage: &[("<before> <after> [--json]", "What changed between two versions of a project, in words")], run: diff },
    Verb {
        name: "merge",
        usage: &[
            ("<base> <mine> <theirs> [-o file]", "Combine two copies that come from the same version; what both changed stays as in <mine>"),
            ("... --take mine|theirs", "Where both changed the same thing, take that copy's change"),
        ],
        run: merge,
    },
];

fn project(args: &Args, i: usize, what: &str) -> Result<Value, String> {
    let path = args.need(i, what)?;
    serde_json::from_str(&read(path)?).map_err(|e| format!("{path} is not an Electura project: {e}"))
}

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v[key].as_array().into_iter().flatten()
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

fn diff(args: &Args) -> Outcome {
    let (before, after) = (project(args, 0, "two files")?, project(args, 1, "two files")?);
    let d = call("diff.projects", &json!({ "project": after, "before": before }))?;
    if args.has("--json") {
        args.emit(&pretty(&d)?)?;
        return Ok(ExitCode::SUCCESS);
    }
    let mut out = String::new();
    // Grouped by the sheet or layout, in the order they come.
    let mut places: Vec<&Value> = Vec::new();
    for c in list(&d, "changes") {
        if !places.contains(&&c["place"]) {
            places.push(&c["place"]);
        }
    }
    for place in places {
        out += &format!("{}\n", text(place, "name"));
        for c in list(&d, "changes").filter(|c| c["place"] == *place) {
            out += &format!("  {}\n", text(c, "text"));
            for line in list(c, "details") {
                out += &format!("      {}\n", line.as_str().unwrap_or(""));
            }
        }
    }
    if list(&d, "connections").next().is_some() {
        out += "Connections\n";
        for line in list(&d, "connections") {
            out += &format!("  {}\n", line.as_str().unwrap_or(""));
        }
    }
    args.emit(if out.is_empty() { "No changes\n" } else { &out })?;
    Ok(ExitCode::SUCCESS)
}

/// The exit code is 1 when choices were left open, as with other merge tools.
fn merge(args: &Args) -> Outcome {
    const WHAT: &str = "three files: the version both come from, yours, and the other one";
    let (base, mine, theirs) = (project(args, 0, WHAT)?, project(args, 1, WHAT)?, project(args, 2, WHAT)?);
    let take = args.has("--take").then(|| args.need(3, "'mine' or 'theirs' after --take")).transpose()?;
    if take.is_some_and(|t| t != "mine" && t != "theirs") {
        return Err("--take needs 'mine' or 'theirs'".into());
    }
    let ask = |choose: Value| call("diff.merge", &json!({ "project": mine, "base": base, "theirs": theirs, "choose": choose, "check": true }));
    let mut merged = ask(Value::Null)?;
    if let Some(side) = take {
        let open: serde_json::Map<String, Value> = list(&merged, "changes").filter(|c| c["choice"].is_null()).map(|c| (text(c, "id").to_string(), json!(side))).collect();
        merged = ask(Value::Object(open))?;
    }
    args.emit(&pretty(&merged["project"])?)?;
    for c in list(&merged, "changes").filter(|c| c["choice"].is_null()) {
        eprintln!("both changed {} ({}):\n  yours:  {}\n  theirs: {}", text(c, "text"), text(&c["place"], "name"), text(&c["mine"], "text"), text(&c["theirs"], "text"));
    }
    for line in list(&merged, "notes").chain(list(&merged, "findings")) {
        eprintln!("note: {}", line.as_str().unwrap_or(""));
    }
    let open = merged["open"].as_u64().unwrap_or(0);
    if open > 0 {
        eprintln!("{open} to decide; the result has yours for now");
    }
    Ok(ExitCode::from(u8::from(open > 0)))
}

//! FMEDA for functional safety.

use crate::args::{print_issues, read, Args, Outcome};
use crate::Verb;
use electura_api::call;
use electura_fab::base64;
use serde_json::{json, Value};
use std::path::Path;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb {
    name: "fmeda",
    usage: &[
        ("<project> [configuration] [-o file.xlsx|file.csv]", "Metrics for functional safety; fails when a target is missed or something is open"),
        ("<project> --draft [-o file.electura]", "Fill in failure rates and failure modes for parts that have none"),
        ("<project> --rates table.csv [-o file.electura]", "Take failure rates and failure modes from a table"),
    ],
    run,
}];

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v[key].as_array().into_iter().flatten()
}

fn names(v: &Value, key: &str) -> String {
    list(v, key).filter_map(Value::as_str).collect::<Vec<_>>().join(", ")
}

/// A number with its unit: small ones with an exponent.
fn shown(value: &Value, unit: &str) -> String {
    match value.as_f64() {
        None => "nothing counts".into(),
        Some(x) if unit == "1/h" || unit.is_empty() => format!("{x:.2e} {unit}").trim().to_string(),
        Some(x) if unit == "SIL" => format!("SIL {x}"),
        // Rounded down: 89.996 % must not look like the 90 % it misses.
        Some(x) if unit == "%" => format!("{:.2} %", (x * 100.0 + 1e-6).floor() / 100.0),
        Some(x) => format!("{x:.2} {unit}"),
    }
}

fn run(args: &Args) -> Outcome {
    let project = args.project()?;
    if args.has("--draft") || args.has("--rates") {
        let done = if args.has("--rates") {
            let file = args.positional.get(1).ok_or("--rates needs a CSV file")?;
            let text = read(file)?;
            let name = Path::new(file).file_name().map(|n| n.to_string_lossy().into_owned());
            call("import.failureRates", &json!({ "project": project, "text": text, "name": name }))?
        } else {
            call("fmeda.draft", &json!({ "project": project }))?
        };
        eprintln!("filled in: {}", names(&done, "filled"));
        for (key, what) in [("unknown", "without numbers"), ("unused", "in the table, but no part has it")] {
            if list(&done, key).next().is_some() {
                eprintln!("{what}: {}", names(&done, key));
            }
        }
        args.save(&done["project"])?;
        return Ok(ExitCode::SUCCESS);
    }

    let config = match args.positional.get(1) {
        None => None,
        Some(wanted) => {
            let found = list(&project, "configurations").find(|c| c["id"] == wanted.as_str() || c["name"] == wanted.as_str());
            Some(found.ok_or_else(|| format!("the project has no configuration '{wanted}'"))?["id"].clone())
        }
    };
    let r = call("fmeda.calculate", &json!({ "project": project, "config": config }))?;
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let level = if r["standard"] == "iso26262" { "ASIL" } else { "SIL" };
    let mut missed = false;
    for g in list(&r, "goals") {
        let verdict = text(g, "verdict");
        missed |= verdict == "missed" || verdict == "incomplete";
        let verdict = if verdict == "noLimit" { "no limits for this target".into() } else { verdict };
        println!("{} ({level} {}): {verdict}", text(g, "name"), text(g, "target"));
        for m in list(g, "metrics") {
            let unit = text(m, "unit");
            let limit = if m["limit"].is_null() { String::new() } else { format!("  {} {}", if m["atLeast"] == true { "at least" } else { "below" }, shown(&m["limit"], &unit)) };
            let met = match m["met"].as_bool() {
                Some(true) => "  ok",
                Some(false) => "  MISSED",
                None => "",
            };
            println!("  {:52} {:>14}{limit}{met}", text(m, "name"), shown(&m["value"], &unit));
        }
        let way = g["inTheWay"].as_u64().unwrap_or(0) as usize;
        for c in list(g, "contributors").take(way.clamp(3, 10)) {
            println!("  {:52} {:>14}  {:.0} % of what is left", format!("{}: {}", text(c, "ref"), text(c, "mode")), shown(&c["harm"], "FIT"), c["percent"].as_f64().unwrap_or(0.0));
        }
        println!();
    }
    let code = print_issues(&r, 18, |_| String::new(), "");
    println!("\nThis rests on:");
    list(&r, "assumptions").filter_map(Value::as_str).for_each(|a| println!("- {a}"));
    if let Some(file) = &args.output {
        let format = if file.to_lowercase().ends_with(".csv") { "csv" } else { "xlsx" };
        let made = call("fmeda.report", &json!({ "project": project, "config": config, "format": format, "date": crate::fab::now() }))?;
        std::fs::write(file, base64::decode(made["data"].as_str().unwrap_or(""))?).map_err(|e| format!("{file}: {e}"))?;
        println!("\nwritten: {file}");
    }
    Ok(if missed { ExitCode::from(1) } else { code })
}

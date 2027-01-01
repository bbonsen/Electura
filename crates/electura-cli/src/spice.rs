//! Simulation of the circuit, like SPICE.

use crate::args::{print_issues, text_of, write, Args, Outcome};
use crate::Verb;
use electura_api::{call, run_job};
use serde_json::{json, Value};
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb {
    name: "spice",
    usage: &[
        ("<project> [--config name] [-o file]", "Simulate the circuit as it is set up in the project; -o writes the curves as CSV"),
        ("<project> --check [--config name]", "What each part is in the simulation, and what is missing"),
        ("<project> --netlist [--config name] [-o file]", "The circuit as a netlist for another SPICE simulator"),
    ],
    run: spice,
}];

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v[key].as_array().into_iter().flatten()
}

/// Four digits that count, without an exponent where none is needed.
fn short(v: &Value) -> String {
    let v = v.as_f64().unwrap_or(0.0);
    if v == 0.0 || (1e-3..1e6).contains(&v.abs()) {
        let digits = if v == 0.0 { 0 } else { (3 - v.abs().log10().floor() as i32).max(0) as usize };
        format!("{v:.digits$}")
    } else {
        format!("{v:.3e}")
    }
}

fn issues(r: &Value, ok: &str) -> ExitCode {
    let of = |s: &str| list(r, "findings").filter(|f| f["severity"] == s).count();
    print_issues(&json!({ "issues": r["findings"], "errors": of("error"), "warnings": of("warning") }), 18, |_| String::new(), ok)
}

fn spice(args: &Args) -> Outcome {
    if args.has("--netlist") {
        args.emit(&text_of(call("spice.netlist", &args.request(json!({}))?)?))?;
        return Ok(ExitCode::SUCCESS);
    }
    if args.has("--check") {
        let r = call("spice.check", &args.request(json!({}))?)?;
        for p in list(&r, "parts") {
            println!("{:8} {}", p["ref"].as_str().unwrap_or(""), p["as"].as_str().unwrap_or(""));
        }
        println!();
        return Ok(issues(&r, ", ready to run"));
    }
    let r = run_job("spice.run", &args.request(json!({}))?, |_| {})?;
    if let Some(p) = r.get("point") {
        for (net, v) in p["nets"].as_object().into_iter().flatten() {
            println!("{net:24} {} V", short(v));
        }
        for s in list(p, "probes") {
            println!("{:24} {} {}", s["name"].as_str().unwrap_or(""), short(&s["value"]), s["unit"].as_str().unwrap_or(""));
        }
    }
    let probed = list(&r, "signals").any(|s| s["probe"] == true);
    for s in list(&r, "signals").filter(|s| !probed || s["probe"] == true) {
        let (m, over) = (&s["measures"], r["kind"] == "frequency");
        let unit = if over { "dB" } else { s["unit"].as_str().unwrap_or("") };
        let mut line = format!("{:24}", s["name"].as_str().unwrap_or(""));
        for (key, words, unit) in [("min", "lowest", unit), ("max", "highest", unit), ("mean", "average", unit), ("rms", "RMS", unit), ("frequency", "", "Hz"), ("at", "at", "Hz"), ("lower", "-3 dB from", "Hz"), ("upper", "-3 dB to", "Hz")] {
            if let Some(v) = m.get(key) {
                line += &format!("  {words}{}{} {unit}", if words.is_empty() { "" } else { " " }, short(v));
            }
        }
        println!("{line}");
    }
    println!();
    let code = issues(&r, "");
    if list(&r, "assumptions").next().is_some() {
        println!("\nThis rests on:");
        list(&r, "assumptions").filter_map(Value::as_str).for_each(|a| println!("- {a}"));
    }
    if let (Some(path), true) = (&args.output, r.get("signals").is_some() || r.get("point").is_some()) {
        write(path, &text_of(call("spice.csv", &json!({ "result": r }))?))?;
    }
    Ok(code)
}

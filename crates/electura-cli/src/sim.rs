//! What the copper does to the current in it.

use crate::args::{pretty, print_issues, write, Args, Outcome};
use crate::Verb;
use electura_api::{call, run_job};
use serde_json::{json, Value};
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb {
    name: "sim",
    usage: &[
        ("<project>", "List the sources and loads of the design (properties 'supply' and 'current' of the parts)"),
        ("<project> <net> [-o file]", "Voltage drop, currents and loss on a net; -o writes all of it as JSON"),
    ],
    run: sim,
}];

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v[key].as_array().into_iter().flatten()
}

fn number(v: &Value, key: &str) -> f64 {
    v[key].as_f64().unwrap_or(0.0)
}

fn sim(args: &Args) -> Outcome {
    let project = args.project()?;
    let Some(net) = args.positional.get(1) else {
        let all = call("sim.feeds", &json!({ "project": project }))?;
        for (key, note) in [("feeds", ""), ("notFitted", "  (not fitted)")] {
            for f in list(&all, key) {
                let pins: Vec<&str> = list(f, "pins").filter_map(Value::as_str).collect();
                let unit = if f["kind"] == "source" { "V" } else { "A" };
                println!("{:20} {:6} {} {unit} at {} pad {}{note}", text(f, "net"), text(f, "kind"), number(f, "value"), text(f, "ref"), pins.join(", "));
            }
        }
        list(&all, "problems").for_each(|p| eprintln!("note: {}", text(p, "message")));
        return Ok(ExitCode::SUCCESS);
    };
    let r = run_job("sim.run", &json!({ "project": project, "net": net }), |_| {})?;
    if let Some(why) = r["failed"].as_str() {
        return Err(why.to_string());
    }
    for s in list(&r, "sources") {
        println!("source  {:20} {:.4} V  {:.4} A", format!("{} pad {}", text(s, "ref"), text(s, "pin")), number(s, "voltage"), number(s, "current"));
    }
    for l in list(&r, "loads") {
        let left = l["voltage"].as_f64().map_or("not connected".to_string(), |v| format!("{v:.4} V  {:.4} A  drop {:.1} mV", number(l, "current"), number(l, "drop") * 1e3));
        println!("load    {:20} {left}", format!("{} pad {}", text(l, "ref"), text(l, "pin")));
    }
    println!("loss in the copper: {:.2} mW\n", number(&r, "power") * 1e3);
    let of = |s: &str| list(&r, "findings").filter(|f| f["severity"] == s).count();
    let report = json!({ "issues": r["findings"], "errors": of("error"), "warnings": of("warning") });
    let code = print_issues(&report, 18, |_| String::new(), "");
    println!("\nThis rests on:");
    list(&r, "assumptions").filter_map(Value::as_str).for_each(|a| println!("- {a}"));
    if let Some(path) = &args.output {
        write(path, &pretty(&r)?)?;
    }
    Ok(code)
}

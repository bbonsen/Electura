//! What the copper does to the current in it, and how warm the board gets.

use crate::args::{pretty, print_issues, write, Args, Outcome};
use crate::Verb;
use electura_api::{call, run_job};
use serde_json::{json, Value};
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb {
    name: "sim",
    usage: &[
        ("<project> [--config name]", "List the sources and loads of the design (properties 'supply' and 'current' of the parts)"),
        ("<project> <net> [--config name] [-o file]", "Voltage drop, currents and loss on a net; -o writes all of it as JSON"),
    ],
    run: sim,
}, Verb {
    name: "heat",
    usage: &[("<project> [air] [--upright] [--config name] [-o file]", "Temperature of the board and its parts (properties 'power' in W, 'rth' to the pads and 'rair' to the air past the board in K/W) in still air of so many °C, 25 if not given; -o writes all of it as JSON")],
    run: heat,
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
    let Some(net) = args.positional.get(1) else {
        let all = call("sim.feeds", &args.request(json!({}))?)?;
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
    let r = run_job("sim.run", &args.request(json!({ "net": net }))?, |_| {})?;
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
    finish(args, &r)
}

/// Findings, assumptions, and all of it into a file when one is given.
fn finish(args: &Args, r: &Value) -> Outcome {
    let of = |s: &str| list(r, "findings").filter(|f| f["severity"] == s).count();
    let report = json!({ "issues": r["findings"], "errors": of("error"), "warnings": of("warning") });
    let code = print_issues(&report, 18, |_| String::new(), "");
    println!("\nThis rests on:");
    list(r, "assumptions").filter_map(Value::as_str).for_each(|a| println!("- {a}"));
    if let Some(path) = &args.output {
        write(path, &pretty(r)?)?;
    }
    Ok(code)
}

fn heat(args: &Args) -> Outcome {
    let air = args.positional.get(1).map(|t| t.parse::<f64>().map_err(|_| format!("'{t}' is not a temperature in °C"))).transpose()?;
    let cooling = if args.has("--upright") { "upright" } else { "flat" };
    let r = run_job("sim.heat", &args.request(json!({ "air": air, "cooling": cooling }))?, |_| {})?;
    if let Some(why) = r["failed"].as_str() {
        return Err(why.to_string());
    }
    for p in list(&r, "parts") {
        let inside = p["inside"].as_f64().map_or(String::new(), |t| format!("  inside {t:.1} °C"));
        let aside = p["aside"].as_f64().map_or(String::new(), |w| format!("  {w:.3} W straight to the air"));
        println!("part  {:20} {:.3} W  board {:.1} °C{inside}{aside}", text(p, "ref"), number(p, "power"), number(p, "board"));
    }
    for n in list(&r, "nets") {
        let drop = n["drop"]["volts"].as_f64().map_or(String::new(), |v| format!("  drop {:.1} mV, cold {:.1} mV", v.abs() * 1e3, number(n, "coldDrop").abs() * 1e3));
        println!("net   {:20} {:.3} W{drop}", text(n, "net"), number(n, "power"));
    }
    println!("board: at most {:.1} °C, {:.1} °C on average\n", number(&r["hottest"], "temperature"), number(&r, "mean"));
    finish(args, &r)
}

//! What the parts of a design cost, with the prices in a file: the command line has no network access.

use std::process::ExitCode;

use electura_api::call;
use serde_json::{json, Value};

use crate::args::{read, text_of, Args, Outcome};
use crate::fab::now;
use crate::Verb;

pub const VERBS: &[Verb] = &[Verb {
    name: "cost",
    usage: &[(
        "<project> <prices.csv> [--boards=30] [--currency=EUR] [--config name] [-o file] [--json]",
        "Write the parts list with costs; the prices are CSV (mpn or number, quantity, price, currency, supplier, minimum, multiple, stock) or the JSON of parts.read",
    )],
    run,
}];

/// The offers in a file: a price list, or what `parts.read` gave.
fn offers(path: &str) -> Result<Value, String> {
    let text = read(path)?;
    if !text.trim_start().starts_with(['[', '{']) {
        return call("parts.readPrices", &json!({ "text": text, "date": now().map(|t| t[..10].to_string()) })).map_err(|e| format!("{path}: {e}"));
    }
    let json: Value = serde_json::from_str(&text).map_err(|e| format!("{path} is neither a price list nor JSON: {e}"))?;
    let list = if json.is_array() { json } else { json["parts"].clone() };
    if list.is_array() { Ok(list) } else { Err(format!("{path} has no list of parts")) }
}

fn run(args: &Args) -> Outcome {
    let prices = offers(args.need(1, "a file with prices")?)?;
    let boards = args.number("--boards")?.unwrap_or(1.0);
    if boards < 1.0 || boards.fract() != 0.0 || boards > 1e9 {
        return Err(format!("--boards needs a whole number from 1, not '{boards}'"));
    }
    let request = args.request(json!({ "offers": prices, "boards": boards as u64, "currency": args.text("--currency").map(str::to_uppercase) }))?;
    let report = call("parts.cost", &request)?;
    args.emit(&if args.has("--json") { text_of(report.clone()) } else { text_of(call("export.costCsv", &request)?) })?;
    for t in report["totals"].as_array().into_iter().flatten() {
        let amount = |k: &str| t[k].as_f64().unwrap_or(0.0);
        eprintln!("{} {:.2} for {boards} boards, {:.2} each ({} lines)", t["currency"].as_str().unwrap_or(""), amount("total"), amount("perBoard"), t["lines"]);
    }
    if report["unpriced"] != 0 {
        eprintln!("without a price: {} lines, not in the total", report["unpriced"]);
    }
    if report["short"] != 0 {
        eprintln!("not enough in stock: {} lines", report["short"]);
    }
    Ok(ExitCode::SUCCESS)
}

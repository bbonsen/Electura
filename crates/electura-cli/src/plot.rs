//! Finding things on the sheets, and the sheets on paper.

use crate::args::{write, Args, Outcome};
use crate::fab::now;
use crate::Verb;
use electura_api::call;
use electura_fab::base64;
use serde_json::json;
use std::path::Path;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[
    Verb { name: "find", usage: &[("<project> <text>", "Find parts, nets, sheets and notes on all sheets")], run: find },
    Verb {
        name: "plot",
        usage: &[
            ("<project> [paper] [--config name] [-o file.pdf] [--mono]", "Print the sheets to a PDF; paper is A4 to A0, Letter or Tabloid"),
            ("<project> [paper] --svg [-o directory] [--mono]", "The same as an SVG file for each sheet"),
        ],
        run: plot,
    },
];

fn find(args: &Args) -> Outcome {
    args.need(1, "a project and what to look for")?;
    let found = call("schematic.find", &json!({ "project": args.project()?, "query": args.positional[1..].join(" ") }))?;
    let hits = found["hits"].as_array().cloned().unwrap_or_default();
    for h in &hits {
        let text = |k: &str| h[k].as_str().unwrap_or("").to_string();
        println!("{:6} {:16} {:32} {}", text("kind"), text("text"), text("detail"), text("place"));
    }
    let total = found["total"].as_u64().unwrap_or(0);
    println!("{total} found{}", if total > hits.len() as u64 { format!(", the first {} shown", hits.len()) } else { String::new() });
    // Like grep: nothing found is not success.
    Ok(ExitCode::from(u8::from(total == 0)))
}

fn plot(args: &Args) -> Outcome {
    let request = args.request(json!({ "options": { "paper": args.positional.get(1), "mono": args.has("--mono"), "date": now() } }))?;
    if args.has("--svg") {
        let folder = Path::new(args.output.as_deref().unwrap_or("."));
        std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
        for page in call("plot.svg", &request)?["pages"].as_array().into_iter().flatten() {
            let path = folder.join(page["name"].as_str().unwrap_or("sheet.svg"));
            write(&path.to_string_lossy(), page["svg"].as_str().unwrap_or(""))?;
            println!("{}", path.display());
        }
        return Ok(ExitCode::SUCCESS);
    }
    let reply = call("plot.pdf", &request)?;
    for note in reply["notes"].as_array().into_iter().flatten() {
        eprintln!("note: {}", note.as_str().unwrap_or(""));
    }
    let path = args.output.as_deref().or(reply["name"].as_str()).unwrap_or("sheets.pdf");
    let data = base64::decode(reply["data"].as_str().unwrap_or(""))?;
    std::fs::write(path, data).map_err(|e| format!("cannot write {path}: {e}"))?;
    let pages = reply["pages"].as_array().map_or(0, Vec::len);
    println!("{path}: {pages} page{}", if pages == 1 { "" } else { "s" });
    Ok(ExitCode::SUCCESS)
}

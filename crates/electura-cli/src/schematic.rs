//! Checks and lists made from the schematic.

use crate::args::{pretty, print_issues, text_of, write, Args, Outcome};
use crate::Verb;
use electura_api::call;
use serde_json::json;
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[
    Verb { name: "check", usage: &[("<project.electura>", "Run the electrical rule check")], run: check },
    Verb { name: "netlist", usage: &[("<project> [-o file] [--json]", "Write a KiCad netlist (.net), or JSON")], run: netlist },
    Verb { name: "bom", usage: &[("<project> [-o file] [--jlcpcb]", "Write the bill of materials as CSV")], run: bom },
    Verb { name: "annotate", usage: &[("<project> [--reset]", "Number the parts (rewrites the file)")], run: annotate },
];

fn check(args: &Args) -> Outcome {
    let report = call("erc", &json!({ "project": args.project()? }))?;
    Ok(print_issues(&report, 24, |i| format!("  [{}]", i["path"].as_str().unwrap_or("")), ""))
}

fn netlist(args: &Args) -> Outcome {
    let name = if args.has("--json") { "netlist" } else { "export.kicadNetlist" };
    args.emit(&text_of(call(name, &json!({ "project": args.project()? }))?))?;
    Ok(ExitCode::SUCCESS)
}

fn bom(args: &Args) -> Outcome {
    let style = if args.has("--jlcpcb") { "jlcpcb" } else { "generic" };
    args.emit(&text_of(call("export.bomCsv", &json!({ "project": args.project()?, "style": style }))?))?;
    Ok(ExitCode::SUCCESS)
}

fn annotate(args: &Args) -> Outcome {
    let res = call("annotate", &json!({ "project": args.project()?, "reset": args.has("--reset") }))?;
    write(args.file()?, &pretty(&res["project"])?)?;
    println!("{} references changed", res["changed"]);
    Ok(ExitCode::SUCCESS)
}

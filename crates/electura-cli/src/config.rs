//! Board configurations. Changing them goes by `electura call config.<verb>`.

use crate::args::{Args, Outcome};
use crate::Verb;
use electura_api::call;
use serde_json::{json, Value};
use std::process::ExitCode;

pub const VERBS: &[Verb] = &[Verb {
    name: "config",
    usage: &[
        ("<project>", "List the configurations and layouts, and which layouts are behind the schematic"),
        ("<project> --table [-o file]", "Every component against every configuration, as CSV"),
    ],
    run: config,
}];

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v[key].as_array().into_iter().flatten()
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

fn field(t: &str) -> String {
    if t.contains([',', '"', '\n', '\r']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t.to_string() }
}

fn config(args: &Args) -> Outcome {
    let all = call("config.overview", &json!({ "project": args.project()? }))?;
    if args.has("--table") {
        let names = list(&all, "configurations").map(|c| text(c, "name"));
        let mut rows = vec![["Reference", "Value", "Footprint"].into_iter().chain(names).map(field).collect::<Vec<_>>().join(",")];
        for c in list(&all, "components") {
            let uses = list(c, "uses").map(|u| match u.as_str() {
                Some("fitted") => "fitted",
                Some("notFitted") => "not fitted",
                _ => "left out",
            });
            rows.push(["ref", "value", "footprint"].iter().map(|k| text(c, k)).chain(uses).map(field).collect::<Vec<_>>().join(","));
        }
        args.emit(&(rows.join("\n") + "\n"))?;
        return Ok(ExitCode::SUCCESS);
    }
    let name_of = |id: &Value| list(&all, "layouts").find(|l| l["id"] == *id).map_or("(missing)", |l| text(l, "name"));
    for c in list(&all, "configurations") {
        println!("configuration  {:20} layout {:20} {} fitted, {} not fitted, {} left out", text(c, "name"), name_of(&c["layout"]), c["fitted"], c["notFitted"], c["leftOut"]);
    }
    for l in list(&all, "layouts") {
        let size = l["size"].as_array().map_or("no outline".to_string(), |s| format!("{:.1} x {:.1} mm", s[0].as_f64().unwrap_or(0.0), s[1].as_f64().unwrap_or(0.0)));
        let changes: usize = ["added", "removed", "changed"].iter().map(|k| l["behind"][k].as_array().map_or(0, Vec::len)).sum();
        let state = if changes == 0 { "in step".to_string() } else { format!("{changes} behind the schematic") };
        println!("layout         {:20} {size}, {} layers, {} components, {state}", text(l, "name"), l["layers"], l["components"]);
    }
    Ok(ExitCode::SUCCESS)
}

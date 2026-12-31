//! Automatic routing. With `config`, on the layout that configuration uses; `project` in the result is
//! then the project as the configuration sees it, as with `place.run`.

use crate::args::project;
use crate::{Area, JobKind};
use electura_autoroute::{Options, Router};
use electura_core::job::Job;
use serde::Deserialize;
use serde_json::Value;

pub const AREA: Area = Area {
    commands: &[],
    jobs: &[JobKind {
        name: "autoroute.run",
        about: "{project, config?, nets?: [name], components?: [ref], redo?, effort?} -> a proposal with {report: {routed, open: [{net, from, to, fromItem, toItem, why, blockers: [{item, text, at}]}], length, vias, redone, narrowed}}: route what is open on the board, or only these nets and the connections of these components. Tracks drawn by hand and locked ones stay; redo lays the earlier automatic ones anew. The preview is {lines: [[layer, width, x1, y1, x2, y2]], vias: [[x, y, diameter]]}. Apply it with the same `config`.",
        start,
    }],
};

fn start(args: &Value) -> Result<Box<dyn Job>, String> {
    // Everything beside the project is optional and may be null.
    let given: serde_json::Map<String, Value> = ["nets", "components", "redo", "effort"].iter().filter_map(|k| Some((k.to_string(), args.get(k).filter(|v| !v.is_null())?.clone()))).collect();
    let options = Options::deserialize(Value::Object(given)).map_err(|e| format!("options: {e}"))?;
    Ok(Box::new(Router::new(&project(args)?, &options)?))
}

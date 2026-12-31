//! Automatic placement. With `config`, on the layout that configuration uses: as with every proposal
//! made that way, `project` in the result is the project as the configuration sees it, and
//! `proposal.apply` with the same `config` puts the changes where they belong.

use crate::args::{out, project};
use crate::{Area, Command, JobKind};
use electura_core::job::Job;
use electura_place::{Options, Placer};
use serde::Deserialize;
use serde_json::Value;

pub const AREA: Area = Area {
    commands: &[Command {
        name: "place.measure",
        about: "{project, config?} -> {connections, length, crossings, outside, overlaps}: how good the arrangement on the board is; lengths in mm.",
        run: |a| out(electura_place::measure(&project(a)?)),
    }],
    jobs: &[JobKind {
        name: "place.run",
        about: "{project, config?, components?: [ref], start?: fresh|current, seed?, effort?, room?: 0..3, within?: mm} -> a proposal with {report: {before, after, placed, unplaced, kept, decoupling}}: place the components of the board, or some of them. Locked ones stay. Apply it with the same `config`.",
        start,
    }],
};

fn start(args: &Value) -> Result<Box<dyn Job>, String> {
    // Everything beside the project is optional and may be null.
    let given: serde_json::Map<String, Value> =
        ["components", "start", "seed", "effort", "room", "within"].iter().filter_map(|k| Some((k.to_string(), args.get(k).filter(|v| !v.is_null())?.clone()))).collect();
    let options = Options::deserialize(Value::Object(given)).map_err(|e| format!("options: {e}"))?;
    Ok(Box::new(Placer::new(&project(args)?, &options)?))
}

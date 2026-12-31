//! Finding things in the schematic.

use crate::args::{arg, opt, out};
use crate::{Area, Command};
use electura_core::{find::find, Project};
use serde_json::Value;

pub const AREA: Area = Area {
    commands: &[Command {
        name: "schematic.find",
        about: "Find parts, nets, sheets and notes on all sheets: {project, query, limit?} -> {hits, total}, each hit with its sheet and position.",
        run: search,
    }],
    jobs: &[],
};

fn search(args: &Value) -> Result<Value, String> {
    out(find(&arg::<Project>(args, "project")?, &arg::<String>(args, "query")?, opt(args, "limit")?.unwrap_or(200)))
}

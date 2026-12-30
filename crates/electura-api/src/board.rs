//! The board: in step with the schematic, its copper, its check. With `config`, the layout that
//! configuration uses.

use crate::args::{change, out, project};
use crate::{Area, Command};
use electura_core::{board, drc, netlist, pour};
use serde_json::{json, Value};

pub const AREA: Area = Area {
    commands: &[
        Command { name: "board.sync", about: "{project, config?} -> {project, report}: bring the board in step with the schematic.", run: sync },
        Command {
            name: "board.drc",
            about: "{project, config?} -> {issues, errors, warnings, ratsnest}: the design rule check.",
            run: |a| out(drc::check(&project(a)?)),
        },
        Command { name: "board.pads", about: "{project, config?} -> every pad at its place on the board, with its net.", run: pads },
        Command {
            name: "board.pour",
            about: "{project, config?} -> [{zone, net, layer, areas: [{outline, holes}]}]: the copper of every zone.",
            run: |a| out(pour::pour(&project(a)?)),
        },
    ],
    jobs: &[],
};

fn sync(args: &Value) -> Result<Value, String> {
    let (project, report) = change(args, |p| Ok(board::sync(p, &electura_footprints::generate)))?;
    Ok(json!({ "project": project, "report": report }))
}

fn pads(args: &Value) -> Result<Value, String> {
    let project = project(args)?;
    out(board::placed_pads(&project, &netlist::netlist(&project)))
}

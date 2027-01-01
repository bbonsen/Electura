//! The board: in step with the schematic, its copper, its check. With `config`, the layout that
//! configuration uses.

use crate::args::{arg, change, opt, out, project};
use crate::{Area, Command};
use electura_core::{board, config, drc, netlist, pour, renumber, teardrop, Project};
use serde_json::{json, Value};

pub const AREA: Area = Area {
    commands: &[
        Command { name: "board.sync", about: "{project, config?} -> {project, report}: bring the board in step with the schematic.", run: sync },
        Command {
            name: "board.drc",
            about: "{project, config?, copper?} -> {issues, errors, warnings, ratsnest, copper?, teardrops?}: the design rule check. With copper: true also what board.pour and board.teardrops give.",
            run: check,
        },
        Command { name: "board.pads", about: "{project, config?} -> every pad at its place on the board, with its net.", run: pads },
        Command {
            name: "board.pour",
            about: "{project, config?} -> [{zone, net, layer, areas: [{outline, holes}]}]: the copper of every zone.",
            run: |a| out(pour::pour(&project(a)?)),
        },
        Command {
            name: "board.teardrops",
            about: "{project, config?} -> [{track, net, layer, at, outline}]: the teardrops the design rules ask for, as far as there is room.",
            run: |a| project(a).and_then(|p| out(teardrop::teardrops(&p, &netlist::netlist(&p)))),
        },
        Command {
            name: "board.renumber",
            about: "{project, config?} -> proposal: number the components in the order they lie on the board, in the schematic too.",
            run: renumber_by_place,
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

fn check(args: &Value) -> Result<Value, String> {
    let project = project(args)?;
    let list = netlist::netlist(&project);
    let (report, copper) = drc::check_and_pour(&project, &list);
    let mut report = out(report)?;
    if opt(args, "copper")?.unwrap_or(false) {
        let drops = teardrop::teardrops(&project, &list);
        report["copper"] = out(copper)?;
        report["teardrops"] = out(drops)?;
    }
    Ok(report)
}

fn renumber_by_place(args: &Value) -> Result<Value, String> {
    let before: Project = arg(args, "project")?;
    let seen = project(args)?;
    out(match opt::<String>(args, "config")? {
        Some(c) => renumber::renumber(&before, &seen, |after| config::store(&before, &c, after)),
        None => renumber::renumber(&before, &seen, Ok),
    }?)
}

//! What can be computed from the schematic: nets, the electrical check, numbering, the parts list.

use crate::args::{arg, opt, out, project};
use crate::{Area, Command};
use electura_core::{annotate, bom, bus, erc, netlist, Project};
use serde_json::{json, Value};

pub const AREA: Area = Area {
    commands: &[
        Command { name: "netlist", about: "{project, config?} -> nets, components and sheet instances.", run: |a| out(netlist::netlist(&project(a)?)) },
        Command { name: "erc", about: "{project} -> electrical rule check: issues plus the netlist.", run: |a| out(erc::check(&arg::<Project>(a, "project")?)) },
        Command { name: "annotate", about: "{project, reset?} -> {project, changed}: number the parts.", run: number },
        Command { name: "bom", about: "{project, config?} -> bill of materials rows.", run: |a| out(bom::bom(&netlist::netlist(&project(a)?))) },
        Command { name: "export.bomCsv", about: "{project, style?: generic|jlcpcb, config?} -> CSV text.", run: bom_csv },
        Command { name: "bus.members", about: "{text} -> member net names of a bus name, or null.", run: |a| out(bus::members(&arg::<String>(a, "text")?)) },
    ],
    jobs: &[],
};

fn number(args: &Value) -> Result<Value, String> {
    let mut project: Project = arg(args, "project")?;
    let changed = annotate::annotate(&mut project, opt(args, "reset")?.unwrap_or(false));
    Ok(json!({ "project": project, "changed": changed }))
}

fn bom_csv(args: &Value) -> Result<Value, String> {
    let rows = bom::bom(&netlist::netlist(&project(args)?));
    out(bom::bom_csv(&rows, &opt::<String>(args, "style")?.unwrap_or_else(|| "generic".into())))
}

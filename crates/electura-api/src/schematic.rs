//! What can be computed from the schematic: nets, the electrical check, numbering, the parts list.

use crate::args::{arg, opt, out, project};
use crate::{Area, Command};
use electura_core::picture::{self, Picture};
use electura_core::{annotate, base64, bom, bus, erc, netlist, Project};
use serde_json::{json, Value};

pub const AREA: Area = Area {
    commands: &[
        Command { name: "netlist", about: "{project, config?} -> nets, components and sheet instances.", run: |a| out(netlist::netlist(&project(a)?)) },
        Command { name: "erc", about: "{project, config?} -> electrical rule check: issues plus the netlist.", run: |a| out(erc::check(&project(a)?)) },
        Command { name: "annotate", about: "{project, reset?} -> {project, changed}: number the parts.", run: number },
        Command { name: "bom", about: "{project, config?} -> bill of materials rows.", run: |a| out(bom::bom(&netlist::netlist(&project(a)?))) },
        Command { name: "export.bomCsv", about: "{project, style?: generic|jlcpcb, config?} -> CSV text.", run: bom_csv },
        Command { name: "bus.members", about: "{text} -> member net names of a bus name, or null.", run: |a| out(bus::members(&arg::<String>(a, "text")?)) },
        Command { name: "picture.read", about: "{picture: {kind, data in base64}} -> {kind, width, height, data}: the PNG or JPEG without anything that is no picture, or an error when it cannot be shown.", run: read_picture },
    ],
    jobs: &[],
};

fn number(args: &Value) -> Result<Value, String> {
    let mut project: Project = arg(args, "project")?;
    let changed = annotate::annotate(&mut project, opt(args, "reset")?.unwrap_or(false));
    Ok(json!({ "project": project, "changed": changed }))
}

/// A project may come from anybody: the window shows a picture only after this.
fn read_picture(args: &Value) -> Result<Value, String> {
    let (file, info) = arg::<Picture>(args, "picture")?.read()?;
    let file = picture::plain(&file, info.kind);
    Ok(json!({ "kind": info.kind, "width": info.width, "height": info.height, "data": base64::encode(&file) }))
}

fn bom_csv(args: &Value) -> Result<Value, String> {
    let rows = bom::bom(&netlist::netlist(&project(args)?));
    out(bom::bom_csv(&rows, &opt::<String>(args, "style")?.unwrap_or_else(|| "generic".into())))
}

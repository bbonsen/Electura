//! What the copper does to the current in it. With `config`, on the layout and with the parts of that
//! configuration.

use crate::args::{arg, change, out, project};
use crate::{Area, Command, JobKind};
use electura_core::job::Job;
use electura_core::netlist::netlist;
use electura_sim::{Analyser, Assignment, Options};
use serde::Deserialize;
use serde_json::{json, Value};

pub const AREA: Area = Area {
    commands: &[
        Command {
            name: "sim.feeds",
            about: "{project, config?} -> {feeds: [{ref, kind: source|load, net, pins, value}], notFitted, problems, grounds: [net]}: the sources (volts) and loads (amperes) on all nets, and which nets are called like ground.",
            run: feeds,
        },
        Command {
            name: "sim.assign",
            about: "{project, config?, ref, net, kind?: source|load, value?, pins?} -> {project, twins}: make pins of a part a source of so many volts or a load of so many amperes, or neither. `twins` are the parts that share the change, as their sheet is used several times.",
            run: assign,
        },
    ],
    jobs: &[JobKind {
        name: "sim.run",
        about: "{project, config?, net, temperature?, rise?, plating?, drop?, fineness?} -> {drop, power, sources, loads, carriers, planes, findings, assumptions, fields, ...}, or {failed: why}: voltage, current density and loss in the copper of a net, for direct current. Volts, amperes, watts, mm, °C, plating in µm, drop in %.",
        start,
    }],
};

fn feeds(args: &Value) -> Result<Value, String> {
    let names = netlist(&project(args)?);
    let mut all = out(electura_sim::feeds(&names))?;
    all["grounds"] = names.nets.iter().map(|n| n.name.as_str()).filter(|n| electura_sim::is_ground(n)).collect();
    Ok(all)
}

fn assign(args: &Value) -> Result<Value, String> {
    let given: Assignment = Assignment::deserialize(args).map_err(|e| format!("assignment: {e}"))?;
    let (project, twins) = change(args, |p| {
        let names = netlist(p);
        electura_sim::assign(p, &names, &given)
    })?;
    Ok(json!({ "project": project, "twins": twins }))
}

fn start(args: &Value) -> Result<Box<dyn Job>, String> {
    arg::<String>(args, "net")?;
    // Everything else is optional and may be null.
    let given: serde_json::Map<String, Value> =
        ["net", "temperature", "rise", "plating", "drop", "fineness"].iter().filter_map(|k| Some((k.to_string(), args.get(k).filter(|v| !v.is_null())?.clone()))).collect();
    let options = Options::deserialize(Value::Object(given)).map_err(|e| format!("options: {e}"))?;
    Ok(Box::new(Analyser::new(&project(args)?, &options)?))
}

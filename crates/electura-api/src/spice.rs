//! Simulation of the circuit, like SPICE. What is set up for it is `simulation` in the project, see
//! [`electura_core::simulation`]. With `config`, with the parts of that configuration.

use crate::args::{arg, opt, out, project};
use crate::{Area, Command, JobKind};
use electura_core::job::Job;
use electura_core::netlist::netlist;
use electura_sim::Kind;
use electura_spice::deck::Outline;
use electura_spice::{csv, models, Run, Supply};
use serde_json::{json, Value};

pub const AREA: Area = Area {
    commands: &[
        Command {
            name: "spice.check",
            about: "{project, config?} -> {parts: [{ref, parts, status: exact|typical|model|open|missing|out|notFitted, as, kind?, choices, model?, settings, pins, nodes?, why?}], findings: [{severity, code, message, path, sheet, x?, y?, items, fix?}], ground, assumptions, leftOut, sweeps, kinds}: what each part is in the simulation, and what has to be done before a run. A part is changed by its properties `model` (the name of a loaded model, builtin:<kind>, or none), `modelPins` (pin=node, …) and `modelValues` (key=number, …).",
            run: check,
        },
        Command {
            name: "spice.netlist",
            about: "{project, config?} -> text: the circuit for another simulator, as SPICE reads it, with the run that is set up.",
            run: export,
        },
        Command {
            name: "spice.readModel",
            about: "{text, name?} -> {models: [{name, kind, nodes: [{name, about?}]}]}, or with `name` {text}: the models in a file of a maker, or the part of the file that one model needs, to keep in the project under simulation.models.",
            run: read_model,
        },
        Command {
            name: "spice.csv",
            about: "{result, signals?: [id]} -> text: the result of spice.run as a table for a spreadsheet.",
            run: table,
        },
    ],
    jobs: &[JobKind {
        name: "spice.run",
        about: "{project, config?} -> {kind, findings, assumptions, leftOut, ground, x?: {label, unit, log, values}, signals?: [{id, name, unit, values, phase?, measures, probe?}], point?: {nets, pins, power, probes}, stopped?}, with {failed: why} when there is no solution: calculates what `simulation.run` in the project asks for. Volts, amperes, watts, seconds, hertz; over frequency in dB and degrees. A stopped run keeps what it has.",
        start,
    }],
};

fn read(args: &Value, make: fn(&electura_core::Project, &electura_core::netlist::Netlist, &[Supply]) -> Run) -> Result<Run, String> {
    let project = project(args)?;
    let names = netlist(&project);
    let feeds = electura_sim::feeds(&names);
    let supplies: Vec<Supply> = feeds.feeds.iter().filter(|f| f.kind == Kind::Source).map(|f| Supply { reference: f.reference.clone(), net: f.net.clone(), value: f.value }).collect();
    Ok(make(&project, &names, &supplies))
}

fn check(args: &Value) -> Result<Value, String> {
    Ok(read(args, Run::plain)?.check())
}

fn export(args: &Value) -> Result<Value, String> {
    out(read(args, Run::plain)?.netlist())
}

fn read_model(args: &Value) -> Result<Value, String> {
    let text: String = arg(args, "text")?;
    match opt::<String>(args, "name")? {
        None => Ok(json!({ "models": models::read(&text)? })),
        Some(name) => Ok(json!({ "text": Outline::new(&text)?.extract(&name).ok_or_else(|| format!("there is no model {name} in this file"))? })),
    }
}

fn table(args: &Value) -> Result<Value, String> {
    let only: Option<Vec<String>> = opt(args, "signals")?;
    out(csv(args.get("result").ok_or("missing argument 'result'")?, only.as_deref())?)
}

fn start(args: &Value) -> Result<Box<dyn Job>, String> {
    Ok(Box::new(read(args, Run::new)?))
}

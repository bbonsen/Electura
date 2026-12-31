//! What the copper does to the current in it, and how warm the board gets. With `config`, on the layout and with the parts of that
//! configuration.

use crate::args::{arg, change, out, project};
use crate::{Area, Command, JobKind};
use electura_core::job::Job;
use electura_core::netlist::netlist;
use electura_sim::{Analyser, Assignment, HeatAnalyser, HeatOptions, Options, Warmth};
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
        Command {
            name: "sim.heatParts",
            about: "{project, config?} -> {parts: [{ref, value, power, rth?, rair?, pins}], notFitted, problems}: what the parts dissipate (property `power`, W) and their thermal resistance from chip to pads (`rth`, K/W) and from chip to air past the board, through housing or heat sink (`rair`, K/W).",
            run: heat_parts,
        },
        Command {
            name: "sim.assignHeat",
            about: "{project, config?, ref, power?, pins?, rth?, rair?} -> {project, twins}: set what a part dissipates in watts, the pins that heat goes through ([] for the usual ones), its thermal resistance from chip to pads in K/W, and `rair`, the one from chip to air past the board: heat sink or housing alone, not the θJA of a datasheet for a part soldered to a board. What is left out stays, 0 takes it away. `twins` as in sim.assign.",
            run: assign_heat,
        },
    ],
    jobs: &[JobKind {
        name: "sim.run",
        about: "{project, config?, net, temperature?, rise?, plating?, drop?, fineness?} -> {drop, power, sources, loads, carriers, planes, findings, assumptions, fields, ...}, or {failed: why}: voltage, current density and loss in the copper of a net, for direct current. Volts, amperes, watts, mm, °C, plating in µm, drop in %.",
        start,
    }, JobKind {
        name: "sim.heat",
        about: "{project, config?, air?, cooling?: flat|upright|flow|fixed, speed?, coefficient?, emissivity?, along?, through?, plating?, boardLimit?, partLimit?, fineness?} -> {hottest, parts, nets, carriers, power, mean, findings, assumptions, fields, ...}, or {failed: why}: temperature of the board and its parts, from what they dissipate and from the loss in all nets with a source and a load. °C, W, W/(m² K), W/(m K), m/s, mm, plating in µm.",
        start: start_heat,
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

fn heat_parts(args: &Value) -> Result<Value, String> {
    out(electura_sim::heat_parts(&netlist(&project(args)?)))
}

fn assign_heat(args: &Value) -> Result<Value, String> {
    let given = Warmth::deserialize(args).map_err(|e| format!("heat: {e}"))?;
    let (project, twins) = change(args, |p| {
        let names = netlist(p);
        electura_sim::assign_heat(p, &names, &given)
    })?;
    Ok(json!({ "project": project, "twins": twins }))
}

/// The arguments of these names that are there and not null.
fn options<T: for<'a> Deserialize<'a>>(args: &Value, names: &[&str]) -> Result<T, String> {
    let given: serde_json::Map<String, Value> = names.iter().filter_map(|k| Some((k.to_string(), args.get(k).filter(|v| !v.is_null())?.clone()))).collect();
    T::deserialize(Value::Object(given)).map_err(|e| format!("options: {e}"))
}

fn start(args: &Value) -> Result<Box<dyn Job>, String> {
    arg::<String>(args, "net")?;
    let options: Options = options(args, &["net", "temperature", "rise", "plating", "drop", "fineness"])?;
    Ok(Box::new(Analyser::new(&project(args)?, &options)?))
}

fn start_heat(args: &Value) -> Result<Box<dyn Job>, String> {
    let options: HeatOptions = options(args, &["air", "cooling", "speed", "coefficient", "emissivity", "along", "through", "plating", "boardLimit", "partLimit", "fineness"])?;
    Ok(Box::new(HeatAnalyser::new(&project(args)?, &options)?))
}

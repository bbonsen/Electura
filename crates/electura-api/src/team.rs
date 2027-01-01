//! The library of a company or team. The host fetches the files or sends the requests and keeps the
//! last copy; these commands read what came, and hold a design against it.

use electura_core::netlist::netlist;
use electura_fab::base64;
use electura_parts::team::check::{self, Drawings};
use electura_parts::team::service::{self, Ask};
use electura_parts::team::{folder, template, Approved};
use serde_json::{json, Value};
use std::collections::BTreeMap;

use crate::args::{arg, opt, out, project};
use crate::{Area, Command};

pub const AREA: Area = Area {
    commands: &[
        Command {
            name: "team.read",
            about: "{files: {path: text}, data?: {path: base64}} -> {name, parts, notes}: the approved parts in a folder, from CSV tables, or an SQLite file with or without a .kicad_dbl. Paths begin with the folder's name.",
            run: read,
        },
        Command { name: "team.service", about: "{address} -> {address, next}: a web service in the format of KiCad's HTTP libraries, and the first request to it.", run: |a| Ok(json!({ "address": service::address(&arg::<String>(a, "address")?)?, "next": service::begin() })) },
        Command {
            name: "team.readReply",
            about: "{ask, status, body} -> {parts, next, notes} or {problem: {kind: key|limit|failed, message}}: a reply of such a service, and what to ask next.",
            run: |a| match service::read(&arg::<Ask>(a, "ask")?, arg(a, "status")?, &arg::<String>(a, "body")?) {
                Ok(answer) => out(answer),
                Err(problem) => Ok(json!({ "problem": problem })),
            },
        },
        Command { name: "team.join", about: "{name, parts, notes?} -> {name, parts, notes}: what the replies brought, each number once.", run: |a| out(service::join(&arg::<String>(a, "name")?, arg(a, "parts")?, opt(a, "notes")?.unwrap_or_default())?) },
        Command {
            name: "team.check",
            about: "{project, config?, parts, symbols?, footprints?} -> {findings, parts, good}: what in a design is not from the library, or is not as the library has it. Drawings by the names the library uses.",
            run: |a| {
                let project = project(a)?;
                out(check::check(&project, &netlist(&project), &arg::<Vec<Approved>>(a, "parts")?, &drawings(a)?))
            },
        },
        Command {
            name: "team.take",
            about: "{project, config?, parts, symbols?, footprints?, refs?, assign?: {ref: number}} -> proposal that makes parts what the library says.",
            run: take,
        },
        Command { name: "team.template", about: "{project, config?} -> CSV to begin a library with: every part of a design once.", run: |a| out(template(&netlist(&project(a)?))) },
    ],
    jobs: &[],
};

fn read(args: &Value) -> Result<Value, String> {
    let data: BTreeMap<String, String> = opt(args, "data")?.unwrap_or_default();
    let data = data.into_iter().map(|(name, text)| base64::decode(&text).map(|d| (name.clone(), d)).map_err(|e| format!("{name}: {e}"))).collect::<Result<BTreeMap<_, _>, _>>()?;
    out(folder::read(&arg(args, "files")?, &data)?)
}

fn drawings(args: &Value) -> Result<Drawings, String> {
    Ok(Drawings { symbols: opt(args, "symbols")?.unwrap_or_default(), footprints: opt(args, "footprints")?.unwrap_or_default() })
}

fn take(args: &Value) -> Result<Value, String> {
    // What is fitted depends on the configuration; what is changed is the whole project.
    let whole = arg(args, "project")?;
    let (refs, assign): (Option<Vec<String>>, Option<BTreeMap<String, String>>) = (opt(args, "refs")?, opt(args, "assign")?);
    out(check::take(&whole, &netlist(&project(args)?), &arg::<Vec<Approved>>(args, "parts")?, &drawings(args)?, refs.as_deref(), &assign.unwrap_or_default())?)
}

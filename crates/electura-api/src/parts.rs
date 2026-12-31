//! Part suppliers and what a design costs. The host sends the requests and has the keys; these commands
//! say what to ask and read the replies.

use electura_core::netlist::netlist;
use electura_core::Symbol;
use electura_parts::cost::{self, Need, Options};
use electura_parts::source::{self, read, Info, Place, Reply, SOURCES};
use electura_parts::{fit, list, Found};
use serde_json::{json, Value};

use crate::args::{arg, opt, out, project};
use crate::{Area, Command};

pub const AREA: Area = Area {
    commands: &[
        Command {
            name: "parts.sources",
            about: "{} -> part sources: where requests and keys go, how to get a key, limits and terms. One with `closed` may not be used, and says why.",
            run: |_| out(SOURCES.iter().map(|s| s.info()).collect::<Vec<&Info>>()),
        },
        Command { name: "parts.search", about: "{source, query, country?, currency?} -> the request {method, url, headers, body} for a search; the host adds the key.", run: search },
        Command {
            name: "parts.lookup",
            about: "{project, config?, source, country?, currency?} -> {requests, numbers}: what to ask a source for the prices of everything that is fitted.",
            run: lookup,
        },
        Command {
            name: "parts.read",
            about: "{source, status, body, retryAfter?, date?, all?} -> {parts} or {problem: {kind: key|limit|failed, message, retryAfter}}. With `all`, every way a part is packed.",
            run: read_reply,
        },
        Command {
            name: "parts.readPrices",
            about: "{text, date?} -> offers from a price list of one's own: CSV with the columns mpn or number, quantity, price, and as you like currency, supplier, minimum, multiple, stock.",
            run: |a| out(list::read(&arg::<String>(a, "text")?, &opt::<String>(a, "date")?.unwrap_or_default())?),
        },
        Command {
            name: "parts.fit",
            about: "{part, symbols?, symbol?} -> {symbols, footprints, value}: what of the library could belong to a found part, with the reason. `symbols` are the user's own, `symbol` is the one chosen.",
            run: fits,
        },
        Command { name: "parts.cost", about: "{project, config?, offers, boards?, currency?, choose?: {ref: offer id}} -> lines, one total per currency, and what has no price.", run: |a| out(report(a)?) },
        Command {
            name: "export.costCsv",
            about: "{project, config?, offers, boards?, currency?, choose?} -> parts list with costs as CSV, without the prices a source does not allow in a file.",
            run: |a| out(cost::csv(&report(a)?)),
        },
    ],
    jobs: &[],
};

/// A source that may be used.
fn wanted(args: &Value) -> Result<&'static dyn source::Source, String> {
    let source = source::source(&arg::<String>(args, "source")?)?;
    match source.info().closed {
        Some(why) => Err(format!("{} cannot be used yet. {why}", source.info().name)),
        None => Ok(source),
    }
}

fn place(args: &Value) -> Result<Place, String> {
    Ok(Place { country: opt(args, "country")?, currency: opt(args, "currency")? })
}

fn search(args: &Value) -> Result<Value, String> {
    let query: String = arg(args, "query")?;
    if query.trim().is_empty() {
        return Err("Type what to look for.".into());
    }
    out(wanted(args)?.search(&query, &place(args)?))
}

fn needed(args: &Value) -> Result<Vec<Need>, String> {
    Ok(cost::needs(&netlist(&project(args)?)))
}

fn lookup(args: &Value) -> Result<Value, String> {
    let source = wanted(args)?;
    let numbers = source::numbers(source.info().id, &needed(args)?);
    Ok(json!({ "requests": source.lookup(&numbers, &place(args)?), "numbers": numbers.len() }))
}

fn read_reply(args: &Value) -> Result<Value, String> {
    let reply: Reply = serde_json::from_value(args.clone()).map_err(|e| e.to_string())?;
    Ok(match read(wanted(args)?, &reply) {
        // What a part in the design gets when this one is chosen goes with it.
        Ok(parts) => json!({ "parts": parts.iter().map(|p| {
            let mut v = out(p)?;
            v["props"] = out(p.props())?;
            Ok(v)
        }).collect::<Result<Vec<Value>, String>>()? }),
        Err(problem) => json!({ "problem": problem }),
    })
}

fn fits(args: &Value) -> Result<Value, String> {
    let part: Found = arg(args, "part")?;
    let own: Vec<Symbol> = opt(args, "symbols")?.unwrap_or_default();
    let builtin = electura_library::builtin();
    let library: Vec<&Symbol> = own.iter().chain(&builtin).collect();
    let chosen = opt::<String>(args, "symbol")?.map(|id| library.iter().copied().find(|s| s.id == id).ok_or_else(|| format!("there is no symbol '{id}'"))).transpose()?;
    let prints: Vec<fit::Footprint> = electura_footprints::catalog().into_iter().map(|e| fit::Footprint { id: e.id, pads: e.pads }).collect();
    out(fit::fit(&part, &library, chosen, &prints))
}

fn report(args: &Value) -> Result<cost::Report, String> {
    let options = Options { boards: opt(args, "boards")?, currency: opt(args, "currency")?, choose: opt(args, "choose")?.unwrap_or_default() };
    Ok(cost::cost(needed(args)?, &arg::<Vec<Found>>(args, "offers")?, &options))
}

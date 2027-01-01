//! Plugins: what the hosts need to take one in and to run it. None of these commands runs a plugin;
//! that is done in a web worker of the interface (`ui/src/features/plugins`). Files travel as base64.

use crate::args::{arg, opt, out};
use crate::{Area, Command};
use electura_core::{proposal, Project};
use electura_fab::base64;
use electura_plugin::manifest::{Had, Release};
use electura_plugin::reply::{check, Cause};
use electura_plugin::{module, May};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const AREA: Area = Area {
    commands: &[
        Command {
            name: "plugin.open",
            about: "{data: base64, source?, had?: {version, source, may}} -> {plugin, size, asks, module: base64, question}: read a plugin, what it says it needs and the module to run, with its memory limited. `question` is for the user, before it is installed.",
            run: open,
        },
        Command { name: "plugin.pack", about: "{module: base64, plugin: text of plugin.json} -> {data: base64}: put the description into a WebAssembly module, which makes it a plugin.", run: pack },
        Command { name: "plugin.describe", about: "{data: base64, file} -> what belongs into electura-plugin.json in a repository, so that the plugin can be installed from its git address.", run: describe },
        Command { name: "plugin.reply", about: "{reply, may, cause: user|change} -> the answer of a plugin, checked: an error when it is not of the agreed form or goes beyond what the plugin may do.", run: reply },
        Command { name: "plugin.proposal", about: "{title, summary?, before, after} -> a proposal from a design that a plugin gave back; an error when that design does not hold together.", run: propose },
    ],
    jobs: &[],
};

fn open(args: &Value) -> Result<Value, String> {
    let data = base64::decode(&arg::<String>(args, "data")?)?;
    let opened = module::open(&data)?;
    let source = opt::<String>(args, "source")?.unwrap_or_else(|| "an unknown place".into());
    let question = opened.manifest.question(&source, data.len() as u64, opt::<Had>(args, "had")?.as_ref());
    Ok(json!({ "plugin": opened.manifest, "size": data.len(), "asks": opened.manifest.may.in_words(), "module": base64::encode(&opened.module), "question": question }))
}

fn pack(args: &Value) -> Result<Value, String> {
    let module = base64::decode(&arg::<String>(args, "module")?)?;
    Ok(json!({ "data": base64::encode(&module::pack(&module, arg::<String>(args, "plugin")?.as_bytes())?) }))
}

fn describe(args: &Value) -> Result<Value, String> {
    let data = base64::decode(&arg::<String>(args, "data")?)?;
    let release = Release { file: arg(args, "file")?, size: data.len() as u64, plugin: module::open(&data)?.manifest };
    Release::read(&serde_json::to_vec(&release).map_err(|e| e.to_string())?)?;
    out(release)
}

fn reply(args: &Value) -> Result<Value, String> {
    out(check(args.get("reply").cloned().unwrap_or_default(), &arg::<May>(args, "may")?, arg::<Cause>(args, "cause")?)?)
}

fn propose(args: &Value) -> Result<Value, String> {
    let before: Project = arg(args, "before")?;
    let after: Project = arg(args, "after").map_err(|e| format!("it gave back a design that cannot be read: {e}"))?;
    sound(&after, args.get("after").unwrap_or(&Value::Null)).map_err(|e| format!("it gave back a design that does not hold together: {e}"))?;
    out(proposal::between(&arg::<String>(args, "title")?, &opt::<String>(args, "summary")?.unwrap_or_default(), &before, after))
}

/// Farther out nothing is drawn or calculated in any sense, in millimetres as in units of the sheet.
const FAR: f64 = 100_000.0;

/// What the rest of the program takes for granted in a design and its reader does not look at.
fn sound(p: &Project, json: &Value) -> Result<(), String> {
    let sheets: BTreeSet<&str> = p.sheets.iter().map(|s| s.id.as_str()).collect();
    if sheets.len() != p.sheets.len() {
        return Err("two sheets have the same id".into());
    }
    if !sheets.contains(p.root.as_str()) {
        return Err("there is no top sheet".into());
    }
    for s in &p.sheets {
        if let Some(b) = s.blocks.iter().find(|b| !sheets.contains(b.sheet.as_str())) {
            return Err(format!("the block '{}' leads to a sheet that is not there", b.name));
        }
        if let Some(part) = s.parts.iter().find(|x| !p.symbols.contains_key(&x.symbol)) {
            return Err(format!("the symbol '{}' of the part {} is not there", part.symbol, part.reference));
        }
        let ids = s.parts.iter().map(|x| &x.id).chain(s.wires.iter().map(|x| &x.id)).chain(s.labels.iter().map(|x| &x.id));
        once(ids.chain(s.blocks.iter().map(|x| &x.id)).chain(s.flags.iter().map(|x| &x.id)).chain(s.texts.iter().map(|x| &x.id)).chain(s.drawings.iter().map(|x| &x.id)))?;
    }
    for b in p.board.iter().chain(p.layouts.iter().map(|l| &l.board)) {
        once(b.components.iter().map(|x| &x.reference))?;
        once(b.tracks.iter().map(|x| &x.id))?;
        once(b.vias.iter().map(|x| &x.id))?;
        once(b.zones.iter().map(|x| &x.id))?;
        if let Some(c) = b.components.iter().find(|c| !p.footprints.contains_key(&c.footprint)) {
            return Err(format!("the footprint '{}' of {} is not there", c.footprint, c.reference));
        }
        let layers = b.stackup.copper.len();
        if b.tracks.iter().any(|t| t.layer >= layers) || b.zones.iter().any(|z| z.layer >= layers) {
            return Err("there is copper on a layer that the board does not have".into());
        }
    }
    for key in ["sheets", "symbols", "footprints", "board", "layouts"] {
        if let Some(n) = far(&json[key]) {
            return Err(format!("something in '{key}' is at {n}, which is out of all reach"));
        }
    }
    Ok(())
}

fn once<'a>(ids: impl Iterator<Item = &'a String>) -> Result<(), String> {
    let mut seen = BTreeMap::new();
    for id in ids {
        if id.is_empty() || seen.insert(id, ()).is_some() {
            return Err(format!("the id '{id}' is there twice or is empty"));
        }
    }
    Ok(())
}

/// The first number in there that is too large.
fn far(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64().filter(|n| n.abs() > FAR),
        Value::Array(a) => a.iter().find_map(far),
        Value::Object(o) => o.values().find_map(far),
        _ => None,
    }
}

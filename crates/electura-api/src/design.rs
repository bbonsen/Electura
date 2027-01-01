//! A design in terms of parts, pins and nets, to read and to change: what the assistant and outside
//! agents work with. The replies are short and name things the way a person does, because every
//! word of them is sent to a model.

use crate::args::{arg, opt, resolved};
use crate::{Area, Command};
use electura_core::edit::{self, Edit};
use electura_core::model::{Label, LabelKind, Symbol};
use electura_core::netlist::{analyze, Analysis, PinFact};
use electura_core::Project;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};

pub const AREA: Area = Area {
    commands: &[
        Command { name: "design.overview", about: "{project, config?} -> name, sheets with their parts, supplies and the state of the board.", run: overview },
        Command { name: "design.nets", about: "{project, names?: [text], refs?: [text]} -> nets with their pins: all, or those named or touching a part.", run: nets },
        Command { name: "design.parts", about: "{project, refs: [text], config?} -> parts in full: pins with their nets, properties, place on the board.", run: parts },
        Command { name: "design.sheet", about: "{project, sheet: name or id} -> what is drawn on a sheet, with ids, positions and nets.", run: sheet },
        Command {
            name: "design.edit",
            about: "{project, edits: [{op: add_part|connect|no_connect|set|remove|move_on_board, ...}], symbols?: [symbol]} -> {project, did}: change the design by naming parts, pins and nets; all edits or none.",
            run: change,
        },
    ],
    jobs: &[],
};

/// The object without members that say nothing.
fn brief(v: Value) -> Value {
    match v {
        Value::Object(m) => m.into_iter().filter(|(_, v)| !matches!(v, Value::Null | Value::Bool(false)) && v.as_str() != Some("") && v.as_array().is_none_or(|a| !a.is_empty())).collect::<Map<_, _>>().into(),
        v => v,
    }
}

fn at(x: f64, y: f64) -> Value {
    let round = |v: f64| json!((v * 1000.0).round() / 1000.0);
    json!([round(x), round(y)])
}

fn overview(args: &Value) -> Result<Value, String> {
    let project = resolved(args, "project")?;
    let a = analyze(&project);
    let mut parts: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for c in &a.netlist.components {
        let fitted = if c.dnp { " (not fitted)" } else { "" };
        let line = [c.reference.as_str(), &c.value, &c.symbol, &c.footprint].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" | ") + fitted;
        parts.entry(c.units.first().map_or("", |u| &u.sheet)).or_default().push(line);
    }
    let sheets: Vec<Value> = project
        .sheets
        .iter()
        .map(|s| {
            let uses = a.netlist.instances.iter().filter(|i| i.sheet == s.id).count();
            let blocks: Vec<Value> = s.blocks.iter().map(|b| json!({ "name": b.name, "sheet": project.sheet(&b.sheet).map_or(&b.sheet, |t| &t.name), "pins": b.pins.iter().map(|p| &p.name).collect::<Vec<_>>() })).collect();
            brief(json!({ "name": s.name, "top": s.id == project.root, "uses": if uses == 1 { Value::Null } else { json!(uses) }, "blocks": blocks, "parts": parts.remove(s.id.as_str()) }))
        })
        .collect();
    let shared: Vec<&str> = a.netlist.nets.iter().filter(|n| n.global).map(|n| n.name.as_str()).collect();
    let board = project.board.as_ref().map(|b| {
        let missing: Vec<&str> = a.netlist.components.iter().filter(|c| !b.leaves_out(c)).map(|c| c.reference.as_str()).filter(|r| !b.components.iter().any(|c| c.reference == *r)).collect();
        brief(json!({ "copperLayers": b.stackup.copper.len(), "hasOutline": !b.outline.is_empty(), "components": b.components.len(), "tracks": b.tracks.len(), "vias": b.vias.len(), "zones": b.zones.len(), "notOnBoardYet": missing }))
    });
    let configurations: Vec<&str> = project.configurations.iter().map(|c| c.name.as_str()).collect();
    Ok(brief(json!({ "project": project.name, "partsAre": "reference | value | symbol | footprint", "sheets": sheets, "netsOnAllSheets": shared, "nets": a.netlist.nets.len(), "board": board, "configurations": configurations })))
}

/// `U1.3 (RESET)`
fn pin_name(f: &PinFact) -> String {
    match f.name.trim_start_matches('~') {
        "" => format!("{}.{}", f.reference, f.number),
        n if n == f.number => format!("{}.{}", f.reference, f.number),
        _ => format!("{}.{} ({})", f.reference, f.number, f.name),
    }
}

fn nets(args: &Value) -> Result<Value, String> {
    let project: Project = arg(args, "project")?;
    let names: Vec<String> = opt(args, "names")?.unwrap_or_default();
    let refs: Vec<String> = opt(args, "refs")?.unwrap_or_default();
    let a = analyze(&project);
    for n in &names {
        if !a.netlist.nets.iter().any(|x| x.name == *n) {
            return Err(format!("There is no net '{n}'."));
        }
    }
    check_refs(&refs, &a)?;
    let mut pins: HashMap<usize, Vec<&PinFact>> = HashMap::new();
    for f in a.pins.iter().filter(|f| !f.power_symbol) {
        pins.entry(f.net).or_default().push(f);
    }
    let all = names.is_empty() && refs.is_empty();
    let mut out = Vec::new();
    for (i, net) in a.netlist.nets.iter().enumerate() {
        let on = pins.remove(&i).unwrap_or_default();
        let touches = on.iter().any(|f| refs.iter().any(|r| r.eq_ignore_ascii_case(&f.reference)));
        if all && on.len() < 2 && !net.named || !(all || names.contains(&net.name) || touches) {
            continue;
        }
        out.push(brief(json!({ "net": net.name, "onAllSheets": net.global, "pins": on.into_iter().map(pin_name).collect::<Vec<_>>() })));
    }
    Ok(json!({ "nets": out }))
}

fn check_refs(refs: &[String], a: &Analysis) -> Result<(), String> {
    match refs.iter().find(|r| !a.netlist.components.iter().any(|c| c.reference.eq_ignore_ascii_case(r))) {
        Some(r) => Err(format!("There is no part {r}.")),
        None => Ok(()),
    }
}

fn net_of(f: &PinFact, a: &Analysis) -> Value {
    match (f.connected, f.no_connect) {
        (false, true) => json!("left open on purpose"),
        (false, false) => json!("not connected"),
        _ => json!(a.netlist.nets[f.net].name),
    }
}

fn parts(args: &Value) -> Result<Value, String> {
    let project = resolved(args, "project")?;
    let refs: Vec<String> = arg(args, "refs")?;
    let a = analyze(&project);
    check_refs(&refs, &a)?;
    let mut out = Vec::new();
    for c in a.netlist.components.iter().filter(|c| refs.iter().any(|r| r.eq_ignore_ascii_case(&c.reference))) {
        let symbol = project.symbols.get(&c.symbol);
        let sheets: Vec<&str> = c.units.iter().map(|u| project.sheet(&u.sheet).map_or(u.sheet.as_str(), |s| &s.name)).collect();
        let pins: Vec<Value> = a
            .pins
            .iter()
            .filter(|f| f.reference == c.reference && !f.power_symbol)
            .map(|f| brief(json!({ "pin": f.number, "name": f.name, "type": f.kind, "net": net_of(f, &a) })))
            .collect();
        let board = project.board.as_ref().and_then(|b| b.components.iter().find(|x| x.reference == c.reference));
        let board = board.map(|x| brief(json!({ "at": at(x.x, x.y), "rot": x.rot, "side": x.side, "locked": x.locked })));
        out.push(brief(json!({
            "ref": c.reference, "value": c.value, "symbol": c.symbol, "about": symbol.and_then(|s| s.props.get("description")),
            "footprint": c.footprint, "notFitted": c.dnp, "sheet": sheets.first(), "props": c.props, "pins": pins, "boardMm": board,
        })));
    }
    Ok(json!({ "parts": out }))
}

fn sheet(args: &Value) -> Result<Value, String> {
    let project: Project = arg(args, "project")?;
    let name: String = arg(args, "sheet")?;
    let s = project.sheets.iter().find(|s| s.id == name).or_else(|| project.sheets.iter().find(|s| s.name.eq_ignore_ascii_case(&name)));
    let s = s.ok_or_else(|| format!("There is no sheet '{name}'."))?;
    let a = analyze(&project);
    let key = a.netlist.instances.iter().find(|i| i.sheet == s.id).map_or("", |i| i.key.as_str());
    let net = |id: &str| a.netlist.item_nets.get(&format!("{key}|{id}")).map(|n| &a.netlist.nets[*n].name);
    let parts: Vec<Value> = s
        .parts
        .iter()
        .map(|p| {
            let power = project.symbols.get(&p.symbol).is_some_and(|y| y.power);
            let reference = a.pins.iter().find(|f| f.path == key && f.part == p.id).map_or(p.reference.as_str(), |f| &f.reference);
            brief(json!({ "id": p.id, "ref": if power { "" } else { reference }, "supply": if power { p.value.as_str() } else { "" }, "value": if power { "" } else { p.value.as_str() }, "at": at(p.x, p.y), "rot": p.rot, "mirror": p.mirror }))
        })
        .collect();
    let kind = |l: &Label| match l.kind {
        LabelKind::Local => "",
        LabelKind::Global => "global",
        LabelKind::Port => "port",
    };
    let labels: Vec<Value> = s.labels.iter().map(|l| brief(json!({ "id": l.id, "text": l.text, "kind": kind(l), "at": at(l.x, l.y), "net": net(&l.id) }))).collect();
    let wires: Vec<Value> = s.wires.iter().map(|w| brief(json!({ "id": w.id, "from": at(w.x1, w.y1), "to": at(w.x2, w.y2), "bus": w.bus, "net": net(&w.id) }))).collect();
    let blocks: Vec<Value> = s.blocks.iter().map(|b| brief(json!({ "id": b.id, "name": b.name, "at": at(b.x, b.y), "size": at(b.w, b.h), "pins": b.pins.iter().map(|p| &p.name).collect::<Vec<_>>() }))).collect();
    let texts: Vec<Value> = s.texts.iter().map(|t| json!({ "id": t.id, "text": t.text, "at": at(t.x, t.y) })).collect();
    // Of a drawing the assistant gets where it is and what it says, and never the picture itself.
    let drawings: Vec<Value> = s
        .drawings
        .iter()
        .map(|d| {
            let [x1, y1, x2, y2] = d.bounds();
            let text = d.words().iter().map(|w| w.text.as_str()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" | ");
            brief(json!({ "id": d.id, "what": d.kind(), "at": at(x1, y1), "size": at(x2 - x1, y2 - y1), "text": text }))
        })
        .collect();
    let flags: Vec<Value> = s.flags.iter().map(|f| json!({ "id": f.id, "at": at(f.x, f.y) })).collect();
    Ok(brief(json!({ "sheet": s.name, "units": "10 = one grid step, y down", "parts": parts, "labels": labels, "wires": wires, "blocks": blocks, "notes": texts, "drawings": drawings, "leftOpen": flags })))
}

fn change(args: &Value) -> Result<Value, String> {
    let project: Project = arg(args, "project")?;
    let edits: Vec<Value> = arg(args, "edits")?;
    let mut parsed: Vec<Edit> = Vec::new();
    for (i, e) in edits.iter().enumerate() {
        parsed.push(serde_json::from_value(e.clone()).map_err(|err| format!("edit {}: {err}", i + 1))?);
    }
    let symbols: Vec<Symbol> = opt(args, "symbols")?.unwrap_or_default();
    let builtin = electura_library::builtin();
    let find = |id: &str| symbols.iter().chain(builtin.iter()).find(|s| s.id == id).cloned();
    let (project, did) = edit::edit(&project, &parsed, &find)?;
    Ok(json!({ "project": project, "did": did }))
}

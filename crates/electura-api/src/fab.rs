//! Fabrication files: write them for a board house or as IPC-2581, read them back, take over its rules.
//!
//! Files travel as base64. The host tells the date, since the core has no clock.

use std::collections::BTreeSet;

use electura_core::board::bottom_layer;
use electura_core::{config, Project};
use electura_fab::preset::{find, presets};
use electura_fab::set::{self, Set};
use electura_fab::{base64, ipc2581, read, zip};
use serde_json::{json, Value};

use crate::args::{arg, change, opt, out};
use crate::{Area, Command};

pub const AREA: Area = Area {
    commands: &[
        Command { name: "fab.presets", about: "Board houses with their services, limits, upload steps, sources and what is not confirmed", run: |_| out(presets()) },
        Command { name: "fab.export", about: "Files and check for a board house: {project, preset?, config? | all?, date?, bundle?, format?}; preset is <house>[/<service>]; format is gerber (Gerber, drill files and lists) or ipc2581 (one file with all of it; needs the date)", run: export },
        Command { name: "fab.read", about: "Read an archive of Gerber and drill files, or an IPC-2581 file, back: {data} in base64", run: read_back },
        Command { name: "fab.rules", about: "Give the board the limits of a board house: {project, preset?, config?}", run: rules },
    ],
    jobs: &[],
};

/// The preset asked for, or the one chosen for the project.
fn wanted(args: &Value, project: &Project) -> Result<String, String> {
    Ok(opt(args, "preset")?.or_else(|| project.meta.get("fab").cloned()).unwrap_or_else(|| "generic".into()))
}

fn layers(project: &Project) -> Result<usize, String> {
    project.board.as_ref().map(|b| bottom_layer(b) + 1).ok_or_else(|| "The project has no board yet.".into())
}

/// The boards to write files for: configuration, name of its files, project as it sees it.
fn boards(args: &Value, project: &Project) -> Result<Vec<(Value, String, Project)>, String> {
    let named = |id: &str| -> Result<(Value, String, Project), String> {
        let seen = config::resolve(project, id)?;
        let name = project.configurations.iter().find(|c| c.id == id).map_or(id, |c| &c.name);
        Ok((json!(id), format!("{}-{}", set::file_name(&project.name), set::file_name(name)), seen))
    };
    if let Some(id) = opt::<String>(args, "config")? {
        return Ok(vec![named(&id)?]);
    }
    if !opt::<bool>(args, "all")?.unwrap_or(false) || project.configurations.is_empty() {
        return Ok(vec![(Value::Null, set::file_name(&project.name), project.clone())]);
    }
    let mut all = project.configurations.iter().map(|c| named(&c.id)).collect::<Result<Vec<_>, _>>()?;
    // Two configurations never share a file name, not even on a disk that ignores case.
    let mut taken = BTreeSet::new();
    for (_, name, _) in &mut all {
        let plain = name.clone();
        let mut n = 2;
        while !taken.insert(name.to_lowercase()) {
            *name = format!("{plain}-{n}");
            n += 1;
        }
    }
    Ok(all)
}

fn export(args: &Value) -> Result<Value, String> {
    let project: Project = arg(args, "project")?;
    let preset = wanted(args, &project)?;
    let date: Option<String> = opt(args, "date")?;
    let format: Option<String> = opt(args, "format")?;
    let write = match format.as_deref() {
        None | Some("gerber") => set::write,
        Some("ipc2581") => set::write_ipc2581,
        Some(other) => return Err(format!("there is no format '{other}'; there are gerber, ipc2581")),
    };
    let mut sets: Vec<(Value, &str, Set)> = Vec::new();
    for (id, name, seen) in boards(args, &project)? {
        let (preset, service) = find(&preset, layers(&seen)?)?;
        sets.push((id, &service.id, write(&seen, preset, service, &name, date.as_deref())?));
    }
    let house = find(&preset, 2)?.0;
    let mut reply = json!({ "preset": house.id, "sets": sets.iter().map(|(id, service, set)| json!({
        "config": id,
        "service": service,
        "name": set.name,
        "uploads": set.uploads.iter().map(|u| json!({ "kind": u.kind, "name": u.name, "about": u.about, "size": u.data.len(), "data": base64::encode(&u.data) })).collect::<Vec<_>>(),
        "report": set.report,
    })).collect::<Vec<_>>() });
    if opt::<bool>(args, "bundle")?.unwrap_or(false) {
        // Everything in one archive, for keeping. Each configuration has a folder of its own.
        let folder = |set: &Set| if sets.len() > 1 { format!("{}/", set.name) } else { String::new() };
        let files: Vec<(String, Vec<u8>)> = sets.iter().flat_map(|(_, _, s)| s.uploads.iter().map(move |u| (format!("{}{}", folder(s), u.name), u.data.clone()))).collect();
        let kind = if format.as_deref() == Some("ipc2581") { "ipc2581" } else { &house.id };
        reply["bundle"] = json!({ "name": format!("{}-{kind}-all.zip", set::file_name(&project.name)), "data": base64::encode(&zip::write(&files, date.as_deref())) });
    }
    Ok(reply)
}

fn read_back(args: &Value) -> Result<Value, String> {
    let data = base64::decode(&arg::<String>(args, "data")?)?;
    // An archive starts with `PK`; the other format is a text.
    if !data.starts_with(b"PK") {
        let text = String::from_utf8_lossy(&data);
        if !ipc2581::read::is_ipc2581(&text) {
            return Err("this is neither an archive nor an IPC-2581 file".into());
        }
        let reading = ipc2581::read::read(&text)?;
        let files: Vec<Value> = reading.layers.iter().map(|(name, image)| json!({ "name": name, "image": image })).collect();
        return Ok(json!({ "files": files, "parts": reading.parts, "stack": reading.stack, "revision": reading.revision }));
    }
    let files = zip::read(&data)?;
    let files: Vec<Value> = files
        .into_iter()
        .map(|(name, data)| {
            let text = String::from_utf8_lossy(&data);
            // Lists and job files are for reading, not for drawing.
            let first = text.trim_start();
            let drawing = first.starts_with("G04") || first.starts_with('%') || first.starts_with("M48") || first.starts_with(';');
            match drawing.then(|| read::read(&text)) {
                Some(Ok(image)) => json!({ "name": name, "size": data.len(), "image": image }),
                Some(Err(e)) => json!({ "name": name, "size": data.len(), "error": e }),
                None => json!({ "name": name, "size": data.len(), "text": text }),
            }
        })
        .collect();
    Ok(json!({ "files": files }))
}

fn rules(args: &Value) -> Result<Value, String> {
    let preset = wanted(args, &arg(args, "project")?)?;
    let (project, changes) = change(args, |p| set::apply_rules(p, find(&preset, layers(p)?)?.1))?;
    Ok(json!({ "project": project, "changes": changes }))
}

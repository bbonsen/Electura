//! Board configurations: products made from one schematic, and the layouts they use.
//!
//! These commands change what configurations there are, so they take the whole project and never the
//! argument `config` for looking at it as one of them.

use electura_core::{config, Project};
use serde_json::{json, Value};

use crate::args::{arg, opt, out};
use crate::{Area, Command};

/// A layout is given by its id; the first one, `board` in the project, is ''.
pub const AREA: Area = Area {
    commands: &[
        Command {
            name: "config.overview",
            about: "{project} -> {configurations, layouts, components: [{ref, source, uses: [fitted | notFitted | leftOut]}]}: every component against every configuration, and which layouts are behind the schematic. The first layout has the id ''.",
            run: |a| out(config::overview(&project(a)?, &electura_footprints::generate)),
        },
        Command {
            name: "config.add",
            about: "{project, name, layout?, like?} -> {project, config}: add a configuration, with the fitting of another when `like` names it. The first one turns what the project was so far into a configuration too.",
            run: add,
        },
        Command { name: "config.change", about: "{project, config, name?, layout?} -> {project}: give a configuration another name or layout.", run: change },
        Command { name: "config.remove", about: "{project, config} -> {project}: take a configuration away; its layout stays.", run: |a| edit(a, |p| config::remove(p, &arg::<String>(a, "config")?)) },
        Command {
            name: "config.fit",
            about: "{project, config, components: [ref or source], fitted} -> {project}: say whether a configuration fits these components.",
            run: |a| edit(a, |p| config::fit(p, &arg::<String>(a, "config")?, &arg::<Vec<String>>(a, "components")?, arg(a, "fitted")?)),
        },
        Command { name: "config.addLayout", about: "{project, name, from?} -> {project, layout}: add a layout, a copy of `from` or an empty one.", run: add_layout },
        Command {
            name: "config.renameLayout",
            about: "{project, layout, name} -> {project}",
            run: |a| edit(a, |p| config::rename_layout(p, &arg::<String>(a, "layout")?, &arg::<String>(a, "name")?)),
        },
        Command { name: "config.removeLayout", about: "{project, layout} -> {project}: take away a layout no configuration uses.", run: |a| edit(a, |p| config::remove_layout(p, &arg::<String>(a, "layout")?)) },
        Command {
            name: "config.leaveOut",
            about: "{project, layout, components: [ref or source], out} -> {project}: leave components out of a layout altogether, or with out: false take them in again.",
            run: |a| edit(a, |p| config::leave_out(p, &arg::<String>(a, "layout")?, &arg::<Vec<String>>(a, "components")?, arg(a, "out")?, &electura_footprints::generate)),
        },
        Command { name: "config.sync", about: "{project} -> {project, layouts: [{layout, name, report}]}: bring every layout in step with the schematic.", run: sync },
    ],
    jobs: &[],
};

fn project(args: &Value) -> Result<Project, String> {
    arg(args, "project")
}

fn edit(args: &Value, change: impl FnOnce(&mut Project) -> Result<(), String>) -> Result<Value, String> {
    let mut project = project(args)?;
    change(&mut project)?;
    Ok(json!({ "project": project }))
}

fn add(args: &Value) -> Result<Value, String> {
    let mut project = project(args)?;
    let (layout, like) = (opt::<String>(args, "layout")?, opt::<String>(args, "like")?);
    let id = config::add(&mut project, &arg::<String>(args, "name")?, layout.as_deref(), like.as_deref())?;
    Ok(json!({ "project": project, "config": id }))
}

fn change(args: &Value) -> Result<Value, String> {
    let (name, layout) = (opt::<String>(args, "name")?, opt::<String>(args, "layout")?);
    edit(args, |p| config::change(p, &arg::<String>(args, "config")?, name.as_deref(), layout.as_deref()))
}

fn add_layout(args: &Value) -> Result<Value, String> {
    let mut project = project(args)?;
    let from = opt::<String>(args, "from")?;
    let id = config::add_layout(&mut project, &arg::<String>(args, "name")?, from.as_deref(), &electura_footprints::generate)?;
    Ok(json!({ "project": project, "layout": id }))
}

fn sync(args: &Value) -> Result<Value, String> {
    let mut project = project(args)?;
    let done = config::sync_all(&mut project, &electura_footprints::generate);
    let layouts: Vec<Value> = done.into_iter().map(|(id, report)| json!({ "name": config::layout_name(&project, &id), "layout": id, "report": report })).collect();
    Ok(json!({ "project": project, "layouts": layouts }))
}

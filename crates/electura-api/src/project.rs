//! The core itself, and projects as a whole.

use crate::args::{arg, change, opt, out, resolved};
use crate::{jobs, Area, Command};
use electura_core::proposal::{self, Proposal};
use electura_core::Project;
use serde_json::{json, Value};

pub const AREA: Area = Area {
    commands: &[
        Command { name: "version", about: "Version of the core.", run: |_| Ok(json!(env!("CARGO_PKG_VERSION"))) },
        Command { name: "commands", about: "List the commands with their descriptions; those with `job: true` run through job.start.", run: commands },
        Command { name: "project.new", about: "{name} -> an empty project.", run: new },
        Command { name: "proposal.between", about: "{title, summary?, before, after, config?} -> a proposal with one change per item that differs. With `config`, `board` in the proposal is the layout it uses, and changes to the first layout are not listed.", run: between },
        Command {
            name: "proposal.apply",
            about: "{project, proposal, accept?: [change id], base?, config?} -> {project, skipped}: take over all or some of the changes. With `base`, the project the proposal was made for, changes to items edited since are skipped. Pass the `config` the proposal was made with.",
            run: apply,
        },
    ],
    jobs: &[],
};

fn commands(_: &Value) -> Result<Value, String> {
    let commands = crate::commands().map(|c| json!({ "name": c.name, "about": c.about }));
    let jobs = jobs().map(|j| json!({ "name": j.name, "about": j.about, "job": true }));
    Ok(commands.chain(jobs).collect())
}

fn new(args: &Value) -> Result<Value, String> {
    out(Project::new(&opt::<String>(args, "name")?.unwrap_or_else(|| "Untitled".into())))
}

fn between(args: &Value) -> Result<Value, String> {
    let summary = opt::<String>(args, "summary")?.unwrap_or_default();
    let (before, after) = (resolved(args, "before")?, resolved(args, "after")?);
    if opt::<String>(args, "config")?.is_some() && before.configurations != after.configurations {
        return Err("a change to the configurations themselves is proposed without 'config'".into());
    }
    out(proposal::between(&arg::<String>(args, "title")?, &summary, &before, after))
}

fn apply(args: &Value) -> Result<Value, String> {
    let proposal: Proposal = arg(args, "proposal")?;
    let accept = opt::<Vec<String>>(args, "accept")?;
    let base = match args.get("base") {
        None | Some(Value::Null) => None,
        Some(_) => Some(resolved(args, "base")?),
    };
    let (project, skipped) = change(args, |p| {
        let applied = proposal::apply(p, &proposal, accept.as_deref(), base.as_ref())?;
        *p = applied.project;
        Ok(applied.skipped)
    })?;
    Ok(json!({ "project": project, "skipped": skipped }))
}

//! Comparing versions of a project, and merging copies that were changed at the same time.
//!
//! Both look at the whole project with every layout, so there is no argument `config`.

use electura_core::diff::{self, Side};
use electura_core::Project;
use serde_json::{json, Value};
use std::collections::BTreeMap;

use crate::args::{arg, opt, out};
use crate::{Area, Command};

pub const AREA: Area = Area {
    commands: &[
        Command {
            name: "diff.projects",
            about: "{project, before} -> {changes: [{id, kind: add | remove | change, place: {kind, id, name}, text, details?, items: [{list, id, sheet?, layout?}]}], connections, summary}: what was changed since the version `before`, in words and as items to draw; `connections` says which pins are connected differently.",
            run: |a| out(diff::compare(arg(a, "before")?, arg(a, "project")?)),
        },
        Command {
            name: "diff.merge",
            about: "{project, base?, theirs, choose?: {change id: mine | theirs | both}, check?} -> {project, changes, open, notes, theirs, findings?}: combine `project` with `theirs`, another copy that comes from the same version `base`. Changes `by` one copy are taken over unless `choose` says otherwise; those `by` both need a choice, and `open` counts the ones without: for these the result has what `project` has. Without `base` every difference is a choice. With check: true, `findings` has what the electrical and design rule checks find in the result and in neither copy.",
            run: merge,
        },
    ],
    jobs: &[],
};

fn merge(args: &Value) -> Result<Value, String> {
    let (mine, theirs): (Project, Project) = (arg(args, "project")?, arg(args, "theirs")?);
    let choose = opt::<BTreeMap<String, Side>>(args, "choose")?.unwrap_or_default();
    let check = opt(args, "check")?.unwrap_or(false);
    let copies = check.then(|| (mine.clone(), theirs.clone()));
    let merged = diff::merge(opt(args, "base")?, mine, theirs, &choose)?;
    let findings = copies.map(|(mine, theirs)| diff::findings([&mine, &theirs], &merged.project));
    let mut reply = out(merged)?;
    if let Some(f) = findings {
        reply["findings"] = json!(f);
    }
    Ok(reply)
}

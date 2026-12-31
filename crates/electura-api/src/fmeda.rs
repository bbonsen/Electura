//! FMEDA for functional safety. What a person decides is `safety` in the project; everything else is
//! calculated. With `config`, for the parts that configuration fits.

use crate::args::{arg, change, opt, out, project};
use crate::{Area, Command};
use electura_core::safety::Mission;
use electura_fab::{base64, set::file_name};
use electura_fmeda::{calculate, classes, confirm, csv, draft, import, judge, workbook, DraftOptions, Judgement};
use serde::Deserialize;
use serde_json::{json, Value};

pub const AREA: Area = Area {
    commands: &[
        Command {
            name: "fmeda.draft",
            about: "{project, config?, refs?: [ref], class?, again?, refresh?, tidy?} -> {project, filled: [ref], unknown: [ref], removed}: entries with a failure rate and failure modes from public handbooks for parts that have none. `class` sets the kind of component, `again` proposes anew, `refresh` looks up the rates after a change of the mission, `tidy` drops entries whose part is gone. It never says what a failure does.",
            run: |args| {
                let options = DraftOptions::deserialize(without_null(args)).map_err(|e| format!("options: {e}"))?;
                let (project, done) = change(args, |p| draft(p, &options))?;
                let mut reply = out(done)?;
                reply["project"] = out(project)?;
                Ok(reply)
            },
        },
        Command {
            name: "fmeda.judge",
            about: "{project, config?, refs: [ref], goal, mode?, kind: violates|contributes|safe|unrelated|null, mechanism?, reportedBy?, note?, suggested?} -> {project, count}: what failures of these parts do to a goal. With `suggested` they stay open until a person accepts them.",
            run: |args| {
                let given = Judgement::deserialize(args).map_err(|e| format!("judgement: {e}"))?;
                let (project, count) = change(args, |p| judge(p, &given))?;
                Ok(json!({ "project": project, "count": count }))
            },
        },
        Command {
            name: "fmeda.confirm",
            about: "{project, config?, refs: [ref]} -> {project}: the entries of these parts still hold after the part has changed.",
            run: |args| {
                let refs: Vec<String> = arg(args, "refs")?;
                Ok(json!({ "project": change(args, |p| confirm(p, &refs))?.0 }))
            },
        },
        Command {
            name: "fmeda.calculate",
            about: "{project, config?} -> {standard, parts, goals: [{id, name, target, sums, total, metrics, verdict: reached|missed|incomplete|noLimit, contributors, inTheWay}], issues, errors, warnings, assumptions}: rates in FIT, shares in %.",
            run: |args| out(calculate(&project(args)?)),
        },
        Command {
            name: "fmeda.check",
            about: "{project, config?} -> {issues, errors, warnings}: what is still open in the FMEDA.",
            run: |args| {
                let r = calculate(&project(args)?);
                Ok(json!({ "issues": r.issues, "errors": r.errors, "warnings": r.warnings }))
            },
        },
        Command { name: "fmeda.report", about: "{project, config?, format?: xlsx|csv, date?} -> {name, data} with data in base64: the FMEDA as a workbook with formulas, or all its rows as CSV.", run: report },
        Command {
            name: "fmeda.classes",
            about: "{mission?} -> [{id, name, group, rate, modes: [[name, share]]}]: the kinds of components with a failure rate (FIT) and failure modes from public handbooks.",
            run: |args| out(classes::list(&opt::<Mission>(args, "mission")?.unwrap_or_default())),
        },
        Command {
            name: "import.failureRates",
            about: "{project, config?, text, name?} -> {project, filled: [ref], unused}: failure rates and modes from CSV with the columns ref, part or class; rate (FIT), mode, share (%), source.",
            run: |args| {
                let text: String = arg(args, "text")?;
                let name = opt::<String>(args, "name")?.unwrap_or_else(|| "table".into());
                let (project, done) = change(args, |p| import(p, &text, &name))?;
                let mut reply = out(done)?;
                reply["project"] = out(project)?;
                Ok(reply)
            },
        },
    ],
    jobs: &[],
};

/// Options may be given as `null`. The project is left out: it is large and read elsewhere.
fn without_null(args: &Value) -> Value {
    args.as_object().into_iter().flatten().filter(|(k, v)| *k != "project" && !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect::<serde_json::Map<_, _>>().into()
}

fn report(args: &Value) -> Result<Value, String> {
    let project = project(args)?;
    let result = calculate(&project);
    let config = opt::<String>(args, "config")?;
    let configuration = project.configurations.iter().find(|c| Some(&c.id) == config.as_ref()).map(|c| c.name.as_str());
    let base = match configuration {
        Some(c) => format!("{}-{}-FMEDA", file_name(&project.name), file_name(c)),
        None => format!("{}-FMEDA", file_name(&project.name)),
    };
    let (extension, data) = match opt::<String>(args, "format")?.as_deref() {
        None | Some("xlsx") => ("xlsx", workbook(&project, &result, configuration, opt::<String>(args, "date")?.as_deref())),
        Some("csv") => ("csv", csv(&project, &result).into_bytes()),
        Some(other) => return Err(format!("there is no format '{other}': use xlsx or csv")),
    };
    Ok(json!({ "name": format!("{base}.{extension}"), "data": base64::encode(&data) }))
}

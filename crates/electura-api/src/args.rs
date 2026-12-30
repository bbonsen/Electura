//! Reading arguments and writing results: what every command module needs.

use electura_core::{config, Project};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// A required argument.
pub fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, String> {
    let v = args.get(key).ok_or_else(|| format!("missing argument '{key}'"))?;
    serde_json::from_value(v.clone()).map_err(|e| format!("argument '{key}': {e}"))
}

/// An optional argument; `null` counts as not given.
pub fn opt<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone()).map(Some).map_err(|e| format!("argument '{key}': {e}")),
    }
}

/// The argument `project`, as the configuration named by the optional argument `config` sees it.
/// Every command that reads the board or the parts list takes its project this way; feature crates
/// then deal with one board and one choice of what is fitted.
pub fn project(args: &Value) -> Result<Project, String> {
    resolved(args, "project")
}

/// Like [`project`], for a project under another name.
pub fn resolved(args: &Value, key: &str) -> Result<Project, String> {
    let project = arg(args, key)?;
    match opt::<String>(args, "config")? {
        Some(c) => config::resolve(&project, &c),
        None => Ok(project),
    }
}

/// Run `change` on the argument `project` as `config` sees it, and give back the whole project with
/// the changed layout in its place.
pub fn change<T>(args: &Value, change: impl FnOnce(&mut Project) -> Result<T, String>) -> Result<(Project, T), String> {
    let mut project: Project = arg(args, "project")?;
    let Some(c) = opt::<String>(args, "config")? else {
        let result = change(&mut project)?;
        return Ok((project, result));
    };
    let mut seen = config::resolve(&project, &c)?;
    let result = change(&mut seen)?;
    Ok((config::store(&project, &c, seen)?, result))
}

/// The JSON of a result.
pub fn out<T: serde::Serialize>(v: T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

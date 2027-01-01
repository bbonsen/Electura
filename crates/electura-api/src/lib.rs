//! Electura's command surface.
//!
//! Every capability of the core is reachable as a named command that takes a JSON object and
//! returns JSON. The web UI calls these through WebAssembly, the CLI through `electura call`,
//! and they are the tools the assistant works with: whatever a person can do through the
//! commands, an assistant from any provider can do the same way. Nothing here touches the file
//! system or the network; the host passes file contents and fetched data in.
//!
//! Each area has a module of its own with one [`Area`]: its commands, and its jobs for work that
//! takes longer (see [`electura_core::job`]). To add an area, write the module and add its name to
//! the list below; nothing else in this file changes.

pub mod args;

use electura_core::job::Job;
use serde_json::{json, Value};
use std::sync::OnceLock;

/// A command with a one-line description, as listed by `electura call --list`.
pub struct Command {
    pub name: &'static str,
    pub about: &'static str,
    pub run: fn(&Value) -> Result<Value, String>,
}

/// A kind of job: `start` checks the arguments and sets the work up without doing it.
pub struct JobKind {
    pub name: &'static str,
    pub about: &'static str,
    pub start: fn(&Value) -> Result<Box<dyn Job>, String>,
}

/// What one module adds to the command surface.
pub struct Area {
    pub commands: &'static [Command],
    pub jobs: &'static [JobKind],
}

macro_rules! areas {
    ($($area:ident,)*) => {
        $(mod $area;)*
        const AREAS: &[&Area] = &[$(&$area::AREA,)*];
    };
}

// One line per area, in the order `electura call --list` shows them.
areas! {
    project,
    library,
    schematic,
    find,
    plot,
    design,
    board,
    shape,
    config,
    diff,
    place,
    sim,
    spice,
    fmeda,
    autoroute,
    autoboard,
    route,
    kicad,
    altium,
    eagle,
    lcsc,
    parts,
    team,
    fab,
    solid,
    plugin,
    job,
}

/// Every command, in the order of the areas.
pub fn commands() -> impl Iterator<Item = &'static Command> {
    AREAS.iter().flat_map(|a| a.commands)
}

/// Every kind of job.
pub fn jobs() -> impl Iterator<Item = &'static JobKind> {
    AREAS.iter().flat_map(|a| a.jobs)
}

static CLOCK: OnceLock<fn() -> f64> = OnceLock::new();

/// Tell the jobs the time, in milliseconds from any starting point. The host does this once at
/// start-up; the core has no clock of its own. Without one, a step is measured in work instead.
pub fn set_clock(now_ms: fn() -> f64) {
    let _ = CLOCK.set(now_ms);
}

fn clock() -> Option<fn() -> f64> {
    CLOCK.get().copied()
}

/// Run a command.
pub fn call(cmd: &str, args: &Value) -> Result<Value, String> {
    if let Some(c) = commands().find(|c| c.name == cmd) {
        return (c.run)(args);
    }
    Err(match jobs().any(|j| j.name == cmd) {
        true => format!("'{cmd}' is a job: start it with job.start"),
        false => format!("unknown command '{cmd}'"),
    })
}

/// Run a job from start to end, telling `report` about every step: for callers without an
/// interface to keep alive.
pub fn run_job(cmd: &str, args: &Value, mut report: impl FnMut(&Value)) -> Result<Value, String> {
    let job = call("job.start", &json!({ "cmd": cmd, "args": args }))?["job"].clone();
    loop {
        let mut step = call("job.step", &json!({ "job": job, "budgetMs": 200 }))?;
        report(&step);
        if step["done"] == json!(true) {
            return Ok(step["result"].take());
        }
    }
}

/// Run a request `{"cmd": ..., "args": {...}}` and return `{"ok": ...}` or `{"error": "..."}`.
pub fn call_json(request: &str) -> String {
    let reply = match serde_json::from_str::<Value>(request) {
        Err(e) => json!({ "error": format!("invalid request: {e}") }),
        Ok(req) => {
            let cmd = req.get("cmd").and_then(|c| c.as_str()).unwrap_or("");
            let empty = json!({});
            match call(cmd, req.get("args").unwrap_or(&empty)) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "error": e }),
            }
        }
    };
    reply.to_string()
}

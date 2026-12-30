//! Work that takes seconds to minutes: started, moved on in steps, and stopped at any time.
//!
//! What a job does lives in the module of its area (`Area::jobs`); this one only keeps the running
//! ones. It is the one part of the command surface with a memory.

use crate::args::{arg, opt, out};
use crate::{clock, jobs, Area, Command, JobKind};
use electura_core::job::{Budget, Count, Job};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub const AREA: Area = Area {
    commands: &[
        Command { name: "job.start", about: "{cmd, args?} -> {job}: check the arguments of a job and set it up.", run: start },
        Command {
            name: "job.step",
            about: "{job, budgetMs?} -> {done, progress, message, preview?, result?}: work for about that long. A job that is done is gone.",
            run: step,
        },
        Command { name: "job.cancel", about: "{job, keep?} -> {result}: drop a job; with `keep` the best result so far, else null.", run: cancel },
    ],
    jobs: &[JobKind {
        name: "job.count",
        about: "{to} -> {counted}: count, for trying out jobs.",
        start: |a| Ok(Box::new(Count::new(arg(a, "to")?))),
    }],
};

type Shared = Arc<Mutex<Box<dyn Job>>>;

#[derive(Default)]
struct Running {
    last: u64,
    jobs: BTreeMap<u64, Shared>,
}

static RUNNING: Mutex<Running> = Mutex::new(Running { last: 0, jobs: BTreeMap::new() });

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn start(args: &Value) -> Result<Value, String> {
    let cmd: String = arg(args, "cmd")?;
    let kind = jobs().find(|j| j.name == cmd).ok_or_else(|| format!("unknown job '{cmd}'"))?;
    let job = (kind.start)(args.get("args").unwrap_or(&json!({})))?;
    let mut running = lock(&RUNNING);
    running.last += 1;
    let id = running.last;
    running.jobs.insert(id, Arc::new(Mutex::new(job)));
    Ok(json!({ "job": id }))
}

fn step(args: &Value) -> Result<Value, String> {
    let id: u64 = arg(args, "job")?;
    let budget_ms = opt::<f64>(args, "budgetMs")?.unwrap_or(50.0);
    let gone = || format!("there is no job {id}");
    // The list is not held while the job works, so other jobs can go on.
    let job = lock(&RUNNING).jobs.get(&id).cloned().ok_or_else(gone)?;
    let progress = lock(&job).step(&Budget::time(budget_ms, clock()));
    if progress.done {
        lock(&RUNNING).jobs.remove(&id);
    }
    out(progress)
}

fn cancel(args: &Value) -> Result<Value, String> {
    let id: u64 = arg(args, "job")?;
    let keep = opt::<bool>(args, "keep")?.unwrap_or(false);
    let job = lock(&RUNNING).jobs.remove(&id).ok_or_else(|| format!("there is no job {id}"))?;
    let result = lock(&job).cancel(keep);
    Ok(json!({ "result": result }))
}

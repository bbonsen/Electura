//! Routing by hand with help. Something being drawn is a session here, so that a step of the pointer
//! does not have to carry the whole project; `route.run` does a whole track in one call.

use crate::args::{arg, change, opt, out, project};
use crate::{Area, Command};
use electura_core::board::placed_pads;
use electura_core::netlist::netlist;
use electura_core::{lengths, Project};
use electura_route::{round, Begin, How, Mode, Posture, Session, Step, Wish, P};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub const AREA: Area = Area {
    commands: &[
        Command {
            name: "route.begin",
            about: "{project, config?, kind: track|pair|drag|tune, at: [x, y], layer?, net?, width?, id?, target?, height?, gap?} -> {session, at, layer, nets, lengths}: begin a track or a differential pair (at copper of `net` on `layer`), take hold of the track or via `id`, or make the track `id` longer until its net has the length `target`. The project is read once; what else changes in it meanwhile is not seen.",
            run: begin,
        },
        Command {
            name: "route.step",
            about: "{session, to: [x, y], mode?: push|around|free, posture?: diagonal|straight, exact?, via?, width?, radius?, place?} -> {patch: {tracks, vias, removed}, end, blocked: {why, at, items}|null, lengths, layer, placed, radius?}: what it is like to go on to a point. With `radius` corners are round; where there is no room for it they get less, and the answer has the smallest. The patch is against the project of route.begin; new tracks and vias have an empty id. `place` keeps the step.",
            run: step,
        },
        Command { name: "route.back", about: "{session} -> as route.step: take back what was placed last.", run: back },
        Command { name: "route.finish", about: "{session} -> {patch}: everything that was placed. The session is gone.", run: finish },
        Command { name: "route.cancel", about: "{session} -> null: drop a session.", run: cancel },
        Command {
            name: "route.run",
            about: "{project, config?, kind, at, …, path: [{to, via?, exact?}], mode?, posture?, radius?} -> {project, made: [id], lengths, blocked: {why, at, items, step}|null}: a whole track, pair, drag or meander at once, with the arguments of route.begin. Blocked: nothing is changed.",
            run,
        },
        Command {
            name: "route.round",
            about: "{project, config?, ids: [id], radius} -> {project, round, limited: [{at, asked, got}], locked: [id]}: give the corners of these tracks a radius, or with radius 0 make them sharp. A corner without the room gets less. Corners where other copper joins stay, and so do locked tracks.",
            run: rounded,
        },
        Command {
            name: "route.lengths",
            about: "{project, config?} -> {rules: [{target, tolerance, nets: [{net, length, off, ok}]}], nets: {name: length}}: the length rules of the board, and how long each net with a track is.",
            run: all_lengths,
        },
    ],
    jobs: &[],
};

/// Sessions nobody ends are dropped when there are more than this.
const MOST: usize = 8;

struct Running {
    last: u64,
    sessions: BTreeMap<u64, Arc<Mutex<Session>>>,
}

static RUNNING: Mutex<Running> = Mutex::new(Running { last: 0, sessions: BTreeMap::new() });

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn start(p: &Project, args: &Value) -> Result<(Session, Vec<String>), String> {
    let list = netlist(p);
    let board = p.board.as_ref().ok_or("the project has no board")?;
    let at: P = arg(args, "at")?;
    let of = |id: &str| board.tracks.iter().find(|t| t.id == id).map(|t| &t.net).or_else(|| board.vias.iter().find(|v| v.id == id).map(|v| &v.net)).cloned().unwrap_or_default();
    let new = || -> Result<Begin, String> { Ok(Begin { at, layer: opt(args, "layer")?.unwrap_or(0), net: opt(args, "net")?.unwrap_or_default(), width: opt(args, "width")? }) };
    match arg::<String>(args, "kind")?.as_str() {
        "track" => {
            let b = new()?;
            Ok((Session::track(p, &list, &b)?, vec![b.net]))
        }
        "pair" => {
            let b = new()?;
            let other = board.rules.pairs.iter().find(|p| p.nets.contains(&b.net)).and_then(|p| p.nets.iter().find(|n| **n != b.net)).cloned().unwrap_or_default();
            Ok((Session::pair(p, &list, &b)?, vec![b.net, other]))
        }
        "drag" => {
            let id: String = arg(args, "id")?;
            Ok((Session::drag(p, &list, &id, at)?, vec![of(&id)]))
        }
        "tune" => {
            let id: String = arg(args, "id")?;
            let wish = Wish { target: arg(args, "target")?, height: opt(args, "height")?, gap: opt(args, "gap")? };
            Ok((Session::tune(p, &list, &id, at, &wish)?, vec![of(&id)]))
        }
        other => Err(format!("unknown kind '{other}': track, pair, drag or tune")),
    }
}

fn begin(args: &Value) -> Result<Value, String> {
    let (session, nets) = start(&project(args)?, args)?;
    let (at, layer) = session.position();
    let mut result = json!({ "at": at, "layer": layer, "nets": nets, "lengths": session.lengths() });
    let mut running = lock(&RUNNING);
    running.last += 1;
    let id = running.last;
    while running.sessions.len() >= MOST {
        running.sessions.pop_first();
    }
    running.sessions.insert(id, Arc::new(Mutex::new(session)));
    result["session"] = json!(id);
    Ok(result)
}

fn session(args: &Value) -> Result<Arc<Mutex<Session>>, String> {
    let id: u64 = arg(args, "session")?;
    lock(&RUNNING).sessions.get(&id).cloned().ok_or_else(|| format!("there is no session {id}"))
}

fn how(args: &Value) -> Result<How, String> {
    Ok(How {
        mode: opt::<Mode>(args, "mode")?.unwrap_or_default(),
        posture: opt::<Posture>(args, "posture")?.unwrap_or_default(),
        exact: opt(args, "exact")?.unwrap_or(false),
        via: opt(args, "via")?.unwrap_or(false),
        radius: opt::<f64>(args, "radius")?.filter(|r| *r > 0.0),
    })
}

fn shown(s: &Session, step: Step) -> Result<Value, String> {
    let mut v = out(step)?;
    let (at, layer) = s.position();
    v["at"] = json!(at);
    v["layer"] = json!(layer);
    v["placed"] = json!(s.placed());
    Ok(v)
}

fn step(args: &Value) -> Result<Value, String> {
    let session = session(args)?;
    let mut s = lock(&session);
    if let Some(w) = opt(args, "width")? {
        s.set_width(w);
    }
    let step = s.step(arg(args, "to")?, &how(args)?);
    if opt(args, "place")?.unwrap_or(false) {
        s.place();
    }
    shown(&s, step)
}

fn back(args: &Value) -> Result<Value, String> {
    let session = session(args)?;
    let mut s = lock(&session);
    let step = s.back();
    shown(&s, step)
}

fn finish(args: &Value) -> Result<Value, String> {
    let done = session(args)?;
    cancel(args)?;
    let patch = lock(&done).finish();
    Ok(json!({ "patch": patch }))
}

fn cancel(args: &Value) -> Result<Value, String> {
    lock(&RUNNING).sessions.remove(&arg::<u64>(args, "session")?);
    Ok(Value::Null)
}

#[derive(Deserialize)]
struct Point {
    to: P,
    #[serde(default)]
    via: bool,
    #[serde(default)]
    exact: bool,
}

fn run(args: &Value) -> Result<Value, String> {
    let path: Vec<Point> = arg(args, "path")?;
    let usual = how(args)?;
    let (project, (made, lengths, blocked)) = change(args, |p| {
        let (mut s, _) = start(p, args)?;
        for (n, point) in path.iter().enumerate() {
            let step = s.step(point.to, &How { via: point.via, exact: point.exact, ..usual });
            if let Some(b) = step.blocked {
                let mut why = out(b)?;
                why["step"] = json!(n);
                return Ok((Vec::new(), Vec::new(), why));
            }
            s.place();
        }
        let lengths = s.lengths();
        let made = s.finish().apply(p.board.as_mut().ok_or("the project has no board")?);
        Ok((made, lengths, Value::Null))
    })?;
    Ok(json!({ "project": project, "made": made, "lengths": lengths, "blocked": blocked }))
}

fn rounded(args: &Value) -> Result<Value, String> {
    let (ids, radius): (Vec<String>, f64) = (arg(args, "ids")?, arg(args, "radius")?);
    if !(radius.is_finite() && radius >= 0.0) {
        return Err("'radius' has to be a length in mm, or 0 for sharp corners".to_string());
    }
    let (project, r) = change(args, |p| {
        let r = round(p, &netlist(p), &ids, radius)?;
        r.patch.apply(p.board.as_mut().ok_or("the project has no board")?);
        Ok(r)
    })?;
    Ok(json!({ "project": project, "round": r.round, "limited": r.limited, "locked": r.locked }))
}

fn all_lengths(args: &Value) -> Result<Value, String> {
    let p = project(args)?;
    let board = p.board.as_ref().ok_or("the project has no board")?;
    let pads = placed_pads(&p, &netlist(&p));
    let nets: BTreeMap<&str, f64> = board.tracks.iter().filter(|t| !t.net.is_empty()).map(|t| t.net.as_str()).collect::<std::collections::BTreeSet<_>>().into_iter().map(|n| (n, lengths::of_net(board, &pads, n))).collect();
    Ok(json!({ "rules": lengths::matched(board, &pads), "nets": nets }))
}

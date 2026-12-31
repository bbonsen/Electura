//! Files for the board house.

use crate::args::{print_issues, Args, Outcome};
use crate::Verb;
use electura_api::call;
use electura_fab::base64;
use serde_json::json;
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

pub const VERBS: &[Verb] = &[Verb {
    name: "fab",
    usage: &[
        ("<project> [house[/service]] [configuration | --all] [-o directory] [--anyway]", "Check the board and write its fabrication files; with errors only with --anyway"),
        ("--list", "The board houses it knows, with their services"),
    ],
    run,
}];

/// The time as `2026-12-30T11:00:00+00:00`.
pub(crate) fn now() -> Option<String> {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let (mut day, time) = (secs / 86_400, secs % 86_400);
    let leap = |y: u64| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let mut year = 1970;
    while day >= 365 + u64::from(leap(year)) {
        day -= 365 + u64::from(leap(year));
        year += 1;
    }
    let mut month = 0;
    for days in [31, 28 + u64::from(leap(year)), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        month += 1;
        if day < days {
            break;
        }
        day -= days;
    }
    Some(format!("{year}-{month:02}-{:02}T{:02}:{:02}:{:02}+00:00", day + 1, time / 3600, time / 60 % 60, time % 60))
}

fn run(args: &Args) -> Outcome {
    if args.has("--list") {
        for p in call("fab.presets", &json!({}))?.as_array().into_iter().flatten() {
            println!("{:14} {}", p["id"].as_str().unwrap_or(""), p["name"].as_str().unwrap_or(""));
            for s in p["services"].as_array().into_iter().flatten() {
                println!("  /{:12} {}", s["id"].as_str().unwrap_or(""), s["name"].as_str().unwrap_or(""));
            }
        }
        return Ok(ExitCode::SUCCESS);
    }
    let project = args.project()?;
    // A configuration goes by its name or its id.
    let config = match args.positional.get(2) {
        None => None,
        Some(wanted) => {
            let all = project["configurations"].as_array().cloned().unwrap_or_default();
            let found = all.iter().find(|c| c["id"] == wanted.as_str() || c["name"] == wanted.as_str());
            Some(found.ok_or_else(|| format!("the project has no configuration '{wanted}'"))?["id"].clone())
        }
    };
    let request = json!({ "project": project, "preset": args.positional.get(1), "config": config, "all": args.has("--all"), "date": now() });
    let reply = call("fab.export", &request)?;
    let sets = reply["sets"].as_array().cloned().unwrap_or_default();
    let mut failed = false;
    for set in &sets {
        println!("{} for {}/{}", set["name"].as_str().unwrap_or(""), reply["preset"].as_str().unwrap_or(""), set["service"].as_str().unwrap_or(""));
        failed |= print_issues(&set["report"], 18, |_| String::new(), "") != ExitCode::SUCCESS;
        for note in set["report"]["notes"].as_array().into_iter().flatten() {
            println!("note: {}", note.as_str().unwrap_or(""));
        }
    }
    if failed && !args.has("--anyway") {
        return Err("no files written: the check found errors. Use --anyway to write them all the same".into());
    }
    let dir = Path::new(args.output.as_deref().unwrap_or("."));
    for set in &sets {
        // Names consist of letters, digits, '.', '-' and '_': they cannot leave the folder.
        let dir = if sets.len() > 1 { dir.join(set["name"].as_str().unwrap_or("board")) } else { dir.to_path_buf() };
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        for u in set["uploads"].as_array().into_iter().flatten() {
            let path = dir.join(u["name"].as_str().unwrap_or("board.zip"));
            let data = base64::decode(u["data"].as_str().unwrap_or(""))?;
            std::fs::write(&path, data).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            println!("{}  ({})", path.display(), u["about"].as_str().unwrap_or(""));
        }
    }
    Ok(if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

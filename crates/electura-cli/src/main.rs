//! `electura`: the Electura core on the command line.
//!
//! Each area has a module of its own with its list of [`Verb`]s. To add an area, write the module
//! and add its name to the list below.

mod args;

use args::{Args, Outcome};
use std::process::ExitCode;
use std::sync::OnceLock;
use std::time::Instant;

/// Something `electura` can do.
pub struct Verb {
    pub name: &'static str,
    /// The ways to call it: arguments, and what that does.
    pub usage: &'static [(&'static str, &'static str)],
    pub run: fn(&Args) -> Outcome,
}

macro_rules! areas {
    ($($area:ident,)*) => {
        $(mod $area;)*
        const AREAS: &[&[Verb]] = &[$($area::VERBS,)*];
    };
}

// One line per area, in the order of the help text.
areas! {
    schematic,
    plot,
    board,
    config,
    diff,
    place,
    sim,
    spice,
    fmeda,
    autoroute,
    autoboard,
    kicad,
    altium,
    eagle,
    fab,
    cost,
    solid,
    plugin,
    call,
    serve,
}

/// The help text.
fn usage() -> String {
    let mut out = String::from("Electura command line\n\nUsage:\n");
    for verb in AREAS.iter().copied().flatten() {
        for (arguments, about) in verb.usage {
            let call = format!("electura {} {arguments}", verb.name);
            // The descriptions stand below each other; a long call gets a line of its own.
            let call = if call.len() > 48 { format!("{call}\n  {:48}", "") } else { format!("{call:48}") };
            out += &format!("  {call}  {about}\n");
        }
    }
    out + "\nWithout -o, output goes to standard output (or the current directory for export-kicad and export-eagle).\nA configuration goes by its name or its id; without --config it is the first layout, with what the parts say."
}

fn now_ms() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

fn run(raw: &[String]) -> Outcome {
    let name = raw.first().map_or("help", String::as_str);
    match name {
        "help" | "--help" | "-h" => println!("{}", usage()),
        "--version" | "version" => println!("electura {}", env!("CARGO_PKG_VERSION")),
        _ => {
            let args = Args::parse(name, &raw[1..])?;
            let verb = AREAS.iter().copied().flatten().find(|v| v.name == name);
            let verb = verb.ok_or_else(|| format!("unknown command '{name}'.\n\n{}", usage()))?;
            // What it would do without looking at the configuration is not what was asked for.
            if args.config.is_some() && !verb.usage.iter().any(|(arguments, _)| arguments.contains("--config")) {
                return Err(format!("'{name}' works on the whole project and takes no --config"));
            }
            return (verb.run)(&args);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    electura_api::set_clock(now_ms);
    let raw: Vec<String> = std::env::args().skip(1).collect();
    match run(&raw) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("electura: {e}");
            ExitCode::from(2)
        }
    }
}

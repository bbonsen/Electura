//! Symbols and footprints: the built-in ones, generated ones, and checks of either.

use crate::args::{arg, opt, out};
use crate::{Area, Command};
use electura_core::{libcheck, Footprint, Symbol};
use serde_json::Value;

pub const AREA: Area = Area {
    commands: &[
        Command { name: "library.builtin", about: "All built-in symbols.", run: |_| out(electura_library::builtin()) },
        Command { name: "symbol.box", about: "{spec} -> a box symbol generated from a pin table.", run: |a| out(electura_library::box_symbol(&arg(a, "spec")?)) },
        Command { name: "symbol.check", about: "{symbol} -> findings about a symbol.", run: |a| out(libcheck::check_symbol(&arg::<Symbol>(a, "symbol")?)) },
        Command {
            name: "footprint.generate",
            about: "{name} -> the standard footprint with this name, or null.",
            run: |a| out(electura_footprints::generate(&arg::<String>(a, "name")?)),
        },
        Command { name: "footprint.catalog", about: "The standard footprints on offer.", run: |_| out(electura_footprints::catalog()) },
        Command { name: "footprint.suggest", about: "{prefix, pads} -> likely footprint names for a component.", run: suggest },
        Command {
            name: "footprint.wizard",
            about: "{spec: {kind: chip|dual|quad|grid|header|dip, pins, pitch, …}} -> footprint from the dimensions of a land pattern.",
            run: |a| out(electura_footprints::wizard::build(&arg(a, "spec")?)?),
        },
        Command { name: "footprint.check", about: "{footprint, pins?: [number]} -> findings about a footprint, also against the pins of its symbol.", run: check_footprint },
    ],
    jobs: &[],
};

fn suggest(args: &Value) -> Result<Value, String> {
    out(electura_footprints::suggest(&arg::<String>(args, "prefix")?, opt(args, "pads")?.unwrap_or(0)))
}

fn check_footprint(args: &Value) -> Result<Value, String> {
    out(libcheck::check_footprint(&arg::<Footprint>(args, "footprint")?, opt::<Vec<String>>(args, "pins")?.as_deref()))
}

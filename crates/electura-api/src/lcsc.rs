//! Parts from LCSC / EasyEDA. The host fetches; these commands say what and read the replies.

use crate::args::{arg, opt, out};
use crate::{Area, Command};
use electura_parts::source::{lcsc_search_url, read, source, Reply};
use electura_parts::Found;
use serde_json::{json, Value};

pub const AREA: Area = Area {
    commands: &[
        Command { name: "lcsc.searchUrl", about: "{query, limit?} -> URL of the LCSC part search; see parts.search for all sources.", run: search_url },
        Command { name: "lcsc.parseSearch", about: "{json} -> search hits.", run: hits },
        Command {
            name: "lcsc.componentUrl",
            about: "{id} -> URL that returns the component data of an LCSC part.",
            run: |a| out(electura_easyeda::component_url(&arg::<String>(a, "id")?)?),
        },
        Command {
            name: "import.easyeda",
            about: "{json} -> {symbol, footprint, warnings} from an EasyEDA/LCSC component.",
            run: |a| out(electura_easyeda::convert_component(body(a)?)?),
        },
    ],
    jobs: &[],
};

fn body(args: &Value) -> Result<&Value, String> {
    args.get("json").ok_or_else(|| "missing argument 'json'".into())
}

fn search_url(args: &Value) -> Result<Value, String> {
    out(lcsc_search_url(&arg::<String>(args, "query")?, opt(args, "limit")?.unwrap_or(40)))
}

fn hits(args: &Value) -> Result<Value, String> {
    let reply = Reply { status: 200, body: body(args)?.to_string(), retry_after: None, date: String::new(), all: false };
    let found = read(source("lcsc")?, &reply).map_err(|p| p.message)?;
    let hit = |f: &Found| {
        json!({ "lcsc": f.number, "mpn": f.mpn, "description": f.description, "package": f.package, "manufacturer": f.manufacturer, "stock": f.stock,
            "price": f.prices.first().map(|s| s.price), "basic": f.basic })
    };
    Ok(found.iter().map(hit).collect())
}

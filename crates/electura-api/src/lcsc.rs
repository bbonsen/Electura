//! Parts from LCSC / EasyEDA. The host fetches; these commands say what and read the replies.

use crate::args::{arg, opt, out};
use crate::{Area, Command};
use serde_json::Value;

pub const AREA: Area = Area {
    commands: &[
        Command { name: "lcsc.searchUrl", about: "{query, limit?} -> URL of the part search.", run: search_url },
        Command { name: "lcsc.parseSearch", about: "{json} -> search hits.", run: |a| out(electura_easyeda::parse_search(json(a)?)?) },
        Command {
            name: "lcsc.componentUrl",
            about: "{id} -> URL that returns the component data of an LCSC part.",
            run: |a| out(electura_easyeda::component_url(&arg::<String>(a, "id")?)?),
        },
        Command {
            name: "import.easyeda",
            about: "{json} -> {symbol, footprint, warnings} from an EasyEDA/LCSC component.",
            run: |a| out(electura_easyeda::convert_component(json(a)?)?),
        },
    ],
    jobs: &[],
};

fn json(args: &Value) -> Result<&Value, String> {
    args.get("json").ok_or_else(|| "missing argument 'json'".into())
}

fn search_url(args: &Value) -> Result<Value, String> {
    out(electura_easyeda::search_url(&arg::<String>(args, "query")?, opt(args, "limit")?.unwrap_or(40)))
}

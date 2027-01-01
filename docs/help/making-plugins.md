# Make a plugin or a script

There are two ways to let a program work on a design:

* a **script** in Python works on a project file, without the app;
* a **plugin** works inside the app, on the design that is open.

Both use the same commands. `electura call --list` prints them all. `electura` is the command line tool, in the
download *electura-tools* of every release.

## A script in Python

Put `electura.py` and the program `electura`, both from *electura-tools*, in one folder with your script. Python 3.8
or later is enough; nothing else has to be installed.

```python
import electura

with electura.open("my-board.electura") as project:
    for line in project.call("bom"):
        print(line["qty"], line["value"])
    project.edit({"op": "set", "ref": "R1", "value": "10k"})
    project.accept(project.call("place.run"))
    project.save()
```

* `project.call(command, …)` runs a command on the project and returns what it gives.
* `project.edit(…)` changes the design by naming parts, pins and nets: all edits, or none.
* `project.accept(…)` takes over a proposal, which is what placing and routing give.
* `project.data` is the whole design, as it stands in the file.
* `project.save()` writes the file, or another one: `project.save("copy.electura")`.

Close the project in Electura before a script changes its file, and open it again afterwards.

Three examples are in the folder
[python/examples](https://github.com/bbonsen/Electura/tree/main/crates/electura-plugin/python/examples): a check, a
parts list in another format, and components placed on a circle. They do the same as the three example plugins.

## A plugin in Rust

You need [Rust](https://rustup.rs) with the browser target: `rustup target add wasm32-unknown-unknown`. A plugin is
four small files. `Cargo.toml`:

```toml
[package]
name = "my-plugin"
version = "1.0.0"
edition = "2021"

[lib]
crate-type = ["cdylib"]

[dependencies]
electura-plugin = { path = "../Electura/crates/electura-plugin" }
serde_json = "1"
```

`src/plugin.json` says what it is, what it adds and what it may do:

```json
{
  "protocol": 1,
  "id": "count-parts",
  "name": "Count parts",
  "version": "1.0.0",
  "about": "Says how many parts there are.",
  "may": { "read": true },
  "commands": [{ "id": "count", "title": "Count the parts", "menu": "tools" }]
}
```

`src/lib.rs` is the plugin itself:

```rust
use electura_plugin::guest::host;
use serde_json::{json, Value};

electura_plugin::plugin!("plugin.json", answer);

fn answer(_event: &Value) -> Result<Value, String> {
    let list = host("bom", json!({}))?;
    let count: u64 = list.as_array().into_iter().flatten().filter_map(|line| line["qty"].as_u64()).sum();
    Ok(json!({ "message": format!("There are {count} parts.") }))
}
```

Build it with `cargo build --release --target wasm32-unknown-unknown`. The file
`target/wasm32-unknown-unknown/release/my_plugin.wasm` is the plugin. Open **Tools ▸ Plugins…** and press
**Install from a file…**. Do so again after every change.

The example plugins are in the folder
[electura-plugin/examples](https://github.com/bbonsen/Electura/tree/main/crates/electura-plugin/examples), each 30 to
100 lines long.

## What plugin.json can say

| Field | |
|---|---|
| `protocol` | `1` |
| `id` | Small letters, digits and hyphens. Keep it the same in every version. |
| `name`, `version`, `about` | For the user. The version is written like `1.2.0`. |
| `may` | `read`, `propose`, `files`: true or left out. `network`: a list of hosts, such as `["api.example.com"]`. |
| `commands` | `{ id, title, menu?, key?, mode? }`. `menu` is `tools`, `import` or `export`. `key` is a letter or digit with `Alt`, `Ctrl+Alt` or `Ctrl+Shift`. |
| `panels`, `checks` | `{ id, title, mode? }` |

`mode` is `schematic` or `board`; without it, an entry is in both. Ask for no more than you need: the user sees it.

## What a plugin is asked

Electura calls the plugin with an event:

| Event | When |
|---|---|
| `{ "event": "command", "id" }` | The user chose a command. |
| `{ "event": "check", "id", "mode" }` | The design has changed. |
| `{ "event": "panel", "id", "values" }` | A panel is in view, and the design or a field has changed. |
| `{ "event": "press", "id", "button", "values" }` | The user pressed a button in a panel. |
| `{ "event": "fetched", "status", "body" }` | The reply to `fetch`. |
| `{ "event": "saved", "name" }` | After `save`. `name` is null when the user changed their mind. |
| `{ "event": "opened", "name", "text" }` | After `open`. |

The last three have `error` instead when it did not work.

To look at the design, a plugin runs commands with `host(command, arguments)`. A command that takes a project gets
the one that is open. `host("design", json!({}))` gives the design itself.

## What a plugin answers

Every field may be left out:

| Field | |
|---|---|
| `message` | A short note. |
| `findings` | `[{ severity, message, part?, net? }]`, with the severity `error`, `warning` or `info`. |
| `view` | What the panel shows, see below. |
| `propose` | `{ title, summary?, project }`: a changed design. `host("design.edit", …)` is an easy way to make one. |
| `next` | `{ "fetch": { url, body?, headers? } }`, `{ "save": { name, text } }` or `{ "open": { title, extensions } }`. Electura does it, and then calls the plugin again with the event above. |
| `keep` | Anything. It comes back with that next event. |

After a change in the design, a check or panel can give findings or a view only. Messages, proposals, files and
requests need a user who asked for something.

A view is a list of these:

| Piece | Fields |
|---|---|
| `heading` | `text` |
| `text` | `text`, `tone?`: `muted`, `warning` or `error` |
| `table` | `columns`, `rows` |
| `number` | `id`, `label`, `value`, `unit?`, `min?`, `max?` |
| `line` | `id`, `label`, `value` |
| `switch` | `id`, `label`, `value` |
| `choice` | `id`, `label`, `value`, `options`: `[{ value, label }]` |
| `button` | `id`, `label`, `primary?` |

Each has its name as `kind`: `{ "kind": "text", "text": "Hello" }`. All text is shown as it is; HTML does nothing.

## Limits

A plugin has 256 MB of memory. It has 5 seconds to answer after a change, and 2 minutes when the user asked for
something. Its file is 4 MB at most. Addresses begin with `https://`, and a service that points to another address is not
followed.

## In another language

Any language that makes WebAssembly will do, as long as the module needs nothing but `electura.host`. It exports its
`memory` and two functions:

* `el_alloc(length)` gives the address of free room;
* `el_call(address, length)` reads an event there, as JSON, and gives the address of the answer: four bytes with its
  length (little-endian), then `{"ok": …}` or `{"error": "…"}` as JSON.

It may import `electura.host(address, length)`, which reads `{"cmd": …, "args": …}` and gives the address of a reply
in the same form.

Put the description into the module with the command line tool, and see what a user will be asked:

```
electura plugin pack plugin.json module.wasm -o my-plugin.wasm
electura plugin show my-plugin.wasm
```

## Let others install it

Put the plugin in a repository, with a description beside it that the command line tool makes:

```
electura plugin release my-plugin.wasm
```

This writes `electura-plugin.json`. Put both files in the top folder of the repository and do so again for every
version. Others then install it with the address of the repository. Electura refuses a plugin that differs from its
description.

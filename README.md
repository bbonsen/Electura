<p align="center">
  <img src="docs/assets/banner.svg" width="100%" alt="Electura: draw the circuit, get the board" />
</p>

<p align="center">
  <strong>Free, open-source electronics CAD with a clean, quiet interface: from schematic to the files
  your board house needs. For Windows, macOS and Linux.</strong>
</p>

<p align="center">
  <a href="https://www.bonsenlabs.nl/electura/">Website</a> ·
  <a href="#download">Download</a> ·
  <a href="https://bbonsen.github.io/Electura/">Documentation</a> ·
  <a href="https://bbonsen.github.io/Electura/first-steps.html">First steps</a> ·
  <a href="https://github.com/bbonsen/Electura/releases">Releases</a> ·
  <a href="ROADMAP.md">Roadmap</a>
</p>

<p align="center">
  <a href="https://github.com/bbonsen/Electura/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://github.com/bbonsen/Electura/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI" /></a>
  <a href="https://github.com/bbonsen/Electura/releases"><img src="https://img.shields.io/github/v/release/bbonsen/Electura?include_prereleases&label=release" alt="Latest release" /></a>
  <a href="#licence"><img src="https://img.shields.io/badge/licence-Apache--2.0-4f8cff" alt="Licence: Apache-2.0" /></a>
</p>

![The board editor: a climate sensor with a microcontroller, USB-C, CAN bus and pin headers, routed with round tracks and teardrops on two copper layers](docs/screenshots/board.jpg)

> **Electura is a preview.** It goes from schematic to fabrication files, but no board designed with it has
> been made yet. Look at the files in your board house's own viewer before you order.

## Download

Preview 0.1.0:

- **macOS 11 or newer:** the [disk image](https://github.com/bbonsen/Electura/releases/download/v0.1.0/Electura_0.1.0_universal.dmg), for Apple silicon and Intel.
- **Windows 10 or 11:** the [installer](https://github.com/bbonsen/Electura/releases/download/v0.1.0/Electura_0.1.0_x64-setup.exe).
- **Linux:** the [AppImage](https://github.com/bbonsen/Electura/releases/download/v0.1.0/Electura_0.1.0_amd64.AppImage), a [.deb](https://github.com/bbonsen/Electura/releases/download/v0.1.0/Electura_0.1.0_amd64.deb) for Debian and Ubuntu, or an [.rpm](https://github.com/bbonsen/Electura/releases/download/v0.1.0/Electura-0.1.0-1.x86_64.rpm) for Fedora and openSUSE.
- **Command line and MCP server:** `electura-tools` for [macOS](https://github.com/bbonsen/Electura/releases/download/v0.1.0/electura-tools_0.1.0_macos.tar.gz), [Windows](https://github.com/bbonsen/Electura/releases/download/v0.1.0/electura-tools_0.1.0_windows-x64.zip) and [Linux](https://github.com/bbonsen/Electura/releases/download/v0.1.0/electura-tools_0.1.0_linux-x64.tar.gz).

The installers are not signed yet, so your system warns you the first time. The
[release notes](https://github.com/bbonsen/Electura/releases/tag/v0.1.0) say how to open the app anyway, and have the checksums.

New here? [First steps](https://bbonsen.github.io/Electura/first-steps.html) takes you from the example to fabrication files in about a
quarter of an hour.

## Features

This is what the next release will have. Features marked ✦ are not in preview 0.1.0, which also has a smaller
library (488 symbols and about 400 footprints).

**Schematic**

- **[Schematic editor](https://bbonsen.github.io/Electura/schematic.html):** wires that follow when you move a part, buses such as `D[0..7]`
  and `I2C{SDA,SCL}`, and sub-sheets that you draw as a block and can use several times.
- **[Electrical check](https://bbonsen.github.io/Electura/electrical-check.html) while you draw:** unconnected pins, outputs that work
  against each other, supplies without power. Click a finding to go there.
- **[Parts](https://bbonsen.github.io/Electura/parts.html):** 1,235 built-in symbols and 742 standard footprints, one search at LCSC / JLCPCB,
  Mouser and Digi-Key with stock and prices, and what a number of boards will cost.
- **[Your own components](https://bbonsen.github.io/Electura/library.html):** editors for symbols and footprints, KiCad's libraries, and parts
  read from a datasheet PDF, each value next to the page it came from.
- ✦ **[A library for your company or team](https://bbonsen.github.io/Electura/team-library.html):** approved parts with your own part numbers,
  from a shared folder, a git repository, a database or a web service.

**Board**

- **[Board editor](https://bbonsen.github.io/Electura/board.html):** made from the schematic and kept in step with it. Tracks push others
  aside; differential pairs, equal lengths, copper zones, and holes of any shape.
- ✦ **Round tracks, teardrops and curved outlines**, which go to the fabrication files and to other programs as
  true arcs.
- **[Automatic placing and routing](https://bbonsen.github.io/Electura/placing-routing.html):** short connections, few crossings, room for
  tracks. What you lock stays, and you see the result before you accept it.
- **[Design rule check](https://bbonsen.github.io/Electura/design-rules.html) while you work**, with every finding in plain words.
- **[Board configurations](https://bbonsen.github.io/Electura/configurations.html):** several products from one schematic, each with its own
  layout or parts.
- **[3D view](https://bbonsen.github.io/Electura/view3d.html)** that marks parts in each other's way, and a STEP file for your enclosure.
- **[Fabrication files](https://bbonsen.github.io/Electura/fabrication.html)** for JLCPCB, PCBWay, Eurocircuits and others: Gerber, drill,
  parts list and placement, checked against the limits of the house. ✦ Or all in one IPC-2581 file.

**Calculations**

- ✦ **[Circuit simulation](https://bbonsen.github.io/Electura/simulation.html):** click on a wire to give it a signal, and on another to see
  what happens there. It reads the SPICE models of part makers.
- **[Voltage drop and heat](https://bbonsen.github.io/Electura/calculations.html):** maps of the board, what is the matter in words, and what
  would help.
- **[Functional safety](https://bbonsen.github.io/Electura/fmeda.html):** an FMEDA for ISO 26262 and IEC 61508, with the report as a workbook.

**With others and other programs**

- **[KiCad, Eagle and ✦ Altium](https://bbonsen.github.io/Electura/import-export.html):** whole designs in and out, and their libraries
  in. The import lists what could not come along.
- **[Versions and GitHub](https://bbonsen.github.io/Electura/versions.html):** compare two versions in words and in the drawing, merge the work
  of two people, and push when you say so.
- **[An open assistant](https://bbonsen.github.io/Electura/assistant.html):** with the AI service of your choice or a model on your own
  computer. Changes come as a proposal. Other agents can work through the [MCP server](#connect-an-agent).
- ✦ **[Plugins](https://bbonsen.github.io/Electura/plugins.html) and Python scripts:** you see what a plugin may do before you install it, and
  it gets nothing more.
- ✦ **Several projects at once,** each in a tab, and **[help](https://bbonsen.github.io/Electura/)** in the app (`?`) about what you are doing
  at that moment.
- **Command line:** check, place, route, calculate and make fabrication files without the app.

Your projects stay on your computer. Electura sends something only when you ask for it:
[what, and to whom](https://bbonsen.github.io/Electura/about.html#what-electura-sends).

## Screenshots

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/screenshots/schematic.jpg" alt="The schematic editor with a microcontroller, a temperature sensor and a CAN bus driver" /><br /><strong>Schematic</strong>, with the check below it</td>
    <td width="50%" valign="top"><img src="docs/screenshots/3d.jpg" alt="The same board in the 3D view, seen at an angle" /><br /><strong>3D view</strong>, with what is too high or in the way</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/screenshots/heat.jpg" alt="A temperature map of the board, warmest around the voltage regulator" /><br /><strong>Heat</strong>: the temperature of the board on every layer</td>
    <td width="50%" valign="top"><img src="docs/screenshots/simulation.jpg" alt="A 555 timer circuit with a graph of its output and the voltage on its capacitor" /><br /><strong>Simulation</strong>: signals over time, with their frequency and levels</td>
  </tr>
</table>

## Known limits

- Nobody has opened an exported file in Altium Designer, Eagle or Fusion yet. KiCad reads them correctly.
- Mouser, Digi-Key and the AI services were tested with stand-ins, not with real accounts.
- The heat calculation was up to a quarter off for most small packages on published boards, and further off for a
  few. Leave a margin.
- Electura is not a qualified tool for functional safety, and the handbook failure rates are from 1995. A claim
  of safety needs a review by an expert.

The [roadmap](ROADMAP.md) has the full list, what was tried and what comes next. Something wrong or missing?
Please [open an issue](https://github.com/bbonsen/Electura/issues).

## For developers

Electura is one Rust core behind a desktop app (Tauri), a browser version and a command line.
[ARCHITECTURE.md](ARCHITECTURE.md) describes how it is made, and
[making plugins](https://bbonsen.github.io/Electura/making-plugins.html) how to extend it.

### Build it

You need [Rust](https://rustup.rs) with the `wasm32-unknown-unknown` target and Node.js 22 or newer.

```bash
rustup target add wasm32-unknown-unknown
```

```bash
npm install
```

Desktop app:

```bash
npm run dev
```

An installer for your own system, in `target/release/bundle`:

```bash
npm run build
```

In a browser, at http://localhost:5173:

```bash
npm run web
```

Tests:

```bash
npm test
```

### Layout

| Path | What |
|---|---|
| `crates/electura-core` | Data model, connectivity, electrical check, annotation, BOM, board geometry, ratsnest, design rule check |
| `crates/electura-library` | Built-in symbols and the box-symbol generator |
| `crates/electura-footprints` | Standard footprints generated from package dimensions |
| `crates/electura-kicad` | KiCad projects, symbols, schematics, footprints, boards |
| `crates/electura-step` | STEP models of components |
| `crates/electura-eagle` | Eagle schematics, boards and libraries |
| `crates/electura-altium` | Altium schematics, boards and libraries |
| `crates/electura-easyeda` | LCSC / EasyEDA component import |
| `crates/electura-parts` | Part suppliers: requests, replies, prices, and what a design costs |
| `crates/electura-fab` | Fabrication files, board house presets, the check before export and the reader for the preview |
| `crates/electura-place` | Automatic placement |
| `crates/electura-sim` | Voltage drop, current and loss in the copper of a net; temperature of the board and its parts |
| `crates/electura-fmeda` | Functional safety: failure rates, failure modes, metrics and the report |
| `crates/electura-route` | Interactive routing: pushing aside, pairs, lengths |
| `crates/electura-autoroute` | Automatic routing |
| `crates/electura-plot` | Sheets on paper: title block, SVG and PDF |
| `crates/electura-plugin` | What a plugin is and may do; the example plugins; `electura.py` for scripts |
| `crates/electura-api` | The JSON command surface every front end uses |
| `crates/electura-wasm` | The core compiled for the browser UI |
| `crates/electura-cli` | The `electura` command |
| `crates/electura-mcp` | The Model Context Protocol server for outside agents |
| `crates/electura-app` | Desktop shell (Tauri 2) |
| `ui/` | The interface: plain ES modules and a canvas, no build step. New features go in `ui/src/features/` |
| `docs/help/` | The help, for the app, the web and for reading here |
| `docs/assets/`, `docs/screenshots/` | Banner and screenshots of this page |
| `docs/site/` | Style, search and pictures of the [online help](https://bbonsen.github.io/Electura/); `scripts/help-site.mjs` builds it, `.github/workflows/pages.yml` publishes it with every release or by hand |
| `hosts.json` | The hosts the app may reach |

## Connect an agent

`electura-mcp` lets a program that works with a language model read, check and change a project over
the [Model Context Protocol](https://modelcontextprotocol.io). It is in the
`electura-tools` download of a [release](https://github.com/bbonsen/Electura/releases), or build it once:

```bash
cargo build --release -p electura-mcp
```

The program starts the server itself and talks to it over standard input and output. Most programs
have a file with their servers that looks like this; give both paths in full (on Windows the program
is `electura-mcp.exe`):

```json
{
  "mcpServers": {
    "electura": {
      "command": "/path/to/Electura/target/release/electura-mcp",
      "args": ["/path/to/my-board.electura"]
    }
  }
}
```

In Claude Code, one command does it:

```bash
claude mcp add electura -- /path/to/Electura/target/release/electura-mcp /path/to/my-board.electura
```

Then ask, for example: "Check the schematic, fix what is wrong and save it."

* The server reads and writes the file you named and no other, and has no access to the network. What
  the agent reads of your design goes to the model that program uses.
* The agent works on a draft. The file changes when it calls `save_project`; your program can ask you
  before it does. When the file was changed in the meantime, saving is refused.
* If the project is open in the Electura app as well, save it there first and open it again
  afterwards: the app does not notice that the file has changed.
* The agent has the tools of the built-in assistant, without the search for parts on the internet and
  your own libraries, and with `run_command` every command of `electura call --list`: placing, routing,
  voltage drop, heat, fabrication and KiCad files as text.
* In the safety analysis an agent can only suggest what a failure does. It stays open until you accept it
  in Electura.
* The tools look at the first layout. A command takes the id of another board configuration as `config`;
  `config.overview` lists them.

## Libraries of KiCad

Electura ships none of KiCad's symbols, footprints or models. It reads those of the KiCad on your
computer, or downloads them from KiCad's site when you ask for it. They are under the Creative Commons
licence CC-BY-SA 4.0 with an exception for designs: what you make with them is yours, but whoever passes on
the libraries themselves has to keep that licence (www.kicad.org/libraries/license).

## Part data

Electura asks a supplier only when you search or ask for prices, and sends it the words or part
numbers, and to Digi-Key the country and currency you want prices for. A key goes only to the
supplier it is for.

LCSC part search uses the public jlcsearch index. Symbols and footprints are fetched from the
EasyEDA / JLCEDA library when you ask for a part and are converted on your machine; they remain
subject to EasyEDA's terms. Electura ships none of that data.

Mouser and Digi-Key answer with your own key, under the terms you agreed to there. Prices from
Mouser are shown but left out of saved files, as its terms seem not to allow storing them. DigiKey's
agreement allows use for your own purchasing: do not publish a list with its prices. Octopart (Nexar)
is prepared but switched off, because its terms exclude use in competing software.

## Licence

[Apache License 2.0](LICENSE). The preview 0.1.0 was published under MIT or Apache-2.0.

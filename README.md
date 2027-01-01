# Electura

An open-source electronics CAD with a clean, quiet interface. Electura runs as a desktop app
(Tauri) and in a browser, with one Rust core behind both.

**Status: preview.** It goes from schematic to fabrication files, but no board designed with it has been
made yet. [ARCHITECTURE.md](ARCHITECTURE.md) describes the finished product and [ROADMAP.md](ROADMAP.md)
the way there, in work packages.

## Install

Installers for macOS, Windows and Linux are under
[Releases](https://github.com/bbonsen/Electura/releases). They are not signed yet, so your system warns
you the first time; the release notes say how to open the app anyway.

## What works today

* **Schematic editor** — place, wire, label, move with wires following, rotate, flip, copy and
  paste, undo and redo, light and dark theme.
* **Help** (`?`) — pages about what you are doing at that moment, with a search and first steps from the example
  to fabrication files. They are part of the app and work without internet. The same pages are
  [online](https://bbonsen.github.io/Electura/) and in [docs/help](docs/help/README.md).
* **Several projects at once** — each in a tab, with its own undo, view and conversation with the
  assistant. All of them are there again the next time you start Electura.
* **Find** (`Ctrl+F`) — a part by reference, value or part number, a net, a note or a sub-sheet, on
  all sheets at once.
* **Hierarchy** — draw a block to create a sub-sheet; ports inside the sheet become pins on the
  block, which you drag along its edge. A sheet can be used several times, each use with its own
  part numbers.
* **Buses** — `D[0..7]` and `I2C{SDA,SCL}`, through ports and blocks; wires that end on a bus are
  its members.
* **Live electrical check** — unconnected pins, conflicting outputs, undriven inputs, unpowered
  supply nets, labels that go nowhere, duplicate references. Click a finding to jump to it. The flag
  *Supplied* marks a net that gets its supply from outside the drawing.
* **Do not fit** — a part that stays in the drawing and on the board, but not in the parts list.
* **Sheets as PDF and SVG** (File ▸ Sheets as PDF or SVG…) — every sheet with a title block, on
  A4 to A0, Letter or Tabloid, in colour or black only.
* **Library** — 1,235 built-in symbols (passives, discretes, connectors, logic, analog, power,
  MCUs, interface, sensors, modules), plus your own:
  * **New component** from a pin table, or paste a pin list.
  * **Symbol editor** — draw pins, lines, shapes and text freely, with several units per part, or
    start from a copy of a built-in symbol.
  * **Part from a datasheet** (File ▸ Part from a datasheet (PDF)…) — reads the pins and the package
    sizes from the PDF on your computer and shows each value next to the page it came from. Doubtful
    ones are marked; you correct them and save in the editors. The model you chose for the assistant
    can read what is only in pictures; you see beforehand which pages go where.
  * **Search at suppliers** — one search at LCSC / JLCPCB, Mouser and Digi-Key, with stock and price
    steps. LCSC parts bring their symbol and footprint; for the others Electura shows what fits in the
    library and why, and you choose. Mouser and Digi-Key need a free key of your own, which the
    desktop app keeps in the system's key store. Neither has been tried with a real key yet.
  * **A library for a company or team** (File ▸ Library of a company or team…) — approved parts with your own
    part numbers and fields, from a shared folder, a git repository, an SQLite database or a web service in
    KiCad's format. They come first in the search. Parts in a design that are not in it, or have changed
    since, get a mark and can be brought in line in one step. The last copy works without a connection.
  * **KiCad's libraries** (File ▸ KiCad's libraries…) — more than 20,000 symbols and 15,000 footprints,
    searched together with the built-in ones. The desktop app uses them from an installed KiCad, or
    downloads them after you have seen their terms; a browser copies them from the folder you choose.
    They stay on your computer; a project carries what it uses.
  * **KiCad** symbol libraries (`.kicad_sym`), footprints (`.kicad_mod`) and whole footprint
    folders (`.pretty`).
* **KiCad interchange** — open a KiCad project from its folder and save one: schematic with its
  sub-sheets, board and further boards, design rules, net classes, differential pairs, and KiCad
  10's variants as configurations. What Electura has no counterpart for on a board is kept and goes
  back to KiCad unchanged; the import names it. Schematics, boards and netlists also one by one.
* **Eagle designs** (File ▸ Eagle schematic and board…) — open a `.sch` and its `.brd` of Autodesk Eagle 6
  or newer as one project, with modules as sub-sheets, net classes, design rules and variants; add
  `.lbr` libraries to yours; and write all three. What could not be carried over is listed. Files of
  Eagle 5 and older have to be saved in a newer version first. The written files were checked with
  KiCad's Eagle import, not yet in Eagle or Fusion.
* **Altium designs** (File ▸ Altium schematic and board…) — open an Altium Designer project (choose the
  `.PrjPcb` with its `.SchDoc` sheets and `.PcbDoc` boards), or a sheet or a board alone; add `.SchLib`
  and `.PcbLib` libraries to yours; and write a project as such files. What could not be carried over is
  listed. Nine public designs come in with the nets and pads that Altium and KiCad have for them.
  **Nobody has opened an exported file in Altium Designer yet**; KiCad's importer reads the exported
  boards correctly. Boards in Altium's text form and `.IntLib` files are not read.
* **Compare and merge** (File ▸ Compare with a file…, Merge another copy…) — what changed between two
  versions, in words and in the drawing, on every sheet and layout. When two people changed a copy each,
  you choose only where both changed the same thing.
* **Versions and GitHub** (File ▸ Versions and GitHub…, desktop app) — keep versions of a project in a
  git repository, go back to any of them, work on branches, get what others did and push your own.
  Nothing is sent before you press Push. Needs the program `git`.
* **Bill of materials** — CSV, generic or in JLCPCB's assembly format.
* **Cost of the parts** (Tools ▸ Cost of the parts…) — what a number of boards costs per configuration,
  with prices from the suppliers or from a price list of your own: price steps, smallest quantities,
  what is short in stock and what has no price. Different currencies are never added up. Prices are
  not kept in the project.
* **Board editor** (the Board tab, `F2`) — the board is made from the schematic and follows it:
  * **Update from schematic** adds new components, removes the ones that are gone and follows
    footprint changes, keeping what you placed and routed.
  * **Footprints** — choose from 742 generated standard packages (chip parts, SOIC, SOT,
    QFP, QFN, DIP, headers, JST, terminal blocks, modules and more), or from parts imported from
    LCSC or KiCad, with suggestions that fit the part. They use KiCad's names and are checked
    against KiCad's own footprints; still check the datasheet of your part before ordering.
  * **Footprint editor** — draw your own, change a copy of a standard one, or type the package's
    numbers and have it drawn (two rows, four sides, chip part, ball grid, pin header, DIP). Pads
    of any shape, holes, solder paste, silkscreen and courtyard, KiCad files in and out, and a
    check against the pins of the symbol while you draw.
  * **Placement** — drag, rotate, flip to the other side; tracks that end on a part follow it.
    **Lock** a component, track or via to keep it where it is.
  * **Automatic placement** (*Tools → Place components*) — the whole board, a selection, or what
    still waits beside the board: short connections, few crossings, decoupling capacitors at their
    supply pins, room for tracks around parts with many pads. Locked components stay. You see the
    result first and take over all of it or a part.
  * **Routing** — 45° tracks that snap to pads, vias with a layer change, 2, 4 or 6 copper
    layers, track width from the design rules or the net's class. The connections still to make
    are shown as thin lines and counted per net. Tracks and vias in the way are **pushed aside**,
    locked ones are gone around, and a track you drag makes room for itself.
  * **Round tracks and teardrops** — give the corners of tracks a radius, while you draw or afterwards, and
    they stay round when you drag them. Teardrops where a track meets a pad or a via, for the whole board or
    per net class, are made again after every change. Both go to the fabrication files and KiCad as such.
  * **Differential pairs and equal lengths** — draw both tracks of a pair at once, and make a track
    longer with meanders up to the length it needs, with the length shown as you go.
  * **Automatic routing** (*Tools → Route automatically*) — everything that is open, one net, or what
    leads to a selection. Tracks you drew and locked ones stay; earlier automatic ones give way after
    you moved something. Stop it at any time and keep what is finished. You see the result first, and
    a list of what stayed open with what is in the way.
  * **Place and route in one go** (*Tools → Place and route*) — from components parked beside the board
    to a finished one. Where a track finds no way, components that are not locked move a little, no
    further than you allow. You see the result first, and one undo takes it back.
  * **Board outline, holes, slots, cut-outs and areas to keep free** — draw them, drag corners and edges,
    or type a size. *Corners and holes* in the panel has them all.
  * **Round and cut corners, curved sides** — a fillet or chamfer on one corner, some or all, and sides
    that are arcs; drag the dot beside a corner or side, or type a number. They stay editable, and go to
    the fabrication files, STEP, KiCad, Eagle and Altium as true arcs.
  * **Copper zones** — poured around everything else while you work, with thermal bridges,
    clearance and priority per zone; copper that reaches no pad is left out.
  * **Mounting holes, logos, text and lines** — on the board only; an update from the schematic
    leaves them alone.
  * **Number parts by their place** — a proposal that renames them in the schematic too.
  * **Live design rule check** — clearances, shorts, track widths, via and drill sizes, annular
    rings, distance to the board edge and between holes, component spacing, areas to keep free,
    silkscreen on pads, thermal bridges, unrouted connections. Click a finding to jump to it.
  * **KiCad** — export and import the board as `.kicad_pcb`.
* **Board configurations** (*Tools → Board configurations*) — several products from one schematic: a
  layout of another size, or the same board with some components not fitted. Choose one and the sheets
  and the board show it; a table sets every component against every configuration; one button brings all
  layouts in step after a change to the schematic.
* **Fabrication files** (File ▸ Fabrication files…) — Gerber X2, Excellon drill, parts list and
  placement file as JLCPCB, PCBWay, Eurocircuits or any other board house wants them, with a check
  against the limits of the house, a preview read back from the files, and one set per configuration.
  Or as one IPC-2581 file with the layer stack, nets, parts list and placement in it; parts that are
  not fitted are marked. Electura sends nothing: you upload the files.
* **Voltage drop** (*Tools → Voltage drop*) — say which part supplies a net and how much current the
  others draw, and see the voltage, the current density and the loss in its tracks, vias and planes
  as a map with numbers, with the values under the pointer. Findings in words: the largest drop and
  where, tracks and vias that carry more than is sensible with the width that would do, loads
  without a connection. Every result says what it assumes. Sources and loads are kept with the parts.
* **Heat** (*Tools → Heat*) — say what the parts dissipate, which of them have a heat sink and how the
  board is cooled, and see its temperature on every layer as a map, with the values under the pointer. The
  loss in the copper counts as well, and the voltage drop is given for copper as warm as it gets. Findings
  in words: what gets hottest, which part or net it comes from, and what would help. Every result says what
  it assumes and how far it was off on published boards; a small package came out clearly too warm there.
* **Circuit simulation** (*Tools → Simulate the circuit*) — what the circuit does, before there is a board.
  Click on a wire to give it a voltage or a signal, and on another to see what happens there: where it
  settles, over time as on an oscilloscope, with other values, or at each frequency. Graphs with two cursors,
  voltages on the sheet, CSV. Common parts have a typical model, so many circuits run at once; for exact
  values you load the SPICE model of the maker. Electura names every part it has no model for. The
  calculation is its own and agrees with ngspice within 1 % on the circuits it is tested with; the same
  circuit can be saved as a netlist for other simulators.
* **Functional safety** (*Tools → Functional safety (FMEDA)*) — for ISO 26262 and IEC 61508. Every
  fitted part gets a failure rate and failure modes from public handbooks, from a table you load or
  from what you enter. You say what each failure does to your safety goals and which mechanism
  controls it; Electura calculates SPFM, LFM and PMHF, or SFF, DC, PFH and PFDavg, shows whether the
  target is reached and which failures are in the way. As long as anything is open or a part has
  changed, the result counts as incomplete. The report is a workbook with formulas, or CSV. Electura
  is not a qualified tool, and the handbook rates are from 1995: a claim of safety needs a review by
  an expert.
* **3D view** (`F3` on the board) — copper, solder mask, silkscreen and holes as they will be made, with
  the detailed 3D model of each component where there is one (from KiCad's folder or a STEP file of your
  own) and a simple body the size of its package where there is none. Turn it, look from above and below, hide
  what is in the way. Components that are in each other's way are marked and listed: too high for the
  module above them, or on the other side under someone's pins. Heights are the usual ones for a
  package until you enter the one from the data sheet. **Export STEP** gives the board with its
  components as solids, for the design of an enclosure.
* **Assistant** (Tools → Assistant) — ask about the design or have it changed, with a model of your
  choice: Anthropic, OpenAI, OpenRouter, another compatible service, or one on your own computer
  (Ollama, LM Studio). Changes come as a proposal to accept or reject. You use your own account and
  key; the desktop app keeps the key in the system's key store. It has not been tried with the live
  services yet.
* **For outside agents** — a Model Context Protocol server with the same tools, for the one project
  file you name: see [Connect an agent](#connect-an-agent).
* **Plugins** (Tools → Plugins) — commands, panels and checks that others made, from a file or the address of
  a repository. You see what one may do before it is installed, and it gets nothing more. Changes to the
  design come as a proposal. Three examples are included; [make your own](docs/help/making-plugins.md).
* **Scripts in Python** — work on a project file with the same commands, without the app and without
  other packages: [how to](docs/help/making-plugins.md#a-script-in-python).
* **Command line** — `electura check | netlist | bom | cost | annotate | find | plot | board | config |
  diff | merge | drc | place | route | autoboard | sim | heat | spice | fmeda | fab | step | import-kicad | export-kicad |
  export-kicad-pcb | import-kicad-pcb | import-kicad-rules | import-eagle | export-eagle |
  import-altium | export-altium | plugin | call | serve`. `--config <name>` picks a board configuration.

## Build it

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

**File → Open the example** loads a 555 blinker with a sub-sheet used twice. Its parts have
footprints, so the Board tab can make a board from it right away. **Open the example with two
layouts** is the same circuit as three products.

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

## Keys

| Key | Does | Key | Does |
|---|---|---|---|
| `A` | Add a part | `R` | Rotate |
| `W` | Wire | `X` / `Y` | Flip |
| `B` | Bus | `F` | Fit to window |
| `L` | Net label | `U` | Up one sheet |
| `P` | Power symbol | `Space` + drag | Pan |
| `S` | Sub-sheet block | `Del` | Delete |
| `Q` | No-connect flag | `Esc` | Step back |
| `T` | Note | `/` | Flip the wire corner |

`Ctrl+F` (`⌘F` on a Mac) finds things on the sheets, `Ctrl+Shift+P` (`⌘⇧P`) every command by name.
`Ctrl+N`, `Ctrl+O`, `Ctrl+S` and `Ctrl+W` start, open, save and close a project, and `Ctrl+Tab` goes to the
next one that is open (a browser keeps some of these for itself). On a Mac the *File*, *Tools* and *Help* menus
are in the menu bar too. All keys: [docs/help/keys.md](docs/help/keys.md).

On the board (`F1` schematic, `F2` board):

| Key | Does | Key | Does |
|---|---|---|---|
| `W` | Route a track | `R` / `Shift+R` | Rotate |
| `P` | Route a differential pair | `U` | Make a track longer |
| `V` while routing | Via and change side | `X` | Flip to the other side |
| `I` | Via | `L` | Lock or unlock |
| `O` | Board outline | `1` `2` … | Work on that copper layer |
| `Z` | Copper zone | Arrow keys | Nudge by one grid step |
| `C` | Hole or cut-out: round, slot, rectangle, free | `H` | Mounting hole or logo |
| `K` | Area to keep free | `T` / `D` | Text / line |
| `Backspace` | Step back while routing | `Enter` | Finish a track or shape |
| `/` while routing | Flip the corner | `Esc` | Drop the track |
| `F3` | 3D view, and back | | |

In the 3D view: drag to turn, right button or `Shift` + drag to move, wheel to zoom; `1` from above,
`2` from below, `3` at an angle, arrow keys to turn, `F` to fit, `Esc` to go back.

## Layout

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
| `docs/site/` | Style, search and pictures of the [online help](https://bbonsen.github.io/Electura/); `scripts/help-site.mjs` builds it, `.github/workflows/pages.yml` publishes it with every release or by hand |
| `hosts.json` | The hosts the app may reach |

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

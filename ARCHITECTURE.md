# Electura — architecture

Electura is an open-source electronics CAD: from a first schematic to files a board house can
build, with an interface that stays out of the way. It runs as a desktop app on macOS, Windows
and Linux, in a browser, and headless from the command line.

This document describes the **finished product**: what it does (sections 1 and 2) and how it is
built (sections 3 to 10). How we get there, what is done today and which parts can be built side
by side is in [ROADMAP.md](ROADMAP.md).

Every feature below carries its state: **✓** works today, **◐** works in part, **○** planned.
The code after it (`A1`, `D2`, …) is the work package in the roadmap that builds or completes it.

---

## 1. Principles

| Principle | What it means in practice |
|---|---|
| One core, many faces | The desktop app, the web UI, the CLI and the assistant all drive the same Rust core through the same commands. No capability lives only in the GUI. |
| Open by construction | Plain-text project files, documented commands, importers and exporters for other tools' formats. The assistant talks to any model provider, and any external agent can use the same tool surface. |
| Self-contained projects | A project file embeds the symbols and footprints it uses. Opening it never depends on which libraries are installed. |
| Friendly defaults | Parts get numbered as they are placed. The electrical check runs while you draw and explains itself in plain words. No "power flag" rituals: a supply symbol, a regulator or a connector is enough, and the flag *Supplied* is for the net that has none of these. |
| Rules in one place | One set of design rules feeds the DRC, the interactive router, the autorouter and placement, so what the tools produce passes the check. |
| The schematic is the truth | The board refers to nets by name and to components by reference. Connectivity is never duplicated in the board file. |

---

## 2. What the finished Electura does

### 2.1 Projects

| Feature | State | Package |
|---|---|---|
| One plain-text file per project (`*.electura`), self-contained, readable in a diff | ✓ | |
| Undo and redo across schematic and board, autosave, recovery after a crash | ✓ | |
| Several projects open at once, each in a tab | ✓ | |
| The same project opens in the desktop app, the browser and the command line | ✓ | |
| Visual comparison of two versions of a project, on the sheet and on the board, and merging two copies with a choice per change | ✓ | `E1` |

### 2.2 Schematic

| Feature | State | Package |
|---|---|---|
| Place, wire, label, move with wires following, rotate, mirror, copy and paste | ✓ | |
| Hierarchical sheets: a block is a sub-sheet, its ports are inputs and outputs | ✓ | |
| One sheet used several times, each use with its own references | ✓ | |
| Buses (`D[0..7]`, `I2C{SDA,SCL}`) through ports and blocks | ✓ | |
| Electrical check while you draw, in plain words, with a click to the place | ✓ | |
| Automatic numbering, and renumbering that keeps the board's placement | ✓ | |
| Find a part, net or value across all sheets; drag block pins along the edge | ✓ | |
| A symbol that marks a net as supplied; marking a part as "do not fit" | ✓ | |
| Print and export sheets as PDF and SVG, with a title block | ✓ | |
| Lines, shapes, text boxes, tables and pictures on a sheet: shown, moved, deleted, compared, printed, in from KiCad and back (not yet used by hand in the desktop app) | ✓ | `B5` |
| Drawing them: lines, rectangles and text boxes; circles, arcs, tables and pictures only come in from KiCad | ◐ | `B5` |

### 2.3 Components and libraries

| Feature | State | Package |
|---|---|---|
| Built-in library: 1,235 symbols and 742 standard footprints | ✓ | |
| LCSC / JLCPCB part search with symbol and footprint | ✓ | |
| Mouser and Digi-Key with stock and price, next to LCSC (not yet tried with real keys) | ◐ | `B3` |
| Octopart: built, switched off until Nexar agrees to the use | ◐ | `B3` |
| New component from a pin table | ✓ | |
| Symbol editor: draw pins and body freely, several units per part | ✓ | `L1` |
| Footprint editor: pads of any shape, holes, paste, silkscreen, courtyard | ✓ | `L1` |
| Package wizard: rows, four-sided, ball grid, header, chip part | ✓ | `L1` |
| Check of a footprint against its symbol: missing pads, overlaps, silkscreen on copper | ✓ | `L1` |
| Whole KiCad libraries, symbols and footprint folders; deleting what is yours | ✓ | `B2` |
| KiCad's libraries in one step, searched together with the built-in ones | ✓ | `L2` |
| A library of approved parts for a company or team, from a folder, git repository, SQLite database or web service in KiCad's format (not yet tried in the desktop app by hand, nor with a real service) | ✓ | `B4` |
| Components from the PDF of a datasheet: pins and package sizes read from its text, reviewed next to the page (not yet tried in the desktop app) | ✓ | `D3` |

### 2.4 Board

| Feature | State | Package |
|---|---|---|
| Board made from the schematic, and kept in step with it | ✓ | |
| Placement by hand on both sides; **locking** of components, tracks and vias | ✓ | |
| 45° routing with vias, 2, 4 or 6 copper layers, net classes | ✓ | |
| Routing that pushes other tracks aside; differential pairs; length matching | ✓ | `A2` |
| Copper zones poured around other nets, with thermal reliefs and priorities | ✓ | `A1` |
| Cut-outs, slots, keep-out areas, mounting holes and logos without a schematic part | ✓ | `A1` |
| Fillets and chamfers on the corners of the outline and of cut-outs, arcs in both, and round cut-outs | ✓ | `A5` |
| Text and drawings on the silkscreen (text is upright; it cannot be turned yet) | ◐ | `A1` |
| 3D view of the board with its components, as simple bodies the size of each package | ✓ | `A3` |
| Components that are in each other's way in height, also through the board | ✓ | `A3` |
| Board with components as a STEP file (vias are left out) | ✓ | `A3` |
| Curved tracks, and teardrops at pads and vias | ✓ | `A6` |
| Up to 32 copper layers; blind, buried and micro vias | ○ | `A7` |
| Detailed 3D models of components, from STEP files | ✓ | `L2` |

### 2.5 Board configurations

One schematic, several products. A configuration has a name, uses one layout, and says which
components are fitted.

| Feature | State | Package |
|---|---|---|
| Several layouts of the same schematic, each with its own outline, layers, placement and routing | ✓ | |
| Components fitted or not fitted per configuration; the same layout can serve several | ✓ | |
| Leaving a component out of one layout altogether, without a finding about it | ✓ | |
| A table of all components against all configurations, to set and compare them | ✓ | |
| Parts list, pick-and-place file and fabrication archive per configuration, or for all at once | ✓ | |

### 2.6 Automatic placement and routing

| Feature | State | Package |
|---|---|---|
| Places components for short connections and few crossings | ✓ | |
| Keeps decoupling capacitors at their supply pins | ✓ | |
| Leaves room around parts with many pads, from pad count and pitch | ✓ | |
| Routes everything still open, and says what it could not route and why | ✓ | `C2` |
| May redo its own earlier routing; never touches what is locked or drawn by hand | ✓ | `C2` |
| Moves unlocked components a little when that makes a route possible | ✓ | `C3` |
| From a parked board to a placed and routed one in one action | ✓ | `C3` |
| Shows the result as a proposal: accept, accept in part, or reject; one undo step | ✓ | `C2` |

### 2.7 Checks

| Feature | State | Package |
|---|---|---|
| Design rule check while you work: clearances, shorts, widths, vias, drills, rings, edge distance, component spacing, open connections | ✓ | |
| The same for zones, cut-outs, keep-outs, holes, silkscreen over pads | ✓ | `A1` |
| Rule sets per board house and service level | ✓ | `F1` |
| Rules of your own: per net, class, layer or area, also for length and delay | ○ | `A8` |

### 2.8 Fabrication

| Feature | State | Package |
|---|---|---|
| Gerber X2, Excellon drill, IPC-D-356 netlist | ✓ | `F1` |
| Bill of materials, generic and in JLCPCB's format | ✓ | |
| Cost of the parts for a number of boards, per configuration | ✓ | `B3` |
| Pick-and-place file | ✓ | `F1` |
| One ready-to-upload archive for **JLCPCB**, **PCBWay**, **Eurocircuits**, or generic (not yet tried in their online viewers) | ◐ | `F1` |
| Preview of the generated files, read back from the files themselves | ✓ | `F1` |
| IPC-2581, revision C, per configuration, read back for the preview (valid by the schema; not yet opened in a viewer that is not ours) | ◐ | `F2` |
| ODB++ | ○ | `F2` |

### 2.9 Analysis

| Feature | State | Package |
|---|---|---|
| Voltage drop, current density and loss in tracks, vias and planes, as a colour map with labelled lines | ✓ | |
| Heat from copper losses and from components; temperature across the board | ✓ | |
| Findings in words: "+5V loses 180 mV between J1 and U3; widen this track"; what gets hottest, why, and what would help | ✓ | |

### 2.10 Functional safety

An FMEDA (failure modes, effects and diagnostic analysis) made from the parts list, for ISO 26262 and
IEC 61508.

| Feature | State | Package |
|---|---|---|
| A table with every fitted component, its failure rate and its failure modes, filled in as far as the parts list allows and kept in step with the schematic | ✓ | |
| Failure rates and distributions from free handbooks, from the maker of a part, or from tables you load; every number shows where it comes from | ✓ | |
| Several safety goals or safety functions, each with its target and its own effects | ✓ | |
| Safety mechanisms with their diagnostic coverage, used by any number of failure modes | ✓ | |
| ISO 26262: failure rates per fault class, SPFM, LFM and PMHF against the ASIL | ✓ | |
| IEC 61508: λS, λDD, λDU, SFF, DC, PFH and PFDavg against the SIL, for the hardware fault tolerance you state | ✓ | |
| What weighs most: which failure modes keep the target out of reach, and what a better mechanism would change | ✓ | |
| Click from a row to the part on the sheet and the board; entries whose part has changed since are marked for review | ✓ | |
| Report as a spreadsheet and CSV, per board configuration, with all assumptions and sources | ✓ | |

### 2.11 Assistant

| Feature | State | Package |
|---|---|---|
| Built in, with the model of your choice: Anthropic, any OpenAI-compatible service, or a model on your own computer (tried against a stand-in only, not yet with a live service) | ◐ | `D1` |
| Your own key, stored on your computer; nothing passes through an Electura server (tried on macOS) | ✓ | `D1` |
| Explains a net, reviews the schematic, finds parts, makes changes as proposals you accept (tried against a stand-in only) | ◐ | `D1` |
| The same tools for outside agents over the Model Context Protocol (tried with a scripted client only, not yet with a program of others) | ✓ | `D2` |
| Pins and sizes of a datasheet that stand in pictures only, checked against its text (tried against a stand-in only) | ◐ | `D3` |

### 2.12 Working with others and with other tools

| Feature | State | Package |
|---|---|---|
| Project linked to a GitHub repository: commit, push, pull, branches, history, compare (desktop app; not in the browser build yet, and not yet tried with GitHub itself) | ◐ | `E1` |
| KiCad: whole projects with schematic, boards, rules, net classes and variants, symbols, footprints, drawings on the sheets, in and out | ✓ | `B2` `B5` |
| Eagle: schematic, board, library, in and out (the XML files of Eagle 6 and later; checked against KiCad's import, not yet opened in Eagle or Fusion) | ◐ | `G1` |
| Altium: schematic, board and project in and out, libraries in (checked against KiCad's import and the nets Altium stored in nine public designs; exports not opened in Altium) | ◐ | `G2` |
| EasyEDA, PADS, Allegro, CADSTAR and gEDA designs, in | ○ | `G3` |
| Plugins that add commands, panels and checks, from a file or a repository, each with the permissions you agreed to (not yet used by hand in the desktop app; from a repository tried with local ones only) | ◐ | `X1` |
| Scripts in Python that work on a project without the app | ✓ | `X1` |
| The interface in other languages than English | ○ | `I1` |
| Command line for every feature, for scripts and continuous integration | ◐ | all |

### 2.13 Circuit simulation

What the circuit does before there is a board, from the same schematic.

| Feature | State | Package |
|---|---|---|
| Operating point, with the voltages and currents shown on the sheet | ✓ | `S4` |
| Signals over time, sweeps of a source or a value, and frequency response | ✓ | `S4` |
| Sources, probes and the settings of a run placed on the sheet and kept in the project | ✓ | `S4` |
| SPICE models: simple ones built in for the basic parts, those of a maker loaded from a file | ✓ | `S4` |
| Graphs with cursors, results as CSV, and the circuit as a SPICE netlist for other simulators | ✓ | `S4` |
| Says which parts have no model and what a run leaves out, rather than guessing | ✓ | `S4` |

### 2.14 Help

| Feature | State | Package |
|---|---|---|
| A help window in the app, without internet: search, first steps, how to do each task, all keys | ✓ | `H1` |
| Help about what is in front of you: from a tool, a dialog, or a finding of a check | ✓ | `H1` |
| A short tour from the example to fabrication files | ✓ | `H1` |
| The same pages on the internet, readable without JavaScript, with a search that stays on the page | ✓ | |

### 2.15 Not planned

Electromagnetic field simulation, real-time editing by several people
at once, and an Electura cloud service. They are left out on purpose, so that the parts above get
finished.

---

## 3. System overview

```
 ┌────────────── hosts ───────────────┐
 │  desktop app   browser   CLI   MCP server   assistant            files · network · keys
 └───────┬───────────┬───────┬────────┬────────────┬──────┘
         │           │       │        │            │
         ▼           ▼       ▼        ▼            ▼
 ┌──────────────────────── electura-api ───────────────────────────┐
 │   commands: JSON in, JSON out            jobs: start · step · cancel     │
 └───┬─────────┬────────┬────────┬─────────┬─────────┬────────┬─────┘
     ▼         ▼        ▼        ▼         ▼         ▼        ▼
  library  footprints  formats  place   autoroute   fab      sim        feature crates
     └─────────┴────────┴────────┼─────────┴─────────┴────────┘
                                 ▼
                          electura-core            data model · geometry · checks
```

Three rules keep the parts independent, and with that the work on them:

1. **Feature crates depend on `electura-core` only**, never on each other. What two of them need
   moves into the core. (`electura-library` and `electura-footprints` count as data.)
2. **Everything below the hosts is pure**: no files, no network, no clock, no randomness without a
   given seed. The same input gives the same output on every platform.
3. **Hosts reach features through the command surface only.** The interface has no private path
   to a feature, so whatever a person can do, a script and the assistant can do too.

### Workspace in its final form

```
Electura/
├── crates/
│   ├── electura-core/        model, netlist, ERC, board geometry, zones, DRC, solids, project diff
│   ├── electura-library/     built-in symbols, box-symbol generator
│   ├── electura-footprints/  standard packages, package wizard
│   ├── electura-kicad/       KiCad, all file types
│   ├── electura-step/        STEP models of components: reading as triangles, taking over into ours
│   ├── electura-easyeda/     LCSC / EasyEDA components
│   ├── electura-eagle/       Eagle: schematic, board, library, in and out
│   ├── electura-altium/      Altium: compound file, records, sheets, boards, libraries
│   ├── electura-parts/       LCSC, Mouser, Digi-Key, Octopart: requests, replies, costs; the library of a company
│   ├── electura-route/       interactive routing: push aside, pairs, lengths
│   ├── electura-place/       automatic placement
│   ├── electura-autoroute/   automatic routing
│   ├── electura-fab/         Gerber, drill, pick-and-place, IPC-2581, presets, check, readers
│   ├── electura-sim/         voltage drop, current and heat
│   ├── electura-spice/       circuit simulation
│   ├── electura-fmeda/       failure rates, failure modes, safety metrics, the report as a workbook
│   ├── electura-plot/        sheets on paper: title block, SVG and PDF
│   ├── electura-plugin/      plugins: description, permissions, answers; example plugins; scripts in Python
│   ├── electura-api/         commands and jobs, one module per area
│   ├── electura-wasm/        the command surface for the interface
│   ├── electura-cli/         `electura`
│   ├── electura-mcp/         Model Context Protocol server
│   └── electura-app/         desktop shell: files, network, keys, git
├── ui/                       the interface: plain ES modules and canvas, no build step
└── scripts/
```

### Why the core is WebAssembly inside the UI

The UI needs the netlist and the electrical check after every edit. Compiling the core to
WebAssembly gives one implementation that runs in the desktop app's web view and in a plain
browser alike, with no round trip to a server. The module has no generated
bindings: the page writes a JSON request into its memory and reads a JSON reply
(`crates/electura-wasm`, `ui/src/core.js`). Its one import, `env.el_now`, tells the time, so that a
job can keep to its time slice; the core itself still has no clock. The desktop shell therefore stays small; it only adds
what a web page cannot do.

---

## 4. Data model

Defined in `crates/electura-core/src/model.rs`; the file format is that model as JSON
(`*.electura`).

* **Project** — sheets, the embedded symbols and footprints, per-instance references, the board.
* **Sheet** — parts, wires, labels, blocks, no-connect flags, notes, drawings.
* **Part** — a placed symbol or one unit of a multi-unit symbol; reference, value and free-form
  properties (`footprint`, `mpn`, `manufacturer`, `datasheet`, order numbers `lcsc`, `mouser`,
  `digikey`, the own number of a company `partNumber`, …).
* **Label** — a net label, a global label, or a **sheet port** with a direction.
* **Block** — a sub-sheet drawn as a box on its parent; its pins mirror the ports of its sheet.
* **Symbol** — pins and drawings in schematic units (1 unit = 10 mil), y down.
* **Footprint** — pads and drawings in millimetres, y down. A pad has a shape (`rect`, `round`,
  `oval`, `roundrect`, `polygon`), a kind (`smd`, `through`, `npth`), and optionally its solder
  paste (coverage and windows) and solder mask margin. Drawings carry a layer and a line width.
* **Board** — outline, stackup, design rules, placed components, tracks, vias, zones.
  Components, tracks and vias carry `locked`, so automatic tools know what they may touch.

### Compatibility

New fields are optional and left out of the file when not used, so older files keep opening.
`version` goes up only when an older Electura would misread a file; the core then converts older
files on opening.

### Fields agreed in advance

Several packages add to the model. These names and meanings are settled here so that packages do
not wait for each other. They are all in the model and survive opening and saving; the package named
here gives them their function.

| Field | Meaning | Package |
|---|---|---|
| `Board.cutouts: [polygon]` | holes in the board outline | `A1` |
| `Board.outlineShape`, `Board.cutoutShapes: [shape]`; a shape is `{corners: [{at, fillet}, {at, chamfer}], arcs: [{at, angle}]}` | rounded and cut corners and curved sides of the outline and of the cut-outs, by the place of the corner or side in the list of points. `outline` and `cutouts` keep the sharp corners | `A5` |
| `Track.arcs: [{at, angle}]` | which stretches of a track are arcs: `at` is the place of the stretch in `pts`, the angle is in degrees, clockwise on screen. Left out when there are none | `A6` |
| `DesignRules.teardrops`, `NetClass.teardrops: {off, length, maxLength, width, maxWidth, curved}` | teardrops of all nets, and of a class; length and width are parts of the smaller side of the pad, the largest ones millimetres. The teardrops themselves are not stored | `A6` |
| `DesignRules.cutter` | diameter of the smallest tool that mills cut-outs | `A5` |
| `Board.keepouts: [{id, layers, outline, tracks, vias, copper, components}]` | areas and what is not allowed in them | `A1` |
| `Board.drawings: [{id, layer, width?, …shape}]` | text and lines on the silkscreen and other layers | `A1` |
| `BoardComponent.free: true` | not from the schematic (mounting hole, logo); `board.sync` keeps it | `A1` |
| `Zone.clearance?`, `Zone.priority`, `Zone.thermal: {gap, bridge}`, `Zone.locked` | how a zone is poured | `A1` |
| `Track.auto`, `Via.auto: true` | made by the autorouter, which may replace it; cleared when a person edits it | `C2` |
| `Project.layouts: [{id, board}]` | further layouts of the same schematic; `Project.board` stays the first one | `A4` |
| `Project.configurations: [{id, name, layout?, fitted}]` | `layout` is an id from `layouts`, left out for the first one; `fitted: {source: bool}` holds only what differs from `Part.dnp` | `A4` |
| `Board.name?`, `Board.omitted: [source]` | name of a layout; schematic components it leaves out on purpose | `A4` |
| `DesignRules.pairs: [{name, nets: [p, n], width, gap}]` | differential pairs | `A2` |
| `DesignRules.lengths: [{nets, target?, tolerance}]` | nets to match in length | `A2` |
| `DesignRules.holeClearance`, `DesignRules.silkClearance` | further minimum distances | `A1` |
| `Part.props.power` | what a part dissipates, in watts: `1.2` or `800m`. The value can name the pins the heat goes through, `2,4=1.2`, also several: `1=0.5; 2=0.3` | `S2` |
| `Part.props.rth` | thermal resistance from the chip to those pads or the case beneath (θJB, θJC), in K/W. Not the one to the air | `S2` |
| `Part.props.rair` | thermal resistance from the chip to the air past the board, in K/W: a heat sink with what lies between, or a housing that stands up. Not the θJA of a part soldered to a board, which has the board in it | `S2` |
| `Part.props.current` | current a part draws from its supply net, in amperes. With several supply nets, or for some of the pins, the value names them: `3,7=0.5; 12=0.1`. A minus sign is current put into the net, as a ground pin does | `S1` |
| `Part.props.supply` | voltage a part puts on its pins, in volts, written in the same way: `5` or `1=5` | `S1` |
| `Part.props.height` | how high a part stands above the board, in millimetres: `5.2`. Without it the height follows from the footprint | `A3` |
| `Project.simulation: {sources, probes, models, run}` | what is set up for the simulation of the circuit, see below. Sources and probes are not parts; each holds on to a pin, `path\|part\|pin` | `S4` |
| `Part.props.model` | the model a part is simulated with: the name of one in `simulation.models`, `builtin:<kind>` for a simple one, or `none` to leave it out. Without it the kind of part and its value decide | `S4` |
| `Part.props.modelPins` | which node of that model is which pin: `1=3, 2=2, 3=1`; a part with several alike in it has one such list for each, with `;` between | `S4` |
| `Part.props.modelValues` | values for a simple model: `gain=300`, `position=25`, `closed=1` | `S4` |
| `Project.safety: {standard, goals, mission, mechanisms, parts}` | the FMEDA, see below. `parts` is keyed by `source`, like `fitted` | `S3` |
| `Footprint.foreign`, `Board.foreign`, `BoardComponent.foreign`, `SheetDrawing.foreign`, `Text.foreign: {format: [text]}` | parts of an imported file without a counterpart here, for the way back into that format | `B2` |
| `Footprint.models: [{file, offset, rotate, scale}]` | the 3D models chosen for a footprint: the name of the file, not its contents. An empty list asks for the simple body; left out, the model is the one of the imported file, else the one KiCad names like the footprint | `L2` |
| `Sheet.drawings: [{id, width?, dash, color?, fill, fillColor?, …shape}]`; a shape is a `line` (also closed), `curve`, `rect`, `circle`, `arc`, `box` (text in a frame), `table` or `picture` | drawings on a sheet, the first one at the very back. They mean nothing to the circuit: no net, check or list looks at them | `B5` |
| `Project.pictures: {name: {kind, data}}` | the PNG and JPEG files that the sheets show, in base64, by a name that follows from the contents, so a picture that is used twice is stored once | `B5` |
| `Text.rot`, `align`, `valign`, `bold`, `italic`, `color`, `lineHeight` | how a note is written, when it differs from one drawn in Electura | `B5` |
| `Configuration.foreign: {format: {source: [text]}}` | what an imported file says about a component in one configuration, besides being fitted, for the way back; Electura does not use it | `B5` |
| `Project.meta.repository`, `Project.meta.fab` | linked repository; chosen board house | `E1` `F1` |

The poured copper of a zone is **not** stored in the file: it follows from the rest of the board
and is computed by `board.pour`.

### Layouts and configurations

* A **layout** is a board: outline, layers, rules, placement, copper. A **configuration** is a layout
  plus the choice of what is fitted. A project without configurations has one layout, and `Part.dnp`
  decides what is fitted, as today.
* The schematic, and with it every net and reference, is the same in all of them. Values and part
  numbers do not differ per configuration. What a variant of KiCad says about them is kept in
  `Configuration.foreign` for the way back and named at import.
* **Not fitted** and **left out** are different things. A component that is not fitted keeps its pads
  and tracks and is only missing from the parts list and the pick-and-place file. A component that is
  left out (`Board.omitted`) has no footprint on that layout; `board.sync` does not add it, its pins do
  not count as open connections there, and the lists of every configuration with that layout are
  without it. One that is missing without having been left out is a finding.
* `source` is the key a board component already has (sheet instance and part), so a sheet that is used
  twice can have a part fitted in one use and not in the other.
* `core::config::resolve(project, configuration)` returns the project with the chosen layout as its
  `board` and the fitting applied; `core::config::store` puts a changed layout back in its place.
  Commands take an optional `config`, and `electura-api` resolves it before it calls a feature crate.
  Checks, placement, routing, fabrication and analysis therefore need to know one board only.
* A change to the schematic concerns every layout. `config.sync` brings each in step on its own, and the
  interface shows which ones are behind.
* The commands `config.*` change configurations and layouts; to them the first layout has the id `''`.
* The window shows one configuration at a time, `state.config`, on the sheets and on the board. The
  layout it uses stands in `state.project.board` and the first one in its place (`ui/src/view.js`), so a
  tool or feature works on `state.project.board` and need not know which layout that is. What asks
  the core what is fitted passes `config: state.config`; what concerns the whole project, saving and
  the KiCad project among it, takes `wholeProject()`, which has every layout in its own place.

### Safety data

* `goals: [{id, name, target, …}]`: a safety goal with its ASIL, or a safety function with its SIL, mode
  of operation, element type, architecture (`1oo1`, `1oo2`, `2oo2`, `2oo3`) and common causes.
* `mission`: lifetime, proof test interval and repair times in hours, and the environment and quality of
  parts that the rates from the handbook are looked up for. The parts count method knows environments,
  not a temperature profile.
* `mechanisms: [{id, name, coverage, latentCoverage?}]`: how a failure is noticed or controlled.
* `parts: {source: {class, rate, basis, source, modes: [{name, share, effects}], checked}}`: `rate` in FIT
  (failures in 10⁹ hours), `basis` and `source` where it comes from, and per goal what a failure mode does,
  which mechanism covers it and which reports it, and whether a person has yet to accept that
  (`suggested`). `kind` of an effect has no default: an effect nobody stated is an error or an open point,
  never a safe one. `checked` holds the value, part number and footprint the entry was made for, so that
  a change to the part shows.
* What is calculated is not stored.

### Simulation data

* `sources: [{id, name, at, to?, wave, current?, resistance?, off?}]`: a voltage or current from outside the
  drawing, from the pin `to` (ground when left out) to the pin `at`. `wave` is steady, a sine, a square, a step
  or points of time and value.
* `probes: [{id, name?, at, to?, current?}]`: what a graph shows.
* `models: {name: {file, text}}`: of a maker's file only what the model needs, so that the project stays
  complete without the file.
* `run: {kind, time?, sweep?, frequency?, temperature?, ground?}`: the settings, kept for each kind.
* What is calculated is not stored.

### Board conventions

* Millimetres, x to the right, y down, seen from the top side. Rotations are in degrees,
  clockwise on screen. Copper layer 0 is the top, the last one the bottom.
* A component on the bottom side is mirrored left to right (x negated) before it is rotated;
  `BoardComponent::transform` in the core and `compXf` in `ui/src/board/model.js` are the two
  places that implement this, and they must agree.
* **The schematic owns connectivity.** A pad has the net of the symbol pin with the same number;
  the board never stores pad nets. Tracks, vias and zones carry a net name. A component remembers
  the schematic part it came from (`source`), so renumbering a part keeps its place on the board.
* `board::sync` brings the board in step with the schematic: new components are parked in rows
  below the outline, removed ones leave, footprint changes are followed; placement, tracks and
  locks of everything that stays are kept.
* Copper is described by one shape type for every check: a convex polygon grown by a radius (a
  circle, a capsule, a rounded rectangle). `geom.rs` measures clearances between such shapes,
  `connectivity.rs` groups copper into islands per net and derives the ratsnest, `drc.rs` applies
  the rules.
* A track with arcs is measured as the points of its line (`Track::points`), never more than 0.002 mm beside the
  arc; what can hold an arc takes `Track::path`. Teardrops are pieces of copper of their track.
* A free-form pad (`shape: "polygon"`) is the union of its `polygons`, given in the pad's own frame.
  `geom::convex_pieces` cuts it into convex pieces for the checks; the pieces are one conductor.
* A zone counts as the copper it is poured to: it connects a pad, via or track of its net where
  that copper reaches it, and two pieces of one zone are two islands.

### Connectivity rules

Implemented in `netlist.rs`, mirrored for drawing in `ui/src/geom.js`.

* Wires connect where an end of one lies on another. Crossing wires do not connect, so no
  junction objects are stored; the UI draws a dot wherever three or more connections meet.
* Labels and ports of the same name join nets within a sheet; global labels and power symbols
  join them across the project; a port joins the pin of the same name on each block.
* **Buses**: `D[0..7]` is a vector bus, `I2C{SDA,SCL}` a group. Inside a sheet every member is an
  ordinary named net. Through the hierarchy, a bus port and the bus on the block's pin connect
  member by member, by position, so the two sides may use different names.
* Net names prefer global names, then the label highest in the hierarchy; unnamed nets are called
  after a pin (`Net-(R1-2)`).

### Electrical check

`erc.rs`. Reports unconnected pins, dangling wires and labels, outputs driving each other,
undriven inputs, power nets with nothing that could supply them, duplicate and missing reference
numbers, ports and block pins that do not match, bus width and membership mistakes, and recursive
sheets. Each issue has a stable code, a plain-language message and a location.

The flag *Supplied* (`builtin:Supplied`) marks a net that gets its supply from outside the drawing. It
is a symbol with one power output and no component: it is in no netlist and on no parts list. In a
KiCad schematic it is `power:PWR_FLAG`, and a `PWR_FLAG` from KiCad does the same here.

---

## 5. Command surface

`crates/electura-api` exposes every capability as a named command taking and returning JSON
(`netlist`, `erc`, `board.sync`, `board.drc`, `footprint.generate`, `export.kicadPcb`, …;
`electura call --list` prints them). The interface calls them through WebAssembly, scripts through
the CLI, and they are the assistant's tools: this is what makes the assistant open rather than a
feature welded to one vendor.

Commands are pure: they do not read files or use the network. The host passes file contents and
fetched data in, which keeps the core portable and easy to sandbox. Commands that need data from
the network come in pairs: one makes the request (`parts.search`), one reads the reply
(`parts.read`). A request has no key in it; the host adds that.

### Names

`<area>.<verb>`, camelCase. An area belongs to one package: `route.*` `A2`, `place.*` `C1`,
`autoroute.*` `C2`, `autoboard.*` `C3`, `config.*` `A4`, `design.*` `D1`, `fab.*` `F1`, `solid.*` `A3` `L2`, `index.*` `L2`, `sim.*` `S1` `S2`, `spice.*` `S4`, `fmeda.*` `S3`, `parts.*` `B3`, `team.*` `B4`, `diff.*` `E1`, `plot.*` `B1`, `shape.*` `A5`, `plugin.*` `X1`.
`import.*` and `export.*` are shared; the format goes in the name (`import.eagleBoard`).

### Jobs

Placement, routing and analysis take seconds to minutes. They run as jobs, so that the caller can
show progress and stop at any time:

| Command | Does |
|---|---|
| `job.start {cmd, args}` | checks the arguments, returns `{job}` |
| `job.step {job, budgetMs}` | works for about that long, returns `{done, progress, message, preview?, result?}` |
| `job.cancel {job}` | drops the job; with `keep: true` returns the best result so far |

The interface runs jobs in a web worker with its own copy of the core (`ui/src/jobs.js`), the CLI in
a loop. In the core a job is a `Job` (`electura-core/src/job.rs`); an area of the API lists the jobs
it offers next to its commands. A job
works on the project it was given; the result is a **proposal**.

### Proposals

Whatever changes a design on its own account (placement, routing, the assistant, back annotation)
returns a proposal instead of a changed project: `{title, summary, project, changes: [{id, kind,
text, items}]}`. The interface shows it on the sheet or the board and applies all or some of the
changes as one undo step. One component does this for every feature (`ui/src/proposal/`).
`proposal.between` makes a proposal from two versions of a project; `proposal.apply` carries over the
changes that were accepted.

---

## 6. Interface

`ui/` is plain ES modules, canvas 2D and CSS custom properties for theming; there is no bundler
and no framework.

**One window.** Schematic and Board are two views of one project (`F1`, `F2`), 3D (`F3`) and Analysis are
two ways of looking at the board. Left: what the design contains. Middle: the drawing and its
tools. Right: the properties of what is selected, or the assistant. Bottom: findings of the
checks. Library editors, the component picker and fabrication output open as full-size dialogs
over it and never lose the place you were at.

**Tabs.** Several projects can be open; `state` in `store.js` reads and writes what belongs to the tab in
front, so a feature knows one project and hears `project` when another comes into view. Whoever waits for
a dialog or a reply and then writes, keeps the tab it began with. Each project is kept in the browser's store
by itself, so that an edit writes one project and not all of them.

**Menus.** *File* and *Tools* come from what the features register. On a Mac the page sends the same entries
to the menu bar (`menus.rs`), which answers with the entry that was picked.

**Rules for every feature**

* Nothing opens on its own, except what the user asked for.
* Messages name the thing, say what is wrong and what helps: "R1 pad 2 is 0.12 mm from a track on
  GND; the rule is 0.20 mm."
* Every action has a keyboard shortcut or is one click from the selection, and every action can be
  undone.
* Long work shows progress and can be stopped. The window stays usable meanwhile.
* Both themes, and text contrast of at least 4.5 : 1.

| Module | Role |
|---|---|
| `tabs.js` | the row of open projects |
| `store.js`, `view.js` | the open projects and their state, navigation, selection, undo and redo; which layout is in view |
| `geom.js`, `render.js`, `editor.js` | the schematic: geometry, drawing, tools |
| `drawings.js`, `features/drawings/` | lines, shapes, text boxes, tables, pictures and notes on a sheet; the tool that draws some of them |
| `library.js` | built-in library plus the user's libraries in IndexedDB, search |
| `kicad/` | KiCad's libraries on this computer: index, one symbol, footprint or model at a time, the copy a browser keeps |
| `panels/` | component picker, new component, inspector, sheet tree, nets, check list |
| `board/` | the board: model, drawing, editor, panels, footprint chooser |
| `board/route/` | tools for tracks, pairs and meanders, dragging tracks, the panel Lengths |
| `features/github/` | comparing and merging versions with a drawing of its own, the repository of a project |
| `features/simulation/` | simulation of the circuit: what is set up, the marks on the sheet, the graph |
| `features/configurations/` | configuration picker and table, layouts |
| `features/plugins/` | installing plugins, a worker with limits for each, what they add to the window |
| `libedit/` | symbol and footprint editors on one shared drawing surface |
| `core.js`, `platform.js` | bridge to the core; files and network for desktop and browser |
| `features/<name>/` | each later feature in a folder of its own, registered with the shell |
| `shell.js` | the registry: menus, tools, panels, dialogs, overlays, commands, shortcuts |
| `schematic.js`, `board/index.js`, `files.js` | today's tools, panels and file menu, registered with the shell |
| `jobs.js`, `worker.js`, `proposal/` | running jobs with progress and Stop; showing and applying proposals |

A feature registers its menu items, tools, side panels, layers to draw and command palette entries
with the shell (`ui/src/shell.js`); it does not edit `main.js`, `index.html` or `style.css`. Its
styles are in its own folder. `ui/src/features/README.md` describes the registry, and
`features/_sample/` uses all of it.

---

## 7. How the larger parts work

**Zones** (`electura-core/src/pour.rs`, `A1`). The outline, minus the board edge and every other
net's copper grown by its clearance, minus keep-outs and zones of higher priority; islands that reach
no pad are removed; pads of the net connect by thermal bridges, narrowed where the full width has no
room. The result feeds the DRC, the ratsnest, Gerber output and the analysis, so all four see the
same copper. The polygons are cut and grown on whole nanometres (`clip.rs`), so the result does not
depend on the order of the items. The stretches of a track are cut out as one band, as an arc is many
short ones. `pour` remembers the zones it poured last by their exact input: an edit pours only the
zones it reaches, and undo pours nothing. The rules follow KiCad's, and
`electura-footprints/tests/kicad_zones.rs` compares the copper and the findings with KiCad's own.

**The shape of the board** (`electura-core/src/shape.rs`, `ui/src/board/shape.js`, `A5`). The outline and the
cut-outs keep their sharp corners; beside them stands which corners are round or cut off and which sides are
arcs. So a radius stays when a corner moves, and one that does not fit is limited for as long as it does not.
Where the line runs is worked out in this one place: as lines and arcs (`Ring::path`) for what can hold an
arc — Gerber, STEP, KiCad, Eagle and Altium — and as points that are never more than 0.002 mm beside it
(`shape::outline`, `shape::cutouts`) for everything else. Nothing but `shape.rs` and the importers reads
`Board.outline` as the edge of the board.

* *From a file*, an arc that runs smoothly into the straight lines beside it becomes a round corner, any other
  arc a side; both can be changed. A polygon that an earlier version made of an arc is still known as that arc,
  so that the lines of the KiCad file go back untouched.
* *Cut-outs* are milled: a corner that turns tighter than the tool (`DesignRules.cutter`, 1 mm unless the
  presets of a manufacturer say otherwise) is a finding, with the radius that it needs.
* *The interface* asks the core for every change (`shape.edit`) and for the handles' places (`shape.read`).
  `electura-fab/tests/kicad.rs` compares the plotted edge with KiCad's own plot.

**Renumbering on the board** (`electura-core/src/renumber.rs`, `A1`). Numbers the parts by their place
and gives a proposal, which changes the schematic and the board together. A component that is only on
the board keeps its name.

**Interactive routing** (`electura-route`, `A2`). A session holds the board as it was when it began
(`route.begin`), and every `route.step` says what the board would be like with the pointer at that
point: always worked out anew from what was placed last, so going back with the pointer brings back
what was pushed. First what is in the way is pushed by the clearance of its class, the neighbours of
that in turn; a track or via that cannot give way counts as fixed in the next try; then everything is
gone around; and if that fails too, the step is blocked and names what is in the way. Shapes near the
pointer are found in a grid, each result is checked against the same rules as `board.drc`, and a cap
on the work keeps a step short on any board. What is locked, and what a pad or a locked track holds,
does not move. A pair is led as one wide track along its middle, and each track leaves it for its own
pad or via at the ends. A track is made longer by meanders where there is room, without pushing.
The project changes once, when a track is finished (`route.finish`), which is one undo step.
`route.run` does a whole drawing in one command, for scripts and the assistant, and `route.lengths`
tells how long nets are, vias included. A pushed track keeps `auto`; a dragged or lengthened one
loses it.

**Curved tracks** (`electura-route/src/{curve,round}.rs`, `ui/src/board/route/arcs.js`, `A6`). Ways are looked for
along points, with the arcs as the points the check sees as well. To change a track, its round corners are made
sharp, and what comes out is rounded again: each corner with the radius it had, a new one with the radius that was
asked for, or as much as its sides and the copper around it have room for. A small cut corner that pushing leaves
counts as one corner. Dragging an arc changes its radius. `route.round` does it for tracks that are there, and says
which corners got less. Meanders and pairs are laid with room for their arcs from the start.

**Teardrops** (`electura-core/src/teardrop.rs`, `A6`). They follow from the rules and the tracks, so nothing is
stored and they are right again after each change. One is as wide as asked where the pad is as wide, and as narrow
as its track a given way outside the pad; it follows the bends of the track. Where it would break a distance it is
made smaller, or left out. `copper_items`, the one list of copper, has them in convex pieces right after their
track, so the check, zones, analysis and plots all see them. KiCad gets them as settings of pads and vias and as the
copper it would fill itself.

What the rules say about it: between the two nets of a pair the gap of the pair counts where it is
less than the clearance, and nets that are to be equally long give the warning `length` once they are
routed completely. Not done: lengthening both tracks of a pair together, and keeping a zone in one
piece. A track may cut one, and what was connected through it then shows as open.

**Placement** (`electura-place`). Groups parts by how strongly they are connected and by sheet for a
first arrangement, then improves it by simulated annealing: overlaps are allowed at a rising cost,
what is left of them is cleared up, and after that only moves that keep the rules count. Cost:
connection length, crossings of the ratsnest, distance of decoupling capacitors to their pins, room
for tracks around parts with many pads (more where the board has space), and connectors at the edge.
Locked components are fixed points, and so are those with tracks on their pads. Small boards are
arranged several times and the best result counts. The outcome depends on the project and a seed
only, down to the last digit, in the browser as on the desktop.

**Sheets on paper** (`electura-plot`). Every use of every sheet is a page, made of paths and text in
millimetres; one writer turns pages into SVG, another into PDF. The drawing follows
`ui/src/render.js` in the colours of the light theme, so a change to how a part or a label looks goes
in both. A page is the smallest ISO paper the sheet fits on at its true size, and the sheet is
enlarged there to at most twice its size. The PDF uses the fonts every reader has (Helvetica, Symbol)
and embeds none: a letter they lack prints as `?` and is reported.

**Drawings on a sheet** (`drawing.rs`, `picture.rs`, `B5`). The core says how a text is wrapped, where the lines of
a table run and how an area is hatched; `ui/src/drawings.js` computes the same, so a change goes in both. The order
is KiCad's: pictures at the back, then areas, then lines and text, and the circuit before all of them. On a dark
sheet the interface turns colours that would not be seen there; the project keeps the colour that was chosen.

* **A picture is data from others.** Only PNG and JPEG are taken, by what the file holds and not by its name, up to
  5 MB each, 25 MB in a project, 10,000 points a side and 25 million in all. `picture.read` goes through the file piece by piece and
  gives back only the pieces that make up the picture; the interface and the PDF use nothing that has not passed
  it. There is no way in for SVG or anything else that could run.
* Pictures are stored once, by their contents. Undo shares them instead of copying, and commands that only look at
  the circuit get the project without them.

**Automatic routing** (`electura-autoroute`, `C2`). Searches paths on a layered grid derived from
the rules, with the exact shapes of pads, holes and edges. First every track is laid without
conflict: one that is in the way is taken out, waits for its turn again, and the place in dispute gets
dearer. What is open after that is dealt with in rounds in which tracks may overlap at a rising price,
until none do; where that is not enough, on a grid twice as fine with tracks down to the narrowest the
board allows, which afterwards get back the width there is room for. Copper zones are poured again in
between: a zone of the same net connects, one that a track cuts in two is joined. Then each net is
laid once more where that is shorter. A track goes back when `board.drc` finds a new error in it.
What stays open is searched once more through everything, which gives the list of what is in the way.
The best state so far is kept, so stopping never loses work, and the result does not depend on the
size of the steps. Nets whose new tracks need each other are one change in the proposal. Pairs and
length rules (`A2`) are not looked at: route those by hand first, and it leaves them alone.

**Placement and routing together** (`electura-core/src/cooptimise.rs`, `C3`). The core says what a
placer and a router have to offer (`Places`, `Routes`), and `electura-api` connects the two crates to
it. What waits beside the board is placed, everything is routed, and routed again while that gives
more. Where a connection then stays open, the components around it are moved, one after the other: the
nearest and simplest first, from a quarter of a millimetre up to the distance allowed (2 mm when not
said), or a few together by the placer with other room between them. Every attempt starts from the
best board so far and gets a short look by the router first; the full effort goes to them only when no
short look helped. If nothing does, what was placed is placed again with another seed. A board is
taken only when fewer connections are open on it, `board.drc` finds no error that was not there, and
everything that must stay is as it was: locked items, what a person drew with the components it leads
to (unless allowed), and all that is not a component's place or an automatic track. So the outcome is
never worse than the start. A move and the tracks that need it are one change in the proposal.

**Fabrication** (`electura-fab`, `F1`). One plotter turns the board into layers of flashes, lines
and areas; writers turn those into Gerber X2, Excellon and IPC-D-356. A preset is data, one file per
board house in `presets/`: file names, columns, the limits of each service, and the pages these come
from with the date and what could not be confirmed. The board goes in one archive; parts list and
placement file stand beside it, because every house asks for them separately. The check before export
looks at the copper of the zones itself, without knowing how zones are made. The preview reads the files that were written, with a reader that shares no code with
the writers; the tests compare them with KiCad's through the same reader.

*IPC-2581* (`F2`) is a third writer on the same layers, so it cannot show other copper than Gerber does.
A pad with its hole, its mask and its paste becomes a pad stack; a net's lines and areas one set; blind
vias and milled slots a layer of their own. Parts that are not fitted stay in, with `populate="false"`, a
line in words in the parts list and no count in the quantity. A rotation is applied first and the mirror
after it, as KiCad does since 9.0.8. Its reader takes KiCad's files as well, which is how the tests compare
copper, mask, paste, holes, outline, parts, pins and nets. The text of the standard is not
free, so what elements mean follows public examples; that they are in the right order is checked against
the schema (`files_keep_to_the_schema`, with the path of a copy of your own in `IPC2581_SCHEMA`). The XML reader and writer are the core's (`xml`), shared with Eagle.

**Altium** (`electura-altium`, `G2`). Altium's files are small file systems (Microsoft's compound file)
with lists of properties and binary records in them. `cfb` reads and writes the container, `record` the
records; above them `schematic`, `board`, `library` and `project` know what the records mean, and
`export` writes them. The files are not trusted: every chain is followed for at most as many sectors as
the file has, and counts and lengths have limits; the tests cut files off and change them at random.

* *What is connected* follows the scope of names that the project file sets. Electura joins names in fewer
  ways than Altium, so the import renames where two nets would become one. A channel (`Repeat`) is a
  block for each time the sheet is there. References of such parts come from the board, which knows them.
* *The board* is linked by the unique ids of the parts, else by reference. Its nets take the names of the
  schematic, by where most of their pads are. A board without a schematic gets one made of boxes, because
  in Electura the schematic says what is connected.
* *Judges*, on nine public designs and the files of AltiumSharp's tests (`tests/samples.rs`, which are not
  in the repository): KiCad's own importer for boards and libraries, for sheets the nets that Altium wrote
  on the pads of the board, and for libraries the lists of pins and pads that a script in Altium made. The sources for the formats are named in `src/lib.rs`; none of KiCad's code
  was used.

**3D view** (`electura-core/src/solid.rs`, `ui/src/features/view3d`, `A3`). One shape does for
everything: a flat outline with holes, drawn out along an axis. The same shapes become triangles to look
at, are compared for collisions, and are written to STEP as exact solids with round holes and round corners.

* *The board* comes from the plot that the fabrication files are written from, so the view shows what
  will be made. Each side is cut into areas that do not overlap (mask on laminate, mask on copper, bare
  copper, print) on whole nanometres (`clip.rs`). It is built in a job, `solid.board`.
* *A component* gets its outline and pins from its footprint and its shape from the package family
  (`solid/body.rs`). Its height is the one entered as `Part.props.height`, else what the name of the
  footprint says, else what is usual for the family, else a guess from its size; `basis` says which. Where
  there is a detailed model of it, that takes the place of the body (see below).
* *Collisions* are bodies that share more than 0.02 mm in height and width. A module on pins leaves room
  beneath it, and pins that come through the board are compared with what is mounted on the other side.
* *STEP rather than glTF*, because a board leaves this program in three dimensions to get an enclosure
  around it. That needs solids to measure and to subtract, and glTF has only triangles to look at.
  `electura-api/tests/solid.rs` has KiCad's geometry kernel read the file and compares size and volume.
* *Drawing* is WebGL 2 without a library: one program, and a picture only when something has changed.

**Detailed models** (`electura-step`, `electura-core/src/solid/model.rs`, `ui/src/features/view3d/models.js`,
`L2`). A footprint names its models, and a project keeps that name and never the model: chosen here
(`Footprint.models`), from the KiCad file it came from, or else the one KiCad's library names like the
footprint. `solid.parts` says which files it would like; the host looks for them; the job `solid.models`
makes triangles of them; with their sizes `solid.parts` leaves out the simple bodies, and heights and
collisions are those of the models. What is not there keeps its simple body.

* *Reading STEP* is our own: no library for it is small enough for the page. Entities are found first and
  read when they are needed. A face is cut into strips along its surface, straight from the exact
  geometry, to within 0.01 mm. All 7,256 models of KiCad 10 are read, a typical one in 3 ms and the largest in
  about a second; KiCad's own geometry kernel finds the same volume within 2 % (`tests/kicad.rs`).
  Two of them are known to come out wrong (Würth WE-HCFT-3540, a coil with a fault in its surface).
* *In the STEP file of the board* a model is taken over as it is, with its exact surfaces, once for all
  components that use it. One that is stretched cannot be, and gets its simple body.
* *Not trusted:* size, number of entities, depth of an assembly, uses of a part, and triangles have limits.

**KiCad's libraries** (`electura-kicad/src/index.rs`, `electura-app/src/libraries.rs`, `ui/src/kicad`, `L2`).
They are used where they are and never put in this repository or the installers. The index has names,
descriptions and a few facts of everything in them, made by running over the text once (22,911 symbols and
15,468 footprints in about 2 s); the search runs in the page over that index. A drawing is read when a part is
looked at or placed. When the app starts nothing of this is touched: the index is read at the first search.

* *The desktop app* finds an installed KiCad, or takes a folder the user picks, and reads from it in place.
  The page names a library and a name in it, never a path; what that leads to must be inside the folder,
  also through links. The index is kept with the app's data until the folder changes.
* *Without KiCad* the symbols and footprints can be downloaded from KiCad's own site, after their terms have
  been shown and accepted; models then come one at a time when a board first needs them, if the user wants
  that. The addresses are fixed in the app and not in `hosts.json`, so the page cannot ask for others.
* *A browser* gets the folder from the user and copies symbols and footprints, compressed, into its own
  store. Models are read from the folder until the page is closed; those that were shown are kept. The
  download is offered only by the desktop app, and the browser build says so.
* *Which footprint counts.* One of the project, then the user's own, then ours by that name, then KiCad's. A
  part placed from KiCad's library brings KiCad's.

**Voltage drop** (`electura-sim`, `S1`). One net at a time, for direct current. Its copper (tracks,
pads, poured zones) is united per layer and cut into triangles, small at edges, contacts and bends
and large in open planes; where a gap runs through a triangle, each side of it is a conductor of its
own, so that a coarse mesh never connects what the board keeps apart. Plated holes link the layers.
Sources hold their pads at a voltage, loads draw their current whatever is left. The equations are
solved by conjugate gradients with algebraic multigrid, which takes about as many rounds for a large
plane as for a track. A straight track, a plane between two contacts and a via match their formulas
within 2 %, and half the mesh size changes less than that. The result has the voltage at every
corner of the mesh, what each track and via carries, the findings, and the assumptions; the current
that counts as sensible comes from the curve known from IPC-2221, taken from public calculators and
not from the standard. `Analysis::heat` has the loss of every piece of copper with its place, and
`Network::equations` takes the temperature by place. Results are estimates, and the interface says with
which assumptions.

**Heat** (`electura-sim/src/thermal.rs`, `S2`). The board is cut into square columns, small under tracks
with current and under pads that give heat, large elsewhere, with a node at every copper layer and more
of them in the laminate between. The copper is drawn on a fine raster once, and what two columns pass to
each other follows from the pixels between them, so a slit in a plane conducts along and not across.
Plated holes are links from layer to layer.

* *What gives heat.* The property `power` of the fitted parts, through the pads it names; else through a
  pad much larger than those on other nets and what is on its net; else through all pads. And the loss in
  every net that has a source and a load.
* *Through the housing* (`thermal/housing.rs`). A flat part whose body is drawn in its footprint has a node of
  its own, chip and housing equally warm. From there heat goes through `rth` into its pads, through plastic and
  the gap beneath to the board it covers, through plastic to its other leads, and from its top to the air; the
  board it covers gives nothing to the air. The numbers are those of common materials. Where there is little
  copper this takes up to a third off the rise, next to a large area up to a tenth. Without it: parts on pins,
  higher than 5 mm or without a drawing of their body, and parts whose heat is given for several groups of pins.
* *Past the board.* With the property `rair` a part has a way from the chip through a heat sink or a housing
  that stands up to the air. The program does not guess it. It takes the place of the top of a flat housing.
* *What takes it away.* Both faces: convection by textbook formulas for a plate of the size of the board,
  lying, standing or in moving air, and radiation. Or a number the user enters.
* *Heat and current agree.* The voltages are solved for with the copper as warm as it gets, the
  temperature with the loss that follows, in turn until neither changes. The drop in the result is that of
  the warm copper, next to the cold one.
* *Why it is hot.* One more solution, for one watt at the hottest place, gives the share of every part and
  net in its temperature exactly. Another one, in air of 1 m/s, says what a fan would do.
* *How good it is.* Boards with a formula for an answer match within 5 %: equally warm, a fin, a round pad
  in a plane, through laminate and holes, a track that warms itself. On large boards the squares are too
  coarse for tracks of 0.25 mm, whose own warming comes out up to a tenth too small; the result says so.
  Published boards are compared in `tests/heat.rs` and `tests/measured.rs`, which name the documents and what
  they leave open. Rise of the chip, calculated against published:

  | Package | Boards | Difference | Source |
  |---|---|---|---|
  | SOT-223 | 6 | +1 to +26 %; +10 % or less but for the one without copper beyond the pad | TI SNOS412Q (LM1117) |
  | SOT-223 | 4, kept aside | −24 to +14 % | Fairchild HUFA75307T3ST |
  | SOT-223 | 5, **not met** | +21 to +38 % | TI SNVA036B |
  | SO-8 | 4, kept aside | −20 to +8 % | Fairchild FDS5672 |
  | SOT-23 | 2, kept aside | −3 and −1 % | TI SLVAE85A |
  | WSON with a pad | 2, kept aside | +21 and +2 % | TI SLVAE85A |
  | TO-252 | 12 | −18 to +4 % | ROHM 64AN140E |
  | TO-252 | 5, kept aside | −1 to +34 %; +13 % or less but for the smallest copper | LM1117 |
  | TO-252 | 2, kept aside | +9 %, and **−44 %** on four full planes | TI SLVAE85A |

  *Kept aside* means calculated only when the model was finished. With little copper the result is mostly too
  high, with large areas mostly too low, by up to a quarter; why is not known. Two things were assumed that
  matter: the boards of the LM1117 have thin tracks to their leads, which its datasheet does not describe
  (without them the smallest comes out 38 % too high, the others up to 15 %); and ROHM's part has 1.3 K/W from
  chip to pads, which the note does not give (without it −22 to +3 %, and −21 to +9 % before the housing was
  added, so those boards did not gain by it).

  SNVA036B was at first the only SOT-223 compared, and came out 40 to 80 % too warm. Part of that was the
  missing way through the housing. What is left is a contradiction between documents: for the same areas of
  copper the maker's own datasheet has 40 to 70 % more, of which copper half as thick explains a part, and
  Fairchild agrees with the datasheet. Heat that leaves by the size of the warm area instead of the board was
  tried and dropped: it made ten of ROHM's twelve boards worse. No published board with a heat sink was compared.
* *Not done.* A housing or heat sink whose resistance changes with temperature and moving air, enclosures,
  warming up over time, layers at unequal distances.

**Circuit simulation** (`electura-spice`, `S4`). The netlist of a configuration is written as SPICE text, and
that text is read and calculated. It is also what is exported, so another simulator gets exactly the circuit
that was calculated here.

* *What a part is.* Its property `model`, else the kind its symbol and value show. Resistors, capacitors and
  inductors count as their value. Diodes, transistors, operational amplifiers, comparators, regulators, the
  555 and switches get a typical model of our own, which is of no maker. What is none of these is left
  out and named, with what to do. A connector conducts nothing.
* *Models of makers.* `.model` and `.subckt` with parameters and expressions; of a file only what the chosen
  model needs is kept in the project. Pins are matched by name, by what the comments in the file say, or by
  the order SPICE prescribes; where that leaves a doubt the user is asked. A file is not trusted: its size,
  its number of lines and elements, and how deep circuits and expressions go have limits; the tests cut a
  circuit off and change it at random (`tests/hostile.rs`).
* *Solving.* Equations of the nodes, sparse, by Newton's method with exact derivatives. Where the first try
  finds nothing: with leakage that is taken away in steps, with sources that come up in steps, and with time.
  Over time by the trapezoid rule with steps that follow the error, and short ones at every edge. A circuit
  that oscillates has no settled state; then a run over time begins at the moment the power comes on, and
  says so.
* *How good it is.* RC, RLC, rectifier, amplifier and oscillator match their formulas within 1 %
  (`tests/known.rs`). A set of circuits with the elements and the typical models is calculated by ngspice
  too, settled, over time, at frequencies and from −40 to 150 °C (`tests/ngspice.rs`, which uses the one in
  KiCad): the largest difference is 0.84 %. The 555 of the example blinks at 1.51 Hz, where its formula says 1.52.
* *Not done.* MOS models other than level 1, level 3 and VDMOS (so most chip makers' BSIM models), encrypted
  models, digital parts, transmission lines, cores that saturate, noise, spread of values, and the resistance
  of tracks.

**Functional safety** (`electura-fmeda`, `S3`). Starts from the fitted components of the chosen
configuration. A component gets a class (film resistor, ceramic capacitor, MOSFET, connector, …) from
its symbol, value and footprint, and with it a proposal for failure rate and failure modes. What
nothing is known about stays empty and is a finding; it never counts as zero.

* *What a person decides.* Whether a failure mode violates a safety goal, alone or together with another
  fault, and what a mechanism covers. The program and the assistant may suggest it; it counts when
  someone has accepted it, and the report tells accepted entries from suggested ones. What an outside
  agent enters through the MCP server is always a suggestion.
* *What is calculated.* The rate of a failure mode is the rate of its component times its share, and the
  shares of a component add up to 100 %. For ISO 26262 each is split by its coverage into single-point,
  residual, latent, detected or perceived multiple-point, and safe. From the sums over the safety-related
  components follow `SPFM = 1 − Σ(λSPF + λRF) / Σλ` and `LFM = 1 − Σλlatent / Σ(λ − λSPF − λRF)`; the
  PMHF is the sum of the single-point, residual and latent faults, as if a second fault always followed;
  this is on the safe side. Below it stands an estimate that counts pairs of faults within the lifetime
  instead, which decides nothing. For IEC
  61508 each is split into safe, dangerous detected and dangerous undetected, with `SFF = (ΣλS + ΣλDD) /
  (ΣλS + ΣλDD + ΣλDU)`; failures without any effect are left out of it. PFH and PFDavg follow for the
  stated architecture, with common causes where there is more than one channel. The report shows the
  formula used with every result, and the workbook calculates by itself from the failure rates on.
* *Where rates come from.* Only data that may be passed on is shipped: MIL-HDBK-217F for rates and
  MIL-HDBK-338B for failure modes, both marked for public release. They are from the 1990s and often far
  from today's parts, and the interface says so. Tables from standards that are sold, such as SN 29500
  and IEC 61709, are not included; a user who owns them loads them as a CSV file, which stays on their
  computer and out of the project except for the values used. The same way takes in a manufacturer's
  FMEDA of an integrated circuit.
* *What it is not.* Electura is not a qualified tool and gives no certificate. The analysis covers random
  hardware failures of the components on the schematic, not software, systematic faults or the common
  causes nobody entered.

**Part suppliers and costs** (`electura-parts`, `ui/src/suppliers.js`, `ui/src/features/parts`, `B3`).

* Every supplier is one `Source`: what a person has to know (how to get a key, limits, terms), the
  requests for a search and for a list of numbers, and how its replies and its errors read. All give the
  same `Found`. A source with `closed` is left out everywhere and says why; Octopart is, as Nexar's terms
  forbid use in competing software and Altium, which owns it, makes some.
* `Access` says to which address a source's requests may go and how it wants its key: in the address
  (Mouser) or as a token made from an id and a secret (Digi-Key). The desktop shell (`suppliers.rs`)
  takes the address from there and not from the page, adds the key, and takes it out of whatever comes
  back. The browser build keeps the key in memory and sends through the development server, in the
  body of a request, so that it is in no local address.
* The interface asks each source by itself and keeps to its limit per minute. When a service says how
  long to wait, it is not asked before that.
* A part from a source without symbols gets suggestions from the library, each with its reason
  (`fit.rs`): a symbol made for that part number, or for the kind of part the description names, and
  footprints by package and number of pins. Nothing is chosen beforehand.
* `cost.rs` takes what the configuration fits, one line per part number, and for each line the cheapest
  offer in the preferred currency that is in stock. It rounds up to smallest quantity and multiple, and
  buys more when the next price step makes that cheaper. Totals are per currency; what has no price is
  counted and not taken as free.
* Prices are never in a project file. In memory each has its source and time. A source with
  `keep: false` (Mouser) has its prices left out of the CSV and of the totals in it.

**The library of a company or team** (`electura-parts/src/team`, `ui/src/features/teamlib`, `B4`).

* Four kinds of source give the same `Library`, a list of `Approved` parts: a folder with tables and KiCad's
  drawings, a git repository with such a folder, an SQLite file (with or without KiCad's `.kicad_dbl`), and a
  service in the format of KiCad's HTTP libraries. The core reads what the host hands it; SQLite's file format is
  read by a small reader of our own (`sqlite.rs`), for reading only, so there is no dependency and it also runs
  in a browser. Databases on a server are not read; the way is a web service.
* The desktop shell (`teamlib.rs`) knows where the library is. A folder or file is picked in a dialog of the
  system and an address is agreed to in one; the page cannot name either. Of a repository there is a copy without
  history with the data of the app, which each refresh makes equal to the other side; links in it are not
  followed. Requests to a service go nowhere but below its address, follow no redirect, and get the token from the
  key store; it is taken out of whatever comes back.
* The page keeps the last copy in a database of its own, written in one transaction after everything was read.
  A refresh that fails, or a list of the service that cannot be had, leaves it as it is: what is missing would
  look like parts that were withdrawn. A new source counts only once parts were found in it.
* Approved parts join the search (`setTeam` in `library.js`) and come first among equals. A symbol is taken from
  the library, from ours, or from KiCad's on this computer; when it is nowhere, that is said and nothing stands in.
  They are left out of what the assistant finds, so that a company's list goes to no model service.
* `team.check` holds a design against the library by the own number, else by the manufacturer's. It compares
  only what the library says something about, and whole drawings only where the library brings them. `team.take`
  makes parts what the library says, as a proposal. Nothing changes a design by itself.

**Assistant** (`ui/src/features/assistant`, `D1`). An adapter per protocol, not per vendor: Anthropic
Messages, OpenAI Responses, and OpenAI Chat Completions, which OpenRouter, Ollama, LM Studio and
others speak too. No service is chosen beforehand. The user sees which data goes where before the
first request.

* `tools.json` lists the tools with their descriptions and schemas; most name one command of section 5.
  Five commands were added for them, because a model cannot read or write a whole project file:
  `design.overview`, `design.nets`, `design.parts` and `design.sheet` read a part of it;
  `design.edit` adds, connects, changes and removes by part and pin (`edit.rs`). It places new parts
  itself and refuses an edit that would join nets nobody named.
* The assistant works on a draft. What it changed there becomes one proposal; the project itself
  changes only when the user accepts.
* In the desktop app the requests go through the shell (`keys.rs`). It adds the key, which the page
  never gets back. In the browser build the page sends them itself, so a service that refuses
  requests from web pages, such as OpenAI, works in the desktop app only.
* Conversations are not saved.

**Parts from datasheets** (`ui/src/features/datasheet`, `D3`). The PDF is read on the user's computer
first, and that is enough for most parts; a model is asked only when the user presses the button.

* *Reading.* pdf.js gives the words of a page with their places, and the lines drawn on it. Pin tables
  are found by the lines or, without lines, by the columns; pin drawings by numbers that run along the
  sides of a package with a name next to each; sizes by the letters of the usual tables and by drawings
  whose numbers fit together (outer distance less two pads is the inner one). A table and a drawing of the
  same package are held against each other. Where only the leads are given, the pads are calculated after
  IPC-7351 and say so.
* *A draft of values.* Each value keeps its page and place, who it is from (text, model, both, user) and,
  where there is reason, a doubt in words. The review shows the page with the place next to it. The
  editors of `L1` open only when no doubt is left, and only they save. A part that counts its pins
  clockwise is pointed out, since a usual footprint would be its mirror image.
* *Asking a model.* It uses the service chosen for the assistant. The dialog says which pages go where,
  as text or also as pictures, and nothing else goes along but the names of part and package. The model
  has one tool, a form to fill in; other calls are not looked at. It has to quote the page for every
  value, and the quote is looked up in the text. Where text and model differ, the text stays and gets a
  doubt; only the text or the user can clear one, never a second answer of a model.
* *Limits.* Scanned pages have no text, and some kinds of scan (JPEG 2000, JBIG2) are not drawn either.
  Packages with an odd number of leads on two sides, such as SOT-23, use a standard footprint.

**Outside agents** (`crates/electura-mcp`, `D2`). A server for the Model Context Protocol over standard
input and output, written from the specification without an SDK. It speaks revision 2026-07-28, where
every request stands on its own, and serves clients of earlier revisions that begin with `initialize`.

* Its list of tools is the assistant's `tools.json`, built in, without the tools that search the
  internet. It adds what belongs to a file (`open_project`, `list_changes`, `save_project`,
  `close_project`) and, with `list_commands` and `run_command`, the whole command surface: a command
  that is added to the core is there for agents at once. Whether a command works on the project is read
  from its description, so that has to begin with its arguments: `{project, …} -> …`.
* The file is named by the user when the server is set up, never by the agent. An agent works on a
  *draft*, which every call names, because the protocol allows no memory tied to a connection. A
  proposal from the core goes into the draft at once; the decision of the user is about saving, which
  is a call of its own that the client can ask about. Saving is refused when the file has changed since
  the draft was started, and writes the project the way the app does.
* Calls are carried out one after the other. Jobs report progress and can be stopped, by the client or
  after a given time with the best result so far.

**Versions and GitHub** (`E1`).

* `diff.projects` compares two versions by what changed in the design, not by lines of text, and says so
  in words. `diff.merge` joins two copies with the version both come from. What only one side changed is
  taken over; what both changed, or what cannot go together, is a question and is never decided by
  itself. Without a common version every difference is a question. A suggestion in the safety data stays
  a suggestion.
* The desktop app works on a local clone with the `git` program of the user (`electura-app/src/git/`).
  Git runs programs a repository asks for, so it is not started in a folder before the user has agreed to
  that repository in a dialog of the app.
* A version holds the project file and nothing else. Changing the branch and taking over new versions
  need the project to be in a version first. A file that was changed outside the window is shown before
  it is replaced. The project is merged by `diff.merge`, other files by git; when git cannot, nothing
  changes.
* Only the Push button sends anything: one branch, never with force.
* A token is kept in the system's key store by host and handed to git for that host only, in the
  environment of the one call. It is in no argument, address, message or file. Without a token git
  uses the sign-in the user has set up for it.
* The browser build compares and merges files. GitHub from the browser, through its web interface for
  programs, is still open.

**Other formats** (`G1`, `G2`). A reader and a writer per format, each returning the project plus
notes on everything that could not be carried over. Nothing is dropped silently.

* **What the file states decides.** An Eagle file says what is connected by name; Electura looks at what
  touches. The reader draws the lines as they are, takes out those that touch a foreign net, adds
  labels where a net would fall apart, and then holds the net list it gets against the one in the file.
* **Eagle's modules** become blocks with a sheet, with the names Eagle gives their parts (`AMP1:R3`, or
  `R103` with an offset). On the way out a block becomes a module only when its parts have such names;
  otherwise its sheet is written once for each place it is shown.
* **What Electura does not show** (dimensions, texts on other layers, places of names, the original design
  rules) stays in `foreign` of the footprint, board or component as it was, and goes back unchanged.
* **A file is not trusted.** The XML reader is the crate's own: no entities but the five of XML, no
  document type of the file, limits on size, depth and number of elements; then limits on sheets,
  instances of modules and tracks. Old binary files are recognised and refused with the way out.
* **In the interface** a format is one description in `ui/src/features/formats/`; the menu entries,
  the questions and the list of notes are the same for all.

**Plugins** (`electura-plugin`, `ui/src/features/plugins/`, `electura-app/src/plugins.rs`, `X1`). Decided by the
user: a plugin is WebAssembly, kept apart from the app, and works in the browser build too. It is one file with
its description inside.

* **No runtime of our own.** The web view runs WebAssembly already, so a plugin runs in a web worker of its own,
  in the desktop app as in a browser. wasmtime, wasmer, wasmi and wasm3 were compared. Each would be one more
  dependency, of 64 kB to several megabytes, for the desktop app only, and the browser build would need this way beside it.
* **What it can reach** is one imported function, `electura.host`: commands of a second copy of the core, in the
  plugin's worker. They are pure, so there is no file, network, page or key behind them. The design gets into
  that worker only with the permission to read it.
* **Limits.** Time: the page ends the worker, which works whatever the plugin is doing. Memory:
  `module.rs` writes 256 MB as the maximum into the module before it is compiled, and refuses kinds of memory it cannot
  limit. A plugin that was ended is not started again until the user wants it.
* **What it gives back** is checked by `reply.rs` against the permissions. A panel is a list of controls; text
  goes into the page as text. Files and requests are asked for in the answer, and the host carries them out.
* **A changed design** is tried in the worker's core first, applied and checked, so that one the core
  cannot digest breaks that copy and not the window's. Then it is a proposal like any other.
* **The list of what was agreed to** is kept by the desktop shell, which asks in a dialog the page cannot
  answer, and holds every request and file against that list and not against the plugin. In a browser the
  page is the host; there a plugin has no network at all.
* **From a repository**, git fetches `electura-plugin.json` of one commit, without the larger files. The question
  names commit, version and size. Only after a yes the plugin of that commit is fetched and held against it.
* **Scripts** in Python start `electura serve` and send it commands, one line of JSON each
  (`electura-plugin/python/electura.py`).

---

## 8. Safety and privacy

* The page can reach only hosts on a fixed list, kept in one file (`hosts.json`) and checked
  by the desktop shell and the development server alike. A model service the user adds, and the address
  of a company's library, is confirmed by the user.
* The desktop app writes only to files the user picked, and to the folder of a linked repository, where
  only the project file is its own; other files there change when git takes over a version.
* The server for outside agents reads and writes the one project file the user named, writes it only
  when told to, and contains nothing that reaches the network.
* Keys and tokens are kept in the system's key store by the desktop app. The browser build keeps
  them for the session only. They are never written to a project file or a log.
* Content from outside (datasheets, part data, imported files, a repository) is data. The
  assistant never treats it as instructions, and never changes a design without a proposal. An outside
  agent is told the same with every reply; whether it keeps to it is up to that program.
* A plugin is the code of somebody else. It gets the permissions the user agreed to and no more, an update that
  wants more asks again, and none gets near the key store. One that may read the design and reach a host could send the
  design there; the question before installing says so.
* No usage data is collected.

---

## 9. Licences and outside data

* Electura is Apache-2.0. New dependencies need a compatible licence and a reason.
* No content of the KiCad libraries is in this repository. Tests compare against an installed
  KiCad where there is one.
* pdf.js from Mozilla (Apache-2.0, two unchanged files of 1.9 MB, `features/datasheet/pdfjs`) reads
  PDFs. It is loaded only when a datasheet is opened.
* Datasheets belong to their makers. None is in this repository; the tests make their own PDFs.
* EasyEDA / LCSC part data stays subject to its owner's terms; the app fetches it for the user on
  request and does not ship it. How to treat its licence notice is an open decision (see the
  roadmap).
* Suppliers answer under the user's own key and agreement (read December 2026). DigiKey: for one's own
  purchasing, not for a database or for others. Mouser: its terms could not be read by a program, so the
  strict reading holds, nothing is stored. Nexar: not in competing software, no storing over 24 hours.
  Test replies are made up in the documented form, not copied.

---

## 10. Quality

* **Core:** every rule and every converter has tests. Numbers are checked against a closed-form
  answer or an independent tool, not against the code's own earlier output.
* **Independent judges:** KiCad for its own formats and for the DRC; a Gerber reader that shares no
  code with the writer; textbook cases for the analysis.
* **Interface:** each feature is used by hand in the browser build in both themes before it is
  called done; its logic outside the canvas has tests that run in Node.
* **Speed, on a board of 300 components and 2,000 track segments:** checks finish within 200 ms of
  an edit, drawing stays at 60 frames per second, opening takes less than 2 seconds. `f64::hypot` is slow in
  WebAssembly: code that measures a lot uses `geom::length`.

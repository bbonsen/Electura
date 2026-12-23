# Electura — architecture and roadmap

Electura is an open-source electronics CAD: schematic capture, board layout, checks, fabrication
output and board-level analysis, with an interface that stays out of the way. It runs as a desktop
app on macOS, Windows and Linux, in a browser, and headless from the command line.

This document describes how it is built and where it is going. Section 7 is the roadmap; each
milestone states what is done and what is not.

---

## 1. Principles

| Principle | What it means in practice |
|---|---|
| One core, many faces | The desktop app, the web UI, the CLI and the assistant all drive the same Rust core through the same commands. No capability lives only in the GUI. |
| Open by construction | Plain-text project files, documented commands, importers and exporters for other tools' formats. The assistant talks to any model provider, and any external agent can use the same tool surface. |
| Self-contained projects | A project file embeds the symbols and footprints it uses. Opening it never depends on which libraries are installed. |
| Friendly defaults | Parts get numbered as they are placed. The electrical check runs while you draw and explains itself in plain words. No "power flag" rituals. |
| Rules in one place | One set of design rules feeds the DRC, the interactive router, the autorouter and placement, so what the tools produce passes the check. |
| The schematic is the truth | The board refers to nets by name and to components by reference. Connectivity is never duplicated in the board file. |

---

## 2. Workspace layout

```
Electura/
├── crates/
│   ├── electura-core/      data model, connectivity, ERC, annotation, BOM, netlist export,
│   │                       board geometry, ratsnest, design rule check
│   ├── electura-library/   built-in component library, box-symbol generator
│   ├── electura-footprints/ standard packages generated from their dimensions
│   ├── electura-kicad/     KiCad symbol libraries, schematics, footprints, boards (import and export)
│   ├── electura-easyeda/   LCSC / EasyEDA component import (symbol + footprint), part search
│   ├── electura-api/       the JSON command surface that everything else calls
│   ├── electura-wasm/      the command surface as a WebAssembly module for the UI
│   ├── electura-cli/       `electura` command-line tool
│   └── electura-app/       desktop shell (Tauri): file dialogs, file access, allow-listed HTTP
├── ui/                     the interface: plain ES modules and one canvas, no build step
├── scripts/                build-wasm.sh, dev-server.mjs
└── examples/
```

Later milestones add `electura-route` (placement and routing automation), `electura-fab`
(Gerber, drill, pick-and-place), `electura-sim` (electrical and thermal analysis),
`electura-altium`, `electura-eagle` and `electura-mcp`.

### Why the core is WebAssembly inside the UI

The UI needs the netlist and the electrical check after every edit. Compiling the core to
WebAssembly gives one implementation that runs in the desktop app's web view and in a plain
browser alike, with no round trip to a server. The module has no imports and no generated
bindings: the page writes a JSON request into its memory and reads a JSON reply
(`crates/electura-wasm`, `ui/src/core.js`). The desktop shell therefore stays small; it only adds
what a web page cannot do.

---

## 3. Data model

Defined in `crates/electura-core/src/model.rs`; the file format is that model as JSON
(`*.electura`).

* **Project** — sheets, the embedded symbols and footprints, per-instance references, and
  (from milestone 2) the board.
* **Sheet** — parts, wires, labels, blocks, no-connect flags, notes.
* **Part** — a placed symbol or one unit of a multi-unit symbol; reference, value and free-form
  properties (`footprint`, `lcsc`, `mpn`, …).
* **Wire** — a straight wire or bus segment.
* **Label** — a net label, a global label, or a **sheet port** with a direction.
* **Block** — a sub-sheet drawn as a box on its parent. Its pins mirror the ports of the sheet it
  shows: inputs appear on the left, outputs on the right. Several blocks can show the same sheet;
  each instance then gets its own reference designators.
* **Symbol / Footprint** — library items. Symbols are in schematic units (1 unit = 10 mil),
  footprints in millimetres, both with y pointing down.
* **Board** — outline, stackup, design rules, placed components (with a `locked` flag), tracks,
  vias and zones. Tracks and vias carry `locked` too, so automatic tools know what they may touch.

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
* A zone is, for now, solid copper of its net over its whole outline: it connects what lies in
  it. It is not yet poured around other nets; that comes with the router.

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

---

## 4. Command surface

`crates/electura-api` exposes every capability as a named command taking and returning JSON
(`netlist`, `erc`, `annotate`, `bom`, `symbol.box`, `import.kicadSchematic`, `export.bomCsv`,
`board.sync`, `board.drc`, `footprint.generate`, `export.kicadPcb`, …;
`electura call --list` prints them). The UI calls them through WebAssembly, scripts through the
CLI. They are also the assistant's tools: this is what makes the assistant open rather than a
feature welded to one vendor.

Commands are pure: they do not read files or use the network. The host passes file contents and
fetched data in, which keeps the core portable and easy to sandbox.

---

## 5. Interface

`ui/` is plain ES modules, one canvas and CSS custom properties for theming; there is no bundler
and no framework.

| Module | Role |
|---|---|
| `store.js` | project state, navigation through the hierarchy, selection, undo/redo, references |
| `geom.js` | placement transform, hit geometry, snapping helpers |
| `render.js` | canvas renderer for sheets and symbol previews |
| `editor.js` | view control, tools (select, wire, bus, label, port, place, block, flag, note), shortcuts |
| `library.js` | built-in library plus the user's libraries in IndexedDB, search |
| `panels/` | component picker (library and LCSC search), new-component dialog, inspector, sheet tree, nets, check list |
| `core.js`, `platform.js` | bridge to the core; file and HTTP access for desktop and browser |
| `board/model.js` | board geometry on the UI side: pad positions and nets, boxes, rules per net |
| `board/render.js` | canvas renderer for the board (layers, ratsnest, DRC markers) and footprint previews |
| `board/editor.js` | board view, selection, moving with tracks following, routing, vias, outline and zones |
| `board/board.js` | update from schematic, the running design rule check, footprint assignment |
| `board/panels.js` | layers, components and nets lists, board inspector, footprint chooser, DRC list |

The schematic and the board are two modes of one window (F1 / F2). Each has its own canvas, tools
and selection; they share the project, the undo history and the panels' frames.

---

## 6. Libraries and interoperability

* **Built-in library** — generated in Rust (`electura-library`): passives, discretes, power
  symbols, connectors and common ICs and modules.
* **LCSC / EasyEDA** — search the LCSC catalogue and bring in a part's symbol and footprint
  (`electura-easyeda`). These are unofficial public endpoints and may change; the crate's README
  documents the format.
* **KiCad** — import `.kicad_sym` libraries (the whole official KiCad library can be used),
  import and export `.kicad_sch` schematics, export a netlist that KiCad's PCB editor reads.
* **Your own components** — a pin table becomes a box symbol; the symbol and footprint editors
  of milestone 3 add free drawing.

---

## 7. Roadmap

### Milestone 1 — schematic capture (done)

Schematic editor with hierarchy, sheet ports and buses; live electrical check; annotation;
built-in library; LCSC search and import; KiCad symbol and schematic import, KiCad schematic and
netlist export; BOM (generic and JLCPCB format); CLI; desktop shell.

Not in this milestone: dragging block pins along the block edge, free-form symbol drawing,
PDF/SVG plot of sheets.

State on 2026-12-23: all of the above is implemented. The core, library, KiCad and EasyEDA crates
have automated tests (`npm test`); KiCad export is checked against KiCad's own netlister. The
editor was exercised by hand in the browser build. Still to be exercised by hand in the desktop
build: the file dialogs (open, save, the KiCad imports and exports).

Known gaps to close early in milestone 2: a `PWR_FLAG`-style built-in symbol to mark a net as
supplied; KiCad needs a junction where Electura connects by touch, so an imported "touching but
unconnected" wire is reported as a warning only; De Morgan body styles are dropped on import.

### Milestone 2 — PCB editor

* Board from schematic: footprints per component, ratsnest, forward and back annotation.
* Interactive routing with push-aside, differential pairs, vias, copper zones.
* **Design rule check**: clearances, track widths, via and drill sizes, annular rings, board-edge
  distance, component spacing, unrouted nets; violations listed and marked on the board.
* KiCad `.kicad_pcb` and footprint library import and export.
* 3D view (later in the milestone).

State on 2026-12-23, first part of the milestone:

* **Done.** Board from schematic with update in both directions of the flow that matters now
  (schematic to board; the board never changes the schematic except through the footprint
  chooser). Generated standard footprints with a chooser and suggestions. Placement with
  locking; tracks that end on a moved part follow it. Manual 45° routing with vias and 2, 4 or 6
  copper layers; net classes. Board outline and zone outlines. Ratsnest. Design rule check with
  21 rule codes, running as you work. KiCad `.kicad_pcb` export and import. CLI: `board`, `drc`,
  `export-kicad-pcb`, `import-kicad-pcb`.
* **Checked how.** Automated tests for geometry, connectivity, every DRC rule, board sync, the
  footprint generator and the KiCad board files (`npm test`). The KiCad export is checked against
  KiCad itself where KiCad is installed (ignored tests: its DRC finds every pad connected and
  nothing shorted, its Gerbers have every pad where Electura puts it, a board re-saved by KiCad
  imports the same). The editor was exercised by hand in the browser build with the Blinky
  example; on that board Electura and KiCad's DRC count the same 20 unrouted connections.
* **Not done yet in this milestone.** Push-aside routing and differential pairs; zones poured
  around other nets (a zone counts as solid copper of its net, and is not checked against other
  nets); outline cut-outs and keep-outs; back annotation of reference changes; the 3D view; an
  importer for whole KiCad footprint libraries in the interface (single `.kicad_mod` files and
  the footprints of an imported board work).
* **Footprints.** `electura-footprints` generates packages from their name (KiCad's naming, so
  libraries and files line up): 401 in the catalogue, among them all 59 the built-in symbols
  refer to. Where KiCad is installed, an ignored test compares pad numbers, kinds, positions,
  sizes and holes with KiCad's footprint of the same name: 395 of the 401 are identical, the six
  others are deliberate (one solid ground pad under the ESP32 modules, and three small-package
  cases). For the parametric IC families outside the catalogue, lands can differ from a
  vendor's drawing by up to a few tenths of a millimetre; the chooser tells the user to check
  the datasheet. Silkscreen and courtyards are checked for structure, not against KiCad. No
  KiCad library content is in this repository.
* **Model gaps found on the way,** for milestone 3: no polygon pad shape (tabs such as SOT-89
  become rectangles), no paste or mask data per pad, no stroke width on footprint drawings, no
  keep-outs, and one land that carries two pad numbers (USB type C) passes the DRC only while
  both numbers are on the same net.
* **Known limits.** Component boxes are axis-aligned, so a part turned 45° can raise a false
  component-spacing finding. `board::sync` removes components that are not in the schematic,
  which includes mounting holes and logos of an imported KiCad board. Hole-to-hole and
  hole-to-copper distances are not checked. KiCad's parity check reports net-name differences
  for local labels (`/NAME` there, `NAME` here). Not exercised by hand: the desktop build's file
  dialogs, and KiCad's graphical editor (only `kicad-cli` and its Python module were used).

### Milestone 3 — library editor

* Symbol editor (free drawing, multi-unit symbols) and footprint editor (pads, courtyards,
  silkscreen, package wizards for SOIC, QFP, QFN, BGA, headers).
* Link symbols, footprints and supplier part numbers into components.

### Milestone 4 — placement and routing automation

* **Placement**: minimise total connection length and ratsnest crossings; keep decoupling
  capacitors at their pins; leave fan-out room around parts with many pads, sized from pad count
  and pitch; respect keep-outs and the board outline.
* **Locking**: components, tracks and vias the user locks stay exactly where they are.
* **Autorouter**: routes what is unrouted, and may rip up and re-route its own earlier work and
  nudge unlocked components when that gives a better result; reports what it changed.
* Both use the design rules of milestone 2, so results pass the DRC.

### Milestone 5 — fabrication output

* Gerber (RS-274X with X2 attributes) and Excellon drill files, IPC-D-356 netlist.
* BOM and pick-and-place (centroid) files.
* Presets that produce a ready-to-upload archive in each manufacturer's naming and column
  conventions: **JLCPCB**, **PCBWay**, **Eurocircuits**, and a generic preset that others accept.
* Design-rule presets per manufacturer and service level.

### Milestone 6 — analysis

Runs on the copper geometry, stackup and net currents the board model already carries.

* DC voltage drop and current density in tracks, vias and planes.
* Heat generation from copper losses and from component dissipation; temperature-rise estimate
  across the board.
* Track-width and via current checks against the net classes.

### Milestone 7 — assistant

* Built into the app, **provider-agnostic**: the user chooses the model provider (Anthropic,
  OpenAI-compatible endpoints, local models) and supplies their own key; nothing is routed through
  an Electura service.
* Works through the command surface of section 4. `electura-mcp` exposes the same tools over the
  Model Context Protocol so external agents and editors can drive Electura too.
* **Components from datasheets**: reads a datasheet's pin table and package drawing and drafts
  the symbol and footprint, which the user reviews in the library editor before saving.
* Circuit help: explain a net, review a schematic against the electrical check, propose changes
  as edits the user accepts or rejects.

### Milestone 8 — collaboration and more formats

* **GitHub**: link a project to a repository; commit, push, pull and view history from the app;
  visual diff of schematic and board between revisions. The plain-text format is built for this.
* **Altium** import and export (schematic, board, libraries).
* **Eagle** import and export.
* More part sources (Digi-Key, Mouser, Octopart) for search, stock and pricing.

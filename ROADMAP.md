# Electura — roadmap and work packages

[ARCHITECTURE.md](ARCHITECTURE.md) describes the finished product. This document describes the way
there: what works today, the stages, and the work cut into packages that separate sessions can
build at the same time.

**Contents:** [1 Today](#1-today) · [2 Stages](#2-stages) · [3 What runs side by side](#3-what-runs-side-by-side) ·
[4 Working in parallel](#4-working-in-parallel) · [5 Packages](#5-packages) · [6 Open decisions](#6-open-decisions) · [7 Status](#7-status)

---

## 1. Today

* **Schematic capture** — hierarchy, ports, buses, live electrical check, numbering, 1,235 built-in
  symbols, part search at LCSC, Mouser and Digi-Key, KiCad schematics and symbols, bill of materials
  with costs, command line.
* **Board** — made from the schematic; placement with locking; 45° routing with vias; 2, 4 or 6
  layers; net classes; ratsnest; design rule check with 21 rules; 742 generated footprints; KiCad
  board import and export.
* **Library editors** — draw symbols and footprints, or have a package drawn from its numbers;
  free-form pads, solder paste and mask margin, carried through the checks and KiCad files; a check
  of the footprint against the symbol.

* **Foundation for the packages below** — a registry for menus, tools and panels, jobs that run in
  the background, proposals, all agreed model fields.

Checked by automated tests and, where KiCad is installed, against KiCad itself. Used by hand in the
browser build and, for files and the KiCad dialogs, in the desktop build on macOS. On Windows and Linux
only the automated tests have run.

Known limits, each with the package that removes it:

| Limit today | Package |
|---|---|
| A value or part number that differs per variant in KiCad is kept and goes back, but Electura does not use it; the import names it. See [6](#6-open-decisions) | open |
| On a sheet only lines, rectangles and text boxes can be drawn; circles, arcs, tables and pictures come in from KiCad, and the text of a table cannot be changed | open |
| Text on the board cannot be turned (turned text on a KiCad board is kept for the way back); a logo cannot be made from a picture | open |
| The heat calculation is up to a quarter off for small packages: mostly too warm with hardly any copper at the part (one TO-252 by a third), too cool with large areas; one TO-252 on four full planes came out 44 % too cool | open |
| Symbols of KiCad with a second drawing (De Morgan) show only the first in the search | open |
| A browser cannot download KiCad's libraries, and has to be given their folder again for models it has not shown before | open |
| On macOS, *Quit* in the Dock and logging out end the desktop app without a question: the project is kept, an unsaved drawing in a library editor is not | open |

---

## 2. Stages

Each stage ends with something a user can do from start to finish.

| Stage | A user can … | Packages |
|---|---|---|
| **0 Foundation** | (nothing new; opens the way for parallel work) | `P0` |
| **1 Order a board** | draw their own parts, pour ground planes, and send files to JLCPCB, PCBWay or Eurocircuits | `L1` `A1` `B1` `B2` `F1` |
| **2 Let Electura do the work** | have the board placed and routed, keep what they lock, keep several configurations of one design, and ask the assistant | `A2` `A4` `C1` `C2` `D1` `D2` |
| **3 Know that it works** | see voltage drop and heat, make an FMEDA for a safety application, look at the board in 3D, make parts from datasheets | `A3` `S1` `S2` `S3` `C3` `D3` |
| **4 Work together** | use GitHub from the app, open Eagle and Altium designs, compare suppliers | `E1` `G1` `G2` `B3` |
| **5 The next release** | find help inside the app, simulate the circuit before making a board, and give the board round or bevelled corners | `H1` `S4` `A5` |
| **6 Release 1.0** | rely on what was tried by hand on a real board, and install a signed app that updates itself | `T1` `R1` |
| **7 Level with KiCad** | make dense and fast boards, find nearly any part, extend the app and use it in their own language | `A6` `A7` `A8` `L2` `B4` `F2` `G3` `X1` `I1` |

Stages set the priority, not the order of work: packages of later stages can start as soon as what
they need is there.

---

## 3. What runs side by side

```
        ┌── L1 library editors ───────────────────────────────┐
        │                                                     │
 model ─┤                                                     ├── D3 datasheets
 commit │         ┌── D1 assistant ── D2 MCP server ──────────┘
        │         ├── A1 zones, holes, rules ──┬── A2 push-aside routing
        │         │                            ├── A3 3D view
        │         │                            └── A4 board configurations
        └── P0 ───┼── C1 placement ────────────┐
        founda-   ├── C2 autorouter ───────────┴── C3 both together
        tion      ├── S1 voltage drop ── S2 heat
                  ├── S3 functional safety (FMEDA)
                  ├── F1 fabrication
                  ├── B1 schematic finishing
                  ├── B2 KiCad, complete
                  ├── B3 part sources
                  ├── E1 GitHub
                  ├── H1 help
                  ├── A5 board shape
                  ├── S4 circuit simulation
                  └── G1 Eagle · G2 Altium                     all ──► T1 hands-on ──► R1 release
```

| Wave | Can run at the same time | Starts when |
|---|---|---|
| **0** | `P0`, `L1` | the footprint model is committed on `main` |
| **1** | `A1` `B1` `B2` `B3` `C1` `C2` `D1` `E1` `F1` `G1` `G2` `S1` `S3` | `P0` is merged |
| **2** | `A2` `A3` `A4` (after `A1`) · `D2` (after `D1`) · `D3` (after `L1`, `D1`) · `S2` (after `S1`) · `C3` (after `C1`, `C2`) | what is named is merged |
| **next release** | `H1` `S4` `A5` | now |
| **level with KiCad** | `L2` `B4` `F2` `G3` `X1` · `A6`, then `A7`, then `A8`, as they change the same files · `I1` on its own | now; `A6` when `A5` is merged; `I1` best after `H1` |
| **3** | `T1`, then `R1` | stage 1 at least is merged; `R1` when `T1` is done |

**How many at once.** Thirteen packages can run in wave 1; every result has to be reviewed and merged,
so three or four at a time is a sensible number. Suggested order:

1. `P0` and `L1`
2. `A1`, `F1`, `C1`, `D1` — the shortest way to stages 1 and 2
3. `B1`, `B2`, `C2`, `S1`
4. `A2`, `A4`, `S3`, `A3`, `D2`, `E1`, `C3`
5. the rest

Of stage 7, `L2` and `A6` come first: a small library and tracks without curves are what most boards run into.
`T1` and `R1` do not wait for stage 7.

---

## 4. Working in parallel

### One session, one package, one branch, one worktree

```bash
git worktree add ../Electura-F1 -b f1-fabrication main
```

In a new worktree:

* build the core for the interface once (`sh scripts/build-wasm.sh`); the module is not in git;
* use a port of its own for the browser build, so sessions do not get each other's page:
  `node scripts/dev-server.mjs 5181`. Browser storage is separate per port, too;
* leave the build folder per worktree (3 to 4 GB each). A shared one makes builds wait for each
  other.

### Who may edit what

Every package lists the files it **owns**. Two packages of the same wave never own the same file.
For everything else:

| File | Rule |
|---|---|
| `electura-core/src/model.rs` | `P0` adds all fields agreed in ARCHITECTURE §4. After that: only new optional fields, in a small commit of their own that is merged to `main` first |
| `electura-core/src/{netlist,erc}.rs` | owned by `B1` |
| `electura-core/src/{board,geom,connectivity,drc}.rs` | owned by `A1`; others add functions in files of their own |
| `electura-api/src/lib.rs`, `electura-cli/src/main.rs` | one line that registers your module |
| `ui/src/{main,shell,store,ui,schematic,files,jobs,job-loop,worker,core}.js`, `ui/src/proposal/`, `ui/index.html`, `ui/style.css` | not after `P0`; register with `shell.js` and keep styles in your own folder (`ui/src/features/README.md`) |
| `electura-core/src/{job,proposal}.rs`, `electura-api/src/{job,args}.rs`, `scripts/`, `.github/` | shared: a small commit of its own, merged to `main` first |
| `hosts.json` | your hosts only |
| `Cargo.toml` (workspace), `Cargo.lock` | your crate's line only; on a conflict in the lock file take `main`'s and build again |
| `ARCHITECTURE.md` | the state marks (✓ ◐ ○) of your package, and corrections where you built it differently |
| `ROADMAP.md` | the row of your package in section 7 |
| `README.md` | a line for your feature |

If you need a change in a file another package owns, ask for it there or make it as a small commit
of its own; do not work around it with a copy.

### Contracts between packages

So that a package does not wait for the one it depends on, `P0` puts these in place with a simple
first implementation. Their shape stays; what is behind them gets better.

| Contract | First version (`P0`) | Real one | Used by |
|---|---|---|---|
| `core::pour::pour(&Project) -> Vec<PouredZone>`; a zone's copper as outlines with holes | the zone outline as drawn | `A1`, done | `A2` `A3` `B2` `C2` `F1` `S1` |
| Jobs: `trait Job { step(budget) -> Progress; cancel(keep) }` in `core::job`, commands `job.*` | complete, with a counting example job | – | `C1` `C2` `C3` `S1` `S2` |
| Proposal `{title, summary, project, changes}` and the panel that shows it | complete | – | `A1` `C1` `C2` `C3` `D1` `D3` |
| `shell.register({menu, tools, panels, dialogs, overlays, commands, shortcuts})` | complete; today's features use it | – | every package with an interface |
| `core::config::resolve(&Project, config) -> Result<Project, String>` and `store(original, config, changed) -> Result<Project, String>`; an unknown configuration is an error; the optional argument `config` of every command that reads the board or the parts list | complete, tested with a second layout and a part that is fitted in one configuration only | interface: `A4` | `A4` `C1` `C2` `F1` `S1` `S2` |
| Overlay: `draw(ctx, view)` between the copper and the ratsnest | complete | – | `A3` `C1` `C2` `S1` `S2` |
| `hosts.json`: hosts the app may reach, read by the desktop shell and the development server | today's two hosts | each adds its own | `B3` `D1` `E1` |

### Before merging

1. Rebase on `main`, then all of:

   ```bash
   npm test
   ```

   ```bash
   cargo clippy --workspace --all-targets -- -D warnings
   ```

   and, where KiCad is installed, the tests that compare with it:

   ```bash
   cargo test -p electura-kicad -p electura-footprints -- --include-ignored
   ```

2. For anything visible: use it by hand in the browser build, in both themes, on the example
   project, including undo.
3. Update the documents as listed above.
4. Merge one package at a time, smallest first. The next one rebases.

### Text to start a session with

> Work on package **F1** of Electura. Read `ARCHITECTURE.md`, then sections 4 and 5 of
> `ROADMAP.md`. Make a worktree and a branch for the package from `main`. Edit only files the
> package owns and what section 4 allows. Finish when everything under "Done when" is true, and
> tell me what you could not check.

---

## 5. Packages

Size: **S** a few files, **M** a crate or a feature folder, **L** several of these or hard
algorithms.

### P0 · Foundation — size M

Opens the shared files, so that the other packages do not meet in them. Changes nothing a user sees.

* **Owns** all shared files of section 4, `ui/src/shell.js`, `electura-core/src/{job,pour,config}.rs`,
  `.github/`, `hosts.json`.
* **Builds**
  * `electura-api`: one module per area with its own list of commands; `lib.rs` only collects them.
    The same for the CLI.
  * `ui/src/shell.js` with the registry; menu, tools and panels of today moved onto it. Styles per
    folder, loaded by the feature.
  * All model fields of ARCHITECTURE §4 as optional fields, kept when a file is opened and saved.
  * Jobs, a web worker that runs them, the proposal panel, the first `pour`, `core::config`,
    `hosts.json`.
  * Tests in Node for interface logic (`npm test` runs both), and a CI file with tests and clippy on
    three systems.
* **Done when** the interface behaves as before; the table of contracts exists with a test each; a
  sample feature in its own folder adds a menu item, a panel and a command without touching a shared
  file; opening, saving and the KiCad dialogs have been tried in the desktop build.

### L1 · Library editors — size L

* **Owns** `ui/src/libedit/`, `ui/src/panels/newpart.js`, `ui/src/library.js`,
  `electura-core/src/libcheck.rs`, `electura-footprints/src/wizard.rs`.
* **Builds** a footprint editor (pads of every shape including free-form, holes and slots, paste,
  mask, silkscreen, outline and courtyard; package wizard; start from a standard footprint; KiCad
  files in and out); a symbol editor (pins, lines, shapes, text, several units); a check of the
  footprint against the symbol.
* **Commands** `footprint.check`, `footprint.wizard`, `symbol.check`, `export.kicadFootprint`.
* **Done when** a user can draw a new part with a QFN footprint from its datasheet's numbers, save it
  to their library, place it, and have it on the board with a clean check; a footprint exported to
  KiCad and imported again is the same.

### A1 · Zones, holes and the rest of the rules — size L

* **Owns** `electura-core/src/{pour,board,geom,connectivity,drc}.rs`, `ui/src/board/` except
  `route/`.
* **Builds** poured zones with thermal bridges, priorities and removal of islands; cut-outs, slots
  and keep-outs; mounting holes, logos and text on the board without a schematic part; turned
  component boxes; renumbering on the board that goes back to the schematic as a proposal.
* **Rules** hole to hole, hole to copper, silkscreen on pads, everything in keep-outs, zones against
  other nets.
* **Done when** a two-layer board with ground on both sides checks clean in Electura and in KiCad
  after export; KiCad's fill of the same zone covers the same area within 2 %, thermal bridges
  aside; pouring the speed board of ARCHITECTURE §10 stays within 200 ms per changed zone.

### A2 · Interactive routing — size L · needs `A1`

* **Owns** `electura-route`, `ui/src/board/route/`.
* **Builds** routing that pushes tracks and vias aside, walks around what is locked, drags existing
  tracks; differential pairs; length matching with meanders and a live length readout.
* **Done when** no sequence of routing steps in a randomised test leaves a new clearance error or
  moves something locked; a step takes less than 16 ms on the speed board.

### A3 · 3D view — size M · needs `A1`

* **Owns** `ui/src/features/view3d/`, `electura-core/src/solid.rs`.
* **Builds** the board with copper, mask, silkscreen and holes in WebGL; simple bodies generated from
  each package's dimensions; export as STEP or glTF. No KiCad models are included.
* **Done when** the view matches the board on both sides, turns smoothly, and components that collide
  in height can be seen.

### A4 · Board configurations — size M · needs `A1`

* **Owns** `ui/src/features/configurations/`, `electura-core/src/config.rs` after `P0`; one agreed
  change to `board.sync` in `board.rs`, merged first.
* **Builds** a configuration picker that both the schematic and the board follow; adding a layout,
  empty or as a copy of another; a table of components against configurations; leaving a component
  out of a layout; bringing every layout in step with the schematic; parts not fitted in the chosen
  configuration shown as such on sheet and board; `config.*` commands and `--config` in the CLI.
* **Rules** a component that is left out gives no open connections; one that is missing from a layout
  without having been left out is reported.
* **Done when** the example has two layouts of different size and a third configuration that shares a
  layout but leaves four parts unfitted; each layout checks clean on its own; the two that share a
  layout have the same copper and different parts lists; a part added to the schematic reaches both
  layouts; a project from before this package opens and saves unchanged.

### B1 · Schematic finishing — size M

* **Owns** `ui/src/{editor,render,geom}.js`, `ui/src/panels/{inspector,sidebar}.js`,
  `electura-core/src/{netlist,erc}.rs`, `electura-library`, `electura-plot`.
* **Builds** find across sheets; dragging block pins along the edge; a "supplied" flag symbol;
  "do not fit" in the inspector; sheets as SVG and PDF with a title block.
* **Done when** the example prints to a PDF that looks like the sheet; KiCad reads the new flag as its
  own `PWR_FLAG`.

### B2 · KiCad, complete — size M

* **Owns** `electura-kicad`.
* **Builds** all agreed model fields in both directions (zones, cut-outs, keep-outs, drawings, pairs);
  whole footprint folders; project files with net classes and rules; alternate body styles; KiCad
  10's variants as configurations, and a further layout as a board file of its own.
* **Done when** KiCad's template boards survive import and export with the same findings in KiCad's
  own check.

### B3 · Part sources — size M

* **Owns** `electura-parts`, `ui/src/panels/picker.js`, `ui/src/features/parts/`.
* **Builds** Digi-Key, Mouser and Octopart behind one interface next to LCSC: search, stock, price,
  datasheet link; costs in the bill of materials.
* **Done when** the same search shows results per source, a source without a key says how to get one,
  and tests run on recorded replies.
* **Needs from the user** a key per service, for the live test.

### C1 · Automatic placement — size L

* **Owns** `electura-place`, `ui/src/features/place/`.
* **Builds** placement as described in ARCHITECTURE §7, for the whole board or for a selection; a
  report of length and crossings before and after.
* **Done when** on five boards of different kinds the result has no overlap, keeps every locked part in
  place, puts decoupling capacitors within 3 mm of their pins where there is room, and has shorter
  connections and fewer crossings than the parked arrangement; the same seed gives the same result.

### C2 · Automatic routing — size L

* **Owns** `electura-autoroute`, `ui/src/features/autoroute/`.
* **Builds** routing of all open connections, of one net or of a selection; taking out and redoing its
  own earlier tracks (`auto`); a list of what stayed open and what is in the way.
* **Done when** the example and four test boards are routed completely with no new error in
  `board.drc` and in KiCad's check; tracks drawn by hand or locked are the same before and after;
  stopping halfway keeps what is finished.

### C3 · Placement and routing together — size M · needs `C1` `C2`

* **Owns** `electura-core/src/cooptimise.rs`, `ui/src/features/autoboard/`. The core defines what a
  placer and a router offer; `electura-api` connects the two crates.
* **Builds** small moves of unlocked components where a route fails; one action from a parked board to
  a routed one.
* **Done when** at least one test board that `C2` cannot complete is completed this way.

### D1 · Assistant — size L

* **Owns** `ui/src/features/assistant/`, `electura-app/src/keys.rs`.
* **Builds** the panel; adapters for Anthropic, OpenAI-compatible services and local models; the
  commands as tools; changes as proposals; keys in the system's key store; a statement of what is
  sent where, before the first request.
* **Done when** the same conversation works with a cloud model and a local one; a request such as "add a
  power LED to the 5 V net" ends in a proposal that can be accepted and undone; tests run against a
  recorded provider.
* **Needs from the user** a key for one provider, entered by the user in the app.

### D2 · MCP server — size S · needs `D1`'s list of tools

* **Owns** `electura-mcp`.
* **Builds** a server over standard input and output that opens a project file the user names, offers the
  commands as tools and saves only when told to.
* **Done when** an outside agent can open the example, find an error, fix it and save.

### D3 · Parts from datasheets — size M · needs `L1` `D1`

* **Owns** `ui/src/features/datasheet/`.
* **Builds** reading a PDF's pin table and package drawing into a pin list and wizard values, shown next
  to the page they came from; the user corrects and saves in the editors of `L1`.
* **Done when** for ten datasheets of common parts the pin tables are right after review, every value
  shows where it came from, and doubtful ones are marked.

### E1 · GitHub and comparing versions — size L

* **Owns** `electura-core/src/diff.rs`, `electura-app/src/git.rs`, `ui/src/features/github/`.
* **Builds** linking a project to a repository; commit, push, pull, history, branches; comparing two
  versions on the sheet and the board; choosing per change when both sides changed the project.
* **Done when** two copies of a project can be changed, merged and compared without opening a text
  editor; nothing is pushed without the user pressing the button.
* **Needs from the user** a sign-in and a test repository.

### F1 · Fabrication files — size L

* **Owns** `electura-fab`, `electura-core/src/bom.rs`, `ui/src/features/fab/`.
* **Builds** Gerber X2, Excellon, IPC-D-356, pick-and-place; presets for JLCPCB, PCBWay, Eurocircuits and
  generic, each with its rules; one archive; a preview that reads the written files; a check before
  export (open connections, errors, parts without an order number); export of one configuration or of
  all, with the name of the configuration in the file names.
* **Done when** the files of three boards, one with four layers, show the same copper as KiCad's plots
  of the same boards, compared with a reader that shares no code with the writer, and the archives
  pass the online viewers of the three manufacturers.
* **Needs from the user** uploading the archives to the manufacturers' sites.

### G1 · Eagle — size M

* **Owns** `electura-eagle`.
* **Builds** import, then export, of schematic, board and library (the XML format).
* **Done when** freely licensed sample designs import with the net list Eagle's file states, and
  export and import again give the same project.

### G2 · Altium — size L

* **Owns** `electura-altium`.
* **Builds** import of schematic, board and libraries (binary files with records); then export.
* **Done when** freely licensed sample designs import with the same nets and pad positions as KiCad's
  importer finds; export opens in Altium.
* **Needs from the user** someone with Altium to open the exported files.

### S1 · Voltage drop and current — size L

* **Owns** `electura-sim` (except `thermal.rs`), `ui/src/features/analysis/`.
* **Builds** the copper mesh, the solver, sources and loads on a net, the colour map, findings in words.
* **Done when** a straight track, a plane between two contacts and a via match their formulas within
  2 %; the speed board solves in less than 5 s.

### S2 · Heat — size M · needs `S1`

* **Owns** `electura-sim/src/thermal.rs`, its panel in the analysis feature.
* **Builds** temperature from copper losses and components; copper resistance that follows temperature.
* **Done when** cases with a known answer match within 5 %, a published measurement within 20 %, and the
  assumptions are shown with every result.

### S3 · Functional safety: FMEDA — size L

* **Owns** `electura-fmeda`, `ui/src/features/fmeda/`; the field `Project.safety` in a small commit of
  its own first.
* **Builds** the FMEDA of ARCHITECTURE §2.10 and §7 as a full-size table over the parts list: component
  classes with proposed rates and failure modes; safety goals, mission and mechanisms; effects per goal;
  the metrics of ISO 26262 and IEC 61508 with a verdict against the target; the largest contributors;
  loading rate tables and a manufacturer's failure modes from CSV; the report as XLSX and CSV.
* **Commands** `fmeda.draft` (from the parts list), `fmeda.calculate`, `fmeda.check`, `fmeda.report`,
  `import.failureRates`, and for the interface `fmeda.judge`, `fmeda.confirm`, `fmeda.classes`; `electura fmeda` in the CLI, which fails when a target is missed.
* **Rules** a fitted component without a rate, shares that do not add up to 100 %, a failure mode nobody
  has judged, a mechanism that is used but has no coverage, an entry whose part has changed, an entry
  whose part is gone. As long as one of these is open, the result is called incomplete, whatever the
  numbers say.
* **Done when** a published worked example for each of the two standards gives the published numbers; the
  example project has an FMEDA with two safety goals that reaches one target and misses the other, and
  names the failure modes responsible; changing, removing or not fitting a part shows at once in the
  table and in the numbers; the spreadsheet recalculates to the same values in a spreadsheet program.
* **Needs from the user** the text of the standards that count (ISO 26262-5 and -10, IEC 61508-2 and -6),
  or someone who has them, to confirm formulas and limits; if possible one finished FMEDA to compare
  with.

### A5 · Board shape: fillets, chamfers, arcs — size M

* **Owns** the outline and cut-out tools in `ui/src/board/`, a new `shape.rs` in `electura-core`; fields for
  corners and arcs of `Board.outline` and `Board.cutouts` in a small commit of its own first. Files without
  them stay as they are.
* **Builds** a fillet (radius) or chamfer (length) on one corner, on a selection or on all, which stays
  editable after the shape changes; arcs as sides; round cut-outs next to the mounting holes there are; the
  same in the panel by typing numbers and in the view by dragging.
* **Rules** a radius that does not fit between two corners is limited and the panel says so; an inner corner
  of a cut-out sharper than the milling tool of the board house gives a finding with the smallest radius.
* **Done when** the check, zones, routing, 3D view and STEP follow the curve within 0.01 mm; Gerber and KiCad
  get true arcs, and KiCad's own plot of the board agrees; the outline of a KiCad or Eagle board with arcs
  comes in and goes out as arcs; every change is one undo.

### S4 · Circuit simulation — size L

* **Owns** a new crate `electura-spice`, `ui/src/features/simulation/`; fields for sources, probes, models
  and the settings of a run in a small commit of its own first.
* **Builds** the circuit from the netlist of a configuration; operating point, sweep, signals over time
  and frequency response; resistors, capacitors, inductors, sources, diodes, bipolar and MOS transistors,
  switches and a simple operational amplifier; reading `.model` and `.subckt` from a maker's file and
  matching its pins with those of the symbol; graphs with cursors; voltages on the sheet; CSV; the
  netlist for other simulators.
* **Commands** `spice.check`, `spice.run` (a job that can be stopped), `spice.netlist`, `spice.readModel`;
  `electura spice` in the CLI. The names `sim.*` stay with the voltage drop.
* **Rules** a part without a model is named, never left out in silence; a run that finds no solution says
  where it got stuck; models of makers are loaded by the user and not shipped, as their terms differ.
* **Done when** circuits with a known answer (RC, RLC, rectifier, amplifier stage, oscillator) match their
  formulas within 1 %; a set of circuits agrees with ngspice within 1 %; the 555 example blinks at the
  frequency its note states; a part without a model and a circuit without ground give a finding that says
  what to do.
* **Decided** a solver of our own and not ngspice built in, as it has to run in the browser build and in the
  same core. ngspice is the judge in the tests.

### H1 · Help — size M

* **Owns** `ui/src/features/help/`, `docs/help/`.
* **Builds** pages in plain text files, shown in the app and on GitHub from the same source; search; a Help
  menu and `?`; links from tools, dialogs and findings to their page; first steps with the example; a
  list of keys made from the registry, so that it cannot be out of date; the version of the app.
* **Done when** every menu entry, tool and check finding leads to a page, and a test fails when a new one
  has none; it works without internet; someone who has never seen Electura gets from the example to
  fabrication files with it. This is also the user's guide that `R1` asks for.

### A6 · Curved tracks and teardrops — size M · needs `A5`

* **Owns** `electura-route` and `ui/src/board/route/` for the time of the package; a new `teardrop.rs` in
  `electura-core`; a field for arcs in `Track` in a small commit of its own first.
* **Builds** tracks with arcs: drawn while routing, or made from the corners of existing tracks with a radius;
  dragging and pushing aside that keep them; meanders with round corners; teardrops where a track meets a pad
  or a via, per net class, made again after every change.
* **Done when** the check, zones, automatic routing, voltage drop, 3D view and Gerber follow the curve within
  0.01 mm; the randomised test of `A2` passes with arcs; arcs and teardrops of a KiCad board come in and go
  out as such.

### A7 · More layers, blind, buried and micro vias — size L · needs `A6`

* **Owns** the layer stack in `electura-core` and its dialog; the via part of `electura-route` and
  `electura-autoroute`.
* **Builds** up to 32 copper layers; a stack with the thickness and material of every layer; vias from any
  layer to any other, and micro vias, each kind with its own sizes and only between the layers the board house
  can drill; a drill file per pair of layers. `Via.from` and `Via.to` exist already.
* **Rules** a via between layers the stack does not allow; a micro via that crosses more than it may; stacked
  and staggered vias that are too close.
* **Done when** an eight-layer board with blind and buried vias is routed by hand and automatically, checks
  clean here and in KiCad, and its drill files match KiCad's; the check after an edit stays within the time of
  ARCHITECTURE §10 on a board with 16 layers.

### A8 · Rules of your own — size M · needs `A7`

* **Owns** a new `rules.rs` in `electura-core`, `ui/src/features/rules/`.
* **Builds** rules with a condition (net, class, layer, component, area) and a limit, made in a table with
  words, not in a language one has to learn; clearance between two classes; longest track, difference in length
  within a group, also as a delay in picoseconds from the layer stack; an explanation of which rule applies
  between two things.
* **Done when** routing by hand, automatic routing, zones and the check all follow the same rule; rules of a
  KiCad board that have a counterpart come in and go out, and the others are named and kept.

### L2 · A large library and detailed 3D models — size L

* **Owns** `electura-library`, `electura-footprints`, `ui/src/library.js`, and the model part of
  `ui/src/features/view3d/`.
* **Builds** KiCad's libraries in one step, from an installed KiCad or downloaded after the user says so, kept
  on the user's computer and searched together with the built-in ones; more symbols and footprints of our own
  for what is used most; STEP models of components, from a file or from KiCad's folder, in the 3D view and in
  the STEP export.
* **Rules** libraries of others are not put in this repository or in the installers; their terms are shown
  before the download. A project carries the symbols and footprints it uses, as now; for a model it keeps the
  name, and a simple body stands in where the file is missing.
* **Done when** search over 20,000 symbols answers within 100 ms; a part from KiCad's library goes from search to
  the board with its footprint and 3D model; the app starts as fast as without them.

### B4 · A library for a company or team — size M

* **Owns** a source of its own in `electura-parts`, `ui/src/features/teamlib/`.
* **Builds** approved parts from a shared folder, a git repository, a database or a web service, with own part
  numbers and fields; a mark on parts in a design that are not in it or have changed since.
* **Done when** two computers use the same library and see a change after a refresh; without a connection the last
  copy works; a library in the format of KiCad's web service can be read.

### B5 · Drawings on a sheet — size M

* **Owns** `drawing.rs` and `picture.rs` in `electura-core`, `ui/src/drawings.js`, `ui/src/features/drawings/`.
* **Builds** lines, shapes, text boxes, tables and pictures on a sheet: in from KiCad and back, on screen and paper,
  in the comparison of versions; a tool for lines, rectangles and text boxes.
* **Done when** a sheet with every kind of drawing looks as KiCad plots it and goes back with the same drawings; nets
  and checks do not notice them.

### F2 · ODB++ and IPC-2581 — size M

* **Owns** two new modules in `electura-fab`.
* **Builds** export of a board configuration in both formats, next to Gerber, with the layer stack, nets,
  components and parts list; the preview reads them back. IPC-2581 comes first.
* **Done when** both files of three boards show the same copper, holes and components as KiCad's export of the same
  boards, and a viewer that is not ours opens them.
* **Decide first** whether the terms of the ODB++ specification allow it in an open-source program.

### G3 · More programs to import from — size L

* **Owns** a new crate per format.
* **Builds** import of schematic and board, each format complete before the next: EasyEDA (Standard and Pro),
  PADS, Allegro, CADSTAR, gEDA/Lepton. What could not be carried over is listed, as with Eagle and Altium.
  Until then the way is through KiCad, and the File menu says so.
* **Done when**, per format, freely licensed sample designs come in with the same nets and pad positions as KiCad's
  importer finds.

### X1 · Plugins and scripts — size L

* **Owns** a new crate `electura-plugin`, `ui/src/features/plugins/`.
* **Builds** plugins that add commands, menu entries, panels and checks through the registry and the commands the app
  itself uses; scripts in Python that work on a project file through the same commands; a changed design as a
  proposal; installing from a file or a git address, switching off and removing.
* **Rules** a plugin says beforehand what it may do (read, change, network, files) and gets nothing more; a
  plugin that fails does not take the app or the project with it.
* **Done when** three examples work on three systems: a check of one's own, a parts list in another format, and a
  generator that places components; a script does the same without the app.

### I1 · Languages — size M

* **Owns** `ui/src/i18n/`; touches the text in every interface file, so nothing else that changes the interface
  runs at the same time.
* **Builds** the texts of the interface, findings and help apart from the code, one file per language that people can
  translate without programming; the language of the system at the start, and a choice in the app. Findings have a
  stable code already; their text is made from it. Files, the command line and its codes stay in English.
* **Done when** one language besides English is complete and read by a native speaker; a test fails on a text that
  cannot be translated, and lists what a language lacks; long words do not break the layout.

### T1 · Hands-on round — size M · needs stage 1

Tests show that the parts work; this shows that a person can make a board with them.

* **Owns** no code of its own. A small fault is fixed in the package it belongs to; a larger one goes on
  the roadmap.
* **Does**, in the desktop app and by hand:
  * One real board from an empty project to fabrication files: schematic, own part, placement, routing,
    zones, checks, configurations, 3D view, parts list. Every place where one gets stuck is written down.
  * Its files uploaded to the viewers of JLCPCB, PCBWay and Eurocircuits, and preferably the board ordered,
    assembled and measured, also against the calculated voltage drop.
  * Opening, saving, exporting and the folder dialogs on macOS, Windows and Linux.
  * The assistant with a live service and with a local model; the MCP server with a real client program.
  * Mouser and Digi-Key with real keys; commit, push and pull with GitHub itself.
  * Exported Eagle and Altium files, opened in those programs.
  * The STEP file in a mechanical CAD program; a large project, for speed.
  * The FMEDA: formulas and limits against the text of the standards, and a finished FMEDA to compare.
* **Done when** the board has gone through all three viewers without errors, no fault that loses work or
  gives a wrong board is open, and section 7 says for every package what was tried and what was not.
* **Needs from the user** a board worth making, an account at the board houses and the cost of an order, a
  key for an AI service, entered by the user, and someone with access to ISO 26262 and IEC 61508.

### R1 · Release — size M · needs `T1`

* **Owns** `.github/`, `electura-app/tauri.conf.json`, `docs/`.
* **Builds** installers for three systems, updates, a guide for users, example projects, a contributor's
  guide.
* **Done when** someone who has never seen Electura installs it, follows the guide and gets
  fabrication files.
* **Needs from the user** the signing accounts of Apple and Microsoft.

---

## 6. Open decisions

| Decision | Needed for |
|---|---|
| How to treat the licence notice on EasyEDA / LCSC part data | `B3`, `R1` |
| Whether to ask Nexar for leave to use Octopart, and Mouser and DigiKey to confirm the use of their data in Electura | `B3`, `R1` |
| Whether a configuration may also change a component's value or part number (now: no) | `A4` |
| Which safety standard comes first, ISO 26262 or IEC 61508, and whether others follow, such as ISO 13849 for machines | `S3` |
| Which board the hands-on round makes, and whether it is ordered | `T1` |
| Signing accounts for macOS and Windows | `R1` |
| Whether the terms of the ODB++ specification allow it in an open-source program | `F2` |
| Which language comes first besides English, and who reads it over | `I1` |

---

## 7. Status

| Package | State | Branch |
|---|---|---|
| `L1` Library editors, with the footprint model | done, on `main` | `footprint-editor` |
| `P0` Foundation | done, on `main` | `claude/p0-foundation-f37ee6` |
| `A1` Zones, holes and the rest of the rules | done, on `main` | `claude/a1-zones-5d13c1` |
| `F1` Fabrication files | done, on `main`; not yet uploaded to the three online viewers, nor saved from the desktop app by hand | `claude/f1-fabrication-42c9fe` |
| `C1` Automatic placement | done, on `main` | `claude/c1-placement-51872c` |
| `D1` Assistant | done, on `main`; tried against a stand-in provider only, a live service and a real local model still to try | `claude/d1-assistant-c2ef4d` |
| `S1` Voltage drop and current | done, on `main`; not yet tried in the desktop app, nor compared with a measurement or another simulator | `claude/s1-voltage-drop-3505bc` |
| `C2` Automatic routing | done, on `main`; the test board with fine-pitch parts keeps one connection open on two layers without a ground plane; a second run closes it, with tracks down to the board minimum | `claude/c2-autoroute-fa8b5d` |
| `S2` Heat | done, on `main`; not yet tried in the desktop app. Small packages: flat parts also give heat through their housing; SOT-223, SO-8, SOT-23 and WSON come out within about 25 % of published boards, except for one report that other measurements contradict (§ Heat in ARCHITECTURE) | `claude/s2-heat-7adf81`, `claude/s2-small-packages` |
| `B1` Schematic finishing | done, on `main` | `claude/b1-schematic-32e04b` |
| `B2` KiCad, complete | done, on `main`; the folder dialog of the desktop app not yet used by hand | `claude/b2-kicad-b034f4` |
| `S3` Functional safety: FMEDA | done; formulas and limits compared with public descriptions only, not with the text of the standards; no published example with numbers was found for IEC 61508, so that part is worked out by hand in the tests | `main` |
| `A4` Board configurations | done, on `main`; not yet used in the desktop app | `claude/a4-configurations-c1e624` |
| `A3` 3D view | done, on `main`; not yet tried in the desktop app, nor the STEP file in a mechanical program (KiCad reads it) | `claude/a3-view3d-b1ad08` |
| `A2` Interactive routing | done, on `main`; not yet tried in the desktop app | `claude/a2-routing-2a738a` |
| `D2` MCP server | done, on `main`; tried with a scripted client only, a program of others still to try | `claude/d2-mcp-5bd1e5` |
| `C3` Placement and routing together | done, on `main`; completes two boards that `C2` leaves open however often it runs: the fine-pitch one with its tracks at full width (minimum width = track width), and the amplifier on one copper layer. Not yet tried in the desktop app | `claude/c3-autoboard-f3632a` |
| `E1` GitHub and comparing versions | done, on `main`; tried with local repositories and a local server that asks for a token, not with GitHub itself nor by hand in the desktop app; the browser build compares and merges files but has no repository | `claude/e1-github-098ae8` |
| `D3` Parts from datasheets | done, on `main`; compared with ten datasheets by hand; a live model and the desktop app still to try | `claude/d3-datasheets-53709f` |
| `B3` Part sources | done, on `main`; Mouser and Digi-Key tried against stand-ins in the browser build only, a real key and the desktop app still to try; Mouser's terms still to be read by a person; Octopart is built and tested on made-up replies but switched off, as Nexar's terms exclude competing software | `claude/b3-parts-ad2172` |
| `G1` Eagle | done, on `main`; seven public designs come in with the nets their files state and the pad places KiCad's import finds, and go out and in again unchanged; not yet opened in Eagle or Fusion, nor used in the desktop app | `claude/g1-eagle-42c5c1` |
| `G2` Altium | done, on `main`: import and export, with entries in the File menu; nine public designs come in with the nets Altium stored on their boards and the pads KiCad's import finds, and the libraries with the pins and pads Altium itself lists. Open: someone with Altium to open an exported file, which nobody has done; not used in the desktop app | `claude/g2-altium-d38dd8` |
| `H1` Help | done, on `main`: 20 pages in `docs/help/`, shown in the app and on GitHub; a test fails when a menu entry, tool, panel, dialog, command or finding has no page. Written from the browser build; the Help menu in the menu bar of a Mac and the window *Versions and GitHub* (desktop app only) not yet tried by hand | `claude/h1-help-665af4` |
| `A5` Board shape | done, on `main`; used by hand in the browser build; the desktop app, and Eagle and Altium themselves, still to try | `claude/a5-board-shape-914324` |
| `S4` Circuit simulation | done, on `main`; within 0.84 % of ngspice on its test circuits; models of makers were tried with files made for the tests only, as no maker's file may be in the repository; not yet used in the desktop app | `claude/s4-simulation-dc9ee7` |
| `A6` Curved tracks and teardrops | done, on `main`; used by hand in the browser build; KiCad reads the teardrops without a finding. Eagle and Altium get no teardrops, and the notes say so. Not yet tried in the desktop app, nor in Eagle and Altium themselves | `claude/a6-curved-tracks-fe49e4` |
| `R1` Release | preview 0.1.0 before `T1`, at the user's wish: unsigned installers for three systems, made by `.github/workflows/release.yml`; 0.2.0 is the first regular release, also unsigned and before `T1`, at the user's wish. Open: signing, updates, opening a file with a double click, a guide for contributors (the one for users is `docs/help/`) | `main` |
| `L2` A large library and detailed 3D models | done, on `main`; the download of release 10.0.8 was tried with the app's own code; the desktop app is not yet used by hand | `claude/l2-library-c11808` |
| `F2` ODB++ and IPC-2581 | IPC-2581 done, on `main`: the same copper, holes, parts and nets as KiCad's export on seven boards; valid by the schema of revision C; not yet opened in a viewer that is not ours. ODB++ open, until its terms are decided | `claude/f2-ipc2581` |
| `B4` A library for a company or team | done, on `main`: folder, git repository, SQLite database and a service in KiCad's format, two profiles over one folder are tried in the tests, and a stand-in service by hand in the browser build; no real service, and the desktop app not yet used by hand; databases on a server only by way of a web service | `claude/b4-teamlib` |
| `B5` Drawings on a sheet | done, on `main`; every kind of drawing goes in and out of KiCad 10 and looks the same in both, apart from fonts and the usual colour; used by hand in the browser build in both themes; the desktop app still to try | `claude/b5-sheet-drawings` |
| `X1` Plugins and scripts | done, on `main`; used by hand in the browser build; the desktop app, an address on the internet, and Windows and Linux still to try by hand | `claude/x1-plugins` |
| all others | open | – |

# Electura

An open-source electronics CAD with a clean, quiet interface. Electura runs as a desktop app
(Tauri) and in a browser, with one Rust core behind both.

**Status: milestone 1, schematic capture.** The PCB editor, design rule check, autorouter,
fabrication output, board analysis and the assistant are planned; see
[ARCHITECTURE.md](ARCHITECTURE.md) for the roadmap.

## What works today

* **Schematic editor** — place, wire, label, move with wires following, rotate, flip, copy and
  paste, undo and redo, light and dark theme.
* **Hierarchy** — draw a block to create a sub-sheet; ports inside the sheet become pins on the
  block. A sheet can be used several times, each use with its own part numbers.
* **Buses** — `D[0..7]` and `I2C{SDA,SCL}`, through ports and blocks; wires that end on a bus are
  its members.
* **Live electrical check** — unconnected pins, conflicting outputs, undriven inputs, unpowered
  supply nets, labels that go nowhere, duplicate references. Click a finding to jump to it.
* **Library** — 487 built-in symbols (passives, discretes, connectors, logic, analog, power,
  MCUs, interface, sensors, modules), plus your own:
  * **New component** from a pin table, or paste a pin list.
  * **LCSC / JLCPCB search** — find a part, get its symbol and footprint.
  * **KiCad** symbol libraries (`.kicad_sym`) and footprints (`.kicad_mod`).
* **KiCad interchange** — import and export schematics (`.kicad_sch`, hierarchy included), export
  a netlist for KiCad's PCB editor.
* **Bill of materials** — CSV, generic or in JLCPCB's assembly format.
* **Command line** — `electura check | netlist | bom | annotate | import-kicad | export-kicad`.

## Run it

You need [Rust](https://rustup.rs) with the `wasm32-unknown-unknown` target and Node.js 18 or newer.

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

In a browser, at http://localhost:5173:

```bash
npm run web
```

Tests:

```bash
npm test
```

**File → Open the example** loads a 555 blinker with a sub-sheet used twice.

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

## Layout

| Path | What |
|---|---|
| `crates/electura-core` | Data model, connectivity, electrical check, annotation, BOM |
| `crates/electura-library` | Built-in symbols and the box-symbol generator |
| `crates/electura-kicad` | KiCad symbols, schematics, footprints |
| `crates/electura-easyeda` | LCSC / EasyEDA component import |
| `crates/electura-api` | The JSON command surface every front end uses |
| `crates/electura-wasm` | The core compiled for the browser UI |
| `crates/electura-cli` | The `electura` command |
| `crates/electura-app` | Desktop shell (Tauri 2) |
| `ui/` | The interface: plain ES modules and a canvas, no build step |

## Part data from LCSC

Part search uses the public jlcsearch index. Symbols and footprints are fetched from the
EasyEDA / JLCEDA library when you ask for a part and are converted on your machine; they remain
subject to EasyEDA's terms. Electura ships none of that data.

## Licence

MIT or Apache-2.0, at your option.

# electura-easyeda

Import of LCSC / EasyEDA library components into Electura: a schematic symbol
(`electura_core::Symbol`) and a footprint (`electura_core::Footprint`) for an LCSC part number
such as `C25804`, plus a part search.

The crate does **no networking** and builds for `wasm32-unknown-unknown`. The host application
fetches two URLs and hands the JSON bodies to this crate:

```rust
let url = electura_easyeda::component_url("C25804")?;          // validates "C" + digits
let imported = electura_easyeda::convert_component(&json)?;    // Imported { symbol, footprint, warnings }

let url = electura_easyeda::search_url("74HC595", 20);
let hits = electura_easyeda::parse_search(&json)?;             // Vec<SearchHit>
```

`Imported.warnings` lists everything that was approximated or left out; show it to the user.

> **These are unofficial, undocumented public endpoints.** They can change or disappear without
> notice. Everything below was verified against live responses on 2026-12-23 (27 parts); treat
> it as a snapshot, and treat the responses as untrusted input (the converter never panics on
> malformed data; see `tests/convert.rs::malformed_shapes_never_panic`).

## Endpoints

### Component data (EasyEDA)

```
GET https://easyeda.com/api/products/{LCSC id}/components?version=6.4.19.5
```

* No authentication and no special headers needed (a plain `curl` works). `version` is
  optional; the body is the same without it. `Accept-Encoding: gzip` is honoured (21 kB -> 6 kB).
  The response sets an `easyeda_session` cookie that is not needed.
* **No CORS headers**: the response carries no `Access-Control-Allow-Origin`, also not when an
  `Origin` header is sent, and an `OPTIONS` preflight returns 204 without allow headers. A browser
  page cannot call it directly; fetch it from the native side (Tauri/Rust) or through a proxy.
* Found: HTTP 200, `{"success": true, "code": 0, "result": {...}}`.
* Not found: HTTP 200, `{"success": false, "code": 404, "message": "Component not found"}`
  (`convert_component` returns this as an `Err`).
* Two made-up high ids (`C99999998`, `C99999999999`) got HTTP 403 with an HTML error page from the
  CDN instead of the JSON above, so a non-JSON body has to be handled as "not available".

`result` fields used:

| Field | Meaning |
|---|---|
| `title` | Part name (fallback for the name) |
| `description` | Free text, often empty |
| `tags` | Category names, e.g. `["Resistors"]` |
| `lcsc.number` | The LCSC id (`C25804`); also `lcsc.price`, `lcsc.stock`, `lcsc.url` (unused) |
| `dataStr.head.c_para` | Attributes: `pre` (prefix, `R?`), `name`, `package`, `Manufacturer`, `Manufacturer Part`, `Supplier Part`, `Value` (passives only), `JLCPCB Part Class` |
| `dataStr.head.x`, `.y` | Symbol canvas origin (number or numeric string) |
| `dataStr.shape` | Symbol shapes, one `~`-separated string each |
| `subparts[]` | Units of a multi-unit device; each has its own `dataStr` (see below) |
| `packageDetail.title` | Footprint (package) name |
| `packageDetail.dataStr.head.x`, `.y` | Footprint canvas origin; repeated in `canvas` fields 16 and 17 |
| `packageDetail.dataStr.shape` | Footprint shapes |
| `SMT` | Not reliable (true for through-hole capacitors and pin headers); unused |

There is no trustworthy datasheet field: `packageDetail.dataStr.head.c_para.link` belongs to the
package, is shared between parts and was wrong for several checked parts. The `datasheet`
property is only set when the symbol attributes carry a `Datasheet` URL (none of the checked
parts did).

Both `head` objects carry a `license` text: it states that the library data is copyrighted by
JLCEDA/EasyEDA, asks tools to name the source as "JLCEDA/EasyEDA Official Library" with links to
<https://lceda.cn/> and <https://easyeda.com>, and says the library may be used in commercial
designs "when used in JLCEDA/EasyEDA". The converter does not copy this field; whether and how
Electura shows the attribution, and whether imported library data may be redistributed (for
example inside shared project files), is a project decision. For the same reason the repository
contains only hand-written synthetic fixtures, no downloaded responses.

### Part search (jlcsearch, community service)

```
GET https://jlcsearch.tscircuit.com/api/search?q={text}&limit={n}
```

* No authentication. Sends `Access-Control-Allow-Origin: *`, so a browser page can call it.
  Responses are cached for 5 minutes (`Cache-Control: public, max-age=300`).
* `q` is free text: part number, value and package (`10k 0603`), or an LCSC number (`C25804`).
  A query for `stm32f103` returned 63 rows both without `limit` and with `limit=200`; whether
  that is a cap of the service was not determined.
* Response: `{"components": [{"lcsc": 25804, "mfr": "0603WAF1002T5E", "package": "0603",
  "is_basic": true, "is_preferred": false, "description": "...", "stock": 44290581,
  "price": 0.0052}]}`. `lcsc` is the number **without** its `C`. Occasionally extra keys appear
  (`is_standard_only`, `stock_checked_at`). No manufacturer name is returned, so
  `SearchHit.manufacturer` is empty.
* No match: `{"components": []}`. Service trouble: HTTP 200 with
  `{"error": "D1 query failed", "message": "..."}` (seen once; `parse_search` returns an `Err`).
* `GET /components/list.json?search={text}` returns the same rows with `category`,
  `subcategory` and `price` as quantity breaks (`"1-49:0.1138,50-149:0.0904,..."`);
  `parse_search` accepts that shape too and takes the first break.

## Symbol format

Coordinates are already in 10 mil units with y pointing down, the same as Electura schematic
units; only a translation is applied. Each shape is a string of `~`-separated fields whose first
field is the kind.

### Pin: `P`

Seven segments separated by `^^`:

```
P~show~0~1~355~270~180~gge41~0 ^^ 355~270 ^^ M355,270h10~#880000 ^^ 1~368.7~274~0~OUT1~start~~~#0000FF ^^ 1~364.5~269~0~1~end~~~#0000FF ^^ 0~362~270 ^^ 0~M 365 273 L 368 270 L 365 267
```

| Segment | Fields | Use |
|---|---|---|
| 0 settings | `P`, display (`show`), electrical type, SPICE pin number, x, y, rotation, id, locked | display != `show` -> `Pin.hidden`; type see below; rotation is only a fallback for the direction |
| 1 dot | x, y | **The connection point** (`Pin.x/y`). Equal to the settings x/y in all 383 checked pins |
| 2 path | SVG path, colour | The pin line, `M x y h 10` or `v -20`. It is drawn in either direction (dot to body or body to dot), so the end nearest the dot is the connection point and the other end touches the body: this gives `Pin.dir` and `Pin.length` |
| 3 name | visible (0/1), x, y, rotation, text, anchor, font, size, colour | `Pin.name`; visibility feeds `Symbol.hide_pin_names` |
| 4 number | visible, x, y, rotation, text, anchor, font, size, colour | `Pin.number` (the pad number). The SPICE number in segment 0 usually matches but not always |
| 5 bubble | visible, x, y | visible -> `Pin.inverted` |
| 6 clock | visible, path | visible -> `Pin.clock` |

Rotation versus direction, as found in the data: 180 = pin on the left (line runs right, `dir`
`right`), 0 = pin on the right (`left`), 90 = pin on top (`down`), 270 = pin at the bottom (`up`).

Electrical type: 0 or empty = unspecified, 1 = input, 2 = output, 3 = bidirectional, 4 = power
(-> `power_in`). Values 0 to 3 were seen in the data; **4 was not seen** and is taken from the
easyeda2kicad source. The field is unreliable: most IC pins are 0, and resistors, capacitors, LEDs
and relays have "input" pins. Parts whose prefix is a passive or electromechanical one (`R`, `C`,
`L`, `D`, `LED`, `F`, `X`, `Y`, `SW`, `RLY`, `J`, `H`, `USB`, ...; see `PASSIVE_PREFIXES`) therefore
get `passive` on all pins.

**The inversion bubble and clock flags did not occur in any checked part** (the library writes
`1Q#`, `OE#` in the pin name instead). They are implemented from the format and covered by a
synthetic fixture only.

Name and number visibility is per pin in EasyEDA but per symbol in Electura: a symbol hides its
pin names (numbers) when more than half of its pins hide them.

### Other symbol shapes

| Kind | Fields after the kind | Result |
|---|---|---|
| `R` | x, y, rx, ry, width, height, stroke, stroke width, stroke style, fill, id, locked (rx/ry may be empty) | `rect`; corner radii are dropped |
| `E` | cx, cy, rx, ry, stroke, stroke width, stroke style, fill, id, locked | `circle` when rx = ry, else a closed 36-point polyline |
| `C` | cx, cy, r, stroke, stroke width, stroke style, fill, id, locked | `circle` (not seen in the data) |
| `PL` | points (`x y x y ...`), stroke, stroke width, stroke style, fill, id, locked | open `line` |
| `PG` | same as `PL` | closed `line` |
| `A` | SVG path, helper dots, stroke, stroke width, stroke style, fill, id, locked | see paths |
| `PT` | SVG path, stroke, stroke width, stroke style, fill, id, locked | see paths (not seen in the data) |
| `T` | mark, x, y, rotation, colour, font, size (`7pt`), stroke width, baseline, anchor, role, text, display, anchor, id, locked | `text`; size = pt x 5/7 units (the 7 pt default becomes Electura's default 5); the anchor is field 14, else 10, else `start`; rotation is dropped |

Fill: `none`/empty -> no fill; a fill equal to the stroke colour -> `solid`; any other colour ->
`body`. In addition the largest unfilled rectangle that a pin ends on is given the `body` fill and
drawn first, because the library draws IC bodies unfilled.

SVG paths (`svgpath` module): `M L H V Z A C S Q T`, absolute and relative, implicit repeats,
compact numbers (`M355,270h10`, `h2.5.5`), glued arc flags. In an unfilled path a circular arc
becomes `Graphic::Arc`, a closed loop of arcs around one centre a `circle`, lines become
polylines; elliptical arcs (rx != ry, common: `A 4 3.9 ...`) and Bezier curves are approximated by
polylines (10 degree steps). A filled path becomes one closed polyline per sub-path.

Arc direction: SVG `sweep-flag = 1` means increasing angle in SVG's y-down coordinates, which is
exactly the canvas convention of `Graphic::Arc` (degrees from +x toward +y). So sweep 1 gives
`a1 = start, a2 = end`, sweep 0 gives `a1 = end, a2 = start`; `a1` is normalised to 0..360 and
`a2` is in `(a1, a1 + 360]`.

One non-standard case: `M 17 59 A 1 1 0 1 1 17 59` (start = end, large-arc set). SVG renders
nothing for it; the library uses it for small circles (relay contacts). It is imported as a
circle whose **top** is the given point, which puts the circles on the line ends in the one
checked part where it occurs (five times). This is a guess from that one part.

### Placement

The unit is translated so that the centre of its drawing (pins and graphics, text excluded) is at
the origin, then shifted by less than 10 units so that as many pin connection points as possible
are on the 10-unit grid; of the two possible shifts the one that centres the pins best wins (a
two-pin part gets its pins on y = 0). `head.x/y` is only the fallback when a unit has no geometry:
it is usually the same point, but for example the checked LED has its pins 7 units below it.

A pin that is still off the grid along its own axis is moved outward to the next grid line and
lengthened (warning). Pins that are off the grid across their axis cannot be fixed and are
reported: 2 of the 27 checked parts (RP2040: 10 pins, ESP32-S3-MINI-1: 1 pin) have pins on a
5-unit grid. Whether such pins can be wired comfortably depends on the editor's snap grid.

### Multi-unit devices

`result.subparts` is a list with one symbol document per unit (`title` `NAME.1`, `NAME.2`, ...;
own `head` origin, own `shape` list). The main `dataStr.shape` is then empty (NE5532DR) or holds an
alternative one-box drawing of the whole device (LM324DT). When `subparts` is not empty the units
are imported (`Symbol.units` = their count, pins and graphics tagged 1..n, each unit centred on
its own drawing) and the one-box drawing is ignored; a warning is added if its pin numbers differ
from those of the units. Power pins live in the unit that draws them (unit 1 in the checked
parts). `c_para.subpart_no` is inconsistent and unused.

## Footprint format

Units are 10 mil: millimetres = (value - origin) x 0.254. y points down. Output is rounded to
0.1 um.

### Pad: `PAD`

```
PAD~OVAL~3993.799~3002.165~4.3307~7.4803~11~~13~1.1811~3993.799 3000.5902 3993.799 3003.7398~0~gge114~5.1181~3993.7992 3003.5432 3993.7992 3000.7873~Y~0~0~0.1969~3993.7992,3002.1653
```

| # | Field | Use |
|---|---|---|
| 1 | shape: `RECT`, `OVAL`, `ELLIPSE`, `POLYGON` | `rect`; `oval` (or `round` when width = height) for both `OVAL` and `ELLIPSE`; `POLYGON` -> bounding rectangle of the outline, with a warning |
| 2, 3 | centre x, y | `Pad.x/y` |
| 4, 5 | width, height **before rotation** | `Pad.w/h` |
| 6 | layer: 1 top, 2 bottom, 11 multi-layer | 11 or a hole -> `through`; 1 -> `smd` top; 2 -> `smd` bottom |
| 7 | net | unused |
| 8 | number | `Pad.number`; may be empty (mechanical pads) and may be text (`A1B12`, `GND`) |
| 9 | hole radius | `drill` = 2 x radius |
| 10 | outline points in canvas coordinates, rotation applied | only used for `POLYGON` |
| 11 | rotation in degrees, **counter-clockwise on screen** | Electura stores clockwise: `rot = 360 - r`. Quarter turns are folded into width/height so that `rot` is 0 |
| 12 | id | unused |
| 13 | hole length (0 = round hole) | when larger than the hole diameter: `slot` = this value, the overall slot length |
| 14 | slot end points (centres of the end circles) | only used to check the slot direction |
| 15 | plated `Y`/`N` | `N` -> `npth` |
| 16.. | locked, paste and solder mask expansion, hole centre | unused |

The rotation sense was derived from the corner order of the outline points of rectangular pads at
0/90/180/270 degrees in two footprints (RP2040 and ESP32-S3-MINI-1). **No pad at another angle occurred**, so arbitrary
angles follow the same rule unverified.

The slot is taken to run along the longer side of the pad, which holds for the checked USB-C
connectors (0.6 x 1.3 mm slots in 1.1 x 1.9 mm pads). A warning is added when the end points say
otherwise or the pad has equal sides.

`HOLE~cx~cy~radius~id~locked` becomes an unnumbered round `npth` pad of the hole's diameter.

### Drawings

| Kind | Fields after the kind | Result |
|---|---|---|
| `TRACK` | stroke width, layer, net, points, id, locked | open `line` |
| `CIRCLE` | cx, cy, radius, stroke width, layer, id, locked | `circle` |
| `ARC` | stroke width, layer, net, SVG path, helper dots, id, locked | `arc` (see paths above) |
| `RECT` | x, y, width, height, layer, id, locked, stroke width, fill | `rect` |
| `SOLIDREGION` | layer, net, SVG path, type (`solid`, `cutout`, `npth`), id | `solid`: closed `line` (or `circle`), filled except on layer 99; `npth`: closed `line` on `edge` (a board cut-out); `cutout`: dropped |
| `TEXT` | type (`L` text, `P` designator, `N` name), x, y, stroke width, rotation, mirror, layer, net, font size, text, path, display, id, locked | `L` -> `text` (anchor `start`); `P`/`N` dropped. **Not seen in the data** |
| `VIA` | cx, cy, diameter, net, hole radius, id, locked | dropped with a warning. **Not seen in the data** |
| `SVGNODE` | JSON of the 3D model outline (layer 19) | dropped |

Stroke widths are dropped (`FootprintGraphic` has none).

Layers:

| EasyEDA layer | Goes to |
|---|---|
| 3 TopSilkLayer | `silk` |
| 10 BoardOutLine | `edge` |
| 12 Document, 13 TopAssembly, 15 Mechanical | `fab` |
| 99 ComponentShapeLayer (the body outline, a solid region) | `fab`, as an outline |
| 101 ComponentPolarityLayer (a tiny circle at pin 1) | `fab` |
| 1, 2 copper (outside pads), 4 bottom silk, 11 multi-layer | dropped with a warning |
| 5/6 paste, 7/8 solder mask, 14 bottom assembly, 19 3D model, 100 LeadShapeLayer | dropped silently |

Only layers 3, 5, 12, 99, 100 and 101 occurred in the checked footprints; the other rows follow
the layer table that every package document carries (`dataStr.layers`).

EasyEDA has no courtyard. A `courtyard` rectangle is added: the bounding box of all pads and the
body outline (layer 99) plus 0.25 mm, rounded outward to 0.01 mm.

The footprint origin is `head.x/y`, the origin the library author chose (normally the centre of
the pads; for modules with an antenna the pad centre, not the body centre).

## Output summary

Symbol: id `lcsc:<C number>`, `name` = manufacturer part (else `c_para.name`, else title),
`prefix` = `c_para.pre` up to the `?`, `category` = `LCSC`, `description` = the description or,
when empty, tags and package, `keywords` = lower-case name, package, part number, LCSC id and
tags. Properties: `value` (the `Value` attribute for passive prefixes, else the name), `lcsc`,
`mpn`, `manufacturer`, `footprint` (`lcsc:<package name>`), `datasheet` (rarely).

Footprint: id `lcsc:<package name>` (the package title, e.g.
`lcsc:SOIC-8_L5.0-W4.0-P1.27-LS6.0-BL`). Many parts share a package; the id is the same for all
of them.

## Known gaps

* Polygon pads become their bounding rectangle (SOT-89 tab, custom pads); `electura_core::Pad`
  has no custom shape.
* Custom paste and solder mask openings, copper drawings outside pads (printed antennas, fused
  pads), vias and anything on the bottom side except SMD pads are not imported.
* Per-pin name/number visibility, text rotation, stroke widths and line styles are not kept.
* Elliptical arcs and curves are polylines. Rounded rectangles lose their corner radius.
* Electrical pin types are mostly `unspecified` because the library says so; power pins are not
  detected from names.
* No 3D model import (`head.uuid_3d`, `c_para.3DModel`), no datasheet link.
* Multi-unit devices: units are taken in list order; alternative (De Morgan) drawings are not a
  concept in this data.
* Not verified against real data (no example found): inversion bubble, clock flag, electrical
  type 4, `C` and `PT` symbol shapes, pad rotations other than quarter turns, `TEXT` and `VIA`
  footprint shapes, bottom-side pads, non-plated `PAD`s, `npth` regions.

## Tests and verification

`cargo test -p electura-easyeda` runs offline on synthetic fixtures in `tests/fixtures/`
(a two-pin passive, an eight-pin IC with clock and inverted pins and an arc, a connector with SMD,
through-hole, slotted, polygon and non-plated pads, a two-unit device).

Checking against real parts is a manual step (`tests/real_parts.rs`, ignored by default):

```sh
mkdir raw && curl -s -o raw/C25804.json 'https://easyeda.com/api/products/C25804/components?version=6.4.19.5'
EASYEDA_RAW_DIR=$PWD/raw EASYEDA_OUT_DIR=$PWD/out \
    cargo test -p electura-easyeda --test real_parts -- --ignored --nocapture
```

It prints a table (pins, pads, pins without pad, off-grid pins, extents, warnings) and writes an
SVG of every symbol and footprint to look at. The 27 parts checked this way: 0603 resistor and
capacitor, through-hole and SMD electrolytics, LED, MOSFET, inductor, crystal, relay, tactile
switch, pin header, two USB-C sockets, SOT-23/-89/-223 regulators, 74HC00/74/138/595, LM358,
LM324 (4 units), NE5532 (2 units), RP2040, STM32F103C8T6, ESP32-WROOM-32, ESP32-S3-MINI-1.

The format was worked out from those responses, with the open-source
[easyeda2kicad](https://github.com/uPesy/easyeda2kicad.py) project as a reference for field
names. No code was taken from it.

"""Regenerate ui/examples/blinky.electura.

    electura call library.builtin '{}' > lib.json
    python3 scripts/gen-example.py lib.json ui/examples/blinky.electura
    electura annotate ui/examples/blinky.electura
    electura check ui/examples/blinky.electura      # expect 0 errors, 0 warnings

The example has no board: 'electura board <copy>' or the Board tab makes one from it.
"""
import json, sys
lib = json.load(open(sys.argv[1])); lib = lib if isinstance(lib, list) else lib['ok']
by = {s['name']: s for s in lib}
n = [0]
def uid(p):
    n[0] += 1; return f"{p}{n[0]}"
used = {}
# Footprints for the generic symbols, so the board can be made from the example as it is.
FOOTPRINTS = {
    'R': 'Resistor_SMD:R_0603_1608Metric', 'C': 'Capacitor_SMD:C_0603_1608Metric', 'LED': 'LED_SMD:LED_0603_1608Metric',
    'Conn_01x02': 'Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical',
}
def part(name, x, y, ref, value=None, rot=0, props=None):
    s = by[name]; used[s['id']] = s
    if props is None and name in FOOTPRINTS: props = {"footprint": FOOTPRINTS[name]}
    return {"id": uid('p'), "symbol": s['id'], "x": x, "y": y, "rot": rot, "mirror": False, "unit": 1,
            "ref": ref, "value": value or s.get('props', {}).get('value', name), "props": props or {}}
def wire(x1, y1, x2, y2): return {"id": uid('w'), "x1": x1, "y1": y1, "x2": x2, "y2": y2}
def label(x, y, text, rot=0, kind='local', d=None):
    l = {"id": uid('l'), "x": x, "y": y, "rot": rot, "text": text, "kind": kind}
    if d: l['dir'] = d
    return l
def pwr(name, x, y): return part(name, x, y, '#PWR', name)

main = {"id": "main", "name": "Main", "parts": [
    part('NE555', 0, 0, 'U1', 'NE555', props={"footprint": "Package_DIP:DIP-8_W7.62mm"}),
    part('R', -120, -90, 'R1', '1k'), part('R', -120, -40, 'R2', '47k'),
    part('C', -120, 30, 'C1', '10u', props={"footprint": "Capacitor_SMD:C_0805_2012Metric"}), part('C', -65, 40, 'C2', '10n'),
    dict(part('Conn_01x02', -240, -30, 'J1', '5 V in'), mirror=True), part('C', -180, 0, 'C3', '100n'),
    pwr('+5V', -120, -110), pwr('GND', -120, 50), pwr('+5V', -85, 10), pwr('GND', -65, 60),
    pwr('+5V', 0, -70), pwr('GND', 0, 70), pwr('+5V', -180, -50), pwr('GND', -180, 30),
  ], "wires": [
    wire(-120, -70, -120, -60),                       # R1 to R2: the discharge node
    wire(-120, -20, -50, -20),                        # R2 / C1 to TRIG
    wire(-120, -20, -120, 10),
    wire(-80, -10, -50, -10), wire(-80, -10, -80, -20),  # THR joins TRIG
    wire(-50, 10, -85, 10),                           # RESET held high
    wire(-50, 20, -65, 20),                           # CV to its capacitor
    wire(50, 0, 70, 0),                               # DIS, joined by label
    wire(50, -20, 110, -20), wire(90, -20, 90, 50), wire(90, 50, 110, 50),  # OUT to both indicators
    wire(-220, -40, -200, -40), wire(-200, -40, -200, -50), wire(-200, -50, -180, -50), wire(-180, -50, -180, -20),
    wire(-220, -30, -210, -30), wire(-210, -30, -210, 30), wire(-210, 30, -180, 30), wire(-180, 30, -180, 20),
  ], "labels": [
    label(-120, -65, 'DIS', 180), label(70, 0, 'DIS'), label(60, -20, 'OUT'),
  ], "blocks": [
    {"id": "blkA", "x": 110, "y": -30, "w": 60, "h": 30, "name": "LED A", "sheet": "ind", "pins": [{"name": "IN", "side": "left", "pos": 10}]},
    {"id": "blkB", "x": 110, "y": 40, "w": 60, "h": 30, "name": "LED B", "sheet": "ind", "pins": [{"name": "IN", "side": "left", "pos": 10}]},
  ], "flags": [], "texts": [
    {"id": uid('t'), "x": -240, "y": -130, "text": "555 astable, about 1.5 Hz: f = 1.44 / ((R1 + 2 R2) C1)"},
  ]}
ind = {"id": "ind", "name": "Indicator", "parts": [
    part('R', -20, 0, 'R?', '330', rot=90), part('LED', 40, 0, 'D?', 'LED'), pwr('GND', 80, 20),
  ], "wires": [wire(-60, 0, -40, 0), wire(0, 0, 20, 0), wire(60, 0, 80, 0), wire(80, 0, 80, 20)],
  "labels": [label(-60, 0, 'IN', 180, 'port', 'in')], "blocks": [], "flags": [], "texts": []}
by_ref = {p['ref']: p['id'] for p in main['parts']}
# 5 V on the connector, and a look at the output while the power comes on.
simulation = {"sources": [{"id": "sim1", "name": "V1", "at": f"/|{by_ref['J1']}|1", "to": f"/|{by_ref['J1']}|2", "offset": [-30, -20], "wave": {"kind": "steady", "value": 5}}],
              "probes": [{"id": "sim2", "at": f"/|{by_ref['U1']}|3", "offset": [20, -20]}, {"id": "sim3", "at": f"/|{by_ref['C1']}|1", "offset": [-20, -10]}],
              "run": {"kind": "time", "time": {"length": 5, "fromOff": True}}}
proj = {"format": "electura-project", "version": 1, "name": "Blinky", "root": "main", "sheets": [main, ind],
        "symbols": used, "footprints": {}, "simulation": simulation}
json.dump(proj, open(sys.argv[2], 'w'), indent=1)

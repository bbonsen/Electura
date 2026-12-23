"""Generates the hand-designed hierarchical KiCad fixture (tests/fixtures/hier)."""
import os, sys

LIB_R = '''(symbol "T:R" (pin_numbers hide) (pin_names (offset 0) hide) (exclude_from_sim no) (in_bom yes) (on_board yes)
  (property "Reference" "R" (at 2.54 0 0) (effects (font (size 1.27 1.27))))
  (property "Value" "R" (at -2.54 0 0) (effects (font (size 1.27 1.27))))
  (property "Footprint" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
  (property "Datasheet" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
  (property "Description" "Test resistor" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
  (symbol "R_0_1" (rectangle (start -1.016 -2.54) (end 1.016 2.54) (stroke (width 0.254) (type default)) (fill (type none))))
  (symbol "R_1_1"
    (pin passive line (at 0 3.81 270) (length 1.27) (name "~" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27)))))
    (pin passive line (at 0 -3.81 90) (length 1.27) (name "~" (effects (font (size 1.27 1.27)))) (number "2" (effects (font (size 1.27 1.27)))))))'''
LIB_Q = '''(symbol "T:Q" (pin_names (offset 0.508)) (exclude_from_sim no) (in_bom yes) (on_board yes)
  (property "Reference" "Q" (at 5.08 0 0) (effects (font (size 1.27 1.27))))
  (property "Value" "Q" (at 5.08 -2.54 0) (effects (font (size 1.27 1.27))))
  (property "Footprint" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
  (property "Datasheet" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
  (symbol "Q_0_1" (rectangle (start -2.54 2.54) (end 2.54 -2.54) (stroke (width 0.254) (type default)) (fill (type background))))
  (symbol "Q_1_1"
    (pin input line (at -5.08 0 0) (length 2.54) (name "B" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27)))))
    (pin passive line (at 2.54 5.08 270) (length 2.54) (name "C" (effects (font (size 1.27 1.27)))) (number "2" (effects (font (size 1.27 1.27)))))
    (pin passive line (at 2.54 -5.08 90) (length 2.54) (name "E" (effects (font (size 1.27 1.27)))) (number "3" (effects (font (size 1.27 1.27)))))))'''
def lib_power(name, up):
    line = "(xy 0 0) (xy 0 2.54)" if up else "(xy 0 0) (xy 0 -2.54)"
    ang = 90 if up else 270
    return f'''(symbol "power:{name}" (power) (pin_numbers hide) (pin_names (offset 0) hide) (exclude_from_sim no) (in_bom yes) (on_board yes)
  (property "Reference" "#PWR" (at 0 -3.81 0) (effects (font (size 1.27 1.27)) (hide yes)))
  (property "Value" "{name}" (at 0 3.81 0) (effects (font (size 1.27 1.27))))
  (property "Footprint" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
  (property "Datasheet" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
  (symbol "{name}_0_1" (polyline (pts {line}) (stroke (width 0) (type default)) (fill (type none))))
  (symbol "{name}_1_1" (pin power_in line (at 0 0 {ang}) (length 0) hide (name "{name}" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27)))))))'''

counter = [0]
def uid(tag=""):
    counter[0] += 1
    return "0000%04d-0000-4000-8000-%012d" % (counter[0] % 10000, counter[0])

PINS = {"T:R": {"1": (0, 3.81), "2": (0, -3.81)}, "T:Q": {"1": (-5.08, 0), "2": (2.54, 5.08), "3": (2.54, -5.08)},
        "power:GND": {"1": (0, 0)}, "power:+5V": {"1": (0, 0)}}

class Sch:
    def __init__(self, project, uuid):
        self.project, self.uuid, self.items = project, uuid, []
    def sym(self, lib, refs, value, x, y, angle=0, mirror=None, extra=""):
        """refs: list of (instance path, reference)."""
        m = f"(mirror {mirror})" if mirror else ""
        pins = " ".join(f'(pin "{n}" (uuid "{uid()}"))' for n in PINS[lib])
        paths = " ".join(f'(path "{p}" (reference "{r}") (unit 1))' for p, r in refs)
        hide = " (hide yes)" if refs[0][1].startswith("#") else ""
        self.items.append(f'''(symbol (lib_id "{lib}") (at {x} {y} {angle}) {m} (unit 1) (exclude_from_sim no) (in_bom yes) (on_board yes) (dnp no) (uuid "{uid()}")
  (property "Reference" "{refs[0][1]}" (at {x + 3.81} {y - 1.27} 0) (effects (font (size 1.27 1.27)){hide}))
  (property "Value" "{value}" (at {x + 3.81} {y + 1.27} 0) (effects (font (size 1.27 1.27))))
  (property "Footprint" "" (at {x} {y} 0) (effects (font (size 1.27 1.27)) (hide yes)))
  (property "Datasheet" "~" (at {x} {y} 0) (effects (font (size 1.27 1.27)) (hide yes)))
  {extra}
  {pins}
  (instances (project "{self.project}" {paths})))''')
    def wire(self, x1, y1, x2, y2, kind="wire"):
        self.items.append(f'({kind} (pts (xy {x1} {y1}) (xy {x2} {y2})) (stroke (width 0) (type default)) (uuid "{uid()}"))')
    def bus(self, x1, y1, x2, y2):
        self.wire(x1, y1, x2, y2, "bus")
    def entry(self, x, y, dx, dy):
        self.items.append(f'(bus_entry (at {x} {y}) (size {dx} {dy}) (stroke (width 0) (type default)) (uuid "{uid()}"))')
    def junction(self, x, y):
        self.items.append(f'(junction (at {x} {y}) (diameter 0) (color 0 0 0 0) (uuid "{uid()}"))')
    def nc(self, x, y):
        self.items.append(f'(no_connect (at {x} {y}) (uuid "{uid()}"))')
    def label(self, text, x, y, angle=0):
        self.items.append(f'(label "{text}" (at {x} {y} {angle}) (effects (font (size 1.27 1.27)) (justify left bottom)) (uuid "{uid()}"))')
    def glabel(self, text, shape, x, y, angle=0):
        self.items.append(f'(global_label "{text}" (shape {shape}) (at {x} {y} {angle}) (effects (font (size 1.27 1.27)) (justify left)) (uuid "{uid()}"))')
    def hlabel(self, text, shape, x, y, angle=0):
        self.items.append(f'(hierarchical_label "{text}" (shape {shape}) (at {x} {y} {angle}) (effects (font (size 1.27 1.27)) (justify left)) (uuid "{uid()}"))')
    def text(self, text, x, y):
        self.items.append(f'(text "{text}" (exclude_from_sim no) (at {x} {y} 0) (effects (font (size 2.54 2.54)) (justify left bottom)) (uuid "{uid()}"))')
    def sheet(self, uuid, name, file, x, y, w, h, pins, paths):
        """pins: (name, shape, x, y, angle); paths: list of (parent instance path, page)."""
        ps = "\n  ".join(f'(pin "{n}" {s} (at {px} {py} {a}) (effects (font (size 1.27 1.27)) (justify left)) (uuid "{uid()}"))' for n, s, px, py, a in pins)
        inst = " ".join(f'(path "{p}" (page "{pg}"))' for p, pg in paths)
        self.items.append(f'''(sheet (at {x} {y}) (size {w} {h}) (stroke (width 0.1524) (type solid)) (fill (color 0 0 0 0.0)) (uuid "{uuid}")
  (property "Sheetname" "{name}" (at {x} {y - 0.7} 0) (effects (font (size 1.27 1.27)) (justify left bottom)))
  (property "Sheetfile" "{file}" (at {x} {y + h + 0.6} 0) (effects (font (size 1.27 1.27)) (justify left top)))
  {ps}
  (instances (project "{self.project}" {inst})))''')
    def raw(self, text):
        self.items.append(text)
    def write(self, path, libs, root=False):
        os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
        body = "\n".join(self.items)
        tail = '(sheet_instances (path "/" (page "1")))' if root else ""
        title = '(title_block (title "Hierarchy fixture") (date "2026-01-01") (rev "B") (company "Electura tests"))' if root else ""
        open(path, "w").write(f'''(kicad_sch (version 20231120) (generator "electura_test_fixture") (generator_version "8.0") (uuid "{self.uuid}") (paper "A4")
{title}
(lib_symbols
{chr(10).join(libs)})
{body}
{tail})
''')

def main(out):
    P = "hier"
    ROOT = "aaaaaaaa-0000-4000-8000-000000000001"
    SA, SB, SP, SF = (f"bbbbbbbb-0000-4000-8000-00000000000{i}" for i in (1, 2, 3, 4))
    rp = f"/{ROOT}"
    GND, V5 = lib_power("GND", False), lib_power("+5V", True)

    # ---------------- root ----------------
    r = Sch(P, ROOT)
    r.text("Hierarchy fixture", 25.4, 20.32)
    # Two instances of the same channel sheet.
    for uuid, name, y, page in ((SA, "Chan A", 40.64, 2), (SB, "Chan B", 71.12, 3)):
        r.sheet(uuid, name, "channel.kicad_sch", 101.6, y, 25.4, 20.32,
                [("IN", "input", 101.6, y + 5.08, 180), ("OUT", "output", 127.0, y + 5.08, 0),
                 ("D[0..3]", "bidirectional", 101.6, y + 15.24, 180), ("~{EN}", "input", 114.3, y, 90)],
                [(rp, page)])
    r.sheet(SP, "Power", "sub/power.kicad_sch", 152.4, 101.6, 25.4, 15.24,
            [("VOUT", "output", 152.4, 106.68, 180), ("SENSE", "passive", 165.1, 116.84, 270)], [(rp, 4)])
    # Source resistor into channel A, channel A output into channel B.
    r.sym("T:R", [(rp, "R1")], "1k", 81.28, 45.72, 90)            # horizontal: pins at x-3.81 / x+3.81
    r.wire(85.09, 45.72, 101.6, 45.72)                             # R1 -> A.IN
    r.glabel("VREF", "input", 77.47, 45.72, 180)                   # on R1's other pin
    r.wire(127.0, 45.72, 134.62, 45.72)
    r.wire(134.62, 45.72, 134.62, 66.04)
    r.wire(134.62, 66.04, 99.06, 66.04)
    r.wire(99.06, 66.04, 99.06, 76.2)
    r.wire(99.06, 76.2, 101.6, 76.2)                               # A.OUT -> B.IN
    r.label("MID", 109.22, 66.04)
    r.wire(127.0, 76.2, 139.7, 76.2)
    r.label("OUT_B", 129.54, 76.2)
    r.sym("T:R", [(rp, "R2")], "2k2", 139.7, 80.01, 0, extra='(property "LCSC" "C25879" (at 139.7 80.01 0) (effects (font (size 1.27 1.27)) (hide yes)))\n  (property "Tolerance" "1%" (at 139.7 80.01 0) (effects (font (size 1.27 1.27)) (hide yes)))')
    r.sym("power:GND", [(rp, "#PWR01")], "GND", 139.7, 83.82)
    # Enable pins of both channels: a wire T with a junction, driven from a transistor.
    r.wire(114.3, 40.64, 114.3, 33.02)
    r.wire(114.3, 33.02, 144.78, 33.02)
    r.wire(144.78, 33.02, 144.78, 68.58)
    r.wire(144.78, 68.58, 114.3, 68.58)
    r.wire(114.3, 68.58, 114.3, 71.12)
    r.sym("T:Q", [(rp, "Q1")], "NPN", 157.48, 50.8, 0, "y")        # mirrored: base on the right? no: pin 1 at x+5.08
    r.wire(144.78, 45.72, 154.94, 45.72)                           # T into the vertical wire: needs the junction
    r.junction(144.78, 45.72)
    r.sym("power:+5V", [(rp, "#PWR02")], "+5V", 162.56, 50.8, 270)  # on Q1.1 (base at x+5.08 when mirrored)
    r.sym("power:GND", [(rp, "#PWR03")], "GND", 154.94, 55.88)     # Q1.3
    # Two wires that cross without a junction: stay separate nets.
    r.sym("T:R", [(rp, "R3")], "10k", 55.88, 99.06, 90)            # pins at 52.07 and 59.69
    r.sym("T:R", [(rp, "R4")], "10k", 55.88, 110.49, 0)            # pin 1 at y+3.81... angle 0: pin1 (0,3.81) -> y-3.81
    r.wire(59.69, 99.06, 71.12, 99.06)
    r.wire(66.04, 93.98, 66.04, 106.68)                            # crosses the wire above at (66.04, 99.06)
    r.label("CROSS_H", 68.58, 99.06)
    r.label("CROSS_V", 66.04, 96.52, 90)
    r.wire(55.88, 106.68, 66.04, 106.68)                           # R4.1 to the vertical wire's end
    r.nc(52.07, 99.06)                                             # R3 pin left unconnected on purpose
    r.sym("power:GND", [(rp, "#PWR04")], "GND", 55.88, 114.3)
    # Bus between the two channels, with one tapped member.
    r.bus(96.52, 55.88, 96.52, 86.36)
    r.bus(96.52, 55.88, 101.6, 55.88)                              # into A.D[0..3]
    r.bus(96.52, 86.36, 101.6, 86.36)                              # into B.D[0..3]
    r.label("D[0..3]", 96.52, 60.96, 90)
    r.entry(93.98, 68.58, 2.54, 2.54)                              # bus entry: wire end (93.98, 68.58) -> bus (96.52, 71.12)
    r.wire(83.82, 68.58, 93.98, 68.58)
    r.label("D2", 86.36, 68.58)
    r.sym("T:R", [(rp, "R5")], "4k7", 83.82, 72.39, 0)             # pin 1 at (83.82, 68.58)
    r.sym("power:+5V", [(rp, "#PWR05")], "+5V", 83.82, 76.2, 180)
    # Power block.
    r.wire(139.7, 106.68, 152.4, 106.68)
    r.glabel("VREF", "output", 139.7, 106.68, 180)
    r.wire(165.1, 116.84, 165.1, 121.92)
    r.label("SENSE", 165.1, 121.92, 270)
    r.raw(f'(polyline (pts (xy 20.32 22.86) (xy 60.96 22.86)) (stroke (width 0) (type dash)) (uuid "{uid()}"))')
    r.write(os.path.join(out, "hier.kicad_sch"), [LIB_R, LIB_Q, GND, V5], root=True)

    # ---------------- channel (used twice) ----------------
    c = Sch(P, "cccccccc-0000-4000-8000-000000000001")
    pa, pb = f"{rp}/{SA}", f"{rp}/{SB}"
    both = lambda a, b: [(pa, a), (pb, b)]
    c.hlabel("IN", "input", 50.8, 50.8, 180)
    c.wire(50.8, 50.8, 59.69, 50.8)
    c.sym("T:R", both("R10", "R20"), "100", 63.5, 50.8, 270)        # horizontal: pin 1 at x-3.81? (angle 270: (0,3.81)->(-3.81,0))
    c.wire(67.31, 50.8, 81.28, 50.8)
    c.hlabel("OUT", "output", 81.28, 50.8, 0)
    c.sym("T:Q", both("Q10", "Q20"), "SW", 73.66, 60.96, 90)        # see pin positions below
    # Q at (73.66, 60.96) angle 90: pin1 (-5.08,0) -> (0, +5.08): (73.66, 66.04); pin2 (2.54,5.08) -> (-5.08, -2.54): (68.58, 58.42); pin3 (2.54,-5.08) -> (5.08,-2.54): (78.74, 58.42)
    c.wire(68.58, 58.42, 68.58, 50.8)                               # Q.2 up to the middle of the OUT wire
    c.junction(68.58, 50.8)
    c.sym("power:GND", both("#PWR010", "#PWR020"), "GND", 78.74, 58.42)
    c.hlabel("~{EN}", "input", 73.66, 71.12, 270)
    c.wire(73.66, 66.04, 73.66, 71.12)
    # Bus port with two tapped members.
    c.hlabel("D[0..3]", "bidirectional", 50.8, 91.44, 180)
    c.bus(50.8, 91.44, 76.2, 91.44)
    c.entry(60.96, 91.44, 2.54, -2.54)
    c.wire(63.5, 88.9, 63.5, 83.82)
    c.label("D2", 63.5, 86.36, 90)
    c.sym("T:R", both("R11", "R21"), "330", 63.5, 80.01, 0)         # pin 2 at (63.5, 83.82)
    c.label("LOCAL", 63.5, 76.2, 90)                                # on R11 pin 1: same name in both instances, separate nets
    c.entry(71.12, 91.44, 2.54, -2.54)
    c.wire(73.66, 88.9, 73.66, 83.82)
    c.label("D0", 73.66, 86.36, 90)
    c.sym("T:R", both("R12", "R22"), "330", 73.66, 80.01, 0)
    c.wire(73.66, 76.2, 73.66, 73.66)
    c.wire(73.66, 73.66, 63.5, 73.66)
    c.wire(63.5, 73.66, 63.5, 76.2)                                 # R12.1 joins R11.1 (LOCAL)
    c.write(os.path.join(out, "channel.kicad_sch"), [LIB_R, LIB_Q, GND])

    # ---------------- sub/power (contains a nested sheet) ----------------
    p = Sch(P, "dddddddd-0000-4000-8000-000000000001")
    pp = f"{rp}/{SP}"
    p.hlabel("VOUT", "output", 101.6, 50.8, 0)
    p.wire(88.9, 50.8, 101.6, 50.8)
    p.sym("T:R", [(pp, "R30")], "0R", 85.09, 50.8, 90)
    p.sym("power:+5V", [(pp, "#PWR030")], "+5V", 81.28, 50.8, 0)
    p.hlabel("SENSE", "passive", 101.6, 60.96, 0)
    p.wire(93.98, 60.96, 101.6, 60.96)
    p.sheet(SF, "Filter", "filter.kicad_sch", 68.58, 55.88, 25.4, 10.16, [("TAP", "passive", 93.98, 60.96, 0)], [(pp, 5)])
    p.write(os.path.join(out, "sub", "power.kicad_sch"), [LIB_R, V5])

    # ---------------- sub/filter ----------------
    f = Sch(P, "eeeeeeee-0000-4000-8000-000000000001")
    pf = f"{pp}/{SF}"
    f.hlabel("TAP", "passive", 50.8, 50.8, 180)
    f.wire(50.8, 50.8, 60.96, 50.8)
    f.sym("T:R", [(pf, "R40")], "47k", 60.96, 54.61, 0)             # pin 1 at (60.96, 50.8)
    f.sym("power:GND", [(pf, "#PWR040")], "GND", 60.96, 58.42)
    f.glabel("VREF", "passive", 71.12, 50.8, 0)
    f.sym("T:R", [(pf, "R41")], "47k", 67.31, 50.8, 90)             # pins at (63.5, 50.8) and (71.12, 50.8)
    f.wire(60.96, 50.8, 63.5, 50.8)
    f.write(os.path.join(out, "sub", "filter.kicad_sch"), [LIB_R, GND])

if __name__ == "__main__":
    main(sys.argv[1])

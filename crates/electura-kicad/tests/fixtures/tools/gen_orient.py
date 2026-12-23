"""Generates tests/fixtures/orient.kicad_sch: one asymmetric symbol in all 12 KiCad orientations
and a two-unit symbol, with a label on every pin, plus a KiCad 6 style instance table."""
import math, sys
import gen_hier as g

LIB_DUAL = '''(symbol "T:Dual" (pin_names (offset 0.508)) (exclude_from_sim no) (in_bom yes) (on_board yes)
  (property "Reference" "U" (at 0 5.08 0) (effects (font (size 1.27 1.27))))
  (property "Value" "Dual" (at 0 -5.08 0) (effects (font (size 1.27 1.27))))
  (property "Footprint" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
  (property "Datasheet" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
  (symbol "Dual_0_1" (rectangle (start -2.54 2.54) (end 2.54 -2.54) (stroke (width 0.254) (type default)) (fill (type background))))
  (symbol "Dual_1_1"
    (pin input line (at -5.08 0 0) (length 2.54) (name "A" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27)))))
    (pin output line (at 5.08 1.27 180) (length 2.54) (name "Y" (effects (font (size 1.27 1.27)))) (number "2" (effects (font (size 1.27 1.27))))))
  (symbol "Dual_2_1"
    (pin input line (at -5.08 0 0) (length 2.54) (name "A" (effects (font (size 1.27 1.27)))) (number "3" (effects (font (size 1.27 1.27)))))
    (pin output line (at 5.08 -1.27 180) (length 2.54) (name "Y" (effects (font (size 1.27 1.27)))) (number "4" (effects (font (size 1.27 1.27)))))))'''

def place(lx, ly, angle, mirror):
    """KiCad's placement of a library point (y up): rotate counter-clockwise, then mirror."""
    sx, sy = lx, -ly
    th = math.radians(angle)
    rx = sx * math.cos(th) + sy * math.sin(th)
    ry = -sx * math.sin(th) + sy * math.cos(th)
    if mirror == "y": rx = -rx
    if mirror == "x": ry = -ry
    return round(rx, 4), round(ry, 4)

def main(out):
    ROOT = "aaaaaaaa-0000-4000-8000-0000000000aa"
    rp = f"/{ROOT}"
    s = g.Sch("orient", ROOT)
    i = 0
    for mirror in (None, "x", "y"):
        for angle in (0, 90, 180, 270):
            i += 1
            px, py = 30.48 + 25.4 * ((i - 1) % 4), 30.48 + 25.4 * ((i - 1) // 4)
            s.sym("T:Q", [(rp, f"Q{i}")], "Q", px, py, angle, mirror)
            for num, (lx, ly) in g.PINS["T:Q"].items():
                dx, dy = place(lx, ly, angle, mirror)
                s.label(f"Q{i}_{num}", round(px + dx, 4), round(py + dy, 4))
    # Two units of one device, the second one rotated.
    g.PINS["T:Dual"] = {"1": (-5.08, 0), "2": (5.08, 1.27)}
    units = {1: {"1": (-5.08, 0), "2": (5.08, 1.27)}, 2: {"3": (-5.08, 0), "4": (5.08, -1.27)}}
    for unit, (px, py, angle) in {1: (40.64, 111.76, 0), 2: (71.12, 111.76, 90)}.items():
        pins = " ".join(f'(pin "{n}" (uuid "{g.uid()}"))' for n in units[unit])
        # No (instances …) here: the reference comes from the KiCad 6 style table at the end.
        sym_uuid = f"cccccccc-0000-4000-8000-00000000000{unit}"
        s.raw(f'''(symbol (lib_id "T:Dual") (at {px} {py} {angle}) (unit {unit}) (in_bom yes) (on_board yes) (dnp {"yes" if unit == 2 else "no"}) (uuid "{sym_uuid}")
  (property "Reference" "U?" (at {px} {py - 6.35} 0) (effects (font (size 1.27 1.27))))
  (property "Value" "Dual" (at {px} {py + 6.35} 0) (effects (font (size 1.27 1.27))))
  {pins})''')
        for num, (lx, ly) in units[unit].items():
            dx, dy = place(lx, ly, angle, None)
            s.label(f"U7_{num}", round(px + dx, 4), round(py + dy, 4))
    s.raw('(symbol_instances (path "/cccccccc-0000-4000-8000-000000000001" (reference "U7") (unit 1) (value "Dual") (footprint "")) (path "/cccccccc-0000-4000-8000-000000000002" (reference "U7") (unit 2) (value "Dual") (footprint "")))')
    s.write(out, [g.LIB_Q, LIB_DUAL], root=True)

if __name__ == "__main__":
    main(sys.argv[1])

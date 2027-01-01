"""Generates tests/fixtures/drawings.kicad_sch: a small circuit with every kind of drawing a KiCad sheet
can have around it, and variants that change more than what is fitted. Needs Pillow for the pictures."""
import base64, io, sys
from PIL import Image, ImageDraw
import gen_hier as g

ROOT = "dddddddd-0000-4000-8000-0000000000dd"


def picture(kind, dpi):
    """A picture that shows which way up it is: a disc at the top left, a bar along the bottom."""
    size = (120, 60)
    im = Image.new("RGBA", size, (0, 0, 0, 0) if kind == "PNG" else (255, 244, 214, 255))
    d = ImageDraw.Draw(im)
    for x in range(size[0]):
        d.line([(x, 48), (x, 59)], fill=(2 * x, 90, 200 - x, 255))
    d.ellipse([6, 6, 38, 38], fill=(200, 30, 60, 255 if kind == "JPEG" else 160))
    d.line([(50, 40), (112, 8)], fill=(20, 120, 60, 255), width=3)
    out = io.BytesIO()
    (im if kind == "PNG" else im.convert("RGB")).save(out, kind, dpi=(dpi, dpi))
    return base64.b64encode(out.getvalue()).decode()


def font(size=1.27, more="", justify=""):
    return f'(effects (font (size {size} {size}){more}){f" (justify {justify})" if justify else ""})'


def main(out):
    path = f"/{ROOT}"
    s = g.Sch("drawings", ROOT)
    # In a file of this version KiCad 10 takes the mark for the parts list for its opposite: R2 is not in it.
    variants = ('(variant (name "Lite") (dnp yes))', '''(variant (name "Lite") (in_bom yes) (field (name "Value") (value "4k7")) (field (name "MPN") (value "RC0603-4K7")))
      (variant (name "Export") (field (name "Value") (value "22k")))''')
    for i, more in enumerate(variants):
        x = 30.48 + 20.32 * i
        s.sym("T:R", [(path, f"R{i + 1}")], "10k", x, 40.64, extra='(property "MPN" "RC0603-10K" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))' if i else "")
        s.items[-1] = s.items[-1].replace(f'(reference "R{i + 1}") (unit 1)', f'(reference "R{i + 1}") (unit 1) {more}')
    s.wire(30.48, 36.83, 50.8, 36.83)
    s.label("IN", 30.48, 36.83)
    s.wire(30.48, 44.45, 50.8, 44.45)

    n = lambda: f'(uuid "{g.uid()}")'
    line = lambda w=0, kind="default", color="": f'(stroke (width {w}) (type {kind}){f" (color {color})" if color else ""})'
    none = "(fill (type none))"
    # Lines in every style; the last one is in a colour that is half see-through.
    for i, (w, kind, color) in enumerate([(0, "default", ""), (0.254, "solid", ""), (0.254, "dash", "194 0 0 1"), (0.254, "dot", ""), (0.3, "dash_dot", ""), (0.5, "dash_dot_dot", "0 120 60 0.5")]):
        y = 20.32 + 2.54 * i
        s.raw(f"(polyline (pts (xy 76.2 {y}) (xy 101.6 {y}) (xy 106.68 {y + 1.27})) {line(w, kind, color)} {none} {n()})")
    s.raw(f"(polyline (pts (xy 76.2 38.1) (xy 86.36 38.1) (xy 88.9 45.72) (xy 78.74 45.72) (xy 76.2 38.1)) {line(0.254)} (fill (type background)) {n()})")
    # Rectangles with every filling.
    fills = ["none", "outline", "background", ("color", "255 229 153 1"), ("hatch", "0 0 194 1"), ("reverse_hatch", "194 0 0 1"), ("cross_hatch", "0 120 60 1")]
    for i, fill in enumerate(fills):
        x = 116.84 + 12.7 * i
        f = f"(fill (type {fill}))" if isinstance(fill, str) else f"(fill (type {fill[0]}) (color {fill[1]}))"
        s.raw(f"(rectangle (start {x} 20.32) (end {x + 10.16} 27.94) {line(0.254)} {f} {n()})")
    s.raw(f"(rectangle (start 116.84 33.02) (end 137.16 43.18) (radius 2.54) {line(0.4, 'dash', '132 0 132 1')} {none} {n()})")
    s.raw(f"(circle (center 149.86 38.1) (radius 5.08) {line(0.254)} (fill (type color) (color 200 230 255 1)) {n()})")
    s.raw(f"(arc (start 160.02 43.18) (mid 165.1 33.02) (end 175.26 38.1) {line(0.254)} {none} {n()})")
    s.raw(f"(arc (start 180.34 38.1) (mid 185.42 43.18) (end 190.5 38.1) {line(0.254)} (fill (type background)) {n()})")
    s.raw(f"(bezier (pts (xy 195.58 43.18) (xy 198.12 27.94) (xy 205.74 53.34) (xy 210.82 33.02)) {line(0.254, 'solid', '194 0 0 1')} {none} {n()})")
    # Texts: each way they can be lined up, turned, and in other looks.
    for i, (text, angle, more, justify, size) in enumerate([
        ("Left at the bottom", 0, "", "left bottom", 1.27), ("In the middle", 0, "", "", 1.27), ("Right at the top", 0, "", "right top", 1.27),
        ("Two lines:\\nthe second", 0, "", "left bottom", 1.27), ("Bold title", 0, " (bold yes)", "left bottom", 2.54), ("Slanted and red", 0, " (italic yes) (color 194 0 0 1)", "left bottom", 1.27)]):
        y = 58.42 + 7.62 * i
        s.raw(f"(polyline (pts (xy 44.45 {y}) (xy 46.99 {y})) {line()} {none} {n()})")
        s.raw(f"(polyline (pts (xy 45.72 {y - 1.27}) (xy 45.72 {y + 1.27})) {line()} {none} {n()})")
        s.raw(f'(text "{text}" (exclude_from_sim no) (at 45.72 {y} {angle}) {font(size, more, justify)} {n()})')
    s.raw(f'(text "Upward" (exclude_from_sim no) (at 73.66 76.2 90) {font(1.27, "", "left bottom")} {n()})')
    s.raw(f'(text "Another font" (exclude_from_sim yes) (at 45.72 104.14 0) (effects (font (face "Courier New") (size 1.27 1.27)) (justify left bottom) (href "https://example.com/")) {n()})')
    # Text boxes: wrapped, lined up, without a border, and turned.
    margins = "(margins 0.9525 0.9525 0.9525 0.9525)"
    box = lambda text, x, y, w, h, stroke, fill, effects, angle=0, m=margins: s.raw(
        f'(text_box "{text}" (exclude_from_sim no) (at {x} {y} {angle}) (size {w} {h}) {m} {stroke} {fill} {effects} {n()})')
    box("This text is wrapped at the edge of its box, on several lines.\\n\\nA second paragraph.", 81.28, 55.88, 30.48, 17.78, line(0), none, font(justify="left top"))
    box("In the middle", 81.28, 78.74, 30.48, 7.62, line(0.4, "solid", "194 0 0 1"), "(fill (type color) (color 255 255 194 1))", font(1.27, " (bold yes) (color 0 0 0 1)"))
    box("No border, to the right at the bottom", 81.28, 91.44, 30.48, 10.16, line(-0.0001), none, font(justify="right bottom"))
    box("Upward text", 116.84, 55.88, 7.62, 20.32, line(0, "dash"), none, font(justify="left top"), 90, "(margins 2 1 2 1)")
    # A table with a cell over two columns and one over two rows.
    widths, heights = [20.32, 15.24, 15.24], [5.08, 5.08, 7.62]
    cells = [("Settings", 2, 1, "(fill (type color) (color 220 230 245 1))", " (bold yes)", "left top"), ("", 0, 0, none, "", "left top"), ("Unit", 1, 1, none, " (bold yes)", "top"),
             ("Voltage", 1, 1, none, "", "left top"), ("3.3", 1, 1, none, "", "right top"), ("both", 1, 2, none, "", ""), ("Current", 1, 1, none, "", "left top"), ("0.5", 1, 1, none, " (color 194 0 0 1)", "right bottom"), ("", 0, 0, none, "", "left top")]
    rows, y = [], 55.88
    for r, h in enumerate(heights):
        x = 132.08
        for c, w in enumerate(widths):
            text, cs, rs, fill, more, justify = cells[3 * r + c]
            size = (sum(widths[c:c + cs]) or w, sum(heights[r:r + rs]) or h)
            rows.append(f'(table_cell "{text}" (exclude_from_sim no) (at {x} {round(y, 4)} 0) (size {round(size[0], 4)} {round(size[1], 4)}) {margins} (span {cs} {rs}) {fill} {font(1.27, more, justify)} {n()})')
            x = round(x + w, 4)
        y += h
    table = lambda border, separators, cols, ws, hs, cs: s.raw(
        f"(table (column_count {cols}) (border {border}) (separators {separators}) (column_widths {' '.join(map(str, ws))}) (row_heights {' '.join(map(str, hs))}) (cells {' '.join(cs)}) {n()})")
    table(f"(external yes) (header yes) {line(0.4, 'solid')}", f"(rows yes) (cols yes) {line(0.15, 'dash', '120 120 120 1')}", 3, widths, heights, rows)
    small = [f'(table_cell "{t}" (exclude_from_sim no) (at {132.08 + 15.24 * (i % 2)} {83.82 + 5.08 * (i // 2)} 0) (size 15.24 5.08) {margins} (span 1 1) {none} {font(justify="left top")} {n()})' for i, t in enumerate("ABCD")]
    table(f"(external no) (header yes) {line(0.254)}", f"(rows no) (cols yes) {line(0.254)}", 2, [15.24, 15.24], [5.08, 5.08], small)
    # Pictures: see-through, half as large, and a photo.
    image = lambda x, y, scale, data: s.raw(f'(image (at {x} {y}) {f"(scale {scale})" if scale != 1 else ""} {n()} (data {" ".join(chr(34) + data[i:i + 76] + chr(34) for i in range(0, len(data), 76))}))')
    image(200.66, 63.5, 1, picture("PNG", 150))
    image(200.66, 78.74, 1.5, picture("PNG", 300))
    image(200.66, 96.52, 1, picture("JPEG", 150))
    s.write(out, [g.LIB_R], root=True)


if __name__ == "__main__":
    main(sys.argv[1])

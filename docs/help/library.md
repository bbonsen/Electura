# Your own components

What you make or import is kept on this computer, for every project. A project also has its own copy of what
it uses, so it works on other computers too.

## New component from a table

<!-- help
command/new-component
dialog/newpart
-->

Press **New component…** at the bottom of the component library. Enter a name, and the pins: number, name, kind
and side. You can also paste a list of pins. The symbol is drawn from it while you type.

The kind of pin matters: the [electrical check](electrical-check.md) goes by it.

**Draw the symbol freely…** goes on in the symbol editor.

## The symbol editor

<!-- help
dialog/symbol-editor
tool/symbol-editor/select
tool/symbol-editor/pin
tool/symbol-editor/line
tool/symbol-editor/rect
tool/symbol-editor/circle
tool/symbol-editor/arc
tool/symbol-editor/text
-->

Here you draw pins, lines, rectangles, circles, arcs and text. To begin from a symbol that is there, choose it in
the library and press **Edit a copy…**.

* **Pin**: click where the wire will attach. They are numbered on. `R` turns a pin.
* **Line** and **Arc**: click the corners or ends; `Enter` ends a line, a click on the first corner closes it.
* **Rectangle** and **Circle**: drag.
* Keep pins on the grid, or wires cannot reach them.

A part with several gates or halves has several **Units**. Each is placed on its own, and all are one part.

Write `~{RESET}` for a name with a bar over it.

## The footprint editor

<!-- help
dialog/footprint-editor
tool/footprint-editor/select
tool/footprint-editor/pad
tool/footprint-editor/polygon
tool/footprint-editor/hole
tool/footprint-editor/line
tool/footprint-editor/rect
tool/footprint-editor/circle
tool/footprint-editor/arc
-->

The quickest way is **Package** on the left: choose the arrangement (two rows, four sides, two pads, ball grid,
pin header), type the numbers from the datasheet and press **Draw**.

By hand:

* **Pad**: click to place, numbered on. New pads look like the last one you changed.
* **Free-form pad**: click the corners. Afterwards, drag them.
* **Hole**: for a screw or a peg, without copper.
* **Line, rectangle, circle, arc**: for the silkscreen, the outline of the part and the courtyard. The
  **courtyard** is the area other parts have to stay out of; *Draw around pads and part* makes it for you.

Solder paste and mask are set per pad. Select two pads to see the distance between them.

KiCad footprints (`.kicad_mod`) can be opened and saved from here.

## Part from a datasheet

<!-- help
menu/file/import/Part from a datasheet (PDF)…
command/datasheet
dialog/datasheet
-->

**File ▸ Part from a datasheet (PDF)…** reads the pins and the sizes of the package from the text of a PDF, on
your computer.

1. Open the PDF, or drop it in the window.
2. Choose the **package**.
3. Go through what is marked. Each value says from which page it comes, and the page is next to it. Correct the
   value or say that it is right.
4. **Continue** opens the footprint and the symbol in their editors. Nothing is saved before you save it there.

If pins or sizes are only in pictures, **Ask a model** can read them, with the service you chose for the
[assistant](assistant.md). Before anything is sent you see which pages go where. Check those answers with extra
care.

## All of KiCad's libraries

<!-- help
menu/file/import/KiCad’s libraries…
dialog/kicad-libraries
command/kicad-libraries
-->

KiCad comes with more than 20,000 symbols, 15,000 footprints and 7,000 3D models. Electura can search them together
with its own. **File ▸ KiCad’s libraries…** sets that up, once.

* **KiCad is on this computer:** the desktop app finds it. Press **Use its libraries**.
* **KiCad is somewhere else:** press **Choose a folder…** and take the folder with `symbols` and `footprints` in it.
* **You do not have KiCad:** press **Download them…** in the desktop app. You see the terms first.
* **In a browser:** choose the folder. The symbols and footprints are copied into the browser, which takes half a
  minute. The browser forgets the folder when you close the page; choose it again for 3D models you have not seen yet.

Nothing in KiCad's own folder is changed. A project keeps the symbols and footprints it uses, so it also opens where
these libraries are not.

With downloaded libraries, the 3D model of a part can be fetched from gitlab.com when a board first needs it. That
site then sees which packages you use. You choose this before the download.

**Stop using them…** takes them out of the search. A download or a copy is deleted; your own folder stays.

## One library from KiCad

<!-- help
menu/file/import/KiCad symbol library…
menu/file/import/KiCad footprint library (a folder)…
-->

**File ▸ KiCad symbol library…** opens the component library; press **Import KiCad library…** there and choose
`.kicad_sym` files. **KiCad footprint library (a folder)…** takes a whole `.pretty` folder.

To search everything KiCad has, see [above](#all-of-kicads-libraries). Libraries of Eagle and Altium are under
[Import and export](import-export.md).

## What the editors check

The editors check while you draw. Click a finding to see what it is about.

### Pads

<!-- help
finding/library/no-pads
finding/library/pad-size
finding/library/pad-number
finding/library/pad-outline
finding/library/pad-position
finding/library/pads-touch
finding/library/pads-close
-->

* **No pads yet**, or **a pad has no size**: it cannot be soldered.
* **A pad has no number**: it connects to nothing. Give it the number of the pin.
* **The outline of a pad crosses itself**, or has fewer than three corners: drag the corners apart.
* **The position of a pad is not on its copper**: tracks snap to that point and would miss the pad.
* **Two pads touch**, or are very close: most board houses cannot make that.

### Holes

<!-- help
finding/library/drill
finding/library/ring
-->

* **A pad needs a drill size**: a plated hole without a diameter.
* **Too little copper around the hole**: make the pad larger or the hole smaller.

### Silkscreen and courtyard

<!-- help
finding/library/silk-on-pad
finding/library/silk-thin
finding/library/courtyard
-->

* **Silkscreen runs over a pad**: the board house cuts it away.
* **Silkscreen lines are thin** and may not print.
* **No courtyard**, or it does not go around all pads: the board check cannot tell when another part is too close.
  Press *Draw around pads and part*.

### Pads and pins

<!-- help
finding/library/pin-without-pad
finding/library/pad-without-pin
-->

The numbers of the pads have to be those of the pins. A pin without a pad is an error: it would never be
connected. A pad without a pin stays unconnected, which can be right for a mounting tab.

### Symbols

<!-- help
finding/library/no-pins
finding/library/pin-number
finding/library/pin-duplicate
finding/library/pins-stacked
finding/library/pin-grid
finding/library/unit-empty
-->

* **No pins**: nothing can be connected to it.
* **A pin has no number**: it cannot find its pad.
* **A number is used for different pins**: two nets would go to one pad.
* **Pins are at the same place**: you see one, and connect both.
* **A pin is off the grid**: wires cannot reach it exactly. Drag it without `Alt`.
* **A unit has no pins**: draw them, or lower the number of units.

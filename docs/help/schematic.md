# Drawing the schematic

The schematic says which parts there are and what is connected to what. The board is made from it later.

## Select and move

<!-- help
tool/schematic/select
panel/inspector
-->

With the arrow (`V`) you click something to select it, or drag around several things. Hold `Shift` to add to
the selection.

* Drag to move. Wires follow. Hold `Alt` for finer steps.
* `R` turns, `X` and `Y` flip, `Del` deletes, `Ctrl+D` makes a copy.
* `Ctrl+C` and `Ctrl+V` copy and paste, also to another sheet.
* Double-click a part, label, note or text box to change its text.

The panel **Properties** on the right shows the selection: value, footprint, part number and so on. Select
several parts to give all of them the same value or footprint.

## Add parts

<!-- help
tool/schematic/place
-->

`A` opens the [component library](parts.md). Choose a part and click where it goes, as often as you like.
`R` turns it before you click. `Esc` ends.

A new part has a question mark in its name until it gets a number. See [Number the parts](#number-the-parts).

**Do not fit** on the right keeps a part in the drawing and on the board, but leaves it out of the parts list.

## Wires

<!-- help
tool/schematic/wire
-->

`W`, then click where the wire begins and click where it turns. A click on a pin or another wire ends it. A
right click or `Enter` ends it anywhere.

* `/` takes the other way around the corner. `Backspace` takes back the last corner.
* Two wires that cross are not connected. A dot shows where they are.

## Names for nets

<!-- help
tool/schematic/label
-->

`L` puts a name on a wire or pin. Above the sheet you choose what kind:

* **Net**: everything with this name on the same sheet is connected.
* **Global**: connected with the same name on all sheets, and with power symbols of that name.
* **Port**: a connection to the sheet above, see [Sub-sheets](#sub-sheets).

## Power symbols

<!-- help
tool/schematic/power
-->

`P` gives a list of supplies, such as GND and +5V. Everything with the same power symbol is connected, on all
sheets. Change **Net** on the right to give a symbol another name.

## Supplied from outside

<!-- help
tool/schematic/supplied
-->

When power comes in through something the check cannot know about, it warns that nothing supplies the net. Put
the flag *Supplied* on that net to say that it is fine.

## Buses

<!-- help
tool/schematic/bus
-->

A bus (`B`) is one thick line for many nets. Draw it like a wire, then give it a label that names its members:

* `D[0..7]` is D0 to D7.
* `I2C{SDA,SCL}` is I2C.SDA and I2C.SCL.

A wire that ends on the bus and has the name of a member is connected to that member. Buses go through ports
and blocks as well.

## Sub-sheets

<!-- help
tool/schematic/block
tool/schematic/port
panel/sheet-tree
-->

`S`, then drag a rectangle: that is a block, and it stands for a sheet of its own. Double-click it to open the
sheet, `U` goes up again. The list **Sheets** on the left shows them all.

Inside the sheet, place a **port** for every connection to the outside. Each port becomes a pin on the block.
Drag such a pin along the edge to move it.

To use a sheet more than once, choose it under **Shows sheet** of another block. Each use has its own part
numbers, and all other changes count for every use.

## Pins that stay open

<!-- help
tool/schematic/flag
-->

`Q` and a click on a pin says that it is meant to stay unconnected. The check then leaves it alone.

## Notes

<!-- help
tool/schematic/text
-->

`T` puts text on the sheet. It is for people only and connects nothing. Its size, colour and alignment are set on
the right. `R` turns it, so that it reads upward.

## Lines, frames and text boxes

<!-- help
tool/schematic/draw
-->

`D` draws what explains the circuit. Choose at the top what it is:

* **Line**: click from corner to corner. `Enter` or a double click ends it, and so does a click on the first point,
  which closes the shape. `Shift` keeps it straight. `Backspace` takes back a corner.
* **Rectangle**: drag from one corner to the other.
* **Text box**: drag a frame, then type the text on the right. It is wrapped at the edge of the frame.

Drawings lie behind the circuit and connect nothing. Click one on its line to select it; a text box, a table or a
picture anywhere. Then drag it, pull its corner, turn it or delete it, and choose its line, colour and filling on the
right. They are on the printed sheets too.

Circles, arcs, tables and pictures come in with a [KiCad schematic](import-export.md#kicad). You can move, copy and
delete them. Electura cannot draw new ones yet, nor change the text in a table.

On a dark sheet, colours that would be hard to see are shown lighter or darker. The file and the paper keep them as
they are.

## Number the parts

<!-- help
command/annotate
command/renumber
-->

**Annotate** at the top gives a choice:

* *Number the parts that have no number*: `R?` becomes `R5`. Existing numbers stay.
* *Renumber every part*: begins again from 1.

The board can be numbered by place instead: see [Number parts by their place](board.md#number-parts-by-their-place).

## Follow a net

<!-- help
panel/net-list
-->

The list **Nets** on the left shows every net with the number of pins on it. Click one to light it up on the
sheets.

## Find

<!-- help
command/find
panel/find
-->

`Ctrl+F` looks on all sheets at once: for a reference, a value, a part number, a net, a note or a sub-sheet.
`Enter` goes there.

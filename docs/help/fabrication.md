# Fabrication files

<!-- help
menu/file/export/Fabrication files…
dialog/fab
-->

**File ▸ Fabrication files…** makes what a board house needs: the copper, mask and print of every layer (Gerber),
the holes (Excellon), and for assembly the parts list and the places of the parts.

Electura sends nothing. You save the files and upload them yourself.

## Board house

Choose JLCPCB, PCBWay, Eurocircuits or *Other board house* at the top, and the service if there are several. This
sets the names of the files, the columns of the lists, and the limits for the check.

**Use these rules** gives the board the smallest sizes of that house. The
[design rule check](design-rules.md) then tells you while you draw. It is one step to undo.

**Where these facts come from** says what each limit is based on. Board houses change their limits, so look at
their site when you are close to one.

## Format

* **Gerber and drill files**: what every board house takes, with the parts list and the placement file beside it.
* **IPC-2581, one file**: the same board in one file (`.xml`), with the layer stack, the nets, the parts list and the
  places of the parts inside. Some houses and assemblers take it. **Ask yours first.**

The check is the same for both. In an IPC-2581 file you also see:

* **Parts**: every part as the file has it, with its place. A part that the
  [configuration](configurations.md) leaves out is there as **not fitted**. It keeps its pads, and it does not count
  in the quantity to buy.
* In the picture, **Not fitted** shows these parts with a cross.
* A part that has no place on the board yet is not in the file. The check names it.

The file is revision C of IPC-2581. Electura does not know the material of your board, or how the thickness divides
between more than two layers of copper. The file says so; agree on it with the board house.

## Look before you save

The picture is read back from the files, so it shows what the board house will see. Choose the layers at the
right, and **From above** or **From below**. **Parts list** and **Placement** show the other two files,
and **Parts** what is in an IPC-2581 file.

**Not confirmed: look at this yourself** lists what nobody has been able to check for you.

With several [configurations](configurations.md) there is one set of files for each.

## Save

**Save** next to a file saves that one. The line under it says where it goes on the site of the board house. **Save
everything in one archive** saves them together; take them out of that archive before you upload them. With
IPC-2581 there is one file, and **Save the file** saves it.

## What the check finds

### About the board

<!-- help
finding/fab/no-board
finding/fab/no-outline
finding/fab/open-connections
finding/fab/drc-warnings
finding/fab/erc-errors
-->

* **The project has no board yet.** Press `F2` and [make it](board.md#from-the-schematic-to-the-board).
* **The board has no outline.** Nobody can tell where to cut it. [Draw one](board.md#outline).
* **Connections are not routed yet.** The board would not work.
* **The design rule check has warnings**, or **the electrical check has errors.** Look at them in the list under
  the drawing. See [the design rule check](design-rules.md) and [the electrical check](electrical-check.md).

Errors of the design rule check are listed here as well.

### Limits of the board house

<!-- help
finding/fab/house-limit
finding/fab/house-layers
finding/fab/house-size
finding/fab/house-vias
-->

* **Something is smaller than this house can make**: a track, a gap, a hole or a ring. Press **Use these rules** and
  correct what the design rule check finds.
* **The number of layers or the size of the board is not offered** with this service. Choose another service or
  house.
* **Vias do not go through the whole board.** Many houses do not make those. Use through vias, or ask them.

### Zones in the files

<!-- help
finding/fab/zone-short
finding/fab/zone-edge
-->

The copper of zones is checked once more in the files themselves. A zone that touches other copper, or comes too
close to the edge, should not happen. Change the outline of the zone a little, and please report it.

### Parts

<!-- help
finding/fab/no-order-number
finding/fab/odd-order-number
finding/fab/same-name
-->

* **Parts have no order number.** This matters only when you have the board assembled. [Find
  them](parts.md#suppliers).
* **An order number looks odd.** LCSC numbers are a C with digits, such as `C25804`.
* **More than one component has the same name.** The lists would contradict each other. Number the parts again.

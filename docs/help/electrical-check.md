# The electrical check

Electura checks the schematic while you draw. The number next to **Check** says how many findings there are.
Click a finding to go to its place.

<!-- help
panel/erc
command/check
-->

An **error** is almost always a mistake. A **warning** may be what you want; look at it once.

The check knows what a pin is for (input, output, power) from the symbol. If a symbol says it wrong, the check
is wrong as well. Change it in the [symbol editor](library.md#the-symbol-editor).

## Loose ends

<!-- help
finding/erc/pin-unconnected
finding/erc/wire-dangling
finding/erc/label-dangling
finding/erc/net-single-pin
finding/erc/power-symbol-unconnected
-->

* **A pin is not connected.** Draw a wire to it. If it is meant to stay open, put a
  [no-connect flag](schematic.md#pins-that-stay-open) on it.
* **A wire end is not connected to anything.** It often stops just short of a pin. Zoom in and drag it there.
* **A label is not attached to a wire or pin.** Move it until it sits on one.
* **A net connects only one pin.** Most of the time a label elsewhere is spelled differently.
* **A power symbol is not connected to anything.** Connect it, or delete it.

## Flags in the wrong place

<!-- help
finding/erc/no-connect-connected
finding/erc/flag-dangling
finding/erc/supply-flag-unconnected
-->

* **A pin is marked no-connect but is connected.** Remove the flag or the wire.
* **A no-connect flag is not on a pin.** Move it onto the pin, or delete it.
* **A flag “Supplied” is not on a net.** Put it on a wire or a pin.

## Who drives the net

<!-- help
finding/erc/output-conflict
finding/erc/input-undriven
finding/erc/power-unsupplied
-->

* **A net is driven by more than one output.** Two outputs work against each other and can damage the parts.
  Separate them, or use outputs that may be joined, such as open collector.
* **A net has inputs but nothing drives it.** An input that floats gives random results. Connect an output, or a
  resistor to a supply.
* **A power net is not supplied by anything.** No regulator, connector or other source is on it. If it is
  supplied all the same, put the flag [Supplied](schematic.md#supplied-from-outside) on it.

## Numbers of parts

<!-- help
finding/erc/unannotated
finding/erc/duplicate-ref
-->

* **A part has no number yet.** Press **Annotate** at the top.
* **A reference is used by more than one part.** Give one of them another number.

## Buses

<!-- help
finding/erc/bus-unlabeled
finding/erc/bus-label-on-wire
finding/erc/label-on-bus
finding/erc/bus-width-mismatch
finding/erc/bus-tap-unknown
-->

* **A bus has no label**, so nobody knows what is in it. Add one such as `D[0..7]`.
* **A bus name sits on a single wire.** Make the wire a bus, or name one net.
* **The name of one net sits on a bus.** Write it as a bus, or put it on the wire that leaves the bus.
* **Two names of a bus have a different number of members.** Make them the same.
* **A wire joins a bus but is not one of its members.** Give the wire a label with the name of a member.

See [Buses](schematic.md#buses).

## Blocks and sub-sheets

<!-- help
finding/erc/block-pin-unmatched
finding/erc/port-not-on-block
finding/erc/block-pin-unconnected
finding/erc/bus-pin-on-wire
finding/erc/pin-on-bus
-->

* **A block has a pin the sheet has no port for.** Add the port inside the sheet, or remove the pin.
* **A port of the sheet has no pin on the block.** The sheet has a connection the block does not show.
* **A bus pin of a block is not connected.**
* **A pin that is a bus has a single wire on it.** Draw a bus there.
* **A pin that carries one net has a bus on it.** Draw a wire there.

See [Sub-sheets](schematic.md#sub-sheets).

## Something is missing from the project

<!-- help
finding/erc/missing-symbol
finding/erc/missing-sheet
finding/erc/missing-root
finding/erc/recursive-sheet
-->

These happen with files that were changed outside Electura.

* **A part uses a symbol that is not in the project.** Delete the part and add it again from the library.
* **A block shows a sheet that is not there.** Choose another one under **Shows sheet**.
* **The project has no top sheet.** The file is damaged; go back to an older copy.
* **A sheet contains itself.** Somewhere below it, a block shows the same sheet. Choose another sheet there.

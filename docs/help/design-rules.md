# The design rule check

Electura checks the board while you work on it. The number next to **Check** says how many findings there are.
Click one to go to its place.

<!-- help
panel/drc
-->

The check goes by the [design rules](board.md#design-rules-and-net-classes) of the board. Give it the limits of
your board house in [Fabrication files](fabrication.md#board-house).

## Not connected yet

<!-- help
finding/drc/unrouted
finding/drc/track-dangling
-->

* **Two pads are not connected yet.** [Route a track](board.md#route-a-track), or let Electura
  [route it](placing-routing.md).
* **A track ends without reaching anything.** Bring the end to a pad, a via or another track, or delete it.

## Board and schematic differ

<!-- help
finding/drc/not-in-schematic
finding/drc/not-placed
finding/drc/footprint-missing
finding/drc/pad-missing
finding/drc/net-unknown
-->

* **A component is not in the schematic**, or **is in the schematic but not on the board**: press **Update from
  schematic**. A component that belongs on the board only can stay with *Keep on the board*, on the right.
* **A footprint is not in the project**: choose one, then update the board.
* **A pin has no pad**: the footprint does not fit the symbol. Choose another, or correct the numbers of the pins.
* **Copper is on a net the schematic does not have**: give it another net, or delete it.

## Too close

<!-- help
finding/drc/short
finding/drc/clearance
finding/drc/clearance-footprint
-->

* **Two nets touch.** That is a short circuit. Move them apart.
* **Copper of two nets is closer than the rule.** Move one of them. The finding says whether a net class asked
  for more.
* **Two pads of one footprint are closer than the rule.** Nothing on your board can change that: ask whether your
  board house can make it, and lower the rule, or choose another package.

## Tracks and lengths

<!-- help
finding/drc/track-width
finding/drc/track-width-class
finding/drc/length
finding/drc/layer-unknown
-->

* **A track is narrower than the minimum.** Select it and enter a larger **Width**.
* **A track is narrower than its net class asks.** The same, or change the class.
* **A net is longer or shorter than asked.** See [Equal lengths](board.md#equal-lengths).
* **Something is on a copper layer the board does not have.** Move it to another layer, or give the board more
  layers.

## Holes and vias

<!-- help
finding/drc/drill-size
finding/drc/via-size
finding/drc/annular-ring
finding/drc/hole-clearance
finding/drc/hole-copper
-->

* **A drill is smaller than the minimum.** Make the hole larger.
* **A via is no larger than its hole**, or **its copper ring is too narrow.** Make the via larger or its hole
  smaller. For a pad, change the footprint.
* **Two holes are too close.** The drill could break out. Move them apart.
* **An unplated hole is too close to copper.** Move the copper away.

## Edge of the board

<!-- help
finding/drc/no-outline
finding/drc/outside-board
finding/drc/edge-clearance
finding/drc/cutout
finding/drc/cutout-corner
-->

* **The board has no outline.** [Draw one](board.md#outline).
* **A component or copper is outside the outline.** Move it onto the board.
* **Copper is too close to the edge.** The cutter would touch it. Move it, or make the board larger.
* **A cut-out reaches the edge or lies outside.** Make it part of the outline instead, or move it.
* **A corner of a cut-out is sharper than the milling tool leaves it.** Select the cut-out and give the corner a
  [larger radius](board.md#holes-slots-and-cut-outs).
* **A cut-out is narrower than the milling tool.** Make it at least as wide as the tool.

## Zones

<!-- help
finding/drc/zone-empty
finding/drc/thermal
finding/drc/zone-overlap
-->

* **A zone gets no copper.** It reaches no pad of its net, or has no room. Change its outline.
* **A pad hangs on a single thermal bridge.** That is weak for current and heat. Make room around the pad, or join
  it with a track as well.
* **Two zones overlap with the same priority.** Give one of them a higher **Priority**.

## Components

<!-- help
finding/drc/component-overlap
finding/drc/component-clearance
finding/drc/keepout
finding/drc/silk-over-pad
-->

* **Two components overlap**, or are closer than **Between parts** in the rules. Move one. This goes by the
  courtyard of the footprints.
* **Something is in an area that is kept free of it.** Move it out, or change the area.
* **Silkscreen is over a pad.** The board house leaves that part away. Move the text or the component.

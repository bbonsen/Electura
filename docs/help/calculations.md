# Voltage drop and heat

Both calculations are in the menu **Tools** when the board is in view. They need the components placed and the
nets routed. What you enter is kept with the parts.

Every result says what it assumes, under **What this rests on**. Read it before you rely on a number.

## Voltage drop

<!-- help
menu/tools/Analysis/Voltage drop…
panel/analysis
-->

How much voltage is lost in the copper between a supply and what uses it?

1. Choose the **Net**.
2. Say of each part whether it is a **Source** or a **Load**. Give a source its voltage and a load its current.
3. Press **Calculate**.

The board shows a map. Rest the pointer on copper to read the value there. Above the findings you choose between
**Voltage**, **Current** and **Loss**, and the layer.

The calculation is for direct current in this one net. What the way back through ground costs comes on top:
calculate ground as well.

### Findings of the voltage drop

<!-- help
finding/voltage/largest-drop
finding/voltage/track-current
finding/voltage/via-current
finding/voltage/load-not-connected
finding/voltage/sources-differ
finding/voltage/pin-not-on-board
finding/voltage/not-fitted
finding/voltage/property
-->

* **The largest drop**, where it is, and which track makes most of it. A wider track or a zone helps most there.
* **A track or via carries more than is sensible.** It gets warmer than the rise set under **Assumed values**. The
  finding says which width would do; for a via, add more of them.
* **No copper connects a load to a source.** Route the connection, or give that part of the net a source.
* **Two sources have different voltages.** Only the copper limits what flows between them.
* **A source or load is on a pin without a pad.** The footprint does not fit the symbol.
* **A part is not fitted**, so it is left out.
* **A value stored with a part cannot be read.** Enter it again.

## Heat

<!-- help
menu/tools/Analysis/Heat…
panel/heat
-->

How warm does the board get, and where?

1. Enter the **W** that each part turns into heat. For a regulator that is the voltage across it times its current.
2. Enter **K/W to pads** to learn how warm the part gets inside. It is R θJB or R θJC in the datasheet, not θJA.
3. Does a part have a heat sink? Enter its **K/W to air**.
4. Under **Cooling**, say how the board stands and how warm the air is.
5. Press **Calculate**.

The map shows the temperature on each layer. The loss in the copper counts as well for the nets with a source and
a load under [Voltage drop](#voltage-drop).

It is an estimate. Against published boards, most parts came out within a quarter: rather too warm with hardly any
copper around them, rather too cool on large areas. A few were further off, by up to 44 %. The report says how far
for each package. Leave a margin, and measure what matters.

Two things make it better:

* Enter **K/W to pads**, also if you only want to know how warm the board gets.
* A MOSFET in SO-8 gives its heat to the pins of the drain. Name them in the property `power` of the part, for
  example `5,6,7,8=1.5` for 1.5 W.

### Findings of the heat

<!-- help
finding/heat/hottest
finding/heat/burnt
finding/heat/part-hot
finding/heat/inside-unknown
finding/heat/warm-drop
finding/heat/part-not-on-board
finding/heat/copper-off-board
finding/heat/not-fitted
finding/heat/property
-->

* **Where the board gets warmest**, which part or net that comes from, and what would help: a larger copper area,
  vias to an area on another layer, or moving air.
* **The board does not survive this.** So much heat cannot leave it. Check the watts you entered. If they are
  right, the part needs a heat sink or much more copper.
* **A part is too warm inside.** The finding says whether the part or the board is to blame.
* **How warm a part gets inside is not known.** Enter **K/W to pads** for it.
* **A net loses more once the copper is warm.** Warm copper has more resistance.
* **A part has no pads inside the outline**, or **copper lies outside the board**: what it gives off is left out. Move
  it onto the board.
* **A part is not fitted**, so its heat is left out.
* **A value stored with a part cannot be read.** Enter it again.

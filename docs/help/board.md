# Drawing the board

Press `F2` or choose **Board** at the top. The board is made from the schematic: every part with a footprint is a
component, and every net is a set of pads to connect.

## From the schematic to the board

<!-- help
command/board-sync
-->

**Create the board** makes the first one. The components come below the outline, for you to place.

When the schematic changes later, press **Update from schematic**. It adds what is new, removes what is gone and
follows other footprints. What you placed and routed stays. The button is marked when there is something to
update.

## Select and move

<!-- help
tool/board/select
-->

* Click something, or drag around several things. `Shift` adds to the selection.
* Drag to move; the tracks at a component follow. The arrow keys move by one grid step. The grid is set under
  the drawing.
* `R` turns, `X` moves a component to the other side, `Del` deletes.
* `L` locks a component, track, via or zone. Moving, routing and automatic placement then leave it alone.
* Double-click a component to choose another footprint.

With nothing selected, **Properties** on the right shows the board itself: its size, the number of copper layers
(2, 4 or 6), the thickness, the [design rules](#design-rules-and-net-classes) and the net classes.

## Number parts by their place

<!-- help
menu/tools/Board/Number parts by their place…
-->

**Tools ▸ Number parts by their place…** numbers the parts from top to bottom and left to right, in the
schematic too. You see the new numbers first and accept or reject them.

## Layers

<!-- help
panel/layer-list
-->

The list on the left shows the layers. The eye hides one. Click a copper layer, or press `1`, `2` and so on, to
work on it. **Unrouted connections** are the thin lines between pads that still have to be joined.

## Components and nets

<!-- help
panel/component-list
panel/board-net-list
-->

**Components** shows what is placed and locked; click one to go to it. **Nets** shows how many connections of
each net are open. A check mark means that the net is done.

## Route a track

<!-- help
tool/board/route
-->

`W`, click a pad, click where the track turns, and click the pad at the other end.

* `V` makes a via and goes on at the other side. `1` … `9` choose a layer.
* `/` takes the other way around the corner. `Backspace` takes back the last piece.
* `Enter` keeps the track as it is, `Esc` drops it.

**In the way**, above the drawing, says what to do about other tracks: *Push aside* moves them, *Walk around* goes
past them, and *Ignore the rules* draws straight on. Locked ones are never moved.

The width comes from the design rules or the class of the net. Enter another in **Width**.

To move a track later, drag it with the arrow (`V`). Round corners stay round.

## Tracks with round corners

<!-- help
command/track-corners
-->

* **New tracks**: enter a **Corner radius** above the drawing before you route. It also holds for pairs and
  when you [make a track longer](#make-a-track-longer), until you empty it.
* **Tracks that are there**: select them and enter a **Corner radius** on the right. Empty it to make the corners
  sharp again. To change all tracks, press `Ctrl+A` first.
* **One corner**: drag the arc. `Alt`-click it to take the corner away.

Where there is no room for the radius, a corner gets less, and Electura says how much. A corner where another track
joins stays as it is, and so do locked tracks.

## Differential pairs

<!-- help
tool/board/pair
-->

Two nets such as those of USB have to run side by side. Say which nets are a pair in the panel
[Lengths](#equal-lengths). Then press `P`, click a pad of one of them, and draw both tracks at once. `V` makes two
vias.

## Make a track longer

<!-- help
tool/board/tune
-->

Press `U`, then press on a track and move along it: it gets meanders. They stop when the net has its length.
Above the drawing you can set that length, how far the meanders reach, and the gap between them.

## Equal lengths

<!-- help
panel/route-nets
-->

The panel **Lengths** on the right has two lists:

* **Differential pairs**: two nets, with their width and gap. Electura suggests pairs by their names.
* **Equal lengths**: groups of nets that are to be equally long, **Within** some tenths of a millimetre. Each net
  shows how much is missing. Without a **Length**, the longest net counts.

## Vias

<!-- help
tool/board/via
-->

`I`, then click a track, a pad or a zone. The via takes its net from there. Its size comes from the design rules.
While you route, `V` does the same.

## Outline

<!-- help
tool/board/outline
-->

For a rectangle, enter **Width** and **Height** on the right. For another shape press `O` and click the corners;
`Enter` closes it.

Drag a corner or an edge to change it. Double-click an edge to add a corner, `Alt`-click a corner to remove it.
Zones, cut-outs and areas to keep free work the same way.

## Round corners, cut corners and curved sides

<!-- help
command/board-corners
-->

With nothing selected, press **Round or cut corners** on the right, or click the outline. Cut-outs work the same
way.

* **Corners**: *Round (fillet)* with a **Radius**, *Cut off (chamfer)* with a **Length**, or *Sharp*. It changes all
  corners. To change only some, pick their numbers on the right or click them on the board; `Shift` picks more
  than one.
* **Sides**: choose a side and give it an **Arc** in degrees or a **Radius**. 180° is half a circle, 0° is straight,
  and a minus bends it the other way.

Or drag the round dots beside the shape: those at the corners round them, those at the sides bend them.

A corner stays round when you change the size of the board. Where a radius does not fit, the corner gets the
largest one that does, and the panel says so.

## Holes, slots and cut-outs

<!-- help
tool/board/cutout
command/cutout-round
command/cutout-slot
command/cutout-rect
-->

With nothing selected, **Corners and holes** on the right has a button for each kind. Or press `C` and choose the
**Shape** above the drawing:

* **Round**: enter the **Diameter** and click the centre.
* **Slot**: enter the **Width** and click both ends.
* **Rectangle**: enter a **Corner radius** if you want one, and click two opposite corners.
* **Free**: click the corners; `Enter` closes it.

Select one to enter its size and place on the right, or drag its squares.

These are milled out of the board. For a screw, take a [mounting hole](#mounting-holes-and-logos).

A milling tool is round, so it cannot make a sharp inner corner. **Milling tool** in the
[design rules](#design-rules-and-net-classes) is its diameter; an inner corner needs at least half of that as its
radius. The check says where a corner is too sharp, and the button **Round to …** on the right changes it.

## Copper zones

<!-- help
tool/board/zone
-->

A zone fills an area with copper of one net, most of the time ground. Press `Z`, choose the **Layer** and the
**Net** above the drawing, click the corners and press `Enter`.

The copper flows around everything of other nets and changes while you work. Copper that reaches no pad of its
net is left out. On the right:

* **Pads**: joined with *thermal bridges*, which makes soldering easier, or with *solid copper*.
* **Priority**: where zones of different nets overlap, the higher number gets the copper.
* **Clearance**: the distance to other copper, if it is to differ from the rules.

## Areas to keep free

<!-- help
tool/board/keepout
-->

`K` draws an area where something is not allowed: tracks, vias, copper of zones or components. Choose which on the
right, and on which layers.

## Mounting holes and logos

<!-- help
tool/board/footprint
-->

`H` puts a footprint on the board that is not in the schematic, such as a hole for a screw. An update from the
schematic leaves it alone.

## Text and lines

<!-- help
tool/board/text
tool/board/line
-->

`T` puts text on the board: type it above the drawing first, then click where it goes. `D` draws a line. Both are
on the silkscreen unless you choose another **Layer**.

## Design rules and net classes

With nothing selected, the panel on the right has the **Design rules**: the smallest clearance, track, drill and
so on. Rest the pointer on one to read what it means. **Fabrication files** can fill in the limits of your
[board house](fabrication.md#board-house).

A **net class** gives some nets their own track width and clearance, such as wider tracks for power. `PWR_*`
stands for all nets that begin with `PWR_`.

The [design rule check](design-rules.md) goes by these numbers.

## Teardrops

<!-- help
command/teardrops
-->

A teardrop makes a track wider where it meets a pad or a via. It keeps the joint whole when the hole is drilled a
little off its place. Choose **Teardrops** in the design rules, with *Straight sides* or *Hollow sides*, or in a net
class for its nets only. A class can also say *None*.

**Drop length** and **Drop width** are in percent of the smaller side of the pad, and **at most** limits them on
large pads. Electura makes the teardrops again after each change. Where there is no room, one gets smaller or is left
out. They are copper like any other: in the check, in zones, and in the fabrication files.

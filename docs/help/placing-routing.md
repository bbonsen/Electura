# Automatic placing and routing

Electura can place the components, route the tracks, or both. You always see the result first, and decide.
Everything you drew yourself or locked stays.

For good results, place by hand what has to be in a certain spot, such as connectors, and press `L` to lock it.

## Place and route in one go

<!-- help
menu/tools/Placement/Place and route…
dialog/autoboard
-->

**Tools ▸ Place and route…** brings a board from components beside the outline to a finished one. It needs an
outline.

* **Place**: those still beside the board, all of them anew, or none.
* **Make room**: how far a component may be moved where a track finds no way.
* **Place and move**: every component that is not locked, or only the selection.
* **Tracks you drew**: keep them, or let them be changed. You see this only when there are such tracks.

## Place components

<!-- help
menu/tools/Placement/Place components…
dialog/place
-->

**Tools ▸ Place components…** aims at short connections with few crossings and puts decoupling capacitors at
their supply pins. Components that have tracks stay.

* **Begin** with a new arrangement, or from where they are now.
* **Room for tracks**: more room makes routing easier, and the board fuller.
* **Variation**: another number gives another arrangement. Try a few.

## Route automatically

<!-- help
menu/tools/Routing/Route automatically…
dialog/autoroute
-->

**Tools ▸ Route automatically…** draws the tracks that are missing: everything, one net, or what leads to the
selection.

Tracks from an earlier automatic routing may be changed. Select one and press `L` to keep it as it is.

While it works you can press **Stop** and keep what is finished.

## Accept or reject

<!-- help
panel/proposal
-->

The result is a **proposal**. It is drawn over the board, and the panel on the right lists the changes.

* **Accept all** makes them. Take away the check mark of a change to leave it out.
* **Reject** leaves everything as it was.

One `Ctrl+Z` takes an accepted proposal back.

The [assistant](assistant.md) and the numbering by place show their changes in the same way.

## What stays open

<!-- help
panel/autoroute-left
-->

When some connections found no way, the panel **Still open** lists them, with what is in the way. Click one to see
it on the board. Then you can move a component, draw that track yourself, add two copper layers, or allow more
room, and route again.

# 3D view

<!-- help
menu/tools/Board/3D view
tool/board/view3d
panel/view3d-panel
-->

`F3` shows the board as it will be made, and `F3` or `Esc` brings you back to the drawing.

* Drag to turn. Drag with the right button, or with `Shift`, to move. Turn the wheel to zoom.
* `1` looks from above, `2` from below, `3` at an angle. `F` fits the board in the window.
* **Show**, on the right, hides components, silkscreen, solder mask, copper or the board.

A component has a detailed model when there is one on your computer, and else a simple shape of the size of its package.
The panel says how many have which.

## Detailed models

[KiCad's libraries](library.md#all-of-kicads-libraries) bring models for most packages. For another one, select the
component and press **STEP file…** under *3D model*. Many makers offer such a file on the page of the part.

* **Shift** and **Turn** put the model in its place on the pads.
* **Simple body** goes back to the plain shape, and **Reset** to the model the footprint came with.

A change goes for all components with that footprint. The file stays on this computer: the project keeps only its name, so
someone else sees a simple shape until they have the file as well.

## Heights and collisions

Click a component to see its **Height**. Electura begins with the usual height for the package. Enter the one from
the datasheet when it matters.

**Collisions** at the top of the panel lists components that are in each other's way, such as one that is too high
for the module above it. Click one to go there.

## For an enclosure

<!-- help
menu/file/export/Board as STEP (3D)
-->

**Export STEP…** saves the board with its components as solids, detailed ones where there is a model.
Most programs for mechanical design read that file. Check the heights first: the enclosure will be made to them.

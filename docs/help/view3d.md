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

The bodies are simple shapes of the size of each package. They are not models of one maker's part.

## Heights and collisions

Click a component to see its **Height**. Electura begins with the usual height for the package. Enter the one from
the datasheet when it matters.

**Collisions** at the top of the panel lists components that are in each other's way, such as one that is too high
for the module above it. Click one to go there.

## For an enclosure

<!-- help
menu/file/export/Board as STEP (3D)
-->

**Export STEP…** saves the board with its components as solids. Most programs for mechanical design read that
file. Check the heights first: the enclosure will be made to them.

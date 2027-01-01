# First steps

You make a small board here: a 555 timer that lets two lights blink in turn. The schematic is there
already. At the end you have the files a board house asks for.

Keep this page open beside the drawing. On a small window it takes the place of the lists on the left.

## Open the example

Choose **File ▸ Open the example (555 blinker)**. It opens in a tab of its own, so nothing you had open is
lost.

You see the sheet *Main*. The list **Sheets** on the left shows that it has two sub-sheets, *LED A* and
*LED B*. They are the same drawing, used twice.

* Turn the wheel to zoom. Hold `Space` and drag to move the sheet. `F` fits it in the window.
* Double-click a block to look inside; `U` brings you back up.
* Click a part to see its value, footprint and part number on the right.

## Change something, and take it back

1. Click the resistor `R2`, 47k. It sets how fast the lights blink.
2. Change **Value** on the right to `100k` and press `Enter`.
3. Press `Ctrl+Z`. The value is 47k again. Everything you do in Electura can be taken back like this.

Want to draw something yourself? Press `A` to add a part, `W` to draw a wire, `Esc` to stop.
[Drawing the schematic](schematic.md) has the rest.

## Look at the check

**Check** at the top right has a green mark: the schematic has no findings. The check runs all the time.

Try it: click a wire and press `Del`. The mark changes. Press **Check** to open the list under the drawing, and
click a finding to go to its place. Then press `Ctrl+Z`.

## Make the board

1. Press `F2`, or choose **Board** at the top.
2. Press **Create the board**.

There is now an empty board of 45 × 35 mm with the 11 components below it. The thin lines show which pads
belong together. The check has 31 errors, which is right: nothing is on the board or connected yet.

## Place and route

Choose **Tools ▸ Place and route…** and press **Place and route**. After a moment you see the result in thin
lines over the board, with a summary on the right. Nothing has changed yet.

Press **Accept all**. The components and tracks are on the board, and the check says *The board meets its
design rules*. If you don't like it, `Ctrl+Z` takes all of it back in one step.

By hand you go like this: drag a component to its place, `R` turns it. Then `W`, click a pad, click where the
track turns, and click the pad it goes to. See [Drawing the board](board.md).

## Look at it from all sides

`F3` shows the board in 3D. Drag to turn it. `F3` again brings you back.

## Choose a board house

Choose **File ▸ Fabrication files…**.

1. Choose the **Board house** at the top. If yours is not in the list, take *Other board house*.
2. Read what the check says. For this example there is one warning: the parts have no order numbers. That
   matters only when the board house also puts the parts on.
3. Look at the picture. It is read back from the files themselves, so what you see is what is in them. Switch
   layers on and off at the right, and look **From below** too.

## Save the files

Press **Save everything in one archive**, or **Save** next to one file. The line under each file says where it
goes on the web site of the board house. Electura sends nothing: you upload the files yourself.

Before you order a board of your own, open **Not confirmed: look at this yourself** in that window, and compare
the footprints with the datasheets of your parts.

## Keep your project

`Ctrl+S` saves the project as a file ending in `.electura`. See [Projects, tabs and files](files.md).

## And then

* Begin one of your own with **File ▸ New project**, and [choose parts](parts.md) for it.
* See what a hundred of them would cost: [Cost of the parts](parts.md#cost-of-the-parts).
* Make a second product from the same schematic: [Board configurations](configurations.md).

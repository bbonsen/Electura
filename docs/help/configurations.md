# Board configurations

<!-- help
menu/tools/Products/Board configurations…
dialog/configurations
panel/configuration
-->

One schematic can give several products: a large and a small board, or the same board with some parts not
fitted. Each product is a **configuration**. It has a name, a layout, and a list of what is fitted.

**File ▸ Open the example with two layouts** shows three: *Standard*, *Small*, and *Small, no lights*.

## Make one

1. Choose **Tools ▸ Board configurations…**.
2. Press **Add a configuration…** and give it a name.
3. Choose its **Layout**: an existing one that it shares, a new one that begins as a copy, or a new and empty one.

What the project was so far becomes the first configuration.

Values and part numbers are the same in all configurations. Only the layout and what is fitted differ. When a KiCad
project says otherwise, the import tells you for which parts.

## Choose what is fitted

The table in that window has a row for every component and a column for every configuration.

* ✓ is fitted, ✕ is not. Click a mark to change it. Tick rows to change several at once.
* **Only differences** hides the rows that are the same everywhere.

*Do not fit*, in the panel **Properties**, does the same for the configuration in view. *Leave out of this layout*
goes further: the component is not on that board at all, and nothing asks for it.

## Work on one

<!-- help
command/next-configuration
-->

Click a configuration in the list on the left. The sheets and the board now show that one. What you place and
route changes its layout, and so every configuration that shares the layout.

After a change in the schematic, one button in the window updates all layouts.

[Fabrication files](fabrication.md), [cost](parts.md#cost-of-the-parts) and [printed
sheets](import-export.md#sheets-as-pdf-or-svg) ask which configuration you mean.

# Projects, tabs and files

A project is one file, ending in `.electura`. It has the schematic, the board, the symbols and footprints it
uses, and everything you entered. You can send that file to someone else and nothing is missing.

## The window

* At the top: **Schematic** and **Board**, undo and redo, the check, and the menus **File**, **Tools** and
  **Help**. On a Mac the menus are in the menu bar too.
* Under that: a tab for every open project.
* On the left: lists of what is in the design. On the right: what you can change about the selection.
* Beside the drawing: the tools. Rest the pointer on one to see its name and key.
* Under the drawing: what the tool in hand expects, the grid and the findings of the check.

## New, open and save

<!-- help
menu/file/project/New project
menu/file/project/Open…
menu/file/project/Open the example (555 blinker)
menu/file/project/Open the example with two layouts
menu/file/project/Save
menu/file/project/Save as…
-->

| In the menu File | Does |
|---|---|
| New project | Opens an empty project in a new tab |
| Open… | Opens an `.electura` file in a new tab |
| Open the example (555 blinker) | The example of [First steps](first-steps.md) |
| Open the example with two layouts | The same circuit as three products, see [Board configurations](configurations.md) |
| Save | Writes the project to its file |
| Save as… | Writes it to another file |

In a browser, saving downloads the file, because a web page may not write to your disk.

Files of other programs come in under **Import**, see [Import and export](import-export.md).

## Tabs

<!-- help
menu/file/project/Close project
command/next-project
command/previous-project
-->

Every project has a tab, with its own undo, view and talk with the assistant. A dot on the tab means: not
saved to a file yet. `Ctrl+Tab` goes to the next one. A browser may keep `Ctrl+Tab`, `Ctrl+N` and `Ctrl+W` for
itself; then use the menu and the tabs.

**Close project** asks first when something is not saved.

What is open stays in Electura when you quit, also without a file, and is there again the next time. That is
not a backup: save your work to a file.

## Undo

<!-- help
command/undo
command/redo
-->

`Ctrl+Z` takes back the last change and `Ctrl+Shift+Z` brings it again. This holds for everything that
changes the project, large steps too: a whole automatic routing is one step.

## Find a command by name

<!-- help
dialog/palette
-->

`Ctrl+Shift+P` opens a list of everything Electura can do at that moment. Type a part of the name and press
`Enter`.

## Light and dark

<!-- help
command/theme
command/fit
-->

The button at the far right switches between light and dark. Electura remembers it.

`F` fits the whole drawing in the window.

## Help

<!-- help
menu/help/pages/Help for what you are doing
menu/help/pages/First steps
menu/help/pages/All pages
menu/help/pages/Keys
menu/help/pages/Search the help…
dialog/help
-->

`?` opens the help on the page for what you are doing: the tool in hand, the panel or the window that is
open. Press it again to close the help. A question mark in a window or next to a finding leads to its page too.

The field at the top of the help searches all pages. The pages are part of the app and need no internet.

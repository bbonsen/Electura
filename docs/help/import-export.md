# Import and export

Import and export are in the menu **File**. When something could not be carried over, Electura lists it. Read that
list, and look at the result before you order boards.

## KiCad

<!-- help
menu/file/import/KiCad project (a folder)…
menu/file/import/KiCad schematic…
menu/file/import/KiCad board (replaces the board)…
menu/file/import/KiCad net classes and design rules…
menu/file/export/KiCad project (all files)
menu/file/export/KiCad schematic (.kicad_sch)
menu/file/export/KiCad board (.kicad_pcb)
menu/file/export/Netlist for KiCad PCB (.net)
dialog/kicad
-->

**KiCad project (a folder)…** is the best way in: choose the folder, and you get the schematic with its sub-sheets,
the boards, the design rules and the net classes. It opens in a new tab.

**KiCad project (all files)** is the way out. Keep the files together in one folder.

What Electura does not know on a board, it keeps and gives back to KiCad.

Lines, shapes, text boxes, tables and pictures on the sheets come along and go back. Pictures have to be PNG or JPEG,
at most 5 MB each and 25 MB together, and no larger than 10,000 points wide or high and 25 million points in all.
Others are named and left out. Electura keeps only the picture itself, without notes in the file such as where a
photo was taken.

A variant of KiCad becomes a [configuration](configurations.md). When a variant also gives a part another value or
part number, Electura names it and gives it back to KiCad, but does not use it: the parts list has the usual value.

Each piece also goes by itself:

| In the menu File | Does |
|---|---|
| KiCad schematic… | Opens a schematic as a new project. Choose the top sheet and its sub-sheets together |
| KiCad board (replaces the board)… | Puts a `.kicad_pcb` in the place of the board you have |
| KiCad net classes and design rules… | Takes only the rules from a project |
| KiCad schematic (.kicad_sch) | Saves the sheets |
| KiCad board (.kicad_pcb) | Saves the board |
| Netlist for KiCad PCB (.net) | Saves what is connected to what, to draw the board in KiCad |

Libraries of KiCad: see [Your own components](library.md#all-of-kicads-libraries).

## Eagle

<!-- help
menu/file/import/Eagle schematic and board…
menu/file/import/Eagle board (replaces the board)…
menu/file/import/Eagle library…
menu/file/export/Eagle schematic and board (.sch, .brd)
menu/file/export/Eagle library of this project (.lbr)
dialog/formats
-->

Files of Eagle 6 and newer can be read. Choose the `.sch` and its `.brd` together. Older files have to be saved in a
newer version first.

Electura also writes both files, and a library (`.lbr`) of what the project uses. They were checked with KiCad's
import of Eagle files, not yet in Eagle itself.

## Altium

<!-- help
menu/file/import/Altium schematic and board…
menu/file/import/Altium library…
menu/file/export/Altium project (.PrjPcb, .SchDoc, .PcbDoc)
-->

Choose the `.PrjPcb` together with its `.SchDoc` sheets and `.PcbDoc` boards, or a sheet or a board alone. Libraries
are `.SchLib` and `.PcbLib`. Boards in the text form and `.IntLib` files cannot be read.

Nobody has opened an exported project in Altium Designer yet. If you do, please tell us how it went.

## Sheets as PDF or SVG

<!-- help
menu/file/export/Sheets as PDF or SVG…
dialog/plot
-->

**File ▸ Sheets as PDF or SVG…** makes drawings of the sheets to print or to send. Choose the paper (A4 to A0, Letter
or Tabloid), colours or black only, all sheets or the one on screen, and fill in the **Title block**. It is saved
with the project.

Print the PDF from any PDF reader at its actual size.

## Lists and 3D

* [Parts lists](parts.md#parts-lists): CSV for a spreadsheet or for JLCPCB
* [Fabrication files](fabrication.md): Gerber, drill files and placement, or IPC-2581
* [STEP](view3d.md#for-an-enclosure): the board as solids, for an enclosure

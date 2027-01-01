# Choosing parts

## The library

<!-- help
dialog/picker
-->

`A` opens the component library: more than 1,200 symbols that come with Electura, and your own. Type what you need, such as
`opamp` or `nmos`, or choose a group on the left. `Enter` places the one that is marked.

These symbols are general. For a real part you still choose a value, a footprint and a part number, in the
panel on the right.

With [KiCad's libraries](library.md#all-of-kicads-libraries) the search finds more than 20,000 others.

Your own components stand under *My components*. How to make them is in [Your own components](library.md). Approved
parts of a [company or team](team-library.md) come first.

## Suppliers

<!-- help
dialog/supplier-key
-->

**Suppliers** at the top of the library looks for parts on sale at LCSC, Mouser and Digi-Key, with stock and
prices. Tick the ones to ask, type, and press `Enter`.

* **LCSC** needs no key. Its parts bring a symbol and a footprint from the EasyEDA library. Compare both with the
  datasheet.
* **Mouser** and **Digi-Key** need a key of your own, which they give for free. Press **Key…** to enter it and to
  read how to get one. You choose the symbol and the footprint for their parts; Electura shows what fits.

What you type goes to the services you ticked, and only when you press `Enter`. The desktop app keeps a key in
the key store of your computer. In a browser it is gone when you reload the page.

To find an order number for a part that is in the drawing, select it and press the magnifying glass next to
**MPN**.

## Footprints

<!-- help
dialog/footprints
-->

A footprint is the pattern of pads on the board. Press the magnifying glass next to **Footprint** to choose
one. Those that fit the pins of the part come first. Electura has more than 700 standard packages; they follow the
names and sizes of KiCad. Always compare with the datasheet before you order boards.

If yours is not there, look in [KiCad's libraries](library.md#all-of-kicads-libraries), or
[draw it](library.md#the-footprint-editor).

## Parts lists

<!-- help
menu/file/export/Bill of materials (.csv)
menu/file/export/BOM for JLCPCB assembly (.csv)
-->

**File ▸ Bill of materials (.csv)** saves a list of all parts for a spreadsheet. **BOM for JLCPCB assembly**
has the columns that JLCPCB asks for. Parts with *Do not fit* are left out. The lists are also part of the
[fabrication files](fabrication.md).

## Cost of the parts

<!-- help
menu/tools/Parts/Cost of the parts…
dialog/cost
-->

**Tools ▸ Cost of the parts…** says what the parts of a number of boards cost.

1. Enter how many **Boards** you want.
2. Tick the suppliers and press **Ask for prices**, or read a price list of your own.
3. Look at the lines that are marked: no part number, no price, or not enough in stock.

A larger number is bought when that costs less, or when the supplier sells no fewer. Different currencies are
not added up. A part needs a part number before anyone can be asked; **Choose a part…** finds one.

A price list is a CSV file with the columns `mpn`, `quantity` and `price`. It may also have `currency`,
`supplier`, `number`, `minimum`, `multiple` and `stock`.

Prices are not stored in the project. Mouser's prices are left out of saved files because of its terms.

# A library for your company or team

Many companies keep a list of parts that may be used, with their own part numbers. Electura reads such a list. Its
parts come first when you search for a component, and parts in a design that are not in it, or are no longer as it
has them, get a mark.

Electura only reads the library. Who may change it, and how, you arrange where it is kept.

## Use a library

<!-- help
menu/file/import/Library of a company or team…
menu/tools/Library/Refresh the library
dialog/team-library
command/team-library
-->

Choose **File ▸ Library of a company or team…** and say where it is:

* **A shared folder**, on a server or one that a service keeps the same on all computers. See
  [what goes in it](#a-library-in-a-folder).
* **A git repository** with the same files. Electura keeps a copy and follows the main branch. Desktop app only; it
  needs git on your computer.
* **A database**: an SQLite file, or the `.kicad_dbl` file by which KiCad uses one. Desktop app only.
* **A web service** in the format of KiCad's HTTP libraries. See [below](#a-web-service).

Before anything is fetched from an address, the app shows it and asks whether you agree. If a token is needed, the
window asks for it. The desktop app keeps it in the key store of your computer, never in a project. In a browser it is
gone when you close the page.

**Tools ▸ Refresh the library** reads it again and says what is new, changed or gone. Electura does this only when
you ask.

Your computer keeps the last copy. When the library cannot be reached you work on with that; the window says when it
was read. One library can be in use at a time. **Stop using it…** deletes the copy and the token of a web service, not the
library. A token for a git repository stays, as [versions](versions.md) use the same one.

In the component library its groups stand at the top, on the left. A part is placed with its number, value, footprint
and all other fields. A part that is not approved is not offered.

## Parts against the library

<!-- help
menu/tools/Library/Parts against the library
panel/team
-->

**Tools ▸ Parts against the library** opens the list at the bottom. It is kept up to date while you draw. On the sheet
these parts have a small round mark; *Marks on the sheet* turns that off.

Click a line to go to the part, and again for the next one it is about.

* **Bring in line…** makes the part what the library says. You see every change first and can leave some out. It is one
  step for undo.
* **Bring all in line…** does that for all parts that have a number in the library.
* **Choose a part…** lets you pick an approved part in its place.

Nothing in a design changes by itself, also not after a refresh.

### Not from the library

<!-- help
finding/team/not-in-library
-->

The part has no part number, and no approved part has its manufacturer's part number. Choose one, or ask for the part
to be added to the library.

### Without its number

<!-- help
finding/team/without-number
-->

The library has a part with this manufacturer's part number, but the part in the design does not have your own number.
**Add the number…** fills it in, together with the other fields.

### A number the library does not have

<!-- help
finding/team/unknown-number
-->

There may be a typing mistake in the number, or the part was taken out of the library. If a web service could not give
the part, the window of the library says so under its remarks.

### Not approved

<!-- help
finding/team/not-approved
-->

The library has this part, but its status is not one that means approved, such as `obsolete`. Choose another.

### Different from the library

<!-- help
finding/team/differs
-->

Something in the design is not what the library says: the value, the footprint, a field, or the drawing of a symbol or
footprint that the library brings itself. Either it changed in the library since the part was placed, or someone
changed it here. The line names what differs. What the library says nothing about is not compared.

## Choose an approved part

<!-- help
dialog/team-part
command/team-choose
-->

Select parts on the sheet, press `Ctrl+K` and choose *Choose an approved part for the selection*. Type a number, a value or
words; `Enter` takes the one that is marked. You see what changes before it does. Parts need a reference such as `R7`
first; with `R?` they cannot be told apart.

## A library in a folder

The folder needs one file, `parts.csv`: a table with a part on each line, as a spreadsheet saves it. **Save
parts.csv…** in the window makes one from the design that is open.

| Number | Name | Symbol | Footprint | Value | MPN | Manufacturer | Status |
|---|---|---|---|---|---|---|---|
| R-0001 | Resistor 10k 1 % | builtin:R | R_0603_1608Metric | 10k | AB-10K | Example | approved |

* **Number** is your own part number and the only column that must be there. Each number may stand there once.
* **Symbol** is `builtin:` with the name of one that comes with Electura, or `Library:Name` as in KiCad.
* **Footprint** is the name of a standard one, or `Library:Name`.
* **Status**: empty, `approved`, `active`, `released` and the like mean that a part may be used. Any other word means
  that it may not.
* **Category** makes the groups in the component library. Several tables in a folder `parts` make a group each.
* *Description*, *Keywords*, *Datasheet* and order numbers are known too. Every other column becomes a field of the
  part under its own title.

Symbols of your own go in a folder `symbols` as `.kicad_sym` files, footprints in `footprints` as `.pretty` folders. A
file `symbols/Ours.kicad_sym` is the library `Ours` in the column *Symbol*. Other names are looked for in
[KiCad's libraries](library.md#all-of-kicads-libraries) on your computer. A symbol that is nowhere is named, and
nothing else is put in its place.

A file `library.json` gives the library a name. It can also say what your columns are called and which words mean
approved:

```
{
  "name": "Example Works",
  "columns": { "number": "Article", "status": "Release" },
  "approved": ["free for use"]
}
```

An SQLite file can take the place of the table: its tables are read in the same way. With a `.kicad_dbl` file
beside it, Electura takes the tables and columns that file names.

## A web service

Companies with a parts system often have a service that gives KiCad its parts. Give Electura the address KiCad has as
`root_url`, with the version, such as `https://parts.example.com/kicad-api/v1`. The address must begin with `https://`, unless
the service runs on your own computer.

Electura asks for all parts at once, so that they can be searched and are there without a connection. With thousands
of parts that takes a while; you see how far it is and can stop. If a list cannot be read, the copy you have stays as it
is.

* The part number is the field *Part number* or one with a similar name, else the id in the service.
* The service names symbols and footprints but does not bring them. They come from Electura or from
  [KiCad's libraries](library.md#all-of-kicads-libraries) on your computer.
* A browser can only use a service that takes requests from web pages. The desktop app has no such limit.

For a database on a server, such as PostgreSQL or MySQL, put such a service in front of it, or save its parts to a table
in a shared folder.

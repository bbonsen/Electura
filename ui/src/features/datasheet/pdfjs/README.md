# pdf.js

Mozilla's reader for PDF files, from the npm package `pdfjs-dist` 6.5.438, folder `legacy/build`.
Licence: Apache-2.0, see `LICENSE`. The two files are unchanged:

| File | Size |
|---|---|
| `pdf.min.mjs` | 537,769 bytes |
| `pdf.worker.min.mjs` | 1,327,591 bytes |

They are loaded only when a datasheet is opened. Nothing is fetched while the app runs.

Left out, to keep the app small: the decoders for JPEG 2000 and JBIG2 pictures, the tables for old
Asian encodings, and the replacements for fonts that a PDF names but does not hold. Scanned pages can
stay blank because of that; text in a font that is not in the file is drawn with one of the system.

To update: take the same two files and the licence from the newer package, check the archive against the
sum in the npm registry, change the version and sizes here, and run `npm test`.

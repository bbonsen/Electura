// Everything a datasheet gives without a model: read(sheet) goes through its pages and returns
// { count, part, sets, packages, empty, pictured, clockwise }.
//
//   part      { name, description }, each { value, place } as far as page 1 gives them
//   sets      the pins, one set for each package or group of packages: sets.js
//   packages  sizes of packages and their pads: dims.js
//   empty     pages without any text, which a model can read as pictures only
//   pictured  pages that speak of the size or the pins of a package but have it in a picture
//   clockwise where it says that the pins are counted clockwise, seen from above, or null

import { pinTables, pinDrawings, maybePins, maybeDrawing, contents } from './pins.js';
import { pinSets } from './sets.js';
import { dimsOn, maybeDims, packages } from './dims.js';
import { packageIn } from './names.js';
import { around } from './words.js';

/** A page break is a good moment to let the window breathe. */
const breathe = () => new Promise((r) => setTimeout(r));

export async function read(sheet, { name = '', onPage = () => {}, signal = null } = {}) {
  const tables = [], drawings = [], parts = [], empty = [], speaks = [];
  let first = null, clockwise = null;
  for (let n = 1; n <= sheet.count; n++) {
    signal?.throwIfAborted();
    if (n % 5 === 1) { onPage(n); await breathe(); }
    const page = await sheet.page(n);
    if (n === 1) first = page;
    if (page.words.length < 12) { empty.push(n); continue; }
    clockwise ||= countedClockwise(page);
    const [t, w, d] = [maybePins(page), maybeDrawing(page), maybeDims(page)];
    if (!contents(page) && page.lines.some((l) => l.text.length < 90 && /package (outline|dimensions?|drawing)|land(ing)? pattern|pin-?out|pin (configuration|assignment|connection)s?/i.test(l.text))) speaks.push(n);
    if (!t && !w && !d) continue;
    // One page that cannot be made out must not stop the others.
    try {
      const drawn = await sheet.drawn(n);
      if (t) tables.push(...pinTables(drawn));
      if (w) drawings.push(...pinDrawings(drawn));
      if (d) parts.push(...dimsOn(drawn));
    } catch (err) { console.warn(`Page ${n} of the datasheet:`, err); }
  }
  const sets = pinSets(tables, drawings), sizes = packages(parts);
  const used = new Set([...sets.flatMap((s) => s.pins.flatMap((p) => p.places.map((x) => x.page))), ...parts.map((p) => p.page)]);
  return { count: sheet.count, part: partOn(first, name), sets, packages: sizes, empty, pictured: speaks.filter((n) => !used.has(n)), clockwise };
}

/** Nearly every package counts its pins counterclockwise from above, and so do the footprints here. */
function countedClockwise(page) {
  const at = page.lines.findIndex((l) => /(?<!(counter|anti)[- ]?)\bclockwise\b/i.test(l.text));
  if (at < 0) return null;
  const line = page.lines[at];
  const near = page.lines.slice(Math.max(0, at - 1), at + 2).map((l) => l.text).join(' ');
  if (!/\bpins?\b|\bpads?\b/i.test(near) || !/number|count/i.test(near)) return null;
  return { page: page.n, box: around(line.words), text: line.text };
}

/** The name of the part and what it is, from the largest words on page 1. */
function partOn(page, file) {
  if (!page) return {};
  const place = (p) => ({ page: page.n, box: [p.x, p.y, p.w, p.h], text: p.text });
  // The name of the file often begins with the part.
  const bare = (t) => t.toLowerCase().replace(/[^a-z0-9]/g, '');
  const known = (t) => bare(t).length > 3 && (bare(file).startsWith(bare(t)) || bare(t).startsWith(bare(file.replace(/\.pdf$/i, '')) || '-'));
  const names = page.words.map((w) => ({ ...w, text: w.text.replace(/[,;:/]+$/, '') })).filter((w) => w.turn === 0 && /^[A-Z0-9][A-Z0-9a-z/+-]{3,}$/.test(w.text) && /[A-Z]/.test(w.text) && /\d/.test(w.text) && !packageIn(w.text) && !/^(\d+-?(bit|pin|v|a|mm|khz|mhz)|rev|rohs|iso\d)/i.test(w.text))
    .map((w) => ({ w, score: w.size - w.y / 60 + (known(w.text) ? 8 : 0) })).sort((a, b) => b.score - a.score);
  const name = names[0]?.w;
  const out = {};
  if (name) out.name = { value: name.text, place: place(name) };
  const lines = page.lines.flatMap((l) => l.phrases).filter((p) => p.y < page.height * 0.5 && p.text.length > 12 && p.text.length < 120 && /[a-z]{3}|[A-Z]{4}/.test(p.text) && !/^(www|http|©|data ?sheet|order|document|rev|features|benefits|pin |applications|(general )?description|ordering|product |mechanical|top view|absolute|maximum ratings|table of|contents)/i.test(p.text) && !/\b(rev(ision)?|january|february|march|april|may|june|july|august|september|october|november|december|publication order)\b.*\d/i.test(p.text));
  const head = lines.map((p) => ({ p, score: p.words[0].size - p.y / 60 })).sort((a, b) => b.score - a.score)[0]?.p;
  if (head) out.description = { value: head.text, place: place(head) };
  return out;
}

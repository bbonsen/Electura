// The size of a package and of its pads, from the text of a datasheet and without a model.
//
// Makers give them in four ways, and each has its own reader here:
//   - a table of dimensions with letters (A, b, D, E1, e, L …), as JEDEC has them;
//   - a table of the pads with letters (C, X, X1, Y, Y1);
//   - a drawing of the pads with "8X (1.55)" at them;
//   - a drawing with bare numbers. Those are only taken when they fit together: the outer distance less two
//     pads must be the inner distance, the pitches and one pad must be the length of the row.
//
// The result is a list of packages: { name, family, kind, pins, page, fields, notes }. A field is
// { value, doubt?, place: { page, box, text } } with the names and units of the footprint wizard.

import { ruledTables, openTable } from './grid.js';
import { packageIn, packagesIn } from './names.js';
import { around, plain } from './words.js';
import { contents } from './pins.js';

const round = (v, n = 3) => Math.round(v * 10 ** n) / 10 ** n;
const near = (a, b, tol) => Math.abs(a - b) <= tol;

/** Could a page have dimensions of a package? By its words. */
export function maybeDims(page) {
  if (contents(page)) return false;
  const text = plain(page.lines.map((l) => l.text).join('\n'));
  return /package (outline|dimension|information|drawing)|land pattern|board layout|pad layout|footprint|mechanical (data|case|drawing)|outline dimension|dimensions? (are )?in (mm|millimet)|recommended (pcb|solder)/i.test(text)
    && (text.match(/\d\.\d/g) || []).length > 3;
}

// ---- which package a place on a page is about ----------------------------------------------------------

/** Names of packages on a page with their height on it; the code of a drawing, such as D0008A, gives the pins. */
function mentions(page) {
  const out = [];
  let code = 0;
  for (const l of page.lines) for (const p of l.phrases) {
    const c = /^[A-Z]{1,4}(\d{4})[A-Z]$/.exec(p.text);
    if (c) code = +c[1];
  }
  for (const l of page.lines) {
    if (l.text.length > 160) continue;
    for (const p of l.phrases) {
      for (const pack of packagesIn(p.text)) {
        const pins = pack.pins || (code && code < 400 ? code : 0);
        out.push({ ...pack, pins, name: pack.pins || !pins || /^(SOT|TO|SC|SOD|DO)-/.test(pack.name) ? pack.name : `${pack.word}-${pins}`, y: p.y, x: p.x, text: p.text, box: [p.x, p.y, p.w, p.h] });
      }
    }
  }
  return out;
}

/** The mention that is nearest above a place, else the first of the page. */
function mentionFor(list, y, slack = 24) {
  const above = list.filter((m) => m.y <= y + slack);
  const pool = above.length ? above : list;
  // Of several at about the same height, one that says how many pins.
  const last = pool.at(above.length ? -1 : 0);
  return pool.find((m) => m.pins && m.family === last?.family && Math.abs(m.y - last.y) < 60) || last || null;
}

// ---- tables with letters --------------------------------------------------------------------------------

const NUMBER = /^[-−]?\d*\.?\d+$/;
const EMPTY = /^[-–—−\s]*$/;
const valueIn = (text) => { const m = /(\d*\.\d+|\d+)/.exec(plain(text).replace(/\s*(bsc|ref|typ|basic|nom)\.?\b.*/i, '')); return m ? +m[1] : null; };

/** A table of dimensions as { letters: Map letter → { min, typ, max, place } }, or null. */
function letters(page, table) {
  const rows = table.rows.filter((r) => r.some((c) => c.text));
  const at = rows.findIndex((r) => r.some((c) => /^(dim(ension)?s?|symbols?|ref\.?|sym)\b/i.test(plain(c.text))));
  const heading = rows.slice(0, Math.max(at + 1, 1) + 2).filter((r, i) => i <= at || !r.some((c) => NUMBER.test(plain(c.text))));
  if (at < 0) return null;
  const width = rows[0].length;
  const key = rows[at].findIndex((c) => /^(dim(ension)?s?|symbols?|ref\.?|sym)\b/i.test(plain(c.text)));
  const titles = Array.from({ length: width }, (_, c) => heading.map((r) => plain(r[c].text)).join(' '));
  const inches = (t) => /inch/i.test(t) && !/mm|millimet/i.test(t);
  // One unit for each column: from its own heading, else from what the page says.
  const cols = { min: -1, typ: -1, max: -1, one: -1 };
  for (let c = 0; c < width; c++) {
    if (c === key || inches(titles[c])) continue;
    const t = titles[c];
    if (cols.min < 0 && /\bmin/i.test(t)) cols.min = c;
    if (cols.max < 0 && /\bmax/i.test(t)) cols.max = c;
    if (cols.typ < 0 && /\b(typ|nom)/i.test(t)) cols.typ = c;
    if (cols.one < 0 && /\b(value|dimension|mm)\b/i.test(t) && !/\b(min|max|typ|nom)/i.test(t)) cols.one = c;
  }
  if (cols.min < 0 && cols.max < 0 && cols.typ < 0 && cols.one < 0) return null;
  const only = titles.some(inches) && !titles.some((t) => /mm|millimet/i.test(t));
  if (only) return null;
  const out = new Map();
  for (const r of rows.slice(at + 1)) {
    const letter = plain(r[key].text).replace(/\s*\(.*?\)/g, '').trim();
    // "D1/E1" gives both.
    const names = (letter.split(/\s/)[0] || '').split('/').filter((n) => /^[A-Za-z]{1,2}\d?$/.test(n));
    if (!names.length || names.every((n) => out.has(n))) continue;
    const get = (c) => (c < 0 || EMPTY.test(r[c].text) || /°/.test(r[c].text) ? null : valueIn(r[c].text));
    let [min, typ, max, one] = [get(cols.min), get(cols.typ), get(cols.max), get(cols.one)];
    // "1.27 BSC" stands over all columns of the unit.
    if (cols.min >= 0 && r[cols.min] === r[Math.max(cols.max, cols.typ)]) { typ = min ?? max; min = max = null; }
    if (typ == null && one != null) typ = one;
    if (min == null && typ == null && max == null) continue;
    const cells = [r[key], ...Object.values(cols).filter((c) => c >= 0).map((c) => r[c])].filter((c) => c.words.length);
    const place = { page: page.n, box: around(cells), text: [...new Set(cells)].map((c) => c.text).join(' ') };
    for (const n of names) if (!out.has(n)) out.set(n, { min, typ, max, place });
  }
  return out.size >= 3 ? { letters: out, y: table.y1, box: [table.x1, table.y1, table.x2 - table.x1, table.y2 - table.y1] } : null;
}

const mid = (d) => (d == null ? null : round(d.typ ?? (d.min != null && d.max != null ? (d.min + d.max) / 2 : null) ?? d.max ?? d.min));

/** The letters of the old Motorola drawings mean something else than those of JEDEC. */
function renamed(map, kind) {
  if (map.has('e') || map.has('E') || !map.has('G')) return map;
  const names = kind === 'dip' ? { A: 'D', B: 'E1', C: 'A', D: 'b', G: 'e', L: 'E' } : { A: 'D', B: 'E1', C: 'A', D: 'b', G: 'e', K: 'L', S: 'E', H: 'A1' };
  return new Map([...map].filter(([k]) => names[k]).map(([k, v]) => [names[k], v]));
}

const field = (value, place, doubt) => ({ value: round(value), place, ...(doubt ? { doubt } : {}) });

/** The body, the pitch and the height of a table with letters. */
function bodyFields(pack, map) {
  const f = {};
  const put = (key, d, doubt) => { const v = mid(d); if (v != null && v > 0) f[key] = field(v, d.place, doubt); };
  const [D, E, D1, E1] = ['D', 'E', 'D1', 'E1'].map((k) => map.get(k));
  put('pitch', map.get('e'));
  if (pack.kind === 'quad' && D1 && E1 && !/QFN/.test(pack.family)) { put('bodyW', D1); put('bodyL', E1); }
  else if (pack.kind === 'quad' || pack.kind === 'grid') { put('bodyW', D); put('bodyL', E || D); }
  else {
    // Across is the smaller of E and E1, whichever the maker calls the body.
    put('bodyW', E1 && E ? (mid(E1) < mid(E) ? E1 : E) : E1 || E);
    put('bodyL', D);
  }
  if (pack.kind === 'quad' || pack.kind === 'dual') { put('epW', pack.kind === 'quad' ? map.get('D2') : map.get('E2') || map.get('E3')); put('epL', pack.kind === 'quad' ? map.get('E2') : map.get('D2') || map.get('D3')); }
  const A = map.get('A');
  if (A && (A.max ?? A.typ)) f.height = field(A.max ?? A.typ, A.place);
  if (pack.kind === 'grid') put('padWidth', map.get('b'), 'This is the size of the ball; the pad is often a little smaller.');
  return f;
}

/**
 * Pads for a package of which only the size is known, in the way of IPC-7351 at its middle density:
 * room for solder at the toe, the heel and the side of each lead, and for the tolerances of part and board.
 */
export function landFor(pack, map) {
  const range = (d, spread) => (d ? { min: d.min ?? (d.typ ?? d.max) - spread, max: d.max ?? (d.typ ?? d.min) + spread } : null);
  const flat = /DFN|QFN/.test(pack.family);
  const span = (d) => range(d, 0.05);
  const lead = range(map.get('L'), 0.1), width = range(map.get('b'), 0.05), pitch = mid(map.get('e'));
  const E = span(map.get('E')), D = span(map.get('D'));
  if (!lead || !width || !E || !pitch || !(pack.kind === 'dual' || pack.kind === 'quad')) return null;
  const [toe, heel, side] = flat ? [0.3, 0, -0.04] : pitch > 0.625 ? [0.35, 0.35, 0.03] : [0.35, 0.35, -0.02];
  const board = 0.1, place = 0.05;
  const row = (L) => {
    const cl = L.max - L.min, ct = lead.max - lead.min;
    const sMin = L.min - 2 * lead.max, sMax = L.max - 2 * lead.min;
    const rms = Math.hypot(cl, Math.SQRT2 * ct), cut = (sMax - sMin - rms) / 2;
    const Z = L.min + 2 * toe + Math.hypot(cl, board, place);
    const G = sMax - cut - 2 * heel - Math.hypot(rms, board, place);
    return { Z, G };
  };
  const X = width.min + 2 * side + Math.hypot(width.max - width.min, board, place);
  const a = row(E), b = pack.kind === 'quad' && D ? row(D) : null;
  if (!(a.Z > a.G) || a.G <= 0) return null;
  const step = (v) => Math.round(v * 20) / 20;
  return { distance: step((a.Z + a.G) / 2), padLength: step((a.Z - a.G) / 2), padWidth: Math.max(0.05, Math.min(step(X), pitch - 0.15)), ...(b && Math.abs(b.Z - a.Z) > 0.05 ? { distanceY: step((b.Z + b.G) / 2) } : {}) };
}

const CALCULATED = 'Calculated from the size of the leads, because the datasheet shows no pads for it.';

function calculated(pack, map) {
  const land = landFor(pack, map);
  const f = {};
  if (land) for (const [k, v] of Object.entries(land)) f[k] = field(v, (map.get({ distance: 'E', distanceY: 'D', padLength: 'L', padWidth: 'b' }[k])).place, CALCULATED);
  if (pack.kind === 'dip' && map.get('b')) {
    const b = map.get('b'), E = map.get('eA') || map.get('E');
    const thick = b.max ?? b.typ ?? b.min;
    const drill = Math.max(0.8, Math.ceil((thick + 0.2) * 10) / 10);
    f.drill = field(drill, b.place, 'The lead with room to put it in; the datasheet gives no hole.');
    f.padWidth = field(Math.max(1.6, drill + 0.8), b.place, 'Follows from the hole.');
    const v = mid(E);
    const row = [7.62, 10.16, 15.24].find((r) => v && near(r, v, 0.6));
    if (row) f.distance = field(row, E.place, near(row, v, 0.02) ? '' : `Rounded to the raster from ${v} mm.`);
  }
  return f;
}

// ---- tables of pads -------------------------------------------------------------------------------------

function padFields(map, pack, pitch) {
  const g = (k) => (map.get(k) ? mid(map.get(k)) : null);
  const [C, X, X1, Y, Y1] = ['C', 'X', 'X1', 'Y', 'Y1'].map(g);
  if (C == null || X == null || Y == null) return null;
  const at = (k) => map.get(k).place;
  const f = {};
  const n = pack?.pins ? pack.pins / 2 : 0;
  if (Y1 != null && near(Y1, C + Y, 0.021) && !(X1 != null && n && near(X1, (n - 1) * C + X, 0.03))) {
    // Three pads: C is the distance of the rows.
    return { distance: field(C, at('C')), padWidth: field(X, at('X')), padLength: field(Y, at('Y')) };
  }
  const fits = X1 != null && n && near(X1, (n - 1) * C + X, 0.03);
  const doubt = fits || (pitch && near(pitch, C, 0.01)) ? '' : 'The numbers of this table could not be checked against each other.';
  f.pitch = field(C, at('C'), doubt);
  f.padWidth = field(X, at('X'), doubt);
  f.padLength = field(Y, at('Y'), doubt);
  if (Y1 != null) f.distance = field(Y1 - Y, at('Y1'), doubt);
  return f;
}

// ---- drawings of pads with "8X (1.55)" ---------------------------------------------------------------------

function drawnPads(page, pack) {
  const text = plain(page.lines.map((l) => l.text).join('\n'));
  if (!/land pattern|board layout/i.test(text) || !/\d+X\s*\(/.test(text)) return null;
  const all = page.lines.flatMap((l) => l.phrases);
  const title = all.find((p) => /land pattern/i.test(p.text));
  const end = title ? title.y : page.height;
  const inch = /\[\d*\.\d+\]/.test(text);
  const list = [];
  for (const p of all.filter((q) => q.y < end)) {
    const m = /^(?:(\d{1,3})X\s*)?\(\s*(\d*\.?\d+)\s*\)(\s*TYP)?$/i.exec(plain(p.text));
    if (!m) continue;
    let value = +m[2], box = [p.x, p.y, p.w, p.h], quote = p.text;
    if (inch) {
      const twin = all.find((q) => /^\[\d*\.?\d+\]$/.test(q.text) && q.y > p.y && q.y - p.y < 16 && q.x < p.x + p.w && q.x + q.w > p.x);
      if (!twin) continue;
      value = +twin.text.slice(1, -1);
      quote = `${p.text} ${twin.text}`;
      box = around([p, twin]);
    }
    list.push({ times: +(m[1] || 0), value, place: { page: page.n, box, text: quote }, x: p.x + p.w / 2, y: p.y + p.h / 2, typ: !!m[3] });
  }
  if (list.length < 3) return null;
  const pins = pack?.pins || Math.max(...list.map((l) => l.times));
  const f = {};
  const pads = list.filter((l) => l.times === pins).sort((a, b) => b.value - a.value);
  if (pads.length !== 2) return null;
  f.padLength = field(pads[0].value, pads[0].place);
  f.padWidth = field(pads[1].value, pads[1].place);
  const steps = list.filter((l) => l.times && (l.times === pins - 2 || l.times === pins - 4) && l.value > pads[1].value);
  if (steps[0]) f.pitch = field(steps[0].value, steps[0].place);
  // The middle of the drawing: between the numbers at the pads.
  const marks = all.filter((p) => p.y < end && /^\d{1,3}$/.test(p.text) && +p.text <= pins + 1 && +p.text > 0);
  const nums = around(marks);
  const [cx, cy] = [nums[0] + nums[2] / 2, nums[1] + nums[3] / 2];
  const loose = list.filter((l) => !l.times && !l.typ);
  const wide = loose.filter((l) => Math.abs(l.x - cx) < 0.12 * nums[2] + 6).sort((a, b) => b.value - a.value);
  const high = loose.filter((l) => Math.abs(l.y - cy) < 0.12 * nums[3] + 10 && Math.abs(l.x - cx) > 0.3 * nums[2]).sort((a, b) => b.value - a.value);
  if (wide[0]) f.distance = field(wide[0].value, wide[0].place, wide.length > 2 ? 'Several distances stand here; this is the largest.' : '');
  const pad = marks.some((p) => +p.text === pins + 1);
  if (pack?.kind === 'quad') {
    if (high[0] && wide[0] && !near(high[0].value, wide[0].value, 0.001)) f.distanceY = field(high[0].value, high[0].place);
    if (pad && wide[1] && high[1]) { f.epW = field(wide[1].value, wide[1].place); f.epL = field(high[1].value, high[1].place); }
  } else if (pad && wide[1] && high[0]) { f.epW = field(wide[1].value, wide[1].place); f.epL = field(high[0].value, high[0].place); }
  if (pad && !f.epW && pack?.kind) f.epW = { value: 0, doubt: 'There is a pad in the middle, but its size was not found.', place: { page: page.n, box: nums, text: '' } };
  return { fields: f, y: nums[1] };
}

/** The body from a drawing that gives ranges, "[4.81-5.00]" or 4.1 over 3.9, picked by what fits the pads. */
function drawnBody(page, pack, land) {
  const all = page.lines.flatMap((l) => l.phrases);
  const list = [];
  for (const p of all) {
    const t = plain(p.text);
    const r = /^\[?(\d*\.\d+)\s*-\s*(\d*\.\d+)\]?$/.exec(t);
    if (r && (t.startsWith('[') || !all.some((q) => /^\[\d*\.\d+-/.test(plain(q.text))))) { list.push({ min: +r[1], max: +r[2], place: { page: page.n, box: [p.x, p.y, p.w, p.h], text: p.text } }); continue; }
    if (!NUMBER.test(t) || !t.includes('.')) continue;
    const q = all.find((o) => o !== p && NUMBER.test(plain(o.text)) && Math.abs(o.x + o.w / 2 - p.x - p.w / 2) < 3 && o.y - p.y > 4 && o.y - p.y < 12);
    if (q && +t > +plain(q.text) && +plain(q.text) > 0.8 * +t) list.push({ min: +plain(q.text), max: +t, place: { page: page.n, box: around([p, q]), text: `${p.text} / ${q.text}` } });
  }
  const f = {};
  const tall = all.map((p) => /([\d.]+)\s*mm max height/i.exec(p.text) && p).find(Boolean);
  if (tall) f.height = field(+/([\d.]+)\s*mm max height/i.exec(tall.text)[1], { page: page.n, box: [tall.x, tall.y, tall.w, tall.h], text: tall.text });
  if (!land?.distance || !land.padLength || !land.pitch || pack.kind !== 'dual') return f;
  const rest = new Set(list);
  const pick = (goal, reach) => { const best = [...rest].filter((l) => Math.abs((l.min + l.max) / 2 - goal) <= reach).sort((a, b) => Math.abs((a.min + a.max) / 2 - goal) - Math.abs((b.min + b.max) / 2 - goal))[0]; if (best) rest.delete(best); return best; };
  const flat = /DFN/.test(pack.family);
  const outer = land.distance.value + land.padLength.value, inner = land.distance.value - land.padLength.value;
  if (!flat) pick(outer - 0.8, 0.7);
  const across = pick(flat ? outer - 0.2 : inner, 0.8);
  const along = pick((pack.pins / 2 - 1) * land.pitch.value + (flat ? 1 : 1.1), 1.4);
  const doubt = 'Picked from the numbers of the drawing because it fits the pads.';
  const even = (l) => Math.round((l.min + l.max) * 10) / 20;
  if (across) f.bodyW = field(even(across), across.place, doubt);
  if (along) f.bodyL = field(even(along), along.place, doubt);
  return f;
}

// ---- drawings with bare numbers ----------------------------------------------------------------------------

function bareNumbers(page, mention) {
  const all = page.lines.flatMap((l) => l.phrases);
  const title = all.find((p) => /footprint|land pattern|landing pattern|pad layout|solder(ing)? pattern/i.test(p.text) && !/tool|may need/i.test(p.text) && p.text.length < 90);
  if (!title) return null;
  const stop = all.filter((p) => p.y > title.y + 60 && /scale|dimensions? (are |in )/i.test(p.text)).sort((a, b) => a.y - b.y)[0];
  const [from, to] = [title.y, stop ? stop.y + 4 : title.y + 330];
  const words = page.words.filter((w) => w.y > from && w.y < to && /^\d{1,2}\.\d{1,3}$/.test(w.text));
  let list = words.map((w) => ({ v: +w.text, place: { page: page.n, box: [w.x, w.y, w.w, w.h], text: w.text } }));
  // Inches under the millimetres.
  list = list.filter((a) => !list.some((b) => b !== a && near(b.v, a.v * 25.4, 0.025 * b.v) && b.v > 0.3 && a.v < 0.5));
  if (list.length < 4) return null;
  return { list, y: from, mention };
}

function solved({ list }, pack, pitch) {
  const f = {};
  const sides = pack.kind === 'quad' ? 4 : 2;
  const n = pack.pins ? Math.round(pack.pins / sides) : 0;
  const seen = [...new Map(list.map((l) => [l.v, l])).values()].sort((a, b) => b.v - a.v);
  let row = null;
  if (n > 1) for (const p of seen) for (const w of seen) for (const whole of seen) {
    if (p.v < 0.3 || p.v > 2.6 || w.v >= p.v || w.v < 0.1 || whole.v <= p.v) continue;
    if (pitch && !near(p.v, pitch, 0.011)) continue;
    if (near((n - 1) * p.v + w.v, whole.v, 0.021) && (!row || w.v > row.w.v)) row = { p, w, whole };
  }
  // Outer distance, inner distance and pad. The numbers of the row can fit by accident, so they come last.
  const ofRow = new Set(row ? [row.p, row.w, row.whole] : []);
  const triples = [];
  for (const outer of seen) for (const inner of seen) for (const len of seen) {
    if (inner.v >= outer.v || len.v < 0.3 || len.v >= inner.v || len.v > 3) continue;
    const off = Math.abs(outer.v - 2 * len.v - inner.v);
    if (off <= 0.051) triples.push({ outer, inner, len, off, taken: [outer, inner, len].filter((x) => ofRow.has(x)).length });
  }
  triples.sort((a, b) => a.taken - b.taken || Math.round((a.off - b.off) * 500) || b.outer.v - a.outer.v);
  const best = triples[0] || null;
  const twoWays = triples[1] && triples[1].taken === best.taken && triples[1].off < best.off + 0.011 ? 'The numbers of the drawing fit together in more than one way.' : '';
  if (best) {
    f.distance = field((best.outer.v + best.inner.v) / 2, { ...best.outer.place, text: `(${best.outer.v} + ${best.inner.v}) / 2` }, twoWays);
    f.padLength = field(best.len.v, best.len.place, twoWays);
  }
  if (row) { f.pitch = field(row.p.v, row.p.place); f.padWidth = field(row.w.v, row.w.place); }
  else if (best) {
    const p = pitch && seen.find((s) => near(s.v, pitch, 0.011));
    if (p) {
      f.pitch = field(p.v, p.place);
      const rest = seen.filter((s) => ![best.outer, best.inner, best.len, p].includes(s) && s.v < 0.75 * p.v && s.v > 0.25 * p.v);
      if (rest.length === 1) f.padWidth = field(rest[0].v, rest[0].place);
    }
  }
  if (best && pack.kind === 'quad') {
    const rest = seen.filter((s) => s.v < best.inner.v - 0.3 && s.v > 1.5 && s !== row?.whole && list.filter((l) => l.v === s.v).length >= 2);
    if (rest.length === 1) { f.epW = field(rest[0].v, rest[0].place); f.epL = field(rest[0].v, rest[0].place); }
  }
  return f;
}

// ---- together ------------------------------------------------------------------------------------------------

/** What one page says about packages: parts for `packages` to put together. */
export function dimsOn(page) {
  const said = mentions(page);
  const out = [];
  const tables = ruledTables(page).map((t) => letters(page, t)).filter(Boolean);
  if (!tables.length) {
    for (const [i, l] of page.lines.entries()) {
      const head = l.phrases.find((p) => /^(dim|symbol|sym)\.?$/i.test(p.text));
      if (!head) continue;
      const x2 = Math.max(...page.lines.slice(Math.max(0, i - 2), i + 8).flatMap((q) => q.phrases).filter((p) => p.x > head.x - 4).map((p) => p.x + p.w), head.x + 60);
      const last = page.lines.slice(i + 1).findIndex((q, k, a) => q.base - (k ? a[k - 1].base : l.base) > 40);
      const t = openTable(page, page.lines[Math.max(0, i - 1)].words[0].y - 1, last < 0 ? page.height : page.lines[i + last].base + 4, head.x - 8, x2 + 4);
      const got = t && letters(page, t);
      if (got) tables.push(got);
    }
  }
  // Two tables that hang in one another are one.
  const kept = tables.filter((t, i) => !tables.some((o, j) => j !== i && o.box[1] <= t.box[1] + 2 && o.box[1] + o.box[3] >= t.box[1] + t.box[3] - 2 && o.box[0] <= t.box[0] + 2 && (o.letters.size > t.letters.size || (o.letters.size === t.letters.size && j < i))));
  for (const t of kept) out.push({ what: t.letters.has('X') && t.letters.has('Y') && t.letters.has('C') && !t.letters.has('b') ? 'pads' : 'letters', map: t.letters, mention: mentionFor(said, t.box[1]), page: page.n, box: t.box });
  const main = mentionFor(said, said[0]?.y ?? 0);
  const drawn = drawnPads(page, main);
  if (drawn) out.push({ what: 'drawn', fields: drawn.fields, mention: main, page: page.n });
  else if (/package outline/i.test(page.lines.map((l) => l.text).join('\n')) && !kept.length) out.push({ what: 'outline', sheet: page, mention: main, page: page.n });
  if (!drawn) { const bare = bareNumbers(page, null); if (bare) out.push({ what: 'bare', bare, mention: mentionFor(said, bare.y), page: page.n }); }
  // "QFN-56, 7×7 mm" in a sentence or a heading.
  for (const m of said) {
    const line = page.lines.find((l) => l.text.includes(m.text)), t = line && /(\d+(?:\.\d+)?)\s*(?:mm\s*)?[x×]\s*(\d+(?:\.\d+)?)\s*(?:[x×]\s*\d+(?:\.\d+)?\s*)?mm/i.exec(line.text);
    if (!t || +t[1] > 60) continue;
    const place = { page: page.n, box: around(line.words), text: line.text.slice(0, 120) };
    out.push({ what: 'said', fields: { bodyW: field(Math.min(+t[1], m.kind === 'dual' ? +t[2] : 99), place), bodyL: field(Math.max(+t[2], m.kind === 'dual' ? +t[1] : 0), place) }, mention: m, page: page.n });
  }
  return out;
}

const same = (a, b) => a && b && a.family === b.family && (!a.pins || !b.pins || a.pins === b.pins);

/** All packages with dimensions, from the parts of the pages. */
export function packages(parts) {
  const groups = [];
  let before = null;
  for (const part of [...parts].sort((a, b) => a.page - b.page)) {
    // A drawing without a name belongs to the package of the page before.
    const mention = part.mention || (before && part.page - before.page <= 1 ? before.mention : null);
    if (!mention) continue;
    before = { page: part.page, mention };
    let g = groups.find((x) => same(x.pack, mention));
    if (!g) { g = { pack: { ...mention }, parts: [] }; groups.push(g); }
    if (!g.pack.pins && mention.pins) g.pack = { ...mention };
    g.parts.push(part);
  }
  return groups.map(({ pack, parts: list }) => {
    const f = {};
    const add = (more) => { for (const [k, v] of Object.entries(more || {})) if (!f[k] || (f[k].doubt && !v.doubt)) f[k] = v; };
    const table = list.find((p) => p.what === 'letters');
    const map = table && renamed(table.map, pack.kind);
    const N = map?.get('N') || map?.get('n');
    if (!pack.pins && N && Number.isInteger(mid(N))) { pack.pins = mid(N); pack.name = `${pack.word}-${pack.pins}`; }
    const pitch = mid(map?.get('e'));
    for (const p of list) {
      if (p.what === 'drawn') add(p.fields);
      if (p.what === 'pads') add(padFields(p.map, pack, pitch));
      if (p.what === 'bare') add(solved(p.bare, pack, pitch));
    }
    const land = !!(f.distance && f.padLength && f.padWidth);
    if (map) { const body = bodyFields(pack, map); if (land) { delete body.epW; delete body.epL; } add(body); add(calculated(pack, map)); }
    for (const p of list) if (p.what === 'outline' || p.what === 'drawn') { if (p.sheet) add(drawnBody(p.sheet, pack, f)); }
    for (const p of list) if (p.what === 'said') add(p.fields);
    // Two places for the pitch must agree.
    if (pitch && f.pitch && !near(f.pitch.value, pitch, 0.011)) f.pitch.doubt = `The table of dimensions says ${pitch} mm.`;
    return { name: pack.name, family: pack.family, kind: pack.kind, pins: pack.pins, page: list[0].page, pages: [...new Set(list.map((p) => p.page))], fields: f, title: pack.text };
  }).filter((p) => Object.keys(p.fields).some((k) => k !== 'bodyW' && k !== 'bodyL' && k !== 'height') || p.fields.height);
}

// Pins from the text of a datasheet, without a model: from pin tables, and from drawings of the package
// with numbers and names around it.
//
// Both give sets of pins, one for every package: { label, pack, from: 'table' | 'drawing', page, box, pins },
// a pin { number, name, more, said, about, page, box, low? }. `said` is the text of the column with the
// kind of pin. Nothing is made up: what is not on the page is ''.

import { ruledTables, openTable } from './grid.js';
import { around, plain, phrases } from './words.js';
import { numbersIn, packageIn, pinName } from './names.js';

// ---- tables ------------------------------------------------------------------------------------------

const H_NUMBER = /^(pin|terminal|ball|lead|pad|bump)?s?\s*(no\.?s?|nos\.?|num\.?|numbers?|number\(s\)|#|id)$|^(pins?|pin\(s\)|ball|lead|terminal)$|^(pin|ball)\s*(number|no\.?|#)/i;
const H_NAME = /^(pin|terminal|signal|ball|lead|pad|port)?\s*(names?|symbols?|mnemonics?|signals?|functions?|label|designation)\b/i;
const H_KIND = /^(pin |signal |terminal )?(type|i\/?o|dir(ection)?|i\/o type|in\/out|io|type\s*\(?1?\)?)(\s*\(\d\))?$/i;
const H_ABOUT = /descr|function|purpose|comment|definition|remarks/i;
/** Headings of number columns that are not about pins. */
const NOT_PINS = /^\d|\b(min|max|typ|nom|value|unit|note|bits?|address|spq|moq|speed|(l|w|t|b)\s*\((mm|µm|um)\)|offset|width|size|qty|quantity|step|mode|year|week|date|channel|vector|priority|page|case|temperature|current|voltage|time|cycles?|clocks?|decimal|index)\b/i;

/** A table with every row and column that says nothing taken out. */
function tidied(table) {
  let rows = table.rows.filter((r, i) => r.some((c) => c.text) && !(i && r.every((c, k) => c === table.rows[i - 1][k])));
  if (!rows.length) return [];
  const keep = rows[0].map((_, c) => rows.some((r) => r[c].text) && !(c && rows.every((r) => r[c] === r[c - 1])));
  // A heading over two columns, one of them empty, stays with the column that has something in it.
  return rows.map((r) => r.filter((_, c) => keep[c]));
}

const own = (row, c) => !(c && row[c] === row[c - 1]);

/** Lines of a cell from top to bottom, as texts with their place. */
function linesIn(cell) {
  const lines = [];
  for (const w of [...cell.words].sort((a, b) => a.base - b.base || a.x - b.x)) {
    const l = lines.at(-1);
    if (l && w.base - l.base < 0.45 * w.size) l.words.push(w); else lines.push({ base: w.base, words: [w] });
  }
  return lines.map((l) => ({ base: l.base, words: l.words, text: l.words.sort((a, b) => a.x - b.x).map((w) => w.text).join(' ') }));
}

/** A row without lines between several pins: cut where a new number starts. */
function cut(row, cols) {
  const lines = linesIn(row[cols[0]]);
  if (lines.length < 2 || lines.some((l) => /,$/.test(l.text.trim()) || !numbersIn(l.text, true)?.length)) return [row];
  const other = Math.max(0, ...row.map((c, i) => (cols.includes(i) ? 0 : linesIn(c).length)));
  if (other < lines.length) return [row];
  const edges = lines.slice(1).map((l, i) => (l.base + lines[i].base) / 2);
  return lines.map((_, i) => row.map((c) => {
    const words = c.words.filter((w) => (i === 0 || w.base > edges[i - 1]) && (i === lines.length - 1 || w.base <= edges[i]));
    return { ...c, words, text: words.length ? linesIn({ words }).map((l) => l.text).join(' ') : '', ...(words.length ? boxOf(words) : {}) };
  }));
}
const boxOf = (words) => { const [x, y, w, h] = around(words); return { x, y, w, h }; };

/** Is there a line right above this word, as for a signal that is active when low? */
function overlined(page, cell) {
  if (cell.words.length !== 1) return false;
  const w = cell.words[0];
  return (page.rules || []).some((r) => !r.area && r.y1 === r.y2 && Math.abs(r.x1 - w.x) < 2.5 && Math.abs(r.x2 - (w.x + w.w)) < 2.5 && r.x2 - r.x1 < 40 && r.y1 > w.y - 0.35 * w.size && r.y1 < w.y + 0.3 * w.size);
}

/** The sets of pins in one table. */
function setsIn(page, table) {
  const rows = tidied(table);
  if (rows.length < 2 || rows[0].length < 2) return [];
  const out = [];
  let head = [], body = [];
  const flush = () => { if (head.length && body.length) out.push(...read(page, head, body)); head = []; body = []; };
  const wide = (r) => r.every((c) => c === r[0]);
  for (const r of rows) {
    const heading = r.some((c) => H_NAME.test(plain(c.text)) || H_NUMBER.test(plain(c.text))) && !r.some((c, i) => own(r, i) && /\d/.test(c.text) && numbersIn(c.text)?.length);
    if (wide(r)) { if (body.length) flush(); continue; }
    if (heading) { if (body.length) flush(); head.push(r); } else if (head.length) body.push(r);
    else if (!body.length && r.some((c) => !c.text || /pin|terminal/i.test(c.text))) head.push(r);
  }
  flush();
  return out;
}

function read(page, head, body) {
  const width = body[0].length;
  const titles = Array.from({ length: width }, (_, c) => [...new Set(head.map((r) => r[c]))].map((x) => x.text).filter(Boolean));
  const said = titles.map((t) => t.map((x) => plain(x)));
  const is = (c, re) => said[c].some((t) => re.test(t));
  // Columns with numbers of pins.
  const share = (c, balls) => {
    const cells = body.map((r) => r[c]).filter((x) => x.text);
    const got = cells.map((x) => numbersIn(x.text, balls));
    return { good: got.filter(Boolean).length / Math.max(1, cells.length), numbers: got.flatMap((g) => g || []) };
  };
  const numberCols = [];
  let balls = false;
  for (let c = 0; c < width; c++) {
    if (c && body.every((r) => r[c] === r[c - 1])) continue;
    if (said[c].some((t) => NOT_PINS.test(t) && !H_NUMBER.test(t)) || is(c, H_ABOUT) || is(c, H_KIND)) continue;
    let s = share(c, false);
    if (s.good < 0.7 || !s.numbers.length) {
      s = share(c, true);
      const spoken = is(c, H_NUMBER) || said[c].some((t) => packageIn(t)?.kind === 'grid');
      if (!spoken || s.good < 0.7 || !s.numbers.length) continue;
      balls = true;
    }
    numberCols.push(c);
  }
  if (!numberCols.length) return [];
  // Lists of what can be ordered have numbers of pins, too.
  if (said.flat().some((t) => /orderable|package (type|name|drawing|qty)|\bspq\b|marking/i.test(t))) return [];
  const rest = Array.from({ length: width }, (_, c) => c).filter((c) => !numberCols.includes(c));
  // A heading such as PIN stands over the numbers and the names; the one right above the cells says which.
  const last = (c) => said[c].at(-1) || '';
  const nameCol = rest.find((c) => H_NAME.test(last(c)) && !/^functions?$/i.test(last(c)) && !H_ABOUT.test(last(c).replace(/^pin functions?/i, '')))
    ?? rest.find((c) => said[c].some((t) => /name|symbol|mnemonic|signal/i.test(t)))
    ?? rest.find((c) => /^(pin )?functions?$/i.test(last(c)))
    ?? (said.flat().some((t) => /pin|terminal|ball/i.test(t)) ? rest[0] : undefined);
  if (nameCol === undefined) return [];
  const kindCol = rest.find((c) => c !== nameCol && is(c, H_KIND));
  const aboutCol = rest.find((c) => c !== nameCol && c !== kindCol && /descr/i.test(said[c].join(' '))) ?? rest.find((c) => c !== nameCol && c !== kindCol && is(c, H_ABOUT));
  const labels = numberCols.map((c) => titles[c].filter((t) => !H_NUMBER.test(plain(t)) || packageIn(t)).join(' ').replace(/^(pin |no\. ?|number ?)/i, '').trim());
  const sets = numberCols.map((c, i) => ({ label: labels[i], pack: packageIn(labels[i]), from: 'table', page: page.n, pins: [], col: c }));
  for (const whole of body) for (const r of cut(whole, numberCols)) {
    const { name, more } = pinName(r[nameCol].text);
    const about = aboutCol === undefined ? '' : r[aboutCol].text.replace(/\s+/g, ' ');
    const low = overlined(page, r[nameCol]);
    sets.forEach((s) => {
      const numbers = numbersIn(r[s.col].text, balls) || [];
      for (const number of numbers) {
        s.pins.push({
          number, name, more, said: kindCol === undefined ? '' : r[kindCol].text, about: about.slice(0, 300), page: page.n,
          box: around([r[s.col].words.length ? r[s.col] : null, r[nameCol].words.length ? r[nameCol] : null]), ...(low ? { low: true } : {}),
        });
      }
    });
  }
  const good = sets.filter((s) => s.pins.length);
  // Two columns with the same heading, such as numbers and names of a table in two halves, are not two packages.
  for (const s of good) { s.box = around(s.pins.map((p) => ({ x: p.box[0], y: p.box[1], w: p.box[2], h: p.box[3] }))); delete s.col; }
  return good;
}

/** Tables without lines: from the heading down to where the rows end. */
function openTables(page) {
  const out = [];
  for (const [i, l] of page.lines.entries()) {
    const number = l.phrases.find((p) => H_NUMBER.test(plain(p.text)));
    const name = l.phrases.find((p) => p !== number && H_NAME.test(plain(p.text)));
    if (!number || !name) continue;
    let bottom = l.base, lastRow = l.base, size = l.size;
    let step = 0;
    for (const n of page.lines.slice(i + 1)) {
      if (n.base - bottom > Math.max(3.2 * size, step * 2.2)) break;
      bottom = n.base;
      if (n.phrases.some((p) => Math.abs(p.x + p.w / 2 - number.x - number.w / 2) < Math.max(number.w, 14) && numbersIn(p.text, true)?.length)) { step = Math.max(step, Math.min(60, n.base - lastRow)); lastRow = n.base; }
      size = Math.max(size, n.size);
    }
    // One column of the page: from the first to the last heading, with room for a long description.
    const right = l.phrases.at(-1);
    const t = openTable(page, l.words[0].y - 1, lastRow + size, Math.min(...l.phrases.map((p) => p.x)) - 30, right.x + Math.max(right.w, 260));
    if (!t || t.rows.length < 3) continue;
    // Lines without a number go on with the row above.
    out.push(...setsIn(page, t));
  }
  return out;
}

/** Could there be a pin table on this page? Asked of every page, so by its words alone. */
export function maybePins(page) {
  const heads = page.words.filter((w) => /^(pins?|pin\(s\)|pin#|terminal|ball|no\.|number|number\(s\)|nos?\.?)$/i.test(w.text));
  if (!heads.length) return false;
  const names = page.words.filter((w) => /^(name|names|symbol|mnemonic|signal|function|description)$/i.test(w.text));
  return heads.some((a) => names.some((b) => Math.abs(a.y - b.y) < 110)) && !contents(page);
}

/** A table of contents: lines that end in dots and a page number. */
export const contents = (page) => page.lines.filter((l) => /(\.\s?){6,}/.test(l.text)).length > 5;
export const maybeDrawing = (page) => OF_PINS.test(page.lines.map((l) => l.text).join('\n')) && !contents(page);

export function pinTables(page) {
  const seen = new Set();
  const fresh = (s) => { const k = `${s.label}|${s.pins.map((p) => `${p.number}=${p.name}`).sort()}`; return !seen.has(k) && !!seen.add(k); };
  const found = ruledTables(page).flatMap((t) => setsIn(page, t)).filter(fresh);
  return found.some((s) => s.pins.length > 1) ? found : [...found, ...openTables(page)];
}

// ---- drawings ----------------------------------------------------------------------------------------

/** Rows of numbers that count up or down by one in a straight line: { cells, dir: 'x' | 'y', step }. */
function runs(numbers) {
  const all = [];
  const byValue = new Map();
  for (const w of numbers) (byValue.get(+w.text) || byValue.set(+w.text, []).get(+w.text)).push(w);
  for (const dir of ['y', 'x']) {
    const along = dir === 'y' ? (w) => w.y + w.h / 2 : (w) => w.x + w.w / 2;
    const across = dir === 'y' ? [(w) => w.x, (w) => w.x + w.w, (w) => w.x + w.w / 2] : [(w) => w.y + w.h / 2];
    const aligned = (a, b) => across.some((f) => Math.abs(f(a) - f(b)) < 3);
    for (const start of numbers) for (const second of byValue.get(+start.text + 1) || []) {
      const pitch = along(second) - along(start);
      if (!aligned(start, second) || Math.abs(pitch) < 5 || Math.abs(pitch) > 80) continue;
      const cells = [start, second];
      for (;;) {
        const next = (byValue.get(+cells.at(-1).text + 1) || []).find((w) => aligned(start, w) && Math.abs(along(w) - along(cells.at(-1)) - pitch) < Math.max(1.2, 0.3 * Math.abs(pitch)));
        if (!next) break;
        cells.push(next);
      }
      all.push({ cells, dir, pitch: (along(cells.at(-1)) - along(cells[0])) / (cells.length - 1), first: +start.text, last: +cells.at(-1).text });
    }
  }
  // The longest first: near a corner the last number of one side can be in line with the next side.
  const used = new Set();
  return all.sort((a, b) => b.cells.length - a.cells.length).filter((r) => { if (r.cells.some((w) => used.has(w))) return false; r.cells.forEach((w) => used.add(w)); return true; });
}

/** The two or four sides of a package out of the runs of numbers on a page. */
function outlines(list) {
  const out = [];
  const box = (r) => around(r.cells);
  const far = (a, b) => { const [p, q] = [box(a), box(b)]; return Math.max(p[0] - q[0] - q[2], q[0] - p[0] - p[2], p[1] - q[1] - q[3], q[1] - p[1] - p[3], 0); };
  const free = new Set(list);
  for (const one of list.filter((r) => r.first === 1)) {
    if (!free.has(one)) continue;
    const chain = [one];
    for (;;) {
      const end = chain.at(-1);
      const next = [...free].filter((r) => !chain.includes(r) && r.first === end.last + 1 && Math.abs(Math.abs(r.pitch) - Math.abs(one.pitch)) < 0.5 * Math.abs(one.pitch) && far(end, r) < 320).sort((a, b) => far(end, a) - far(end, b))[0];
      if (!next) break;
      chain.push(next);
      if (chain.length === 5) break;
    }
    // Where pin 1 is in the middle of a side, that side is in two parts.
    const mid = (r) => { const [x, y, w, h] = box(r); return r.dir === 'y' ? x + w / 2 : y + h / 2; };
    if (chain.length === 5 && !(chain[4].dir === one.dir && Math.abs(mid(chain[4]) - mid(one)) < 4)) chain.pop();
    const two = chain.length === 2 && chain[0].dir === chain[1].dir && Math.sign(chain[0].pitch) !== Math.sign(chain[1].pitch);
    const four = chain.length >= 4 && chain[0].dir === chain[2].dir && chain[1].dir === chain[3].dir && chain[0].dir !== chain[1].dir;
    if (!two && !four) continue;
    chain.forEach((r) => free.delete(r));
    out.push({ sides: chain, count: chain.at(-1).last });
  }
  return out;
}

/** The name at each number of one side: outside of the drawing or inside, whichever has more. */
function namesAt(page, side, centre) {
  const upright = side.dir === 'y';
  const reach = Math.max(0.55 * Math.abs(side.pitch), 4);
  const list = upright ? page.lines.flatMap((l) => l.phrases) : [...stacks(page), ...page.lines.flatMap((l) => l.phrases)];
  const mids = side.cells.map((w) => [w.x + w.w / 2, w.y + w.h / 2]);
  const mid = upright ? mids.reduce((s, m) => s + m[0], 0) / mids.length : mids.reduce((s, m) => s + m[1], 0) / mids.length;
  const out = [];
  for (const outside of [true, false]) {
    const sign = Math.sign(mid - centre[upright ? 0 : 1]) * (outside ? 1 : -1);
    const names = side.cells.map((w, i) => {
      const [mx, my] = mids[i];
      let best = null;
      const near = [];
      for (const p of list) {
        // A phrase may begin or end with the number itself.
        let words = p.words.filter((x) => !side.cells.includes(x));
        if (!words.length) continue;
        words = upright && words.length !== p.words.length ? words.filter((x) => (sign < 0 ? x.x < w.x : x.x > w.x)) : words;
        if (!words.length) continue;
        const [x, y, bw, bh] = around(words);
        const off = upright ? Math.abs(y + bh / 2 - my) : Math.abs(x + bw / 2 - mx);
        const gap = upright ? (sign < 0 ? w.x - (x + bw) : x - (w.x + w.w)) : (sign < 0 ? w.y - (y + bh) : y - (w.y + w.h));
        if (off > reach || gap < -2 || gap > 75) continue;
        const text = words.map((q) => q.text).join(' ');
        if (/^[\d\s().,-]+$/.test(text) || text.length > 60 || REMARK.test(text) || (packageIn(text)?.pins && !/\//.test(text))) continue;
        const cost = gap + 3 * off;
        const one = { cost, text, gap, off, words, from: upright ? y + bh / 2 : x + bw / 2, box: [x, y, bw, bh] };
        near.push(one);
        if (!best || cost < best.cost) best = one;
      }
      // A name in two or three lines: the lines around the number that begin or end together.
      if (upright && best && Math.abs(side.pitch) > 1.8 * w.size) {
        const lines = [best];
        const flush = (n) => Math.min(Math.abs(n.box[0] - best.box[0]), Math.abs(n.box[0] + n.box[2] - best.box[0] - best.box[2])) < 3;
        for (const n of near.filter((x) => x !== best && flush(x) && x.words[0].size < 1.2 * best.words[0].size).sort((a, b) => a.off - b.off)) {
          if (lines.some((l) => Math.abs(l.from - n.from) < 1.5 * w.size)) lines.push(n);
        }
        lines.sort((a, b) => a.from - b.from);
        best = { ...best, text: lines.map((b) => b.text).join(' '), words: lines.flatMap((b) => b.words) };
      }
      return best;
    });
    // Names stand in a line of their own; what is much farther off than the others belongs to something else.
    const usual = names.filter(Boolean).map((n) => n.gap).sort((a, b) => a - b)[Math.floor(names.filter(Boolean).length / 2)];
    names.forEach((n, i) => { if (n && n.gap > usual + 22) names[i] = null; });
    out.push({ names, count: names.filter(Boolean).length, cost: names.reduce((s, n) => s + (n?.cost || 0), 0) });
  }
  const [a, b] = out;
  return (a.count !== b.count ? a.count > b.count : a.cost <= b.cost) ? a.names : b.names;
}

/** Upright text as phrases: words above each other in one line. */
function stacks(page) {
  const out = [];
  for (const turn of [-90, 90]) {
    const words = page.words.filter((w) => w.turn === turn).sort((a, b) => Math.round(a.base / 2) - Math.round(b.base / 2) || (turn < 0 ? b.y - a.y : a.y - b.y));
    for (const w of words) {
      const p = out.at(-1);
      const l = p?.words.at(-1);
      const gap = l && l.turn === turn && Math.abs(l.base - w.base) < 2 ? (turn < 0 ? l.y - (w.y + w.h) : w.y - (l.y + l.h)) : 99;
      if (gap > -1 && gap < 0.8 * w.size) p.words.push(w); else out.push({ words: [w] });
    }
  }
  return out;
}

/** What a page with a drawing of the pins says somewhere; diagrams of circuits have numbers at boxes, too. */
const OF_PINS = /(top|bottom) view|pin-?\s?outs?\b|pinning|pin (conf|conn|assign|desc|func|loc)|connection diagram/i;
/** Words in a drawing that are not names of pins. */
const REMARK = /\bview\b|visible|vent|\bhole\b|marker|\bpin ?1\b|index|^figure|^table|\bmark(ing)?\b/i;

/** The sets of pins in the drawings of a page. */
export function pinDrawings(page) {
  const numbers = page.words.filter((w) => /^[1-9]\d{0,2}$/.test(w.text));
  if (numbers.length < 4 || !OF_PINS.test(page.lines.map((l) => l.text).join('\n'))) return [];
  const out = [];
  for (const { sides, count } of outlines(runs(numbers))) {
    if (count < 4) continue;
    const all = around(sides.flatMap((s) => s.cells));
    const centre = [all[0] + all[2] / 2, all[1] + all[3] / 2];
    const pins = [];
    for (const s of sides) {
      const names = namesAt(page, s, centre);
      s.cells.forEach((w, i) => {
        const n = names[i];
        const { name, more } = pinName(n?.text || '');
        const low = n && n.words.length === 1 && overlined(page, { words: n.words });
        pins.push({ number: String(+w.text), name, more, said: '', about: '', page: page.n, box: around([w, ...(n ? n.words : [])]), ...(low ? { low: true } : {}) });
      });
    }
    if (pins.filter((p) => p.name).length < 0.6 * count) continue;
    pins.sort((a, b) => a.number - b.number);
    const box = around(pins.map((p) => ({ x: p.box[0], y: p.box[1], w: p.box[2], h: p.box[3] })));
    const label = titleOf(page, box, count);
    out.push({ label: label?.text || '', pack: label?.pack || null, from: 'drawing', page: page.n, box, pins, sides: sides.length });
  }
  return out;
}

/** The package named next to a drawing: inside it, or nearest above or below. */
function titleOf(page, [x, y, w, h], count) {
  let best = null;
  for (const l of page.lines) for (const p of phrases(l.words)) {
    const pack = packageIn(p.text);
    if (!pack || (pack.pins && pack.pins !== count)) continue;
    if (p.x + p.w < x - 60 || p.x > x + w + 60) continue;
    const cy = p.y + p.h / 2;
    const off = cy < y ? y - cy : cy > y + h ? (cy - y - h) * 1.4 : 5;
    if (off > 140) continue;
    const cost = off + (pack.pins ? 0 : 20) + Math.abs(p.x + p.w / 2 - x - w / 2) * 0.1;
    if (!best || cost < best.cost) best = { cost, text: p.text.slice(0, 80), pack };
  }
  return best;
}

// Tables: the cells of a page's tables, from the lines drawn around them or, where there are none, from
// the gaps between the columns. A cell that spans several rows or columns stands in all of them.
//
// A table is { x1, y1, x2, y2, rows: [[cell]], ruled }, a cell { text, x, y, w, h, words } with its own
// box, and `text` made of its words from top to bottom. A cell without words has text ''.

import { phrases } from './words.js';

const NEAR = 2.5;

/** Lines that go on in one another, as one. */
function merged(rules) {
  const out = { h: [], v: [] };
  for (const [key, a1, a2, c] of [['h', 'x1', 'x2', 'y1'], ['v', 'y1', 'y2', 'x1']]) {
    const list = rules.filter((r) => (key === 'h') === (r.x2 - r.x1 > r.y2 - r.y1)).sort((a, b) => a[c] - b[c] || a[a1] - b[a1]);
    const done = [];
    for (const r of list) {
      const hit = done.findLast((q) => r[c] - q.at < 1.6 && r[a1] <= q.to + NEAR && r[a2] >= q.from - NEAR);
      if (hit) { hit.from = Math.min(hit.from, r[a1]); hit.to = Math.max(hit.to, r[a2]); hit.area &&= !!r.area; } else done.push({ at: r[c], from: r[a1], to: r[a2], area: !!r.area });
    }
    out[key] = done;
  }
  return out;
}

/** Numbers that are closer together than `gap` count as one. */
function distinct(values, gap = 3) {
  const out = [];
  for (const v of [...values].sort((a, b) => a - b)) if (!out.length || v - out.at(-1) > gap) out.push(v);
  return out;
}

/** Areas with lines that hang together. */
function areas({ h, v }) {
  const all = [...h.filter((r) => r.to - r.from > 12).map((r) => ({ ...r, h: true })), ...v.filter((r) => r.to - r.from > 5).map((r) => ({ ...r, h: false }))];
  const group = all.map((_, i) => i);
  const root = (i) => { while (group[i] !== i) i = group[i] = group[group[i]]; return i; };
  const tie = (i, j) => { group[root(i)] = root(j); };
  const hs = all.map((r, i) => [r, i]).filter(([r]) => r.h), vs = all.map((r, i) => [r, i]).filter(([r]) => !r.h);
  for (const [a, i] of hs) for (const [b, j] of vs) if (b.at > a.from - NEAR && b.at < a.to + NEAR && a.at > b.from - NEAR && a.at < b.to + NEAR) tie(i, j);
  // Tables with level lines only: the same width again and again.
  hs.sort(([a], [b]) => a.at - b.at);
  for (let k = 0; k < hs.length; k++) {
    const next = hs.slice(k + 1).find(([b]) => Math.abs(b.from - hs[k][0].from) < 3 && Math.abs(b.to - hs[k][0].to) < 3);
    if (next && hs[k][0].to - hs[k][0].from > 90 && next[0].at - hs[k][0].at < 130) tie(hs[k][1], next[1]);
  }
  const sets = new Map();
  all.forEach((r, i) => { const g = root(i); (sets.get(g) || sets.set(g, []).get(g)).push(r); });
  return [...sets.values()].filter((s) => s.filter((r) => r.h).length >= 2);
}

/** Words of a cell as text: lines from top to bottom, broken words put together again. */
export function textIn(words) {
  if (!words.length) return '';
  const level = words.filter((w) => w.turn === 0);
  if (level.length < words.length / 2) {
    // Read upwards (or downwards): the lines go from left to right.
    const turn = words.find((w) => w.turn)?.turn;
    const list = words.filter((w) => w.turn === turn).sort((a, b) => (Math.abs(a.x - b.x) > a.w * 0.5 ? (turn < 0 ? a.x - b.x : b.x - a.x) : turn < 0 ? b.y - a.y : a.y - b.y));
    return list.map((w) => w.text).join(' ');
  }
  const lines = [];
  for (const w of [...level].sort((a, b) => a.base - b.base)) {
    const l = lines.at(-1);
    if (l && w.base - l.base < 0.45 * w.size) l.words.push(w); else lines.push({ base: w.base, words: [w] });
  }
  return lines.map((l) => l.words.sort((a, b) => a.x - b.x).map((w) => w.text).join(' ')).reduce((all, t) => (!all ? t : /[-/_\u2010\u2011]$/.test(all) && !/\s[-/]$/.test(all) ? all + t : `${all} ${t}`), '');
}

const cellOf = (words, box) => {
  const inner = words.length ? { x: Math.min(...words.map((w) => w.x)), y: Math.min(...words.map((w) => w.y)), r: Math.max(...words.map((w) => w.x + w.w)), b: Math.max(...words.map((w) => w.y + w.h)) } : null;
  return { text: textIn(words), words, ...(inner ? { x: inner.x, y: inner.y, w: inner.r - inner.x, h: inner.b - inner.y } : { x: box[0], y: box[1], w: box[2] - box[0], h: box[3] - box[1] }) };
};

/** The gaps that no word reaches into, as borders between columns. */
export function gaps(words, x1, x2, least = 4) {
  const spans = words.map((w) => [w.x, w.x + w.w]).sort((a, b) => a[0] - b[0]);
  const out = [];
  let end = null;
  for (const [a, b] of spans) {
    if (end != null && a - end >= least) out.push((a + end) / 2);
    end = Math.max(end ?? b, b);
  }
  return [x1, ...out, x2];
}

/** Every table on a page that has lines around or between its rows. */
export function ruledTables(page) {
  const lines = merged(page.rules || []);
  const out = [];
  for (const set of areas(lines)) {
    const h = set.filter((r) => r.h), v = set.filter((r) => !r.h);
    const y1 = Math.min(...h.map((r) => r.at)), y2 = Math.max(...h.map((r) => r.at));
    const x1 = Math.min(...h.map((r) => r.from)), x2 = Math.max(...h.map((r) => r.to));
    if (x2 - x1 < 60 || y2 - y1 < 16) continue;
    const mid = (w) => [w.x + w.w / 2, w.y + w.h / 2];
    const inside = page.words.filter((w) => { const [x, y] = mid(w); return x > x1 - 1 && x < x2 + 1 && y > y1 - 1 && y < y2 + 1; });
    if (inside.length < 4) continue;
    const ys = distinct([...h.map((r) => r.at)]);
    const upright = distinct([x1, x2, ...v.map((r) => r.at)]);
    // Without lines between the columns, the gaps tell. A title over the whole width would close them.
    const drawn = upright.length > 2;
    const xs = drawn ? upright : gaps(inside.filter((w) => w.turn === 0), x1, x2);
    if (xs.length < 3 || xs.length > 60 || ys.length > 400) continue;
    const R = ys.length - 1, C = xs.length - 1;
    const between = (list, at, p) => list.some((r) => Math.abs(r.at - at) < NEAR && p > r.from - 1 && p < r.to + 1);
    const id = Array.from({ length: R * C }, (_, i) => i);
    const root = (i) => { while (id[i] !== i) i = id[i]; return i; };
    for (let r = 0; r < R; r++) for (let c = 0; c < C; c++) {
      const my = (ys[r] + ys[r + 1]) / 2, mx = (xs[c] + xs[c + 1]) / 2;
      if (c + 1 < C && drawn && !between(v, xs[c + 1], my)) id[root(r * C + c + 1)] = root(r * C + c);
      if (r + 1 < R && !between(h, ys[r + 1], mx)) id[root((r + 1) * C + c)] = root(r * C + c);
    }
    const words = new Map();
    const at = (list, p) => { for (let i = 0; i + 1 < list.length; i++) if (p < list[i + 1]) return i; return list.length - 2; };
    for (const w of inside) {
      const [x, y] = mid(w);
      const g = root(at(ys, y) * C + at(xs, x));
      (words.get(g) || words.set(g, []).get(g)).push(w);
    }
    const cells = new Map();
    const rows = Array.from({ length: R }, (_, r) => Array.from({ length: C }, (_, c) => {
      const g = root(r * C + c);
      if (!cells.has(g)) cells.set(g, cellOf(words.get(g) || [], [xs[c], ys[r], xs[c + 1], ys[r + 1]]));
      return cells.get(g);
    }));
    out.push({ x1, y1, x2, y2, rows, ys, xs, ruled: true });
  }
  return out;
}

/**
 * The lines of text between `top` and `bottom` as a table, cut where all of them have a gap. For tables
 * without lines; `x1` and `x2` limit it to one column of the page.
 */
export function openTable(page, top, bottom, x1 = 0, x2 = page.width) {
  const words = page.words.filter((w) => w.turn === 0 && w.y >= top - 1 && w.y + w.h <= bottom + 1 && w.x >= x1 - 1 && w.x + w.w <= x2 + 1);
  if (words.length < 4) return null;
  const lines = [];
  for (const w of words.sort((a, b) => a.base - b.base)) {
    const l = lines.at(-1);
    if (l && w.base - l.base < 0.45 * w.size) l.words.push(w); else lines.push({ base: w.base, words: [w] });
  }
  const xs = gaps(lines.flatMap((l) => phrases(l.words.sort((a, b) => a.x - b.x))), x1, x2, 3);
  if (xs.length < 3) return null;
  const rows = lines.map((l) => xs.slice(1).map((x, c) => cellOf(l.words.filter((w) => w.x + w.w / 2 > xs[c] && w.x + w.w / 2 <= x), [xs[c], l.words[0].y, x, l.words[0].y + l.words[0].h])));
  return { x1, y1: Math.min(...words.map((w) => w.y)), x2, y2: Math.max(...words.map((w) => w.y + w.h)), rows, xs, ruled: false };
}

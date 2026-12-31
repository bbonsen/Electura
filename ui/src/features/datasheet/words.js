// Words and lines from the text of a page. A PDF has no words: it has pieces of text at places, a
// subscript apart from its letter and two columns next to each other in one breath.
//
// A word is { text, x, y, w, h, size, turn }: its box from the top left corner, y down, the size of the
// letters, and 0, 90 or -90 for text that is read upwards (-90) or downwards (90).

/** Widths of letters in Helvetica, in thousandths of the size: near enough to split a piece into words. */
const WIDE = 'mwMW@%', NARROW = "iljtfrI.,:;'|!()[]/- ";
const widthOf = (c) => (c === ' ' ? 278 : WIDE.includes(c) ? 850 : NARROW.includes(c) ? 290 : c >= 'A' && c <= 'Z' ? 690 : 556);

const DASHES = /[\u2010-\u2015\u2212\uFE58\uFF0D]/g;
const clean = (t) => t.replace(/[\u00A0\u2000-\u200A\u202F\u3000]/g, ' ').replace(/[\u200B-\u200F\u2028-\u202E\u2060-\u2069\uFEFF\uFFF9-\uFFFB]/g, '').replace(/[\u0000-\u001F\u007F]/g, ' ');
/** Every kind of dash as '-', for comparing. */
export const plain = (t) => t.replace(DASHES, '-').replace(/\u03BC/g, '\u00B5');

export function wordsOf(items, view, page) {
  const pieces = [];
  let spaced = false;
  for (const it of items) {
    if (!it.str?.trim()) { spaced ||= !!it.str; continue; }
    const apart = spaced || /^\s/.test(it.str);
    spaced = /\s$/.test(it.str);
    const t = it.transform;
    // The direction of the text on the page, and the size of its letters.
    const ax = view[0] * t[0] + view[2] * t[1], ay = view[1] * t[0] + view[3] * t[1];
    const size = Math.hypot(view[0] * t[2] + view[2] * t[3], view[1] * t[2] + view[3] * t[3]);
    const x = view[0] * t[4] + view[2] * t[5] + view[4], y = view[1] * t[4] + view[3] * t[5] + view[5];
    const long = Math.hypot(ax, ay) || 1;
    const level = Math.abs(ay) < 0.1 * long, upright = Math.abs(ax) < 0.1 * long;
    // Slanted text is a watermark or an angle in a drawing. Letters nobody can read are not for the reader either.
    if ((!level && !upright) || size < 2) continue;
    const turn = level ? (ax < 0 ? 180 : 0) : ay < 0 ? -90 : 90;
    if (turn === 180) continue;
    for (const [i, p] of split(clean(it.str), it.width, size).entries()) {
      const at = turn === 0 ? { x: x + p.from, y: y - 0.78 * size, w: p.width, h: size }
        : turn === -90 ? { x: x - 0.78 * size, y: y - p.from - p.width, w: size, h: p.width }
          : { x: x - 0.22 * size, y: y + p.from, w: size, h: p.width };
      if (at.x > page.width || at.y > page.height || at.x + at.w < 0 || at.y + at.h < 0) continue;
      pieces.push({ text: p.text, ...at, size, turn, base: turn === 0 ? y : x, apart: i > 0 || apart });
    }
  }
  return join(pieces);
}

/** Cut a piece of text at its spaces. What is left of its width after the letters is shared by the spaces. */
function split(text, width, size) {
  const chars = [...text];
  const est = chars.map((c) => (widthOf(c) * size) / 1000);
  const letters = est.reduce((s, w, i) => s + (chars[i] === ' ' ? 0 : w), 0);
  const spaces = chars.filter((c) => c === ' ').length;
  let k = 1, space = 0;
  if (!spaces || letters * 1.02 > width) {
    const all = est.reduce((s, w) => s + w, 0);
    k = all ? width / all : 1;
    space = (278 * size * k) / 1000;
  } else space = (width - letters) / spaces;
  const out = [];
  let at = 0, word = null;
  chars.forEach((c, i) => {
    if (c === ' ') { word = null; at += space; return; }
    if (!word) out.push(word = { text: '', from: at, width: 0 });
    word.text += c;
    at += est[i] * k;
    word.width = at - word.from;
  });
  return out;
}

/** Put together what belongs to one word: pieces that touch, and a letter with its subscript. */
function join(pieces) {
  const out = [];
  for (const turn of [0, -90, 90]) {
    const along = turn === 0 ? (p) => p.x : turn === -90 ? (p) => -(p.y + p.h) : (p) => p.y;
    const len = (p) => (turn === 0 ? p.w : p.h);
    const list = pieces.filter((p) => p.turn === turn).sort((a, b) => along(a) - along(b));
    const done = [];
    for (const p of list) {
      let best = null;
      for (let i = done.length - 1; i >= 0 && i > done.length - 400; i--) {
        const q = done[i];
        const gap = along(p) - (along(q) + len(q));
        const big = Math.max(p.size, q.last.size);
        const off = p.base - q.last.base;
        const same = Math.abs(off) < 0.12 * big;
        const sub = Math.abs(off) < 0.62 * big && Math.min(p.size, q.last.size) < 0.86 * big;
        if (same && p.apart && gap > 0.05 * big) continue;
        if (!(same || sub) || gap < -0.35 * big || gap > (same ? 0.14 : 0.2) * big) continue;
        // A footnote mark is not part of a name.
        if (sub && /^\(\d{1,2}\)$/.test(p.text)) continue;
        if (!best || gap < best.gap) best = { q, gap };
      }
      if (best) {
        const q = best.q;
        const x2 = Math.max(q.x + q.w, p.x + p.w), y2 = Math.max(q.y + q.h, p.y + p.h);
        q.text += p.text;
        q.x = Math.min(q.x, p.x);
        q.y = Math.min(q.y, p.y);
        q.w = x2 - q.x;
        q.h = y2 - q.y;
        q.last = p.size >= 0.86 * q.size ? p : { ...p, base: q.base, size: q.size };
      } else done.push({ ...p, last: p });
    }
    for (const { last, apart, ...w } of done) out.push(w);
  }
  return out;
}

/** The level words of a page as lines from top to bottom, each cut into phrases where there is a wide gap. */
export function linesOf(words) {
  const lines = [];
  for (const w of words.filter((x) => x.turn === 0).sort((a, b) => a.base - b.base || a.x - b.x)) {
    const l = lines.findLast((x) => Math.abs(x.base - w.base) < 0.35 * Math.min(x.size, w.size));
    if (l) l.words.push(w); else lines.push({ base: w.base, size: w.size, words: [w] });
  }
  for (const l of lines) {
    l.words.sort((a, b) => a.x - b.x);
    l.phrases = phrases(l.words);
    l.text = l.phrases.map((p) => p.text).join('  ');
  }
  return lines;
}

/** Words next to each other with the gap of a space between them. */
export function phrases(words) {
  const out = [];
  for (const w of words) {
    const p = out.at(-1);
    if (p && w.x - (p.x + p.w) < 0.75 * Math.max(p.size, w.size)) {
      p.text += ' ' + w.text;
      p.words.push(w);
      const y2 = Math.max(p.y + p.h, w.y + w.h);
      p.w = w.x + w.w - p.x;
      p.y = Math.min(p.y, w.y);
      p.h = y2 - p.y;
    } else out.push({ ...w, words: [w] });
  }
  return out;
}

/** The box around several: [x, y, w, h], with a little room. */
export function around(boxes) {
  const list = boxes.filter(Boolean);
  if (!list.length) return null;
  const x = Math.min(...list.map((b) => b.x)), y = Math.min(...list.map((b) => b.y));
  const r = Math.max(...list.map((b) => b.x + b.w)), b = Math.max(...list.map((q) => q.y + q.h));
  return [x, y, r - x, b - y].map((v) => Math.round(v * 10) / 10);
}

/** The text of a page as a person would read it line by line, for a model. */
export const textOf = (page) => page.lines.map((l) => l.text).join('\n');

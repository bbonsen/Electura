// The search in the help: every section whose words match, the best first. Nothing leaves the page.

import { textOf } from './text.js';

const fold = (s) => s.toLowerCase().normalize('NFD').replace(/\p{M}/gu, '');
const wordsOf = (query) => fold(query).split(/[^\p{L}\p{N}.+_-]+/u).filter(Boolean);

/** What is searched: one entry per section. `named(topic)` gives the name of a menu entry or tool. */
export function makeIndex(pages, named = () => '') {
  return pages.flatMap((p) => p.sections.map((s, i) => {
    const text = textOf(s.blocks);
    return { page: p.name, section: i ? s.id : '', title: s.title, of: i ? p.title : '', text, in: { title: fold(s.title), names: fold(s.topics.map(named).filter(Boolean).join(' · ')), of: fold(p.title), text: fold(text) } };
  }));
}

/** How well a word fits a text: 0 when it is not in it, more at the start of a word, most as a whole word. */
function fit(text, word) {
  let best = 0;
  for (let at = text.indexOf(word); at >= 0 && best < 3; at = text.indexOf(word, at + 1)) {
    const start = !at || !/[\p{L}\p{N}]/u.test(text[at - 1]), end = !/[\p{L}\p{N}]/u.test(text[at + word.length] || ' ');
    best = Math.max(best, start && end ? 3 : start ? 2 : word.length > 2 ? 1 : 0);
  }
  return best;
}

/** The sections with all words of the query, or with some of them when none has all. */
export function search(index, query, limit = 30) {
  const words = wordsOf(query);
  if (!words.length) return [];
  const scored = index.map((e) => {
    const each = words.map((w) => 6 * fit(e.in.title, w) + 4 * fit(e.in.names, w) + 2 * fit(e.in.of, w) + fit(e.in.text, w));
    return { ...e, found: each.filter(Boolean).length, score: each.reduce((a, b) => a + b, 0) };
  }).filter((e) => e.found);
  const most = Math.max(0, ...scored.map((e) => e.found));
  return scored.filter((e) => e.found === most).sort((a, b) => b.score - a.score).slice(0, limit).map((e) => ({ ...e, excerpt: excerpt(e.text, words) }));
}

/** A piece of the text around the first word found, as [text, isFound] pairs. */
export function excerpt(text, words, length = 130) {
  // Folding can change the length of a text; then the marks would be off.
  const folded = fold(text).length === text.length ? fold(text) : text.toLowerCase();
  const first = Math.max(0, Math.min(...words.map((w) => folded.indexOf(w)).filter((i) => i >= 0), Infinity));
  let from = Number.isFinite(first) && first > 40 ? text.lastIndexOf(' ', first - 30) + 1 : 0;
  const to = text.length - from <= length ? text.length : text.lastIndexOf(' ', from + length);
  const out = from ? [['… ', false]] : [];
  while (from < to) {
    const hits = words.map((w) => [folded.indexOf(w, from), w.length]).filter(([i]) => i >= 0 && i < to).sort((a, b) => a[0] - b[0] || b[1] - a[1]);
    const [at, n] = hits[0] || [to, 0];
    if (at > from) out.push([text.slice(from, at), false]);
    if (n) out.push([text.slice(at, at + n), true]);
    from = at + n;
  }
  if (to < text.length) out.push([' …', false]);
  return out;
}

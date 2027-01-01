// The help as it shows: a page, the contents, or what a search found. It is one element, which index.js
// puts beside the drawing or into a dialog. It goes back and forward like a browser.

import { h, icon, keyLabel } from '../../ui.js';
import { entryId } from '../../shell.js';
import { isDesktop } from '../../platform.js';
import { readPage, target, topicsOf } from './text.js';
import { makeIndex, search } from './search.js';
import { everywhere, keyGroups, keysIn } from './keys.js';

const HOME = 'README';
/** Text in `code` that is a key shows as one. */
const KEY = /^((Ctrl|Shift|Alt)\+)*([A-Z0-9?/+=-]|F\d{1,2}|Esc|Enter|Space|Del|Backspace|Tab|Page (Up|Down)|Ctrl|Shift|Alt|[←→↑↓])$/;
const MENUS = { file: 'File', tools: 'Tools', help: 'Help' };
const GROUPS = { import: 'Import', export: 'Export' };

const keys = (key) => keysIn(key).map((k) => h('kbd', {}, k));
/** The menu entry or tool behind a topic, as registered now. */
function entryOf(topic) {
  const [kind, mode, id] = topic.split('/');
  if (kind === 'menu') return everywhere('menu').find((m) => `menu/${entryId(m)}` === topic);
  if (kind === 'tool') return everywhere('tools').find((t) => t.id === id && (t.mode || mode) === mode);
  return null;
}
const nameOf = (topic) => { const x = entryOf(topic); return x ? (x.label || x.tip).replace(/\s+·\s+F\d+$/, '') : ''; };

/** `made` is core/help.json: { version, pages }. `onClose()` is called for the button that closes. */
export function createView(made, { onClose }) {
  const pages = new Map(Object.entries(made.pages).map(([name, text]) => [name, readPage(name, text)]));
  const topics = topicsOf([...pages.values()]);
  const past = [], ahead = [];
  let index = null, now = null, hits = [], at = 0;

  const input = h('input', { type: 'text', placeholder: 'Search the help', spellcheck: false, 'aria-label': 'Search the help' });
  const back = h('button', { class: 'icon small', title: 'Back', 'aria-label': 'Back', onclick: () => step(past, ahead) }, icon('M15 5l-7 7 7 7'));
  const on = h('button', { class: 'icon small', title: 'Forward', 'aria-label': 'Forward', onclick: () => step(ahead, past) }, icon('M9 5l7 7-7 7'));
  const body = h('div', { class: 'help-body', tabIndex: 0, role: 'document', 'aria-label': 'Help' });
  const el = h('div', { class: 'help-view' },
    h('div', { class: 'help-head' }, back, on, h('button', { class: 'icon small', title: 'All pages', 'aria-label': 'All pages', onclick: () => go(HOME) }, icon('M4 11l8-7 8 7 M6 10v10h12V10')), input,
      h('button', { class: 'icon small', title: 'Close the help', 'aria-label': 'Close the help', onclick: onClose }, icon('close'))),
    body, h('div', { class: 'help-foot' }, `Electura ${made.version}`));

  // ---- text to elements --------------------------------------------------------------------------------

  const words = (parts) => parts.map((p) => {
    if (typeof p === 'string') return p;
    if (p.code) return KEY.test(p.code) ? h('kbd', {}, keyLabel(p.code)) : h('code', {}, p.code);
    if (p.strong) return h('strong', {}, words(p.strong));
    if (p.em) return h('em', {}, words(p.em));
    const to = target(p.to, now.page);
    if (to) return h('button', { class: 'help-go', onclick: () => go(to.page, to.section) }, words(p.link));
    // In the desktop app a link would take the window away from the project.
    return isDesktop ? h('span', {}, words(p.link), ` (${p.to})`) : h('a', { href: p.to, target: '_blank', rel: 'noopener noreferrer' }, words(p.link));
  });
  const block = (b) => {
    if (b.p) return h('p', {}, words(b.p));
    if (b.list) return h(b.ordered ? 'ol' : 'ul', {}, b.list.map((item) => h('li', {}, item.length === 1 && item[0].p ? words(item[0].p) : item.map(block))));
    if (b.table) return h('div', { class: 'help-table' }, h('table', {}, h('thead', {}, h('tr', {}, b.table.head.map((c) => h('th', {}, words(c))))), h('tbody', {}, b.table.rows.map((r) => h('tr', {}, r.map((c) => h('td', {}, words(c))))))));
    if (b.pre) return h('pre', {}, b.pre);
    if (b.note) return h('div', { class: 'help-note' }, b.note.map(block));
    if (b.version) return h('p', {}, h('strong', {}, `Version ${made.version}`), isDesktop ? ', the desktop app.' : ', in a browser.');
    return h('div', {}, keyGroups().flatMap((g) => [h('h3', {}, g.title), h('div', { class: 'help-keys' }, g.rows.map((r) => h('div', {}, h('span', {}, r.title), h('span', {}, keys(r.key)))))]));
  };
  /** Where the things of a section are in the window: the button of a tool, the entry of a menu, and the key. */
  const places = (list) => {
    const found = list.map(entryOf).filter(Boolean);
    return found.length ? h('div', { class: 'help-places' }, found.map((x) => h('span', {},
      x.menu ? [MENUS[x.menu], GROUPS[x.group], x.label].filter(Boolean).join(' ▸ ') : [icon(x.icon), nameOf(`tool/${x.mode}/${x.id}`)], x.key ? keys(x.key) : null))) : null;
  };

  // ---- what shows --------------------------------------------------------------------------------------

  function drawPage() {
    const page = pages.get(now.page);
    body.replaceChildren(...page.sections.map((s) => h('section', { dataset: { section: s.id } }, h(`h${Math.min(s.level, 4)}`, {}, s.title), places(s.topics), s.blocks.map(block))));
    const section = now.section ? [...body.children].find((x) => x.dataset.section === now.section) : null;
    if (now.scroll != null) body.scrollTop = now.scroll;
    else if (section) section.scrollIntoView({ block: 'start' }); else body.scrollTop = 0;
    if (section) section.classList.add('found');
  }

  function drawHits() {
    index ||= makeIndex([...pages.values()], nameOf);
    hits = search(index, input.value);
    at = 0;
    body.replaceChildren(h('div', { class: 'help-hits' }, hits.length ? hits.map((x, i) => h('button', { class: i ? '' : 'active', onclick: () => go(x.page, x.section) },
      h('span', {}, h('strong', {}, x.title), x.of && x.of !== x.title ? ` · ${x.of}` : ''), h('span', {}, x.excerpt.map(([t, found]) => (found ? h('mark', {}, t) : t))))) : h('div', { class: 'empty' }, `Nothing found for “${input.value.trim()}”. Try another word.`)));
    body.scrollTop = 0;
  }

  function draw() {
    back.disabled = !past.length;
    on.disabled = !ahead.length;
    if (input.value.trim()) drawHits(); else drawPage();
  }

  /** Show a page, at a section of it. */
  function go(name, section = '') {
    if (!pages.has(name)) [name, section] = [HOME, ''];
    if (now) { now.scroll = input.value.trim() ? null : body.scrollTop; past.push(now); }
    ahead.length = 0;
    input.value = '';
    now = { page: name, section, scroll: null };
    draw();
  }

  function step(from, to) {
    if (!from.length) return;
    now.scroll = body.scrollTop;
    to.push(now);
    now = from.pop();
    input.value = '';
    draw();
  }

  input.addEventListener('input', draw);
  input.addEventListener('keydown', (e) => {
    const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (by && hits.length) {
      const rows = body.querySelectorAll('.help-hits button');
      rows[at]?.classList.remove('active');
      at = (at + by + hits.length) % hits.length;
      rows[at]?.classList.add('active');
      rows[at]?.scrollIntoView({ block: 'nearest' });
    } else if (e.key === 'Enter' && input.value.trim() && hits[at]) { go(hits[at].page, hits[at].section); body.focus(); }
    else if (e.key === 'Escape' && input.value) { input.value = ''; draw(); }
    else return;
    e.preventDefault();
    e.stopPropagation();
  });

  return {
    el, go, topics, pages,
    home: () => go(HOME),
    /** The page about a topic; the contents when no page names it. Returns whether one does. */
    about(topic) {
      // The check before fabrication passes on what the design rule check found.
      const there = topics.get(topic) || topics.get(topic.replace(/^finding\/fab\//, 'finding/drc/'));
      if (there) go(there.page, there.section); else go(HOME);
      return !!there;
    },
    search(text = '') { if (!now) go(HOME); input.value = text; if (text) draw(); input.focus(); input.select?.(); },
    shown: () => now,
  };
}

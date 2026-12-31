// Find: a part by reference, value or part number, a net, a note or a sub-sheet, on all sheets.
// The core looks (`schematic.find`); this panel shows what it found and goes there.

import { register, style, refresh } from '../../shell.js';
import { state, on, emit, goTo, select, setMode } from '../../store.js';
import { call } from '../../core.js';
import { centerOn, requestDraw } from '../../editor.js';
import { h } from '../../ui.js';

style(new URL('./find.css', import.meta.url));

const LIMIT = 200;
const KIND = { part: 'Part', net: 'Net', sheet: 'Sub-sheet', note: 'Note' };

let shown = false;
let found = { hits: [], total: 0 };
let at = 0;
const input = h('input', { placeholder: 'Reference, value, net or text', spellcheck: false, 'aria-label': 'Find on all sheets' });
const list = h('div', { class: 'find-list' });

/** Look again. `keep` stays with the hit that was chosen, after a change to the drawing. */
function look(keep = false) {
  if (!shown) return;
  const query = input.value.trim();
  found = query ? call('schematic.find', { project: state.project, query, limit: LIMIT }) : { hits: [], total: 0 };
  at = keep ? Math.max(0, Math.min(at, found.hits.length - 1)) : 0;
  draw();
}

const pathOf = (key) => (key === '/' ? [] : key.slice(1).split('/'));

/** Show a hit: its sheet, its place in the middle, the item selected and the net lit. */
export function show(hit) {
  goTo(pathOf(hit.path));
  centerOn(hit.x, hit.y);
  select([hit.item]);
  const nets = state.analysis?.netlist?.nets || [];
  const net = hit.net == null ? -1 : nets.findIndex((n) => n.name === hit.net);
  state.highlightNet = net < 0 ? null : net;
  emit('highlight');
  requestDraw();
}

function choose(i) {
  if (!found.hits[i]) return;
  at = i;
  show(found.hits[i]);
  draw();
}

function draw() {
  const query = input.value.trim();
  const rows = found.hits.map((hit, i) => h('div', {
    class: 'row' + (i === at ? ' active' : ''), title: [KIND[hit.kind], hit.text, hit.detail, hit.place].filter(Boolean).join(' · '),
    onclick: () => choose(i),
  }, h('span', { class: 'name' }, hit.text), h('span', { class: 'about' }, hit.kind === 'part' || hit.kind === 'net' ? hit.detail : KIND[hit.kind]),
  h('span', { class: 'count' }, hit.place)));
  const note = !query ? 'Type to look on all sheets. Enter goes there.'
    : !found.total ? `Nothing found for "${query}".`
      : found.total > found.hits.length ? `The first ${found.hits.length} of ${found.total}. Type more to narrow it down.` : '';
  list.replaceChildren(...rows, ...(note ? [h('div', { class: 'find-note' }, note)] : []));
  list.children[at]?.scrollIntoView({ block: 'nearest' });
}

export function open() {
  setMode('schematic');
  shown = true;
  refresh();
  look();
  input.focus();
  input.select();
}

export function close() {
  shown = false;
  refresh();
  document.getElementById('canvas')?.focus();
}

input.addEventListener('input', () => look());
input.addEventListener('keydown', (e) => {
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  const n = found.hits.length;
  if (step && n) { at = (at + step + n) % n; draw(); }
  else if (e.key === 'Enter') choose(at);
  else if (e.key === 'Escape') close();
  else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') input.select();
  else return;
  e.preventDefault();
  e.stopPropagation();
});

on('analysis', () => look(true));

register({
  id: 'find',
  commands: [{ id: 'find', title: 'Find on all sheets…', key: 'Ctrl+F', run: open }],
  panels: [{
    id: 'find', side: 'left', mode: 'schematic', title: 'Find', order: -1, when: () => shown,
    head: () => h('button', { class: 'icon small', title: 'Close (Esc)', 'aria-label': 'Close', onclick: close }, '×'),
    mount: (el) => el.append(h('div', { class: 'find-bar' }, input), list),
  }],
});

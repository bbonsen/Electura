// What the panels for voltage drop and heat are made of.

import { h, toast } from '../../ui.js';
import { helpButton } from '../../shell.js';
import { state, configuration, findBoard, selectBoard } from '../../store.js';
import { centerOnBoard, setLayer } from '../../board/editor.js';

export const segment = (label, options, value, pick) => h('div', { class: 'seg', role: 'group', 'aria-label': label },
  options.map(([v, text]) => h('button', { class: v === value ? 'active' : '', 'aria-pressed': String(v === value), dataset: { key: `${label}:${v}` }, onclick: () => pick(v) }, text)));

/** Something folded away. `unfolded` is a set of names that outlives the panel: redrawing must not fold it in. */
export const foldedIn = (unfolded) => (name, summary, ...body) => h('details', { open: unfolded.has(name), ontoggle: (e) => { if (e.target.open) unfolded.add(name); else unfolded.delete(name); } }, h('summary', {}, summary), ...body);

/** A number among the options, from `min` to `max`. */
export function numberField(options, key, label, unit, min, max, title) {
  const change = (e) => {
    const v = Number(e.target.value);
    if (e.target.value === '' || !(v >= min && v <= max)) { toast(`${label}: from ${min} to ${max} ${unit}.`, 'error'); e.target.value = String(options[key]); return; }
    options[key] = v;
  };
  return h('div', { class: 'field', title }, h('label', {}, label), h('div', { class: 'inline' },
    h('input', { type: 'number', min, max, step: 'any', value: String(options[key]), 'aria-label': label, dataset: { key }, onchange: change }), h('span', { class: 'muted' }, unit)));
}

export function table(head, rows) {
  return h('div', { class: 'analysis-scroll' }, h('table', { class: 'analysis-table' }, h('thead', {}, h('tr', {}, head.map((t) => h('th', {}, t)))), h('tbody', {}, rows.map((r) => h('tr', {}, r.map((c) => h('td', {}, c)))))));
}

export function goTo({ x, y, layer = null, items = [] }) {
  if (layer !== null) setLayer(layer);
  const there = items.filter((k) => findBoard(k));
  if (there.length) selectBoard(there);
  if (x != null) centerOnBoard(x, y);
}
export const link = (text, place) => h('button', { title: 'Show it on the board', onclick: () => goTo(place) }, text);

const SEVERE = { error: 'Error', warning: 'Warning', info: 'Note' };

/** Findings, each a button that leads to its place, and what they rest on. `kind`: 'voltage' or 'heat', for the help. */
export function findingsView(r, kind) {
  return h('section', {}, h('h3', {}, 'Findings'),
    r.findings.map((f) => {
      const place = f.x != null || f.items.length;
      return h('div', { class: 'with-help' }, h(place ? 'button' : 'div', { class: 'analysis-finding', title: place ? 'Show it on the board' : null, onclick: place ? () => goTo(f) : null },
        h('span', { class: 'dot ' + f.severity, role: 'img', 'aria-label': SEVERE[f.severity] }), h('span', {}, f.message)), helpButton(`finding/${kind}/${f.code}`));
    }));
}
export const assumptionsView = (r) => h('section', {}, h('h3', {}, 'What this rests on'), h('ul', {}, r.assumptions.map((a) => h('li', {}, a))));

export const staleView = () => h('div', { class: 'analysis-stale' }, 'The design has changed since this was calculated.');

/** Fill a panel anew and keep the focus and how far its list is scrolled. */
export function refill(el, children) {
  const focused = el.contains(document.activeElement) ? document.activeElement.dataset.key : null;
  const scrolled = el.querySelector('.analysis-parts')?.scrollTop;
  el.replaceChildren(...children.filter(Boolean));
  if (scrolled) el.querySelector('.analysis-parts').scrollTop = scrolled;
  if (focused) [...el.querySelectorAll('[data-key]')].find((x) => x.dataset.key === focused)?.focus();
}

/** After the browser has moved on to the next field, so that the focus can be put back there. */
export const later = (fn) => setTimeout(fn);

/** Says which other parts change as well because their sheet is used several times. */
export function tellTwins(part, twins) {
  if (twins.length) toast(`${twins.join(', ')} ${twins.length === 1 ? 'uses' : 'use'} the same sheet as ${part} and ${twins.length === 1 ? 'changes' : 'change'} with it.`);
}

/** R2 before R10. */
export const natural = (a, b) => a.localeCompare(b, 'en', { numeric: true });

/** All in the design that a result depends on, as text. */
export function basis() {
  const { board, sheets, symbols, footprints } = state.project;
  return JSON.stringify([board, sheets, symbols, footprints, configuration()?.fitted]);
}

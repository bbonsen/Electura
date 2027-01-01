// A small dialog to choose which approved part a part of the design is to be.

import { helpButton } from '../../shell.js';
import { h, fail } from '../../ui.js';
import * as model from './model.js';
import { bringInLine } from './check.js';

const MOST = 100;
let dialog = null, refs = [], words = '', at = 0;
let input = null, list = null;

const hits = () => {
  const all = words.toLowerCase().split(/\s+/).filter(Boolean);
  const hay = (p) => [p.number, p.name, p.value, p.description, p.keywords, p.category, p.footprint, ...Object.values(p.props)].join(' ').toLowerCase();
  return model.approvedParts().filter((p) => { const text = hay(p); return all.every((w) => text.includes(w)); }).slice(0, MOST);
};

function pick(part) {
  if (!part) return;
  dialog.close();
  bringInLine({ refs, assign: Object.fromEntries(refs.map((r) => [r, part.number])) }).catch(fail);
}

function draw() {
  const found = hits();
  at = Math.max(0, Math.min(at, found.length - 1));
  list.replaceChildren(...found.map((p, i) => h('div', { class: 'result' + (i === at ? ' active' : ''), onclick: () => pick(p) },
    h('span', { class: 'title' }, p.name), h('span', { class: 'meta' }, p.number),
    h('span', { class: 'desc' }, [p.description || p.value, p.props.manufacturer, p.props.mpn, p.footprint.split(':').pop()].filter(Boolean).join(' · ')))));
  if (!found.length) list.append(h('div', { class: 'empty' }, 'Nothing in the library matches.'));
  list.children[at]?.scrollIntoView?.({ block: 'nearest' });
}

export function mount(el) {
  dialog = el;
  input = h('input', {
    placeholder: 'Number, value, or words…', 'aria-label': 'Search the library', spellcheck: false, oninput: () => { words = input.value; at = 0; draw(); },
    onkeydown: (e) => {
      const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
      if (step) { at += step; draw(); } else if (e.key === 'Enter') pick(hits()[at]); else return;
      e.preventDefault();
    },
  });
  list = h('div', { class: 'teamlib-list' });
}

/** `who` are references in the design, `query` is what to begin the search with. */
export function open(el, who, query = '') {
  refs = who;
  at = 0;
  words = input.value = query;
  // Nothing by these words: better to begin with all than with an empty list.
  if (query && !hits().length) words = input.value = '';
  el.replaceChildren(
    h('div', { class: 'dialog-head' }, input, helpButton('dialog/team-part')),
    list,
    h('div', { class: 'dialog-foot' }, h('span', { class: 'muted' }, `For ${refs.length > 4 ? `${refs.length} parts` : refs.join(', ')}. You see what changes before it does.`), h('span', { class: 'spacer' }), h('button', { onclick: () => el.close() }, 'Close')),
  );
  draw();
}

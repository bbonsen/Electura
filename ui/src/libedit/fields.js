// Form fields of the library editors. Every field shows one value for all selected items, or
// "mixed", and commits on Enter or when it loses the focus.

import { h } from '../ui.js';

export const MIXED = Symbol('mixed');
/** The value the items share, or MIXED. */
export function common(items, get) {
  const first = get(items[0]);
  return items.every((i) => get(i) === first) ? first : MIXED;
}

const row = (label, title, ...inner) => h('div', { class: 'field', title: title || '' }, h('label', {}, label), h('div', { class: 'inline' }, ...inner));
const keys = (e) => { if (e.key === 'Enter') e.target.blur(); };
export const fmt = (v) => String(Math.round(v * 10000) / 10000);

export function num(label, value, commit, { unit = 'mm', min = null, placeholder = '', title = '', optional = false } = {}) {
  const shown = value === MIXED || value == null ? '' : fmt(value);
  return row(label, title, h('input', {
    value: shown, inputMode: 'decimal', spellcheck: false, placeholder: value === MIXED ? 'mixed' : placeholder, onkeydown: keys,
    onchange: (e) => {
      const text = e.target.value.trim();
      const v = parseFloat(text.replace(',', '.'));
      if (!text && optional) commit(null);
      else if (Number.isFinite(v) && (min == null || v >= min)) commit(v);
      else e.target.value = shown;
    },
  }), unit ? h('span', { class: 'muted' }, unit) : null);
}

export function text(label, value, commit, { placeholder = '', title = '', extra = null } = {}) {
  return row(label, title, h('input', {
    value: value === MIXED || value == null ? '' : value, spellcheck: false, placeholder: value === MIXED ? 'mixed' : placeholder, onkeydown: keys,
    onchange: (e) => commit(e.target.value.trim()),
  }), extra);
}

export function pick(label, value, options, commit, title = '') {
  return row(label, title, h('select', { onchange: (e) => commit(e.target.value) },
    value === MIXED ? h('option', { value: '', selected: true, disabled: true }, 'mixed') : null,
    options.map(([v, name]) => h('option', { value: v, selected: value !== MIXED && String(v) === String(value) }, name))));
}

export function check(label, value, commit, note = '', title = '') {
  const box = h('input', { type: 'checkbox', checked: value === true, onchange: (e) => commit(e.target.checked) });
  box.indeterminate = value === MIXED;
  return row(label, title, h('label', { class: 'inline' }, box, note ? h('span', { class: 'muted' }, note) : null));
}

export const section = (title, ...inner) => h('section', { class: 'le-section' }, h('h2', {}, title), ...inner);
export const buttons = (...b) => h('div', { class: 'actions' }, ...b);
export const button = (label, onclick, title = '', cls = 'outline') => h('button', { class: cls, title, onclick }, label);

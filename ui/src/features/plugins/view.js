// What a plugin shows in its panel. The plugin describes it as a list of controls; they are made here, one
// by one, and everything it says goes in as text. There is no way for a plugin to put HTML in the page.
// The shapes are checked beforehand, by `plugin.reply` of the core (crates/electura-plugin/src/reply.rs).

import { h } from '../../ui.js';

const stay = (e) => { if (e.key === 'Enter') e.target.blur(); e.stopPropagation(); };
const field = (c, input) => h('div', { class: 'field' }, h('label', {}, c.label), h('div', { class: 'inline' }, input, c.unit ? h('span', { class: 'muted' }, c.unit) : null));

const MAKE = {
  heading: (c) => h('div', { class: 'section-title' }, c.text),
  text: (c) => h('p', { class: `plugin-text ${c.tone}` }, c.text),
  table: (c) => h('div', { class: 'plugin-table', tabIndex: 0 }, h('table', {},
    h('thead', {}, h('tr', {}, c.columns.map((x) => h('th', {}, x)))),
    h('tbody', {}, c.rows.map((r) => h('tr', {}, r.map((x) => h('td', {}, x))))))),
  number: (c, set) => field(c, h('input', {
    value: String(c.value), inputMode: 'decimal', spellcheck: false, 'aria-label': c.label, dataset: { id: c.id }, onkeydown: stay,
    onchange: (e) => {
      const v = Number(e.target.value.trim().replace(',', '.') || NaN);
      if (Number.isFinite(v) && v >= (c.min ?? -Infinity) && v <= (c.max ?? Infinity)) set(c.id, v); else e.target.value = String(c.value);
    },
  })),
  line: (c, set) => field(c, h('input', { value: c.value, spellcheck: false, 'aria-label': c.label, dataset: { id: c.id }, onkeydown: stay, onchange: (e) => set(c.id, e.target.value) })),
  switch: (c, set) => h('label', { class: 'plugin-switch' }, h('input', { type: 'checkbox', checked: c.value, dataset: { id: c.id }, onchange: (e) => set(c.id, e.target.checked) }), h('span', {}, c.label)),
  choice: (c, set) => field(c, h('select', { 'aria-label': c.label, dataset: { id: c.id }, onchange: (e) => set(c.id, e.target.value) },
    c.options.map((o) => h('option', { value: o.value, selected: o.value === c.value }, o.label)))),
  button: (c, set, press) => h('button', { class: c.primary ? 'primary' : 'outline', dataset: { id: c.id }, onclick: () => press(c.id) }, c.label),
};

/** The fields of a view with their values: { id: value }. */
export const valuesOf = (view) => Object.fromEntries(view.filter((c) => 'value' in c).map((c) => [c.id, c.value]));

/** The elements of a view. `set(id, value)` for what the user enters, `press(id)` for a button. */
export const elements = (view, set, press) => view.map((c) => MAKE[c.kind](c, set, press));

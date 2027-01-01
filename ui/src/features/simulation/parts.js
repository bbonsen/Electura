// What each part is in the simulation, and changing that: another kind, its values, or the model of its
// maker from a file.

import { state, mutate, currentTab } from '../../store.js';
import { h, toast, fail } from '../../ui.js';
import { call } from '../../core.js';
import { openTextFile } from '../../platform.js';
import { natural } from '../analysis/widgets.js';
import { read, written } from './units.js';

const ENDINGS = ['lib', 'mod', 'model', 'mdl', 'cir', 'ckt', 'sub', 'subckt', 'sp', 'spi', 'spice', 'txt'];
const MARK = { missing: 'warning', out: 'info', typical: 'info', exact: 'ok', model: 'ok', open: 'info', notFitted: 'info' };

/** Write properties of a part, in every unit of it; null takes one away. One undo step. */
export function setProps(p, props) {
  const ids = new Set(p.parts.map((k) => k.split('|').pop()));
  mutate((project) => {
    for (const part of project.sheets.flatMap((s) => s.parts)) {
      if (!ids.has(part.id)) continue;
      for (const [k, v] of Object.entries(props)) {
        if (v !== null) (part.props ||= {})[k] = v;
        else if (part.props) delete part.props[k];
      }
    }
  });
}
const propOf = (p, key) => {
  const id = p.parts[0]?.split('|').pop();
  const part = state.project.sheets.flatMap((s) => s.parts).find((x) => x.id === id);
  return part?.props?.[key] ?? state.project.symbols[part?.symbol]?.props?.[key] ?? '';
};

function setValue(p, key, value) {
  const all = p.settings.filter((s) => s.given && s.key !== key).map((s) => [s.key, s.value]);
  if (value !== null) all.push([key, value]);
  setProps(p, { modelValues: all.length ? all.map(([k, v]) => `${k}=${v}`).join(', ') : null });
}

function settingView(p, s) {
  const key = `set:${p.ref}:${s.key}`;
  const change = (e) => {
    const text = e.target.value.trim();
    const value = text === '' ? null : read(text, s.unit);
    if (text !== '' && value === null) { toast(`'${text}' is not a number.`, 'error'); e.target.value = written(s.value, s.unit); return; }
    if (value !== s.value) setTimeout(() => setValue(p, s.key, value));
  };
  const field = s.unit === 'switch' ? h('select', { 'aria-label': s.label, dataset: { key }, onchange: (e) => setTimeout(() => setValue(p, s.key, Number(e.target.value))) },
    [[0, 'Open'], [1, 'Closed']].map(([v, t]) => h('option', { value: String(v), selected: v === s.value }, t)))
    : s.unit === 'side' ? h('select', { 'aria-label': s.label, dataset: { key }, onchange: (e) => setTimeout(() => setValue(p, s.key, Number(e.target.value))) },
      [[0, 'In between'], [1, 'First contact'], [2, 'Second contact']].map(([v, t]) => h('option', { value: String(v), selected: v === s.value }, t)))
      : h('input', { value: written(s.value, s.unit), spellcheck: false, 'aria-label': `${s.label} of ${p.ref}`, title: s.given ? 'Empty: the value it has by itself' : '', dataset: { key }, onchange: change });
  return h('div', { class: 'field wide' }, h('label', {}, s.unit === 'switch' ? 'The switch is' : s.label), field);
}

/** Pin of the symbol -> node of the model. Alike units take turns: the second pin of a node is that of the second. */
function setPin(p, number, node) {
  const now = new Map(p.pins.filter((x) => x.node).map((x) => [x.number, x.node]));
  if (node) now.set(number, node); else now.delete(number);
  const by = new Map();
  for (const [n, x] of [...now].sort((a, b) => natural(a[0], b[0]))) by.set(x, [...(by.get(x) || []), n]);
  const groups = Math.max(1, ...[...by.values()].map((l) => l.length));
  const text = Array.from({ length: groups }, (_, i) => [...by].map(([x, l]) => `${l[Math.min(i, l.length - 1)]}=${x}`).join(', ')).join('; ');
  setProps(p, { modelPins: now.size ? text : null });
}

function pinsView(p) {
  const about = new Map(p.nodes.map((n) => [n.name.toLowerCase(), n.about ? `${n.name}: ${n.about}` : n.name]));
  return [h('p', {}, 'Which pin is which connection of the model:'), h('div', { class: 'sim-pins' }, p.pins.map((x) => h('div', { class: 'field wide' }, h('label', {}, `${x.number} ${x.name}`.trim()),
    h('select', { 'aria-label': `Connection of pin ${x.number} of ${p.ref}`, dataset: { key: `pin:${p.ref}:${x.number}` }, onchange: (e) => setTimeout(() => setPin(p, x.number, e.target.value)) },
      h('option', { value: '', selected: !x.node }, '–'), [...about].map(([v, t]) => h('option', { value: v, selected: v === x.node }, t))))))];
}

/** Ask for a file and offer what is in it. `view.offer` is shown by partsView(). */
async function load(p, view, redraw) {
  const tab = currentTab();
  const file = await openTextFile('SPICE model', ENDINGS);
  // The model is for the project it was asked for.
  if (!file || tab !== currentTab()) return;
  const { models } = call('spice.readModel', { text: file.text });
  const wanted = p.value.toLowerCase();
  const best = models.find((m) => m.name.toLowerCase() === wanted) || models.find((m) => wanted && (m.name.toLowerCase().includes(wanted) || wanted.includes(m.name.toLowerCase())))
    || models.find((m) => m.kind === 'circuit') || models[0];
  view.offer = { ref: p.ref, file: file.name, text: file.text, models, name: best.name };
  if (models.length === 1) take(p, view);
  redraw();
}

function take(p, view) {
  const { text, name, file } = view.offer;
  const own = call('spice.readModel', { text, name }).text;
  view.offer = null;
  const ids = new Set(p.parts.map((k) => k.split('|').pop()));
  mutate((project) => {
    ((project.simulation ||= {}).models ||= {})[name] = { file, text: own };
    for (const part of project.sheets.flatMap((s) => s.parts)) {
      if (!ids.has(part.id)) continue;
      part.props = { ...part.props, model: name };
      delete part.props.modelPins;
      delete part.props.modelValues;
    }
  });
}

function offerView(p, view, redraw) {
  const o = view.offer;
  return h('div', { class: 'sim-offer' }, h('p', {}, `${o.file} has ${o.models.length} models. Which one is ${p.ref}?`),
    h('select', { 'aria-label': 'Model', dataset: { key: 'offer' }, onchange: (e) => { o.name = e.target.value; } }, o.models.map((m) => h('option', { value: m.name, selected: m.name === o.name }, `${m.name} (${m.kind === 'circuit' ? `${m.nodes.length} connections` : m.kind})`))),
    h('div', { class: 'actions' }, h('button', { class: 'primary small', onclick: () => { try { take(p, view); } catch (err) { fail(err); } } }, 'Use it'), h('button', { class: 'outline small', onclick: () => { view.offer = null; redraw(); } }, 'Cancel')));
}

function partView(p, check, view, redraw) {
  const open = view.part === p.ref;
  const given = propOf(p, 'model');
  const loaded = Object.keys(state.project.simulation?.models || {}).sort(natural);
  const words = new Map(check.kinds.map((k) => [k.id, k.words]));
  const option = (v, t) => h('option', { value: v, selected: v === given }, t);
  const known = given === '' || given === 'none' || given.startsWith('builtin:') || loaded.includes(given);
  return h('div', { class: 'sim-part' + (open ? ' open' : '') },
    h('button', { class: 'sim-row', 'aria-expanded': String(open), dataset: { key: `part:${p.ref}` }, onclick: () => { view.part = open ? null : p.ref; view.offer = null; redraw(); } },
      h('span', { class: 'dot ' + MARK[p.status] }), h('strong', {}, p.ref), h('span', { class: 'sim-what' }, p.as)),
    open ? h('div', { class: 'sim-inside' },
      p.why ? h('p', { class: 'sim-why' }, p.why) : null,
      p.status === 'notFitted' ? h('p', {}, 'This configuration leaves it out.') : [
        h('div', { class: 'field wide' }, h('label', {}, 'Calculate as'),
          h('select', { 'aria-label': `What ${p.ref} is calculated as`, dataset: { key: `as:${p.ref}` }, onchange: (e) => setTimeout(() => setProps(p, { model: e.target.value || null, modelPins: null, modelValues: null })) },
            option('', 'What its symbol says'), known ? null : option(given, `${given} (not loaded)`),
            p.choices.length ? h('optgroup', { label: 'Typical, of no maker' }, p.choices.map((c) => option('builtin:' + c, words.get(c) || c))) : null,
            loaded.length ? h('optgroup', { label: 'Loaded models' }, loaded.map((m) => option(m, m))) : null,
            option('none', 'Leave it out'))),
        p.settings.map((s) => settingView(p, s)),
        p.nodes?.length ? pinsView(p) : null,
        view.offer?.ref === p.ref ? offerView(p, view, redraw) : h('button', { class: 'outline small', title: 'A SPICE model (.MODEL or .SUBCKT) from the web site of its maker', onclick: () => load(p, view, redraw).catch(fail) }, 'Load a model of its maker…')].flat()) : null);
}

/** The list of parts; those that need attention come first. */
export function partsView(check, view, redraw) {
  const rank = { missing: 0, out: 1, model: 2, typical: 3 };
  const all = [...check.parts].sort((a, b) => (rank[a.status] ?? 4) - (rank[b.status] ?? 4) || natural(a.ref, b.ref));
  const used = new Set(check.parts.map((p) => p.model).filter(Boolean));
  const idle = Object.keys(state.project.simulation?.models || {}).filter((m) => !used.has(m));
  return [h('div', { class: 'sim-parts' }, all.map((p) => partView(p, check, view, redraw))),
    idle.map((m) => h('div', { class: 'sim-row' }, h('span', { class: 'sim-what' }, `The model ${m} is not used.`), h('button', { class: 'outline small', onclick: () => mutate((project) => { delete project.simulation.models[m]; }) }, 'Remove')))];
}

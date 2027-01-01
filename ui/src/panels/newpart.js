// "New component": describe a part by its pin table and get a tidy box symbol for it.

import { register, helpButton } from '../shell.js';
import { nextFrame } from '../frame.js';
import { h, fail } from '../ui.js';
import { call } from '../core.js';
import * as lib from '../library.js';
import { renderPreview } from '../render.js';
import { footprintByName } from '../board/board.js';
import { openSymbolEditor, saveComponent, footprintNames } from '../libedit/symbol.js';
import { openFootprintEditor } from '../libedit/footprint.js';

const TYPES = ['passive', 'input', 'output', 'bidirectional', 'tri_state', 'power_in', 'power_out', 'open_collector', 'open_emitter', 'nc', 'unspecified'];
const TYPE_LABEL = { passive: 'Passive', input: 'Input', output: 'Output', bidirectional: 'Bidirectional', tri_state: 'Tri-state', power_in: 'Power in', power_out: 'Power out', open_collector: 'Open collector', open_emitter: 'Open emitter', nc: 'Not connected', unspecified: 'Unspecified' };
const SIDES = ['left', 'right', 'top', 'bottom'];

let dialog, onDone;
let form = null;
let els = {};

export function initNewPart(done) {
  onDone = done;
  register({
    id: 'newpart',
    dialogs: [{ id: 'newpart', mount: (el) => { dialog = el; el.addEventListener('click', (e) => { if (e.target === el) el.close(); }); } }],
  });
}

const slug = (name) => name.trim().replace(/[^\w.+-]+/g, '_');

/** Rebuild the pin table of a symbol made here earlier, so it can be edited. */
function fromSymbol(sym) {
  const sideOf = { right: 'left', left: 'right', down: 'top', up: 'bottom' };
  const pins = [...sym.pins]
    .map((p) => ({ number: p.number, name: p.name, type: p.type || 'passive', side: sideOf[p.dir || 'right'], order: p.dir === 'down' || p.dir === 'up' ? p.x : p.y }))
    .sort((a, b) => SIDES.indexOf(a.side) - SIDES.indexOf(b.side) || a.order - b.order);
  return {
    name: sym.name, prefix: sym.prefix || 'U', description: sym.description || '',
    value: sym.props?.value || '', footprint: sym.props?.footprint || '', datasheet: sym.props?.datasheet || '', pins,
  };
}

/** Whether a symbol is exactly what its pin table gives, so that the table can edit it. */
function isBoxSymbol(sym) {
  try {
    const was = form;
    form = fromSymbol(sym);
    const box = call('symbol.box', { spec: spec() });
    form = was;
    const shape = (s) => JSON.stringify([(s.units || 1), s.graphics, [...s.pins].sort((a, b) => a.number.localeCompare(b.number)).map((p) => [p.number, p.name, p.x, p.y, p.dir || 'right', p.length ?? 10, p.type || 'passive', !!p.hidden, !!p.inverted, !!p.clock])]);
    return shape(box) === shape(sym);
  } catch {
    return false;
  }
}

/** Continue in the symbol editor with what the table gives so far. */
function drawFreely() {
  const sym = preview();
  dialog.close();
  if (sym && !form.value.trim()) delete sym.props.value;
  openSymbolEditor({ symbol: sym ? { ...sym, name: form.name.trim(), _draft: !form.editing } : null, onSave: onDone });
}

function editFootprint() {
  openFootprintEditor({
    footprint: footprintByName(form.footprint.trim()), pins: form.pins.map((p) => p.number.trim()).filter(Boolean), name: slug(form.name),
    onSave: (fp) => { form.footprint = fp.id; build(form.editing); },
  });
}

/** Change a component, or make a new one. Symbols that were drawn freely open in the symbol editor. */
export function openNewPart(existing = null) {
  if (existing && !isBoxSymbol(existing)) return openSymbolEditor({ symbol: existing, onSave: existing.id.startsWith('user:') ? null : onDone });
  form = existing ? fromSymbol(existing) : {
    name: '', prefix: 'U', description: '', value: '', footprint: '', datasheet: '',
    pins: [
      { number: '1', name: 'VCC', type: 'power_in', side: 'left' },
      { number: '2', name: 'IN', type: 'input', side: 'left' },
      { number: '3', name: 'OUT', type: 'output', side: 'right' },
      { number: '4', name: 'GND', type: 'power_in', side: 'left' },
    ],
  };
  form.editing = !!existing;
  build(form.editing);
  dialog.showModal();
  els.name.focus();
}

function spec() {
  const name = form.name.trim() || 'Component';
  const props = {};
  props.value = form.value.trim() || name;
  if (form.footprint.trim()) props.footprint = form.footprint.trim();
  if (form.datasheet.trim()) props.datasheet = form.datasheet.trim();
  return {
    id: 'user:' + slug(name), name, prefix: form.prefix.trim() || 'U', description: form.description.trim(),
    keywords: name.toLowerCase(), category: lib.LIB_MINE,
    pins: form.pins.filter((p) => p.number.trim()).map((p) => ({ number: p.number.trim(), name: p.name.trim(), type: p.type, side: p.side })),
    props,
  };
}

function preview() {
  try {
    const sym = call('symbol.box', { spec: spec() });
    renderPreview(els.canvas, sym);
    els.error.textContent = duplicates();
    return sym;
  } catch (err) {
    els.error.textContent = err.message;
    return null;
  }
}

function duplicates() {
  const seen = new Set(), dup = new Set();
  for (const p of form.pins) {
    const n = p.number.trim();
    if (!n) continue;
    if (seen.has(n)) dup.add(n);
    seen.add(n);
  }
  return dup.size ? `Pin number used more than once: ${[...dup].join(', ')}` : '';
}

function pinRow(pin, i) {
  const set = (key) => (e) => { pin[key] = e.target.value; preview(); };
  return h('tr', {},
    h('td', { style: 'width:64px' }, h('input', { value: pin.number, oninput: set('number'), placeholder: '#' })),
    h('td', {}, h('input', { value: pin.name, oninput: set('name'), placeholder: 'Name' })),
    h('td', { style: 'width:132px' }, h('select', { onchange: set('type') }, TYPES.map((t) => h('option', { value: t, selected: t === pin.type }, TYPE_LABEL[t])))),
    h('td', { style: 'width:86px' }, h('select', { onchange: set('side') }, SIDES.map((s) => h('option', { value: s, selected: s === pin.side }, s[0].toUpperCase() + s.slice(1))))),
    h('td', { style: 'width:26px' }, h('button', { class: 'icon small', title: 'Remove pin', onclick: () => { form.pins.splice(i, 1); renderPins(); preview(); } }, '×')));
}

function renderPins() {
  els.pins.replaceChildren(...form.pins.map(pinRow));
}

/**
 * Parse a pasted pin list: one pin per line, "number name [type] [side]", separated by spaces,
 * tabs, commas or semicolons. Without sides, pins are laid out like a DIP package.
 */
function parsePinList(text) {
  const rows = [];
  for (const line of text.split(/\r?\n/)) {
    const cells = line.split(/[\t,; ]+/).map((c) => c.trim()).filter(Boolean);
    if (cells.length < 1 || /^(pin|number|#)$/i.test(cells[0])) continue;
    const type = cells.find((c, i) => i > 1 && TYPES.includes(c.toLowerCase()));
    const side = cells.find((c, i) => i > 1 && SIDES.includes(c.toLowerCase()));
    rows.push({ number: cells[0], name: cells[1] || '', type: type?.toLowerCase() || guessType(cells[1] || ''), side: side?.toLowerCase() || null });
  }
  if (rows.length && rows.every((r) => !r.side)) {
    const half = Math.ceil(rows.length / 2);
    rows.forEach((r, i) => (r.side = i < half ? 'left' : 'right'));
    // Right side runs bottom to top on a DIP, so list it top to bottom here.
    return [...rows.slice(0, half), ...rows.slice(half).reverse()];
  }
  rows.forEach((r) => (r.side ||= 'left'));
  return rows;
}

function guessType(name) {
  if (/^(vcc|vdd|vin|vbat|vbus|avcc|avdd|gnd|vss|agnd|vee|v\+|v-|\+?\d+v\d*)$/i.test(name)) return 'power_in';
  if (/^nc$/i.test(name)) return 'nc';
  return 'passive';
}

function build(editing) {
  const text = (key, placeholder = '') => h('input', { value: form[key], placeholder, oninput: (e) => { form[key] = e.target.value; preview(); } });
  els.name = text('name', 'e.g. TPS54331');
  els.pins = h('tbody');
  els.canvas = h('canvas', { class: 'preview' });
  els.error = h('div', { style: 'color:var(--danger);min-height:18px;font-size:12px' });
  const paste = h('textarea', { rows: 5, placeholder: '1 VCC power_in\n2 IN input\n3 OUT output\n4 GND' });
  dialog.replaceChildren(
    h('div', { class: 'dialog-head' }, h('strong', {}, editing ? 'Edit component' : 'New component'), h('span', { class: 'spacer' }),
      h('span', { class: 'muted' }, 'A box symbol is drawn from the pin table.'), helpButton('dialog/newpart')),
    h('div', { class: 'newpart-body' },
      h('div', { class: 'fields' },
        h('div', { class: 'field' }, h('label', {}, 'Name'), els.name),
        h('div', { class: 'field' }, h('label', {}, 'Reference'), text('prefix', 'U')),
        h('div', { class: 'field' }, h('label', {}, 'Description'), text('description')),
        h('div', { class: 'field' }, h('label', {}, 'Value'), text('value', 'Shown next to the part; defaults to the name')),
        h('div', { class: 'field' }, h('label', {}, 'Footprint'), h('div', { class: 'inline' },
          (() => { const f = text('footprint', 'e.g. Package_SO:SOIC-8_3.9x4.9mm_P1.27mm'); f.setAttribute('list', 'footprint-names'); return f; })(),
          h('datalist', { id: 'footprint-names' }, footprintNames().map((n) => h('option', { value: n }))),
          h('button', { class: 'outline', title: 'Draw a footprint for this part, or change a copy of the one chosen', onclick: editFootprint }, 'Draw…'))),
        h('div', { class: 'field' }, h('label', {}, 'Datasheet'), text('datasheet', 'https://…')),
        h('hr'),
        h('div', { class: 'section-title' }, 'Pins',
          h('button', { class: 'small outline', onclick: () => { form.pins.push({ number: String(form.pins.length + 1), name: '', type: 'passive', side: 'left' }); renderPins(); preview(); } }, '+ Add pin')),
        h('table', { class: 'pin-table' },
          h('thead', {}, h('tr', {}, h('th', {}, 'Number'), h('th', {}, 'Name'), h('th', {}, 'Type'), h('th', {}, 'Side'), h('th'))),
          els.pins),
        h('details', {},
          h('summary', { class: 'muted', style: 'cursor:pointer;margin:4px 0' }, 'Paste a pin list'),
          paste,
          h('div', { class: 'actions', style: 'margin-top:4px' },
            h('button', { class: 'outline', onclick: () => { const rows = parsePinList(paste.value); if (rows.length) { form.pins = rows; renderPins(); preview(); } } }, 'Replace pins with this list'),
            h('span', { class: 'muted', style: 'align-self:center' }, 'One pin per line: number, name, optional type and side.')))),
      h('div', { class: 'fields' }, els.canvas, els.error)),
    h('div', { class: 'dialog-foot' },
      h('button', { class: 'outline', title: 'Move pins, draw your own shape, add units', onclick: drawFreely }, 'Draw the symbol freely…'),
      h('span', { class: 'muted' }, 'Saved to "My components".'),
      h('span', { class: 'spacer' }),
      h('button', { onclick: () => dialog.close() }, 'Cancel'),
      h('button', { class: 'primary', onclick: save }, editing ? 'Save' : 'Save and place')),
  );
  renderPins();
  nextFrame(preview);
}

async function save() {
  if (!form.name.trim()) { els.error.textContent = 'Give the component a name.'; els.name.focus(); return; }
  const dup = duplicates();
  if (dup) { els.error.textContent = dup; return; }
  const sym = preview();
  if (!sym) return;
  try {
    await saveComponent(sym);
    dialog.close();
    onDone(sym);
  } catch (err) {
    fail(err);
  }
}

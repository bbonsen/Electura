// The inspector: properties of whatever is selected.

import { register } from '../shell.js';
import { nextFrame } from '../frame.js';
import { h, icon } from '../ui.js';
import {
  state, on, selected, mutate, find, currentSheet, symbolOf, refOf, setRef, sheetById, goTo, renamePort, usesOf,
  select, unitSuffix, pathKey, setMode, selectBoard,
} from '../store.js';
import { renderPreview } from '../render.js';
import { rotateSelection, flipSelection, duplicateSelection, deleteSelection, fitView } from '../editor.js';
import { boardInspector, openFootprintChooser } from '../board/panels.js';
import { centerOnBoard } from '../board/editor.js';
import { isComponent, fitField, sourceOf } from './fit.js';
import { openPicker } from './picker.js';

let root;

export function initInspector() {
  register({ id: 'inspector', panels: [{ id: 'inspector', side: 'right', title: 'Properties', mount: (el) => { root = el; schedule(); } }] });
  for (const evt of ['selection', 'change', 'nav', 'analysis', 'highlight', 'mode', 'drc', 'theme']) on(evt, schedule);
}

let pending = false;
function schedule() {
  if (pending) return;
  pending = true;
  nextFrame(() => {
    pending = false;
    if (!root) return;
    // Never rebuild under the user's cursor while they type.
    if (root.contains(document.activeElement) && ['INPUT', 'TEXTAREA'].includes(document.activeElement.tagName)) return;
    draw();
  });
}

/** Edit an item of the current sheet by id inside one undo step. */
function edit(id, fn) {
  mutate((project, sheet) => {
    const hit = find(id, sheet);
    if (hit) fn(hit.item, sheet, project);
  });
}

function textField(label, value, commit, opts = {}) {
  const input = h('input', {
    value: value ?? '', placeholder: opts.placeholder || '', spellcheck: false,
    onchange: (e) => commit(e.target.value.trim()),
    onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); e.stopPropagation(); },
  });
  if (opts.focusKey) input.dataset.focus = opts.focusKey;
  return h('div', { class: 'field' }, h('label', {}, label), input);
}

function selectField(label, value, options, commit) {
  return h('div', { class: 'field' }, h('label', {}, label),
    h('select', { onchange: (e) => commit(e.target.value) }, options.map(([v, text]) => h('option', { value: v, selected: v === value }, text))));
}

const actions = (...buttons) => h('div', { class: 'actions' }, ...buttons);
const act = (label, iconName, fn, cls = '') => h('button', { class: 'outline ' + cls, onclick: fn }, iconName ? icon(iconName) : null, label);

function netNameOf(id) {
  const nl = state.analysis?.netlist;
  const idx = nl?.itemNets?.[`${pathKey()}|${id}`];
  return idx == null ? null : nl.nets[idx];
}

// ---------------------------------------------------------------------------------------------

/** Properties with a field of their own, or that belong to something else. */
const KNOWN = new Set(['partNumber', 'footprint', 'lcsc', 'mouser', 'digikey', 'mpn', 'manufacturer', 'datasheet', 'description', 'value', 'height']);

function partView(part) {
  const sym = symbolOf(part);
  const id = part.id;
  const ref = refOf(part);
  const prop = (key) => part.props?.[key] ?? '';
  const setProp = (key) => (v) => edit(id, (p) => {
    p.props ||= {};
    if (v) p.props[key] = v; else delete p.props[key];
  });
  const canvas = h('canvas', { class: 'preview' });
  nextFrame(() => renderPreview(canvas, sym, part.unit));
  const out = [
    h('div', {}, h('h3', {}, sym?.power ? part.value || sym.name : ref + unitSuffix(sym, part.unit)),
      h('div', { class: 'sub' }, sym ? [sym.name, sym.description].filter(Boolean).join(' — ') : `Missing symbol ${part.symbol}`)),
    canvas,
  ];
  const fields = h('div', { class: 'fields' });
  const flag = !sym?.power && !isComponent(part);
  if (flag) {
    out[0] = h('div', {}, h('h3', {}, part.value || sym?.name), h('div', { class: 'sub' }, sym?.description || ''));
  } else if (sym?.power) {
    fields.append(textField('Net', part.value, (v) => edit(id, (p) => { p.value = v || sym.name; }), { focusKey: 'value' }));
  } else {
    fields.append(
      textField('Reference', ref, (v) => v && edit(id, (p) => setRef(p, v))),
      textField('Value', part.value, (v) => edit(id, (p) => { p.value = v; }), { focusKey: 'value' }));
    if ((sym?.units || 1) > 1) {
      const units = Array.from({ length: sym.units }, (_, i) => [String(i + 1), `Unit ${String.fromCharCode(65 + i)}`]);
      fields.append(selectField('Unit', String(part.unit || 1), units, (v) => edit(id, (p) => { p.unit = +v; })));
    }
    const fpField = textField('Footprint', prop('footprint'), setProp('footprint'), { placeholder: 'none yet' });
    const fpInput = fpField.lastChild;
    fpField.append(h('div', { class: 'inline' }, fpInput,
      h('button', { class: 'outline icon', title: 'Choose a footprint', disabled: ref.includes('?'), onclick: () => openFootprintChooser(ref) }, icon('search'))));
    const mpnField = textField('MPN', prop('mpn'), setProp('mpn'));
    const mpnInput = mpnField.lastChild;
    mpnField.append(h('div', { class: 'inline' }, mpnInput,
      h('button', { class: 'outline icon', title: 'Find it at the suppliers', 'aria-label': 'Find it at the suppliers', disabled: ref.includes('?'), onclick: () => openPicker('parts', { target: [ref], query: prop('mpn') }) }, icon('search'))));
    const number = prop('partNumber');
    fields.append(
      ...(number ? [textField('Part number', number, setProp('partNumber'))] : []),
      fpField,
      textField('LCSC part', prop('lcsc'), setProp('lcsc'), { placeholder: 'C12345' }),
      ...[['mouser', 'Mouser part'], ['digikey', 'Digi-Key part']].filter(([k]) => prop(k)).map(([k, label]) => textField(label, prop(k), setProp(k))),
      mpnField,
      textField('Manufacturer', prop('manufacturer'), setProp('manufacturer')),
      textField('Datasheet', prop('datasheet'), setProp('datasheet'), { placeholder: 'https://…' }),
      // The fields that came with an approved part.
      ...(number ? Object.keys(part.props).filter((k) => !KNOWN.has(k)).map((k) => textField(k, prop(k), setProp(k))) : []),
      fitField([sourceOf(part)]));
    if (usesOf(currentSheet().id) > 1) {
      fields.append(h('div', { class: 'muted', style: 'font-size:12px' }, state.config
        ? 'This sheet is used more than once. The reference and "Do not fit" belong to this use of it; everything else counts for every use.'
        : 'This sheet is used more than once. The reference belongs to this use of it; everything else, also "Do not fit", counts for every use.'));
    }
  }
  const onBoard = !flag && state.project.board?.components.find((c) => c.ref === ref);
  out.push(fields, actions(
    act('Rotate', 'rotate', rotateSelection), act('Flip', 'flip', () => flipSelection('h')),
    act('Duplicate', 'plus', duplicateSelection), act('Delete', 'trash', deleteSelection, 'danger'),
    onBoard ? act('Show on board', 'enter', () => {
      setMode('board');
      selectBoard(['c:' + ref]);
      nextFrame(() => centerOnBoard(onBoard.x, onBoard.y, 0));
    }) : null));
  return out;
}

function labelView(l) {
  const id = l.id;
  const kinds = [['local', 'Net label'], ['global', 'Global label'], ['port', 'Sheet port']];
  const dirs = [['in', 'Input'], ['out', 'Output'], ['bidir', 'Bidirectional'], ['passive', 'Passive']];
  const fields = h('div', { class: 'fields' },
    textField('Name', l.text, (v) => v && mutate((_, sheet) => {
      const item = find(id, sheet)?.item;
      if (!item) return;
      if (item.kind === 'port') renamePort(sheet, item, v); else item.text = v;
    })),
    selectField('Kind', l.kind || 'local', kinds, (v) => edit(id, (item) => { item.kind = v; if (v === 'port') item.dir ||= 'passive'; else delete item.dir; })));
  if (l.kind === 'port') fields.append(selectField('Direction', l.dir || 'passive', dirs, (v) => edit(id, (item) => { item.dir = v; })));
  const help = {
    local: 'Wires with the same net label on this sheet are connected. Use D[0..7] or I2C{SDA,SCL} on a bus.',
    global: 'Connected to every global label and power symbol of the same name, on all sheets.',
    port: 'An input or output of this sheet. It appears as a pin on every block that shows this sheet.',
  }[l.kind || 'local'];
  return [
    h('div', {}, h('h3', {}, l.text), h('div', { class: 'sub' }, kinds.find((k) => k[0] === (l.kind || 'local'))[1])),
    fields,
    h('div', { class: 'muted', style: 'font-size:12px' }, help),
    actions(act('Rotate', 'rotate', rotateSelection), act('Delete', 'trash', deleteSelection, 'danger')),
  ];
}

function wireView(w) {
  const net = netNameOf(w.id);
  return [
    h('div', {}, h('h3', {}, w.bus ? 'Bus' : 'Wire'), h('div', { class: 'sub' }, w.bus ? 'Carries several named nets' : net ? `Net ${net.name}` : '')),
    w.bus ? null : h('div', { class: 'fields' },
      h('div', { class: 'field' }, h('label', {}, 'Net'), h('span', { style: 'user-select:text' }, net?.name || '—')),
      h('div', { class: 'field' }, h('label', {}, 'Pins'), h('span', { class: 'muted', style: 'user-select:text' }, net?.nodes.map((n) => `${n.ref}.${n.pin}`).join(', ') || '—'))),
    actions(
      act(w.bus ? 'Make it a wire' : 'Make it a bus', w.bus ? 'wire' : 'bus', () => edit(w.id, (item) => { if (item.bus) delete item.bus; else item.bus = true; })),
      w.bus ? null : act('Select net', 'select', () => {
        const nets = state.analysis?.netlist?.itemNets || {};
        const idx = nets[`${pathKey()}|${w.id}`];
        if (idx == null) return;
        select(currentSheet().wires.filter((x) => nets[`${pathKey()}|${x.id}`] === idx).map((x) => x.id));
      }),
      act('Delete', 'trash', deleteSelection, 'danger')),
  ];
}

/** Sheets a block may show without the sheet ending up inside itself. */
function allowedSheets(hostSheetId) {
  const reaches = (from, target, seen = new Set()) => {
    if (from === target) return true;
    if (seen.has(from)) return false;
    seen.add(from);
    return (sheetById(from)?.blocks || []).some((b) => reaches(b.sheet, target, seen));
  };
  return state.project.sheets.filter((s) => s.id !== state.project.root && !reaches(s.id, hostSheetId));
}

function blockView(b) {
  const id = b.id;
  const child = sheetById(b.sheet);
  const options = allowedSheets(currentSheet().id).map((s) => [s.id, s.name]);
  const sides = ['left', 'right', 'top', 'bottom'];
  const pinRows = [...(b.pins || [])].sort((p, q) => sides.indexOf(p.side) - sides.indexOf(q.side) || p.pos - q.pos).map((pin) => {
    const move = (delta) => edit(id, (item) => {
      const same = item.pins.filter((p) => p.side === pin.side).sort((p, q) => p.pos - q.pos);
      const i = same.findIndex((p) => p.name === pin.name);
      const other = same[i + delta];
      if (!other) return;
      const me = same[i];
      [me.pos, other.pos] = [other.pos, me.pos];
    });
    return h('div', { class: 'pin-row' },
      h('span', { title: pin.name }, pin.name),
      h('select', { onchange: (e) => edit(id, (item) => {
        const p = item.pins.find((x) => x.name === pin.name);
        const taken = new Set(item.pins.filter((x) => x.side === e.target.value).map((x) => x.pos));
        p.side = e.target.value;
        p.pos = 10;
        while (taken.has(p.pos)) p.pos += 10;
      }) }, sides.map((s) => h('option', { value: s, selected: s === pin.side }, s[0].toUpperCase() + s.slice(1)))),
      h('button', { class: 'icon small', title: 'Move up', onclick: () => move(-1) }, icon('up')),
      h('button', { class: 'icon small', title: 'Move down', onclick: () => move(1) }, icon('down')));
  });
  return [
    h('div', {}, h('h3', {}, b.name), h('div', { class: 'sub' }, child ? `Sub-sheet block showing "${child.name}"` : 'The sheet of this block is missing')),
    h('div', { class: 'fields' },
      textField('Name', b.name, (v) => v && edit(id, (item, _sheet, project) => {
        const sheet = project.sheets.find((s) => s.id === item.sheet);
        // A sheet shown by one block is named after it.
        if (sheet && sheet.name === item.name && usesOf(sheet.id) === 1) sheet.name = v;
        item.name = v;
      })),
      selectField('Shows sheet', b.sheet, options, (v) => edit(id, (item) => { item.sheet = v; }))),
    actions(act('Open', 'enter', () => { goTo([...state.path, id]); fitView(); }), act('Delete', 'trash', deleteSelection, 'danger')),
    h('hr'),
    h('div', { class: 'section-title' }, 'Pins'),
    pinRows.length ? h('div', { class: 'fields' }, pinRows, h('div', { class: 'muted', style: 'font-size:12px;line-height:1.6' }, 'On the sheet, drag a pin along its edge to move it.'))
      : h('div', { class: 'muted', style: 'font-size:12px;line-height:1.6' }, 'No pins yet. Open the sheet and add ports (the Port tool): each port becomes a pin here, inputs on the left and outputs on the right.'),
  ];
}

function textView(t) {
  return [
    h('div', {}, h('h3', {}, 'Note')),
    h('div', { class: 'fields' },
      h('textarea', { rows: 4, value: t.text, onchange: (e) => edit(t.id, (item) => { item.text = e.target.value; }), onkeydown: (e) => e.stopPropagation() }),
      selectField('Size', String(t.size || 5), [['4', 'Small'], ['5', 'Normal'], ['8', 'Large'], ['12', 'Title']], (v) => edit(t.id, (item) => { item.size = +v; }))),
    actions(act('Delete', 'trash', deleteSelection, 'danger')),
  ];
}

function multiView(items) {
  const parts = items.filter((i) => i.kind === 'parts' && isComponent(i.item));
  const out = [h('div', {}, h('h3', {}, `${items.length} items selected`),
    h('div', { class: 'sub' }, Object.entries(items.reduce((m, i) => ((m[i.kind] = (m[i.kind] || 0) + 1), m), {})).map(([k, n]) => `${n} ${k}`).join(', ')))];
  if (parts.length > 1) {
    const common = (get) => { const v = get(parts[0].item); return parts.every((p) => get(p.item) === v) ? v : ''; };
    const ids = parts.map((p) => p.item.id);
    const setAll = (fn) => (v) => v && mutate((_, sheet) => { for (const id of ids) { const p = find(id, sheet)?.item; if (p) fn(p, v); } });
    out.push(h('div', { class: 'fields' },
      textField('Value', common((p) => p.value), setAll((p, v) => { p.value = v; }), { placeholder: 'mixed' }),
      textField('Footprint', common((p) => p.props?.footprint ?? ''), setAll((p, v) => { (p.props ||= {}).footprint = v; }), { placeholder: 'mixed' }),
      fitField(parts.map((p) => sourceOf(p.item)))));
  }
  out.push(actions(act('Rotate', 'rotate', rotateSelection), act('Duplicate', 'plus', duplicateSelection), act('Delete', 'trash', deleteSelection, 'danger')));
  return out;
}

function sheetView() {
  const sheet = currentSheet();
  const nl = state.analysis?.netlist;
  const tips = [
    ['Add part', 'A'], ['Wire', 'W'], ['Bus', 'B'], ['Net label', 'L'], ['Power symbol', 'P'], ['Sub-sheet block', 'S'],
    ['Rotate / flip', 'R / X'], ['Fit to window', 'F'], ['Pan', 'Space + drag'], ['Up one sheet', 'U'],
  ];
  const view = [
    h('div', {}, h('h3', {}, sheet.name), h('div', { class: 'sub' }, state.path.length ? 'Sub-sheet' : 'Top sheet')),
    h('div', { class: 'fields' },
      textField('Sheet name', sheet.name, (v) => v && mutate((project) => { project.sheets.find((s) => s.id === sheet.id).name = v; }))),
  ];
  if (state.highlightNet != null && nl?.nets[state.highlightNet]) {
    const net = nl.nets[state.highlightNet];
    view.push(h('hr'), h('div', { class: 'section-title' }, 'Highlighted net'),
      h('div', {}, h('strong', { style: 'user-select:text' }, net.name)),
      h('div', { class: 'muted', style: 'user-select:text;font-size:12px;line-height:1.6' }, net.nodes.map((n) => `${n.ref}.${n.pin}`).join(', ') || 'No pins'));
  }
  if (nl) {
    view.push(h('hr'), h('div', { class: 'section-title' }, 'Project'),
      h('div', { class: 'tips' },
        h('div', {}, 'Components', h('span', {}, nl.components.length)),
        h('div', {}, 'Nets', h('span', {}, nl.nets.filter((n) => n.nodes.length > 1).length)),
        h('div', {}, 'Sheets', h('span', {}, nl.instances.length))));
  }
  view.push(h('hr'), h('div', { class: 'section-title' }, 'Shortcuts'),
    h('div', { class: 'tips' }, tips.map(([a, k]) => h('div', {}, a, h('kbd', {}, k)))));
  return view;
}

function draw() {
  if (state.mode === 'board') return void root.replaceChildren(...boardInspector().flat(Infinity).filter(Boolean));
  const items = selected();
  let view;
  if (!items.length) view = sheetView();
  else if (items.length > 1) view = multiView(items);
  else {
    const { kind, item } = items[0];
    view = kind === 'parts' ? partView(item) : kind === 'labels' ? labelView(item) : kind === 'wires' ? wireView(item)
      : kind === 'blocks' ? blockView(item) : kind === 'texts' ? textView(item)
        : [h('div', {}, h('h3', {}, 'No-connect flag'), h('div', { class: 'sub' }, 'Marks a pin as intentionally unconnected.')), actions(act('Delete', 'trash', deleteSelection, 'danger'))];
  }
  root.replaceChildren(...view.flat().filter(Boolean));
}

/** Put the cursor in a field of the inspector (used when a part is double-clicked). */
export function focusField(key) {
  nextFrame(() => nextFrame(() => {
    const input = root.querySelector(`[data-focus="${key}"]`);
    if (input) { input.focus(); input.select(); }
  }));
}

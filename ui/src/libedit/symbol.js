// The symbol editor: pins, lines, shapes and text drawn freely, for one or several units, with a
// running check.

import { h, toast, fail } from '../ui.js';
import { call } from '../core.js';
import * as platform from '../platform.js';
import * as lib from '../library.js';
import { state, mutate } from '../store.js';
import { theme, drawSymbol, partColors, FONT } from '../render.js';
import { tidy } from '../board/pads.js';
import { footprintByName, catalog } from '../board/board.js';
import * as S from './shapes.js';
import { createFrame, findings, keysOf, slug } from './frame.js';
import { register } from '../shell.js';
import { openFootprintEditor } from './footprint.js';
import { num, text, pick, check, common, section, buttons, button, fmt } from './fields.js';

export const PIN_TYPES = [
  ['passive', 'Passive'], ['input', 'Input'], ['output', 'Output'], ['bidirectional', 'Bidirectional'], ['tri_state', 'Tri-state'],
  ['power_in', 'Power in'], ['power_out', 'Power out'], ['open_collector', 'Open collector'], ['open_emitter', 'Open emitter'],
  ['nc', 'Not connected'], ['unspecified', 'Unspecified'],
];
const SIDES = [['right', 'Left of the body'], ['left', 'Right of the body'], ['down', 'Above the body'], ['up', 'Below the body']];
/** Wires end on this grid, so pins do as well. */
const PIN_GRID = 5;
const clone = (o) => JSON.parse(JSON.stringify(o));
const isPin = (key) => key[0] === 'p';
const at = (key) => +key.slice(1);

let frame = null;
let ctxt = {};
let unit = 1;
let pinTemplate = null;
let typeText = false;
const AT_ORIGIN = () => ({ x: 0, y: 0, rot: 0, mirror: false, unit });

const inView = (item) => !item.unit || item.unit === unit;
/** New items belong to the unit in view, or to the whole symbol when it has only one. */
const own = (d) => ((d.units || 1) > 1 ? { unit } : {});
const numbers = (d) => d.pins.map((p) => p.number);
const template = () => pinTemplate || { dir: 'right', length: 10, type: 'passive' };

const adapter = {
  emptyBox: [-40, -30, 40, 30],
  fitZoom: 9,
  keys: (d) => [...(d.graphics || []).flatMap((g, i) => (inView(g) ? ['g' + i] : [])), ...(d.pins || []).flatMap((p, i) => (inView(p) ? ['p' + i] : []))],
  item: (d, key) => (isPin(key) ? d.pins?.[at(key)] : d.graphics?.[at(key)]),
  box: (it, key) => (isPin(key) ? S.pinBox(it) : S.graphicBox(it)),
  hit: (it, key, x, y, slack) => (isPin(key) ? S.hitPin(it, x, y, slack) : S.hitGraphic(it, x, y, slack)),
  anchor: (it, key) => (isPin(key) || it.t === 'text' || it.t === 'rect' ? [it.x, it.y] : it.t === 'line' ? it.pts[0] : [it.cx, it.cy]),
  move(it, key, dx, dy) { if (isPin(key)) { it.x = tidy(it.x + dx); it.y = tidy(it.y + dy); } else S.moveGraphic(it, dx, dy); },
  rotate: (it, key, cx, cy) => (isPin(key) ? S.rotatePin(it, cx, cy) : S.rotateGraphic(it, cx, cy)),
  mirror: (it, key, cx) => (isPin(key) ? S.mirrorPin(it, cx) : S.mirrorGraphic(it, cx)),
  handles: (it, key) => (isPin(key) ? [] : S.graphicHandles(it)),
  dragHandle: (it, key, id, x, y) => S.dragGraphicHandle(it, id, x, y),
  snap: (tool, keys) => (tool === 'pin' || keys.some(isPin) ? PIN_GRID : 0),
  remove(d, keys) {
    const gone = new Set(keys);
    d.pins = d.pins.filter((_, i) => !gone.has('p' + i));
    d.graphics = d.graphics.filter((_, i) => !gone.has('g' + i));
  },
  copy(d, key) {
    if (!isPin(key)) return 'g' + (d.graphics.push(clone(d.graphics[at(key)])) - 1);
    const p = { ...clone(d.pins[at(key)]), number: S.freeNumber(numbers(d)) };
    return 'p' + (d.pins.push(p) - 1);
  },
  turnGhost() { const p = { ...template() }; S.turnPin(p); pinTemplate = p; },
  place(d, t, x, y) {
    if (t === 'text') return 'g' + (d.graphics.push({ t: 'text', x, y, text: 'Text', size: 5, anchor: 'middle', ...own(d) }) - 1);
    const { dir, length, type } = template();
    return 'p' + (d.pins.push({ number: S.freeNumber(numbers(d)), name: '', x, y, dir, length, type, ...own(d) }) - 1);
  },
  shape: (d, t, g) => 'g' + (d.graphics.push({ ...g, ...(g.t === 'rect' ? { fill: 'body' } : {}), ...own(d) }) - 1),
  colors: () => ({ bg: theme.bg, grid: theme.grid, select: theme.select, axis: theme.grid }),
  stroke(ctx, g) { drawSymbol(ctx, { pins: [], graphics: [g] }, AT_ORIGIN(), partColors(true)); },

  draw(ctx, surface, px) {
    const d = surface.doc;
    const shown = { ...d, pins: d.pins.filter((p) => !p.hidden) };
    drawSymbol(ctx, shown, AT_ORIGIN(), partColors(false));
    ctx.lineWidth = px;
    for (const p of d.pins) {
      if (!inView(p)) continue;
      // Where wires attach; hidden pins are shown only here.
      ctx.strokeStyle = p.hidden ? theme.note : theme.wire;
      ctx.beginPath();
      ctx.arc(p.x, p.y, 1.4, 0, Math.PI * 2);
      ctx.stroke();
      if (!p.hidden) continue;
      ctx.setLineDash([2, 1.5]);
      ctx.beginPath();
      ctx.moveTo(p.x, p.y);
      ctx.lineTo(...S.pinEnd(p));
      ctx.stroke();
      ctx.setLineDash([]);
    }
  },
  drawSelected(ctx, it, key, px) {
    if (isPin(key) && it.hidden) {
      ctx.strokeStyle = theme.select;
      ctx.lineWidth = 2 * px;
      ctx.beginPath(); ctx.moveTo(it.x, it.y); ctx.lineTo(...S.pinEnd(it)); ctx.stroke();
      return;
    }
    const d = frame.surface.doc;
    drawSymbol(ctx, { ...d, pins: isPin(key) ? [it] : [], graphics: isPin(key) ? [] : [{ ...it, fill: it.fill === 'solid' ? 'solid' : undefined }] }, AT_ORIGIN(), partColors(true));
  },
  drawGhost(ctx, surface, x, y) {
    if (surface.tool === 'text') {
      ctx.fillStyle = theme.outline;
      ctx.font = `5px ${FONT}`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText('Text', x, y);
      return;
    }
    drawSymbol(ctx, { pins: [{ ...template(), name: '', number: S.freeNumber(numbers(surface.doc)), x, y }], graphics: [] }, AT_ORIGIN(), partColors(false));
  },
};

// ---- right panel ----------------------------------------------------------------------------------------------

const change = (fn) => frame.surface.edit(() => { for (const s of frame.surface.selected) fn(s.item, s.key); });
const flag = (key) => (v) => change((x) => { if (v) x[key] = true; else delete x[key]; });

/** Which unit items belong to; only for symbols with several. */
function unitField(items) {
  const n = frame.surface.doc.units || 1;
  if (n < 2) return null;
  return pick('Unit', common(items, (i) => i.unit || 0), [[0, 'All units'], ...Array.from({ length: n }, (_, i) => [i + 1, `Unit ${unitName(i + 1)}`])],
    (v) => change((i) => { if (+v) i.unit = +v; else delete i.unit; }));
}
const unitName = (n) => String.fromCharCode(64 + n);

function pinFields(pins) {
  const get = (f) => common(pins, f);
  if (pins.length) { const p = pins.at(-1); pinTemplate = { dir: p.dir || 'right', length: p.length ?? 10, type: p.type || 'passive' }; }
  return section(pins.length === 1 ? `Pin ${pins[0].number || pins[0].name}` : `${pins.length} pins`,
    text('Number', get((p) => p.number), (v) => change((p) => { p.number = v; }), { title: 'The pad of the footprint this pin belongs to' }),
    text('Name', get((p) => p.name || ''), (v) => change((p) => { p.name = v; }), { placeholder: 'e.g. VCC, ~{RESET}', title: 'Write ~{NAME} for an inverted signal' }),
    pick('Type', get((p) => p.type || 'passive'), PIN_TYPES, (v) => change((p) => { p.type = v; }), 'The electrical check goes by this'),
    pick('Side', get((p) => p.dir || 'right'), SIDES, (v) => change((p) => { p.dir = v; })),
    num('Length', get((p) => p.length ?? 10), (v) => change((p) => { p.length = v; }), { unit: '', min: 0 }),
    num('X', get((p) => p.x), (v) => change((p) => { p.x = v; }), { unit: '' }),
    num('Y', get((p) => p.y), (v) => change((p) => { p.y = v; }), { unit: '' }),
    unitField(pins),
    check('Bubble', get((p) => !!p.inverted), flag('inverted'), 'inverted'),
    check('Clock', get((p) => !!p.clock), flag('clock'), 'wedge at the body'),
    check('Hidden', get((p) => !!p.hidden), flag('hidden'), 'not drawn on sheets'));
}

function graphicFields(items) {
  const one = items.length === 1 ? items[0] : null;
  const get = (f) => common(items, f);
  const set = (key) => (v) => change((g) => { g[key] = v; });
  const names = { line: 'Line', rect: 'Rectangle', circle: 'Circle', arc: 'Arc', text: 'Text' };
  const fillable = items.every((g) => g.t === 'rect' || g.t === 'circle' || g.closed);
  const o = { unit: '' };
  return section(one ? names[one.t] : `${items.length} drawings`,
    one?.t === 'text' ? [
      text('Text', one.text, set('text')), num('Size', one.size ?? 5, set('size'), { ...o, min: 1 }),
      pick('Align', one.anchor || 'middle', [['start', 'Left'], ['middle', 'Centre'], ['end', 'Right']], set('anchor')),
    ] : null,
    one?.t === 'rect' || one?.t === 'text' ? [num('X', one.x, set('x'), o), num('Y', one.y, set('y'), o)] : null,
    one?.t === 'rect' ? [num('Width', one.w, set('w'), { ...o, min: 0.1 }), num('Height', one.h, set('h'), { ...o, min: 0.1 })] : null,
    one?.t === 'circle' || one?.t === 'arc' ? [num('Centre X', one.cx, set('cx'), o), num('Centre Y', one.cy, set('cy'), o), num('Radius', one.r, set('r'), { ...o, min: 0.1 })] : null,
    one?.t === 'line' && one.pts.length > 2 ? check('Closed', !!one.closed, (v) => change((g) => { if (v) g.closed = true; else { delete g.closed; delete g.fill; } })) : null,
    fillable ? pick('Fill', get((g) => g.fill || 'none'), [['none', 'None'], ['body', 'Body colour'], ['solid', 'Solid']], (v) => change((g) => { if (v === 'none') delete g.fill; else g.fill = v; })) : null,
    unitField(items));
}

function editFootprint(d) {
  const current = footprintByName(d.props?.footprint);
  openFootprintEditor({
    footprint: current, pins: numbers(d).filter(Boolean), name: d.name ? slug(d.name) : '',
    onSave: (fp) => frame.surface.edit((x) => { (x.props ||= {}).footprint = fp.id; }),
  });
}

function drawRight(el) {
  const s = frame.surface, d = s.doc, sel = s.selected;
  const pins = sel.filter((x) => isPin(x.key)).map((x) => x.item), drawings = sel.filter((x) => !isPin(x.key)).map((x) => x.item);
  if (sel.length) {
    el.replaceChildren(
      pins.length && !drawings.length ? pinFields(pins) : drawings.length && !pins.length ? graphicFields(drawings)
        : section(`${sel.length} selected`, h('p', {}, 'Pins and drawings together can be moved, copied, turned and deleted.')),
      section('Arrange', buttons(
        button('Rotate', () => s.rotate(), 'R'), button('Mirror', () => s.mirror(), 'X'),
        button('Duplicate', () => s.duplicate(), 'Ctrl+D'), button('Delete', () => s.remove(), 'Del', 'outline danger'))));
    if (typeText) { typeText = false; el.querySelector('input')?.select(); }
    return;
  }
  const prop = (key) => (v) => s.edit((x) => { if (v) (x.props ||= {})[key] = v; else if (x.props) delete x.props[key]; });
  const units = d.units || 1;
  el.replaceChildren(
    section('Component',
      text('Reference', d.prefix, (v) => s.edit((x) => { x.prefix = v || 'U'; }), { title: 'The letter its number starts with: R, C, U …' }),
      text('Value', d.props?.value, prop('value'), { placeholder: d.name || 'defaults to the name' }),
      text('Description', d.description, (v) => s.edit((x) => { x.description = v; })),
      text('Keywords', d.keywords, (v) => s.edit((x) => { x.keywords = v; }), { placeholder: 'words to find it by' }),
      text('Footprint', d.props?.footprint, prop('footprint'), { placeholder: 'e.g. SOIC-8_3.9x4.9mm_P1.27mm', extra: button(footprintByName(d.props?.footprint) ? 'Edit…' : 'Draw…', () => editFootprint(d), 'Open the footprint editor', 'outline small') }),
      text('Datasheet', d.props?.datasheet, prop('datasheet'), { placeholder: 'https://…' })),
    section('Units', h('p', {}, 'Parts with several gates or halves are placed one unit at a time.'),
      num('Units', units, async (v) => {
        const n = Math.min(26, Math.max(1, Math.round(v)));
        const lost = d.pins.some((p) => p.unit > n) || d.graphics.some((g) => g.unit > n);
        if (lost && !await platform.confirm('This also removes the pins and drawings of the units that go. Continue?')) return frame.panels();
        unit = Math.min(unit, n);
        s.edit((x) => {
          x.units = n;
          x.pins = x.pins.filter((p) => !(p.unit > n));
          x.graphics = x.graphics.filter((g) => !(g.unit > n));
          // What was drawn before there were units belongs to the first.
          if (units === 1 && n > 1) for (const i of [...x.pins, ...x.graphics]) i.unit = 1;
          if (n === 1) for (const i of [...x.pins, ...x.graphics]) delete i.unit;
        });
        frame.drawTools();
      }, { unit: '', min: 1 })),
    section('Pin texts',
      check('Names', !d.hidePinNames, (v) => s.edit((x) => { if (v) delete x.hidePinNames; else x.hidePinNames = true; }), 'shown'),
      check('Numbers', !d.hidePinNumbers, (v) => s.edit((x) => { if (v) delete x.hidePinNumbers; else x.hidePinNumbers = true; }), 'shown')));
}

// ---- left panel -------------------------------------------------------------------------------------------------------

/** Findings about the symbol and, when its footprint is known, about the two together. */
function runCheck(d) {
  try {
    const out = call('symbol.check', { symbol: { ...d, id: d.id || 'user:new', name: d.name || '', prefix: d.prefix || 'U' } });
    const name = d.props?.footprint;
    if (name) {
      const fp = footprintByName(name);
      if (!fp) out.push({ severity: 'warning', message: `The footprint ${name} is not known here.` });
      else out.push(...call('footprint.check', { footprint: { ...fp, id: fp.id || name, name: fp.name || name }, pins: numbers(d) }).filter((i) => i.code === 'pin-without-pad' || i.code === 'pad-without-pin').map(({ items, ...i }) => i));
    }
    return out;
  } catch (err) {
    return [{ severity: 'error', message: err.message }];
  }
}

/** Show the unit an item is in, then select it. */
function reveal(keys) {
  const s = frame.surface;
  const first = s.item(keys[0]);
  if (first?.unit && first.unit !== unit) unit = first.unit;
  s.setTool('select');
  s.select(keys.filter((k) => s.item(k) && inView(s.item(k))));
}

function drawLeft(el) {
  const s = frame.surface, d = s.doc;
  const types = Object.fromEntries(PIN_TYPES);
  el.replaceChildren(
    section('Check', findings(runCheck(d), 'Nothing to complain about.', (items) => reveal(items.map((i) => 'p' + i)))),
    section(`Pins (${d.pins.length})`, h('div', { class: 'le-list', style: 'max-height:none' }, d.pins.map((p, i) => h('div', {
      class: 'row' + (s.selection.has('p' + i) ? ' active' : ''),
      onclick: (e) => (e.shiftKey ? s.select([...s.selection, 'p' + i]) : reveal(['p' + i])),
    }, h('span', {}, p.number || '–'), h('span', {}, (p.name || '').replace(/~\{([^}]*)\}/g, '$1')), h('span', { class: 'muted' }, (d.units > 1 && p.unit ? unitName(p.unit) + ' · ' : '') + types[p.type || 'passive']))))));
}

// ---- saving -----------------------------------------------------------------------------------------------------------------

/**
 * Put a component in the user's library, and bring along the copy in the open project, so that
 * parts already placed show the change. Returns whether the project uses it.
 */
export async function saveComponent(sym) {
  await lib.addToLibrary(lib.LIB_MINE, [sym]);
  const used = !!state.project.symbols[sym.id];
  if (used) mutate((p) => { p.symbols[sym.id] = clone(sym); });
  return used;
}

async function save() {
  const d = frame.surface.doc;
  if (!d.name?.trim()) { frame.el.name.focus(); return toast('Give the component a name first.', 'error'); }
  if (!d.pins.length) return toast('A component needs at least one pin.', 'error');
  const sym = { ...clone(d), id: 'user:' + slug(d.name), category: lib.LIB_MINE, prefix: d.prefix || 'U' };
  sym.keywords ||= d.name.toLowerCase();
  sym.props = { ...(sym.props || {}), value: sym.props?.value || d.name };
  if (sym.id !== ctxt.id && lib.findSymbol(sym.id) && !await platform.confirm(`You already have a component called ${d.name}. Replace it?`)) return;
  try {
    const used = await saveComponent(sym);
    const done = ctxt.onSave;
    frame.close(true);
    toast(used ? `${d.name} saved; parts in this project follow.` : `${d.name} is in your library.`);
    done?.(sym);
  } catch (err) {
    fail(err);
  }
}

// ---- opening ------------------------------------------------------------------------------------------------------------------

export const TOOLS = [
  { id: 'select', icon: 'select', tip: 'Select and move', key: 'V' },
  { divider: true },
  { id: 'pin', icon: 'pin', tip: 'Pin', key: 'P' },
  { divider: true },
  { id: 'line', icon: 'line', tip: 'Line', key: 'L' },
  { id: 'rect', icon: 'rect', tip: 'Rectangle', key: 'B' },
  { id: 'circle', icon: 'circle', tip: 'Circle', key: 'C' },
  { id: 'arc', icon: 'arc', tip: 'Arc', key: 'A' },
  { id: 'text', icon: 'text', tip: 'Text', key: 'T' },
];
register({ id: 'symbol-editor', keys: keysOf(TOOLS, 'In the symbol editor') });

function build() {
  frame = createFrame({
    id: 'symbol-editor',
    adapter, save, drawLeft, drawRight,
    zoom: { minZoom: 0.5, maxZoom: 80 },
    grid: 5,
    grids: [[1, 'Grid 1'], [2.5, 'Grid 2.5'], [5, 'Grid 5'], [10, 'Grid 10']],
    tools: TOOLS,
    hints: {
      select: 'Drag to move · drag around to select · R turns · X mirrors · hold Alt to leave the grid',
      pin: 'Click where the wire attaches, numbered on · R turns the pin · Esc when done',
      line: 'Click the corners · Enter ends · click the first corner to close',
      rect: 'Drag from corner to corner', circle: 'Drag from the centre', arc: 'Click both ends, then a point in between',
      text: 'Click where the text should go, then type it on the right',
    },
    options: () => {
      const n = frame?.surface.doc.units || 1;
      if (n < 2) return [];
      return [h('div', { class: 'seg' }, Array.from({ length: n }, (_, i) => h('button', {
        class: unit === i + 1 ? 'active' : '',
        onclick: () => { unit = i + 1; frame.surface.select([]); frame.drawTools(); },
      }, `Unit ${unitName(i + 1)}`)))];
    },
  });
  // A text is typed right after it is placed.
  frame.surface.on('placed', () => {
    const s = frame.surface;
    if (s.tool !== 'text') return;
    const key = s.placed;
    s.setTool('select');
    s.select([key]);
    typeText = true;
  });
}

/** Open the editor on a symbol (one of the user's own is changed, any other is copied) or empty. */
export function openSymbolEditor({ symbol = null, onSave = null } = {}) {
  if (!frame) build();
  const isOwn = symbol?.id?.startsWith('user:');
  const doc = symbol ? clone(symbol) : { name: '', prefix: 'U', description: '', units: 1, pins: [], graphics: [], props: {} };
  delete doc._lib;
  doc.pins ||= [];
  doc.graphics ||= [];
  if (symbol && !isOwn && !symbol._draft) { doc.name = `${doc.name} custom`; if (doc.props?.value === symbol.name) delete doc.props.value; }
  delete doc._draft;
  ctxt = { id: isOwn && !symbol._draft ? symbol.id : null, onSave };
  unit = 1;
  // New pins are as long as the ones that are there.
  pinTemplate = doc.pins.length ? { dir: 'right', length: doc.pins[0].length ?? 10, type: 'passive' } : null;
  frame.open(doc, { title: symbol && isOwn && !symbol._draft ? 'Edit symbol' : 'New symbol', note: 'Saved to "My components".' });
  frame.drawTools();
}

/** Footprint names to suggest while typing. */
export const footprintNames = () => [...new Set([...lib.allFootprints().map((f) => f.id), ...catalog().map((c) => c.id)])];

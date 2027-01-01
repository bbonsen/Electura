// The schematic's part of the window: its tools, its commands, and the check that runs while you
// draw. The canvas itself is editor.js, the panels are in panels/.

import { register } from './shell.js';
import { call } from './core.js';
import { state, on, emit, mutate, currentSheet, inGesture, setTool } from './store.js';
import { initEditor, requestDraw } from './editor.js';
import * as lib from './library.js';
import { h, toast, fail, showMenu } from './ui.js';
import { initPicker, openPicker } from './panels/picker.js';
import { initNewPart, openNewPart } from './panels/newpart.js';
import { initInspector, focusField } from './panels/inspector.js';
import { initSidebar } from './panels/sidebar.js';

const $ = (id) => document.getElementById(id);

// ---- tools -------------------------------------------------------------------------------------

const labelKind = () => (state.tool === 'label' ? state.toolOpts.kind || 'local' : null);
const placing = () => (state.tool === 'place' ? state.toolOpts.symbol : null);
const PLACE_HINT = 'Click to place · R rotates · X flips · Esc when done';

function openPowerMenu() {
  const button = document.querySelector('#toolbar [data-tool="power"]');
  showMenu(button, lib.powerSymbols().map((s) => ({ label: s.props?.value || s.name, action: () => setTool('place', { symbol: s }) })), 'right');
}

function labelOptions(bar) {
  const o = state.toolOpts;
  const seg = (items, current, apply) => h('div', { class: 'seg' }, items.map(([value, text]) =>
    h('button', { class: value === current ? 'active' : '', onclick: () => { apply(value); emit('tool'); requestDraw(); } }, text)));
  bar.append(seg([['local', 'Net'], ['global', 'Global'], ['port', 'Port']], o.kind || 'local', (v) => { o.kind = v; if (v === 'port') o.dir ||= 'in'; }));
  if (o.kind === 'port') bar.append(seg([['in', 'Input'], ['out', 'Output'], ['bidir', 'Both'], ['passive', 'Passive']], o.dir || 'in', (v) => { o.dir = v; }));
}

function placeOptions(bar) {
  const s = placing();
  if (s) bar.append(h('span', { style: 'padding:0 8px' }, 'Placing ', h('strong', {}, state.toolOpts.value || s.props?.value || s.name)));
}

const TOOLS = [
  { id: 'select', icon: 'select', tip: 'Select and move', key: 'V' },
  {
    id: 'wire', icon: 'wire', tip: 'Wire', key: 'W',
    hint: 'Click to start, click to turn, click a pin or wire to finish · Right-click or Enter ends · / flips the corner · Esc cancels',
  },
  { id: 'bus', icon: 'bus', tip: 'Bus', key: 'B', hint: 'Draw a bus like a wire, then label it D[0..7] or I2C{SDA,SCL} · wires that end on it are its members' },
  {
    id: 'label', icon: 'label', tip: 'Net label', key: 'L', opts: { kind: 'local' }, active: () => !!labelKind() && labelKind() !== 'port', options: labelOptions,
    hint: 'Click a wire or pin to name its net · R rotates',
  },
  {
    id: 'port', icon: 'port', tip: 'Sheet port (input / output)', choose: () => setTool('label', { kind: 'port', dir: 'in' }), active: () => labelKind() === 'port', options: labelOptions,
    hint: 'Click to add a port · it becomes a pin on this sheet\'s block one level up · R rotates',
  },
  {
    id: 'power', icon: 'power', tip: 'Power symbol', key: 'P', choose: openPowerMenu, active: () => !!placing()?.power, options: placeOptions,
    hint: 'Click a pin or wire end to connect it to this supply · R rotates · Esc when done',
  },
  { id: 'place', group: 'add', icon: 'part', tip: 'Add part', key: 'A', choose: () => openPicker(), active: () => state.tool === 'place' && !placing()?.power, options: placeOptions, hint: PLACE_HINT },
  { id: 'block', group: 'add', icon: 'block', tip: 'Sub-sheet block', key: 'S', hint: 'Drag a rectangle to create a sub-sheet · double-click it to open' },
  { id: 'flag', group: 'add', icon: 'flag', tip: 'No-connect flag', key: 'Q', hint: 'Click a pin that is meant to stay unconnected' },
  { id: 'text', group: 'add', icon: 'text', tip: 'Note', key: 'T', hint: 'Click where the note should go' },
];

/** What editor.js reads itself. Its tools have their key above. */
const KEYS = [
  ['R', 'Turn what is selected or being placed'], ['X', 'Flip left to right'], ['Y', 'Flip top to bottom'], ['Del / Backspace', 'Delete what is selected; while drawing a wire, take back a corner'],
  ['Enter', 'End the wire; else edit the text of what is selected'], ['/', 'Take the other way around the corner of a wire'], ['Esc', 'One step back: the wire, the tool, the selection'],
  ['U / Alt+ArrowUp', 'Up one sheet'], ['F', 'Fit to window'], ['+ / = / -', 'Zoom in or out'], ['Space', 'Hold and drag to move the sheet'],
  ['Ctrl+Z', 'Undo'], ['Ctrl+Shift+Z / Ctrl+Y', 'Redo'], ['Ctrl+A', 'Select all on this sheet'], ['Ctrl+C', 'Copy'], ['Ctrl+X', 'Cut'], ['Ctrl+V', 'Paste'], ['Ctrl+D', 'Duplicate'],
  ['Ctrl+K', 'Add a part'],
].map(([key, title]) => ({ key, title, mode: 'schematic' }));

// ---- analysis: annotate shared sheets, run the check ----------------------------------------------

function applyAnnotation(from) {
  const p = state.project;
  for (const sheet of p.sheets) {
    const other = from.sheets.find((s) => s.id === sheet.id);
    if (!other) continue;
    const refs = new Map(other.parts.map((x) => [x.id, x.ref]));
    for (const part of sheet.parts) if (refs.has(part.id)) part.ref = refs.get(part.id);
  }
  if (from.instanceRefs) p.instanceRefs = from.instanceRefs; else delete p.instanceRefs;
}

let analysisTimer = 0;
function scheduleAnalysis() {
  clearTimeout(analysisTimer);
  analysisTimer = setTimeout(runAnalysis, 120);
}

function runAnalysis() {
  if (inGesture()) return scheduleAnalysis();
  try {
    const p = state.project;
    // Sheets shown by several blocks need a reference per instance; keep those up to date.
    const shared = p.instanceRefs || p.sheets.some((s) => p.sheets.reduce((n, x) => n + x.blocks.filter((b) => b.sheet === s.id).length, 0) > 1);
    if (shared) {
      const res = call('annotate', { project: p, reset: false });
      if (res.changed || JSON.stringify(res.project.instanceRefs || {}) !== JSON.stringify(p.instanceRefs || {})) applyAnnotation(res.project);
    }
    state.analysis = call('erc', { project: p, config: state.config });
    if (state.highlightNet != null && !state.analysis.netlist.nets[state.highlightNet]) state.highlightNet = null;
    emit('analysis');
  } catch (err) {
    console.error(err);
  }
}

function annotate(reset) {
  try {
    const res = call('annotate', { project: state.project, reset });
    if (!res.changed) return toast('Every part already has a number.');
    mutate(() => applyAnnotation(res.project));
    toast(`${res.changed} ${res.changed === 1 ? 'reference' : 'references'} updated.`);
  } catch (err) {
    fail(err);
  }
}

// ---- empty sheet -----------------------------------------------------------------------------------

function drawEmptyState() {
  const sheet = currentSheet();
  const empty = state.mode === 'schematic' && sheet && !sheet.parts.length && !sheet.wires.length && !sheet.blocks.length && !sheet.labels.length && !sheet.drawings.length && state.tool === 'select';
  let el = document.querySelector('.empty-state');
  if (!empty) return void el?.remove();
  if (!el) {
    el = h('div', { class: 'empty-state' });
    $('stage').append(el);
  }
  const sub = state.path.length > 0;
  el.replaceChildren(
    h('strong', {}, sub ? 'This sub-sheet is empty' : 'Start your schematic'),
    h('div', {}, 'Press ', h('kbd', {}, 'A'), ' to add a part, ', h('kbd', {}, 'W'), ' to draw wires, ', h('kbd', {}, 'P'), ' for power symbols'),
    h('div', {}, sub ? ['Add ports with the Port tool: they become the pins of this sheet\'s block'] : ['Press ', h('kbd', {}, 'S'), ' to draw a sub-sheet block and split the design into parts']),
  );
}

// ---- set-up ----------------------------------------------------------------------------------------

export function initSchematic({ save, open }) {
  const place = (symbol, more = {}) => setTool('place', { symbol, ...more });
  initEditor($('canvas'), {
    save, open,
    openPicker: () => openPicker(),
    openPower: openPowerMenu,
    editPart: () => focusField('value'),
    editWords: () => focusField('words'),
    footprint: (id) => lib.findFootprint(id),
  });
  initPicker(place, (existing) => openNewPart(existing));
  initNewPart(place);
  initInspector();
  initSidebar();

  const missing = { title: 'Number the parts that have no number', run: () => annotate(false) };
  const all = { title: 'Renumber every part', run: () => annotate(true) };
  register({
    id: 'schematic',
    tools: TOOLS.map((t) => ({ mode: 'schematic', ...t })),
    keys: KEYS,
    menu: [{ menu: 'file', group: 'import', label: 'KiCad symbol library…', order: 1, action: () => openPicker() }],
    commands: [
      { id: 'annotate', mode: 'schematic', ...missing },
      { id: 'renumber', mode: 'schematic', ...all },
      { id: 'new-component', title: 'New component…', run: () => openNewPart() },
    ],
  });
  $('btn-add').addEventListener('click', () => openPicker());
  $('btn-annotate').addEventListener('click', () => showMenu($('btn-annotate'), [missing, all].map((x) => ({ label: x.title, action: x.run }))));

  on('change', scheduleAnalysis);
  for (const evt of ['mode', 'tool', 'change', 'nav']) on(evt, drawEmptyState);
  on('mode', () => { if (state.mode === 'schematic') requestDraw(); });
}

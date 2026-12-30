// Start-up and the glue between the editor, the panels and the core.

import { initCore, call } from './core.js';
import * as platform from './platform.js';
import {
  state, on, emit, setProject, blankProject, mutate, serialize, setTool, undo, redo, canUndo, canRedo, inGesture,
  currentSheet, select, setMode, setBoardTool, selectBoard,
} from './store.js';
import { readTheme } from './render.js';
import { initEditor, requestDraw, fitView, zoomBy } from './editor.js';
import * as lib from './library.js';
import { h, icon, hydrateIcons, toast, fail, showMenu } from './ui.js';
import { initPicker, openPicker } from './panels/picker.js';
import { initNewPart, openNewPart } from './panels/newpart.js';
import { initInspector, focusField } from './panels/inspector.js';
import { initSidebar, toggleIssues } from './panels/sidebar.js';
import { readBoardTheme } from './board/render.js';
import { initBoardEditor, requestBoardDraw, fitBoard, zoomBoardBy, setLayer } from './board/editor.js';
import { initBoard, updateFromSchematic, runBoardCheck } from './board/board.js';
import { initBoardPanels, openFootprintChooser } from './board/panels.js';
import * as boardModel from './board/model.js';

const $ = (id) => document.getElementById(id);
const AUTOSAVE = 'electura.autosave';

// ---- tools -------------------------------------------------------------------------------------

const TOOLS = [
  { id: 'select', icon: 'select', tip: 'Select and move', key: 'V' },
  { id: 'wire', icon: 'wire', tip: 'Wire', key: 'W' },
  { id: 'bus', icon: 'bus', tip: 'Bus', key: 'B' },
  { id: 'label', icon: 'label', tip: 'Net label', key: 'L', opts: { kind: 'local' } },
  { id: 'port', icon: 'port', tip: 'Sheet port (input / output)', tool: 'label', opts: { kind: 'port', dir: 'in' } },
  { id: 'power', icon: 'power', tip: 'Power symbol', key: 'P', menu: true },
  { divider: true },
  { id: 'place', icon: 'part', tip: 'Add part', key: 'A', picker: true },
  { id: 'block', icon: 'block', tip: 'Sub-sheet block', key: 'S' },
  { id: 'flag', icon: 'flag', tip: 'No-connect flag', key: 'Q' },
  { id: 'text', icon: 'text', tip: 'Note', key: 'T' },
];

const HINTS = {
  wire: 'Click to start, click to turn, click a pin or wire to finish · Right-click or Enter ends · / flips the corner · Esc cancels',
  bus: 'Draw a bus like a wire, then label it D[0..7] or I2C{SDA,SCL} · wires that end on it are its members',
  label: 'Click a wire or pin to name its net · R rotates',
  port: 'Click to add a port · it becomes a pin on this sheet\'s block one level up · R rotates',
  power: 'Click a pin or wire end to connect it to this supply · R rotates · Esc when done',
  place: 'Click to place · R rotates · X flips · Esc when done',
  block: 'Drag a rectangle to create a sub-sheet · double-click it to open',
  flag: 'Click a pin that is meant to stay unconnected',
  text: 'Click where the note should go',
};

const BOARD_TOOLS = [
  { id: 'select', icon: 'select', tip: 'Select and move', key: 'V' },
  { id: 'route', icon: 'route', tip: 'Route a track', key: 'W' },
  { id: 'via', icon: 'via', tip: 'Via', key: 'I' },
  { divider: true },
  { id: 'outline', icon: 'outline', tip: 'Draw the board outline', key: 'O' },
  { id: 'zone', icon: 'zone', tip: 'Copper zone', key: 'Z' },
];

const BOARD_HINTS = {
  route: 'Click a pad to start · click to turn · a pad of the same net finishes · V drops a via and changes side · / flips the corner · Backspace steps back',
  via: 'Click a track or a pad to add a via on its net',
  outline: 'Click the corners of the board · click the first corner again or press Enter to close',
  zone: 'Click the corners of a copper zone on the active layer · Enter closes it',
};

const inBoard = () => state.mode === 'board';

function activeToolId() {
  if (inBoard()) return state.pcb.tool;
  if (state.tool === 'label' && state.toolOpts.kind === 'port') return 'port';
  if (state.tool === 'place') return state.toolOpts.symbol?.power ? 'power' : 'place';
  return state.tool;
}

function openPowerMenu() {
  const button = document.querySelector('#toolbar [data-tool="power"]');
  showMenu(button, lib.powerSymbols().map((s) => ({ label: s.props?.value || s.name, action: () => setTool('place', { symbol: s }) })), 'right');
}

function buildToolbar() {
  const bar = $('toolbar');
  bar.replaceChildren();
  for (const t of inBoard() ? BOARD_TOOLS : TOOLS) {
    if (t.divider) { bar.append(h('div', { class: 'divider' })); continue; }
    bar.append(h('button', {
      dataset: { tool: t.id, tip: t.key ? `${t.tip}  ·  ${t.key}` : t.tip },
      'aria-label': t.tip,
      onclick: () => {
        if (inBoard()) setBoardTool(t.id);
        else if (t.menu) openPowerMenu();
        else if (t.picker) openPicker();
        else setTool(t.tool || t.id, { ...(t.opts || {}) });
      },
    }, icon(t.icon)));
  }
}

function drawBoardToolOptions(opts) {
  const pcb = state.pcb;
  const b = boardModel.board();
  if (!b) return;
  if (pcb.tool === 'route') {
    const auto = boardModel.rules().trackWidth;
    opts.append(h('label', { class: 'opt' }, 'Width', h('input', {
      value: pcb.toolOpts.width || '', placeholder: `${auto} auto`, inputMode: 'decimal', title: 'Track width in mm; empty follows the design rules and net classes',
      onchange: (e) => {
        const v = parseFloat(e.target.value.replace(',', '.'));
        if (v > 0) pcb.toolOpts.width = v; else { delete pcb.toolOpts.width; e.target.value = ''; }
        e.target.blur();
      },
      onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); e.stopPropagation(); },
    }), 'mm'));
  }
  if (pcb.tool === 'route' || pcb.tool === 'zone') {
    opts.append(h('label', { class: 'opt' }, 'Layer', h('select', { onchange: (e) => { setLayer(+e.target.value); e.target.blur(); } },
      Array.from({ length: boardModel.bottomLayer(b) + 1 }, (_, i) => h('option', { value: i, selected: i === pcb.layer }, boardModel.layerName(i, b))))));
  }
  if (pcb.tool === 'zone') {
    const current = pcb.toolOpts.net ?? boardModel.defaultZoneNet();
    opts.append(h('label', { class: 'opt' }, 'Net', h('select', { onchange: (e) => { pcb.toolOpts.net = e.target.value; e.target.blur(); } },
      boardModel.netNames().map((n) => h('option', { value: n, selected: n === current }, n)))));
  }
}

function drawToolState() {
  const active = activeToolId();
  for (const b of document.querySelectorAll('#toolbar button')) b.classList.toggle('active', b.dataset.tool === active);
  $('hint').textContent = inBoard() ? (BOARD_HINTS[state.pcb.tool] || '') : (HINTS[activeToolId()] || HINTS[state.tool] || '');
  const opts = $('tool-options');
  opts.replaceChildren();
  if (inBoard()) drawBoardToolOptions(opts);
  else if (state.tool === 'label') {
    const o = state.toolOpts;
    const seg = (items, current, apply) => h('div', { class: 'seg' }, items.map(([value, text]) =>
      h('button', { class: value === current ? 'active' : '', onclick: () => { apply(value); emit('tool'); requestDraw(); } }, text)));
    opts.append(seg([['local', 'Net'], ['global', 'Global'], ['port', 'Port']], o.kind || 'local', (v) => { o.kind = v; if (v === 'port') o.dir ||= 'in'; }));
    if (o.kind === 'port') opts.append(seg([['in', 'Input'], ['out', 'Output'], ['bidir', 'Both'], ['passive', 'Passive']], o.dir || 'in', (v) => { o.dir = v; }));
  } else if (state.tool === 'place' && state.toolOpts.symbol) {
    opts.append(h('span', { style: 'padding:0 8px' }, 'Placing ', h('strong', {}, state.toolOpts.symbol.props?.value || state.toolOpts.symbol.name)));
  }
}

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
    state.analysis = call('erc', { project: p });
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

// ---- files ---------------------------------------------------------------------------------------

const fileBase = () => (state.project.name || 'project').replace(/[^\w.-]+/g, '_');

async function save(saveAs = false) {
  try {
    const name = state.file?.name || fileBase() + '.electura';
    const path = await platform.saveTextFile(name, serialize(), { path: saveAs ? null : state.file?.path, description: 'Electura project', ext: ['electura'] });
    if (!path) return;
    if (platform.isDesktop) state.file = { name: path.split(/[\\/]/).pop(), path };
    state.dirty = false;
    drawTitle();
    toast('Saved.');
  } catch (err) {
    fail(err);
  }
}

function confirmDiscard() {
  return !state.dirty || window.confirm('This project has changes that are not saved to a file. Continue without saving?');
}

async function open() {
  if (!confirmDiscard()) return;
  try {
    const f = await platform.openTextFile('Electura project', ['electura', 'json']);
    if (!f) return;
    const project = JSON.parse(f.text);
    if (project.format !== 'electura-project' || !Array.isArray(project.sheets)) throw new Error('This file is not an Electura project.');
    setProject(project, { name: f.name, path: f.path });
    fitView();
  } catch (err) {
    fail(err);
  }
}

async function openExample() {
  if (!confirmDiscard()) return;
  try {
    const res = await fetch(new URL('../examples/blinky.electura', import.meta.url));
    if (!res.ok) throw new Error('The example could not be loaded.');
    setProject(await res.json());
    fitView();
  } catch (err) {
    fail(err);
  }
}

function newProject() {
  if (!confirmDiscard()) return;
  setProject(blankProject());
  fitView();
}

async function importKicadSchematic() {
  if (!confirmDiscard()) return;
  try {
    const picked = await platform.openTextFiles('KiCad schematic (select the top sheet and its sub-sheets)', ['kicad_sch']);
    if (!picked.length) return;
    const files = Object.fromEntries(picked.map((f) => [f.name, f.text]));
    const res = call('import.kicadSchematic', { files });
    setProject(res.project);
    state.dirty = true;
    fitView();
    toast(res.warnings.length ? `Imported with ${res.warnings.length} notes: ${res.warnings.slice(0, 2).join(' ')}` : 'KiCad schematic imported.');
    if (res.warnings.length) console.warn('KiCad import notes:', res.warnings);
  } catch (err) {
    fail(err);
  }
}

async function exportText(cmd, args, name, description, ext) {
  try {
    const text = call(cmd, { project: state.project, ...args });
    const path = await platform.saveTextFile(name, text, { description, ext: [ext] });
    if (path) toast(`Exported ${name}.`);
  } catch (err) {
    fail(err);
  }
}

async function exportKicadSchematic() {
  try {
    const files = call('export.kicadSchematic', { project: state.project });
    const n = await platform.saveTextFiles(files);
    if (n) toast(`Exported ${files.length} KiCad files.`);
  } catch (err) {
    fail(err);
  }
}

async function importKicadBoard() {
  try {
    const f = await platform.openTextFile('KiCad board', ['kicad_pcb']);
    if (!f) return;
    const res = call('import.kicadPcb', { project: state.project, text: f.text });
    mutate((p) => {
      p.board = res.project.board;
      p.footprints = res.project.footprints || {};
    });
    setMode('board');
    runBoardCheck();
    fitBoard();
    toast(res.warnings.length ? `Board imported with ${res.warnings.length} notes: ${res.warnings.slice(0, 2).join(' ')}` : 'KiCad board imported.');
    if (res.warnings.length) console.warn('KiCad board import notes:', res.warnings);
  } catch (err) {
    fail(err);
  }
}

function exportKicadBoard() {
  if (!state.project.board) return toast('There is no board yet. Switch to Board and create it first.');
  return exportText('export.kicadPcb', {}, fileBase() + '.kicad_pcb', 'KiCad board', 'kicad_pcb');
}

function fileMenu() {
  const base = fileBase();
  showMenu($('btn-file'), [
    { label: 'New project', action: newProject },
    { label: 'Open…', key: 'Ctrl+O', action: open },
    { label: 'Open the example (555 blinker)', action: openExample },
    { label: 'Save', key: 'Ctrl+S', action: () => save(false) },
    { label: 'Save as…', key: 'Ctrl+Shift+S', action: () => save(true) },
    { divider: true },
    { heading: 'Import' },
    { label: 'KiCad schematic…', action: importKicadSchematic },
    { label: 'KiCad board (replaces the board)…', action: importKicadBoard },
    { label: 'KiCad symbol library…', action: () => openPicker() },
    { divider: true },
    { heading: 'Export' },
    { label: 'Netlist for KiCad PCB (.net)', action: () => exportText('export.kicadNetlist', {}, base + '.net', 'KiCad netlist', 'net') },
    { label: 'KiCad schematic (.kicad_sch)', action: exportKicadSchematic },
    { label: 'KiCad board (.kicad_pcb)', action: exportKicadBoard },
    { label: 'Bill of materials (.csv)', action: () => exportText('export.bomCsv', { style: 'generic' }, base + '-bom.csv', 'CSV', 'csv') },
    { label: 'BOM for JLCPCB assembly (.csv)', action: () => exportText('export.bomCsv', { style: 'jlcpcb' }, base + '-bom-jlcpcb.csv', 'CSV', 'csv') },
  ]);
}

// ---- chrome --------------------------------------------------------------------------------------

function drawTitle() {
  document.title = `${state.dirty ? '• ' : ''}${state.project.name} — Electura`;
  $('btn-undo').disabled = !canUndo();
  $('btn-redo').disabled = !canRedo();
  if (document.activeElement !== $('project-name')) $('project-name').value = state.project.name;
}

function drawEmptyState() {
  const sheet = currentSheet();
  const empty = !inBoard() && sheet && !sheet.parts.length && !sheet.wires.length && !sheet.blocks.length && !sheet.labels.length && state.tool === 'select';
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

let saveTimer = 0;
function autosave() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    try {
      localStorage.setItem(AUTOSAVE, JSON.stringify({ project: JSON.parse(serialize()), file: state.file, dirty: state.dirty }));
    } catch { /* storage full or unavailable: the file on disk is what counts */ }
  }, 600);
}

function setTheme(name) {
  document.documentElement.dataset.theme = name;
  localStorage.setItem('electura.theme', name);
  readTheme();
  readBoardTheme();
  requestDraw();
  requestBoardDraw();
  emit('layers');
  emit('selection'); // the inspector has small drawings in it
}

// ---- schematic <-> board ---------------------------------------------------------------------------

const GRIDS = [0.05, 0.1, 0.25, 0.5, 1, 1.27, 2.54];

function drawMode() {
  document.body.dataset.mode = state.mode;
  for (const b of document.querySelectorAll('#mode-switch button')) b.classList.toggle('active', b.dataset.mode === state.mode);
  $('btn-check').title = inBoard() ? 'Show the design rule check' : 'Show the electrical check';
  $('breadcrumb').style.visibility = inBoard() ? 'hidden' : '';
  $('status-net').textContent = '';
  buildToolbar();
  drawToolState();
  drawEmptyState();
  emit('view');
  if (!inBoard()) requestDraw();
}

function drawSyncButton() {
  const p = state.pcb.pending;
  const n = p ? p.added.length + p.removed.length + p.changed.length : 0;
  $('btn-sync').classList.toggle('pending', n > 0);
  $('btn-sync').title = n ? `The schematic has ${n} ${n === 1 ? 'change' : 'changes'} the board does not have yet` : 'Bring the board in step with the schematic';
}

async function boot() {
  document.documentElement.dataset.theme = localStorage.getItem('electura.theme') || 'dark';
  readTheme();
  readBoardTheme();
  hydrateIcons();
  buildToolbar();
  await initCore();
  await lib.initLibrary();

  initEditor($('canvas'), {
    save, open,
    openPicker: () => openPicker(),
    openPower: openPowerMenu,
    editPart: () => focusField('value'),
    footprint: (id) => lib.findFootprint(id),
  });
  initPicker((sym) => setTool('place', { symbol: sym }), (existing) => openNewPart(existing));
  initNewPart((sym) => setTool('place', { symbol: sym }));
  initInspector();
  initSidebar();
  initBoardEditor($('board-canvas'), { save, open, chooseFootprint: openFootprintChooser });
  initBoard();
  initBoardPanels();
  on('mode', drawMode);
  on('drc', drawSyncButton);
  on('layers', () => { if (inBoard()) drawToolState(); });
  on('status', (text) => { if (inBoard()) $('status-net').textContent = text || (state.pcb.highlightNet ? `Net ${state.pcb.highlightNet}` : ''); });
  for (const b of document.querySelectorAll('#mode-switch button')) b.addEventListener('click', () => setMode(b.dataset.mode));
  $('btn-sync').addEventListener('click', () => updateFromSchematic());
  $('status-grid').replaceChildren(...GRIDS.map((g) => h('option', { value: g, selected: g === state.pcb.grid }, `Grid ${g} mm`)));
  $('status-grid').addEventListener('change', (e) => { state.pcb.grid = +e.target.value; e.target.blur(); });
  window.addEventListener('keydown', (e) => {
    if (e.key !== 'F1' && e.key !== 'F2') return;
    if (document.querySelector('dialog[open]')) return;
    e.preventDefault();
    setMode(e.key === 'F1' ? 'schematic' : 'board');
  });

  on('tool', () => { drawToolState(); drawEmptyState(); });
  on('change', () => { drawTitle(); drawEmptyState(); scheduleAnalysis(); autosave(); });
  on('nav', drawEmptyState);
  on('project', drawTitle);
  on('pointer', (m) => {
    $('status-pos').textContent = m.mm ? `${m.x.toFixed(2)}, ${m.y.toFixed(2)} mm` : `${(m.x * 0.254).toFixed(1)}, ${(m.y * 0.254).toFixed(1)} mm`;
  });
  // 100% is life size on a 96 dpi screen.
  on('view', () => { $('status-zoom').textContent = inBoard() ? `${Math.round((state.pcb.view.k / 3.78) * 100)}%` : `${Math.round(state.view.k * 50)}%`; });
  on('highlight', () => {
    if (inBoard()) return void ($('status-net').textContent = state.pcb.highlightNet ? `Net ${state.pcb.highlightNet}` : '');
    const net = state.highlightNet != null ? state.analysis?.netlist?.nets[state.highlightNet] : null;
    $('status-net').textContent = net ? `Net ${net.name} · ${net.nodes.length} pins` : '';
  });

  $('btn-undo').addEventListener('click', undo);
  $('btn-redo').addEventListener('click', redo);
  $('btn-add').addEventListener('click', () => openPicker());
  $('btn-annotate').addEventListener('click', () => showMenu($('btn-annotate'), [
    { label: 'Number the parts that have no number', action: () => annotate(false) },
    { label: 'Renumber every part', action: () => annotate(true) },
  ]));
  $('btn-check').addEventListener('click', () => toggleIssues());
  $('btn-file').addEventListener('click', fileMenu);
  $('btn-fit').addEventListener('click', () => (inBoard() ? fitBoard() : fitView()));
  $('btn-new-sheet').addEventListener('click', () => setTool('block'));
  $('btn-theme').addEventListener('click', () => setTheme(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark'));
  $('project-name').addEventListener('change', (e) => {
    const name = e.target.value.trim();
    if (name && name !== state.project.name) mutate((p) => { p.name = name; });
    e.target.blur();
  });
  $('project-name').addEventListener('keydown', (e) => { if (e.key === 'Enter') e.target.blur(); });
  window.addEventListener('beforeunload', (e) => { if (state.dirty && !platform.isDesktop) e.preventDefault(); });

  let restored = null;
  try { restored = JSON.parse(localStorage.getItem(AUTOSAVE) || 'null'); } catch { restored = null; }
  if (restored?.project?.format === 'electura-project') {
    setProject(restored.project, restored.file || null);
    state.dirty = !!restored.dirty;
  } else {
    setProject(blankProject());
  }
  drawMode();
  drawTitle();
  fitView();
  emit('view');
  // Handy when poking at the app from the console, and for automated checks.
  window.electura = {
    state, call, lib, setProject, fitView, zoomBy, select, setTool,
    setMode, setBoardTool, selectBoard, fitBoard, zoomBoardBy, updateFromSchematic, runBoardCheck, board: boardModel,
  };
}

boot().catch((err) => {
  console.error(err);
  document.body.append(h('div', { style: 'position:fixed;inset:0;display:grid;place-items:center;background:var(--bg);padding:40px;text-align:center' },
    h('div', {}, h('h2', {}, 'Electura could not start'), h('p', { class: 'muted' }, String(err.message || err)))));
});

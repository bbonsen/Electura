// The board's part of the window: its tools and commands. The canvas is editor.js, the panels are
// in panels.js.

import { register, style } from '../shell.js';
import { call } from '../core.js';
import { openTextFile } from '../platform.js';
import { state, on, mutate, setMode, setBoardTool, selectBoard, learnIds } from '../store.js';
import { exportText, fileBase } from '../files.js';
import { h, toast } from '../ui.js';
import * as M from './model.js';
import { initBoardEditor, setLayer, fitBoard, drawingLayer, ROUND } from './editor.js';
import { initBoard, updateFromSchematic, runBoardCheck, renumberByPlace } from './board.js';
import { initRoute } from './route/index.js';
import { trackTool, pairTool, tuneTool, modeOption, radiusOption } from './route/tools.js';
import { askRadius, switchTeardrops } from './route/round.js';
import { initBoardPanels, openFootprintChooser, openFreeChooser } from './panels.js';

style(new URL('./board.css', import.meta.url));

const $ = (id) => document.getElementById(id);
const GRIDS = [0.05, 0.1, 0.25, 0.5, 1, 1.27, 2.54];

// ---- tools -------------------------------------------------------------------------------------------

/** A number in mm that the tool keeps under `key`; empty means what the placeholder says. */
function numberOption(label, key, placeholder, title) {
  return h('label', { class: 'opt' }, label, h('input', {
    value: state.pcb.toolOpts[key] || '', placeholder, inputMode: 'decimal', title,
    onchange: (e) => {
      const v = parseFloat(e.target.value.replace(',', '.'));
      if (v > 0) state.pcb.toolOpts[key] = v; else { delete state.pcb.toolOpts[key]; e.target.value = ''; }
      e.target.blur();
    },
    onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); e.stopPropagation(); },
  }), 'mm');
}
const widthOption = () => numberOption('Width', 'width', `${M.rules().trackWidth} auto`, 'Track width in mm; empty follows the design rules and net classes');
const chooseOption = (label, options, value, change) => h('label', { class: 'opt' }, label, h('select', { onchange: (e) => { change(e.target.value); e.target.blur(); } },
  options.map(([v, name]) => h('option', { value: v, selected: String(v) === String(value) }, name))));

function layerOption(b) {
  return h('label', { class: 'opt' }, 'Layer', h('select', { onchange: (e) => { setLayer(+e.target.value); e.target.blur(); } },
    Array.from({ length: M.bottomLayer(b) + 1 }, (_, i) => h('option', { value: i, selected: i === state.pcb.layer }, M.layerName(i, b)))));
}

function netOption() {
  const current = state.pcb.toolOpts.net ?? M.defaultZoneNet();
  return h('label', { class: 'opt' }, 'Net', h('select', { onchange: (e) => { state.pcb.toolOpts.net = e.target.value; e.target.blur(); } },
    M.netNames().map((n) => h('option', { value: n, selected: n === current }, n))));
}

const drawingLayerOption = () => chooseOption('Layer', M.DRAWING_LAYERS, drawingLayer(), (v) => { state.pcb.toolOpts.layer = v; });
const keepoutLayerOption = (b) => chooseOption('Layer', [['', 'All layers'], ...Array.from({ length: M.bottomLayer(b) + 1 }, (_, i) => [i, M.layerName(i, b)])], '',
  (v) => { if (v === '') delete state.pcb.toolOpts.layer; else state.pcb.toolOpts.layer = +v; });
const CUTOUTS = [['free', 'Free, corner by corner'], ['round', 'Round'], ['slot', 'Slot'], ['rect', 'Rectangle']];
const cutoutOptions = () => h('span', { class: 'opts' },
  chooseOption('Shape', CUTOUTS, state.pcb.toolOpts.shape || 'free', (v) => setBoardTool('cutout', { shape: v })),
  {
    round: () => numberOption('Diameter', 'size', String(ROUND), 'Diameter of the hole'),
    slot: () => numberOption('Width', 'width', String(M.rules().cutter || M.USUAL_RULES.cutter), 'Width of the slot; empty is the milling tool of the design rules'),
    rect: () => numberOption('Corner radius', 'radius', '0', 'Radius of its corners'),
  }[state.pcb.toolOpts.shape]?.() || null);
const textOption = () => h('label', { class: 'opt' }, 'Text', h('input', {
  id: 'board-text', class: 'wide', value: state.pcb.toolOpts.text ?? 'Text', spellcheck: false, oninput: (e) => { state.pcb.toolOpts.text = e.target.value; },
  onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); e.stopPropagation(); },
}));

/** Options of a tool that only make sense once there is a board. */
const withBoard = (...make) => (bar) => { const b = M.board(); if (b) bar.append(...make.map((f) => f(b))); };

const CUTOUT = 'M4 5h16v14H4z M9 9h6a3 3 0 0 1 0 6H9a3 3 0 0 1 0-6z';
const KEEPOUT = 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z M6.5 6.500l11 11';
const PAIR = 'M4 8h5l7 7h4 M4 13h3l7 7h6';
const TUNE = 'M3 15h3V7h4v10h4V7h4v8h3';
const TOOLS = [
  { id: 'select', icon: 'select', tip: 'Select and move', key: 'V' },
  {
    id: 'route', icon: 'route', tip: 'Route a track', key: 'W', options: withBoard(widthOption, radiusOption, layerOption, modeOption), ...trackTool,
    hint: 'Click a pad, then click to turn · V via to the other side · / flips the corner · Backspace one back · Enter keeps, Esc drops',
  },
  {
    id: 'pair', icon: PAIR, tip: 'Route a differential pair', key: 'P', options: withBoard(radiusOption, layerOption, modeOption), ...pairTool,
    hint: 'Click a pad of one of the two nets · V two vias · / flips the corner · which nets are a pair is set under Lengths',
  },
  {
    id: 'tune', icon: TUNE, tip: 'Make a track longer', key: 'U', ...tuneTool,
    options: withBoard(
      () => numberOption('Length', 'length', 'group', 'The length the net is to have; empty follows its group under Lengths'),
      () => numberOption('Height', 'height', '2', 'How far a meander may reach from the track'),
      () => numberOption('Gap', 'gap', 'auto', 'Between two legs of a meander; empty is twice the track width'),
      radiusOption,
    ),
    hint: 'Press on a track and move along it, as far as there may be meanders',
  },
  { id: 'via', icon: 'via', tip: 'Via', key: 'I', hint: 'Click a track, a pad or the copper of a zone to add a via on its net' },
  { id: 'outline', group: 'shapes', icon: 'outline', tip: 'Draw the board outline', key: 'O', hint: 'Click the corners of the board · click the first corner again or press Enter to close' },
  {
    id: 'zone', group: 'shapes', icon: 'zone', tip: 'Copper zone', key: 'Z', options: withBoard(layerOption, netOption),
    hint: 'Click the corners of a copper zone on the active layer · Enter closes it',
  },
  {
    id: 'cutout', group: 'shapes', icon: CUTOUT, tip: 'Hole or cut-out: round, slot, rectangle or free', key: 'C', options: withBoard(cutoutOptions),
    hint: 'Free: click the corners, Enter closes it · Round: click the centre · Slot: click both ends · Rectangle: click two opposite corners',
  },
  {
    id: 'keepout', group: 'shapes', icon: KEEPOUT, tip: 'Area to keep free', key: 'K', options: withBoard(keepoutLayerOption),
    hint: 'Click the corners of the area · Enter closes it · what is not allowed in it is set on the right',
  },
  {
    id: 'footprint', group: 'print', icon: 'hole', tip: 'Mounting hole for a screw, or a logo', key: 'H', choose: () => (M.board() ? openFreeChooser() : toast('There is no board yet.')),
    active: () => state.mode === 'board' && state.pcb.tool === 'footprint', hint: 'Click to put it down, as often as you like · R turns it · X changes side · Esc ends',
  },
  {
    id: 'text', group: 'print', icon: 'text', tip: 'Text on the board', key: 'T',
    options: withBoard(textOption, () => numberOption('Height', 'size', '1', 'Height of the capitals in mm'), drawingLayerOption), hint: 'Type the text here, then click where it goes',
  },
  {
    id: 'line', group: 'print', icon: 'line', tip: 'Line on the board', key: 'D',
    options: withBoard(() => numberOption('Width', 'width', '0.12', 'Line width in mm'), drawingLayerOption), hint: 'Click the corners · Enter ends the line · the first corner again closes it',
  },
];

/** What editor.js and route/tools.js read themselves. The tools have their key above. */
const ROUTING = 'While routing';
const KEYS = [
  ['R / Shift+R', 'Turn what is selected or being placed, clockwise or back'], ['X', 'Move to the other side'], ['L', 'Lock or unlock'], ['Del / Backspace', 'Delete what is selected; while drawing a shape, take back a corner'],
  ['Enter', 'Finish the shape'], ['Esc', 'One step back: the shape, the tool, the selection'], ['ArrowLeft / ArrowRight / ArrowUp / ArrowDown', 'Move by one grid step'],
  ['1 … 9', 'Work on that copper layer'], ['PageDown / PageUp', 'Next or previous copper layer'], ['F', 'Fit to window'], ['+ / = / -', 'Zoom in or out'], ['Space', 'Hold and drag to move the board'],
  ['Ctrl+Z', 'Undo'], ['Ctrl+Shift+Z / Ctrl+Y', 'Redo'], ['Ctrl+A', 'Select all'],
  ['V', 'Via, and on to the other side', ROUTING], ['/', 'Take the other way around the corner', ROUTING], ['Backspace / Del', 'Take back the last piece', ROUTING], ['Ctrl+Z', 'Take back the last piece', ROUTING],
  ['Enter', 'Keep the track as it is', ROUTING], ['Esc', 'Drop the track', ROUTING],
].map(([key, title, group]) => ({ key, title, group, mode: 'board' }));

// ---- KiCad board files ----------------------------------------------------------------------------------

async function importKicad() {
  const f = await openTextFile('KiCad board', ['kicad_pcb']);
  if (!f) return;
  const res = call('import.kicadPcb', { project: state.project, text: f.text });
  mutate((p) => {
    p.board = res.project.board;
    p.footprints = res.project.footprints || {};
    if (res.project.configurations) p.configurations = res.project.configurations;
  });
  learnIds(state.project);
  setMode('board');
  runBoardCheck();
  fitBoard();
  toast(res.warnings.length ? `Board imported with ${res.warnings.length} notes: ${res.warnings.slice(0, 2).join(' ')}` : 'KiCad board imported.');
  if (res.warnings.length) console.warn('KiCad board import notes:', res.warnings);
}

function exportKicad() {
  if (!state.project.board) return toast('There is no board yet. Switch to Board and create it first.');
  return exportText('export.kicadPcb', {}, fileBase() + '.kicad_pcb', 'KiCad board', 'kicad_pcb');
}

// ---- set-up ----------------------------------------------------------------------------------------------

function drawSyncButton() {
  const p = state.pcb.pending;
  const n = p ? p.added.length + p.removed.length + p.changed.length : 0;
  $('btn-sync').classList.toggle('pending', n > 0);
  $('btn-sync').title = n ? `The schematic has ${n} ${n === 1 ? 'change' : 'changes'} the board does not have yet` : 'Bring the board in step with the schematic';
}

export function initBoardView({ save, open }) {
  initBoardEditor($('board-canvas'), { save, open, chooseFootprint: openFootprintChooser });
  initBoard();
  initBoardPanels();
  initRoute();
  register({
    id: 'board',
    tools: TOOLS.map((t) => ({ mode: 'board', ...t })),
    keys: KEYS,
    menu: [
      { menu: 'file', group: 'import', label: 'KiCad board (replaces the board)…', action: importKicad },
      { menu: 'file', group: 'export', label: 'KiCad board (.kicad_pcb)', action: exportKicad },
      { menu: 'tools', group: 'Board', label: 'Number parts by their place…', action: renumberByPlace },
    ],
    commands: [
      ...[['round', 'Round hole in the board'], ['slot', 'Slot in the board'], ['rect', 'Rectangular cut-out in the board']]
        .map(([shape, title]) => ({ id: 'cutout-' + shape, title, mode: 'board', run: () => (M.board() ? setBoardTool('cutout', { shape }) : toast('There is no board yet.')) })),
      { id: 'board-corners', title: 'Round or cut the corners of the board (fillet, chamfer)', mode: 'board', run: () => (M.board()?.outline?.length > 2 ? selectBoard(['outline']) : toast('Draw the outline of the board first.')) },
      { id: 'track-corners', title: 'Round the corners of tracks, or make them sharp', mode: 'board', run: askRadius },
      { id: 'teardrops', title: 'Teardrops at pads and vias on or off', mode: 'board', run: switchTeardrops },
      { id: 'board-sync', title: 'Update the board from the schematic', mode: 'board', run: () => updateFromSchematic() },
    ],
  });
  on('drc', drawSyncButton);
  $('btn-sync').addEventListener('click', () => updateFromSchematic());
  $('status-grid').replaceChildren(...GRIDS.map((g) => h('option', { value: g, selected: g === state.pcb.grid }, `Grid ${g} mm`)));
  $('status-grid').addEventListener('change', (e) => { state.pcb.grid = +e.target.value; e.target.blur(); });
}

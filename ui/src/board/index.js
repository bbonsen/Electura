// The board's part of the window: its tools and commands. The canvas is editor.js, the panels are
// in panels.js.

import { register, style } from '../shell.js';
import { call } from '../core.js';
import { openTextFile } from '../platform.js';
import { state, on, mutate, setMode, learnIds } from '../store.js';
import { exportText, fileBase } from '../files.js';
import { h, toast } from '../ui.js';
import * as M from './model.js';
import { initBoardEditor, setLayer, fitBoard } from './editor.js';
import { initBoard, updateFromSchematic, runBoardCheck } from './board.js';
import { initBoardPanels, openFootprintChooser } from './panels.js';

style(new URL('./board.css', import.meta.url));

const $ = (id) => document.getElementById(id);
const GRIDS = [0.05, 0.1, 0.25, 0.5, 1, 1.27, 2.54];

// ---- tools -------------------------------------------------------------------------------------------

function widthOption() {
  const opts = state.pcb.toolOpts;
  return h('label', { class: 'opt' }, 'Width', h('input', {
    value: opts.width || '', placeholder: `${M.rules().trackWidth} auto`, inputMode: 'decimal', title: 'Track width in mm; empty follows the design rules and net classes',
    onchange: (e) => {
      const v = parseFloat(e.target.value.replace(',', '.'));
      if (v > 0) state.pcb.toolOpts.width = v; else { delete state.pcb.toolOpts.width; e.target.value = ''; }
      e.target.blur();
    },
    onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); e.stopPropagation(); },
  }), 'mm');
}

function layerOption(b) {
  return h('label', { class: 'opt' }, 'Layer', h('select', { onchange: (e) => { setLayer(+e.target.value); e.target.blur(); } },
    Array.from({ length: M.bottomLayer(b) + 1 }, (_, i) => h('option', { value: i, selected: i === state.pcb.layer }, M.layerName(i, b)))));
}

function netOption() {
  const current = state.pcb.toolOpts.net ?? M.defaultZoneNet();
  return h('label', { class: 'opt' }, 'Net', h('select', { onchange: (e) => { state.pcb.toolOpts.net = e.target.value; e.target.blur(); } },
    M.netNames().map((n) => h('option', { value: n, selected: n === current }, n))));
}

/** Options of a tool that only make sense once there is a board. */
const withBoard = (...make) => (bar) => { const b = M.board(); if (b) bar.append(...make.map((f) => f(b))); };

const TOOLS = [
  { id: 'select', icon: 'select', tip: 'Select and move', key: 'V' },
  {
    id: 'route', icon: 'route', tip: 'Route a track', key: 'W', options: withBoard(widthOption, layerOption),
    hint: 'Click a pad to start · click to turn · a pad of the same net finishes · V drops a via and changes side · / flips the corner · Backspace steps back',
  },
  { id: 'via', icon: 'via', tip: 'Via', key: 'I', hint: 'Click a track or a pad to add a via on its net' },
  { id: 'outline', group: 'shapes', icon: 'outline', tip: 'Draw the board outline', key: 'O', hint: 'Click the corners of the board · click the first corner again or press Enter to close' },
  {
    id: 'zone', group: 'shapes', icon: 'zone', tip: 'Copper zone', key: 'Z', options: withBoard(layerOption, netOption),
    hint: 'Click the corners of a copper zone on the active layer · Enter closes it',
  },
];

// ---- KiCad board files ----------------------------------------------------------------------------------

async function importKicad() {
  const f = await openTextFile('KiCad board', ['kicad_pcb']);
  if (!f) return;
  const res = call('import.kicadPcb', { project: state.project, text: f.text });
  mutate((p) => {
    p.board = res.project.board;
    p.footprints = res.project.footprints || {};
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
  register({
    id: 'board',
    tools: TOOLS.map((t) => ({ mode: 'board', ...t })),
    menu: [
      { menu: 'file', group: 'import', label: 'KiCad board (replaces the board)…', action: importKicad },
      { menu: 'file', group: 'export', label: 'KiCad board (.kicad_pcb)', action: exportKicad },
    ],
    commands: [{ id: 'board-sync', title: 'Update the board from the schematic', mode: 'board', run: () => updateFromSchematic() }],
  });
  on('drc', drawSyncButton);
  $('btn-sync').addEventListener('click', () => updateFromSchematic());
  $('status-grid').replaceChildren(...GRIDS.map((g) => h('option', { value: g, selected: g === state.pcb.grid }, `Grid ${g} mm`)));
  $('status-grid').addEventListener('change', (e) => { state.pcb.grid = +e.target.value; e.target.blur(); });
}

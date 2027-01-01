// Start-up, and what belongs to the window as a whole. Everything else registers with the shell.

import { initCore, call } from './core.js';
import * as shell from './shell.js';
import {
  state, on, emit, setProject, openProject, tabs, showTab, mutate, setTool, undo, redo, canUndo, canRedo, select, setMode, setBoardTool, selectBoard,
} from './store.js';
import { readTheme } from './render.js';
import { requestDraw, fitView, zoomBy } from './editor.js';
import * as lib from './library.js';
import { h, hydrateIcons, keyLabel, toast } from './ui.js';
import { initFiles, restoreLast, close, newProject } from './files.js';
import { initTabs } from './tabs.js';
import { initSchematic } from './schematic.js';
import { initBoardView } from './board/index.js';
import { readBoardTheme } from './board/render.js';
import { requestBoardDraw, fitBoard, zoomBoardBy } from './board/editor.js';
import { updateFromSchematic, runBoardCheck } from './board/board.js';
import { initProposals } from './proposal/index.js';
import * as boardModel from './board/model.js';

const $ = (id) => document.getElementById(id);
const inBoard = () => state.mode === 'board';

function drawTitle() {
  document.title = `${state.dirty ? '• ' : ''}${state.project.name} — Electura`;
  $('btn-undo').disabled = !canUndo();
  $('btn-redo').disabled = !canRedo();
  if (document.activeElement !== $('project-name')) $('project-name').value = state.project.name;
}

function setTheme(name) {
  document.documentElement.dataset.theme = name;
  localStorage.setItem('electura.theme', name);
  readTheme();
  readBoardTheme();
  requestDraw();
  requestBoardDraw();
  emit('layers');
  emit('theme');
}
const switchTheme = () => setTheme(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark');

function drawMode() {
  for (const b of document.querySelectorAll('#mode-switch button')) b.classList.toggle('active', b.dataset.mode === state.mode);
  $('btn-check').title = inBoard() ? 'Show the design rule check' : 'Show the electrical check';
  $('breadcrumb').style.visibility = inBoard() ? 'hidden' : '';
  $('status-net').textContent = '';
  emit('view');
}

// ---- the status bar and the top bar ----------------------------------------------------------------

function drawNetStatus(text) {
  if (inBoard()) return void ($('status-net').textContent = text || (state.pcb.highlightNet ? `Net ${state.pcb.highlightNet}` : ''));
  const net = state.highlightNet != null ? state.analysis?.netlist?.nets[state.highlightNet] : null;
  $('status-net').textContent = net ? `Net ${net.name} · ${net.nodes.length} pins` : '';
}

function initChrome() {
  on('mode', drawMode);
  on('change', drawTitle);
  on('project', drawTitle);
  on('tabs', () => { if (state.project) drawTitle(); });
  on('status', (text) => { if (inBoard()) drawNetStatus(text); });
  on('highlight', () => drawNetStatus());
  on('pointer', (m) => {
    $('status-pos').textContent = m.mm ? `${m.x.toFixed(2)}, ${m.y.toFixed(2)} mm` : `${(m.x * 0.254).toFixed(1)}, ${(m.y * 0.254).toFixed(1)} mm`;
  });
  // 100% is life size on a 96 dpi screen.
  on('view', () => { $('status-zoom').textContent = inBoard() ? `${Math.round((state.pcb.view.k / 3.78) * 100)}%` : `${Math.round(state.view.k * 50)}%`; });

  for (const b of document.querySelectorAll('#mode-switch button')) b.addEventListener('click', () => setMode(b.dataset.mode));
  $('btn-undo').addEventListener('click', undo);
  $('btn-redo').addEventListener('click', redo);
  $('btn-check').addEventListener('click', () => shell.toggleBottom());
  $('btn-fit').addEventListener('click', () => (inBoard() ? fitBoard() : fitView()));
  $('btn-theme').addEventListener('click', switchTheme);
  $('project-name').addEventListener('change', (e) => {
    const name = e.target.value.trim();
    if (name && name !== state.project.name) mutate((p) => { p.name = name; });
    e.target.blur();
  });
  $('project-name').addEventListener('keydown', (e) => { if (e.key === 'Enter') e.target.blur(); });
  shell.register({
    id: 'window',
    commands: [
      { id: 'theme', title: 'Switch between light and dark', run: switchTheme },
      { id: 'undo', title: 'Undo', when: canUndo, run: undo },
      { id: 'redo', title: 'Redo', when: canRedo, run: redo },
      { id: 'fit', title: 'Fit to window', run: () => (inBoard() ? fitBoard() : fitView()) },
      { id: 'check', title: 'Show or hide the findings of the check', run: () => shell.toggleBottom() },
    ],
  });
}

// ---- features ----------------------------------------------------------------------------------------

/**
 * Load every folder in features/. Which ones there are is in core/features.json, made by
 * scripts/build-wasm.sh and, while developing, by the development server. A name that starts with
 * '_' is loaded only when the address asks for it: ?feature=_sample.
 */
async function loadFeatures() {
  const res = await fetch(new URL('../core/features.json', import.meta.url));
  const names = res.ok ? await res.json() : [];
  if (!res.ok) console.warn('No list of features (core/features.json). Run "npm run wasm".');
  names.push(...new URLSearchParams(location.search).getAll('feature').filter((n) => /^_\w+$/.test(n)));
  for (const name of names) {
    try {
      await import(`./features/${name}/index.js`);
    } catch (err) {
      // One broken feature must not keep the rest from starting.
      console.error(`Feature "${name}":`, err);
      toast(`The feature "${name}" could not be loaded.`, 'error');
    }
  }
}

async function boot() {
  document.documentElement.dataset.theme = localStorage.getItem('electura.theme') || 'dark';
  hydrateIcons();
  for (const el of document.querySelectorAll('[title]')) el.title = keyLabel(el.title);
  await initCore();
  await lib.initLibrary();

  const files = initFiles();
  initTabs({ close, create: newProject });
  initSchematic(files);
  initBoardView(files);
  initProposals();
  initChrome();
  await loadFeatures();
  await shell.stylesLoaded();
  readTheme();
  readBoardTheme();
  shell.start();

  restoreLast();
  shell.refresh();
  drawMode();
  drawTitle();
  fitView();
  // Handy when poking at the app from the console, and for automated checks.
  window.electura = {
    state, call, lib, shell, setProject, openProject, tabs, showTab, fitView, zoomBy, select, setTool,
    setMode, setBoardTool, selectBoard, fitBoard, zoomBoardBy, updateFromSchematic, runBoardCheck, board: boardModel,
  };
}

boot().catch((err) => {
  console.error(err);
  document.body.append(h('div', { style: 'position:fixed;inset:0;display:grid;place-items:center;background:var(--bg);padding:40px;text-align:center' },
    h('div', {}, h('h2', {}, 'Electura could not start'), h('p', { class: 'muted' }, String(err.message || err)))));
});

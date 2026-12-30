// What is on screen follows the project, also when the other editor is in front or the window is covered.
import test from 'node:test';
import assert from 'node:assert/strict';
import { setTimeout as wait } from 'node:timers/promises';
import { installPage, El } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

const { body } = installPage();
globalThis.ResizeObserver = class { observe() {} };
const { nextFrame } = await import('../src/frame.js');
const { initEditor, fitView } = await import('../src/editor.js');
const { initBoard } = await import('../src/board/board.js');
const { initBoardEditor } = await import('../src/board/editor.js');
const { state, setProject, setMode, blankProject } = await import('../src/store.js');

// Both canvases fill the stage; the one that is not in front has no size.
const stage = Object.assign(new El('main'), { clientWidth: 1000, clientHeight: 700 });
body.append(stage);
const canvasOf = (mode) => {
  const c = new El('canvas');
  stage.append(c);
  for (const [key, full] of [['clientWidth', 1000], ['clientHeight', 700]]) Object.defineProperty(c, key, { get: () => (state.mode === mode ? full : 0) });
  return c;
};
if (!skip) await loadCore();
setProject(blankProject());
initEditor(canvasOf('schematic'));
initBoardEditor(canvasOf('board'));
initBoard();

/** A project with one wire, and a board of `width` mm. */
const project = (width) => {
  const p = blankProject();
  p.sheets[0].wires.push({ id: 'w1', x1: 0, y1: 0, x2: 400, y2: 300 });
  p.board = { outline: [[0, 0], [width, 0], [width, 50], [0, 50]], components: [], tracks: [], vias: [], zones: [] };
  return p;
};

test('the schematic fits the window while the board is in front', () => {
  setMode('schematic');
  setProject(project(50));
  fitView();
  const seen = { ...state.view };
  setMode('board');
  state.view = { x: 0, y: 0, k: 1 };
  fitView();
  assert.deepEqual(state.view, seen);
  assert.ok(seen.k > 1);
});

test('another project opened on the board is fitted once', { skip }, async () => {
  setMode('board');
  setProject(project(50));
  await wait(400);
  const small = state.pcb.view.k;
  setProject(project(500));
  await wait(400);
  assert.ok(state.pcb.view.k < small / 2, `${state.pcb.view.k} after ${small}`);
  state.pcb.view.k = 3;
  setMode('schematic');
  setMode('board');
  await wait(400);
  assert.equal(state.pcb.view.k, 3, 'the view is the user\'s now');
});

test('work put off to the next frame is done once, frames or not', async () => {
  let n = 0;
  nextFrame(() => n++);
  await wait(400);
  assert.equal(n, 1, 'without a frame');

  const none = globalThis.requestAnimationFrame;
  globalThis.requestAnimationFrame = (fn) => { setTimeout(fn, 5); return 1; };
  nextFrame(() => n++);
  await wait(60);
  assert.equal(n, 2, 'with the frame, not later');
  await wait(400);
  assert.equal(n, 2, 'and not again');
  globalThis.requestAnimationFrame = none;

  nextFrame(() => n++)();
  await wait(400);
  assert.equal(n, 2, 'called off');
});

test('nothing waits for a frame past frame.js', async () => {
  const { readdirSync, readFileSync } = await import('node:fs');
  const root = new URL('../src/', import.meta.url);
  const direct = readdirSync(root, { recursive: true }).filter((f) => f.endsWith('.js') && f !== 'frame.js'
    && /\brequestAnimationFrame\b/.test(readFileSync(new URL(f.replaceAll('\\', '/'), root), 'utf8')));
  assert.deepEqual(direct, []);
});

// While the window is starting the canvases are there and the project is not: features still load.
import test from 'node:test';
import assert from 'node:assert/strict';
import { setTimeout as wait } from 'node:timers/promises';
import { installPage, El } from './dom.mjs';

const { body } = installPage();
const observers = [];
globalThis.ResizeObserver = class { constructor(fn) { observers.push(fn); } observe() {} };
const { initEditor, requestDraw } = await import('../src/editor.js');
const { initBoard } = await import('../src/board/board.js');
const { initBoardEditor, requestBoardDraw } = await import('../src/board/editor.js');
const { state, setProject, setMode, blankProject, currentSheet } = await import('../src/store.js');

const stage = Object.assign(new El('main'), { clientWidth: 1000, clientHeight: 700 });
body.append(stage);
/** A canvas that counts how often it is drawn on. */
const canvasOf = () => {
  const c = Object.assign(new El('canvas'), { clientWidth: 1000, clientHeight: 700, drawn: 0, getBoundingClientRect: () => ({ left: 0, top: 0 }), setPointerCapture() {} });
  const getContext = c.getContext.bind(c);
  c.getContext = (kind) => { c.drawn++; return getContext(kind); };
  stage.append(c);
  return c;
};
const schematic = canvasOf(), board = canvasOf();
initEditor(schematic);
initBoardEditor(board);
initBoard();

// An error in a frame has no caller to land at; it would end up in the console.
const errors = [];
process.on('uncaughtException', (err) => errors.push(err.message));
console.error = (err) => errors.push(String(err?.message || err));

test('nothing is drawn before there is a project', async () => {
  assert.equal(state.project, null);
  assert.equal(currentSheet(), null);
  for (const mode of ['schematic', 'board']) {
    setMode(mode);
    for (const resized of observers) resized();
    requestDraw();
    requestBoardDraw();
    for (const type of ['pointermove', 'pointerdown', 'pointerup', 'pointerleave']) (mode === 'board' ? board : schematic).dispatch(type, { clientX: 5, clientY: 5, button: 0, pointerId: 1 });
    await wait(400);
  }
  assert.deepEqual(errors, []);
  assert.equal(schematic.drawn, 0);
  assert.equal(board.drawn, 0);
});

test('opening a project draws it', async () => {
  for (const [mode, canvas] of [['schematic', schematic], ['board', board]]) {
    state.mode = mode;
    canvas.drawn = 0;
    setProject(blankProject());
    await wait(400);
    assert.ok(canvas.drawn > 0, mode);
  }
});

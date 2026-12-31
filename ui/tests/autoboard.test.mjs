// Placement and routing together, from the menu to the undo step, with the real core.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage, El } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

installPage();
globalThis.ResizeObserver = class { observe() {} };
const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const { state, setMode, setProject, blankProject, undo, emit, selectBoard } = await import('../src/store.js');
const { initProposals } = await import('../src/proposal/index.js');
const { blankBoard } = await import('../src/board/model.js');
const { initBoardEditor } = await import('../src/board/editor.js');
const { run } = await import('../src/features/autoboard/index.js');
const $ = (id) => document.getElementById(id);

if (!skip) await loadCore();
initProposals();
initBoardEditor(Object.assign(new El('canvas'), { clientWidth: 800, clientHeight: 600, setPointerCapture() {}, getBoundingClientRect: () => ({ left: 0, top: 0, width: 800, height: 600 }) }));
await shell.stylesLoaded();
shell.start();
console.warn = () => {};

const menu = () => shell.menuItems('tools').find((x) => x.label === 'Place and route…').action();
const button = (root, text) => root.querySelectorAll('button').find((b) => b.textContent.startsWith(text));
const choice = (name, value) => $('autoboard').querySelectorAll('input').find((x) => x.getAttribute('name') === 'autoboard-' + name && x.value === String(value));
const has = (name, value, what) => choice(name, value).getAttribute(what) !== null;
const until = async (ready) => { for (let i = 0; i < 3000 && !ready(); i++) await new Promise((r) => setTimeout(r, 10)); assert.ok(ready()); };
const board = () => state.project.board;

function check() {
  state.analysis = call('erc', { project: state.project });
  state.pcb.report = call('board.drc', { project: state.project, copper: true });
  emit('analysis');
  emit('drc');
}
const unrouted = () => { check(); return state.pcb.report.ratsnest.unrouted; };

/** The example, as it comes from the schematic: every component beside the board. */
function open(change = () => {}) {
  const p = JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url), 'utf8'));
  p.board = { ...blankBoard(), outline: [[0, 0], [60, 0], [60, 40], [0, 40]] };
  const parked = call('board.sync', { project: p }).project;
  change(parked.board);
  setProject(parked);
  setMode('board');
  check();
  shell.refresh();
}
const rows = (b) => b.components.forEach((c, i) => { c.x = 10 + 13 * (i % 4); c.y = 8 + 12 * Math.floor(i / 4); });

test('the dialog offers what there is', { skip }, () => {
  open();
  menu();
  const dialog = $('autoboard');
  assert.equal(dialog.open, true);
  assert.ok(has('place', 'waiting', 'checked') && has('within', 2, 'checked'));
  assert.equal(choice('who', true), undefined, 'nothing is selected');
  assert.equal(choice('drawn', true), undefined, 'nothing is drawn');
  button(dialog, 'Cancel').click();
  assert.equal(dialog.open, false);
  open((b) => { rows(b); b.components[0].locked = true; b.tracks = [{ id: 't1', net: 'GND', layer: 0, width: 0.25, pts: [[2, 2], [4, 2]] }]; });
  selectBoard(['c:' + board().components[1].ref]);
  menu();
  assert.ok(has('place', 'waiting', 'disabled') && has('place', 'none', 'checked'));
  assert.ok(has('who', false, 'checked') && has('drawn', false, 'checked'));
  assert.match(dialog.textContent, /1 locked component stays in place/);
  button(dialog, 'Cancel').click();
});

test('from a parked board to a finished one, as one undo step', { skip }, async () => {
  open((b) => Object.assign(b.components[0], { x: 12, y: 12, locked: true }));
  const before = structuredClone(board());
  menu();
  button($('autoboard'), 'Place and route').click();
  await until(() => $('proposal'));
  assert.deepEqual(board(), before, 'nothing changes before the user says so');
  assert.match($('proposal').textContent, /Everything is connected/);
  button($('proposal'), 'Accept all').click();
  await until(() => !$('proposal'));
  assert.equal(unrouted(), 0);
  assert.deepEqual(board().components[0], before.components[0], 'what is locked stays');
  assert.ok(board().components.slice(1).every((c) => c.y < 40));
  assert.ok(board().tracks.length > 0 && board().tracks.every((t) => t.auto));
  undo();
  assert.deepEqual(board(), before);
});

test('rejecting leaves everything as it was', { skip }, async () => {
  open();
  const before = structuredClone(board());
  const done = run({ effort: 0.1 });
  assert.equal(await run(), null, 'one at a time');
  await until(() => $('proposal'));
  button($('proposal'), 'Reject').click();
  assert.equal(await done, 'rejected');
  assert.deepEqual(board(), before);
});

test('a result for a project that was closed meanwhile is dropped', { skip }, async () => {
  open();
  const done = run({ effort: 0.1 });
  setProject(blankProject());
  assert.equal(await done, null);
  assert.equal($('proposal'), null);
});

test('without components or an outline it says so', { skip }, () => {
  setProject(blankProject());
  setMode('board');
  menu();
  assert.match($('toast').textContent, /no components on the board/);
  open((b) => { b.outline = []; });
  menu();
  assert.match($('toast').textContent, /Draw the outline/);
  assert.equal($('autoboard').open, false);
});

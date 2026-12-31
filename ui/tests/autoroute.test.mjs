// Routing from the menu to the undo step, with the real core.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage, El } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

const { key } = installPage();
globalThis.ResizeObserver = class { observe() {} };
const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const { state, setMode, setProject, blankProject, mutate, replaceProject, undo, emit, selectBoard } = await import('../src/store.js');
const { initProposals } = await import('../src/proposal/index.js');
const { blankBoard } = await import('../src/board/model.js');
const { initBoardEditor } = await import('../src/board/editor.js');
const { boardInspector } = await import('../src/board/panels.js');
const { route } = await import('../src/features/autoroute/index.js');
const $ = (id) => document.getElementById(id);

if (!skip) await loadCore();
initProposals();
const canvas = Object.assign(new El('canvas'), { clientWidth: 800, clientHeight: 600, setPointerCapture() {}, getBoundingClientRect: () => ({ left: 0, top: 0, width: 800, height: 600 }) });
initBoardEditor(canvas);
await shell.stylesLoaded();
shell.start();
console.warn = () => {};

const menu = () => shell.menuItems('tools').find((x) => x.label?.startsWith('Route automatically')).action();
const button = (root, text) => root.querySelectorAll('button').find((b) => b.textContent.startsWith(text));
const choice = (value) => $('autoroute').querySelectorAll('input').find((x) => x.value === value);
const has = (value, what) => choice(value).getAttribute(what) !== null;
const until = async (ready) => { for (let i = 0; i < 2000 && !ready(); i++) await new Promise((r) => setTimeout(r, 10)); assert.ok(ready()); };
const board = () => state.project.board;

/** What the app does after every change. */
function check() {
  state.analysis = call('erc', { project: state.project });
  state.pcb.report = call('board.drc', { project: state.project, copper: true });
  emit('analysis');
  emit('drc');
}
const unrouted = () => { check(); return state.pcb.report.ratsnest.unrouted; };

/** The example with its components in rows, and everything on one side of a wall if there is one. */
function open(wall = null) {
  const p = JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url), 'utf8'));
  p.board = { ...blankBoard(), outline: [[0, 0], [60, 0], [60, 40], [0, 40]] };
  const placed = call('board.sync', { project: p }).project;
  placed.board.components.forEach((c, i) => { c.x = 10 + 13 * (i % 4); c.y = 8 + 12 * Math.floor(i / 4); });
  if (wall) placed.board.keepouts = [wall];
  setProject(placed);
  setMode('board');
  check();
  shell.refresh();
}

test('the dialog offers what there is', { skip }, () => {
  open();
  menu();
  assert.equal($('autoroute').open, true);
  assert.ok(has('all', 'checked') && has('selection', 'disabled'));
  assert.match($('autoroute').textContent, /\d+ connections/);
  assert.doesNotMatch($('autoroute').textContent, /Earlier automatic tracks/);
  button($('autoroute'), 'Cancel').click();
  selectBoard(['c:' + board().components[1].ref]);
  menu();
  assert.ok(has('selection', 'checked'));
  assert.match($('autoroute').textContent, /1 component/);
  button($('autoroute'), 'Cancel').click();
  assert.equal($('autoroute').open, false);
});

test('routing proposes, accepting is one undo step', { skip }, async () => {
  open();
  menu();
  button($('autoroute'), 'Route').click();
  await until(() => $('proposal'));
  assert.equal(board().tracks.length, 0, 'nothing changes before the user says so');
  assert.match($('proposal').textContent, /Everything that was asked for is routed/);
  button($('proposal'), 'Accept all').click();
  await until(() => !$('proposal'));
  assert.ok(board().tracks.length > 0 && board().tracks.every((t) => t.auto));
  assert.equal(unrouted(), 0);
  assert.equal($('autoroute-left'), null);
  menu();
  assert.match($('autoroute').textContent, /Earlier automatic tracks/);
  button($('autoroute'), 'Cancel').click();
  undo();
  assert.equal(board().tracks.length, 0);
});

test('what a person changes is not automatic any more, what follows a component is', { skip }, async () => {
  open();
  const done = route();
  await until(() => $('proposal'));
  button($('proposal'), 'Accept all').click();
  assert.equal(await done, 'accepted');
  const [a, b] = board().tracks.map((t) => t.id);
  const track = (id) => board().tracks.find((t) => t.id === id);
  const change = (label, how) => {
    const field = boardInspector().flat(9).flatMap((x) => x?.querySelectorAll?.('.field') || []).find((x) => x.textContent.startsWith(label));
    const input = field.querySelector('input');
    how(input);
    input.dispatch('change');
  };
  selectBoard(['t:' + a]);
  change('Width', (el) => { el.value = '0.5'; });
  assert.deepEqual([track(a).width, track(a).auto, track(b).auto], [0.5, undefined, true]);
  selectBoard(['t:' + b]);
  change('Locked', (el) => { el.checked = true; });
  assert.deepEqual([track(b).locked, track(b).auto], [true, true]);
  // A component is moved: the tracks on its pads follow, and the router may lay them anew.
  const before = structuredClone(board().tracks);
  const autos = () => board().tracks.filter((t) => t.auto).length;
  const count = autos();
  const { ref, x } = board().components[0];
  selectBoard(['c:' + ref]);
  key({ key: 'ArrowRight' });
  assert.equal(board().components[0].x, x + state.pcb.grid);
  assert.notDeepEqual(board().tracks, before);
  assert.equal(autos(), count);
  // A track is dragged: it is the user's from then on.
  const long = (t) => Math.hypot(t.pts[1][0] - t.pts[0][0], t.pts[1][1] - t.pts[0][1]);
  const own = structuredClone(board().tracks.filter((t) => t.auto && !t.locked).sort((s, t) => long(t) - long(s))[0]);
  const [x1, y1, x2, y2] = own.pts.slice(0, 2).flat();
  const at = (dx) => { const v = state.pcb.view; return { button: 0, pointerId: 1, clientX: ((x1 + x2) / 2 + dx - v.x) * v.k, clientY: ((y1 + y2) / 2 - v.y) * v.k }; };
  selectBoard([]);
  for (const [type, dx] of [['down', 0], ['move', 1], ['move', 2], ['up', 2]]) canvas.dispatch('pointer' + type, at(dx));
  assert.notDeepEqual(track(own.id).pts, own.pts);
  assert.equal(track(own.id).auto, undefined);
  assert.equal(autos(), count - 1);
});

test('what stays open is listed with what is in the way, and goes when it is connected', { skip }, async () => {
  // A wall across the board that nothing passes.
  open({ id: 'k1', outline: [[0, 13], [60, 13], [60, 14], [0, 14]], tracks: true, vias: true });
  const done = route();
  await until(() => $('proposal'));
  assert.match($('proposal').textContent, /stayed open/);
  button($('proposal'), 'Accept all').click();
  assert.equal(await done, 'accepted');
  check();
  const list = $('autoroute-left');
  assert.ok(list, 'the list comes up by itself');
  assert.match(list.textContent, /In the way: .*a keep-out area/);
  button(list, 'a keep-out area').click();
  assert.deepEqual([...state.pcb.selection], ['k:k1']);
  // The wall goes, and the rest is routed.
  mutate((p) => { p.board.keepouts = []; });
  assert.match($('autoroute-left').textContent, /The board has changed since/);
  const again = route();
  await until(() => $('proposal'));
  button($('proposal'), 'Accept all').click();
  assert.equal(await again, 'accepted');
  assert.equal(unrouted(), 0);
  assert.equal($('autoroute-left'), null);
});

test('rejecting leaves everything as it was', { skip }, async () => {
  open({ id: 'k1', outline: [[0, 13], [60, 13], [60, 14], [0, 14]], tracks: true, vias: true });
  const before = structuredClone(board());
  const done = route();
  await until(() => $('proposal'));
  button($('proposal'), 'Reject').click();
  assert.equal(await done, 'rejected');
  assert.deepEqual(board(), before);
  assert.equal($('autoroute-left'), null);
});

test('one routing at a time, and none for a project that was closed meanwhile', { skip }, async () => {
  open();
  const first = route();
  assert.equal(await route(), null);
  setProject(blankProject());
  assert.equal(await first, null);
  assert.equal($('proposal'), null);
});

test('without a board, or with nothing to do, it says so', { skip }, () => {
  setProject(blankProject());
  setMode('board');
  menu();
  assert.match($('toast').textContent, /no components on the board/);
  open();
  replaceProject({ ...state.project, board: { ...board(), components: board().components.slice(0, 1) } });
  check();
  menu();
  assert.match($('toast').textContent, /Everything is connected already/);
  assert.equal($('autoroute').open, false);
});

// Interactive routing: the tools through the canvas, with the real core.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage, El } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

const { body, key } = installPage();
globalThis.ResizeObserver = class { observe() {} };
const make = (id, tag = 'div') => Object.assign(new El(tag), { id });
const stage = make('stage');
body.append(stage, ...['btn-sync', 'status-grid', 'board-banner', 'component-count', 'footprints'].map((id) => make(id)));
const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const { state, setMode, setProject, setBoardTool, selectBoard, mutate, undo, redo, emit, showConfiguration, wholeProject } = await import('../src/store.js');
const { blankBoard } = await import('../src/board/model.js');
const { routing, live, settings } = await import('../src/board/route/session.js');
const { suggestedPairs, partnerName, panel, netLengths } = await import('../src/board/route/nets.js');
const { initBoardView } = await import('../src/board/index.js');

if (!skip) await loadCore();
const canvas = Object.assign(new El('canvas'), { clientWidth: 800, clientHeight: 600, setPointerCapture() {}, getBoundingClientRect: () => ({ left: 0, top: 0, width: 800, height: 600 }) });
canvas.id = 'board-canvas';
stage.append(canvas);
initBoardView({ save() {}, open() {} });
await shell.stylesLoaded();
shell.start();
console.warn = () => {};

const board = () => state.project.board;
const copy = (x) => JSON.parse(JSON.stringify(x));
const said = () => document.getElementById('toast').textContent;
const readout = () => document.getElementById('route-readout').textContent;
const K = 10;
const pointer = (type, x, y, more = {}) => canvas.dispatch('pointer' + type, { clientX: x * K, clientY: y * K, button: 0, pointerId: 1, ...more });
const move = (x, y) => { pointer('move', x, y); live(); };
const click = (x, y) => { move(x, y); pointer('down', x, y); pointer('up', x, y); };
const press = (k, more = {}) => key({ key: k, target: canvas, ...more });
function check() {
  state.analysis = call('erc', { project: state.project });
  state.pcb.report = call('board.drc', { project: state.project, copper: true });
  emit('analysis');
  emit('drc');
  return state.pcb.report.issues.filter((i) => i.code !== 'unrouted');
}

/** The example with its parts in rows; R1 pad 2 and R2 pad 1 are both on DIS. */
function open(change = () => {}) {
  const p = JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url), 'utf8'));
  p.board = { ...blankBoard(), outline: [[0, 0], [60, 0], [60, 60], [0, 60]] };
  const placed = call('board.sync', { project: p }).project;
  placed.board.components.forEach((c, i) => { Object.assign(c, { x: 10 + 13 * (i % 4), y: 8 + 12 * Math.floor(i / 4), rot: 0, side: 'top' }); });
  change(placed.board);
  setProject(placed);
  setMode('board');
  Object.assign(state.pcb.view, { x: 0, y: 0, k: K });
  state.pcb.layer = 0;
  Object.assign(settings, { mode: 'push', posture: 'diagonal' });
  check();
}
/** Where a pad is, as the core has it. */
const { placedPads } = await import('../src/board/model.js');
const pad = (ref, number) => { const p = placedPads().find((q) => q.ref === ref && String(q.number) === String(number)); return [p.x, p.y]; };

test('a track is drawn with clicks and is one undo step', { skip }, () => {
  open();
  const before = copy(board());
  setBoardTool('route');
  click(...pad('R1', 2));
  assert.deepEqual(routing().nets, ['DIS']);
  const [x, y] = pad('R1', 2);
  click(x + 2, y + 3);
  assert.equal(routing().placed, 1);
  assert.match(readout(), /^DIS[\d.]+ mm/);
  assert.deepEqual(board(), before, 'the project waits until it is finished');
  click(...pad('R2', 1));
  assert.equal(routing(), null, 'a pad of the net finishes it');
  assert.equal(readout(), '');
  assert.equal(board().tracks.length, 1);
  assert.equal(board().tracks[0].net, 'DIS');
  assert.deepEqual(check(), []);
  const after = copy(board());
  undo();
  assert.deepEqual(board(), before);
  redo();
  assert.deepEqual(board(), after);
});

test('a via, one step back, dropping it and keeping it', { skip }, () => {
  open();
  setBoardTool('route');
  const [x, y] = pad('R1', 2);
  click(x, y);
  move(x + 3, y + 4);
  press('v');
  assert.equal(routing().placed, 1);
  assert.equal(state.pcb.layer, 1);
  move(x + 6, y + 4);
  assert.equal(live().vias.length, 1);
  press('Backspace');
  assert.equal(routing().placed, 0);
  assert.equal(state.pcb.layer, 0, 'back on the side it came from');
  press('Escape');
  assert.equal(routing(), null);
  assert.equal(board().tracks.length + board().vias.length, 0);
  assert.equal(state.pcb.tool, 'route', 'the tool stays');
  click(x, y);
  move(x + 3, y + 4);
  press('v');
  click(x + 6, y + 4);
  press('Enter');
  assert.deepEqual([board().tracks.length, board().vias.length], [2, 1]);
  assert.deepEqual(board().tracks.map((t) => t.layer), [0, 1]);
});

test('a start that is not possible says why', { skip }, () => {
  open();
  setBoardTool('route');
  click(58, 58);
  assert.match(said(), /Start a track on a pad/);
  setBoardTool('pair');
  click(...pad('R1', 2));
  assert.match(said(), /DIS is not part of a pair yet/);
  assert.equal(routing(), null);
});

test('another change ends what is being drawn', { skip }, () => {
  open();
  setBoardTool('route');
  click(...pad('R1', 2));
  assert.ok(routing());
  mutate((p) => { p.name = 'Other'; });
  assert.equal(routing(), null);
});

const wall = (locked) => (b) => { b.tracks.push({ id: 'w', net: 'OUT', layer: 0, width: 0.25, pts: [[30, 50], [50, 50]], ...(locked && { locked }) }); b.tracks.push({ id: 'm', net: 'GND', layer: 0, width: 0.25, pts: [[30, 53], [50, 53]] }); };

test('dragging a track pushes what is in the way, but not what is locked', { skip }, () => {
  for (const locked of [false, true]) {
    open(wall(locked));
    const wasM = copy(board().tracks.find((t) => t.id === 'w'));
    setBoardTool('select');
    pointer('move', 40, 53);
    pointer('down', 40, 53);
    for (const y of [52.5, 52, 51, 50]) move(40, y);
    pointer('up', 40, 50);
    assert.equal(routing(), null);
    const track = (id) => board().tracks.find((t) => t.id === id);
    if (locked) assert.deepEqual(track('w'), wasM);
    else assert.notDeepEqual(track('w').pts, wasM.pts);
    assert.notDeepEqual(track('m').pts, [[30, 53], [50, 53]]);
    assert.deepEqual(check().filter((i) => i.severity === 'error').map((i) => i.message), []);
    undo();
    assert.deepEqual(track('m').pts, [[30, 53], [50, 53]]);
    assert.deepEqual(track('w'), wasM);
  }
});

test('escape puts a dragged track back', { skip }, () => {
  open(wall(false));
  const before = copy(board());
  setBoardTool('select');
  pointer('move', 40, 53);
  pointer('down', 40, 53);
  move(40, 51);
  assert.ok(routing());
  press('Escape');
  pointer('up', 40, 51);
  assert.equal(routing(), null);
  assert.deepEqual(board(), before);
});

test('a track gets the length of its group', { skip }, () => {
  open((b) => {
    wall(false)(b);
    b.rules = { ...b.rules, lengths: [{ nets: ['OUT', 'GND'], target: 28, tolerance: 0.1 }] };
  });
  setBoardTool('tune');
  pointer('move', 31, 50);
  pointer('down', 31, 50);
  move(40, 50);
  move(49, 50);
  assert.match(readout(), /28\.00 reached/);
  pointer('up', 49, 50);
  assert.equal(routing(), null);
  assert.ok(Math.abs(netLengths().nets.OUT - 28) < 1e-3);
  undo();
  assert.ok(Math.abs(netLengths().nets.OUT - 20) < 1e-9);
});

test('the two tracks of a pair are drawn together', { skip }, () => {
  open((b) => {
    b.tracks.push({ id: 'a', net: 'DIS', layer: 0, width: 0.25, pts: [[5, 50], [8, 50]] }, { id: 'b', net: 'OUT', layer: 0, width: 0.25, pts: [[5, 50.45], [8, 50.45]] });
    b.rules = { ...b.rules, pairs: [{ name: 'D', nets: ['DIS', 'OUT'], width: 0.25, gap: 0.2 }] };
  });
  setBoardTool('pair');
  click(8, 50);
  assert.deepEqual([...routing().nets].sort(), ['DIS', 'OUT']);
  click(20, 50.25);
  assert.match(readout(), /apart/);
  press('Enter');
  const made = board().tracks.filter((t) => !['a', 'b'].includes(t.id));
  assert.deepEqual(made.map((t) => t.net).sort(), ['DIS', 'OUT']);
  assert.deepEqual(check().filter((i) => i.severity === 'error').map((i) => i.message), []);
  undo();
  assert.equal(board().tracks.length, 2);
});

test('names that look like a pair are suggested', () => {
  const all = ['USB_DP', 'USB_DM', 'D+', 'D-', 'CLK_P', 'CLK_N', 'CANH', 'CANL', 'EN', 'EP', 'MOSI', 'BH', 'BL'];
  assert.equal(partnerName('CLK_P', new Set(all)), 'CLK_N');
  const found = suggestedPairs(all, []).map((p) => p.join(' '));
  for (const p of ['USB_DP USB_DM', 'D+ D-', 'CLK_P CLK_N', 'CANH CANL']) assert.ok(found.includes(p), p);
  assert.ok(!found.includes('BH BL'));
  assert.ok(!suggestedPairs(all, [{ nets: ['D+', 'D-'] }]).some((p) => p.includes('D+')));
});

test('the panel makes groups and pairs and takes them away', { skip }, () => {
  open(wall(false));
  const el = new El('div');
  const draw = () => { panel.draw(el); return el; };
  const pick = (label, value) => { const s = draw().querySelectorAll('select').find((x) => x.getAttribute('aria-label') === label); s.value = value; s.dispatch('change'); };
  pick('New group with…', 'OUT');
  pick('Add a net…', 'GND');
  assert.deepEqual(board().rules.lengths, [{ nets: ['OUT', 'GND'], tolerance: 0.5 }]);
  assert.match(draw().textContent, /OUT20\.00✓/);
  pick('Add a pair…', 'DIS');
  pick('DIS with…', 'OUT');
  assert.deepEqual(board().rules.pairs[0].nets, ['DIS', 'OUT']);
  for (const label of ['Remove this pair', 'Remove this group']) draw().querySelectorAll('button').find((b) => b.getAttribute('aria-label') === label).click();
  assert.equal(board().rules.pairs, undefined);
  assert.equal(board().rules.lengths, undefined);
});

test('a track belongs to the layout it was drawn on, and another one in view ends it', { skip }, () => {
  open();
  const p = copy(state.project);
  p.layouts = [{ id: 'l1', board: copy(p.board) }];
  p.configurations = [{ id: 'c1', name: 'Large' }, { id: 'c2', name: 'Small', layout: 'l1' }];
  setProject(p);
  setMode('board');
  assert.ok(showConfiguration('c2'));
  Object.assign(state.pcb.view, { x: 0, y: 0, k: K });
  check();
  setBoardTool('route');
  const [x, y] = pad('R1', 2);
  click(x, y);
  click(x + 2, y + 3);
  press('Enter');
  const tracks = () => { const all = wholeProject(); return [all.board.tracks.length, all.layouts[0].board.tracks.length]; };
  assert.deepEqual(tracks(), [0, 1]);
  setBoardTool('route');
  click(...pad('R2', 1));
  assert.ok(routing());
  assert.ok(showConfiguration('c1'));
  assert.equal(routing(), null);
  undo();
  assert.deepEqual([state.config, ...tracks()], ['c2', 0, 0], 'undo goes back to where it was drawn');
});

// Tracks with round corners and teardrops: the page against the core, and the editor.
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
const { state, setMode, setProject, setBoardTool, selectBoard, mutate, undo, redo, emit } = await import('../src/store.js');
const { blankBoard, trackLength } = await import('../src/board/model.js');
const { live, settings } = await import('../src/board/route/session.js');
const { corners, setCorners, cornersOf, trackPoints, nearestOn } = await import('../src/board/route/arcs.js');
const { roundCorners, teardropFields, switchTeardrops, TEARDROPS } = await import('../src/board/route/round.js');
const { boardInspector } = await import('../src/board/panels.js');
const { trackAt } = await import('../src/board/editor.js');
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
const near = (a, b, by = 1e-3) => assert.ok(Math.abs(a - b) <= by, `${a} is not ${b}`);
const K = 10;
const pointer = (type, x, y, more = {}) => canvas.dispatch('pointer' + type, { clientX: x * K, clientY: y * K, button: 0, pointerId: 1, ...more });
const move = (x, y) => { pointer('move', x, y); live(); };
const click = (x, y) => { move(x, y); pointer('down', x, y); pointer('up', x, y); };
const press = (k, more = {}) => key({ key: k, target: canvas, ...more });
const dragTo = (from, to, more) => { move(...from); pointer('down', ...from, more); move((from[0] + to[0]) / 2, (from[1] + to[1]) / 2); move(...to); pointer('up', ...to); };
const check = () => { state.analysis = call('erc', { project: state.project }); state.pcb.report = call('board.drc', { project: state.project, copper: true }); emit('analysis'); emit('drc'); };
const pad = (ref, number) => { const p = call('board.pads', { project: state.project }).find((q) => q.ref === ref && q.number === String(number)); return [p.x, p.y]; };
const radii = (t) => corners(t).radius.filter((r) => r > 0);

function open(change = () => {}) {
  const p = JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url), 'utf8'));
  p.board = { ...blankBoard(), outline: [[0, 0], [60, 0], [60, 60], [0, 60]] };
  const placed = call('board.sync', { project: p }).project;
  placed.board.components.forEach((c, i) => { Object.assign(c, { x: 10 + 13 * (i % 4), y: 8 + 12 * Math.floor(i / 4), rot: 0, side: 'top' }); });
  change(placed.board);
  setProject(placed);
  setMode('board');
  setBoardTool('select');
  Object.assign(state.pcb.view, { x: 0, y: 0, k: K });
  state.pcb.layer = 0;
  Object.assign(settings, { mode: 'push', posture: 'diagonal', radius: 0 });
  check();
}
/** A track of GND with two corners of 2 mm, in the free part of the board. */
const bent = () => { const t = { id: 't1', net: 'GND', layer: 0, width: 0.3, pts: [] }; setCorners(t, { pts: [[10, 40], [20, 40], [25, 45], [40, 45]], radius: [0, 2, 2, 0], arcs: [] }); return t; };

test('corners become arcs and corners again', () => {
  const t = bent();
  assert.deepEqual(t.arcs.map((a) => [a.at, a.angle]), [[1, 45], [3, -45]]);
  const c = corners(t);
  [[10, 40], [20, 40], [25, 45], [40, 45]].forEach((p, i) => { near(c.pts[i][0], p[0]); near(c.pts[i][1], p[1]); });
  near(c.radius[1], 2);
  assert.deepEqual(c.from, [0, 1, 1, 2, 2, 3]);
  const again = copy(t);
  setCorners(again, c);
  again.pts.flat().forEach((v, i) => near(v, t.pts.flat()[i], 2e-6));
  const all = cornersOf(t);
  assert.equal(all.count, 2);
  near(all.radius, 2);
  // Two corners on a side that is too short for both share it.
  const tight = { pts: [] };
  setCorners(tight, { pts: [[0, 0], [10, 0], [10, 2], [20, 2]], radius: [0, 5, 5, 0], arcs: [] });
  assert.deepEqual(radii(tight).map((r) => Math.round(r * 1000) / 1000), [1, 1]);
});

test('the page and the core see one line', { skip }, () => {
  open((b) => { b.tracks = [bent(), { id: 't2', net: 'VCC', layer: 1, width: 0.25, pts: [[10, 50], [14, 50]], arcs: [{ at: 0, angle: -250 }] }]; });
  const { nets } = call('route.lengths', { project: state.project });
  for (const t of board().tracks) {
    near(nets[t.net], trackLength(t), 1e-6);
    const pts = trackPoints(t);
    assert.ok(pts.length > t.pts.length);
    // The middle of each stretch is under the pointer, and a place beside it is not.
    const [x, y] = nearestOn(t, t.arcs[0].at, ...pts[Math.floor(pts.length / 3)]);
    state.pcb.layer = t.layer;
    assert.equal(trackAt(x, y)?.track.id, t.id);
  }
  // The chord of the large arc is not on the track.
  assert.equal(trackAt(12, 50), null);
});

test('a track is drawn with round corners, and says when there is no room', { skip }, () => {
  open();
  setBoardTool('route');
  settings.radius = 1;
  const [x, y] = pad('R1', 2);
  click(x, y);
  move(x + 5, y + 12);
  press('Enter');
  assert.equal(board().tracks.length, 0, 'nothing was placed');
  click(x, y);
  click(x + 5, y + 12);
  press('Enter');
  assert.deepEqual(radii(board().tracks[0]).map((r) => Math.round(r * 100) / 100), [1]);
  undo();
  assert.equal(board().tracks.length, 0);
  redo();
  assert.equal(board().tracks[0].arcs.length, 1);
  undo();
  settings.radius = 30;
  setBoardTool('route');
  click(x, y);
  move(x + 5, y + 12);
  assert.match(document.getElementById('route-readout').textContent, /radius \d+\.\d\d, no room for 30\.00/);
  press('Escape');
});

test('corners of tracks that are there get a radius in one step', { skip }, () => {
  open((b) => { b.tracks = [{ id: 't1', net: 'GND', layer: 0, width: 0.3, pts: [[10, 40], [20, 40], [25, 45], [40, 45]] }]; });
  selectBoard(['t:t1']);
  const field = () => boardInspector().map((e) => e?.querySelector?.('.track-radius')).find(Boolean);
  const type = (v) => { const i = field().querySelector('input'); i.value = v; i.dispatch('change'); };
  type('1,5');
  assert.deepEqual(radii(board().tracks[0]).map((r) => Math.round(r * 1000) / 1000), [1.5, 1.5]);
  assert.equal(field().querySelector('input').value, '1.5');
  type('50');
  assert.match(said(), /^2 corners have no room for 50 mm and got less; the smallest is \d/);
  type('');
  assert.equal(board().tracks[0].arcs, undefined);
  undo(); undo(); undo();
  assert.deepEqual(board().tracks[0].pts, [[10, 40], [20, 40], [25, 45], [40, 45]]);
  mutate((p) => { p.board.tracks[0].locked = true; });
  roundCorners(['t1'], 1);
  assert.equal(said(), 'Locked. Press L to unlock.');
  assert.equal(board().tracks[0].arcs, undefined);
});

test('corners stay round when an end, a component or the whole track moves', { skip }, () => {
  open((b) => { b.tracks = [bent()]; });
  selectBoard(['t:t1']);
  const round = () => radii(board().tracks[0]).forEach((r) => near(r, 2));
  // A loose end goes where the pointer is.
  dragTo([10, 40], [10, 37]);
  assert.deepEqual(board().tracks[0].pts[0], [10, 37]);
  assert.equal(radii(board().tracks[0]).length, 2);
  round();
  undo();
  assert.deepEqual(board().tracks[0], bent());
  // Alt-click takes the whole round corner away.
  const [px, py] = board().tracks[0].pts[1];
  move(px, py);
  pointer('down', px, py, { altKey: true });
  pointer('up', px, py);
  assert.equal(radii(board().tracks[0]).length, 1);
  undo();
  press('ArrowDown');
  assert.deepEqual(board().tracks[0].arcs, bent().arcs);
  undo();
  // The middle stretch, as the rules allow.
  dragTo([22.5, 42.5], [24.5, 42.5]);
  assert.equal(radii(board().tracks[0]).length, 2);
  round();
  undo();
  assert.deepEqual(board().tracks[0], bent());
});

test('a component takes its track along with round corners', { skip }, () => {
  open();
  const [x, y] = pad('R1', 2);
  mutate((p) => { const t = { id: 't9', net: 'DIS', layer: 0, width: 0.25, pts: [] }; setCorners(t, { pts: [[x, y], [x + 4, y + 4], [x + 4, y + 15]], radius: [0, 1, 0], arcs: [] }); p.board.tracks.push(t); });
  check();
  selectBoard(['c:R1']);
  press('ArrowRight');
  const t = board().tracks[0];
  near(t.pts[0][0], x + state.pcb.grid);
  assert.equal(radii(t).length, 1);
  near(radii(t)[0], 1, 1e-3);
});

test('dragging an arc gives it another radius', { skip }, () => {
  open((b) => { b.tracks = [bent()]; });
  selectBoard(['t:t1']);
  const c = nearestOn(board().tracks[0], 1, 20, 40);
  dragTo(c, [c[0] - 0.1, c[1] + 0.3]);
  const [a, b] = radii(board().tracks[0]);
  assert.ok(a > 2.5, `${a}`);
  near(b, 2);
  undo();
  assert.deepEqual(board().tracks[0], bent());
});

test('teardrops: a setting for the board and for a class, in one undo each', { skip }, () => {
  open((b) => { b.tracks = [bent()]; b.vias = [{ id: 'v1', net: 'GND', x: 10, y: 40, diameter: 0.8, drill: 0.4, from: 0, to: 1 }]; });
  assert.deepEqual(state.pcb.report.teardrops, []);
  switchTeardrops();
  assert.deepEqual(board().rules.teardrops, TEARDROPS);
  check();
  assert.deepEqual(state.pcb.report.teardrops.map((d) => [d.track, d.net, d.layer]), [['t1', 'GND', 0]]);
  assert.ok(state.pcb.report.teardrops[0].outline.length >= 4);
  switchTeardrops();
  assert.equal(board().rules.teardrops, undefined);
  undo();
  assert.deepEqual(board().rules.teardrops, TEARDROPS);
  undo();
  // The fields: what a class can say, and what the core takes.
  const seen = [];
  const fields = { selectField: (label, value, options, commit) => ({ label, value, options, commit }), numberField: (label, value, commit) => ({ label, value, commit }) };
  const of = (value, ofClass) => teardropFields(value, (v) => seen.push(v), fields, ofClass);
  assert.deepEqual(of(undefined, true).map((f) => f.value), ['']);
  of(undefined, true)[0].commit('hollow');
  assert.deepEqual(seen.pop(), { ...TEARDROPS, curved: true });
  of({ ...TEARDROPS, curved: true, length: 0.8 }, true)[0].commit('straight');
  assert.deepEqual(seen.pop(), { ...TEARDROPS, length: 0.8 });
  const on = of({ ...TEARDROPS });
  assert.deepEqual(on.map((f) => f.value), ['straight', 50, 1, 100, 2]);
  on[1].commit(75);
  assert.equal(seen.pop().length, 0.75);
  of({ ...TEARDROPS }, true)[0].commit('off');
  const off = seen.pop();
  mutate((p) => { p.board.rules = { ...p.board.rules, teardrops: { ...TEARDROPS }, classes: { Quiet: { nets: ['GND'], teardrops: off } } }; });
  check();
  assert.deepEqual(state.pcb.report.teardrops, []);
});

test('a limit on what the core understands', { skip }, () => {
  open((b) => { b.tracks = [bent()]; });
  assert.throws(() => call('route.round', { project: state.project, ids: ['t1'], radius: -1 }), /radius/);
  assert.throws(() => call('route.round', { project: state.project, ids: ['nobody'], radius: 1 }), /nobody/);
  const r = call('route.run', { project: state.project, kind: 'track', at: pad('R1', 2), net: 'DIS', layer: 0, radius: 1, path: [{ to: [pad('R1', 2)[0] + 5, pad('R1', 2)[1] + 12] }] });
  assert.equal(r.project.board.tracks.at(-1).arcs.length, 1);
  assert.deepEqual(call('board.teardrops', { project: state.project }), []);
});

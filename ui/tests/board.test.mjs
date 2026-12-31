// Areas, text and components without a schematic part on the board, with the real core.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

installPage();
const { state, setProject, setMode, findBoard, selectBoard, mutate, undo, redo } = await import('../src/store.js');
const M = await import('../src/board/model.js');
const { placeFree, renameFree, changeFreeFootprint, setLayerCount, updateFromSchematic, runBoardCheck } = await import('../src/board/board.js');
const { deleteBoardSelection } = await import('../src/board/editor.js');
const { call } = await import('../src/core.js');
if (!skip) await loadCore();

const rect = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const copy = (x) => JSON.parse(JSON.stringify(x));
const HOLE = 'MountingHole:MountingHole_3.2mm_M3';

/** The example with a board of 60 x 40 mm. */
function open() {
  setProject(JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url), 'utf8')));
  state.analysis = call('erc', { project: state.project });
  setMode('board');
  updateFromSchematic({ quiet: true });
  mutate((p) => { p.board.outline = rect(0, 0, 60, 40); });
  return state.project.board;
}

test('a hole that is only on the board stays there, can be renamed, changed and deleted', { skip }, () => {
  open();
  assert.equal(placeFree(HOLE, { x: 5, y: 5 }), 'H1');
  assert.equal(placeFree(HOLE, { x: 55, y: 5, rot: 90, side: 'bottom' }), 'H2');
  const find = (ref) => state.project.board.components.find((c) => c.ref === ref);
  assert.deepEqual(find('H2'), { ref: 'H2', footprint: HOLE, x: 55, y: 5, rot: 90, side: 'bottom', free: true });
  assert.ok(state.project.footprints[HOLE].pads.length);
  updateFromSchematic({ quiet: true });
  assert.ok(find('H1') && find('H2'));
  renameFree('H2', 'H1');
  assert.ok(find('H2'), 'a taken name is refused');
  renameFree('H2', 'MH');
  changeFreeFootprint('MH', 'MountingHole:MountingHole_4.3mm_M4');
  assert.equal(find('MH').footprint, 'MountingHole:MountingHole_4.3mm_M4');
  // A part of the schematic does not go this way, a hole does.
  selectBoard(['c:MH', 'c:R1']);
  deleteBoardSelection();
  assert.ok(!find('MH') && find('R1'));
  undo();
  assert.ok(find('MH'));
  redo();
  assert.ok(!find('MH'));
});

test('areas, cut-outs and drawings are found, deleted and brought back', { skip }, () => {
  open();
  mutate((p) => {
    p.board.cutouts = [rect(1, 1, 2, 2), rect(5, 5, 2, 2)];
    p.board.keepouts = [{ id: 'k1', outline: rect(10, 10, 5, 5), copper: true }];
    p.board.drawings = [{ id: 'd1', layer: 'silk-top', t: 'text', x: 20, y: 20, text: 'A', size: 1, anchor: 'middle' }];
  });
  const was = copy(state.project.board);
  assert.deepEqual(['x:1', 'k:k1', 'd:d1'].map((k) => findBoard(k).kind), ['cutout', 'keepout', 'drawing']);
  assert.equal(findBoard('x:2'), null);
  selectBoard(['x:0', 'k:k1', 'd:d1']);
  deleteBoardSelection();
  const b = state.project.board;
  assert.deepEqual([b.cutouts, b.keepouts, b.drawings], [[rect(5, 5, 2, 2)], [], []]);
  assert.equal(state.pcb.selection.size, 0, 'the cut-out that took the place of the first is not selected');
  undo();
  assert.deepEqual(state.project.board, was);
});

test('the check brings the copper of zones, and areas follow the number of layers', { skip }, () => {
  open();
  mutate((p) => {
    p.board.zones = [{ id: 'z1', net: 'GND', layer: 0, outline: rect(0, 36, 60, 24) }];
    p.board.outline = rect(0, 0, 60, 60);
    p.board.keepouts = [{ id: 'k1', layers: [1], outline: rect(10, 10, 5, 5) }, { id: 'k2', outline: rect(20, 10, 5, 5) }];
  });
  runBoardCheck();
  const poured = M.pouredCopper(state.project.board.zones[0]);
  assert.ok(M.copperArea(poured) > 500 && M.copperArea(poured) < 60 * 24);
  assert.equal(M.copperAt(50, 55, 0)?.id, 'z1');
  assert.equal(M.copperAt(50, 55, 1), null);
  assert.equal(M.copperAt(0.1, 55, 0), null, 'at the edge of the board there is none');
  setLayerCount(4);
  assert.deepEqual(state.project.board.keepouts.map((k) => k.layers), [[3], undefined]);
  mutate((p) => p.board.keepouts.push({ id: 'k3', layers: [2], outline: rect(30, 10, 5, 5) }));
  setLayerCount(2);
  assert.deepEqual(state.project.board.keepouts.map((k) => [k.id, k.layers]), [['k1', [1]], ['k2', undefined]]);
});

test('slots, turned components and text are where they are drawn', () => {
  const slot = M.slotOutline([0, 0], [10, 0], 2);
  const box = (pts) => [Math.min(...pts.map((p) => p[0])), Math.min(...pts.map((p) => p[1])), Math.max(...pts.map((p) => p[0])), Math.max(...pts.map((p) => p[1]))];
  assert.deepEqual(box(slot), [-1, -1, 11, 1]);
  const text = { layer: 'silk-top', t: 'text', x: 10, y: 5, text: 'ABCD', size: 1, anchor: 'start' };
  assert.ok(M.onDrawing(text, 11, 5) && !M.onDrawing(text, 9, 5));
  // On the back it runs the other way.
  assert.ok(M.onDrawing({ ...text, layer: 'silk-bottom' }, 9, 5) && !M.onDrawing({ ...text, layer: 'silk-bottom' }, 11, 5));
  const ring = { layer: 'silk-top', t: 'line', pts: rect(0, 0, 10, 10), closed: true };
  assert.ok(M.onDrawing(ring, 0, 5) && !M.onDrawing(ring, 5, 5) && M.onDrawing({ ...ring, fill: 'solid' }, 5, 5));
  assert.ok(!M.onDrawing({ ...ring, closed: false }, 0, 5));
  state.project.footprints.long = { id: 'long', name: 'long', pads: [], graphics: [{ layer: 'courtyard', t: 'rect', x: -5, y: -1, w: 10, h: 2 }] };
  const c = { ref: 'Q', footprint: 'long', x: 20, y: 20, rot: 45 };
  assert.ok(M.onComponent(c, 23, 23) && !M.onComponent(c, 23, 17), 'the corner of the upright box is not on it');
});

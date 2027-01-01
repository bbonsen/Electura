// The shape of the board: drawn, dragged and typed, with the real core.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage, El } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

installPage();
globalThis.ResizeObserver = class { observe() {} };
const { state, setProject, setMode, selectBoard, setBoardTool, mutate, undo, redo } = await import('../src/store.js');
const { initBoardEditor, deleteBoardSelection, fitBoard } = await import('../src/board/editor.js');
const { boardInspector } = await import('../src/board/panels.js');
const { setRectOutline, runBoardCheck } = await import('../src/board/board.js');
const S = await import('../src/board/shape.js');
const { blankBoard } = await import('../src/board/model.js');
const { itemOf } = await import('../src/proposal/preview.js');
const { beside } = await import('../src/features/place/index.js');
if (!skip) await loadCore();

// Ten pixels to a millimetre, with (0, 0) in the corner of the canvas.
const canvas = Object.assign(new El('canvas'), { clientWidth: 900, clientHeight: 700, getBoundingClientRect: () => ({ left: 0, top: 0 }), setPointerCapture() {} });
initBoardEditor(canvas);
const K = 10;
const event = (x, y, more) => ({ clientX: x * K, clientY: y * K, button: 0, pointerId: 1, ...more });
const press = (x, y, more) => canvas.dispatch('pointerdown', event(x, y, more));
const move = (x, y) => canvas.dispatch('pointermove', event(x, y));
const release = (x, y) => canvas.dispatch('pointerup', event(x, y));
const click = (x, y, more) => { move(x, y); press(x, y, more); release(x, y); };
const drag = (from, to) => { move(...from); press(...from); move((from[0] + to[0]) / 2, (from[1] + to[1]) / 2); move(...to); release(...to); };
const handle = (key, test) => { const h = S.handles(S.ringAt(board(), key), 1 / K).find(test); assert.ok(h, 'the handle is there'); return [h.x, h.y]; };
const rect = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const board = () => state.project.board;
const text = () => JSON.stringify(state.project);

function open() {
  setProject(JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url), 'utf8')));
  setMode('board');
  mutate((p) => { p.board = { ...blankBoard(), outline: rect(5, 5, 60, 40) }; });
  Object.assign(state.pcb.view, { k: K, x: 0, y: 0 });
  Object.assign(state.pcb, { grid: 0.5, tool: 'select', toolOpts: {} });
  selectBoard([]);
}

/** One step: it changes something, undo brings the file back to the letter, redo the change. */
function oneStep(what, fn) {
  const before = text();
  fn();
  const after = text();
  assert.notEqual(after, before, what + ' changes something');
  undo();
  assert.equal(text(), before, what + ' is one undo');
  redo();
  assert.equal(text(), after);
}

const panel = () => { const el = new El('div'); const put = (x) => (Array.isArray(x) ? x.forEach(put) : x && el.append(x)); put(boardInspector()); return el; };
const field = (label) => panel().querySelectorAll('.field').find((f) => f.children[0].textContent === label)?.querySelectorAll('input, select')[0];
function type(label, value) {
  const input = field(label);
  assert.ok(input, `a field ${label}`);
  input.value = String(value);
  input.onchange?.({ target: input });
  input.dispatch('change');
}
const press2 = (label) => { const b = panel().querySelectorAll('button').find((x) => x.textContent === label); assert.ok(b, `a button ${label}`); b.click(); };

test('the corner of the board is made round by dragging, as one undo', { skip }, () => {
  open();
  click(30, 5);
  assert.deepEqual([...state.pcb.selection], ['outline']);
  const at = handle('outline', (h) => h.type === 'cut' && h.index === 0);
  oneStep('dragging the dot', () => drag(at, [at[0] + 3, at[1] + 3]));
  const [corner] = board().outlineShape.corners;
  assert.ok(corner.at === 0 && corner.fillet > 5 && corner.fillet % 0.5 === 0, JSON.stringify(corner));
  // Back to the corner it is sharp, and the file is as it was before there was a shape.
  const back = handle('outline', (h) => h.type === 'cut' && h.index === 0);
  drag(back, [back[0] - 9, back[1] - 9]);
  assert.ok(!('outlineShape' in board()));
});

test('a side becomes an arc by dragging, and an edge is still moved', { skip }, () => {
  open();
  selectBoard(['outline']);
  const at = handle('outline', (h) => h.type === 'bend' && h.index === 1);
  assert.ok(at[0] > 65, 'outside the board');
  oneStep('bending', () => drag(at, [at[0] + 5, at[1]]));
  const [arc] = board().outlineShape.arcs;
  assert.ok(arc.at === 1 && arc.angle > 40 && Number.isInteger(arc.angle), JSON.stringify(arc));
  assert.ok(Math.max(...S.outlineOf(board()).map((p) => p[0])) > 69);
  oneStep('moving the upper edge', () => drag([20, 5], [20, 3]));
  assert.deepEqual(board().outline.slice(0, 2), [[5, 3], [65, 3]]);
  assert.equal(board().outlineShape.arcs[0].angle, arc.angle);
});

test('corners are added, picked and removed with their shape in step', { skip }, () => {
  open();
  selectBoard(['outline']);
  S.reshape('outline', [{ do: 'fillet', radius: 3 }]);
  oneStep('a new corner', () => canvas.dispatch('dblclick', (move(35, 5), event(35, 5))));
  assert.deepEqual(board().outline[1], [35, 5]);
  assert.deepEqual(board().outlineShape.corners.map((c) => c.at), [0, 2, 3, 4]);
  click(35, 5);
  assert.deepEqual(S.pickedCorners('outline'), [1]);
  click(65, 5, { shiftKey: true });
  assert.deepEqual(S.pickedCorners('outline'), [1, 2]);
  oneStep('removing the corner', () => click(35, 5, { altKey: true }));
  assert.deepEqual(board().outlineShape.corners.map((c) => c.at), [0, 1, 2, 3]);
  // The Delete key takes the picked corner, not the board.
  S.pickCorner('outline', 2);
  oneStep('deleting a picked corner', () => deleteBoardSelection());
  assert.deepEqual([board().outline.length, board().outlineShape.corners.length], [3, 3]);
  S.pickCorner('outline', 2);
  deleteBoardSelection();
  assert.equal(board().outline.length, 3, 'three corners are the least');
});

test('round holes, slots and rectangles are put down with a click or two, and changed by dragging', { skip }, () => {
  open();
  setBoardTool('cutout', { shape: 'round', size: 4 });
  oneStep('a round hole', () => { click(20, 20); assert.deepEqual([...state.pcb.selection], ['x:0'], 'it is selected, to go on with'); });
  selectBoard(['x:0']);
  assert.deepEqual(S.told(S.ringAt(board(), 'x:0')).circle, { at: [20, 20], d: 4 });
  oneStep('a larger hole', () => drag([22, 20], [23, 20]));
  assert.deepEqual(S.told(S.ringAt(board(), 'x:0')).circle, { at: [20, 20], d: 6 });
  // By its edge, away from the squares, it is moved.
  const edge = [20 + 3 * Math.SQRT1_2, 20 + 3 * Math.SQRT1_2];
  oneStep('moving the hole', () => drag(edge, [edge[0] + 2, edge[1] + 1]));
  assert.deepEqual(S.told(S.ringAt(board(), 'x:0')).circle, { at: [22, 21], d: 6 });

  setBoardTool('cutout', { shape: 'slot' });
  oneStep('a slot', () => { click(30, 20); click(40, 20); });
  selectBoard(['x:1']);
  assert.deepEqual(S.told(S.ringAt(board(), 'x:1')).slot, { from: [30, 20], to: [40, 20], d: 1 });
  oneStep('longer', () => drag([40, 20], [45, 22]));
  oneStep('wider', () => drag(handle('x:1', (h) => h.type === 'width'), [37, 23]));
  const { from, to, d } = S.told(S.ringAt(board(), 'x:1')).slot;
  assert.deepEqual([from, to], [[30, 20], [45, 22]]);
  assert.ok(d >= 3 && d <= 5, String(d));

  setBoardTool('cutout', { shape: 'rect', radius: 1 });
  oneStep('a rectangle', () => { click(30, 30); click(40, 36); });
  assert.deepEqual(board().cutouts[2], rect(30, 30, 10, 6));
  assert.equal(board().cutoutShapes[2].corners.length, 4);

  // Without one the others keep their shapes.
  selectBoard(['x:1']);
  oneStep('deleting the slot', () => deleteBoardSelection());
  assert.equal(board().cutouts.length, 2);
  assert.ok(board().cutoutShapes[0].arcs.length === 4 && board().cutoutShapes[1].corners.length === 4);
  selectBoard(['x:0', 'x:1']);
  deleteBoardSelection();
  assert.ok(!('cutoutShapes' in board()), 'nothing is left of the shapes');
});

test('numbers are typed in the panel, for all corners or the picked ones', { skip }, () => {
  open();
  selectBoard(['outline']);
  oneStep('round corners', () => type('Shape', 'fillet'));
  assert.deepEqual(board().outlineShape.corners, [0, 1, 2, 3].map((at) => ({ at, fillet: 2 })));
  oneStep('a radius', () => type('Radius', '3,5'));
  assert.equal(board().outlineShape.corners[3].fillet, 3.5);
  S.pickCorner('outline', 1);
  oneStep('one corner', () => type('Shape', 'chamfer'));
  assert.deepEqual(board().outlineShape.corners[1], { at: 1, chamfer: 3.5 });
  S.pickAll();
  assert.match(panel().textContent, /Different/);
  // What does not fit is limited, and the panel says so; the number stays as typed.
  type('Shape', 'fillet');
  type('Radius', 50);
  assert.match(panel().textContent, /4 corners get a smaller radius, the smallest 20 mm: there is no room for more/);
  assert.equal(board().outlineShape.corners[0].fillet, 50);
  setRectOutline(200, 150);
  assert.ok(!/there is no room/.test(panel().textContent), 'on a larger board it fits');
  assert.equal(board().outlineShape.corners[0].fillet, 50);
  type('Shape', 'sharp');
  assert.ok(!('outlineShape' in board()));
  S.pickSide('outline', 2);
  oneStep('an arc', () => type('Arc', 90));
  assert.deepEqual(board().outlineShape.arcs, [{ at: 2, angle: 90 }]);
  oneStep('by radius', () => type('Radius', 150));
  assert.ok(Math.abs(S.told(S.ringAt(board(), 'outline')).sides[2].radius - 150) < 1e-6);
});

test('a hole and a slot have their own numbers', { skip }, () => {
  open();
  mutate((p) => { S.addCutout(p.board, S.made({ kind: 'circle', at: [20, 20], d: 4 })); S.addCutout(p.board, S.made({ kind: 'slot', from: [30, 20], to: [40, 20], d: 2 })); S.addCutout(p.board, { pts: rect(30, 30, 5, 4) }); });
  selectBoard(['x:0']);
  assert.match(panel().textContent, /Round hole/);
  oneStep('diameter', () => type('Diameter', 7));
  type('Centre X', 21);
  assert.deepEqual(S.told(S.ringAt(board(), 'x:0')).circle, { at: [21, 20], d: 7 });
  selectBoard(['x:1']);
  assert.equal(field('Length').value, '12');
  type('Angle', 90);
  type('Length', 14);
  type('Width', 3);
  const s = S.told(S.ringAt(board(), 'x:1')).slot;
  assert.ok(Math.abs(s.from[0] - 35) < 1e-3 && Math.abs(s.to[1] - s.from[1] - 11) < 1e-3 && Math.abs(s.d - 3) < 1e-6, JSON.stringify(s));
  // A square cut-out: what the milling tool cannot do is said, with a way out.
  selectBoard(['x:2']);
  runBoardCheck();
  assert.ok(state.pcb.report.issues.some((i) => i.code === 'cutout-corner'));
  assert.match(panel().textContent, /radius of at least 0.5 mm/);
  oneStep('round for the tool', () => press2('Round to 0.5 mm'));
  runBoardCheck();
  assert.ok(!state.pcb.report.issues.some((i) => i.code === 'cutout-corner'));
  type('Width', 8);
  assert.deepEqual(board().cutouts[2], rect(30, 30, 8, 4));
  assert.equal(board().cutoutShapes[2].corners.length, 4);
});

test('holes and round corners are offered where nobody has to know the tools', { skip }, () => {
  open();
  const words = panel().textContent;
  for (const w of ['Round or cut corners', 'Mounting hole', 'Round hole', 'Slot', 'Rectangle', 'Milling tool']) assert.ok(words.includes(w), w);
  press2('Slot');
  assert.deepEqual([state.pcb.tool, state.pcb.toolOpts.shape], ['cutout', 'slot']);
  setBoardTool('select');
  press2('Round or cut corners');
  assert.match(panel().textContent, /Board outline/);
});

test('moving and nudging keep the shape, a new outline starts without one', { skip }, () => {
  open();
  S.reshape('outline', [{ do: 'fillet', radius: 3 }, { do: 'arc', side: 0, angle: 20 }]);
  const shape = JSON.stringify(board().outlineShape);
  selectBoard(['outline']);
  drag([5, 45], [4, 46]);
  assert.deepEqual(board().outline[3], [4, 46]);
  assert.equal(JSON.stringify(board().outlineShape), shape);
  selectBoard([]);
  setBoardTool('outline');
  oneStep('another outline', () => { click(10, 10); click(50, 10); click(50, 40); click(10, 10); });
  assert.equal(board().outline.length, 3);
  assert.ok(!('outlineShape' in board()));
});

test('what looks at the board sees the curve', { skip }, () => {
  open();
  S.reshape('outline', [{ do: 'fillet', radius: 20 }]);
  state.project.footprints = { dot: { id: 'dot', name: 'dot', pads: [{ number: '1', x: 0, y: 0, w: 0.5, h: 0.5 }] } };
  assert.ok(!beside({ ref: 'A', footprint: 'dot', x: 35, y: 25, rot: 0 }));
  assert.ok(beside({ ref: 'A', footprint: 'dot', x: 6, y: 6, rot: 0 }), 'in the corner that is cut away it is beside the board');
  assert.ok(itemOf(state.project, 'outline'));
  S.reshape('outline', [{ do: 'sharp' }, { do: 'arc', side: 3, angle: 180 }]);
  fitBoard();
  assert.ok(state.pcb.view.x < -15, 'the half circle on the left is in view');
});

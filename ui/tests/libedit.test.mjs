// Tests of the interface's plain geometry. Run: node --test ui/tests/
import test from 'node:test';
import assert from 'node:assert/strict';
import * as S from '../src/libedit/shapes.js';
import * as P from '../src/board/pads.js';

const near = (a, b, eps = 1e-3) => assert.ok(Math.abs(a - b) <= eps, `${a} is not ${b}`);
const nearAll = (a, b, eps) => { assert.equal(a.length, b.length); a.forEach((v, i) => near(v, b[i], eps)); };

test('an arc goes through its three points, whichever way round', () => {
  for (const [a, b, m] of [[[1, 0], [-1, 0], [0, 1]], [[1, 0], [-1, 0], [0, -1]], [[3, 4], [0, 5], [5, 0]], [[-2, 1], [4, 1], [0, 7]]]) {
    const arc = { t: 'arc', ...S.arcThrough(a, b, m) };
    assert.ok(arc.a2 > arc.a1 && arc.a2 - arc.a1 < 360);
    for (const p of [a, b, m]) assert.ok(S.hitGraphic(arc, p[0], p[1], 1e-2), `${p} on ${JSON.stringify(arc)}`);
    // The point across from the middle is on the circle but not on the arc.
    const mid = (((arc.a1 + arc.a2) / 2 + 180) * Math.PI) / 180;
    assert.ok(!S.hitGraphic(arc, arc.cx + arc.r * Math.cos(mid), arc.cy + arc.r * Math.sin(mid), 1e-2));
  }
  assert.equal(S.arcThrough([0, 0], [2, 0], [1, 0]), null);
});

test('four quarter turns and two mirrors bring everything back', () => {
  const shapes = [
    { t: 'line', pts: [[0, 0], [3, 1], [2, 5]] }, { t: 'rect', x: 1, y: 2, w: 4, h: 3 }, { t: 'circle', cx: 2, cy: 1, r: 3 },
    { t: 'arc', cx: 1, cy: 1, r: 2, a1: 300, a2: 400 }, { t: 'text', x: 3, y: 1, text: 'A', anchor: 'start', size: 5 },
  ];
  for (const s of shapes) {
    const g = structuredClone(s), box = S.graphicBox(s);
    S.rotateGraphic(g, 1, 1);
    if (s.t !== 'text') { const b = S.graphicBox(g); near(b[2] - b[0], box[3] - box[1]); near(b[3] - b[1], box[2] - box[0]); }
    for (let i = 0; i < 3; i++) S.rotateGraphic(g, 1, 1);
    nearAll(S.graphicBox(g), box);
    S.mirrorGraphic(g, 4);
    S.mirrorGraphic(g, 4);
    nearAll(S.graphicBox(g), box);
    assert.equal(g.anchor, s.anchor);
  }
});

test('mirroring an arc mirrors its points', () => {
  const g = { t: 'arc', cx: 1, cy: 0, r: 2, a1: 0, a2: 90 };
  S.mirrorGraphic(g, 0);
  nearAll(S.graphicBox(g), [-3, 0, -1, 2]);
});

test('dragging a rectangle corner over the opposite one keeps the corner in hand', () => {
  const g = { t: 'rect', x: 0, y: 0, w: 4, h: 2 };
  let id = S.dragGraphicHandle(g, 'se', 6, 3);
  assert.deepEqual([g.x, g.y, g.w, g.h, id], [0, 0, 6, 3, 'se']);
  id = S.dragGraphicHandle(g, id, -2, 1);
  assert.deepEqual([g.x, g.y, g.w, g.h, id], [-2, 0, 2, 1, 'sw']);
});

test('dragging the ends of an arc keeps the other points', () => {
  const g = { t: 'arc', ...S.arcThrough([2, 0], [-2, 0], [0, 2]) };
  const end = S.graphicHandles(g).find((h) => Math.abs(h.x + 2) < 1e-6);
  let id = end.id;
  for (const p of [[-2.5, 0], [-3, 1], [-3, -1]]) {
    id = S.dragGraphicHandle(g, id, ...p);
    const now = S.graphicHandles(g).find((h) => h.id === id);
    near(now.x, p[0]); near(now.y, p[1]);
  }
});

test('a corner can be added in the middle of an edge', () => {
  const g = { t: 'line', closed: true, pts: [[0, 0], [2, 0], [2, 2]] };
  assert.equal(S.graphicHandles(g).length, 6);
  const id = S.dragGraphicHandle(g, 'mid2', 0, 1);
  assert.equal(id, 3);
  assert.deepEqual(g.pts, [[0, 0], [2, 0], [2, 2], [0, 1]]);
});

test('free-form pads turn, mirror and take part in hit tests like any pad', () => {
  // An L with its box centre outside the copper.
  const pad = S.polygonPad('1', [[0, 0], [4, 0], [4, 1], [1, 1], [1, 4], [0, 4]]);
  assert.deepEqual([pad.w, pad.h], [4, 4]);
  assert.ok(P.onPad(pad, pad.x, pad.y) && pad.x > 0.3 && pad.x < 1 && pad.y > 0.3 && pad.y < 1, `well inside the corner of the L: ${pad.x}, ${pad.y}`);
  nearAll(P.padExtent(pad), [0, 0, 4, 4]);
  assert.ok(P.onPad(pad, 3.5, 0.5) && P.onPad(pad, 0.5, 3.5) && !P.onPad(pad, 2, 2) && P.onPad(pad, 2, 1.1, 0.2));
  S.rotatePad(pad, 0, 0);
  nearAll(P.padExtent(pad), [-4, 0, 0, 4]);
  assert.ok(P.onPad(pad, -0.5, 3.5) && !P.onPad(pad, -2, 2));
  S.mirrorPad(pad, 0);
  nearAll(P.padExtent(pad), [0, 0, 4, 4]);
  assert.ok(P.onPad(pad, 0.5, 3.5) && P.onPad(pad, 3.5, 0.5) && !P.onPad(pad, 2, 2));
  // Handles are in footprint coordinates and follow the cursor even on a turned pad.
  const corner = S.padHandles(pad).find((h) => !h.mid && Math.abs(h.x - 4) < 1e-6 && Math.abs(h.y) < 1e-6);
  S.dragPadHandle(pad, corner.id, 5, 0);
  nearAll(P.padExtent(pad), [0, 0, 5, 4]);
});

test('paste windows and extents match the core', () => {
  const w = P.pasteWindows({ w: 4, h: 1, paste: { coverage: 0.64, cols: 2, rows: 1 } });
  nearAll(w.flat(), [-1, 0, 1.6, 0.8, 1, 0, 1.6, 0.8]);
  assert.deepEqual(P.pasteWindows({ w: 1, h: 1, kind: 'through' }), []);
  nearAll(P.padExtent({ x: 1, y: 1, w: 2, h: 1, rot: 90, shape: 'rect' }), [0.5, 0, 1.5, 2]);
  nearAll(P.padExtent({ x: 0, y: 0, w: 2, h: 2, rot: 45, shape: 'round' }), [-1, -1, 1, 1]);
});

test('pins turn and mirror about a point', () => {
  const p = { x: -20, y: 0, dir: 'right', length: 10 };
  S.rotatePin(p, 0, 0);
  assert.deepEqual([p.x, p.y, p.dir, ...S.pinEnd(p)], [0, -20, 'down', 0, -10]);
  const q = { x: -20, y: 5, dir: 'right' };
  S.mirrorPin(q, 0);
  assert.deepEqual([q.x, q.dir, ...S.pinEnd(q)], [20, 'left', 10, 5]);
});

test('pad numbers count on', () => {
  assert.deepEqual(['', '7', 'A9', 'EP'].map((n) => S.nextNumber(n)), ['1', '8', 'A10', 'EP1']);
  assert.equal(S.freeNumber(['1', '2', '3']), '4');
  assert.equal(S.freeNumber(['4', '5', '1', '2', '3']), '6');
  assert.equal(S.freeNumber([]), '1');
});

// The shape of the outline and of the cut-outs: round and cut corners, sides that are arcs, round
// holes and slots. The board keeps the sharp corners and beside them what is done to each of them;
// where the line runs is worked out in one place, crates/electura-core/src/shape.rs, which also does
// every change. A ring here is { pts, shape? }.

import { state, on, emit, mutate } from '../store.js';
import { call } from '../core.js';

/** Selection keys of closed lines that have a shape: the outline, and 'x:' with the place in the list. */
export const isRing = (key) => key === 'outline' || key.startsWith('x:');
/** Corners of a ring with more of them than this, as of a traced outline, are not numbered or listed. */
export const MANY = 24;
const plain = (shape) => !shape || (!shape.corners?.length && !shape.arcs?.length);
const tidy = (v) => Math.round(v * 1000) / 1000;
export const mm = (v) => String(tidy(v));

export function ringAt(board, key) {
  if (key === 'outline') return { pts: board.outline || [], shape: board.outlineShape };
  const i = +key.slice(2);
  return { pts: board.cutouts?.[i] || [], shape: board.cutoutShapes?.[i] };
}

/** Put a ring in the place of another; `ring` null takes a cut-out away. */
export function putRing(board, key, ring) {
  if (key === 'outline') {
    board.outline = ring.pts;
    if (plain(ring.shape)) delete board.outlineShape; else board.outlineShape = ring.shape;
    return;
  }
  const i = +key.slice(2);
  const shapes = (board.cutouts ||= []).map((_, k) => board.cutoutShapes?.[k] || {});
  if (ring) { board.cutouts[i] = ring.pts; shapes[i] = ring.shape || {}; } else { board.cutouts.splice(i, 1); shapes.splice(i, 1); }
  while (shapes.length && plain(shapes.at(-1))) shapes.pop();
  if (shapes.length) board.cutoutShapes = shapes; else delete board.cutoutShapes;
}

/** Add a cut-out; gives its selection key. */
export function addCutout(board, ring) {
  const key = 'x:' + (board.cutouts ||= []).length;
  putRing(board, key, ring);
  return key;
}

const bare = (ring) => ({ pts: ring.pts, ...(!plain(ring.shape) && { shape: ring.shape }) });
/** What the core said about a ring, by the ring: the same few are asked for with every frame. */
const known = new Map();
/** { points, corners: [{ cut?, size, most, middle }], sides: [{ angle, radius?, length, middle, points }], circle?, slot? } */
export function told(ring) {
  const text = JSON.stringify(bare(ring));
  let t = known.get(text);
  if (!t) {
    if (known.size >= 200) known.clear();
    t = call('shape.read', { rings: [bare(ring)] }).rings[0];
    known.set(text, t);
  }
  return t;
}

/** The ring as points that follow its curves. */
export const pointsOfRing = (ring) => (plain(ring.shape) ? ring.pts : told(ring).points);
export const outlineOf = (board) => pointsOfRing(ringAt(board, 'outline'));
export const cutoutsOf = (board) => (board.cutouts || []).map((_, i) => pointsOfRing(ringAt(board, 'x:' + i)));

/** A ring from the core: { kind: 'circle' | 'slot' | 'rect', … } as in shape.make. */
export const made = (what) => call('shape.make', what).ring;
export const edited = (ring, edits) => call('shape.edit', { ring: bare(ring), edits }).ring;

/** Change the ring behind a key, as one undo step. */
export function reshape(key, edits) {
  const ring = edited(ringAt(state.project.board, key), edits);
  mutate((p) => putRing(p.board, key, ring));
}

// ---- picked corners and sides ------------------------------------------------------------------------

/** Which corners, or which side, of the selected ring the panel is about. None means all corners. */
let picked = { key: null, corners: new Set(), side: null };
const only = (key) => state.pcb.selection.size === 1 && state.pcb.selection.has(key);

export const pickedCorners = (key) => (picked.key === key ? [...picked.corners].filter((i) => i < ringAt(state.project.board, key).pts.length).sort((a, b) => a - b) : []);
export const pickedSide = (key) => (picked.key === key && picked.side < ringAt(state.project.board, key).pts.length ? picked.side : null);

export function pickCorner(key, i, toggle = false) {
  const corners = new Set(toggle ? pickedCorners(key) : []);
  if (toggle && corners.has(i)) corners.delete(i); else corners.add(i);
  picked = { key, corners, side: null };
  emit('selection');
}
export function pickSide(key, side) {
  picked = { key, corners: new Set(), side };
  emit('selection');
}
export const pickAll = () => { picked = { key: null, corners: new Set(), side: null }; emit('selection'); };
const forget = () => { if (picked.key && !only(picked.key)) picked = { key: null, corners: new Set(), side: null }; };
on('selection', forget);
on('project', () => { picked = { key: null, corners: new Set(), side: null }; });

/** Take the picked corners away; false when there are none. */
export function removePicked(key) {
  const corners = pickedCorners(key);
  if (!corners.length) return false;
  reshape(key, corners.reverse().map((corner) => ({ do: 'remove', corner })));
  pickAll();
  return true;
}

// ---- handles ------------------------------------------------------------------------------------------

/** How far the round handles are from what they change, in pixels on screen. */
const BESIDE = 15;
const sub = (a, b) => [a[0] - b[0], a[1] - b[1]];
const len = (v) => Math.hypot(v[0], v[1]);
const unit = (v) => { const l = len(v) || 1; return [v[0] / l, v[1] / l]; };

/**
 * What can be dragged of a selected ring: [{ type, x, y, … }]. Square ones are on the line: 'corner',
 * 'size' of a circle, 'end' and 'width' of a slot. Round ones are beside it: 'cut' makes a corner round
 * or cuts it, 'bend' makes a side an arc. `px` is a pixel in mm.
 */
export function handles(ring, px) {
  const { pts } = ring;
  if (pts.length < 2) return [];
  const t = told(ring);
  if (t.circle) return pts.map((p) => ({ type: 'size', x: p[0], y: p[1] }));
  if (t.slot) {
    const { from, to } = t.slot;
    return [
      ...[from, to].map((p, end) => ({ type: 'end', end, x: p[0], y: p[1] })),
      ...t.sides.filter((s) => s.angle === 0).map((s) => ({ type: 'width', x: s.middle[0], y: s.middle[1] })),
    ];
  }
  const n = pts.length;
  const out = pts.map((p, index) => ({ type: 'corner', index, x: p[0], y: p[1] }));
  const turn = pts.reduce((s, p, i) => s + p[0] * pts[(i + 1) % n][1] - pts[(i + 1) % n][0] * p[1], 0) < 0 ? -1 : 1;
  for (let i = 0; i < n; i++) {
    const before = t.sides[(i + n - 1) % n], side = t.sides[i], corner = t.corners[i], p = pts[i];
    if (corner.most > 0 && Math.min(before.length, side.length) > 34 * px) {
      const inward = unit([0, 1].map((k) => unit(sub(before.points.at(-2), p))[k] + unit(sub(side.points[1], p))[k]));
      const deep = len(sub(corner.middle, p)), far = Math.max(deep, BESIDE * px);
      out.push({ type: 'cut', index: i, x: p[0] + inward[0] * far, y: p[1] + inward[1] * far, off: [inward[0] * (far - deep), inward[1] * (far - deep)] });
    }
    if (side.length > 60 * px) {
      const along = unit(sub(pts[(i + 1) % n], p));
      const off = [along[1] * turn * BESIDE * px, -along[0] * turn * BESIDE * px];
      out.push({ type: 'bend', index: i, x: side.middle[0] + off[0], y: side.middle[1] + off[1], off });
    }
  }
  return out;
}

/**
 * The ring with one of its handles at (x, y): { ring, says }, `says` being what to show beside the
 * pointer. `grid` is the step for sizes and places.
 */
export function dragged(ring, handle, x, y, grid, px) {
  const snap = (v, step = grid) => tidy(Math.round(v / step) * step);
  const t = told(ring);
  if (handle.type === 'size') {
    const { at } = t.circle;
    const d = Math.max(Math.min(grid, 0.1), snap(2 * Math.hypot(x - at[0], y - at[1])));
    return { ring: made({ kind: 'circle', at, d }), says: `⌀ ${mm(d)} mm` };
  }
  if (handle.type === 'end' || handle.type === 'width') {
    let { from, to, d } = t.slot;
    if (handle.type === 'width') {
      const [ux, uy] = unit(sub(to, from));
      d = Math.max(Math.min(grid, 0.1), snap(2 * Math.abs((x - from[0]) * uy - (y - from[1]) * ux)));
    } else {
      const p = [snap(x), snap(y)];
      // On top of the other end it would be a round hole, which has no ends to drag.
      if (len(sub(p, handle.end ? from : to)) < 1e-6) return { ring, says: '' };
      if (handle.end) to = p; else from = p;
    }
    return { ring: made({ kind: 'slot', from, to, d }), says: handle.type === 'width' ? `${mm(d)} mm wide` : `${mm(len(sub(to, from)) + d)} mm long` };
  }
  const to = [x - handle.off[0], y - handle.off[1]], i = handle.index;
  if (handle.type === 'cut') {
    const chamfer = t.corners[i].cut?.chamfer != null;
    const next = edited(ring, [{ do: chamfer ? 'chamfer' : 'fillet', corners: [i], to, step: Math.min(grid, 0.5) }]);
    const now = told(next).corners[i];
    return { ring: next, says: now.size ? `${chamfer ? '' : 'R '}${mm(now.size)} mm` : 'sharp' };
  }
  const next = edited(ring, [{ do: 'arc', side: i, to, step: 3 * px }]);
  const now = told(next).sides[i];
  return { ring: next, says: now.angle ? `${mm(Math.abs(now.angle))}° · R ${mm(now.radius)} mm` : 'straight' };
}

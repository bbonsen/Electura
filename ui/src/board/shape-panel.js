// The inspector of the outline and of the cut-outs: their size, what is done to the corners, and
// sides that are arcs. Which corners it is about is picked on the board or here; without a pick, all.

import { h } from '../ui.js';
import { state, mutate } from '../store.js';
import * as M from './model.js';
import { MANY, ringAt, putRing, told, pointsOfRing, made, reshape, pickedCorners, pickedSide, pickCorner, pickSide, pickAll, mm } from './shape.js';

const note = (text) => h('div', { class: 'muted shape-note' }, text);

/** Box around points: { x, y, w, h }. */
function around(pts) {
  const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1]);
  const [x, y] = [Math.min(...xs), Math.min(...ys)];
  return { x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y };
}

/** The sharp corners as a rectangle { x, y, w, h }, or null when they are another shape. */
export function rectOf(pts) {
  if (pts.length !== 4) return null;
  const box = around(pts), at = (v, a, b) => v === a || v === b;
  const right = pts.every((p, i) => at(p[0], box.x, box.x + box.w) && at(p[1], box.y, box.y + box.h) && (p[0] === pts[(i + 1) % 4][0]) !== (p[1] === pts[(i + 1) % 4][1]));
  return right && box.w > 0 && box.h > 0 ? box : null;
}

/** The same rectangle with another place and size; its corners keep what is done to them. */
export const resized = (pts, from, to) => pts.map((p) => [p[0] === from.x ? to.x : to.x + to.w, p[1] === from.y ? to.y : to.y + to.h].map(M.tidy));

/** `of` is 'Board outline' or the like, `fields` are the input fields of panels.js. */
export function shapeSize(key, { numberField }) {
  const ring = ringAt(M.board(), key), t = told(ring);
  const put = (next) => mutate((p) => putRing(p.board, key, next));
  const field = (label, value, commit, opts = {}) => numberField(label, value, commit, { unit: 'mm', ...opts });
  if (t.circle) {
    const { at: [x, y], d } = t.circle;
    const set = (at, size) => put(made({ kind: 'circle', at, d: size }));
    return [
      field('Diameter', d, (v) => set([x, y], v), { min: 0.1 }),
      field('Centre X', x, (v) => set([v, y], d)), field('Centre Y', y, (v) => set([x, v], d)),
    ];
  }
  if (t.slot) {
    const { from, to, d } = t.slot;
    const [dx, dy] = [to[0] - from[0], to[1] - from[1]], between = Math.hypot(dx, dy);
    const centre = [(from[0] + to[0]) / 2, (from[1] + to[1]) / 2];
    const turned = (Math.atan2(dy, dx) * 180) / Math.PI;
    const set = ({ at = centre, long = between, wide = d, angle = turned }) => {
      const half = [(Math.cos((angle * Math.PI) / 180) * long) / 2, (Math.sin((angle * Math.PI) / 180) * long) / 2];
      put(made({ kind: 'slot', from: [at[0] - half[0], at[1] - half[1]].map(M.tidy), to: [at[0] + half[0], at[1] + half[1]].map(M.tidy), d: wide }));
    };
    return [
      field('Length', between + d, (v) => set({ long: v - d }), { min: d + 0.01 }),
      field('Width', d, (v) => set({ wide: v, long: Math.max(0.01, between + d - v) }), { min: 0.1 }),
      numberField('Angle', turned, (v) => set({ angle: v }), { unit: '°' }),
      field('Centre X', centre[0], (v) => set({ at: [v, centre[1]] })), field('Centre Y', centre[1], (v) => set({ at: [centre[0], v] })),
    ];
  }
  if (key === 'outline') return [];
  const box = rectOf(ring.pts);
  if (box) {
    const set = (to) => put({ ...ring, pts: resized(ring.pts, box, { ...box, ...to }) });
    return [
      field('Width', box.w, (w) => set({ w }), { min: 0.1 }), field('Height', box.h, (v) => set({ h: v }), { min: 0.1 }),
      field('Left', box.x, (x) => set({ x })), field('Top', box.y, (y) => set({ y })),
    ];
  }
  return [];
}

/** What a shape is called, and its size: { name, size }. */
export function describe(key) {
  const ring = ringAt(M.board(), key), t = told(ring);
  const box = around(pointsOfRing(ring));
  const size = `${mm(box.w)} × ${mm(box.h)} mm`;
  if (key === 'outline') return { name: 'Board outline', size: `${ring.pts.length} corners · ${size}` };
  if (t.circle) return { name: 'Round hole', size: `⌀ ${mm(t.circle.d)} mm` };
  if (t.slot) return { name: 'Slot', size: `${mm(Math.hypot(t.slot.to[0] - t.slot.from[0], t.slot.to[1] - t.slot.from[1]) + t.slot.d)} × ${mm(t.slot.d)} mm` };
  return { name: 'Cut-out', size: `${ring.pts.length} corners · ${size}` };
}

const kindOf = (corner) => (corner.cut?.fillet != null ? 'fillet' : corner.cut?.chamfer != null ? 'chamfer' : 'sharp');
const sizeOf = (corner) => corner.cut?.fillet ?? corner.cut?.chamfer ?? 0;
const SAID = { sharp: () => 'sharp', fillet: (c) => `radius ${mm(c.size)} mm`, chamfer: (c) => `cut off ${mm(c.size)} mm` };

function corners(key, ring, t, { numberField, selectField }) {
  const picked = pickedCorners(key);
  const about = picked.length ? picked : ring.pts.map((_, i) => i);
  const list = about.map((i) => t.corners[i]);
  const kinds = new Set(list.map(kindOf)), sizes = new Set(list.map(sizeOf));
  const kind = kinds.size === 1 ? [...kinds][0] : 'mixed';
  const change = (what) => reshape(key, [{ ...what, ...(picked.length && { corners: picked }) }]);
  const choose = (to) => {
    if (to === 'mixed') return;
    if (to === 'sharp') return change({ do: 'sharp' });
    // What they have already, or what fits: with all corners changed at once two share a side.
    const size = sizes.size === 1 && [...sizes][0] > 0 ? [...sizes][0] : Math.min(2, ...list.map((c) => c.most / 2).filter((v) => v > 0));
    change(to === 'fillet' ? { do: 'fillet', radius: M.tidy(size) } : { do: 'chamfer', length: M.tidy(size) });
  };
  // Round corners that got less than they asked for.
  const limited = about.filter((i) => t.corners[i].cut && sizeOf(t.corners[i]) - t.corners[i].size > 5e-4);
  const least = Math.min(...limited.map((i) => t.corners[i].size));
  const word = kind === 'chamfer' ? 'length' : 'radius';
  return [
    h('div', { class: 'section-title shape-title' }, 'Corners',
      h('span', { class: 'count' }, !picked.length ? 'all' : picked.length === 1 ? `corner ${picked[0] + 1}` : `${picked.length} of ${ring.pts.length}`)),
    ring.pts.length <= MANY ? h('div', { class: 'shape-corners', role: 'group', 'aria-label': 'Which corners' },
      h('button', { class: 'outline small' + (picked.length ? '' : ' on'), 'aria-pressed': String(!picked.length), onclick: pickAll }, 'All'),
      ring.pts.map((_, i) => h('button', {
        class: 'outline small' + (picked.includes(i) ? ' on' : ''), 'aria-pressed': String(picked.includes(i)), 'aria-label': `Corner ${i + 1}`,
        title: `Corner ${i + 1}: ${SAID[kindOf(t.corners[i])](t.corners[i])}. Shift-click picks more than one`, onclick: (e) => pickCorner(key, i, e.shiftKey),
      }, String(i + 1)))) : null,
    h('div', { class: 'fields' },
      selectField('Shape', kind, [...(kind === 'mixed' ? [['mixed', 'Different']] : []), ['sharp', 'Sharp'], ['fillet', 'Round (fillet)'], ['chamfer', 'Cut off (chamfer)']], choose),
      kind === 'sharp' || kind === 'mixed' ? null
        : numberField(kind === 'fillet' ? 'Radius' : 'Length', sizes.size === 1 ? [...sizes][0] : null, (v) => change(kind === 'fillet' ? { do: 'fillet', radius: v } : { do: 'chamfer', length: v }), { unit: 'mm', min: 0.001, placeholder: 'different' })),
    limited.length ? h('div', { class: 'shape-limited', role: 'status' }, limited.length === 1
      ? `Corner ${limited[0] + 1} gets a ${kindOf(t.corners[limited[0]]) === 'chamfer' ? 'length' : 'radius'} of ${mm(least)} mm: there is no room for more.`
      : `${limited.length} corners get a smaller ${word}, the smallest ${mm(least)} mm: there is no room for more.`) : null,
  ];
}

function sides(key, ring, t, { numberField, selectField }) {
  const n = ring.pts.length, i = pickedSide(key);
  const change = (what) => reshape(key, [{ ...what, side: i }]);
  const bent = t.sides.map((s, k) => [s, k]).filter(([s]) => s.angle);
  if (i === null && n > MANY && !bent.length) return [];
  const side = i === null ? null : t.sides[i];
  const named = (k) => `${k + 1}: corner ${k + 1} to ${((k + 1) % n) + 1}${t.sides[k].angle ? ', arc' : ''}`;
  return [
    h('div', { class: 'section-title shape-title' }, 'Sides', h('span', { class: 'count' }, bent.length ? `${bent.length} ${bent.length === 1 ? 'arc' : 'arcs'}` : 'straight')),
    h('div', { class: 'fields' },
      selectField('Side', i ?? '', [['', 'Choose one…'], ...(n <= MANY ? ring.pts.map((_, k) => k) : [...new Set([...bent.map(([, k]) => k), ...(i === null ? [] : [i])])]).map((k) => [k, named(k)])], (v) => (v === '' ? pickAll() : pickSide(key, +v))),
      side ? numberField('Arc', side.angle, (v) => change({ do: 'arc', angle: v }), { unit: '°' }) : null,
      side ? numberField('Radius', side.radius, (v) => change({ do: 'arc', radius: v }), { unit: 'mm', min: 0.001, placeholder: 'straight' }) : null),
    side ? note(side.angle ? `${mm(side.length)} mm long. An arc of 0° is a straight side; a minus bends it the other way.` : `${mm(side.length)} mm long. Give it an angle or a radius to make it an arc; 180° is a half circle.`) : null,
  ];
}

/** Corners and sides, for every shape but a round hole and a slot. */
export function shapeFields(key, fields) {
  const ring = ringAt(M.board(), key), t = told(ring);
  if (t.circle || t.slot) return [];
  return [...corners(key, ring, t, fields), ...sides(key, ring, t, fields)];
}

/** The corners of a cut-out that the milling tool cannot make as they are, and a way to change them. */
export function cutterHint(key, button) {
  const cutter = M.rules().cutter ?? M.USUAL_RULES.cutter;
  const found = (state.pcb.report?.issues || []).filter((i) => i.code === 'cutout-corner');
  const ring = ringAt(M.board(), key), t = told(ring);
  const least = Math.ceil(cutter * 500) / 1000;
  const sharp = t.circle || t.slot ? [] : t.corners.map((c, i) => [c, i]).filter(([c]) => c.most > 0 && c.cut?.chamfer == null && c.size < least - 5e-4).map(([, i]) => i);
  if (!sharp.length) return [];
  return [
    note(`The milling tool is ${mm(cutter)} mm wide, so an inner corner gets a radius of at least ${mm(least)} mm.`),
    found.length ? button(`Round to ${mm(least)} mm`, () => reshape(key, [{ do: 'fillet', corners: sharp, radius: least }])) : null,
  ];
}

export const SHAPE_TIPS = 'Drag a corner or an edge to move it. The round dots beside them round a corner and bend a side. Double-click an edge to add a corner, Alt-click a corner to remove it. Click a corner to change only that one.';

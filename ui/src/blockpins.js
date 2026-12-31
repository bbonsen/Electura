// Dragging a pin of a sub-sheet block along its edge. What hangs on the pin comes along: labels and
// flags move with it, and wires get a new route that keeps every connection they had and makes no
// new one. Where no such route exists, the pin does not go.

import * as G from './geom.js';
import { uid } from './store.js';

const at = (p, q) => Math.abs(p[0] - q[0]) < G.EPS && Math.abs(p[1] - q[1]) < G.EPS;
const wire = (a, b) => ({ x1: a[0], y1: a[1], x2: b[0], y2: b[1] });
const ends = (w) => [[w.x1, w.y1], [w.x2, w.y2]];
const upright = (pin) => pin.side !== 'top' && pin.side !== 'bottom';

/** How far into the block a pin can be taken hold of, and how far to each side. */
const DEPTH = 7, HALF = 4;

/** The block pin at a point of the sheet, as { block, pin }, or null. The last block is on top. */
export function pinAt(sheet, x, y) {
  for (const block of [...sheet.blocks].reverse()) {
    for (const pin of block.pins || []) {
      const [px, py] = G.blockPinPoint(block, pin);
      const [ix, iy] = { right: [-1, 0], top: [0, 1], bottom: [0, -1] }[pin.side] || [1, 0];
      const deep = (x - px) * ix + (y - py) * iy;
      const aside = Math.abs((x - px) * iy) + Math.abs((y - py) * ix);
      if (deep >= 0 && deep <= DEPTH && aside <= HALF) return { block, pin };
    }
  }
  return null;
}

/** Places along the edge for a pointer at (x, y), the nearest first. */
export function placesFor(block, pin, x, y, grid = 10) {
  const [want, length] = upright(pin) ? [y - block.y, block.h] : [x - block.x, block.w];
  const taken = new Set(block.pins.filter((p) => p !== pin && p.side === pin.side).map((p) => p.pos));
  const out = [];
  for (let pos = 10; pos <= length - 10 + G.EPS; pos += grid) if (!taken.has(pos)) out.push(pos);
  return out.sort((a, b) => Math.abs(a - want) - Math.abs(b - want));
}

/** Take hold of a pin. `points` are the connection points of the sheet: [{ x, y, kind }]. */
export function grabPin(sheet, block, pin, points) {
  const from = G.blockPinPoint(block, pin);
  const here = (p) => at([p.x, p.y], from);
  const wires = sheet.wires.map((w) => ({ ...w }));
  const hangs = (w) => ends(w).some((e) => at(e, from));
  const others = wires.filter((w) => !hangs(w));
  return {
    sheet, block, pin, from, start: pin.pos, wires,
    hanging: wires.filter(hangs),
    others,
    // A part right on the pin, or a wire that runs past it, has no wire of its own that could follow.
    held: points.filter((p) => p.kind === 'pin' && here(p)).length > 1 || touches(from, others),
    // Ends of wires are looked up in the wires, which change.
    points: points.filter((p) => p.kind !== 'end' && !here(p)).map((p) => ({ at: [p.x, p.y], pin: p.kind === 'pin' })),
    riders: [...sheet.labels, ...sheet.flags].filter(here),
    ids: new Map(),
  };
}

/** The routes to try for a wire from `a`, on the edge, to `b`, the best first. Each is a list of points. */
function routes(a, b, across, toPin) {
  const turn = ([x, y]) => (across ? [x, y] : [y, x]);
  const [p, q] = [turn(a), turn(b)];
  if (Math.abs(p[1] - q[1]) < G.EPS || Math.abs(p[0] - q[0]) < G.EPS) return [[a, b]];
  const corner = [[p, [q[0], p[1]], q]];
  const jogs = [];
  for (const step of [10, 5]) {
    const n = Math.ceil(Math.abs(q[0] - p[0]) / step - G.EPS);
    for (let i = 1; i < n; i++) {
      const x = p[0] + Math.sign(q[0] - p[0]) * step * i;
      jogs.push([p, [x, p[1]], [x, q[1]], q]);
    }
  }
  const middle = (p[0] + q[0]) / 2;
  jogs.sort((r, s) => Math.abs(r[1][0] - middle) - Math.abs(s[1][0] - middle));
  // A wire enters a pin straight; anything else it may meet at a corner.
  return (toPin ? [...jogs, ...corner] : [...corner, ...jogs]).map((r) => r.map(turn));
}

const pieces = (route) => route.slice(1).map((p, i) => wire(route[i], p)).filter((w) => !at(...ends(w)));
const touches = (p, list) => list.some((w) => G.onSegment(p[0], p[1], w));

/** Whether `next` connects just what the wires `old` did, apart from the end on the pin. */
function same(old, next, moved, start, rest, points) {
  const all = [...points.map((p) => p.at), ...rest.flatMap(ends)].filter((p) => !at(p, moved));
  if (all.some((p) => touches(p, old) !== touches(p, next))) return false;
  // The other way round: a corner of the new route in the middle of another wire.
  const before = rest.filter((w) => old.flatMap(ends).some((p) => !at(p, start) && G.onSegment(p[0], p[1], w)));
  return next.flatMap(ends).every((p) => at(p, moved) || rest.every((w) => before.includes(w) || !G.onSegment(p[0], p[1], w)));
}

/** Move the pin to `pos`. Changes nothing and returns false when the wiring would not stay the same. */
export function dragPin(grab, pos) {
  const { sheet, block, pin, from, points } = grab;
  const to = G.blockPinPoint(block, { ...pin, pos });
  const across = upright(pin);
  const put = (wires) => {
    pin.pos = pos;
    for (const r of grab.riders) [r.x, r.y] = to;
    sheet.wires = wires.map((w) => ({ ...w }));
    return true;
  };
  if (pos === grab.start) return put(grab.wires);
  // The pin itself may not leave what touches it, nor land on something else.
  if (grab.held || (points.some((p) => at(p.at, to)) || touches(to, grab.others))) return false;
  const done = [];
  let rest = [...grab.others];
  for (const w of grab.hanging) {
    const far = ends(w).find((e) => !at(e, from));
    const straight = Math.abs(across ? far[1] - from[1] : far[0] - from[0]) < G.EPS;
    const make = (list) => list.map((p, i) => ({ id: i ? extra(grab, w.id, i) : w.id, ...p, ...(w.bus ? { bus: true } : {}) }));
    const context = [...rest, ...done];
    // At a plain corner the wire behind it slides along, and no new corner is needed.
    const behind = context.filter((o) => touches(far, [o]));
    const next = behind[0];
    if (straight && behind.length === 1 && !points.some((p) => at(p.at, far)) && ends(next).some((e) => at(e, far)) && rest.includes(next)) {
      const end = ends(next).find((e) => !at(e, far));
      const slid = across ? [far[0], to[1]] : [to[0], far[1]];
      const alongEdge = Math.abs(across ? end[0] - far[0] : end[1] - far[1]) < G.EPS;
      const others = context.filter((o) => o !== next);
      const now = [...pieces([to, slid]), ...pieces([slid, end])];
      if (alongEdge && now.length && same([w, next], now, to, from, others, points)) {
        rest = rest.filter((o) => o !== next);
        done.push(...make(pieces([to, slid])));
        done.push(...pieces([slid, end]).map((p) => ({ ...next, ...p })));
        continue;
      }
    }
    const toPin = points.some((p) => p.pin && at(p.at, far));
    const list = straight ? routes(to, far, across, toPin) : [[to, far]];
    const route = list.find((r) => same([w], pieces(r), to, from, context, points));
    if (!route) return false;
    // A piece that lies on a wire that is there already adds nothing, unless its end is what joins
    // that wire to one that only crosses it there.
    const joins = (e, o) => context.some((x) => x !== o && touches(e, [x]) && !ends(x).some((z) => at(z, e)));
    done.push(...make(pieces(route).filter((p, i) => !i || !context.some((o) => ends(p).every((e) => touches(e, [o]) && !joins(e, o))))));
  }
  return put([...rest, ...done]);
}

/** An id for the i-th extra piece of a wire, the same one every time during a drag. */
function extra(grab, id, i) {
  const key = `${id}/${i}`;
  if (!grab.ids.has(key)) grab.ids.set(key, uid('w'));
  return grab.ids.get(key);
}

// Editing of the drawing shapes symbols and footprints share (line, rect, circle, arc, text) and of
// pads and pins: box, hit test, move, turn, mirror, handles. Plain functions without state.

import { padExtent, onPad, padPoint, toPad, fitPolygons, insidePolygon, tidy } from '../board/pads.js';

const deg = (r) => (r * 180) / Math.PI;
const norm = (a) => ((a % 360) + 360) % 360;
const polar = (g, a) => [g.cx + g.r * Math.cos((a * Math.PI) / 180), g.cy + g.r * Math.sin((a * Math.PI) / 180)];
const boxOf = (pts) => {
  const b = [Infinity, Infinity, -Infinity, -Infinity];
  for (const [x, y] of pts) { b[0] = Math.min(b[0], x); b[1] = Math.min(b[1], y); b[2] = Math.max(b[2], x); b[3] = Math.max(b[3], y); }
  return b;
};
export const joinBoxes = (boxes) => boxes.reduce((a, b) => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])], [Infinity, Infinity, -Infinity, -Infinity]);

function segDist(px, py, a, b) {
  const dx = b[0] - a[0], dy = b[1] - a[1], len = dx * dx + dy * dy;
  const t = len ? Math.max(0, Math.min(1, ((px - a[0]) * dx + (py - a[1]) * dy) / len)) : 0;
  return Math.hypot(px - a[0] - t * dx, py - a[1] - t * dy);
}

// ---- arcs ------------------------------------------------------------------------------------------

/** Whether angle `a` lies on the arc from a1 to a2 (clockwise on screen). */
const onArc = (g, a) => norm(a - g.a1) <= g.a2 - g.a1 + (g.a2 < g.a1 ? 360 : 0) + 1e-3 || norm(g.a1 - a) < 1e-3;

/** The arc from `a` to `b` through `m`, as { cx, cy, r, a1, a2 }; null when they are in line. */
export function arcThrough(a, b, m) {
  const d = 2 * (a[0] * (m[1] - b[1]) + m[0] * (b[1] - a[1]) + b[0] * (a[1] - m[1]));
  if (Math.abs(d) < 1e-9) return null;
  const sq = (p) => p[0] * p[0] + p[1] * p[1];
  const cx = (sq(a) * (m[1] - b[1]) + sq(m) * (b[1] - a[1]) + sq(b) * (a[1] - m[1])) / d;
  const cy = (sq(a) * (b[0] - m[0]) + sq(m) * (a[0] - b[0]) + sq(b) * (m[0] - a[0])) / d;
  const at = (p) => norm(deg(Math.atan2(p[1] - cy, p[0] - cx)));
  let [a1, a2] = [at(a), at(b)];
  if (norm(at(m) - a1) > norm(a2 - a1)) [a1, a2] = [a2, a1];
  if (a2 <= a1) a2 += 360;
  return { cx: tidy(cx), cy: tidy(cy), r: tidy(Math.hypot(a[0] - cx, a[1] - cy)), a1: tidy(a1), a2: tidy(a2) };
}
const arcEnd = (g) => (g.a2 < g.a1 ? g.a2 + 360 : g.a2);
const arcMid = (g) => (g.a1 + arcEnd(g)) / 2;

// ---- drawings --------------------------------------------------------------------------------------

export function graphicBox(g) {
  if (g.t === 'line') return boxOf(g.pts);
  if (g.t === 'rect') return boxOf([[g.x, g.y], [g.x + g.w, g.y + g.h]]);
  if (g.t === 'circle') return [g.cx - g.r, g.cy - g.r, g.cx + g.r, g.cy + g.r];
  if (g.t === 'arc') return boxOf([polar(g, g.a1), polar(g, g.a2), ...[0, 90, 180, 270].filter((a) => onArc(g, a)).map((a) => polar(g, a))]);
  if (g.t === 'text') {
    const size = g.size || 5, w = (g.text || '').length * size * 0.6;
    const x = g.anchor === 'start' ? g.x : g.anchor === 'end' ? g.x - w : g.x - w / 2;
    return [x, g.y - size / 2, x + w, g.y + size / 2];
  }
  return [0, 0, 0, 0];
}

/** Hit on the line of a shape; filled shapes are hit inside too. */
export function hitGraphic(g, x, y, slack) {
  const filled = g.fill && g.fill !== 'none';
  if (g.t === 'line') {
    const n = g.pts.length;
    for (let i = 0; i + 1 < n; i++) if (segDist(x, y, g.pts[i], g.pts[i + 1]) <= slack) return true;
    if (g.closed && n > 2 && segDist(x, y, g.pts[n - 1], g.pts[0]) <= slack) return true;
    return !!(filled && g.closed && insidePolygon(x, y, g.pts));
  }
  if (g.t === 'rect') {
    const inside = (m) => x >= g.x - m && x <= g.x + g.w + m && y >= g.y - m && y <= g.y + g.h + m;
    return inside(slack) && (filled || !(x > g.x + slack && x < g.x + g.w - slack && y > g.y + slack && y < g.y + g.h - slack));
  }
  if (g.t === 'circle') { const d = Math.hypot(x - g.cx, y - g.cy); return filled ? d <= g.r + slack : Math.abs(d - g.r) <= slack; }
  if (g.t === 'arc') return Math.abs(Math.hypot(x - g.cx, y - g.cy) - g.r) <= slack && onArc(g, deg(Math.atan2(y - g.cy, x - g.cx)));
  const b = graphicBox(g);
  return x >= b[0] - slack && x <= b[2] + slack && y >= b[1] - slack && y <= b[3] + slack;
}

export function moveGraphic(g, dx, dy) {
  if (g.t === 'line') g.pts = g.pts.map((p) => [tidy(p[0] + dx), tidy(p[1] + dy)]);
  else if (g.t === 'rect' || g.t === 'text') { g.x = tidy(g.x + dx); g.y = tidy(g.y + dy); }
  else { g.cx = tidy(g.cx + dx); g.cy = tidy(g.cy + dy); }
}

/** Apply a map of the plane that keeps rectangles upright: a quarter turn or a mirror. */
function mapGraphic(g, f, angle) {
  if (g.t === 'line') g.pts = g.pts.map((p) => f(p[0], p[1]).map(tidy));
  else if (g.t === 'rect') {
    const b = boxOf([f(g.x, g.y), f(g.x + g.w, g.y + g.h)]);
    Object.assign(g, { x: tidy(b[0]), y: tidy(b[1]), w: tidy(b[2] - b[0]), h: tidy(b[3] - b[1]) });
  } else if (g.t === 'text') [g.x, g.y] = f(g.x, g.y).map(tidy);
  else {
    [g.cx, g.cy] = f(g.cx, g.cy).map(tidy);
    if (g.t === 'arc') {
      const [a1, a2] = angle(g.a1, arcEnd(g));
      g.a1 = tidy(norm(a1));
      g.a2 = tidy(g.a1 + (a2 - a1));
    }
  }
}
export const turned = (cx, cy) => (x, y) => [cx - (y - cy), cy + (x - cx)];
export const mirrored = (cx) => (x, y) => [2 * cx - x, y];
export const rotateGraphic = (g, cx, cy) => mapGraphic(g, turned(cx, cy), (a, b) => [a + 90, b + 90]);
export const mirrorGraphic = (g, cx) => {
  mapGraphic(g, mirrored(cx), (a, b) => [180 - b, 180 - a]);
  if (g.t === 'text' && g.anchor !== 'middle') g.anchor = g.anchor === 'start' ? 'end' : 'start';
};

/** Points to drag: [{ id, x, y }]. `mid` ones insert a corner. */
export function graphicHandles(g) {
  if (g.t === 'line') {
    const n = g.pts.length;
    const out = g.pts.map((p, i) => ({ id: i, x: p[0], y: p[1] }));
    for (let i = 0; i < (g.closed ? n : n - 1); i++) {
      const q = g.pts[(i + 1) % n];
      out.push({ id: `mid${i}`, mid: true, x: (g.pts[i][0] + q[0]) / 2, y: (g.pts[i][1] + q[1]) / 2 });
    }
    return out;
  }
  if (g.t === 'rect') return [['nw', g.x, g.y], ['ne', g.x + g.w, g.y], ['se', g.x + g.w, g.y + g.h], ['sw', g.x, g.y + g.h]].map(([id, x, y]) => ({ id, x, y }));
  if (g.t === 'circle') return [{ id: 'r', x: g.cx + g.r, y: g.cy }];
  if (g.t === 'arc') return [['a', g.a1], ['b', g.a2], ['m', arcMid(g)]].map(([id, a]) => { const [x, y] = polar(g, a); return { id, x, y }; });
  return [];
}

/** Drag a handle to a point. Returns the handle's id afterwards (a new corner gets its own). */
export function dragGraphicHandle(g, id, x, y) {
  if (g.t === 'line') {
    if (String(id).startsWith('mid')) {
      id = +String(id).slice(3) + 1;
      g.pts.splice(id, 0, [x, y]);
    } else g.pts[id] = [tidy(x), tidy(y)];
  } else if (g.t === 'rect') {
    // The corner across stays; crossing it turns the drag around.
    const ox = id.includes('w') ? g.x + g.w : g.x, oy = id.includes('n') ? g.y + g.h : g.y;
    if (x === ox || y === oy) return id;
    Object.assign(g, { x: tidy(Math.min(x, ox)), y: tidy(Math.min(y, oy)), w: tidy(Math.abs(x - ox)), h: tidy(Math.abs(y - oy)) });
    id = (y < oy ? 'n' : 's') + (x < ox ? 'w' : 'e');
  } else if (g.t === 'circle') g.r = tidy(Math.hypot(x - g.cx, y - g.cy)) || g.r;
  else if (g.t === 'arc') {
    const at = { a: polar(g, g.a1), b: polar(g, g.a2), m: polar(g, arcMid(g)), [id]: [x, y] };
    const arc = arcThrough(at.a, at.b, at.m);
    if (arc) {
      // The ends may have swapped; keep dragging the one under the cursor.
      const swapped = Math.hypot(...minus(polar(arc, arc.a1), at.a)) > Math.hypot(...minus(polar(arc, arc.a1), at.b));
      Object.assign(g, arc);
      if (swapped && id !== 'm') id = id === 'a' ? 'b' : 'a';
    }
  }
  return id;
}
const minus = (a, b) => [a[0] - b[0], a[1] - b[1]];

// ---- pads -------------------------------------------------------------------------------------------

export const padBox = padExtent;
export const hitPad = onPad;
export function rotatePad(p, cx, cy) {
  [p.x, p.y] = turned(cx, cy)(p.x, p.y).map(tidy);
  p.rot = norm((p.rot || 0) + 90);
}
export function mirrorPad(p, cx) {
  p.x = tidy(2 * cx - p.x);
  p.rot = norm(-(p.rot || 0));
  if (p.polygons) p.polygons = p.polygons.map((o) => o.map((q) => [tidy(-q[0]), q[1]]));
}
export function padHandles(p) {
  if (p.shape !== 'polygon') return [];
  return (p.polygons || []).flatMap((o, k) => graphicHandles({ t: 'line', pts: o, closed: true }).map((hd) => {
    const [x, y] = padPoint(p, hd.x, hd.y);
    return { ...hd, id: `${k}/${hd.id}`, x, y };
  }));
}
export function dragPadHandle(p, id, x, y) {
  const [k, sub] = String(id).split('/');
  const g = { t: 'line', pts: p.polygons[k], closed: true };
  const to = dragGraphicHandle(g, sub.startsWith('mid') ? sub : +sub, ...toPad(p, x, y).map(tidy));
  p.polygons[k] = g.pts;
  fitPolygons(p);
  return `${k}/${to}`;
}

/** A free-form pad from an outline in footprint coordinates. */
export function polygonPad(number, pts) {
  const b = boxOf(pts);
  let at = [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2];
  // Tracks snap to the position, so it has to be on the copper: the middle, or else the spot
  // furthest from the edges.
  if (!insidePolygon(...at, pts)) {
    let best = 0;
    at = pts[0];
    for (let i = 1; i < 24; i++) {
      for (let j = 1; j < 24; j++) {
        const p = [b[0] + ((b[2] - b[0]) * i) / 24, b[1] + ((b[3] - b[1]) * j) / 24];
        const room = insidePolygon(...p, pts) ? Math.min(...pts.map((q, k) => segDist(...p, q, pts[(k + 1) % pts.length]))) : 0;
        if (room > best + 1e-9) { best = room; at = p; }
      }
    }
  }
  at = at.map((v) => Math.round(v * 100) / 100);
  if (!insidePolygon(...at, pts)) at = pts[0];
  const pad = { number, shape: 'polygon', kind: 'smd', x: at[0], y: at[1], w: 0, h: 0, rot: 0, polygons: [pts.map((p) => [tidy(p[0] - at[0]), tidy(p[1] - at[1])])] };
  fitPolygons(pad);
  return pad;
}

// ---- pins -------------------------------------------------------------------------------------------

const DIR = { right: [1, 0], down: [0, 1], left: [-1, 0], up: [0, -1] };
const TURN = { right: 'down', down: 'left', left: 'up', up: 'right' };
export const pinEnd = (p) => { const d = DIR[p.dir || 'right'], n = p.length ?? 10; return [p.x + d[0] * n, p.y + d[1] * n]; };
export const pinBox = (p) => boxOf([[p.x, p.y], pinEnd(p)]);
export const hitPin = (p, x, y, slack) => segDist(x, y, [p.x, p.y], pinEnd(p)) <= Math.max(slack, 1.5);
export const turnPin = (p) => { p.dir = TURN[p.dir || 'right']; };
export function rotatePin(p, cx, cy) { [p.x, p.y] = turned(cx, cy)(p.x, p.y).map(tidy); turnPin(p); }
export function mirrorPin(p, cx) {
  p.x = tidy(2 * cx - p.x);
  const d = p.dir || 'right';
  p.dir = d === 'left' ? 'right' : d === 'right' ? 'left' : d;
}

/** The number after `last`: 7 -> 8, A9 -> A10, '' -> 1. */
export function nextNumber(last, by = 1) {
  const m = /^(.*?)(\d+)$/.exec(last || '');
  return m ? m[1] + (parseInt(m[2], 10) + by) : last ? last + by : '1';
}
/** The first free number after those in use, following the last one. */
export function freeNumber(used) {
  const have = new Set(used);
  let n = nextNumber(used.filter(Boolean).at(-1) || '');
  while (have.has(n)) n = nextNumber(n);
  return n;
}

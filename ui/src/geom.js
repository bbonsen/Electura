// Geometry shared by the renderer and the editor tools.
// Schematic units: 1 unit = 10 mil. x right, y down. See crates/electura-core/src/model.rs.

export const GRID = 5;
export const EPS = 0.02;

export const snap = (v, g = GRID) => Math.round(v / g) * g;
export const key = (x, y) => `${Math.round(x * 20)},${Math.round(y * 20)}`;

const DIRS = ['right', 'down', 'left', 'up']; // clockwise on screen
export const DIR_VEC = { right: [1, 0], left: [-1, 0], up: [0, -1], down: [0, 1] };

/** Direction of a pin after the part's mirror and rotation. */
export function rotDir(dir, rot = 0, mirror = false) {
  let d = dir || 'right';
  if (mirror && (d === 'left' || d === 'right')) d = d === 'left' ? 'right' : 'left';
  const steps = (((rot % 360) + 360) % 360) / 90;
  return DIRS[(DIRS.indexOf(d) + steps) % 4];
}

/** Symbol coordinates -> sheet coordinates. Identical to Part::transform in the core. */
export function xf(part, x, y) {
  if (part.mirror) x = -x;
  const r = (((part.rot || 0) % 360) + 360) % 360;
  let rx = x, ry = y;
  if (r === 90) { rx = -y; ry = x; }
  else if (r === 180) { rx = -x; ry = -y; }
  else if (r === 270) { rx = y; ry = -x; }
  return [part.x + rx, part.y + ry];
}

export const inUnit = (item, unit) => !item.unit || item.unit === (unit || 1);

/** Pins of a placed part with their sheet positions and directions. */
export function partPins(part, sym) {
  if (!sym) return [];
  const out = [];
  for (const pin of sym.pins || []) {
    if (!inUnit(pin, part.unit)) continue;
    const [x, y] = xf(part, pin.x, pin.y);
    out.push({ pin, x, y, dir: rotDir(pin.dir, part.rot, part.mirror) });
  }
  return out;
}

function grow(b, x, y) {
  if (x < b.x1) b.x1 = x;
  if (y < b.y1) b.y1 = y;
  if (x > b.x2) b.x2 = x;
  if (y > b.y2) b.y2 = y;
}

function graphicsBox(sym, unit) {
  const b = { x1: Infinity, y1: Infinity, x2: -Infinity, y2: -Infinity };
  for (const g of sym.graphics || []) {
    if (!inUnit(g, unit)) continue;
    if (g.t === 'line') for (const [x, y] of g.pts) grow(b, x, y);
    else if (g.t === 'rect') { grow(b, g.x, g.y); grow(b, g.x + g.w, g.y + g.h); }
    else if (g.t === 'circle' || g.t === 'arc') { grow(b, g.cx - g.r, g.cy - g.r); grow(b, g.cx + g.r, g.cy + g.r); }
  }
  return b;
}

const boxCache = new WeakMap();

/** Local boxes of a symbol unit: `body` (graphics only) and `all` (graphics and pins). */
export function symBoxes(sym, unit = 1) {
  let per = boxCache.get(sym);
  if (!per) boxCache.set(sym, (per = {}));
  if (per[unit]) return per[unit];
  const body = graphicsBox(sym, unit);
  const all = { ...body };
  for (const p of sym.pins || []) {
    if (!inUnit(p, unit)) continue;
    grow(all, p.x, p.y);
    const [dx, dy] = DIR_VEC[p.dir || 'right'];
    grow(all, p.x + dx * (p.length ?? 10), p.y + dy * (p.length ?? 10));
  }
  if (!isFinite(all.x1)) Object.assign(all, { x1: -10, y1: -10, x2: 10, y2: 10 });
  if (!isFinite(body.x1)) Object.assign(body, all);
  return (per[unit] = { body, all });
}

/** Transform a local box by a part's placement. */
export function xfBox(part, b) {
  const [ax, ay] = xf(part, b.x1, b.y1);
  const [bx, by] = xf(part, b.x2, b.y2);
  return { x1: Math.min(ax, bx), y1: Math.min(ay, by), x2: Math.max(ax, bx), y2: Math.max(ay, by) };
}

export function partBox(part, sym) {
  if (!sym) return { x1: part.x - 10, y1: part.y - 10, x2: part.x + 10, y2: part.y + 10 };
  return xfBox(part, symBoxes(sym, part.unit).all);
}

export function onSegment(px, py, w, eps = EPS) {
  const dx = w.x2 - w.x1, dy = w.y2 - w.y1;
  const len2 = dx * dx + dy * dy;
  if (len2 < eps * eps) return Math.abs(px - w.x1) < eps && Math.abs(py - w.y1) < eps;
  const t = ((px - w.x1) * dx + (py - w.y1) * dy) / len2;
  const len = Math.sqrt(len2);
  if (t < -eps / len || t > 1 + eps / len) return false;
  return Math.abs((px - w.x1) * dy - (py - w.y1) * dx) / len < eps;
}

export function distToSegment(px, py, x1, y1, x2, y2) {
  const dx = x2 - x1, dy = y2 - y1;
  const len2 = dx * dx + dy * dy;
  let t = len2 ? ((px - x1) * dx + (py - y1) * dy) / len2 : 0;
  t = Math.max(0, Math.min(1, t));
  return Math.hypot(px - (x1 + t * dx), py - (y1 + t * dy));
}

/** Closest point on a wire to (px, py), snapped to the grid along the wire. */
export function closestOnWire(px, py, w) {
  if (Math.abs(w.x1 - w.x2) < EPS) {
    const y = Math.max(Math.min(w.y1, w.y2), Math.min(Math.max(w.y1, w.y2), snap(py)));
    return [w.x1, y];
  }
  if (Math.abs(w.y1 - w.y2) < EPS) {
    const x = Math.max(Math.min(w.x1, w.x2), Math.min(Math.max(w.x1, w.x2), snap(px)));
    return [x, w.y1];
  }
  const dx = w.x2 - w.x1, dy = w.y2 - w.y1;
  let t = ((px - w.x1) * dx + (py - w.y1) * dy) / (dx * dx + dy * dy);
  t = Math.max(0, Math.min(1, t));
  return [w.x1 + t * dx, w.y1 + t * dy];
}

export function blockPinPoint(b, pin) {
  switch (pin.side) {
    case 'right': return [b.x + b.w, b.y + pin.pos];
    case 'top': return [b.x + pin.pos, b.y];
    case 'bottom': return [b.x + pin.pos, b.y + b.h];
    default: return [b.x, b.y + pin.pos];
  }
}

export const boxOf = (x1, y1, x2, y2) => ({ x1: Math.min(x1, x2), y1: Math.min(y1, y2), x2: Math.max(x1, x2), y2: Math.max(y1, y2) });
export const boxesTouch = (a, b) => a.x1 <= b.x2 && a.x2 >= b.x1 && a.y1 <= b.y2 && a.y2 >= b.y1;
export const boxContains = (a, b) => b.x1 >= a.x1 && b.x2 <= a.x2 && b.y1 >= a.y1 && b.y2 <= a.y2;
export const inBox = (b, x, y, pad = 0) => x >= b.x1 - pad && x <= b.x2 + pad && y >= b.y1 - pad && y <= b.y2 + pad;

/** Bus name syntax, mirroring crates/electura-core/src/bus.rs closely enough for drawing. */
export const isBusName = (text) => /\[\s*-?\d+\s*\.\.\s*-?\d+\s*\]$/.test(text.trim()) || /\{.+\}$/.test(text.trim());

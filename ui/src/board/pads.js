// Geometry of a single pad: its extent, whether a point is on it, its paste openings. Plain
// functions without state, shared by the board and the footprint editor. They follow `impl Pad` in
// crates/electura-core/src/model.rs.

const rad = (deg) => ((deg || 0) * Math.PI) / 180;

/** Pad coordinates -> coordinates of the footprint (or the board, for a placed pad). */
export function padPoint(pad, x, y) {
  const s = Math.sin(rad(pad.rot)), c = Math.cos(rad(pad.rot));
  return [pad.x + x * c - y * s, pad.y + x * s + y * c];
}

/** The reverse of padPoint. */
export function toPad(pad, x, y) {
  const s = Math.sin(rad(pad.rot)), c = Math.cos(rad(pad.rot));
  const dx = x - pad.x, dy = y - pad.y;
  return [dx * c + dy * s, dy * c - dx * s];
}

/** Box around the copper: [x1, y1, x2, y2]. */
export function padExtent(pad) {
  if (pad.shape === 'polygon' && pad.polygons?.length) {
    const b = [Infinity, Infinity, -Infinity, -Infinity];
    for (const outline of pad.polygons) {
      for (const p of outline) {
        const [x, y] = padPoint(pad, p[0], p[1]);
        b[0] = Math.min(b[0], x); b[1] = Math.min(b[1], y); b[2] = Math.max(b[2], x); b[3] = Math.max(b[3], y);
      }
    }
    if (isFinite(b[0])) return b;
  }
  const s = Math.abs(Math.sin(rad(pad.rot))), c = Math.abs(Math.cos(rad(pad.rot)));
  const round = (pad.shape === 'round' || pad.shape === 'oval') && Math.abs(pad.w - pad.h) < 1e-9;
  const hx = round ? pad.w / 2 : (pad.w * c + pad.h * s) / 2;
  const hy = round ? pad.h / 2 : (pad.w * s + pad.h * c) / 2;
  return [pad.x - hx, pad.y - hy, pad.x + hx, pad.y + hy];
}

function distToSegment(px, py, a, b) {
  const dx = b[0] - a[0], dy = b[1] - a[1];
  const len = dx * dx + dy * dy;
  const t = len ? Math.max(0, Math.min(1, ((px - a[0]) * dx + (py - a[1]) * dy) / len)) : 0;
  return Math.hypot(px - a[0] - t * dx, py - a[1] - t * dy);
}

export function insidePolygon(x, y, poly) {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, yi] = poly[i], [xj, yj] = poly[j];
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

/** Whether a point lies on the pad, or within `slack` of it. */
export function onPad(pad, x, y, slack = 0) {
  const [lx, ly] = toPad(pad, x, y);
  if (pad.shape === 'polygon' && pad.polygons?.length) {
    return pad.polygons.some((o) => insidePolygon(lx, ly, o) || o.some((p, i) => distToSegment(lx, ly, p, o[(i + 1) % o.length]) <= slack));
  }
  const hw = pad.w / 2 + slack, hh = pad.h / 2 + slack;
  if (pad.shape === 'round' && Math.abs(pad.w - pad.h) < 1e-9) return lx * lx + ly * ly <= hw * hw;
  return Math.abs(lx) <= hw && Math.abs(ly) <= hh;
}

/** Solder paste openings [x, y, w, h] (centre and size) in the pad's own frame. */
export function pasteWindows(pad) {
  const { coverage = 1, cols = 1, rows = 1 } = pad.paste || {};
  if ((pad.kind || 'smd') !== 'smd' || pad.shape === 'polygon' || coverage <= 0) return [];
  const nx = Math.max(1, cols), ny = Math.max(1, rows);
  const cw = pad.w / nx, ch = pad.h / ny, scale = Math.sqrt(Math.min(1, coverage));
  const out = [];
  for (let r = 0; r < ny; r++) for (let c = 0; c < nx; c++) out.push([(c + 0.5) * cw - pad.w / 2, (r + 0.5) * ch - pad.h / 2, cw * scale, ch * scale]);
  return out;
}

/** Set the size of a polygon pad from its outlines. */
export function fitPolygons(pad) {
  const pts = (pad.polygons || []).flat();
  if (!pts.length) return;
  const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1]);
  pad.w = tidy(Math.max(...xs) - Math.min(...xs));
  pad.h = tidy(Math.max(...ys) - Math.min(...ys));
}

/** Round to 0.1 µm. */
export const tidy = (v) => Math.round(v * 10000) / 10000 || 0;

/** Line width of a footprint drawing in millimetres. */
export const lineWidth = (g) => g.width ?? (g.layer === 'silk' ? 0.12 : g.layer === 'fab' ? 0.1 : 0.05);

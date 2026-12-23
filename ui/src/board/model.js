// Board geometry on the UI side: where pads are, which net they carry, what the rules say.
// Mirrors crates/electura-core/src/board.rs: millimetres, y down, rotations clockwise on screen,
// bottom-side components mirrored left to right before rotation, copper layer 0 = top.

import { state } from '../store.js';

export const board = () => state.project.board || null;
export const footprintOf = (comp) => state.project.footprints?.[comp.footprint] || null;
export const bottomLayer = (b = board()) => Math.max(1, b?.stackup?.copper?.length || 2) - 1;

export function layerName(i, b = board()) {
  return b?.stackup?.copper?.[i]?.name || (i === 0 ? 'Top' : i === bottomLayer(b) ? 'Bottom' : `Inner ${i}`);
}

/** Footprint point -> board point for a placed component. */
export function compXf(c, x, y) {
  const sx = c.side === 'bottom' ? -x : x;
  const a = ((c.rot || 0) * Math.PI) / 180;
  const s = Math.sin(a), co = Math.cos(a);
  return [c.x + sx * co - y * s, c.y + sx * s + y * co];
}

export const compRot = (c, rot = 0) => (((c.side === 'bottom' ? -rot : rot) + (c.rot || 0)) % 360 + 360) % 360;

function grow(b, x, y) {
  if (x < b[0]) b[0] = x;
  if (y < b[1]) b[1] = y;
  if (x > b[2]) b[2] = x;
  if (y > b[3]) b[3] = y;
}

function graphicBox(g, b) {
  if (g.t === 'line') for (const p of g.pts || []) grow(b, p[0], p[1]);
  else if (g.t === 'rect') { grow(b, g.x, g.y); grow(b, g.x + g.w, g.y + g.h); }
  else if (g.t === 'circle' || g.t === 'arc') { grow(b, g.cx - g.r, g.cy - g.r); grow(b, g.cx + g.r, g.cy + g.r); }
}

const boxCache = new WeakMap();
/** Extent of a footprint in its own coordinates: its courtyard, else pads and body. */
export function footprintBox(fp) {
  if (!fp) return [-1, -1, 1, 1];
  let b = boxCache.get(fp);
  if (b) return b;
  b = [Infinity, Infinity, -Infinity, -Infinity];
  for (const g of fp.graphics || []) if (g.layer === 'courtyard') graphicBox(g, b);
  if (!isFinite(b[0])) {
    for (const p of fp.pads || []) {
      const half = Math.max(p.w, p.h) / 2;
      grow(b, p.x - half, p.y - half);
      grow(b, p.x + half, p.y + half);
    }
    for (const g of fp.graphics || []) if (g.layer === 'fab' || g.layer === 'silk') graphicBox(g, b);
  }
  if (!isFinite(b[0])) b = [-1, -1, 1, 1];
  boxCache.set(fp, b);
  return b;
}

/** Axis-aligned box of a placed component on the board. */
export function componentBox(c, fp = footprintOf(c)) {
  const f = footprintBox(fp);
  const b = [Infinity, Infinity, -Infinity, -Infinity];
  for (const [x, y] of [[f[0], f[1]], [f[2], f[1]], [f[2], f[3]], [f[0], f[3]]]) grow(b, ...compXf(c, x, y));
  return b;
}

// ---- nets ----------------------------------------------------------------------------------------

let netCache = { analysis: null, map: new Map(), values: new Map() };
function netData() {
  const a = state.analysis;
  if (netCache.analysis !== a) {
    const map = new Map();
    for (const net of a?.netlist?.nets || []) for (const n of net.nodes) map.set(n.ref + '|' + n.pin, net.name);
    const values = new Map((a?.netlist?.components || []).map((c) => [c.ref, c]));
    netCache = { analysis: a, map, values };
  }
  return netCache;
}

/** Net name of a pad, '' when the schematic leaves it unconnected. */
export const padNet = (ref, number) => netData().map.get(ref + '|' + number) || '';
/** The schematic's component for a reference: { ref, value, footprint, units, ... }. */
export const schematicComponent = (ref) => netData().values.get(ref) || null;
export const netNames = () => (state.analysis?.netlist?.nets || []).filter((n) => n.nodes.length > 0).map((n) => n.name);

/** The net a new zone gets unless told otherwise: ground when there is one. */
export function defaultZoneNet() {
  const names = netNames();
  return names.find((n) => /^(GND|AGND|DGND|VSS|0V)$/i.test(n)) || names[0] || '';
}

// ---- placed pads -------------------------------------------------------------------------------

let padCache = { rev: -1, analysis: null, pads: [] };
/** Every pad at its place: { ref, number, net, x, y, rot, w, h, shape, kind, drill, slot, radius, first, last, comp }. */
export function placedPads() {
  if (padCache.rev === state.rev && padCache.analysis === state.analysis) return padCache.pads;
  const b = board();
  const pads = [];
  if (b) {
    const bottom = bottomLayer(b);
    for (const comp of b.components) {
      const fp = footprintOf(comp);
      if (!fp) continue;
      const flipped = comp.side === 'bottom';
      for (const pad of fp.pads || []) {
        const [x, y] = compXf(comp, pad.x, pad.y);
        const onBottom = ((pad.side || 'top') === 'bottom') !== flipped;
        const smd = (pad.kind || 'smd') === 'smd';
        pads.push({
          ref: comp.ref, number: pad.number, net: padNet(comp.ref, pad.number), x, y, rot: compRot(comp, pad.rot || 0),
          w: pad.w, h: pad.h, shape: pad.shape || 'rect', kind: pad.kind || 'smd', drill: pad.drill, slot: pad.slot, radius: pad.radius,
          first: smd ? (onBottom ? bottom : 0) : 0, last: smd ? (onBottom ? bottom : 0) : bottom, comp,
        });
      }
    }
  }
  padCache = { rev: state.rev, analysis: state.analysis, pads };
  return pads;
}

/** Is the board point inside the pad's copper? */
export function hitPad(pad, x, y, slack = 0) {
  const a = (-pad.rot * Math.PI) / 180;
  const dx = x - pad.x, dy = y - pad.y;
  const lx = dx * Math.cos(a) - dy * Math.sin(a), ly = dx * Math.sin(a) + dy * Math.cos(a);
  const hw = pad.w / 2 + slack, hh = pad.h / 2 + slack;
  if (pad.shape === 'round' && Math.abs(pad.w - pad.h) < 1e-9) return lx * lx + ly * ly <= hw * hw;
  return Math.abs(lx) <= hw && Math.abs(ly) <= hh;
}

// ---- small geometry -----------------------------------------------------------------------------

export function distToSeg(px, py, x1, y1, x2, y2) {
  const dx = x2 - x1, dy = y2 - y1;
  const len = dx * dx + dy * dy;
  const t = len ? Math.max(0, Math.min(1, ((px - x1) * dx + (py - y1) * dy) / len)) : 0;
  return Math.hypot(px - (x1 + t * dx), py - (y1 + t * dy));
}

export function closestOnSeg(px, py, x1, y1, x2, y2) {
  const dx = x2 - x1, dy = y2 - y1;
  const len = dx * dx + dy * dy;
  const t = len ? Math.max(0, Math.min(1, ((px - x1) * dx + (py - y1) * dy) / len)) : 0;
  return [x1 + t * dx, y1 + t * dy];
}

export function pointInPolygon(x, y, poly) {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, yi] = poly[i], [xj, yj] = poly[j];
    if ((yi > y) !== (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

export const snapTo = (v, grid) => Math.round(v / grid) * grid;
/** Numbers as stored: micrometre precision, without float noise. */
export const tidy = (v) => Math.round(v * 1000) / 1000;

export function trackLength(t) {
  let len = 0;
  for (let i = 1; i < t.pts.length; i++) len += Math.hypot(t.pts[i][0] - t.pts[i - 1][0], t.pts[i][1] - t.pts[i - 1][1]);
  return len;
}

// ---- rules -----------------------------------------------------------------------------------------

export const DEFAULT_RULES = {
  clearance: 0.2, trackWidth: 0.25, minTrackWidth: 0.15, viaDiameter: 0.6, viaDrill: 0.3, minDrill: 0.3,
  minAnnularRing: 0.13, edgeClearance: 0.3, componentClearance: 0.25,
};

export const rules = () => ({ ...DEFAULT_RULES, ...(board()?.rules || {}) });

function wildcard(pattern, text) {
  const re = new RegExp('^' + pattern.split('*').map((s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('.*') + '$');
  return re.test(text);
}

/** { class, clearance, trackWidth } for a net: the board defaults, overridden by its net class. */
export function rulesFor(net) {
  const r = rules();
  for (const [name, cls] of Object.entries(r.classes || {})) {
    if ((cls.nets || []).some((p) => wildcard(p, net))) {
      return { class: name, clearance: cls.clearance ?? r.clearance, trackWidth: cls.trackWidth ?? r.trackWidth };
    }
  }
  return { class: '', clearance: r.clearance, trackWidth: r.trackWidth };
}

/** A fresh board with default stackup and rules, as the core creates it. */
export function blankBoard() {
  return {
    outline: [],
    stackup: { copper: [{ name: 'Top', thicknessUm: 35 }, { name: 'Bottom', thicknessUm: 35 }], thickness: 1.6 },
    rules: { ...DEFAULT_RULES },
    components: [], tracks: [], vias: [], zones: [],
  };
}

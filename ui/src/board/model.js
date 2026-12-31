// Board geometry on the UI side: where pads are, which net they carry, what the rules say.
// Mirrors crates/electura-core/src/board.rs: millimetres, y down, rotations clockwise on screen,
// bottom-side components mirrored left to right before rotation, copper layer 0 = top.

import { padExtent, onPad } from './pads.js';
import { state } from '../store.js';
import { useOf } from '../panels/fit.js';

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
      const e = padExtent(p);
      grow(b, e[0], e[1]);
      grow(b, e[2], e[3]);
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

/** Corners of the area a placed component occupies, turned with it. */
export function componentCorners(c, fp = footprintOf(c)) {
  const f = footprintBox(fp);
  return [[f[0], f[1]], [f[2], f[1]], [f[2], f[3]], [f[0], f[3]]].map((p) => compXf(c, p[0], p[1]));
}

/** Is a board point within the component, or up to `slack` beside it? */
export function onComponent(c, x, y, slack = 0) {
  const pts = componentCorners(c);
  return pointInPolygon(x, y, pts) || pts.some((p, i) => distToSeg(x, y, ...p, ...pts[(i + 1) % 4]) <= slack);
}

/** 'H3', 'H4', ...: the first reference with this prefix that neither the board nor the schematic has. */
export function freeReference(prefix) {
  const taken = new Set([...(board()?.components || []).map((c) => c.ref), ...netData().values.keys()]);
  let n = 1;
  while (taken.has(prefix + n)) n++;
  return prefix + n;
}

// ---- areas, text and lines -------------------------------------------------------------------------

/** The layers text and lines on the board can be on, as the layer list calls them. */
export const DRAWING_LAYERS = [['silk-top', 'Silkscreen top'], ['silk-bottom', 'Silkscreen bottom'], ['fab', 'Component outlines']];

/** The corner points of a board item that has them, the very array it is made of, or null. */
export function pointsOf({ kind, item }) {
  if (kind === 'cutout') return item;
  if (kind === 'track') return item.pts;
  if (kind === 'drawing') return item.t === 'line' ? item.pts : null;
  return item.outline || null;
}
/** Whether those points are a line with two ends rather than a closed shape. */
export const isOpen = ({ kind, item }) => kind === 'track' || (kind === 'drawing' && !item.closed);

/** Line width of a drawing, as the core has it: strokes of a text go with its size. */
export const drawingWidth = (d) => d.width ?? (d.t === 'text' ? tidy(d.size * 0.15) : d.layer.startsWith('silk') ? 0.12 : 0.1);

/** Width of one character of board text, in parts of its height; like the check in the core. */
const CHARACTER = 0.93;
/** Extent of a drawing [x1, y1, x2, y2]. */
export function drawingBox(d) {
  const b = [Infinity, Infinity, -Infinity, -Infinity];
  if (d.t === 'text') {
    const w = [...d.text].length * CHARACTER * d.size;
    // On the back a text runs the other way.
    const from = { start: 0, end: 1 }[d.anchor] ?? 0.5;
    const left = d.x - w * (d.layer === 'silk-bottom' ? 1 - from : from);
    return [left, d.y - d.size / 2, left + w, d.y + d.size / 2];
  }
  graphicBox(d, b);
  const r = drawingWidth(d) / 2;
  return [b[0] - r, b[1] - r, b[2] + r, b[3] + r];
}

export function onDrawing(d, x, y, slack = 0) {
  const reach = drawingWidth(d) / 2 + slack;
  const b = drawingBox(d);
  if (x < b[0] - slack || y < b[1] - slack || x > b[2] + slack || y > b[3] + slack) return false;
  if (d.t === 'line') {
    const n = d.pts.length;
    if (d.closed && d.fill === 'solid' && pointInPolygon(x, y, d.pts)) return true;
    return d.pts.some((p, i) => (i + 1 < n || d.closed) && distToSeg(x, y, ...p, ...d.pts[(i + 1) % n]) <= reach);
  }
  if ((d.t === 'circle' || d.t === 'arc') && d.fill !== 'solid') return Math.abs(Math.hypot(x - d.cx, y - d.cy) - d.r) <= reach;
  return true;
}

/** Put a drawing where `from` (a copy of it) is, moved by (dx, dy). */
export function moveDrawing(d, from, dx, dy) {
  if (d.t === 'line') d.pts = from.pts.map((p) => [tidy(p[0] + dx), tidy(p[1] + dy)]);
  else for (const [kx, ky] of [['x', 'y'], ['cx', 'cy']]) if (from[kx] != null) { d[kx] = tidy(from[kx] + dx); d[ky] = tidy(from[ky] + dy); }
}

/** The outline of a slot from `a` to `b` that a cutter of this diameter mills. */
export function slotOutline(a, b, diameter) {
  const angle = Math.atan2(b[1] - a[1], b[0] - a[0]);
  const STEPS = 12;
  const half = (c, from) => Array.from({ length: STEPS + 1 }, (_, i) => {
    const t = from + (Math.PI * i) / STEPS;
    return [tidy(c[0] + (Math.cos(t) * diameter) / 2), tidy(c[1] + (Math.sin(t) * diameter) / 2)];
  });
  return [...half(b, angle - Math.PI / 2), ...half(a, angle + Math.PI / 2)];
}

export const keepoutOn = (k, layer) => !k.layers?.length || k.layers.includes(layer);

/** What a zone got when the board was last checked: { areas, ... }, or null. */
export const pouredCopper = (zone) => state.pcb.report?.copper?.find((c) => c.zone === zone.id) || null;

/** Area of poured copper in square millimetres. */
export function copperArea(poured) {
  const ring = (r) => Math.abs(r.reduce((s, p, i) => { const q = r[(i + 1) % r.length]; return s + p[0] * q[1] - q[0] * p[1]; }, 0)) / 2;
  return poured.areas.reduce((s, a) => s + ring(a.outline) - (a.holes || []).reduce((t, o) => t + ring(o), 0), 0);
}

/** The zone whose copper is at a point of a layer, or null. */
export function copperAt(x, y, layer) {
  for (const z of board()?.zones || []) {
    if (z.layer !== layer || !pointInPolygon(x, y, z.outline)) continue;
    if (pouredCopper(z)?.areas.some((a) => pointInPolygon(x, y, a.outline) && !(a.holes || []).some((o) => pointInPolygon(x, y, o)))) return z;
  }
  return null;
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
/** Whether a component on the board stays without its part, in the configuration in view. */
export const isUnfitted = (comp) => !comp.free && (comp.source ? useOf(comp.source) !== 'fitted' : !!schematicComponent(comp.ref)?.dnp);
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
          polygons: flipped ? pad.polygons?.map((o) => o.map((p) => [-p[0], p[1]])) : pad.polygons,
          first: smd ? (onBottom ? bottom : 0) : 0, last: smd ? (onBottom ? bottom : 0) : bottom, comp,
        });
      }
    }
  }
  padCache = { rev: state.rev, analysis: state.analysis, pads };
  return pads;
}

/** Is the board point inside the pad's copper? */
export const hitPad = onPad;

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
/** What holds for the rules a board need not have. */
export const USUAL_RULES = { holeClearance: 0.25, silkClearance: 0 };
/** How pads are joined to a zone that does not say it itself: pour::THERMAL in the core. */
export const THERMAL = { gap: 0.5, bridge: 0.5 };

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

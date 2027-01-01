// Canvas renderer for the board and for footprint previews.

import { state, findBoard } from '../store.js';
import { drawOverlays } from '../shell.js';
import { FONT } from '../render.js';
import * as M from './model.js';
import { MANY, isRing, ringAt, pointsOfRing, outlineOf, cutoutsOf, handles, pickedCorners, pickedSide, told } from './shape.js';
import { lineWidth, pasteWindows } from './pads.js';
import { traceTrack } from './route/arcs.js';
import { teardropPaths } from './route/round.js';

/** Colours from the CSS custom properties `--pcb-*`. */
export const colors = {};
const KEYS = [
  'bg', 'board', 'edge', 'grid', 'top', 'bottom', 'inner1', 'inner2', 'pad', 'hole', 'via', 'silk-top', 'silk-bottom',
  'fab', 'courtyard', 'keepout', 'ratsnest', 'select', 'highlight', 'text', 'error', 'warn', 'locked',
];
export function readBoardTheme() {
  const cs = getComputedStyle(document.documentElement);
  for (const k of KEYS) colors[k] = cs.getPropertyValue('--pcb-' + k).trim();
}

export function layerColor(i, b = M.board()) {
  const bottom = M.bottomLayer(b);
  if (i === 0) return colors.top;
  if (i === bottom) return colors.bottom;
  return i % 2 ? colors.inner1 : colors.inner2;
}

const hidden = (key) => state.pcb.hidden.has(key);
const copperHidden = (first, last) => {
  for (let i = first; i <= last; i++) if (!hidden('cu' + i)) return false;
  return true;
};

// ---- primitives ----------------------------------------------------------------------------------

export function padPath(ctx, pad, growBy = 0) {
  const w = pad.w + growBy * 2, h = pad.h + growBy * 2;
  ctx.beginPath();
  if (pad.shape === 'polygon' && pad.polygons?.length) {
    for (const o of pad.polygons) {
      // All outlines one way round, so that overlapping ones join instead of cancelling out.
      const area = o.reduce((sum, p, i) => sum + p[0] * o[(i + 1) % o.length][1] - o[(i + 1) % o.length][0] * p[1], 0);
      (area < 0 ? [...o].reverse() : o).forEach((p, i) => (i ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1])));
      ctx.closePath();
    }
    return;
  }
  if (pad.shape === 'round' || pad.shape === 'oval') {
    const r = Math.min(w, h) / 2;
    ctx.roundRect(-w / 2, -h / 2, w, h, r);
  } else if (pad.shape === 'roundrect') {
    ctx.roundRect(-w / 2, -h / 2, w, h, Math.min(w, h) * Math.min(0.5, Math.max(0, pad.radius ?? 0.25)) + growBy);
  } else {
    ctx.rect(-w / 2, -h / 2, w, h);
  }
}

export function drawPadShape(ctx, pad, fill, growBy = 0) {
  ctx.save();
  ctx.translate(pad.x, pad.y);
  ctx.rotate(((pad.rot || 0) * Math.PI) / 180);
  padPath(ctx, pad, growBy);
  ctx.fillStyle = fill;
  ctx.fill();
  ctx.restore();
}

export function drawHole(ctx, pad) {
  if (!pad.drill) return;
  ctx.save();
  ctx.translate(pad.x, pad.y);
  ctx.rotate(((pad.rot || 0) * Math.PI) / 180);
  ctx.beginPath();
  // A slot runs along the pad's longer side.
  if (pad.slot && pad.slot > pad.drill) {
    if (pad.h > pad.w) ctx.roundRect(-pad.drill / 2, -pad.slot / 2, pad.drill, pad.slot, pad.drill / 2);
    else ctx.roundRect(-pad.slot / 2, -pad.drill / 2, pad.slot, pad.drill, pad.drill / 2);
  }
  else ctx.arc(0, 0, pad.drill / 2, 0, Math.PI * 2);
  ctx.fillStyle = colors.hole;
  ctx.fill();
  ctx.restore();
}

export function strokeGraphic(ctx, g) {
  ctx.beginPath();
  if (g.t === 'line') {
    (g.pts || []).forEach((p, i) => (i ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1])));
    if (g.closed) ctx.closePath();
  } else if (g.t === 'rect') ctx.rect(g.x, g.y, g.w, g.h);
  else if (g.t === 'circle') ctx.arc(g.cx, g.cy, g.r, 0, Math.PI * 2);
  else if (g.t === 'arc') ctx.arc(g.cx, g.cy, g.r, (g.a1 * Math.PI) / 180, (g.a2 * Math.PI) / 180);
  else return;
  if (g.fill === 'solid') { ctx.fillStyle = ctx.strokeStyle; ctx.fill(); }
  ctx.stroke();
}

/**
 * Footprint drawings of one layer ('silk', 'fab', 'courtyard', 'edge') in the footprint's own
 * frame, with their own line widths but never thinner than `min`.
 */
export function drawGraphics(ctx, fp, layer, color, min) {
  ctx.strokeStyle = color;
  ctx.lineJoin = 'round';
  ctx.lineCap = 'round';
  for (const g of fp.graphics || []) {
    if (g.layer !== layer) continue;
    ctx.lineWidth = Math.max(lineWidth(g), min);
    strokeGraphic(ctx, g);
  }
}

function withComponent(ctx, c, fn) {
  ctx.save();
  ctx.translate(c.x, c.y);
  ctx.rotate(((c.rot || 0) * Math.PI) / 180);
  if (c.side === 'bottom') ctx.scale(-1, 1);
  fn();
  ctx.restore();
}

function text(ctx, str, x, y, size, color, align = 'center') {
  ctx.font = `500 ${size}px ${FONT}`;
  ctx.fillStyle = color;
  ctx.textAlign = align;
  ctx.textBaseline = 'middle';
  ctx.fillText(str, x, y);
}

function polygon(ctx, pts) {
  ctx.beginPath();
  pts.forEach((p, i) => (i ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1])));
  ctx.closePath();
}

/** The poured copper of a zone as one path; computed once per pour. */
const pourPaths = new WeakMap();
function pourPath(poured) {
  let path = pourPaths.get(poured);
  if (!path) {
    path = new Path2D();
    for (const area of poured.areas) {
      for (const ring of [area.outline, ...(area.holes || [])]) {
        ring.forEach((p, i) => (i ? path.lineTo(p[0], p[1]) : path.moveTo(p[0], p[1])));
        path.closePath();
      }
    }
    pourPaths.set(poured, path);
  }
  return path;
}

/** Slanted lines `step` apart over an area, to mark it without covering it. */
function hatch(ctx, pts, step) {
  const b = [Infinity, Infinity, -Infinity, -Infinity];
  for (const p of pts) { b[0] = Math.min(b[0], p[0]); b[1] = Math.min(b[1], p[1]); b[2] = Math.max(b[2], p[0]); b[3] = Math.max(b[3], p[1]); }
  const high = b[3] - b[1];
  step = Math.max(step, (b[2] - b[0] + high) / 400);
  ctx.save();
  polygon(ctx, pts);
  ctx.clip();
  ctx.beginPath();
  for (let x = Math.floor((b[0] - high) / step) * step; x < b[2]; x += step) { ctx.moveTo(x, b[3]); ctx.lineTo(x + high, b[1]); }
  ctx.stroke();
  ctx.restore();
}

/** Text or a line on the board itself. */
function drawDrawing(ctx, d, color, min) {
  ctx.strokeStyle = color;
  ctx.fillStyle = color;
  ctx.lineJoin = 'round';
  ctx.lineCap = 'round';
  if (d.t !== 'text') {
    ctx.lineWidth = Math.max(M.drawingWidth(d), min);
    return strokeGraphic(ctx, d);
  }
  // Letter by letter at the pace of the stroke font that is printed, capitals `size` high.
  const box = M.drawingBox(d);
  const back = d.layer === 'silk-bottom';
  const letters = [...d.text];
  const pace = (box[2] - box[0]) / Math.max(1, letters.length);
  ctx.save();
  ctx.translate(back ? box[2] : box[0], d.y + d.size / 2);
  if (back) ctx.scale(-1, 1);
  ctx.font = `600 ${d.size * 1.38}px ${FONT}`;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'alphabetic';
  letters.forEach((c, i) => ctx.fillText(c, (i + 0.5) * pace, 0));
  ctx.restore();
}

function trackPath(ctx, pts) {
  ctx.beginPath();
  pts.forEach((p, i) => (i ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1])));
}

/** What can be dragged of the selected outline or cut-out, and the corners the panel is about. */
function drawHandles(ctx, key, ring, px) {
  const corners = pickedCorners(key), side = pickedSide(key);
  if (side !== null) {
    trackPath(ctx, told(ring).sides[side].points);
    ctx.save();
    ctx.strokeStyle = colors.highlight;
    ctx.lineWidth = 3 * px;
    ctx.stroke();
    ctx.restore();
  }
  ctx.save();
  ctx.lineWidth = 1.5 * px;
  const list = handles(ring, px);
  for (const h of list) {
    // The number the panel has for the corner, on the other side of it than the dot.
    if (h.type === 'cut' && ring.pts.length <= MANY) {
      const p = ring.pts[h.index], far = Math.hypot(h.x - p[0], h.y - p[1]) || 1;
      text(ctx, String(h.index + 1), p[0] - ((h.x - p[0]) / far) * 14 * px, p[1] - ((h.y - p[1]) / far) * 14 * px, 11 * px, corners.includes(h.index) ? colors.highlight : colors.text);
    }
    const lit = h.type === 'corner' && corners.includes(h.index);
    ctx.beginPath();
    if (h.type === 'cut' || h.type === 'bend') {
      ctx.arc(h.x, h.y, 3.5 * px, 0, Math.PI * 2);
      ctx.fillStyle = colors.bg;
      ctx.fill();
      ctx.stroke();
    } else {
      const r = (lit ? 5 : 3.5) * px;
      ctx.fillStyle = lit ? colors.highlight : colors.select;
      ctx.fillRect(h.x - r, h.y - r, 2 * r, 2 * r);
    }
  }
  ctx.restore();
}

// ---- the board -----------------------------------------------------------------------------------

/**
 * Paint the board. `overlay` = { tracks, vias, band, ghost, cursor, says } from the editor: the tracks
 * and vias as they would be while something is routed, the selection rectangle, a shape being drawn, the
 * snapped cursor, a size beside the pointer { x, y, text }.
 */
export function renderBoard(canvas, overlay = {}) {
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth, h = canvas.clientHeight;
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  const ctx = canvas.getContext('2d');
  const v = state.pcb.view;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.fillStyle = colors.bg;
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.setTransform(dpr * v.k, 0, 0, dpr * v.k, -v.x * v.k * dpr, -v.y * v.k * dpr);
  const px = 1 / v.k;
  const b = M.board();
  const x1 = v.x, y1 = v.y, x2 = v.x + w / v.k, y2 = v.y + h / v.k;

  // Board substrate first, so the grid sits on top of it.
  if (b?.outline?.length >= 3) {
    polygon(ctx, outlineOf(b));
    ctx.fillStyle = colors.board;
    ctx.fill();
    ctx.fillStyle = colors.bg;
    for (const cut of cutoutsOf(b)) { polygon(ctx, cut); ctx.fill(); }
  }

  // Grid: millimetre dots, heavier every 5 mm, thinned out when zoomed far away.
  let step = 1;
  while (step * v.k < 9) step *= 5;
  ctx.fillStyle = colors.grid;
  const dot = Math.max(px, 0.02);
  for (let gx = Math.floor(x1 / step) * step; gx <= x2; gx += step) {
    for (let gy = Math.floor(y1 / step) * step; gy <= y2; gy += step) {
      const major = Math.round(gx / step) % 5 === 0 && Math.round(gy / step) % 5 === 0;
      const s = major ? dot * 2.2 : dot;
      ctx.fillRect(gx - s / 2, gy - s / 2, s, s);
    }
  }
  if (!b) return;

  const pads = M.placedPads();
  const tracks = overlay.tracks || b.tracks || [], vias = overlay.vias || b.vias || [];
  const active = state.pcb.layer;
  const bottom = M.bottomLayer(b);
  const hi = state.pcb.highlightNet;
  const layers = [];
  for (let i = bottom; i >= 0; i--) if (i !== active && !hidden('cu' + i)) layers.push(i);
  if (!hidden('cu' + active)) layers.push(active);

  // Zones: a dashed outline, and a tint until the copper in it is known.
  const showPour = !hidden('pour');
  for (const z of b.zones || []) {
    if (hidden('cu' + z.layer) || (z.outline || []).length < 3) continue;
    polygon(ctx, z.outline);
    if (showPour && !M.pouredCopper(z)) {
      ctx.globalAlpha = 0.16;
      ctx.fillStyle = layerColor(z.layer, b);
      ctx.fill();
    }
    ctx.globalAlpha = 0.9;
    ctx.setLineDash([6 * px, 4 * px]);
    ctx.strokeStyle = layerColor(z.layer, b);
    ctx.lineWidth = 1.2 * px;
    ctx.stroke();
    ctx.setLineDash([]);
    ctx.globalAlpha = 1;
  }

  // Bottom silkscreen lies under everything else.
  const drawings = (layer) => {
    for (const d of b.drawings || []) if (d.layer === layer && !hidden(layer)) drawDrawing(ctx, d, colors[layer], px);
  };
  const silk = (side) => {
    if (hidden('silk-' + side)) return;
    drawings('silk-' + side);
    for (const c of b.components) {
      if ((c.side || 'top') !== side) continue;
      const fp = M.footprintOf(c);
      if (fp) withComponent(ctx, c, () => drawGraphics(ctx, fp, 'silk', colors['silk-' + side], px));
    }
  };
  silk('bottom');

  // Copper, layer by layer, the active one last and at full strength.
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  const drops = teardropPaths(tracks);
  for (const layer of layers) {
    const color = layerColor(layer, b);
    for (const z of showPour ? b.zones || [] : []) {
      const poured = z.layer === layer && M.pouredCopper(z);
      if (!poured) continue;
      // Paler than tracks and pads, so that these stay to be seen in it.
      ctx.globalAlpha = layer === active ? 0.42 : 0.2;
      ctx.fillStyle = hi && z.net === hi ? colors.highlight : color;
      ctx.fill(pourPath(poured), 'evenodd');
    }
    ctx.globalAlpha = layer === active ? 1 : 0.5;
    for (const t of tracks) {
      if (t.layer !== layer || t.pts.length < 2) continue;
      traceTrack(ctx, t);
      ctx.strokeStyle = color;
      ctx.lineWidth = t.width;
      ctx.stroke();
    }
    ctx.fillStyle = color;
    for (const d of drops?.get(layer) || []) ctx.fill(d.path);
    for (const p of pads) {
      if (p.kind !== 'smd' || p.first !== layer) continue;
      drawPadShape(ctx, p, color);
    }
  }
  ctx.globalAlpha = 1;

  // Through-hole pads and vias reach every layer.
  for (const p of pads) {
    if (p.kind === 'smd' || copperHidden(p.first, p.last)) continue;
    if (p.kind === 'through') drawPadShape(ctx, p, colors.pad);
    drawHole(ctx, p);
  }
  for (const via of vias) {
    if (copperHidden(Math.min(via.from, via.to), Math.max(via.from, via.to))) continue;
    ctx.beginPath();
    ctx.arc(via.x, via.y, via.diameter / 2, 0, Math.PI * 2);
    ctx.fillStyle = colors.via;
    ctx.fill();
    ctx.beginPath();
    ctx.arc(via.x, via.y, via.drill / 2, 0, Math.PI * 2);
    ctx.fillStyle = colors.hole;
    ctx.fill();
  }

  // The highlighted net, brightened.
  if (hi) {
    ctx.globalAlpha = 0.85;
    for (const t of tracks) {
      if (t.net !== hi || hidden('cu' + t.layer)) continue;
      traceTrack(ctx, t);
      ctx.strokeStyle = colors.highlight;
      ctx.lineWidth = t.width;
      ctx.stroke();
    }
    ctx.fillStyle = colors.highlight;
    for (const [layer, list] of drops || []) if (!hidden('cu' + layer)) for (const d of list) if (d.net === hi) ctx.fill(d.path);
    for (const p of pads) if (p.net === hi && p.kind !== 'npth' && !copperHidden(p.first, p.last)) drawPadShape(ctx, p, colors.highlight);
    for (const via of vias) {
      if (via.net !== hi) continue;
      ctx.beginPath();
      ctx.arc(via.x, via.y, via.diameter / 2, 0, Math.PI * 2);
      ctx.arc(via.x, via.y, via.drill / 2, 0, Math.PI * 2, true);
      ctx.fillStyle = colors.highlight;
      ctx.fill();
    }
    ctx.globalAlpha = 1;
  }

  // Areas to keep free.
  if (!hidden('keepouts')) {
    ctx.strokeStyle = colors.keepout;
    for (const k of b.keepouts || []) {
      if (!layers.some((l) => M.keepoutOn(k, l))) continue;
      ctx.globalAlpha = M.keepoutOn(k, active) ? 0.75 : 0.35;
      ctx.lineWidth = px;
      hatch(ctx, k.outline, 9 * px);
      polygon(ctx, k.outline);
      ctx.lineWidth = 1.5 * px;
      ctx.stroke();
    }
    ctx.globalAlpha = 1;
  }

  // What features have to show: over the copper, under the names and the connections still to make.
  drawOverlays('board', ctx, { ...v, px, width: w, height: h, layer: active, layerVisible: (i) => !hidden('cu' + i), colors });

  // Component drawings and names.
  silk('top');
  for (const layer of ['fab', 'courtyard']) {
    if (hidden(layer)) continue;
    for (const c of b.components) {
      const fp = M.footprintOf(c);
      if (fp) withComponent(ctx, c, () => drawGraphics(ctx, fp, layer, colors[layer], px));
    }
    drawings(layer);
  }
  for (const c of b.components) {
    const fp = M.footprintOf(c);
    const side = c.side || 'top';
    if (!fp) {
      // A component whose footprint is missing still needs to be seen and moved.
      ctx.strokeStyle = colors.error;
      ctx.lineWidth = Math.max(0.1, px);
      ctx.setLineDash([4 * px, 3 * px]);
      ctx.strokeRect(c.x - 1.5, c.y - 1.5, 3, 3);
      ctx.setLineDash([]);
    }
    const box = M.componentBox(c, fp);
    // The name sits above the component at a fixed size on screen, clear of its own pads.
    if (!hidden('silk-' + side) && (box[2] - box[0]) * v.k >= 12) {
      ctx.globalAlpha = side === 'bottom' ? 0.6 : 0.9;
      text(ctx, c.ref, (box[0] + box[2]) / 2, box[1] - 7 * px, 10.5 * px, colors.text);
      ctx.globalAlpha = 1;
    }
    if (M.isUnfitted(c)) {
      // The same cross as on the sheet: the place is there, the component is not.
      const q = M.componentCorners(c, fp);
      ctx.globalAlpha = side === 'bottom' ? 0.6 : 1;
      ctx.beginPath();
      for (const [a, z] of [[0, 2], [1, 3]]) { ctx.moveTo(...q[a]); ctx.lineTo(...q[z]); }
      // An edge in the colour of the background keeps it apart from copper of the same colour.
      for (const [color, width] of [[colors.bg, 4.2], [colors.error, 1.6]]) {
        ctx.strokeStyle = color;
        ctx.lineWidth = width * px;
        ctx.stroke();
      }
      ctx.globalAlpha = 1;
    }
    if (c.locked) {
      // A pin in the corner marks a component that is fixed in place.
      ctx.beginPath();
      ctx.arc(box[2], box[1], 3.2 * px, 0, Math.PI * 2);
      ctx.fillStyle = colors.locked;
      ctx.fill();
      ctx.beginPath();
      ctx.arc(box[2], box[1], 1.2 * px, 0, Math.PI * 2);
      ctx.fillStyle = colors.bg;
      ctx.fill();
    }
  }

  // Pad numbers and net names once there is room for them.
  if (v.k > 22) {
    for (const p of pads) {
      if (p.kind === 'npth' || copperHidden(p.first, p.last)) continue;
      const room = Math.min(p.w, p.h);
      const size = Math.min(room * 0.62, 0.7);
      if (size * v.k < 6) continue;
      const netShown = p.net && Math.max(p.w, p.h) * v.k > 60 && size * v.k > 7;
      text(ctx, p.number, p.x, p.y - (netShown ? size * 0.55 : 0), size, colors.bg);
      if (netShown) text(ctx, p.net.length > 9 ? p.net.slice(0, 8) + '…' : p.net, p.x, p.y + size * 0.6, size * 0.62, colors.bg);
    }
  }

  // Board edge on top of the copper.
  if (b.outline?.length >= 3) {
    polygon(ctx, outlineOf(b));
    ctx.strokeStyle = colors.edge;
    ctx.lineWidth = Math.max(0.12, 1.5 * px);
    ctx.stroke();
    for (const cut of cutoutsOf(b)) { polygon(ctx, cut); ctx.stroke(); }
  }

  // Ratsnest: what still has to be connected.
  const rats = state.pcb.report?.ratsnest?.airwires || [];
  if (!hidden('ratsnest') && rats.length) {
    ctx.lineWidth = Math.max(px, 0.03);
    for (const a of rats) {
      ctx.strokeStyle = hi && a.net === hi ? colors.highlight : colors.ratsnest;
      ctx.globalAlpha = hi && a.net !== hi ? 0.35 : 1;
      ctx.beginPath();
      ctx.moveTo(a.from[0], a.from[1]);
      ctx.lineTo(a.to[0], a.to[1]);
      ctx.stroke();
    }
    ctx.globalAlpha = 1;
  }

  // Selection.
  const sel = state.pcb.selection;
  ctx.strokeStyle = colors.select;
  ctx.lineWidth = Math.max(1.5 * px, 0.04);
  for (const key of sel) {
    if (isRing(key)) {
      const ring = ringAt(b, key);
      if (ring.pts.length < 2) continue;
      polygon(ctx, pointsOfRing(ring));
      ctx.stroke();
      if (sel.size === 1) drawHandles(ctx, key, ring, px);
      continue;
    }
    const id = key.slice(2);
    if (key.startsWith('c:')) {
      const c = b.components.find((x) => x.ref === id);
      if (!c) continue;
      // Turned with the component, a little outside its courtyard.
      withComponent(ctx, c, () => {
        const f = M.footprintBox(M.footprintOf(c));
        ctx.strokeRect(f[0] - 2 * px, f[1] - 2 * px, f[2] - f[0] + 4 * px, f[3] - f[1] + 4 * px);
      });
    } else if (key.startsWith('t:')) {
      const t = tracks.find((x) => x.id === id);
      if (!t) continue;
      traceTrack(ctx, t);
      ctx.save();
      ctx.lineWidth = t.width + 4 * px;
      ctx.globalAlpha = 0.45;
      ctx.stroke();
      ctx.restore();
    } else if (key.startsWith('v:')) {
      const via = vias.find((x) => x.id === id);
      if (!via) continue;
      ctx.beginPath();
      ctx.arc(via.x, via.y, via.diameter / 2 + 2 * px, 0, Math.PI * 2);
      ctx.stroke();
    } else {
      const hit = findBoard(key);
      if (!hit) continue;
      const pts = M.pointsOf(hit);
      if (!pts) {
        const box = M.drawingBox(hit.item);
        ctx.strokeRect(box[0] - 2 * px, box[1] - 2 * px, box[2] - box[0] + 4 * px, box[3] - box[1] + 4 * px);
        continue;
      }
      if (M.isOpen(hit)) trackPath(ctx, pts); else polygon(ctx, pts);
      ctx.stroke();
      ctx.fillStyle = colors.select;
      for (const p of pts) ctx.fillRect(p[0] - 3 * px, p[1] - 3 * px, 6 * px, 6 * px);
    }
  }

  // Findings of the design rule check.
  for (const issue of state.pcb.report?.issues || []) {
    if (issue.x == null || issue.code === 'unrouted') continue;
    ctx.beginPath();
    ctx.arc(issue.x, issue.y, Math.max(7 * px, 0.25), 0, Math.PI * 2);
    ctx.strokeStyle = issue.severity === 'error' ? colors.error : colors.warn;
    ctx.lineWidth = 1.6 * px;
    ctx.stroke();
  }

  // What the active tool is drawing.
  if (overlay.place) {
    // A component that hangs on the pointer until it is put down.
    const { comp, fp } = overlay.place;
    ctx.globalAlpha = 0.75;
    withComponent(ctx, comp, () => {
      for (const pad of fp.pads || []) {
        const p = { ...pad, rot: pad.rot || 0, shape: pad.shape || 'rect' };
        if (p.kind !== 'npth') drawPadShape(ctx, p, p.kind === 'through' ? colors.pad : layerColor(comp.side === 'bottom' ? bottom : 0, b));
        drawHole(ctx, p);
      }
      drawGraphics(ctx, fp, 'silk', colors['silk-' + comp.side], px);
      drawGraphics(ctx, fp, 'courtyard', colors.courtyard, px);
    });
    ctx.globalAlpha = 1;
  }
  if (overlay.drawing) {
    ctx.globalAlpha = 0.7;
    drawDrawing(ctx, overlay.drawing, colors[overlay.drawing.layer], px);
    ctx.globalAlpha = 1;
  }
  if (overlay.ghost?.length) {
    ctx.beginPath();
    overlay.ghost.forEach((p, i) => (i ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1])));
    if (overlay.ghostClosed) ctx.closePath();
    ctx.strokeStyle = colors.select;
    ctx.lineWidth = 1.5 * px;
    ctx.setLineDash([5 * px, 4 * px]);
    ctx.stroke();
    ctx.setLineDash([]);
  }
  if (overlay.says) {
    const { x, y, text: says } = overlay.says;
    const size = 12 * px;
    ctx.font = `500 ${size}px ${FONT}`;
    const wide = ctx.measureText(says).width;
    ctx.fillStyle = colors.bg;
    ctx.globalAlpha = 0.85;
    ctx.fillRect(x + 12 * px, y - 26 * px, wide + 10 * px, 18 * px);
    ctx.globalAlpha = 1;
    text(ctx, says, x + 17 * px, y - 17 * px, size, colors.text, 'left');
  }
  if (overlay.band) {
    const r = overlay.band;
    ctx.fillStyle = colors.select;
    ctx.globalAlpha = 0.08;
    ctx.fillRect(r.x1, r.y1, r.x2 - r.x1, r.y2 - r.y1);
    ctx.globalAlpha = 1;
    ctx.lineWidth = px;
    ctx.strokeStyle = colors.select;
    ctx.strokeRect(r.x1, r.y1, r.x2 - r.x1, r.y2 - r.y1);
  }
  if (overlay.cursor) {
    const c = overlay.cursor;
    ctx.strokeStyle = colors.select;
    ctx.lineWidth = px;
    ctx.beginPath();
    if (c.snapped) ctx.arc(c.x, c.y, 5 * px, 0, Math.PI * 2);
    else { ctx.moveTo(c.x - 5 * px, c.y); ctx.lineTo(c.x + 5 * px, c.y); ctx.moveTo(c.x, c.y - 5 * px); ctx.lineTo(c.x, c.y + 5 * px); }
    ctx.stroke();
  }
}

// ---- footprint preview -----------------------------------------------------------------------------

/** Draw one footprint, fitted to a small canvas. */
export function renderFootprintPreview(canvas, fp) {
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth || 240, h = canvas.clientHeight || 160;
  canvas.width = Math.round(w * dpr);
  canvas.height = Math.round(h * dpr);
  const ctx = canvas.getContext('2d');
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.fillStyle = colors.bg;
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  if (!fp) return;
  const box = M.footprintBox(fp);
  const bw = Math.max(1, box[2] - box[0]), bh = Math.max(1, box[3] - box[1]);
  const k = Math.min((w - 24) / bw, (h - 24) / bh, 60);
  ctx.setTransform(dpr * k, 0, 0, dpr * k, (w / 2 - ((box[0] + box[2]) / 2) * k) * dpr, (h / 2 - ((box[1] + box[3]) / 2) * k) * dpr);
  const px = 1 / k;
  drawGraphics(ctx, fp, 'courtyard', colors.courtyard, px);
  drawGraphics(ctx, fp, 'fab', colors.fab, px);
  for (const pad of fp.pads || []) {
    const p = { ...pad, rot: pad.rot || 0, shape: pad.shape || 'rect', kind: pad.kind || 'smd' };
    if (p.kind !== 'npth') drawPadShape(ctx, p, p.kind === 'through' ? colors.pad : (p.side === 'bottom' ? colors.bottom : colors.top));
    drawHole(ctx, p);
  }
  drawGraphics(ctx, fp, 'silk', colors['silk-top'], px);
  for (const pad of fp.pads || []) {
    const size = Math.min(pad.w, pad.h) * 0.6;
    if (size * k >= 7 && pad.number) text(ctx, pad.number, pad.x, pad.y, Math.min(size, 0.9), colors.bg);
  }
}

/** The solder paste openings of a pad, for the footprint editor. */
export function drawPaste(ctx, pad, color) {
  const { coverage = 1, cols = 1, rows = 1 } = pad.paste || {};
  if (coverage > 0 && (pad.shape === 'polygon' || (coverage >= 1 && cols * rows <= 1))) return drawPadShape(ctx, pad, color);
  ctx.save();
  ctx.translate(pad.x, pad.y);
  ctx.rotate(((pad.rot || 0) * Math.PI) / 180);
  ctx.beginPath();
  for (const [x, y, w, h] of pasteWindows(pad)) ctx.rect(x - w / 2, y - h / 2, w, h);
  ctx.fillStyle = color;
  ctx.fill();
  ctx.restore();
}

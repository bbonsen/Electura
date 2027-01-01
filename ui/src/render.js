// Canvas renderer for schematic sheets and symbol previews.

import { state, emit, currentSheet, symbolOf, refOf, unitSuffix, pathKey, sheetById } from './store.js';
import * as G from './geom.js';
import { sourceOf, useOf } from './panels/fit.js';
import { drawDrawings, drawingBox, drawNote } from './drawings.js';

/** Colours, read from the CSS custom properties `--sch-*` so themes live in style.css. */
export const theme = {};
const THEME_KEYS = [
  'bg', 'grid', 'wire', 'bus', 'outline', 'body', 'pin', 'pin-text', 'ref', 'value', 'label', 'global', 'port',
  'block', 'block-fill', 'select', 'net', 'error', 'warn', 'junction', 'note', 'power',
];
export function readTheme() {
  const cs = getComputedStyle(document.documentElement);
  for (const k of THEME_KEYS) theme[k] = cs.getPropertyValue('--sch-' + k).trim();
}

export const FONT = '"Inter", system-ui, -apple-system, "Segoe UI", sans-serif';
const SIZE = { pinName: 4.2, pinNumber: 3.2, ref: 4.8, label: 4.6, block: 5 };

const measureCtx = document.createElement('canvas').getContext('2d');
const widthCache = new Map();
/** Width of `text` at font size `size` (schematic units). */
export function textWidth(text, size, weight = 400) {
  const id = `${weight}|${size}|${text}`;
  let w = widthCache.get(id);
  if (w === undefined) {
    measureCtx.font = `${weight} ${size * 10}px ${FONT}`;
    w = measureCtx.measureText(text).width / 10;
    if (widthCache.size > 5000) widthCache.clear();
    widthCache.set(id, w);
  }
  return w;
}

const font = (ctx, size, weight = 400) => { ctx.font = `${weight} ${size}px ${FONT}`; };
const cleanName = (s) => (s || '').replace(/[~_^]\{([^}]*)\}/g, '$1');

// ---------------------------------------------------------------------------------------------
// Symbols

function fillFor(ctx, fill, colors) {
  if (fill === 'body') { ctx.fillStyle = colors.body; ctx.fill(); }
  else if (fill === 'solid') { ctx.fillStyle = colors.outline; ctx.fill(); }
}

/**
 * Draw a symbol at a part's placement. `colors` = { outline, body, pin, pinText }.
 * `detail` false skips pin names and numbers (zoomed far out).
 */
export function drawSymbol(ctx, sym, part, colors, detail = true) {
  const unit = part.unit || 1;
  const px = 1 / ctx.getTransform().a * (window.devicePixelRatio || 1);
  ctx.save();
  ctx.translate(part.x, part.y);
  ctx.rotate(((part.rot || 0) * Math.PI) / 180);
  if (part.mirror) ctx.scale(-1, 1);
  ctx.lineJoin = 'round';
  ctx.lineCap = 'round';
  ctx.strokeStyle = colors.outline;
  ctx.lineWidth = Math.max(0.9, px);
  const texts = [];
  for (const g of sym.graphics || []) {
    if (!G.inUnit(g, unit)) continue;
    ctx.beginPath();
    switch (g.t) {
      case 'line':
        g.pts.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
        if (g.closed) ctx.closePath();
        fillFor(ctx, g.fill, colors);
        ctx.stroke();
        break;
      case 'rect':
        ctx.rect(g.x, g.y, g.w, g.h);
        fillFor(ctx, g.fill, colors);
        ctx.stroke();
        break;
      case 'circle':
        ctx.arc(g.cx, g.cy, g.r, 0, Math.PI * 2);
        fillFor(ctx, g.fill, colors);
        ctx.stroke();
        break;
      case 'arc':
        ctx.arc(g.cx, g.cy, g.r, (g.a1 * Math.PI) / 180, (g.a2 * Math.PI) / 180);
        ctx.stroke();
        break;
      case 'text':
        texts.push(g);
        break;
    }
  }
  ctx.strokeStyle = colors.pin;
  ctx.lineWidth = Math.max(0.7, px);
  for (const pin of sym.pins || []) {
    if (!G.inUnit(pin, unit) || pin.hidden) continue;
    const [dx, dy] = G.DIR_VEC[pin.dir || 'right'];
    const len = pin.length ?? 10;
    const ex = pin.x + dx * len, ey = pin.y + dy * len;
    ctx.beginPath();
    ctx.moveTo(pin.x, pin.y);
    if (pin.inverted && len > 4) {
      ctx.lineTo(ex - dx * 4, ey - dy * 4);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(ex - dx * 2, ey - dy * 2, 2, 0, Math.PI * 2);
    } else {
      ctx.lineTo(ex, ey);
    }
    ctx.stroke();
    if (pin.clock) {
      ctx.beginPath();
      ctx.moveTo(ex - dy * 2.5, ey + dx * 2.5);
      ctx.lineTo(ex + dx * 4, ey + dy * 4);
      ctx.lineTo(ex + dy * 2.5, ey - dx * 2.5);
      ctx.stroke();
    }
  }
  ctx.restore();

  // Text is drawn upright in sheet coordinates.
  ctx.fillStyle = colors.outline;
  for (const g of texts) {
    const [x, y] = G.xf(part, g.x, g.y);
    font(ctx, g.size || 5);
    ctx.textAlign = g.anchor === 'start' ? 'left' : g.anchor === 'end' ? 'right' : 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(g.text, x, y);
  }
  if (!detail) return;
  for (const pin of sym.pins || []) {
    if (!G.inUnit(pin, unit) || pin.hidden) continue;
    const [dx, dy] = G.DIR_VEC[pin.dir || 'right'];
    const len = pin.length ?? 10;
    const dir = G.rotDir(pin.dir, part.rot, part.mirror);
    const vertical = dir === 'up' || dir === 'down';
    const name = cleanName(pin.name);
    if (!sym.hidePinNames && name && name !== '~') {
      const off = len + 2.5 + (pin.clock ? 3 : 0);
      const [x, y] = G.xf(part, pin.x + dx * off, pin.y + dy * off);
      font(ctx, SIZE.pinName);
      ctx.fillStyle = colors.pinText;
      ctx.textBaseline = 'middle';
      if (vertical) {
        ctx.save();
        ctx.translate(x, y);
        ctx.rotate(-Math.PI / 2);
        ctx.textAlign = dir === 'down' ? 'right' : 'left';
        ctx.fillText(name, 0, 0);
        ctx.restore();
      } else {
        ctx.textAlign = dir === 'right' ? 'left' : 'right';
        ctx.fillText(name, x, y);
      }
    }
    if (!sym.hidePinNumbers && pin.number) {
      const [x, y] = G.xf(part, pin.x + dx * len * 0.5, pin.y + dy * len * 0.5);
      font(ctx, SIZE.pinNumber);
      ctx.fillStyle = colors.pin;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'bottom';
      if (vertical) {
        ctx.save();
        ctx.translate(x - 0.8, y);
        ctx.rotate(-Math.PI / 2);
        ctx.fillText(pin.number, 0, 0);
        ctx.restore();
      } else {
        ctx.fillText(pin.number, x, y - 0.6);
      }
    }
  }
}

/** Where the reference and value of a part go: [{ text, x, y, align, baseline, kind }]. */
export function partTexts(part, sym, ref) {
  const box = G.xfBox(part, G.symBoxes(sym, part.unit).body);
  const sides = { left: false, right: false, top: false, bottom: false };
  for (const { dir } of G.partPins(part, sym)) {
    sides[{ right: 'left', left: 'right', down: 'top', up: 'bottom' }[dir]] = true;
  }
  const cx = (box.x1 + box.x2) / 2, cy = (box.y1 + box.y2) / 2;
  const value = part.value || '';
  // Supply symbols and flags have no number to show, only what they stand for.
  if (sym.power || ref.startsWith('#')) {
    const t = { text: value || sym.name, kind: 'power', align: 'center', baseline: 'middle', x: cx, y: cy };
    if (sides.top) { t.y = box.y2 + 4; }
    else if (sides.bottom) { t.y = box.y1 - 4; }
    else if (sides.left) { t.x = box.x2 + 2; t.align = 'left'; }
    else { t.x = box.x1 - 2; t.align = 'right'; }
    return [t];
  }
  const lines = [{ text: ref, kind: 'ref' }];
  if (value && value !== ref) lines.push({ text: value, kind: 'value' });
  const two = lines.length > 1;
  if (!sides.top && !sides.bottom) {
    Object.assign(lines[0], { x: cx, y: box.y1 - 2, align: 'center', baseline: 'bottom' });
    if (two) Object.assign(lines[1], { x: cx, y: box.y2 + 2, align: 'center', baseline: 'top' });
  } else if (!sides.right || !sides.left) {
    const right = !sides.right;
    const x = right ? box.x2 + 3 : box.x1 - 3;
    const align = right ? 'left' : 'right';
    Object.assign(lines[0], { x, y: two ? cy - 3 : cy, align, baseline: 'middle' });
    if (two) Object.assign(lines[1], { x, y: cy + 3, align, baseline: 'middle' });
  } else {
    // Pins all round: tuck the text above the top-left corner, clear of the pins.
    const x = box.x1 - 2;
    Object.assign(lines[0], { x, y: box.y1 - (two ? 8 : 2), align: 'right', baseline: 'bottom' });
    if (two) Object.assign(lines[1], { x, y: box.y1 - 2, align: 'right', baseline: 'bottom' });
  }
  return lines;
}

function drawPart(ctx, part, colors, detail, ghost = false) {
  const sym = symbolOf(part);
  if (!sym) {
    ctx.strokeStyle = theme.error;
    ctx.setLineDash([2, 2]);
    ctx.strokeRect(part.x - 10, part.y - 10, 20, 20);
    ctx.setLineDash([]);
    font(ctx, 4);
    ctx.fillStyle = theme.error;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText('?', part.x, part.y);
    return;
  }
  drawSymbol(ctx, sym, part, colors, detail);
  const ref = ghost ? part.ref : refOf(part);
  for (const t of partTexts(part, sym, ref + unitSuffix(sym, part.unit))) {
    font(ctx, SIZE.ref, t.kind === 'ref' ? 600 : 400);
    ctx.fillStyle = t.kind === 'ref' ? colors.ref : t.kind === 'power' ? colors.power : colors.value;
    ctx.textAlign = t.align;
    ctx.textBaseline = t.baseline;
    ctx.fillText(t.text, t.x, t.y);
  }
  // A part that is only being placed or proposed has its own mark and no place in the project yet.
  if (ghost ? part.dnp : useOf(sourceOf(part)) !== 'fitted') {
    const b = G.partBox(part, sym);
    ctx.strokeStyle = theme.error;
    ctx.lineWidth = 0.8;
    ctx.beginPath();
    ctx.moveTo(b.x1, b.y1); ctx.lineTo(b.x2, b.y2);
    ctx.moveTo(b.x2, b.y1); ctx.lineTo(b.x1, b.y2);
    ctx.stroke();
  }
}

// ---------------------------------------------------------------------------------------------
// Labels

const LABEL_H = 3.6;

/** Length along its direction and sheet-space box of a label. */
export function labelBox(l) {
  const w = textWidth(l.text || ' ', SIZE.label, 500);
  const len = l.kind === 'local' ? w + 3 : w + 9;
  const h = l.kind === 'local' ? 6.5 : LABEL_H;
  const r = (((l.rot || 0) % 360) + 360) % 360;
  // Local label text sits above (horizontal) or left of (vertical) its anchor.
  if (l.kind === 'local') {
    if (r === 0) return { x1: l.x, y1: l.y - h, x2: l.x + len, y2: l.y + 1 };
    if (r === 180) return { x1: l.x - len, y1: l.y - h, x2: l.x, y2: l.y + 1 };
    if (r === 90) return { x1: l.x - h, y1: l.y, x2: l.x + 1, y2: l.y + len };
    return { x1: l.x - h, y1: l.y - len, x2: l.x + 1, y2: l.y };
  }
  if (r === 0) return { x1: l.x, y1: l.y - h, x2: l.x + len, y2: l.y + h };
  if (r === 180) return { x1: l.x - len, y1: l.y - h, x2: l.x, y2: l.y + h };
  if (r === 90) return { x1: l.x - h, y1: l.y, x2: l.x + h, y2: l.y + len };
  return { x1: l.x - h, y1: l.y - len, x2: l.x + h, y2: l.y };
}

export function drawLabel(ctx, l, color) {
  const text = l.text || '';
  const r = (((l.rot || 0) % 360) + 360) % 360;
  font(ctx, SIZE.label, 500);
  ctx.fillStyle = color;
  ctx.strokeStyle = color;
  ctx.lineWidth = 0.7;
  if (l.kind === 'local') {
    ctx.textBaseline = 'bottom';
    if (r === 0 || r === 180) {
      ctx.textAlign = r === 0 ? 'left' : 'right';
      ctx.fillText(text, l.x + (r === 0 ? 1.5 : -1.5), l.y - 1);
    } else {
      ctx.save();
      ctx.translate(l.x - 1, l.y + (r === 90 ? 1.5 : -1.5));
      ctx.rotate(-Math.PI / 2);
      ctx.textAlign = r === 90 ? 'right' : 'left';
      ctx.fillText(text, 0, 0);
      ctx.restore();
    }
    ctx.beginPath();
    ctx.arc(l.x, l.y, 0.9, 0, Math.PI * 2);
    ctx.fill();
    return;
  }
  const w = textWidth(text || ' ', SIZE.label, 500);
  const L = w + 9, h = LABEL_H, t = 3.2;
  ctx.save();
  ctx.translate(l.x, l.y);
  ctx.rotate((r * Math.PI) / 180);
  ctx.beginPath();
  const dir = l.kind === 'global' ? 'bidir' : l.dir || 'passive';
  const nearTip = dir === 'in' || dir === 'bidir';
  const farTip = dir === 'out' || dir === 'bidir';
  if (nearTip) { ctx.moveTo(0, 0); ctx.lineTo(t, -h); } else { ctx.moveTo(0, -h); }
  if (farTip) { ctx.lineTo(L - t, -h); ctx.lineTo(L, 0); ctx.lineTo(L - t, h); } else { ctx.lineTo(L, -h); ctx.lineTo(L, h); }
  if (nearTip) { ctx.lineTo(t, h); } else { ctx.lineTo(0, h); }
  ctx.closePath();
  ctx.globalAlpha *= 0.12;
  ctx.fill();
  ctx.globalAlpha /= 0.12;
  ctx.stroke();
  ctx.translate(L / 2, 0);
  if (r === 180 || r === 90) ctx.rotate(Math.PI); // keep text readable
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(text, 0, 0.3);
  ctx.restore();
}

// ---------------------------------------------------------------------------------------------
// Blocks

function roundRect(ctx, x, y, w, h, r) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

function drawBlock(ctx, b, color, detail) {
  const child = sheetById(b.sheet);
  roundRect(ctx, b.x, b.y, b.w, b.h, 2.5);
  ctx.fillStyle = theme['block-fill'];
  ctx.fill();
  ctx.strokeStyle = color;
  ctx.lineWidth = 1;
  ctx.stroke();
  font(ctx, SIZE.block, 600);
  ctx.fillStyle = color;
  ctx.textAlign = 'left';
  ctx.textBaseline = 'bottom';
  ctx.fillText(b.name, b.x, b.y - 2);
  if (child && child.name !== b.name) {
    font(ctx, 3.8);
    ctx.globalAlpha *= 0.7;
    ctx.textBaseline = 'top';
    ctx.fillText(child.name, b.x, b.y + b.h + 2);
    ctx.globalAlpha /= 0.7;
  }
  if (!child) {
    font(ctx, 4);
    ctx.fillStyle = theme.error;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText('missing sheet', b.x + b.w / 2, b.y + b.h / 2);
    return;
  }
  const dirs = new Map();
  for (const l of child.labels) if (l.kind === 'port') dirs.set(l.text.trim(), l.dir || 'passive');
  for (const pin of b.pins || []) {
    const [x, y] = G.blockPinPoint(b, pin);
    const inward = { left: [1, 0], right: [-1, 0], top: [0, 1], bottom: [0, -1] }[pin.side || 'left'];
    const [ix, iy] = inward;
    const dir = dirs.get(pin.name) || 'passive';
    const bus = G.isBusName(pin.name);
    // Direction marker just inside the edge: points inward for inputs, outward for outputs.
    ctx.fillStyle = color;
    ctx.beginPath();
    const a = bus ? 2.4 : 1.8;
    if (dir === 'in' || dir === 'out') {
      const s = dir === 'in' ? 1 : -1;
      const bx = x + ix * (dir === 'in' ? 0.5 : 3.5), by = y + iy * (dir === 'in' ? 0.5 : 3.5);
      ctx.moveTo(bx - iy * a, by + ix * a);
      ctx.lineTo(bx + ix * 3 * s, by + iy * 3 * s);
      ctx.lineTo(bx + iy * a, by - ix * a);
    } else if (dir === 'bidir') {
      ctx.moveTo(x + ix * 0.5, y + iy * 0.5);
      ctx.lineTo(x + ix * 2.2 - iy * a, y + iy * 2.2 + ix * a);
      ctx.lineTo(x + ix * 3.9, y + iy * 3.9);
      ctx.lineTo(x + ix * 2.2 + iy * a, y + iy * 2.2 - ix * a);
    } else {
      ctx.rect(x + ix * 1.8 - 1.2, y + iy * 1.8 - 1.2, 2.4, 2.4);
    }
    ctx.closePath();
    ctx.fill();
    if (!detail) continue;
    font(ctx, SIZE.pinName, bus ? 600 : 400);
    ctx.textBaseline = 'middle';
    const tx = x + ix * 6, ty = y + iy * 6;
    if (pin.side === 'top' || pin.side === 'bottom') {
      ctx.save();
      ctx.translate(tx, ty);
      ctx.rotate(-Math.PI / 2);
      ctx.textAlign = pin.side === 'top' ? 'right' : 'left';
      ctx.fillText(pin.name, 0, 0);
      ctx.restore();
    } else {
      ctx.textAlign = pin.side === 'right' ? 'right' : 'left';
      ctx.fillText(pin.name, tx, ty);
    }
  }
}

// ---------------------------------------------------------------------------------------------
// Junction dots

let junctionCache = { rev: -1, sheet: null, dots: [] };

/** Points where three or more connections meet, so a dot makes the joint explicit. */
export function junctions(sheet) {
  if (junctionCache.rev === state.rev && junctionCache.sheet === sheet.id) return junctionCache.dots;
  const dots = [];
  for (const bus of [false, true]) {
    const wires = sheet.wires.filter((w) => !!w.bus === bus);
    const pts = new Map();
    const add = (x, y, n) => {
      const k = G.key(x, y);
      const p = pts.get(k);
      if (p) p.n += n; else pts.set(k, { x, y, n, bus });
    };
    for (const w of wires) { add(w.x1, w.y1, 1); add(w.x2, w.y2, 1); }
    if (!bus) {
      for (const part of sheet.parts) for (const p of G.partPins(part, symbolOf(part))) add(p.x, p.y, 1);
      for (const b of sheet.blocks) for (const pin of b.pins || []) add(...G.blockPinPoint(b, pin), 1);
    }
    for (const p of pts.values()) {
      for (const w of wires) {
        const atEnd = (Math.abs(p.x - w.x1) < G.EPS && Math.abs(p.y - w.y1) < G.EPS) || (Math.abs(p.x - w.x2) < G.EPS && Math.abs(p.y - w.y2) < G.EPS);
        if (!atEnd && G.onSegment(p.x, p.y, w)) p.n += 2;
      }
      if (p.n >= 3) dots.push(p);
    }
  }
  junctionCache = { rev: state.rev, sheet: sheet.id, dots };
  return dots;
}

// ---------------------------------------------------------------------------------------------
// The sheet

function partColors(selected, alpha = false) {
  const c = selected ? theme.select : null;
  return {
    outline: c || theme.outline,
    body: alpha ? 'transparent' : theme.body,
    pin: c || theme.pin,
    pinText: c || theme['pin-text'],
    ref: c || theme.ref,
    value: c || theme.value,
    power: c || theme.power,
  };
}

function drawGrid(ctx, w, h) {
  const { x, y, k } = state.view;
  let step = 10;
  while (step * k < 14) step *= 5;
  ctx.fillStyle = theme.grid;
  const x0 = Math.floor(x / step) * step, y0 = Math.floor(y / step) * step;
  const size = k * step > 40 ? 1.5 : 1;
  for (let gx = x0; (gx - x) * k < w; gx += step) {
    for (let gy = y0; (gy - y) * k < h; gy += step) {
      ctx.fillRect(Math.round((gx - x) * k) - size / 2, Math.round((gy - y) * k) - size / 2, size, size);
    }
  }
}

/** A picture has been read: show it. */
const redraw = () => emit('draw');

/**
 * Paint the current sheet. `overlay(ctx)` draws tool previews in sheet coordinates.
 */
export function render(canvas, overlay) {
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth, h = canvas.clientHeight;
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  const ctx = canvas.getContext('2d');
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.fillStyle = theme.bg;
  ctx.fillRect(0, 0, w, h);
  // While the window is starting there is no project yet.
  const sheet = state.project && currentSheet();
  if (!sheet) return;
  drawGrid(ctx, w, h);

  const { x: vx, y: vy, k } = state.view;
  ctx.setTransform(k * dpr, 0, 0, k * dpr, -vx * k * dpr, -vy * k * dpr);
  const viewBox = { x1: vx - 40, y1: vy - 40, x2: vx + w / k + 40, y2: vy + h / k + 40 };
  const detail = k >= 1.1;
  const sel = state.selection;
  const px = 1 / k;
  const nets = state.analysis?.netlist?.itemNets;
  const key = pathKey();
  const lit = (id) => state.highlightNet !== null && nets && nets[`${key}|${id}`] === state.highlightNet;

  // Drawings are behind the circuit.
  const drawings = (sheet.drawings || []).filter((d) => G.boxesTouch(viewBox, drawingBox(d)));
  if (drawings.length) drawDrawings(ctx, drawings, { project: state.project, px, ready: redraw }, (d) => (sel.has(d.id) ? theme.select : null));

  // Blocks first: wires run on top of them.
  for (const b of sheet.blocks) {
    if (!G.boxesTouch(viewBox, { x1: b.x, y1: b.y, x2: b.x + b.w, y2: b.y + b.h })) continue;
    drawBlock(ctx, b, sel.has(b.id) ? theme.select : theme.block, detail);
  }

  // Wires and buses.
  ctx.lineCap = 'round';
  for (const pass of ['glow', 'line']) {
    for (const wire of sheet.wires) {
      const hi = lit(wire.id);
      if (pass === 'glow' && !hi) continue;
      ctx.beginPath();
      ctx.moveTo(wire.x1, wire.y1);
      ctx.lineTo(wire.x2, wire.y2);
      if (pass === 'glow') {
        ctx.strokeStyle = theme.net;
        ctx.globalAlpha = 0.28;
        ctx.lineWidth = 4.5;
      } else {
        ctx.strokeStyle = sel.has(wire.id) ? theme.select : hi ? theme.net : wire.bus ? theme.bus : theme.wire;
        ctx.lineWidth = Math.max(wire.bus ? 2.6 : 1, px * (wire.bus ? 2.5 : 1.2));
      }
      ctx.stroke();
      ctx.globalAlpha = 1;
    }
  }
  for (const d of junctions(sheet)) {
    ctx.fillStyle = d.bus ? theme.bus : theme.junction;
    ctx.beginPath();
    ctx.arc(d.x, d.y, d.bus ? 2.4 : 1.7, 0, Math.PI * 2);
    ctx.fill();
  }

  for (const part of sheet.parts) {
    const sym = symbolOf(part);
    if (!G.boxesTouch(viewBox, G.partBox(part, sym))) continue;
    drawPart(ctx, part, partColors(sel.has(part.id)), detail);
  }

  for (const l of sheet.labels) {
    const color = sel.has(l.id) ? theme.select : lit(l.id) ? theme.net : l.kind === 'global' ? theme.global : l.kind === 'port' ? theme.port : theme.label;
    drawLabel(ctx, l, color);
  }

  for (const f of sheet.flags) {
    ctx.strokeStyle = sel.has(f.id) ? theme.select : theme.outline;
    ctx.lineWidth = Math.max(0.9, px);
    ctx.beginPath();
    ctx.moveTo(f.x - 2.5, f.y - 2.5); ctx.lineTo(f.x + 2.5, f.y + 2.5);
    ctx.moveTo(f.x + 2.5, f.y - 2.5); ctx.lineTo(f.x - 2.5, f.y + 2.5);
    ctx.stroke();
  }

  for (const t of sheet.texts) drawNote(ctx, t, sel.has(t.id) ? theme.select : null);

  // Live check markers: a ring where something needs attention. Unconnected pins get a small
  // quiet one, since most pins are unconnected while a design is being drawn.
  for (const issue of state.analysis?.issues || []) {
    if (issue.path !== key || issue.x == null) continue;
    const quiet = issue.code === 'pin-unconnected' || issue.code === 'power-symbol-unconnected' || issue.code === 'supply-flag-unconnected' || issue.code === 'wire-dangling';
    ctx.strokeStyle = issue.severity === 'error' ? theme.error : theme.warn;
    ctx.globalAlpha = quiet ? 0.8 : 1;
    ctx.lineWidth = Math.max(0.5, (quiet ? 1.2 : 1.6) * px);
    ctx.beginPath();
    ctx.arc(issue.x, issue.y, quiet ? Math.max(1.5, 3 * px) : Math.max(3.2, 6 * px), 0, Math.PI * 2);
    ctx.stroke();
    ctx.globalAlpha = 1;
  }

  overlay?.(ctx, px);
}

/** Draw one symbol centred in a small canvas (library picker, inspector). */
export function renderPreview(canvas, sym, unit = 1) {
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth || canvas.width, h = canvas.clientHeight || canvas.height;
  canvas.width = Math.round(w * dpr);
  canvas.height = Math.round(h * dpr);
  const ctx = canvas.getContext('2d');
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);
  if (!sym) return;
  const box = G.symBoxes(sym, unit).all;
  const bw = box.x2 - box.x1 + 30, bh = box.y2 - box.y1 + 24;
  const k = Math.min(w / bw, h / bh, 5);
  const cx = (box.x1 + box.x2) / 2, cy = (box.y1 + box.y2) / 2;
  ctx.setTransform(k * dpr, 0, 0, k * dpr, (w / 2 - cx * k) * dpr, (h / 2 - cy * k) * dpr);
  drawSymbol(ctx, sym, { x: 0, y: 0, rot: 0, mirror: false, unit }, partColors(false), k >= 0.9);
}

export { drawPart, partColors };

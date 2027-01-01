// The schematic canvas: view control, tools and keyboard shortcuts.

import {
  state, on, emit, currentSheet, mutate, beginGesture, touch, endGesture, cancelGesture, inGesture, select, find,
  uid, setTool, symbolOf, ensureSymbol, refForNew, nextRef, removeIds, goTo, undo, redo, selected, blankSheet,
  KINDS, renamePort, pathKey,
} from './store.js';
import { toolKey, toolPointer, toolPress, drawOverlays } from './shell.js';
import { nextFrame } from './frame.js';
import * as G from './geom.js';
import { pinAt, placesFor, grabPin, dragPin } from './blockpins.js';
import { render, labelBox, drawLabel, drawPart, partColors, theme } from './render.js';
import { drawingBox, noteBox, onDrawing, shiftDrawing, turnDrawing, turnNote, canTurn, gripOf, resizeDrawing } from './drawings.js';

let canvas = null;
let hooks = {};
/** Pointer position in sheet coordinates and screen pixels. */
const mouse = { x: 0, y: 0, sx: 0, sy: 0, inside: false };
/** The pointer interaction in progress: pan, move, box, block, resize, pin. */
let drag = null;
/** Wire being drawn: { pts: [[x, y], ...], bus, first: 'h' | 'v' | null }. */
let draft = null;
let spaceDown = false;
let clipboard = null;
let drawQueued = false;

const view = () => state.view;
export const toWorld = (sx, sy) => [sx / view().k + view().x, sy / view().k + view().y];
export const toScreen = (x, y) => [(x - view().x) * view().k, (y - view().y) * view().k];

export function requestDraw() {
  // While the window is starting there is no project yet; opening one asks for a drawing again.
  if (drawQueued || !canvas || !state.project) return;
  drawQueued = true;
  nextFrame(() => {
    drawQueued = false;
    render(canvas, drawOverlay);
  });
}

// ---------------------------------------------------------------------------------------------
// View

/** Size of the drawing area. The canvas itself has none while the board is in front. */
function size() {
  const { clientWidth: w, clientHeight: h } = canvas.parentElement;
  return { w, h };
}

function zoomAt(sx, sy, factor) {
  const v = view();
  const k = Math.min(40, Math.max(0.15, v.k * factor));
  const [wx, wy] = toWorld(sx, sy);
  v.k = k;
  v.x = wx - sx / k;
  v.y = wy - sy / k;
  requestDraw();
  emit('view');
}
export const zoomBy = (factor) => zoomAt(canvas.clientWidth / 2, canvas.clientHeight / 2, factor);

function itemBox(kind, item) {
  switch (kind) {
    case 'parts': return G.partBox(item, symbolOf(item));
    case 'wires': return G.boxOf(item.x1, item.y1, item.x2, item.y2);
    case 'labels': return labelBox(item);
    case 'blocks': return { x1: item.x, y1: item.y - 8, x2: item.x + item.w, y2: item.y + item.h };
    case 'flags': return { x1: item.x - 3, y1: item.y - 3, x2: item.x + 3, y2: item.y + 3 };
    case 'texts': return noteBox(item);
    case 'drawings': return drawingBox(item);
  }
}

function sheetBox(sheet) {
  const b = { x1: Infinity, y1: Infinity, x2: -Infinity, y2: -Infinity };
  for (const kind of KINDS) {
    for (const item of sheet[kind]) {
      const ib = itemBox(kind, item);
      b.x1 = Math.min(b.x1, ib.x1); b.y1 = Math.min(b.y1, ib.y1);
      b.x2 = Math.max(b.x2, ib.x2); b.y2 = Math.max(b.y2, ib.y2);
    }
  }
  return isFinite(b.x1) ? b : null;
}

/** Show the whole sheet. */
export function fitView() {
  if (!canvas) return;
  const { w, h } = size();
  const b = sheetBox(currentSheet());
  const v = view();
  if (!b) {
    v.k = 2.5;
    v.x = -w / v.k / 2;
    v.y = -h / v.k / 2;
  } else {
    // Keep clear of the floating toolbar on the left and the status bar along the bottom.
    const left = 64, bottom = 40, pad = 12;
    const fw = Math.max(80, w - left), fh = Math.max(80, h - bottom);
    v.k = Math.min(6, Math.max(0.3, Math.min(fw / (b.x2 - b.x1 + pad * 2), fh / (b.y2 - b.y1 + pad * 2))));
    v.x = (b.x1 + b.x2) / 2 - (left + fw / 2) / v.k;
    v.y = (b.y1 + b.y2) / 2 - fh / v.k / 2;
  }
  requestDraw();
  emit('view');
}

/** Bring a sheet point to the middle of the canvas. */
export function centerOn(x, y, minZoom = 3) {
  const v = view();
  v.k = Math.max(v.k, minZoom);
  const { w, h } = size();
  v.x = x - w / v.k / 2;
  v.y = y - h / v.k / 2;
  requestDraw();
  emit('view');
}

// ---------------------------------------------------------------------------------------------
// Picking and snapping

function hitTest(x, y) {
  const sheet = currentSheet();
  const tol = Math.max(1.5, 5 / view().k);
  for (const l of sheet.labels) if (G.inBox(labelBox(l), x, y, tol * 0.4)) return l.id;
  for (const f of sheet.flags) if (Math.abs(f.x - x) < 3 + tol * 0.3 && Math.abs(f.y - y) < 3 + tol * 0.3) return f.id;
  for (const w of sheet.wires) if (G.distToSegment(x, y, w.x1, w.y1, w.x2, w.y2) < tol) return w.id;
  // Smallest part under the cursor wins, so parts inside larger outlines stay reachable.
  let best = null, bestArea = Infinity;
  for (const p of sheet.parts) {
    const b = G.partBox(p, symbolOf(p));
    if (!G.inBox(b, x, y, 1)) continue;
    const area = (b.x2 - b.x1) * (b.y2 - b.y1);
    if (area < bestArea) { best = p.id; bestArea = area; }
  }
  if (best) return best;
  for (const t of sheet.texts) if (G.inBox(itemBox('texts', t), x, y, 1)) return t.id;
  for (const b of sheet.blocks) if (G.inBox(itemBox('blocks', b), x, y, 1)) return b.id;
  // Drawings are behind everything, the pictures behind the rest.
  const drawn = sheet.drawings.filter((d) => onDrawing(d, x, y, tol));
  return (drawn.findLast((d) => d.t !== 'picture') || drawn.at(-1))?.id ?? null;
}

/** Connection points of the sheet: pin ends, block pins and wire ends. */
function connectionPoints(sheet) {
  const pts = [];
  for (const part of sheet.parts) for (const p of G.partPins(part, symbolOf(part))) pts.push({ x: p.x, y: p.y, kind: 'pin', dir: p.dir });
  for (const b of sheet.blocks) for (const pin of b.pins || []) {
    const [x, y] = G.blockPinPoint(b, pin);
    pts.push({ x, y, kind: 'pin', dir: { left: 'right', right: 'left', top: 'down', bottom: 'up' }[pin.side || 'left'], bus: G.isBusName(pin.name) });
  }
  for (const w of sheet.wires) {
    pts.push({ x: w.x1, y: w.y1, kind: 'end', wire: w });
    pts.push({ x: w.x2, y: w.y2, kind: 'end', wire: w });
  }
  // Labels and ports connect where they are anchored, so a wire can end on one.
  for (const l of sheet.labels) pts.push({ x: l.x, y: l.y, kind: 'label' });
  return pts;
}

/**
 * Where a click at (x, y) lands: on a nearby connection point, else on a nearby wire, else on
 * the grid. Returns { x, y, target } with target 'pin', 'end', 'wire' or null.
 */
function snapPoint(x, y) {
  const sheet = currentSheet();
  const reach = Math.max(2.6, 7 / view().k);
  let best = null, bestD = reach;
  for (const p of connectionPoints(sheet)) {
    const d = Math.hypot(p.x - x, p.y - y);
    if (d < bestD || (d === bestD && p.kind === 'pin')) { best = p; bestD = d; }
  }
  if (best) return { x: best.x, y: best.y, target: best.kind, dir: best.dir, wire: best.wire };
  const reachWire = Math.max(2, 5 / view().k);
  for (const w of sheet.wires) {
    if (G.distToSegment(x, y, w.x1, w.y1, w.x2, w.y2) < reachWire) {
      const [cx, cy] = G.closestOnWire(x, y, w);
      return { x: cx, y: cy, target: 'wire', wire: w };
    }
  }
  return { x: G.snap(x), y: G.snap(y), target: null };
}

// ---------------------------------------------------------------------------------------------
// Moving things, with attached wires following

const shift = (kind, item, dx, dy) => {
  if (kind === 'wires') { item.x1 += dx; item.y1 += dy; item.x2 += dx; item.y2 += dy; }
  else if (kind === 'drawings') shiftDrawing(item, dx, dy);
  else { item.x += dx; item.y += dy; }
};

function startMove() {
  beginGesture();
  const sheet = currentSheet();
  const items = selected();
  const moving = new Set();
  for (const { kind, item } of items) {
    if (kind === 'parts') for (const p of G.partPins(item, symbolOf(item))) moving.add(G.key(p.x, p.y));
    else if (kind === 'blocks') for (const pin of item.pins || []) moving.add(G.key(...G.blockPinPoint(item, pin)));
    else if (kind === 'wires') { moving.add(G.key(item.x1, item.y1)); moving.add(G.key(item.x2, item.y2)); }
  }
  // Ends of unselected wires on moving points stretch along; labels and flags there ride along.
  const ends = [];
  for (const w of sheet.wires) {
    if (state.selection.has(w.id)) continue;
    const a = moving.has(G.key(w.x1, w.y1)), b = moving.has(G.key(w.x2, w.y2));
    if (a || b) ends.push({ wire: w, a, b, horizontal: Math.abs(w.y1 - w.y2) < G.EPS && Math.abs(w.x1 - w.x2) > G.EPS });
  }
  const riders = [];
  for (const kind of ['labels', 'flags']) {
    for (const item of sheet[kind]) if (!state.selection.has(item.id) && moving.has(G.key(item.x, item.y))) riders.push({ kind, item });
  }
  drag.items = items;
  drag.ends = ends;
  drag.riders = riders;
}

function applyMove(dx, dy) {
  for (const { kind, item } of drag.items) shift(kind, item, dx, dy);
  for (const { kind, item } of drag.riders) shift(kind, item, dx, dy);
  for (const e of drag.ends) {
    if (e.a) { e.wire.x1 += dx; e.wire.y1 += dy; }
    if (e.b) { e.wire.x2 += dx; e.wire.y2 += dy; }
  }
  touch();
}

function finishMove() {
  const sheet = currentSheet();
  // A stretched wire that went diagonal becomes an L; the part of it at the moved end keeps the
  // wire's original direction so it still enters the pin straight.
  for (const e of drag.ends) {
    const w = e.wire;
    if (e.a === e.b) continue;
    if (Math.abs(w.x1 - w.x2) < G.EPS || Math.abs(w.y1 - w.y2) < G.EPS) continue;
    const [mx, my] = e.a ? [w.x1, w.y1] : [w.x2, w.y2];
    const [fx, fy] = e.a ? [w.x2, w.y2] : [w.x1, w.y1];
    const [cx, cy] = e.horizontal ? [fx, my] : [mx, fy];
    Object.assign(w, { x1: fx, y1: fy, x2: cx, y2: cy });
    sheet.wires.push({ id: uid('w'), x1: cx, y1: cy, x2: mx, y2: my, ...(w.bus ? { bus: true } : {}) });
  }
  sheet.wires = sheet.wires.filter((w) => Math.abs(w.x1 - w.x2) > G.EPS || Math.abs(w.y1 - w.y2) > G.EPS);
  endGesture();
}

// ---------------------------------------------------------------------------------------------
// Editing commands

export function deleteSelection() {
  if (!state.selection.size) return;
  const ids = new Set(state.selection);
  mutate((_, sheet) => removeIds(sheet, ids));
  select([]);
}

export function rotateSelection() {
  if (state.tool === 'place' || state.tool === 'label') {
    state.toolOpts.rot = ((state.toolOpts.rot ?? (state.tool === 'label' ? autoLabelRot() : 0)) + 90) % 360;
    requestDraw();
    return;
  }
  const items = selected();
  if (!items.length || (items.length === 1 && items[0].kind === 'drawings' && !canTurn(items[0].item))) return;
  const around = (cx, cy) => (x, y) => [cx - (y - cy), cy + (x - cx)];
  const middle = (b) => [(b.x1 + b.x2) / 2, (b.y1 + b.y2) / 2];
  mutate(() => {
    if (items.length === 1) {
      const { kind, item } = items[0];
      if (kind === 'texts') turnNote(item, around(...middle(noteBox(item))), G.snap);
      if (kind === 'drawings') {
        const [x, y] = middle(drawingBox(item));
        turnDrawing(item, around(G.snap(x), G.snap(y)));
      }
      if (kind === 'parts' || kind === 'labels') item.rot = ((item.rot || 0) + 90) % 360;
      return;
    }
    let b = null;
    for (const { kind, item } of items) {
      const ib = itemBox(kind, item);
      b = b ? { x1: Math.min(b.x1, ib.x1), y1: Math.min(b.y1, ib.y1), x2: Math.max(b.x2, ib.x2), y2: Math.max(b.y2, ib.y2) } : ib;
    }
    const turn = around(...middle(b).map((v) => G.snap(v, 10)));
    for (const { kind, item } of items) {
      if (kind === 'wires') {
        [item.x1, item.y1] = turn(item.x1, item.y1);
        [item.x2, item.y2] = turn(item.x2, item.y2);
      } else if (kind === 'drawings') turnDrawing(item, turn);
      else if (kind === 'texts') turnNote(item, turn, G.snap);
      else if (kind !== 'blocks') {
        [item.x, item.y] = turn(item.x, item.y);
        if (kind === 'parts' || kind === 'labels') item.rot = ((item.rot || 0) + 90) % 360;
      }
    }
  });
}

/** Mirror parts left-right ('h') or top-bottom ('v') as seen on screen. */
export function flipSelection(axis) {
  const flip = (p) => {
    p.mirror = !p.mirror;
    p.rot = ((axis === 'h' ? 360 : 180) - (p.rot || 0) + 360) % 360;
  };
  if (state.tool === 'place') {
    const o = state.toolOpts;
    const p = { mirror: !!o.mirror, rot: o.rot || 0 };
    flip(p);
    Object.assign(o, p);
    requestDraw();
    return;
  }
  const parts = selected().filter((s) => s.kind === 'parts');
  if (parts.length) mutate(() => parts.forEach(({ item }) => flip(item)));
}

export function copySelection() {
  const items = selected();
  if (!items.length) return;
  const pictures = items.filter(({ item }) => item.picture).map(({ item }) => [item.picture, state.project.pictures?.[item.picture]]);
  clipboard = { items: JSON.parse(JSON.stringify(items)), at: [mouse.x, mouse.y], pictures: Object.fromEntries(pictures.filter(([, p]) => p)) };
}

export function paste(offset = null) {
  if (!clipboard) return;
  let b = null;
  for (const { kind, item } of clipboard.items) {
    const ib = kind === 'parts' ? { x1: item.x, y1: item.y, x2: item.x, y2: item.y } : itemBox(kind, item);
    b = b ? { x1: Math.min(b.x1, ib.x1), y1: Math.min(b.y1, ib.y1), x2: Math.max(b.x2, ib.x2), y2: Math.max(b.y2, ib.y2) } : ib;
  }
  const dx = offset ? offset[0] : G.snap(mouse.x - (b.x1 + b.x2) / 2, 10);
  const dy = offset ? offset[1] : G.snap(mouse.y - (b.y1 + b.y2) / 2, 10);
  const ids = [];
  mutate((project, sheet) => {
    const prefix = { parts: 'p', wires: 'w', labels: 'l', blocks: 'b', flags: 'f', texts: 't', drawings: 'd' };
    // It may be another project than the one they were copied from.
    if (Object.keys(clipboard.pictures).length) project.pictures = { ...clipboard.pictures, ...project.pictures };
    const refMap = new Map();
    for (const { kind, item } of clipboard.items) {
      const copy = JSON.parse(JSON.stringify(item));
      copy.id = uid(prefix[kind]);
      shift(kind, copy, dx, dy);
      if (kind === 'parts') {
        const sym = project.symbols[copy.symbol];
        if (!sym) continue;
        if (!sym.power) {
          // Units of one device stay together under one new reference.
          if (!refMap.has(item.ref)) refMap.set(item.ref, nextRef(/^(.*?)\d*\??$/.exec(item.ref)[1] || sym.prefix || 'U'));
          copy.ref = refMap.get(item.ref);
        }
      }
      sheet[kind].push(copy);
      ids.push(copy.id);
      // nextRef scans the project, so the part must be in before the next reference is drawn.
    }
  });
  select(ids);
}

export function duplicateSelection() {
  copySelection();
  paste([10, 10]);
}

export function selectAll() {
  const sheet = currentSheet();
  select(KINDS.flatMap((k) => sheet[k].map((i) => i.id)));
}

// ---------------------------------------------------------------------------------------------
// Inline text entry on the canvas

let prompt = null;

/** Ask for a line of text at a sheet position. Resolves with the text, or null when cancelled. */
export function promptText(x, y, initial = '', placeholder = '') {
  closePrompt(false);
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.className = 'canvas-input';
    input.value = initial;
    input.placeholder = placeholder;
    input.spellcheck = false;
    const [sx, sy] = toScreen(x, y);
    const host = canvas.parentElement;
    input.style.left = Math.max(4, Math.min(host.clientWidth - 190, sx - 6)) + 'px';
    input.style.top = Math.max(4, sy - 30) + 'px';
    host.appendChild(input);
    prompt = { input, resolve };
    input.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Enter') closePrompt(true);
      else if (e.key === 'Escape') closePrompt(false);
    });
    // The pointer press that opened the prompt would move focus to the canvas when it completes;
    // the canvas's mousedown handler holds that back while a prompt is open.
    input.focus();
    input.select();
    input.addEventListener('blur', () => { if (prompt?.input === input) closePrompt(true); });
  });
}

function closePrompt(accept) {
  if (!prompt) return;
  const { input, resolve } = prompt;
  prompt = null;
  const text = input.value.trim();
  input.remove();
  resolve(accept && text ? text : null);
  canvas.focus();
}

// ---------------------------------------------------------------------------------------------
// Tools

/** The corner of an L-shaped route from a to b. */
function corner(a, b, first) {
  if (Math.abs(a[0] - b[0]) < G.EPS || Math.abs(a[1] - b[1]) < G.EPS) return null;
  return first === 'v' ? [a[0], b[1]] : [b[0], a[1]];
}

function draftRoute(to) {
  const a = draft.pts[draft.pts.length - 1];
  if (!draft.first) {
    const dx = Math.abs(mouse.x - a[0]), dy = Math.abs(mouse.y - a[1]);
    if (Math.max(dx, dy) > 2.5) draft.first = dx >= dy ? 'h' : 'v';
  }
  const c = corner(a, to, draft.first || 'h');
  return c ? [c, to] : [to];
}

function commitDraft() {
  if (!draft) return;
  const { pts, bus } = draft;
  draft = null;
  const segs = [];
  for (let i = 1; i < pts.length; i++) {
    const [x1, y1] = pts[i - 1], [x2, y2] = pts[i];
    if (Math.abs(x1 - x2) > G.EPS || Math.abs(y1 - y2) > G.EPS) segs.push({ x1, y1, x2, y2 });
  }
  if (segs.length) {
    mutate((_, sheet) => {
      for (const s of segs) sheet.wires.push({ id: uid('w'), ...s, ...(bus ? { bus: true } : {}) });
    });
  }
  requestDraw();
}

function wireClick(double) {
  const p = snapPoint(mouse.x, mouse.y);
  if (!draft) {
    draft = { pts: [[p.x, p.y]], bus: state.tool === 'bus', first: null };
    return;
  }
  const last = draft.pts[draft.pts.length - 1];
  const same = Math.abs(last[0] - p.x) < G.EPS && Math.abs(last[1] - p.y) < G.EPS;
  if (!same) {
    draft.pts.push(...draftRoute([p.x, p.y]));
    draft.first = null;
  }
  // Landing on something connectable ends the wire; so does a double click.
  if (double || (!same && p.target) || (same && draft.pts.length > 1)) commitDraft();
}

function ghostPart() {
  const o = state.toolOpts;
  const sym = o.symbol;
  const grid = (sym.pins || []).every((p) => p.x % 10 === 0 && p.y % 10 === 0) ? 10 : 5;
  return {
    id: '', symbol: sym.id, x: G.snap(mouse.x, grid), y: G.snap(mouse.y, grid), rot: o.rot || 0, mirror: !!o.mirror,
    unit: 1, ref: sym.power ? '' : (sym.prefix || 'U') + '?', value: o.value ?? sym.props?.value ?? sym.name,
  };
}

function placeClick() {
  const g = ghostPart();
  const { symbol: lib, props: chosen = {} } = state.toolOpts;
  let id = null;
  mutate((project, sheet) => {
    const sym = ensureSymbol(lib);
    const { ref, unit } = refForNew(sym);
    // What was chosen for this part counts before what the symbol says.
    const from = { ...sym.props, ...chosen };
    const props = {};
    for (const k of ['footprint', 'lcsc', 'mouser', 'digikey', 'mpn', 'manufacturer', 'datasheet', 'height']) if (from[k]) props[k] = from[k];
    for (const [k, v] of Object.entries(chosen)) if (v) props[k] = v;
    id = uid('p');
    sheet.parts.push({ id, symbol: sym.id, x: g.x, y: g.y, rot: g.rot, mirror: g.mirror, unit, ref, value: g.value, props });
    // Bring the part's footprint along so the project stays self-contained.
    const fp = props.footprint && hooks.footprint?.(props.footprint);
    if (fp && !project.footprints[fp.id]) project.footprints[fp.id] = JSON.parse(JSON.stringify(fp));
  });
  hooks.placed?.(id);
}

/** Direction a new label should extend so it leads away from what it is attached to. */
function autoLabelRot() {
  const p = snapPoint(mouse.x, mouse.y);
  if (p.target === 'pin') return { right: 180, left: 0, down: 270, up: 90 }[p.dir] ?? 0;
  if (p.target === 'end') {
    const w = p.wire;
    const other = Math.abs(w.x1 - p.x) < G.EPS && Math.abs(w.y1 - p.y) < G.EPS ? [w.x2, w.y2] : [w.x1, w.y1];
    if (Math.abs(other[1] - p.y) < G.EPS) return other[0] > p.x ? 180 : 0;
    return other[1] > p.y ? 270 : 90;
  }
  // On open sheet an input port leaves room for its wire on the right, an output on the left.
  return state.toolOpts.kind === 'port' && (state.toolOpts.dir || 'in') === 'in' ? 180 : 0;
}

async function labelClick() {
  const p = snapPoint(mouse.x, mouse.y);
  const o = state.toolOpts;
  const kind = o.kind || 'local';
  const rot = o.rot ?? autoLabelRot();
  const hint = { local: 'Net name, or bus like D[0..7]', global: 'Global net name', port: 'Port name' }[kind];
  const text = await promptText(p.x, p.y, '', hint);
  if (!text) return;
  mutate((_, sheet) => {
    sheet.labels.push({ id: uid('l'), x: p.x, y: p.y, rot, text, kind, ...(kind === 'port' ? { dir: o.dir || 'passive' } : {}) });
  });
}

async function finishBlock(box) {
  const w = G.snap(box.x2 - box.x1, 10), h = G.snap(box.y2 - box.y1, 10);
  if (w < 20 || h < 20) return;
  const name = await promptText(box.x1, box.y1, '', 'Name of the sub-sheet');
  if (!name) return;
  let id = null;
  mutate((project, sheet) => {
    const sheetId = uid('s');
    project.sheets.push(blankSheet(sheetId, name));
    id = uid('b');
    sheet.blocks.push({ id, x: box.x1, y: box.y1, w, h, name, sheet: sheetId, pins: [] });
  });
  setTool('select');
  select([id]);
}

function flagClick() {
  const p = snapPoint(mouse.x, mouse.y);
  mutate((_, sheet) => {
    const at = sheet.flags.findIndex((f) => G.key(f.x, f.y) === G.key(p.x, p.y));
    if (at >= 0) sheet.flags.splice(at, 1);
    else sheet.flags.push({ id: uid('f'), x: p.x, y: p.y });
  });
}

async function textClick() {
  const x = G.snap(mouse.x), y = G.snap(mouse.y);
  const text = await promptText(x, y, '', 'Note');
  if (text) mutate((_, sheet) => sheet.texts.push({ id: uid('t'), x, y, text, size: 5 }));
}

async function editText(id) {
  const hit = find(id);
  if (!hit) return;
  const { kind, item } = hit;
  // The line on the sheet has room for one line of text.
  if (kind === 'drawings' || (kind === 'texts' && item.text?.includes('\n'))) {
    hooks.editWords?.(id);
  } else if (kind === 'labels' || kind === 'texts') {
    const text = await promptText(item.x, item.y, item.text);
    if (text && text !== item.text) {
      mutate((_, sheet) => {
        const fresh = find(id, sheet)?.item;
        if (!fresh) return;
        if (kind === 'labels' && fresh.kind === 'port') renamePort(sheet, fresh, text);
        else fresh.text = text;
      });
    }
  } else if (kind === 'blocks') {
    goTo([...state.path, id]);
    fitView();
  } else if (kind === 'parts') {
    hooks.editPart?.(id);
  }
}

// ---------------------------------------------------------------------------------------------
// Overlay: tool previews

function drawOverlay(ctx, px) {
  drawOverlays('schematic', ctx, { ...view(), px, width: canvas.clientWidth, height: canvas.clientHeight, colors: theme });
  const tool = state.tool;
  if (draft) {
    const p = snapPoint(mouse.x, mouse.y);
    const pts = [...draft.pts, ...draftRoute([p.x, p.y])];
    ctx.strokeStyle = draft.bus ? theme.bus : theme.wire;
    ctx.lineWidth = Math.max(draft.bus ? 2.6 : 1, px * 1.2);
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    ctx.beginPath();
    pts.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
    ctx.stroke();
  }
  if (mouse.inside && ['wire', 'bus', 'label', 'flag'].includes(tool)) {
    const p = snapPoint(mouse.x, mouse.y);
    ctx.strokeStyle = p.target ? theme.net : theme.pin;
    ctx.lineWidth = 1.5 * px;
    ctx.beginPath();
    if (p.target) ctx.arc(p.x, p.y, Math.max(2.2, 5 * px), 0, Math.PI * 2);
    else { ctx.moveTo(p.x - 2, p.y); ctx.lineTo(p.x + 2, p.y); ctx.moveTo(p.x, p.y - 2); ctx.lineTo(p.x, p.y + 2); }
    ctx.stroke();
    if (tool === 'label' && !prompt) {
      const o = state.toolOpts;
      ctx.globalAlpha = 0.55;
      const kind = o.kind || 'local';
      drawLabel(ctx, { x: p.x, y: p.y, rot: o.rot ?? autoLabelRot(), text: kind === 'port' ? 'PORT' : 'NET', kind, dir: o.dir }, kind === 'port' ? theme.port : kind === 'global' ? theme.global : theme.label);
      ctx.globalAlpha = 1;
    }
  }
  if (tool === 'place' && mouse.inside && state.toolOpts.symbol) {
    const g = ghostPart();
    ctx.globalAlpha = 0.6;
    const saved = state.project.symbols[g.symbol];
    state.project.symbols[g.symbol] = state.toolOpts.symbol; // draw from the library copy
    drawPart(ctx, g, partColors(false), true, true);
    if (saved) state.project.symbols[g.symbol] = saved; else delete state.project.symbols[g.symbol];
    ctx.globalAlpha = 1;
  }
  if (drag?.type === 'box' || drag?.type === 'block') {
    const b = drag.box;
    ctx.fillStyle = theme.select;
    ctx.globalAlpha = drag.type === 'box' ? 0.08 : 0.14;
    ctx.fillRect(b.x1, b.y1, b.x2 - b.x1, b.y2 - b.y1);
    ctx.globalAlpha = 1;
    ctx.strokeStyle = theme.select;
    ctx.lineWidth = px;
    if (drag.type === 'box') ctx.setLineDash([4 * px, 3 * px]);
    ctx.strokeRect(b.x1, b.y1, b.x2 - b.x1, b.y2 - b.y1);
    ctx.setLineDash([]);
  }
  // Resize grip of a selected block or drawing.
  if (tool === 'select' && state.selection.size === 1) {
    const hit = find([...state.selection][0]);
    const grip = hit && gripAt(hit);
    if (grip) {
      const r = hit.kind === 'blocks' ? 2 : Math.min(2, 4 * px);
      ctx.fillStyle = theme.select;
      ctx.fillRect(grip.x - r, grip.y - r, 2 * r, 2 * r);
    }
  }
}

// ---------------------------------------------------------------------------------------------
// Pointer and keyboard

function updateMouse(e) {
  const r = canvas.getBoundingClientRect();
  mouse.sx = e.clientX - r.left;
  mouse.sy = e.clientY - r.top;
  [mouse.x, mouse.y] = toWorld(mouse.sx, mouse.sy);
  mouse.inside = true;
}

/** The pointer as tools of features get it: sheet coordinates, also snapped to the grid. */
const at = (event) => ({ x: mouse.x, y: mouse.y, gx: G.snap(mouse.x), gy: G.snap(mouse.y), event });

/** The corner that changes the size of a block or drawing, if it has one. */
const gripAt = ({ kind, item: b }) => (kind === 'blocks' ? { x: b.x + b.w, y: b.y + b.h } : kind === 'drawings' ? gripOf(b) : null);

function resizeGrip() {
  if (state.selection.size !== 1) return null;
  const hit = find([...state.selection][0]);
  const grip = hit && gripAt(hit);
  return grip && Math.abs(mouse.x - grip.x) < 3.5 && Math.abs(mouse.y - grip.y) < 3.5 ? hit.item : null;
}

/** The block pin under the pointer; in a larger selection the block moves with the rest instead. */
function pinGrip() {
  const hit = pinAt(currentSheet(), mouse.x, mouse.y);
  return hit && !(state.selection.size > 1 && state.selection.has(hit.block.id)) ? hit : null;
}

const pinCursor = (pin) => (!pin ? 'default' : pin.side === 'top' || pin.side === 'bottom' ? 'ew-resize' : 'ns-resize');

function movePin(e) {
  if (!drag.grab) {
    if (Math.hypot(mouse.x - drag.x0, mouse.y - drag.y0) * view().k < 4) return;
    beginGesture();
    drag.grab = grabPin(currentSheet(), drag.block, drag.pin, connectionPoints(currentSheet()));
  }
  // The nearest place where the wiring stays as it is, if there is one close to the pointer.
  const now = drag.pin.pos;
  for (const pos of placesFor(drag.block, drag.pin, mouse.x, mouse.y, e.altKey ? 5 : 10).slice(0, 3)) {
    if (pos === now || dragPin(drag.grab, pos)) break;
  }
  if (drag.pin.pos !== now) touch();
}

function onPointerDown(e) {
  if (!state.project) return;
  canvas.focus();
  updateMouse(e);
  if (prompt) return;
  if (e.button === 1 || e.button === 2 || (e.button === 0 && spaceDown)) {
    drag = { type: 'pan', sx: e.clientX, sy: e.clientY, vx: view().x, vy: view().y, moved: false, button: e.button };
    canvas.setPointerCapture(e.pointerId);
    return;
  }
  if (e.button !== 0) return;
  if (toolPointer('down', at(e))) { canvas.setPointerCapture(e.pointerId); return requestDraw(); }
  const tool = state.tool;
  if (tool === 'wire' || tool === 'bus') { wireClick(e.detail >= 2); requestDraw(); return; }
  if (tool === 'place') return placeClick();
  if (tool === 'label') return void labelClick();
  if (tool === 'flag') return flagClick();
  if (tool === 'text') return void textClick();
  if (tool === 'block') {
    const x = G.snap(mouse.x, 10), y = G.snap(mouse.y, 10);
    drag = { type: 'block', x0: x, y0: y, box: { x1: x, y1: y, x2: x, y2: y } };
    canvas.setPointerCapture(e.pointerId);
    return;
  }
  // Select tool.
  canvas.setPointerCapture(e.pointerId);
  const grip = resizeGrip();
  if (grip) {
    beginGesture();
    drag = { type: 'resize', id: grip.id, ratio: grip.h / grip.w || 1 };
    return;
  }
  const pin = e.shiftKey || e.metaKey || e.ctrlKey ? null : pinGrip();
  if (pin) {
    select([pin.block.id]);
    drag = { type: 'pin', ...pin, x0: mouse.x, y0: mouse.y, grab: null };
    return;
  }
  const id = hitTest(mouse.x, mouse.y);
  if (id) {
    if (e.shiftKey || e.metaKey || e.ctrlKey) select([id], { toggle: true });
    else if (!state.selection.has(id)) select([id]);
    drag = { type: 'move', id, x0: mouse.x, y0: mouse.y, dx: 0, dy: 0, started: false };
  } else {
    drag = { type: 'box', x0: mouse.x, y0: mouse.y, box: { x1: mouse.x, y1: mouse.y, x2: mouse.x, y2: mouse.y }, add: e.shiftKey, moved: false };
  }
}

function onPointerMove(e) {
  if (!state.project) return;
  updateMouse(e);
  emit('pointer', mouse);
  if (!drag) {
    toolPointer('move', at(e));
    if (state.tool === 'select') canvas.style.cursor = spaceDown ? 'grab' : resizeGrip() ? 'nwse-resize' : pinCursor(pinGrip()?.pin);
    if (state.tool !== 'select' || draft) requestDraw();
    return;
  }
  if (drag.type === 'pan') {
    const dx = e.clientX - drag.sx, dy = e.clientY - drag.sy;
    if (Math.abs(dx) + Math.abs(dy) > 3) drag.moved = true;
    view().x = drag.vx - dx / view().k;
    view().y = drag.vy - dy / view().k;
    requestDraw();
  } else if (drag.type === 'move') {
    const hasBig = selected().some((s) => s.kind === 'parts' || s.kind === 'blocks');
    const grid = hasBig && !e.altKey ? 10 : G.GRID;
    const dx = G.snap(mouse.x - drag.x0, grid), dy = G.snap(mouse.y - drag.y0, grid);
    if (dx === drag.dx && dy === drag.dy) return;
    if (!drag.started) { startMove(); drag.started = true; }
    applyMove(dx - drag.dx, dy - drag.dy);
    drag.dx = dx;
    drag.dy = dy;
  } else if (drag.type === 'box') {
    drag.box = G.boxOf(drag.x0, drag.y0, mouse.x, mouse.y);
    drag.moved = drag.moved || Math.hypot(mouse.x - drag.x0, mouse.y - drag.y0) * view().k > 4;
    requestDraw();
  } else if (drag.type === 'block') {
    drag.box = G.boxOf(drag.x0, drag.y0, G.snap(mouse.x, 10), G.snap(mouse.y, 10));
    requestDraw();
  } else if (drag.type === 'pin') {
    movePin(e);
  } else if (drag.type === 'resize') {
    const { kind, item: b } = find(drag.id) || {};
    if (!b) return;
    if (kind === 'drawings') {
      resizeDrawing(b, G.snap(mouse.x), G.snap(mouse.y), drag.ratio);
      return touch();
    }
    let minW = 20, minH = 20;
    for (const p of b.pins || []) {
      if (p.side === 'left' || p.side === 'right') minH = Math.max(minH, p.pos + 10);
      else minW = Math.max(minW, p.pos + 10);
    }
    b.w = Math.max(minW, G.snap(mouse.x - b.x, 10));
    b.h = Math.max(minH, G.snap(mouse.y - b.y, 10));
    touch();
  }
}

function onPointerUp(e) {
  if (!drag) return void (toolPointer('up', at(e)) && requestDraw());
  const d = drag;
  drag = null;
  if (canvas.hasPointerCapture(e.pointerId)) canvas.releasePointerCapture(e.pointerId);
  if (d.type === 'pan') {
    // A right click that did not pan finishes the wire, or leaves the tool.
    if (!d.moved && d.button === 2) { if (draft) commitDraft(); else escape(); }
    emit('view');
  } else if (d.type === 'move') {
    if (d.started) {
      drag = d;
      finishMove();
      drag = null;
    } else if (!(e.shiftKey || e.metaKey || e.ctrlKey)) {
      // A plain click on a wire or label lights up its net.
      const hit = find(d.id);
      const net = hit && (hit.kind === 'wires' || hit.kind === 'labels') ? state.analysis?.netlist?.itemNets?.[`${pathKey()}|${d.id}`] : undefined;
      state.highlightNet = net ?? null;
      emit('highlight');
      requestDraw();
    }
  } else if (d.type === 'box') {
    if (!d.moved) {
      if (!d.add) select([]);
      state.highlightNet = null;
      emit('highlight');
    } else {
      const sheet = currentSheet();
      const ids = [];
      // Dragging right selects what is fully inside; dragging left selects what is touched.
      const inside = mouse.x >= d.x0;
      for (const kind of KINDS) {
        for (const item of sheet[kind]) {
          const b = itemBox(kind, item);
          if (inside ? G.boxContains(d.box, b) : G.boxesTouch(d.box, b)) ids.push(item.id);
        }
      }
      select(ids, { add: d.add });
    }
    requestDraw();
  } else if (d.type === 'block') {
    requestDraw();
    void finishBlock(d.box);
  } else if (d.type === 'pin') {
    if (d.grab) (d.pin.pos === d.grab.start ? cancelGesture : endGesture)();
  } else if (d.type === 'resize') {
    endGesture();
  }
}

function onWheel(e) {
  e.preventDefault();
  const r = canvas.getBoundingClientRect();
  const sx = e.clientX - r.left, sy = e.clientY - r.top;
  const wheelMouse = e.deltaX === 0 && Number.isInteger(e.deltaY) && Math.abs(e.deltaY) >= 50;
  if (e.ctrlKey || e.metaKey || wheelMouse) {
    zoomAt(sx, sy, Math.exp(-e.deltaY * (e.ctrlKey && !wheelMouse ? 0.012 : 0.0016)));
  } else {
    view().x += e.deltaX / view().k;
    view().y += e.deltaY / view().k;
    requestDraw();
    emit('view');
  }
}

/** Step back out of whatever is in progress: a wire, a drag, the tool, the selection. */
export function escape() {
  if (prompt) return closePrompt(false);
  if (draft) { draft = null; requestDraw(); return; }
  if (inGesture()) { drag = null; cancelGesture(); return; }
  if (state.tool !== 'select') return setTool('select');
  state.highlightNet = null;
  emit('highlight');
  select([]);
}

function onKeyDown(e) {
  if (state.mode !== 'schematic') return;
  const el = document.activeElement;
  if (el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || el.isContentEditable)) return;
  if (document.querySelector('dialog[open]')) return;
  const mod = e.metaKey || e.ctrlKey;
  const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  let handled = true;
  if (toolPress(e)) requestDraw();
  else if (mod) {
    if (k === 'z') (e.shiftKey ? redo : undo)();
    else if (k === 'y') redo();
    else if (k === 'c') copySelection();
    else if (k === 'x') { copySelection(); deleteSelection(); }
    else if (k === 'v') paste();
    else if (k === 'd') duplicateSelection();
    else if (k === 'a') selectAll();
    else if (k === 's') hooks.save?.(e.shiftKey);
    else if (k === 'o') hooks.open?.();
    else if (k === 'k') hooks.openPicker?.();
    else handled = false;
  } else if (k === 'Escape') escape();
  else if (k === 'Delete' || k === 'Backspace') {
    if (draft && draft.pts.length > 1) { draft.pts.pop(); requestDraw(); } else deleteSelection();
  } else if (k === 'Enter') {
    if (draft) commitDraft();
    else if (state.selection.size === 1) void editText([...state.selection][0]);
  } else if (k === ' ') { spaceDown = true; canvas.style.cursor = 'grab'; }
  else if (k === 'r') rotateSelection();
  else if (k === 'x') flipSelection('h');
  else if (k === 'y') flipSelection('v');
  else if (k === 'f') fitView();
  else if (k === 'a') hooks.openPicker?.();
  else if (k === 'p') hooks.openPower?.();
  else if (k === 'u' || (e.altKey && k === 'ArrowUp')) { if (state.path.length) { goTo(state.path.slice(0, -1)); fitView(); } }
  else if (k === '+' || k === '=') zoomBy(1.25);
  else if (k === '-') zoomBy(0.8);
  else if (k === '/' && draft) { draft.first = draft.first === 'v' ? 'h' : 'v'; requestDraw(); }
  else if (toolKey(k)) draft = null;
  else handled = false;
  if (handled) e.preventDefault();
}

export function initEditor(canvasEl, h = {}) {
  canvas = canvasEl;
  hooks = h;
  canvas.tabIndex = 0;
  canvas.addEventListener('pointerdown', onPointerDown);
  canvas.addEventListener('mousedown', (e) => { if (prompt) e.preventDefault(); });
  canvas.addEventListener('pointermove', onPointerMove);
  canvas.addEventListener('pointerup', onPointerUp);
  canvas.addEventListener('pointerleave', () => { mouse.inside = false; requestDraw(); });
  canvas.addEventListener('dblclick', (e) => {
    if (state.tool !== 'select') return;
    updateMouse(e);
    const id = hitTest(mouse.x, mouse.y);
    if (id) void editText(id);
  });
  canvas.addEventListener('wheel', onWheel, { passive: false });
  canvas.addEventListener('contextmenu', (e) => e.preventDefault());
  window.addEventListener('keydown', onKeyDown);
  window.addEventListener('keyup', (e) => {
    if (e.key === ' ') { spaceDown = false; canvas.style.cursor = 'default'; }
  });
  new ResizeObserver(requestDraw).observe(canvas);
  for (const evt of ['draw', 'change', 'selection', 'nav', 'analysis']) on(evt, requestDraw);
  on('tool', () => {
    draft = null;
    canvas.style.cursor = state.tool === 'select' ? 'default' : 'crosshair';
    requestDraw();
  });
  on('nav', () => { draft = null; });
}

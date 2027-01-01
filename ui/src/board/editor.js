// Board editor: view, selection, placing components, routing tracks, drawing the outline, cut-outs and
// zones.

import {
  state, on, emit, mutate, beginGesture, touch, endGesture, cancelGesture, inGesture, uid, findBoard, selectBoard,
  setBoardTool, undo, redo,
} from '../store.js';
import { toolKey, toolPointer, toolPress } from '../shell.js';
import { toast } from '../ui.js';
import { nextFrame } from '../frame.js';
import * as M from './model.js';
import {
  isRing, ringAt, putRing, addCutout, told, outlineOf, cutoutsOf, pointsOfRing, made, reshape, pickCorner, pickSide, removePicked, handles, dragged,
} from './shape.js';
import { renderBoard } from './render.js';
import { footprintByName, placeFree } from './board.js';
import { routing, cancel as cancelRoute, finish as finishRoute, live } from './route/session.js';
import { grab, release } from './route/tools.js';
import { trackPoints, nearestOn, corners, setCorners } from './route/arcs.js';

let canvas;
let hooks = {};
const mouse = { x: 0, y: 0, sx: 0, sy: 0, inside: false };
/** Pan, rubber band, or a move in progress. */
let drag = null;
/** The outline, zone, area or line being drawn: { pts }. */
let poly = null;
let spaceDown = false;
let drawQueued = false;

const pcb = () => state.pcb;
const view = () => state.pcb.view;
const active = () => state.mode === 'board';
const px = () => 1 / view().k;

export function requestBoardDraw() {
  if (drawQueued || !canvas || !state.project) return;
  drawQueued = true;
  nextFrame(() => {
    drawQueued = false;
    if (active()) draw();
  });
}

// ---- view ----------------------------------------------------------------------------------------

function contentBox() {
  const b = M.board();
  if (!b) return null;
  const box = [Infinity, Infinity, -Infinity, -Infinity];
  const add = (x, y) => { box[0] = Math.min(box[0], x); box[1] = Math.min(box[1], y); box[2] = Math.max(box[2], x); box[3] = Math.max(box[3], y); };
  for (const p of outlineOf(b)) add(p[0], p[1]);
  for (const c of b.components) { const cb = M.componentBox(c); add(cb[0], cb[1]); add(cb[2], cb[3]); }
  for (const t of b.tracks || []) for (const p of trackPoints(t)) add(p[0], p[1]);
  for (const v of b.vias || []) add(v.x, v.y);
  return isFinite(box[0]) ? box : null;
}

export function fitBoard() {
  if (!canvas) return;
  const w = canvas.clientWidth, h = canvas.clientHeight;
  if (!w || !h) return;
  const v = view();
  const b = contentBox();
  if (!b) {
    v.k = 8;
    v.x = -w / v.k / 2;
    v.y = -h / v.k / 2;
  } else {
    const left = 64, bottom = 40, pad = 4;
    const fw = Math.max(80, w - left), fh = Math.max(80, h - bottom);
    v.k = Math.min(60, Math.max(0.5, Math.min(fw / (b[2] - b[0] + pad * 2), fh / (b[3] - b[1] + pad * 2))));
    v.x = (b[0] + b[2]) / 2 - (left + fw / 2) / v.k;
    v.y = (b[1] + b[3]) / 2 - fh / v.k / 2;
  }
  requestBoardDraw();
  emit('view');
}

export function centerOnBoard(x, y, minZoom = 14) {
  const v = view();
  v.k = Math.max(v.k, minZoom);
  v.x = x - canvas.clientWidth / v.k / 2;
  v.y = y - canvas.clientHeight / v.k / 2;
  requestBoardDraw();
  emit('view');
}

function zoomAt(sx, sy, factor) {
  const v = view();
  const k = Math.min(400, Math.max(0.3, v.k * factor));
  v.x += sx / v.k - sx / k;
  v.y += sy / v.k - sy / k;
  v.k = k;
  requestBoardDraw();
  emit('view');
}

export function zoomBoardBy(factor) {
  zoomAt(canvas.clientWidth / 2, canvas.clientHeight / 2, factor);
}

function updateMouse(e) {
  const r = canvas.getBoundingClientRect();
  mouse.sx = e.clientX - r.left;
  mouse.sy = e.clientY - r.top;
  mouse.x = view().x + mouse.sx / view().k;
  mouse.y = view().y + mouse.sy / view().k;
  mouse.inside = true;
}

// ---- what is under the cursor ------------------------------------------------------------------

const layerVisible = (i) => !pcb().hidden.has('cu' + i);
const spanVisible = (a, b) => { for (let i = Math.min(a, b); i <= Math.max(a, b); i++) if (layerVisible(i)) return true; return false; };

const drawingVisible = (d) => !pcb().hidden.has(d.layer);
const keepoutVisible = (k) => !pcb().hidden.has('keepouts') && Array.from({ length: M.bottomLayer() + 1 }, (_, i) => i).some((i) => layerVisible(i) && M.keepoutOn(k, i));

/** The pad under a point, preferring one on the active layer. */
function padAt(x, y, slack = 0) {
  let best = null;
  for (const p of M.placedPads()) {
    if (p.kind === 'npth' || !spanVisible(p.first, p.last) || !M.hitPad(p, x, y, slack)) continue;
    const onActive = pcb().layer >= p.first && pcb().layer <= p.last;
    if (!best || (onActive && !best.onActive)) best = { pad: p, onActive };
  }
  return best?.pad || null;
}

function viaAt(x, y, slack = 0) {
  for (const v of M.board()?.vias || []) {
    if (spanVisible(v.from, v.to) && Math.hypot(x - v.x, y - v.y) <= v.diameter / 2 + slack) return v;
  }
  return null;
}

/** The nearest track under a point: { track, segment, dist }, the active layer first. */
export function trackAt(x, y, slack = 0) {
  let best = null;
  for (const t of M.board()?.tracks || []) {
    if (!layerVisible(t.layer)) continue;
    for (let i = 1; i < t.pts.length; i++) {
      const near = nearestOn(t, i - 1, x, y);
      const d = Math.hypot(near[0] - x, near[1] - y);
      if (d > t.width / 2 + slack) continue;
      const rank = (t.layer === pcb().layer ? 0 : 1000) + d;
      if (!best || rank < best.rank) best = { track: t, segment: i - 1, dist: d, rank };
    }
  }
  return best;
}

function polygonEdgeAt(pts, x, y, slack, open = false) {
  for (let i = 0; i < pts.length - (open ? 1 : 0); i++) {
    const a = pts[i], b = pts[(i + 1) % pts.length];
    if (M.distToSeg(x, y, a[0], a[1], b[0], b[1]) <= slack) return i;
  }
  return -1;
}

/** Selection key of the topmost thing at a point, or null. */
function hitTest(x, y) {
  const b = M.board();
  if (!b) return null;
  const slack = 3 * px();
  const via = viaAt(x, y, slack);
  if (via) return 'v:' + via.id;
  const tr = trackAt(x, y, slack);
  if (tr) return 't:' + tr.track.id;
  for (const d of b.drawings || []) if (drawingVisible(d) && M.onDrawing(d, x, y, slack)) return 'd:' + d.id;
  let best = null;
  for (const c of b.components) {
    if (!M.onComponent(c, x, y, slack)) continue;
    const box = M.footprintBox(M.footprintOf(c));
    const area = (box[2] - box[0]) * (box[3] - box[1]);
    if (!best || area < best.area) best = { c, area };
  }
  if (best) return 'c:' + best.c.ref;
  for (const z of b.zones || []) if (layerVisible(z.layer) && polygonEdgeAt(z.outline, x, y, 4 * px()) >= 0) return 'z:' + z.id;
  for (const k of b.keepouts || []) if (keepoutVisible(k) && polygonEdgeAt(k.outline, x, y, 4 * px()) >= 0) return 'k:' + k.id;
  const cut = cutoutsOf(b).findIndex((c) => polygonEdgeAt(c, x, y, 4 * px()) >= 0);
  if (cut >= 0) return 'x:' + cut;
  if ((b.outline || []).length >= 2 && polygonEdgeAt(outlineOf(b), x, y, 4 * px()) >= 0) return 'outline';
  return null;
}

/**
 * Where a routing click lands: on a pad, a via, a track, or the grid.
 * Returns { x, y, snapped, net, pad, via, track }.
 */
export function snapPoint(x, y) {
  const slack = 2 * px();
  const pad = padAt(x, y, slack);
  if (pad) return { x: pad.x, y: pad.y, snapped: true, net: pad.net, pad };
  const via = viaAt(x, y, slack);
  if (via) return { x: via.x, y: via.y, snapped: true, net: via.net, via };
  const tr = trackAt(x, y, slack);
  if (tr) {
    const t = tr.track;
    for (const p of [t.pts[0], t.pts[t.pts.length - 1], t.pts[tr.segment], t.pts[tr.segment + 1]]) {
      if (Math.hypot(p[0] - x, p[1] - y) <= Math.max(t.width / 2, 5 * px())) return { x: p[0], y: p[1], snapped: true, net: t.net, track: t };
    }
    const [cx, cy] = nearestOn(t, tr.segment, x, y);
    return { x: M.tidy(cx), y: M.tidy(cy), snapped: true, net: t.net, track: t };
  }
  const g = pcb().grid;
  return { x: M.tidy(M.snapTo(x, g)), y: M.tidy(M.snapTo(y, g)), snapped: false, net: null };
}

/** What the status bar says about the place under the cursor. */
function describeAt(x, y) {
  const pad = padAt(x, y);
  if (pad) return `${pad.ref} pad ${pad.number}${pad.net ? ' · ' + pad.net : ' · not connected'}`;
  const via = viaAt(x, y);
  if (via) return `Via · ${via.net || 'no net'}`;
  const tr = trackAt(x, y);
  if (tr) return `Track · ${tr.track.net || 'no net'} · ${M.layerName(tr.track.layer)} · ${tr.track.width} mm`;
  const zone = layerVisible(pcb().layer) && M.copperAt(x, y, pcb().layer);
  if (zone) return `Zone · ${zone.net || 'no net'} · ${M.layerName(zone.layer)}`;
  return '';
}

// ---- vias ----------------------------------------------------------------------------------------

function placeVia() {
  const s = snapPoint(mouse.x, mouse.y);
  // On bare copper of a zone the via joins that zone to the other layers.
  const net = s.snapped ? s.net : pcb().highlightNet || M.copperAt(s.x, s.y, pcb().layer)?.net;
  if (s.via) return;
  if (!net) return toast('Place a via on a track, a pad or a zone, or highlight a net first to add a via for it.');
  const r = M.rules();
  const id = uid('v');
  mutate((p) => { p.board.vias.push({ id, net, x: s.x, y: s.y, diameter: r.viaDiameter, drill: r.viaDrill, from: 0, to: M.bottomLayer(p.board) }); });
}

// ---- outline, zones, areas, lines ---------------------------------------------------------------------------

function gridPoint() {
  const g = pcb().grid;
  return [M.tidy(M.snapTo(mouse.x, g)), M.tidy(M.snapTo(mouse.y, g))];
}

/** The tools that click corners. Each puts what was drawn on the board and gives its selection key. */
const DRAWN = {
  outline: (board, pts) => { putRing(board, 'outline', { pts }); return 'outline'; },
  zone: (board, pts, opts) => {
    const id = uid('z');
    (board.zones ||= []).push({ id, net: opts.net ?? M.defaultZoneNet(), layer: pcb().layer, outline: pts });
    return 'z:' + id;
  },
  cutout: (board, pts) => addCutout(board, cutoutFrom(pts)),
  keepout: (board, pts, opts) => {
    const id = uid('k');
    const layers = opts.layer != null ? { layers: [opts.layer] } : {};
    (board.keepouts ||= []).push({ id, ...layers, outline: pts, tracks: true, vias: true, copper: true });
    return 'k:' + id;
  },
  line: (board, pts, opts, closed) => {
    const id = uid('d');
    const width = opts.width ? { width: opts.width } : {};
    (board.drawings ||= []).push({ id, layer: drawingLayer(), ...width, t: 'line', pts, ...(closed && { closed: true }) });
    return 'd:' + id;
  },
};
/** The clicks that the tool needs: as many as there are corners, or this number. */
const clicks = () => (pcb().tool === 'cutout' && { round: 1, slot: 2, rect: 2 }[pcb().toolOpts.shape]) || null;
/** The cut-out that the clicked points make, in the shape the tool is set to. */
function cutoutFrom(pts) {
  const { shape, size, width, radius } = pcb().toolOpts;
  const [from, to] = pts;
  if (shape === 'round') return made({ kind: 'circle', at: from, d: size || ROUND });
  if (shape === 'slot') return made({ kind: 'slot', from, to, d: width || M.rules().cutter || M.USUAL_RULES.cutter });
  if (shape === 'rect') return made({ kind: 'rect', from, to, ...(radius && { radius }) });
  return { pts };
}
/** Diameter of a round cut-out unless the bar says another one. */
export const ROUND = 5;
/** The layer new text and lines go on: as chosen, else the silkscreen of the side being worked on. */
export const drawingLayer = () => pcb().toolOpts.layer || (pcb().layer === M.bottomLayer() ? 'silk-bottom' : 'silk-top');

function polyClick() {
  const p = gridPoint();
  if (!poly) poly = { pts: [] };
  const first = poly.pts[0];
  if (poly.pts.length >= 3 && Math.hypot(first[0] - mouse.x, first[1] - mouse.y) <= 7 * px()) return commitPoly(true);
  const last = poly.pts[poly.pts.length - 1];
  if (!last || last[0] !== p[0] || last[1] !== p[1]) poly.pts.push(p);
  if (poly.pts.length === clicks()) return commitPoly();
  requestBoardDraw();
}

function commitPoly(closed = false) {
  const { tool, toolOpts } = pcb();
  if (!poly || poly.pts.length < (clicks() || (tool === 'line' ? 2 : 3))) { poly = null; return requestBoardDraw(); }
  const pts = poly.pts;
  poly = null;
  if (toolOpts.shape === 'rect' && (pts[0][0] === pts[1][0] || pts[0][1] === pts[1][1])) return requestBoardDraw();
  let key;
  mutate((p) => { key = DRAWN[tool](p.board, pts, toolOpts, closed); });
  setBoardTool('select');
  selectBoard([key]);
}

/** The text the text tool puts down, at the pointer. */
function textAtPointer() {
  const { text = 'Text', size = 1 } = pcb().toolOpts;
  const [x, y] = gridPoint();
  return { layer: drawingLayer(), t: 'text', x, y, text, size, anchor: 'middle' };
}

function placeText() {
  const d = { id: uid('d'), ...textAtPointer() };
  if (!d.text.trim()) return toast('Type the text in the bar at the top first.');
  mutate((p) => { (p.board.drawings ||= []).push(d); });
  setBoardTool('select');
  selectBoard(['d:' + d.id]);
}

/** The footprint that hangs on the pointer: { comp, fp }, or null. */
function footprintAtPointer() {
  const { footprint, rot = 0, side = 'top' } = pcb().toolOpts;
  const fp = footprintByName(footprint);
  if (!fp) return null;
  const [x, y] = gridPoint();
  return { fp, comp: { footprint, x, y, rot, side } };
}

/** Put the footprint down; the tool stays, for the next hole. */
function placeFootprint() {
  const comp = footprintAtPointer()?.comp;
  // The second press of a double click.
  if (!comp || M.board().components.some((c) => c.free && c.footprint === comp.footprint && c.x === comp.x && c.y === comp.y)) return;
  placeFree(comp.footprint, comp);
}

// ---- editing the selection -----------------------------------------------------------------------

function selectedItems() {
  return [...pcb().selection].map((key) => ({ key, ...(findBoard(key) || {}) })).filter((s) => s.item);
}

/**
 * Track ends that sit on a pad of one of `comps` (or on one of `vias`), so they can follow it.
 * Returns [{ track, index, pad: index into placedPads() | null, via, dx, dy, sharp: its corners, if it has arcs }].
 */
function attachments(comps, vias, skip) {
  const list = [];
  const b = M.board();
  const pads = M.placedPads();
  for (const t of b.tracks || []) {
    if (skip.has(t) || t.locked) continue;
    const sharp = t.arcs?.length ? corners(t) : null;
    for (const index of t.pts.length > 1 ? [0, t.pts.length - 1] : []) {
      const [x, y] = t.pts[index];
      const pi = pads.findIndex((p) => comps.has(p.comp) && p.net === t.net && t.layer >= p.first && t.layer <= p.last && M.hitPad(p, x, y, 1e-6));
      if (pi >= 0) { list.push({ track: t, index, sharp, pad: pi, dx: x - pads[pi].x, dy: y - pads[pi].y }); continue; }
      const via = [...vias].find((v) => v.net === t.net && Math.hypot(v.x - x, v.y - y) <= v.diameter / 2);
      if (via) list.push({ track: t, index, sharp, via, dx: x - via.x, dy: y - via.y });
    }
  }
  return list;
}

/** Move an end of a track; `sharp` is what `corners` gave for it, and its round corners stay round. */
function putEnd(track, index, p, sharp) {
  if (!sharp) { track.pts[index] = p; return; }
  sharp.pts[index ? sharp.pts.length - 1 : 0] = p;
  setCorners(track, sharp);
}

function follow(list, keepOffset) {
  const pads = M.placedPads();
  for (const a of list) {
    const target = a.via || pads[a.pad];
    if (!target) continue;
    putEnd(a.track, a.index, [M.tidy(target.x + (keepOffset ? a.dx : 0)), M.tidy(target.y + (keepOffset ? a.dy : 0))], a.sharp);
  }
}

/** What a person moves or reshapes is no longer the autorouter's to change. */
const byHand = (...items) => items.forEach((item) => { delete item.auto; });

function movable(items) {
  return items.filter((s) => !s.item.locked || s.kind === 'outline');
}

export function rotateBoardSelection(step = 90) {
  const items = movable(selectedItems()).filter((s) => s.kind === 'component');
  if (!items.length) return selectedItems().some((s) => s.kind === 'component') ? toast('Locked components stay where they are. Press L to unlock.') : undefined;
  mutate(() => {
    const comps = new Set(items.map((s) => s.item));
    const att = attachments(comps, new Set(), new Set());
    let cx = 0, cy = 0;
    for (const c of comps) { cx += c.x; cy += c.y; }
    cx /= comps.size; cy /= comps.size;
    const g = pcb().grid;
    for (const c of comps) {
      if (comps.size > 1) {
        const dx = c.x - cx, dy = c.y - cy;
        const a = (step * Math.PI) / 180;
        c.x = M.tidy(M.snapTo(cx + dx * Math.cos(a) - dy * Math.sin(a), g));
        c.y = M.tidy(M.snapTo(cy + dx * Math.sin(a) + dy * Math.cos(a), g));
      }
      c.rot = (((c.rot || 0) + step) % 360 + 360) % 360;
    }
    state.rev++;
    follow(att, false);
  });
}

export function flipBoardSelection() {
  const items = movable(selectedItems()).filter((s) => s.kind === 'component');
  if (!items.length) return;
  mutate(() => { for (const { item } of items) item.side = item.side === 'bottom' ? 'top' : 'bottom'; });
}

export function lockBoardSelection() {
  const items = selectedItems().filter((s) => ['component', 'track', 'via', 'zone'].includes(s.kind));
  if (!items.length) return;
  const lock = items.some((s) => !s.item.locked);
  mutate(() => { for (const { item } of items) { if (lock) item.locked = true; else delete item.locked; } });
  toast(lock ? 'Locked: stays in place when the board is rearranged.' : 'Unlocked.');
}

const THREE = 'A shape needs at least three corners.';

export function deleteBoardSelection() {
  const items = selectedItems();
  if (!items.length) return;
  // With corners picked it is about those.
  if (items.length === 1 && isRing(items[0].key)) {
    try { if (removePicked(items[0].key)) return; } catch { return toast(THREE); }
  }
  // A component goes with its part in the schematic, unless it is only on the board.
  const gone = items.filter((s) => (s.kind === 'component' ? s.item.free : s.kind !== 'outline') && !s.item.locked);
  if (!gone.length) {
    if (items.some((s) => s.kind === 'component' && !s.item.free)) toast('Components follow the schematic: remove the part there, then update the board.');
    else if (items.some((s) => s.kind === 'outline')) toast('The board needs an outline. Draw a new one with the outline tool.');
    else toast('Locked. Press L to unlock.');
    return;
  }
  const dead = new Set(gone.map((s) => s.item));
  // Cut-outs are known by their place in the list, which changes.
  selectBoard(items.filter((s) => !dead.has(s.item) && s.kind !== 'cutout').map((s) => s.key));
  mutate((p) => {
    for (const list of ['components', 'tracks', 'vias', 'zones', 'keepouts', 'drawings']) {
      if (p.board[list]) p.board[list] = p.board[list].filter((x) => !dead.has(x));
    }
    for (let i = (p.board.cutouts || []).length - 1; i >= 0; i--) if (dead.has(p.board.cutouts[i])) putRing(p.board, 'x:' + i, null);
  });
}

function nudge(dx, dy) {
  const items = movable(selectedItems());
  if (!items.length) return;
  mutate(() => {
    const comps = new Set(items.filter((s) => s.kind === 'component').map((s) => s.item));
    const vias = new Set(items.filter((s) => s.kind === 'via').map((s) => s.item));
    const tracks = new Set(items.filter((s) => s.kind === 'track').map((s) => s.item));
    const att = attachments(comps, vias, tracks);
    byHand(...vias, ...tracks);
    for (const c of comps) { c.x = M.tidy(c.x + dx); c.y = M.tidy(c.y + dy); }
    for (const v of vias) { v.x = M.tidy(v.x + dx); v.y = M.tidy(v.y + dy); }
    for (const s of items) {
      if (s.kind === 'drawing') M.moveDrawing(s.item, s.item, dx, dy);
      else M.pointsOf(s)?.forEach((p) => { p[0] = M.tidy(p[0] + dx); p[1] = M.tidy(p[1] + dy); });
    }
    state.rev++;
    follow(att, true);
  });
}

function selectAllBoard() {
  const b = M.board();
  if (!b) return;
  selectBoard([
    ...b.components.map((c) => 'c:' + c.ref), ...b.tracks.map((t) => 't:' + t.id), ...b.vias.map((v) => 'v:' + v.id), ...(b.drawings || []).map((d) => 'd:' + d.id),
  ]);
}

export function setLayer(i) {
  const b = M.board();
  if (!b || i < 0 || i > M.bottomLayer(b)) return;
  pcb().layer = i;
  pcb().hidden.delete('cu' + i);
  emit('layers');
  requestBoardDraw();
}

// ---- pointer --------------------------------------------------------------------------------------

/** Handles of the selected shape or track near the cursor: { pts, index }, { pts, edge } or { knob }. */
function handleAt(x, y) {
  const sel = selectedItems();
  if (sel.length !== 1) return null;
  const { kind, item, key } = sel[0];
  const pts = M.pointsOf(sel[0]);
  if (!pts || item.locked) return null;
  const open = M.isOpen(sel[0]);
  const r = 6 * px();
  if (isRing(key)) {
    const ring = ringAt(M.board(), key), t = told(ring);
    const knob = handles(ring, px()).find((h) => Math.hypot(h.x - x, h.y - y) <= r);
    if (knob) return knob.type === 'corner' ? { pts, index: knob.index, kind, key } : { knob, kind, key };
    // A round hole or a slot is taken along by its edge.
    if (t.circle || t.slot) return null;
    const edge = t.sides.findIndex((s) => polygonEdgeAt(s.points, x, y, 4 * px(), true) >= 0);
    return edge >= 0 ? { pts, edge, kind, key } : null;
  }
  const index = pts.findIndex((p) => Math.hypot(p[0] - x, p[1] - y) <= r);
  if (index >= 0) return { pts, index, kind, open };
  if (kind === 'track') {
    const tr = trackAt(x, y, 3 * px());
    return tr && tr.track === item ? { pts, edge: tr.segment, kind, open: true } : null;
  }
  const edge = polygonEdgeAt(pts, x, y, 4 * px(), open);
  return edge >= 0 ? { pts, edge, kind, open } : null;
}

function beginMove() {
  const items = movable(selectedItems());
  if (!items.length) {
    toast('Locked. Press L to unlock.');
    return false;
  }
  beginGesture();
  // The gesture snapshot does not replace objects, but look them up again to be sure.
  const fresh = movable(selectedItems());
  const comps = new Set(fresh.filter((s) => s.kind === 'component').map((s) => s.item));
  const vias = new Set(fresh.filter((s) => s.kind === 'via').map((s) => s.item));
  const tracks = new Set(fresh.filter((s) => s.kind === 'track').map((s) => s.item));
  drag.att = attachments(comps, vias, tracks);
  byHand(...vias, ...tracks);
  drag.orig = [
    ...[...comps].map((c) => ({ o: c, x: c.x, y: c.y })),
    ...[...vias].map((v) => ({ o: v, x: v.x, y: v.y })),
  ];
  drag.polys = fresh.filter((s) => s.kind !== 'drawing' && M.pointsOf(s)).map((s) => ({ to: M.pointsOf(s), pts: M.pointsOf(s).map((p) => [...p]) }));
  drag.drawings = fresh.filter((s) => s.kind === 'drawing').map((s) => ({ o: s.item, from: JSON.parse(JSON.stringify(s.item)) }));
  const first = drag.drawings[0]?.from;
  drag.anchor = drag.orig[0] ? [drag.orig[0].x, drag.orig[0].y] : drag.polys[0]?.pts[0] || (first && (first.pts?.[0] || [first.x ?? first.cx, first.y ?? first.cy])) || [drag.x0, drag.y0];
  return true;
}

function moveTo(x, y) {
  const g = pcb().grid;
  const dx = M.snapTo(drag.anchor[0] + (x - drag.x0), g) - drag.anchor[0];
  const dy = M.snapTo(drag.anchor[1] + (y - drag.y0), g) - drag.anchor[1];
  for (const s of drag.orig) { s.o.x = M.tidy(s.x + dx); s.o.y = M.tidy(s.y + dy); }
  for (const s of drag.polys) s.pts.forEach((p, i) => { s.to[i] = [M.tidy(p[0] + dx), M.tidy(p[1] + dy)]; });
  for (const s of drag.drawings) M.moveDrawing(s.o, s.from, dx, dy);
  state.rev++;
  follow(drag.att, true);
  touch();
}

/** The pointer as tools of features get it: board coordinates in mm, also snapped to the grid. */
const at = (event) => { const [gx, gy] = gridPoint(); return { x: mouse.x, y: mouse.y, gx, gy, event }; };

function onPointerDown(e) {
  if (!active()) return;
  canvas.focus();
  updateMouse(e);
  canvas.setPointerCapture(e.pointerId);
  if (e.button === 1 || spaceDown || (e.button === 2 && !routing() && !poly)) {
    drag = { type: 'pan', sx: e.clientX, sy: e.clientY, vx: view().x, vy: view().y };
    canvas.style.cursor = 'grabbing';
    return;
  }
  if (e.button === 2) {
    if (routing()) finishRoute();
    else if (poly) commitPoly();
    return;
  }
  if (e.button !== 0) return;
  const b = M.board();
  if (!b) return;
  const tool = pcb().tool;
  if (tool === 'via') return placeVia();
  if (DRAWN[tool]) return polyClick();
  if (tool === 'text') return placeText();
  if (tool === 'footprint') return placeFootprint();
  if (toolPointer('down', at(e))) return requestBoardDraw();

  const handle = handleAt(mouse.x, mouse.y);
  // A track goes along with what the rules allow; its loose ends are put where the pointer is.
  const inTrack = handle?.kind === 'track' && !(e.altKey && handle.index != null) && handle.index !== 0 && handle.index !== handle.pts.length - 1;
  if (handle && !inTrack) {
    if (e.altKey && handle.key && handle.index != null) {
      if (handle.pts.length <= 3) return toast(THREE);
      return reshape(handle.key, [{ do: 'remove', corner: handle.index }]);
    }
    if (e.altKey && handle.index != null) {
      const min = handle.open ? 2 : 3;
      if (handle.pts.length > min) {
        mutate(() => {
          const { item } = selectedItems()[0];
          byHand(item);
          if (!item.arcs?.length) return handle.pts.splice(handle.index, 1);
          // The corner goes, whether it is round or not.
          const c = corners(item), n = c.from[handle.index];
          c.pts.splice(n, 1);
          c.radius.splice(n, 1);
          c.arcs = c.arcs.filter((a) => a.at !== n).map((a) => ({ ...a, at: a.at - (a.at > n) }));
          if (c.pts.length > 1) setCorners(item, c);
        });
      }
      return;
    }
    drag = { type: 'handle', handle, x0: mouse.x, y0: mouse.y, sx: mouse.sx, sy: mouse.sy, toggle: e.shiftKey, started: false };
    return;
  }
  const key = hitTest(mouse.x, mouse.y);
  if (key) {
    if (e.shiftKey) selectBoard([key], { toggle: true });
    else if (!pcb().selection.has(key)) selectBoard([key]);
    if (!e.shiftKey) drag = { type: 'move', x0: mouse.x, y0: mouse.y, sx: mouse.sx, sy: mouse.sy, started: false };
  } else {
    drag = { type: 'band', x0: mouse.x, y0: mouse.y, add: e.shiftKey };
  }
}

function onPointerMove(e) {
  if (!active()) return;
  updateMouse(e);
  emit('pointer', { x: mouse.x, y: mouse.y, mm: true });
  if (drag?.type === 'pan') {
    view().x = drag.vx - (e.clientX - drag.sx) / view().k;
    view().y = drag.vy - (e.clientY - drag.sy) / view().k;
    emit('view');
  } else if (drag?.type === 'move') {
    if (!drag.started && Math.hypot(mouse.sx - drag.sx, mouse.sy - drag.sy) > 3) {
      // One track or via makes room for itself; several things are moved as they are.
      const { selection } = pcb();
      const pull = selection.size === 1 && grab([...selection][0], drag.x0, drag.y0);
      if (pull) drag = { type: 'route', pull };
      else {
        drag.started = beginMove();
        if (!drag.started) drag = null;
      }
    }
    if (drag?.type === 'route') drag.pull(mouse.x, mouse.y);
    else if (drag?.started) moveTo(mouse.x, mouse.y);
  } else if (drag?.type === 'route') {
    drag.pull(mouse.x, mouse.y);
  } else if (drag?.type === 'handle' && !drag.started && drag.handle.key && Math.hypot(mouse.sx - drag.sx, mouse.sy - drag.sy) <= 3) {
    // Perhaps only a click, to pick it.
  } else if (drag?.type === 'handle' && drag.handle.knob) {
    const { knob, key } = drag.handle;
    if (!drag.started) {
      beginGesture();
      drag.ring = JSON.parse(JSON.stringify(ringAt(M.board(), key)));
      drag.started = true;
    }
    const { ring, says } = dragged(drag.ring, knob, knob.x + mouse.x - drag.x0, knob.y + mouse.y - drag.y0, pcb().grid, px());
    putRing(M.board(), key, ring);
    drag.says = says;
    touch();
  } else if (drag?.type === 'handle') {
    if (!drag.started) {
      beginGesture();
      // Find the same points again in the project the gesture works on.
      drag.pts = M.pointsOf(selectedItems()[0]);
      const { item } = selectedItems()[0];
      byHand(item);
      if (item.arcs?.length) Object.assign(drag, { track: item, sharp: corners(item) });
      drag.orig = drag.pts.map((p) => [...p]);
      drag.started = true;
    }
    const g = pcb().grid;
    const h = drag.handle;
    const n = drag.pts.length;
    const idx = h.index != null ? [h.index] : h.open ? [h.edge, h.edge + 1] : [h.edge, (h.edge + 1) % n];
    const a = drag.orig[idx[0]];
    const dx = M.snapTo(a[0] + mouse.x - drag.x0, g) - a[0];
    const dy = M.snapTo(a[1] + mouse.y - drag.y0, g) - a[1];
    if (drag.sharp) putEnd(drag.track, idx[0], [M.tidy(a[0] + dx), M.tidy(a[1] + dy)], drag.sharp);
    else for (const i of idx) drag.pts[i] = [M.tidy(drag.orig[i][0] + dx), M.tidy(drag.orig[i][1] + dy)];
    touch();
  } else if (!drag) {
    toolPointer('move', at(e));
    emit('status', describeAt(mouse.x, mouse.y));
  }
  requestBoardDraw();
}

function onPointerUp(e) {
  if (!active()) return;
  updateMouse(e);
  if (!drag) toolPointer('up', at(e));
  if (drag?.type === 'pan') canvas.style.cursor = pcb().tool === 'select' ? 'default' : 'crosshair';
  else if (drag?.type === 'route') release();
  else if (drag?.type === 'move' || drag?.type === 'handle') {
    const { key, index, edge, knob } = drag.handle || {};
    if (drag.started) {
      endGesture();
      // The panel goes on with what was dragged.
      if (knob?.type === 'cut') pickCorner(key, knob.index);
      else if (knob?.type === 'bend') pickSide(key, knob.index);
    }
    else if (key && index != null) pickCorner(key, index, drag.toggle);
    else if (key && edge != null) pickSide(key, edge);
  }
  else if (drag?.type === 'band') {
    const x1 = Math.min(drag.x0, mouse.x), x2 = Math.max(drag.x0, mouse.x);
    const y1 = Math.min(drag.y0, mouse.y), y2 = Math.max(drag.y0, mouse.y);
    if (x2 - x1 < 3 * px() && y2 - y1 < 3 * px()) {
      if (!drag.add) {
        selectBoard([]);
        if (pcb().highlightNet) { pcb().highlightNet = null; emit('highlight'); }
      }
    } else {
      const b = M.board();
      const keys = [];
      const inside = (x, y) => x >= x1 && x <= x2 && y >= y1 && y <= y2;
      for (const c of b.components) {
        const box = M.componentBox(c);
        if (box[0] >= x1 && box[2] <= x2 && box[1] >= y1 && box[3] <= y2) keys.push('c:' + c.ref);
      }
      for (const t of b.tracks) if (layerVisible(t.layer) && trackPoints(t).every((p) => inside(p[0], p[1]))) keys.push('t:' + t.id);
      for (const v of b.vias) if (inside(v.x, v.y)) keys.push('v:' + v.id);
      const whole = (pts) => pts.every((p) => inside(p[0], p[1]));
      for (const z of b.zones || []) if (layerVisible(z.layer) && whole(z.outline)) keys.push('z:' + z.id);
      for (const k of b.keepouts || []) if (keepoutVisible(k) && whole(k.outline)) keys.push('k:' + k.id);
      for (const d of b.drawings || []) { const box = M.drawingBox(d); if (drawingVisible(d) && whole([[box[0], box[1]], [box[2], box[3]]])) keys.push('d:' + d.id); }
      cutoutsOf(b).forEach((c, i) => { if (whole(c)) keys.push('x:' + i); });
      selectBoard(keys, { add: drag.add });
    }
  }
  drag = null;
  requestBoardDraw();
}

function onDoubleClick(e) {
  if (!active()) return;
  updateMouse(e);
  if (routing()) return finishRoute();
  if (poly) return commitPoly();
  if (pcb().tool !== 'select') return;
  const handle = handleAt(mouse.x, mouse.y);
  if (handle && handle.edge != null && handle.kind !== 'track') {
    const p = gridPoint();
    if (handle.key) return reshape(handle.key, [{ do: 'insert', side: handle.edge, at: p }]);
    mutate(() => { handle.pts.splice(handle.edge + 1, 0, p); });
    return;
  }
  const key = hitTest(mouse.x, mouse.y);
  if (key?.startsWith('c:')) hooks.chooseFootprint?.(key.slice(2));
  else if (key?.startsWith('t:') || key?.startsWith('v:')) {
    // Double-click a track or via: select everything of its net that hangs together.
    const net = findBoard(key)?.item.net;
    const b = M.board();
    if (net) selectBoard([...b.tracks.filter((t) => t.net === net).map((t) => 't:' + t.id), ...b.vias.filter((v) => v.net === net).map((v) => 'v:' + v.id)]);
  }
}

function onWheel(e) {
  if (!active()) return;
  e.preventDefault();
  const r = canvas.getBoundingClientRect();
  const sx = e.clientX - r.left, sy = e.clientY - r.top;
  const wheelMouse = e.deltaX === 0 && Number.isInteger(e.deltaY) && Math.abs(e.deltaY) >= 50;
  if (e.ctrlKey || e.metaKey || wheelMouse) {
    zoomAt(sx, sy, Math.exp(-e.deltaY * (e.ctrlKey && !wheelMouse ? 0.012 : 0.0016)));
  } else {
    view().x += e.deltaX / view().k;
    view().y += e.deltaY / view().k;
    requestBoardDraw();
    emit('view');
  }
}

// ---- keyboard -------------------------------------------------------------------------------------

export function escapeBoard() {
  if (routing()) { drag = null; return cancelRoute(); }
  if (poly) { poly = null; return requestBoardDraw(); }
  if (inGesture()) { drag = null; cancelGesture(); return; }
  if (pcb().tool !== 'select') return setBoardTool('select');
  if (pcb().highlightNet) { pcb().highlightNet = null; emit('highlight'); }
  selectBoard([]);
}

function onKeyDown(e) {
  if (!active()) return;
  const el = document.activeElement;
  if (el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || el.isContentEditable)) return;
  if (document.querySelector('dialog[open]')) return;
  const mod = e.metaKey || e.ctrlKey;
  const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  const g = pcb().grid;
  let handled = true;
  if (toolPress(e)) requestBoardDraw();
  else if (mod) {
    if (k === 'z') { poly = null; (e.shiftKey ? redo : undo)(); }
    else if (k === 'y') redo();
    else if (k === 'a') selectAllBoard();
    else if (k === 's') hooks.save?.(e.shiftKey);
    else if (k === 'o') hooks.open?.();
    else handled = false;
  } else if (k === 'Escape') escapeBoard();
  else if (k === 'Delete' || k === 'Backspace') {
    if (poly) { poly.pts.pop(); if (!poly.pts.length) poly = null; requestBoardDraw(); }
    else deleteBoardSelection();
  } else if (k === 'Enter') { if (poly) commitPoly(); }
  else if (k === ' ') { spaceDown = true; canvas.style.cursor = 'grab'; }
  else if (k === 'r' && pcb().tool === 'footprint') { pcb().toolOpts.rot = ((pcb().toolOpts.rot || 0) + (e.shiftKey ? 270 : 90)) % 360; requestBoardDraw(); }
  else if (k === 'x' && pcb().tool === 'footprint') { pcb().toolOpts.side = pcb().toolOpts.side === 'bottom' ? 'top' : 'bottom'; requestBoardDraw(); }
  else if (k === 'r') rotateBoardSelection(e.shiftKey ? -90 : 90);
  else if (k === 'x') flipBoardSelection();
  else if (k === 'l') lockBoardSelection();
  else if (k === 'f') fitBoard();
  else if (k === '+' || k === '=') zoomBoardBy(1.25);
  else if (k === '-') zoomBoardBy(0.8);
  else if (k === 'ArrowLeft') nudge(-g, 0);
  else if (k === 'ArrowRight') nudge(g, 0);
  else if (k === 'ArrowUp') nudge(0, -g);
  else if (k === 'ArrowDown') nudge(0, g);
  else if (/^[1-9]$/.test(k)) setLayer(+k - 1);
  else if (k === 'PageDown' || k === 'PageUp') {
    const n = M.bottomLayer() + 1;
    setLayer((pcb().layer + (k === 'PageDown' ? 1 : n - 1)) % n);
  } else if (toolKey(k)) poly = null;
  else handled = false;
  if (handled) e.preventDefault();
}

// ---- drawing ----------------------------------------------------------------------------------------

function draw() {
  const overlay = {};
  const tool = pcb().tool;
  const shown = live();
  if (shown) {
    Object.assign(overlay, shown);
    const [x, y] = routing().step.end;
    if (drag?.type !== 'route') overlay.cursor = { x, y, snapped: !!routing().want?.exact && !routing().blocked };
  } else if (mouse.inside && ['route', 'pair', 'via'].includes(tool)) {
    const s = snapPoint(mouse.x, mouse.y);
    overlay.cursor = { x: s.x, y: s.y, snapped: s.snapped };
  }
  if (DRAWN[tool]) {
    const p = gridPoint();
    const pts = [...(poly?.pts || []), p];
    if (clicks()) {
      // The whole shape as it would be; before the first of two clicks there is none.
      const whole = mouse.inside && pts.length === clicks() && !(pcb().toolOpts.shape === 'rect' && (pts[0][0] === p[0] || pts[0][1] === p[1]));
      if (whole) Object.assign(overlay, { ghost: pointsOfRing(cutoutFrom(pts)), ghostClosed: true });
    } else if (pts.length > 1) Object.assign(overlay, { ghost: pts, ghostClosed: tool !== 'line' && pts.length > 2 });
    if (mouse.inside) overlay.cursor = { x: p[0], y: p[1], snapped: false };
  } else if (mouse.inside && tool === 'text') overlay.drawing = textAtPointer();
  else if (mouse.inside && tool === 'footprint') overlay.place = footprintAtPointer();
  if (drag?.says) overlay.says = { x: mouse.x, y: mouse.y, text: drag.says };
  if (drag?.type === 'band') overlay.band = { x1: Math.min(drag.x0, mouse.x), y1: Math.min(drag.y0, mouse.y), x2: Math.max(drag.x0, mouse.x), y2: Math.max(drag.y0, mouse.y) };
  renderBoard(canvas, overlay);
}

export function initBoardEditor(canvasEl, h = {}) {
  canvas = canvasEl;
  hooks = h;
  canvas.tabIndex = 0;
  canvas.addEventListener('pointerdown', onPointerDown);
  canvas.addEventListener('pointermove', onPointerMove);
  canvas.addEventListener('pointerup', onPointerUp);
  canvas.addEventListener('pointerleave', () => { mouse.inside = false; emit('status', ''); requestBoardDraw(); });
  canvas.addEventListener('dblclick', onDoubleClick);
  canvas.addEventListener('wheel', onWheel, { passive: false });
  canvas.addEventListener('contextmenu', (e) => e.preventDefault());
  window.addEventListener('keydown', onKeyDown);
  window.addEventListener('keyup', (e) => {
    if (e.key === ' ' && active()) { spaceDown = false; canvas.style.cursor = pcb().tool === 'select' ? 'default' : 'crosshair'; }
  });
  new ResizeObserver(requestBoardDraw).observe(canvas);
  for (const evt of ['draw', 'change', 'selection', 'analysis', 'drc', 'layers', 'highlight', 'mode']) on(evt, requestBoardDraw);
  on('tool', () => {
    if (!active()) return;
    poly = null;
    canvas.style.cursor = pcb().tool === 'select' ? 'default' : 'crosshair';
    requestBoardDraw();
  });
  on('project', () => { poly = null; drag = null; });
}

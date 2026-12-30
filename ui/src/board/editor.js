// Board editor: view, selection, placing components, routing tracks, drawing the outline and zones.

import {
  state, on, emit, mutate, beginGesture, touch, endGesture, cancelGesture, inGesture, uid, findBoard, selectBoard,
  setBoardTool, undo, redo,
} from '../store.js';
import { toolKey, toolPointer, toolPress } from '../shell.js';
import { toast } from '../ui.js';
import { nextFrame } from '../frame.js';
import * as M from './model.js';
import { renderBoard } from './render.js';

let canvas;
let hooks = {};
const mouse = { x: 0, y: 0, sx: 0, sy: 0, inside: false };
/** Pan, rubber band, or a move in progress. */
let drag = null;
/** The track being routed: { net, layer, width, pts, steps, posture }. */
let draft = null;
/** The outline or zone being drawn: { pts }. */
let poly = null;
let spaceDown = false;
let drawQueued = false;

const pcb = () => state.pcb;
const view = () => state.pcb.view;
const active = () => state.mode === 'board';
const px = () => 1 / view().k;

export function requestBoardDraw() {
  if (drawQueued || !canvas) return;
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
  for (const p of b.outline || []) add(p[0], p[1]);
  for (const c of b.components) { const cb = M.componentBox(c); add(cb[0], cb[1]); add(cb[2], cb[3]); }
  for (const t of b.tracks || []) for (const p of t.pts) add(p[0], p[1]);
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
function trackAt(x, y, slack = 0) {
  let best = null;
  for (const t of M.board()?.tracks || []) {
    if (!layerVisible(t.layer)) continue;
    for (let i = 1; i < t.pts.length; i++) {
      const d = M.distToSeg(x, y, t.pts[i - 1][0], t.pts[i - 1][1], t.pts[i][0], t.pts[i][1]);
      if (d > t.width / 2 + slack) continue;
      const rank = (t.layer === pcb().layer ? 0 : 1000) + d;
      if (!best || rank < best.rank) best = { track: t, segment: i - 1, dist: d, rank };
    }
  }
  return best;
}

function polygonEdgeAt(pts, x, y, slack) {
  for (let i = 0; i < pts.length; i++) {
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
  let best = null;
  for (const c of b.components) {
    const box = M.componentBox(c);
    if (x < box[0] - slack || y < box[1] - slack || x > box[2] + slack || y > box[3] + slack) continue;
    const area = (box[2] - box[0]) * (box[3] - box[1]);
    if (!best || area < best.area) best = { c, area };
  }
  if (best) return 'c:' + best.c.ref;
  for (const z of b.zones || []) if (layerVisible(z.layer) && polygonEdgeAt(z.outline, x, y, 4 * px()) >= 0) return 'z:' + z.id;
  if ((b.outline || []).length >= 2 && polygonEdgeAt(b.outline, x, y, 4 * px()) >= 0) return 'outline';
  return null;
}

/**
 * Where a routing click lands: on a pad, a via, a track, or the grid.
 * Returns { x, y, snapped, net, pad, via, track }.
 */
function snapPoint(x, y) {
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
    const a = t.pts[tr.segment], b = t.pts[tr.segment + 1];
    const [cx, cy] = M.closestOnSeg(x, y, a[0], a[1], b[0], b[1]);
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
  return '';
}

// ---- routing --------------------------------------------------------------------------------------

/** Corner points from `a` to `b` with one 45° bend: diagonal first or straight first. */
function bend(a, b, posture) {
  const dx = b[0] - a[0], dy = b[1] - a[1];
  const ax = Math.abs(dx), ay = Math.abs(dy);
  if (ax < 1e-6 || ay < 1e-6 || Math.abs(ax - ay) < 1e-6) return [b];
  const d = Math.min(ax, ay);
  const diag = [Math.sign(dx) * d, Math.sign(dy) * d];
  const corner = posture === 'diag' ? [a[0] + diag[0], a[1] + diag[1]] : [b[0] - diag[0], b[1] - diag[1]];
  return [[M.tidy(corner[0]), M.tidy(corner[1])], b];
}

function simplify(pts) {
  const out = [];
  for (const p of pts) {
    const q = [M.tidy(p[0]), M.tidy(p[1])];
    const n = out.length;
    if (n && Math.hypot(out[n - 1][0] - q[0], out[n - 1][1] - q[1]) < 1e-6) continue;
    if (n >= 2) {
      const a = out[n - 2], b = out[n - 1];
      const cross = (b[0] - a[0]) * (q[1] - b[1]) - (b[1] - a[1]) * (q[0] - b[0]);
      const dot = (b[0] - a[0]) * (q[0] - b[0]) + (b[1] - a[1]) * (q[1] - b[1]);
      if (Math.abs(cross) < 1e-9 && dot > 0) { out[n - 1] = q; continue; }
    }
    out.push(q);
  }
  return out;
}

function widthFor(net) {
  return pcb().toolOpts.width || M.rulesFor(net).trackWidth;
}

function startRoute() {
  const s = snapPoint(mouse.x, mouse.y);
  if (s.pad && !s.pad.net) return toast('This pad is not connected in the schematic.');
  if (!s.snapped) return toast('Start a track on a pad, a via or another track.');
  let layer = pcb().layer;
  if (s.pad && !(layer >= s.pad.first && layer <= s.pad.last)) layer = s.pad.first;
  if (s.track) layer = s.track.layer;
  if (s.via && !(layer >= Math.min(s.via.from, s.via.to) && layer <= Math.max(s.via.from, s.via.to))) layer = s.via.from;
  setLayer(layer);
  draft = { net: s.net || '', layer, width: widthFor(s.net || ''), pts: [[s.x, s.y]], steps: [], posture: 'diag' };
  pcb().highlightNet = draft.net || null;
  emit('highlight');
  requestBoardDraw();
}

/** Where the next click would take the track: { pts, end, blocked }. */
function routePreview() {
  const s = snapPoint(mouse.x, mouse.y);
  const last = draft.pts[draft.pts.length - 1];
  const blocked = s.snapped && s.net !== draft.net && !(s.track && !s.track.net);
  return { pts: [last, ...bend(last, [s.x, s.y], draft.posture)], end: s, blocked };
}

function commitRoute() {
  if (!draft) return;
  const pts = simplify(draft.pts);
  const d = draft;
  draft = null;
  if (pts.length >= 2) {
    const id = uid('t');
    mutate((p) => { p.board.tracks.push({ id, net: d.net, layer: d.layer, width: d.width, pts }); });
  }
  requestBoardDraw();
}

function routeClick() {
  const pv = routePreview();
  if (pv.blocked) return toast(pv.end.net ? `That belongs to net ${pv.end.net}, not ${draft.net}.` : 'That pad is not connected in the schematic.');
  const before = draft.pts.length;
  draft.pts.push(...pv.pts.slice(1));
  draft.pts = simplify(draft.pts);
  draft.steps.push(before);
  const s = pv.end;
  const lands = s.snapped && s.net === draft.net
    && (!s.pad || (draft.layer >= s.pad.first && draft.layer <= s.pad.last))
    && (!s.track || s.track.layer === draft.layer);
  if (lands && draft.pts.length >= 2) commitRoute();
  else requestBoardDraw();
}

/** Drop a via at the cursor and carry on routing on the other side. */
function routeVia() {
  const pv = routePreview();
  if (pv.blocked || pv.end.pad) return toast('A via needs free space: move off the pad first.');
  const b = M.board();
  const r = M.rules();
  const bottom = M.bottomLayer(b);
  const pts = simplify([...draft.pts, ...pv.pts.slice(1)]);
  const end = pts[pts.length - 1];
  const d = draft;
  const next = d.layer === 0 ? bottom : d.layer === bottom ? 0 : d.layer + 1;
  mutate((p) => {
    if (pts.length >= 2) p.board.tracks.push({ id: uid('t'), net: d.net, layer: d.layer, width: d.width, pts });
    p.board.vias.push({ id: uid('v'), net: d.net, x: end[0], y: end[1], diameter: r.viaDiameter, drill: r.viaDrill, from: 0, to: bottom });
  });
  setLayer(next);
  draft = { net: d.net, layer: next, width: d.width, pts: [[end[0], end[1]]], steps: [], posture: d.posture };
  requestBoardDraw();
}

function placeVia() {
  const s = snapPoint(mouse.x, mouse.y);
  const net = s.snapped ? s.net : pcb().highlightNet;
  if (s.via) return;
  if (!net) return toast('Place a via on a track or pad, or highlight a net first to add a via for it.');
  const r = M.rules();
  const id = uid('v');
  mutate((p) => { p.board.vias.push({ id, net, x: s.x, y: s.y, diameter: r.viaDiameter, drill: r.viaDrill, from: 0, to: M.bottomLayer(p.board) }); });
}

// ---- outline and zones ---------------------------------------------------------------------------

function gridPoint() {
  const g = pcb().grid;
  return [M.tidy(M.snapTo(mouse.x, g)), M.tidy(M.snapTo(mouse.y, g))];
}

function polyClick() {
  const p = gridPoint();
  if (!poly) poly = { pts: [] };
  const first = poly.pts[0];
  if (poly.pts.length >= 3 && Math.hypot(first[0] - mouse.x, first[1] - mouse.y) <= 7 * px()) return commitPoly();
  const last = poly.pts[poly.pts.length - 1];
  if (!last || last[0] !== p[0] || last[1] !== p[1]) poly.pts.push(p);
  requestBoardDraw();
}

function commitPoly() {
  if (!poly || poly.pts.length < 3) { poly = null; return requestBoardDraw(); }
  const pts = poly.pts;
  poly = null;
  if (pcb().tool === 'outline') {
    mutate((p) => { p.board.outline = pts; });
    setBoardTool('select');
    selectBoard(['outline']);
  } else {
    const id = uid('z');
    const net = pcb().toolOpts.net ?? M.defaultZoneNet();
    mutate((p) => { (p.board.zones ||= []).push({ id, net, layer: pcb().layer, outline: pts }); });
    setBoardTool('select');
    selectBoard(['z:' + id]);
  }
}

// ---- editing the selection -----------------------------------------------------------------------

function selectedItems() {
  return [...pcb().selection].map((key) => ({ key, ...(findBoard(key) || {}) })).filter((s) => s.item);
}

/**
 * Track ends that sit on a pad of one of `comps` (or on one of `vias`), so they can follow it.
 * Returns [{ track, index, pad: index into placedPads() | null, via, dx, dy }].
 */
function attachments(comps, vias, skip) {
  const list = [];
  const b = M.board();
  const pads = M.placedPads();
  for (const t of b.tracks || []) {
    if (skip.has(t) || t.locked) continue;
    for (const index of t.pts.length > 1 ? [0, t.pts.length - 1] : []) {
      const [x, y] = t.pts[index];
      const pi = pads.findIndex((p) => comps.has(p.comp) && p.net === t.net && t.layer >= p.first && t.layer <= p.last && M.hitPad(p, x, y, 1e-6));
      if (pi >= 0) { list.push({ track: t, index, pad: pi, dx: x - pads[pi].x, dy: y - pads[pi].y }); continue; }
      const via = [...vias].find((v) => v.net === t.net && Math.hypot(v.x - x, v.y - y) <= v.diameter / 2);
      if (via) list.push({ track: t, index, via, dx: x - via.x, dy: y - via.y });
    }
  }
  return list;
}

function follow(list, keepOffset) {
  const pads = M.placedPads();
  for (const a of list) {
    const target = a.via || pads[a.pad];
    if (!target) continue;
    a.track.pts[a.index] = [M.tidy(target.x + (keepOffset ? a.dx : 0)), M.tidy(target.y + (keepOffset ? a.dy : 0))];
  }
}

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
  const items = selectedItems().filter((s) => s.kind === 'component' || s.kind === 'track' || s.kind === 'via');
  if (!items.length) return;
  const lock = items.some((s) => !s.item.locked);
  mutate(() => { for (const { item } of items) { if (lock) item.locked = true; else delete item.locked; } });
  toast(lock ? 'Locked: stays in place when the board is rearranged.' : 'Unlocked.');
}

export function deleteBoardSelection() {
  const items = selectedItems();
  if (!items.length) return;
  const gone = items.filter((s) => (s.kind === 'track' || s.kind === 'via' || s.kind === 'zone') && !s.item.locked);
  if (!gone.length) {
    if (items.some((s) => s.kind === 'component')) toast('Components follow the schematic: remove the part there, then update the board.');
    else if (items.some((s) => s.kind === 'outline')) toast('The board needs an outline. Draw a new one with the outline tool.');
    else toast('Locked. Press L to unlock.');
    return;
  }
  const dead = new Set(gone.map((s) => s.item));
  mutate((p) => {
    p.board.tracks = p.board.tracks.filter((t) => !dead.has(t));
    p.board.vias = p.board.vias.filter((v) => !dead.has(v));
    p.board.zones = (p.board.zones || []).filter((z) => !dead.has(z));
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
    for (const c of comps) { c.x = M.tidy(c.x + dx); c.y = M.tidy(c.y + dy); }
    for (const v of vias) { v.x = M.tidy(v.x + dx); v.y = M.tidy(v.y + dy); }
    for (const t of tracks) t.pts = t.pts.map((p) => [M.tidy(p[0] + dx), M.tidy(p[1] + dy)]);
    state.rev++;
    follow(att, true);
  });
}

function selectAllBoard() {
  const b = M.board();
  if (!b) return;
  selectBoard([...b.components.map((c) => 'c:' + c.ref), ...b.tracks.map((t) => 't:' + t.id), ...b.vias.map((v) => 'v:' + v.id)]);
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

/** Handles of the selected outline, zone or track near the cursor: { pts, index } or { pts, edge }. */
function handleAt(x, y) {
  const sel = selectedItems();
  if (sel.length !== 1) return null;
  const { kind, item } = sel[0];
  const pts = kind === 'outline' ? item.outline : kind === 'zone' ? item.outline : kind === 'track' ? item.pts : null;
  if (!pts || item.locked) return null;
  const r = 6 * px();
  const index = pts.findIndex((p) => Math.hypot(p[0] - x, p[1] - y) <= r);
  if (index >= 0) return { pts, index, kind };
  if (kind === 'track') {
    const tr = trackAt(x, y, 3 * px());
    return tr && tr.track === item ? { pts, edge: tr.segment, kind, open: true } : null;
  }
  const edge = polygonEdgeAt(pts, x, y, 4 * px());
  return edge >= 0 ? { pts, edge, kind } : null;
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
  const zones = fresh.filter((s) => s.kind === 'zone').map((s) => s.item);
  const outline = fresh.find((s) => s.kind === 'outline');
  drag.att = attachments(comps, vias, tracks);
  drag.orig = [
    ...[...comps].map((c) => ({ o: c, x: c.x, y: c.y })),
    ...[...vias].map((v) => ({ o: v, x: v.x, y: v.y })),
  ];
  drag.polys = [
    ...[...tracks].map((t) => ({ o: t, key: 'pts', pts: t.pts.map((p) => [...p]) })),
    ...zones.map((z) => ({ o: z, key: 'outline', pts: z.outline.map((p) => [...p]) })),
    ...(outline ? [{ o: outline.item, key: 'outline', pts: outline.item.outline.map((p) => [...p]) }] : []),
  ];
  const anchor = drag.orig[0] || (drag.polys[0] ? { x: drag.polys[0].pts[0][0], y: drag.polys[0].pts[0][1] } : { x: drag.x0, y: drag.y0 });
  drag.anchor = [anchor.x, anchor.y];
  return true;
}

function moveTo(x, y) {
  const g = pcb().grid;
  const dx = M.snapTo(drag.anchor[0] + (x - drag.x0), g) - drag.anchor[0];
  const dy = M.snapTo(drag.anchor[1] + (y - drag.y0), g) - drag.anchor[1];
  for (const s of drag.orig) { s.o.x = M.tidy(s.x + dx); s.o.y = M.tidy(s.y + dy); }
  for (const s of drag.polys) s.o[s.key] = s.pts.map((p) => [M.tidy(p[0] + dx), M.tidy(p[1] + dy)]);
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
  if (e.button === 1 || spaceDown || (e.button === 2 && !draft && !poly)) {
    drag = { type: 'pan', sx: e.clientX, sy: e.clientY, vx: view().x, vy: view().y };
    canvas.style.cursor = 'grabbing';
    return;
  }
  if (e.button === 2) {
    if (draft) commitRoute();
    else if (poly) commitPoly();
    return;
  }
  if (e.button !== 0) return;
  const b = M.board();
  if (!b) return;
  const tool = pcb().tool;
  if (tool === 'route') return draft ? routeClick() : startRoute();
  if (tool === 'via') return placeVia();
  if (tool === 'outline' || tool === 'zone') return polyClick();
  if (toolPointer('down', at(e))) return requestBoardDraw();

  const handle = handleAt(mouse.x, mouse.y);
  if (handle) {
    if (e.altKey && handle.index != null) {
      const min = handle.kind === 'track' ? 2 : 3;
      if (handle.pts.length > min) mutate(() => { handle.pts.splice(handle.index, 1); });
      return;
    }
    drag = { type: 'handle', handle, x0: mouse.x, y0: mouse.y, started: false };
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
      drag.started = beginMove();
      if (!drag.started) drag = null;
    }
    if (drag?.started) moveTo(mouse.x, mouse.y);
  } else if (drag?.type === 'handle') {
    if (!drag.started) {
      beginGesture();
      // Find the same points again in the project the gesture works on.
      const sel = selectedItems()[0];
      drag.pts = sel.kind === 'track' ? sel.item.pts : sel.item.outline;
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
    for (const i of idx) drag.pts[i] = [M.tidy(drag.orig[i][0] + dx), M.tidy(drag.orig[i][1] + dy)];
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
  else if (drag?.type === 'move' || drag?.type === 'handle') { if (drag.started) endGesture(); }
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
      for (const t of b.tracks) if (layerVisible(t.layer) && t.pts.every((p) => inside(p[0], p[1]))) keys.push('t:' + t.id);
      for (const v of b.vias) if (inside(v.x, v.y)) keys.push('v:' + v.id);
      selectBoard(keys, { add: drag.add });
    }
  }
  drag = null;
  requestBoardDraw();
}

function onDoubleClick(e) {
  if (!active()) return;
  updateMouse(e);
  if (draft) return commitRoute();
  if (poly) return commitPoly();
  if (pcb().tool !== 'select') return;
  const handle = handleAt(mouse.x, mouse.y);
  if (handle && handle.edge != null && handle.kind !== 'track') {
    const p = gridPoint();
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
  if (draft) { draft = null; return requestBoardDraw(); }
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
    if (k === 'z') { draft = null; poly = null; (e.shiftKey ? redo : undo)(); }
    else if (k === 'y') redo();
    else if (k === 'a') selectAllBoard();
    else if (k === 's') hooks.save?.(e.shiftKey);
    else if (k === 'o') hooks.open?.();
    else handled = false;
  } else if (k === 'Escape') escapeBoard();
  else if (k === 'Delete' || k === 'Backspace') {
    if (draft) {
      if (draft.steps.length) draft.pts.length = draft.steps.pop(); else draft = null;
      requestBoardDraw();
    } else if (poly) { poly.pts.pop(); if (!poly.pts.length) poly = null; requestBoardDraw(); }
    else deleteBoardSelection();
  } else if (k === 'Enter') { if (draft) commitRoute(); else if (poly) commitPoly(); }
  else if (k === ' ') { spaceDown = true; canvas.style.cursor = 'grab'; }
  else if (k === 'v' && draft) routeVia();
  else if (k === '/' && draft) { draft.posture = draft.posture === 'diag' ? 'straight' : 'diag'; requestBoardDraw(); }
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
  else if (/^[1-9]$/.test(k)) { if (!draft) setLayer(+k - 1); }
  else if (k === 'PageDown' || k === 'PageUp') {
    if (!draft) {
      const n = M.bottomLayer() + 1;
      setLayer((pcb().layer + (k === 'PageDown' ? 1 : n - 1)) % n);
    }
  } else if (toolKey(k)) { draft = null; poly = null; }
  else handled = false;
  if (handled) e.preventDefault();
}

// ---- drawing ----------------------------------------------------------------------------------------

function draw() {
  const overlay = {};
  const tool = pcb().tool;
  if (draft) {
    const pv = mouse.inside ? routePreview() : null;
    overlay.draft = { layer: draft.layer, width: draft.width, clearance: M.rulesFor(draft.net).clearance, pts: draft.pts, preview: pv?.pts, blocked: pv?.blocked };
    if (pv) overlay.cursor = { x: pv.end.x, y: pv.end.y, snapped: pv.end.snapped };
  } else if (mouse.inside && (tool === 'route' || tool === 'via')) {
    const s = snapPoint(mouse.x, mouse.y);
    overlay.cursor = { x: s.x, y: s.y, snapped: s.snapped };
  }
  if (tool === 'outline' || tool === 'zone') {
    const p = gridPoint();
    if (poly?.pts.length) { overlay.ghost = [...poly.pts, p]; overlay.ghostClosed = poly.pts.length >= 2; }
    if (mouse.inside) overlay.cursor = { x: p[0], y: p[1], snapped: false };
  }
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
    draft = null;
    poly = null;
    canvas.style.cursor = pcb().tool === 'select' ? 'default' : 'crosshair';
    requestBoardDraw();
  });
  on('project', () => { draft = null; poly = null; drag = null; });
}

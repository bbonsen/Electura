// The tools that route: a track, a differential pair, and making a track longer.

import { state, emit } from '../../store.js';
import { h, toast } from '../../ui.js';
import * as M from '../model.js';
import { snapPoint, setLayer, trackAt, requestBoardDraw } from '../editor.js';
import { settings, routing, begin, aim, place, placeLast, back, cancel, finish, live } from './session.js';
import { netLengths } from './nets.js';
import { traceTrack, isArc } from './arcs.js';

const opts = () => state.pcb.toolOpts;
const pairOf = (net) => (net && (M.board()?.rules?.pairs || []).find((p) => p.nets.includes(net))) || null;
/** What the core says, with a capital and a full stop. */
const say = (e) => toast(`${(e.message || String(e)).replace(/^./, (c) => c.toUpperCase()).replace(/\.?$/, '.')}`);

function start(kind, at) {
  const s = snapPoint(at.x, at.y);
  if (s.pad && !s.pad.net) return toast('This pad is not connected in the schematic.');
  if (!s.snapped) return toast(kind === 'pair' ? 'Start a pair on a pad or via of one of its nets.' : 'Start a track on a pad, a via or another track.');
  if (kind === 'pair' && !pairOf(s.net)) return toast(s.net ? `${s.net} is not part of a pair yet. Say which nets are one under Lengths, on the right.` : 'This has no net.');
  let layer = state.pcb.layer;
  if (s.pad && !(layer >= s.pad.first && layer <= s.pad.last)) layer = s.pad.first;
  if (s.track) layer = s.track.layer;
  if (s.via && !(layer >= Math.min(s.via.from, s.via.to) && layer <= Math.max(s.via.from, s.via.to))) layer = s.via.from;
  try {
    begin({ kind, at: [s.x, s.y], net: s.net || '', layer, width: opts().width });
  } catch (e) {
    return say(e);
  }
  setLayer(layer);
  state.pcb.highlightNet = s.net || null;
  emit('highlight');
}

/** Whether a place that was snapped to is where the track may end. */
function lands(s) {
  const { nets, layer } = routing();
  if (!s.snapped || (s.net || '') !== (nets.find((n) => n === s.net) ?? null)) return false;
  if (s.pad) return layer >= s.pad.first && layer <= s.pad.last;
  if (s.via) return layer >= Math.min(s.via.from, s.via.to) && layer <= Math.max(s.via.from, s.via.to);
  return s.track.layer === layer;
}

/** Take the track or pair to the pointer. Gives whether that is where it may end. */
function follow(at) {
  const s = snapPoint(at.x, at.y);
  const end = lands(s);
  aim(end ? [s.x, s.y] : [at.gx, at.gy], { exact: end, width: routing().kind === 'track' ? opts().width || undefined : undefined });
  return end;
}

let last = null;

function click(at) {
  const end = follow(at);
  if (!place()) return toast(routing()?.blocked?.why || 'There is no room for it here.');
  if (end) finish();
}

/** A via where the pointer is, and on to the other side. */
function via() {
  if (!last) return;
  follow(last);
  if (!place({ via: true, exact: false })) return toast(routing()?.blocked?.why || 'There is no room for a via here.');
  setLayer(routing().layer);
}

/** Keys while something is being routed. True when the key was used. */
export function routePress(e) {
  if (!routing()) return false;
  const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  if (e.metaKey || e.ctrlKey) {
    if (k === 'z') { if (!e.shiftKey) { back(); followLayer(); } return true; }
    // What is there so far is kept when the project is saved.
    if (k === 's') finish();
    return false;
  }
  const line = routing().kind !== 'tune';
  if (k === 'Escape') cancel();
  else if (k === 'Enter') finish();
  else if (k === 'Backspace' || k === 'Delete') { back(); followLayer(); }
  else if (k === 'v' && line) via();
  else if (k === '/' && line) {
    settings.posture = settings.posture === 'diagonal' ? 'straight' : 'diagonal';
    if (last) follow(last);
  }
  // The layer is that of the track.
  else return /^[1-9]$/.test(k) || k === 'PageUp' || k === 'PageDown' || k.startsWith('Arrow');
  return true;
}
const followLayer = () => { if (routing()) setLayer(routing().layer); };

const drawing = (kind) => ({
  press: routePress,
  pointer: (what, at) => {
    last = at;
    if (what === 'down') { if (routing()) click(at); else start(kind, at); }
    else if (what === 'move' && routing()) follow(at);
  },
});
export const trackTool = drawing('track');
export const pairTool = drawing('pair');

// ---- making a track longer ------------------------------------------------------------------------------

/** The length a net is to have: as typed, else what its group asks for. */
function goalOf(net) {
  if (opts().length) return opts().length;
  const rules = M.board().rules?.lengths || [];
  const n = rules.findIndex((l) => l.nets.includes(net));
  if (n < 0) return null;
  return netLengths().rules[n].target;
}

let pressed = null;

export const tuneTool = {
  press: routePress,
  pointer: (what, at) => {
    last = at;
    if (what === 'down' && routing()) {
      aim([at.x, at.y]);
      if (place()) finish(); else toast(routing()?.blocked?.why || 'There is no room for it here.');
    } else if (what === 'down') {
      const hit = trackAt(at.x, at.y, 3 / state.pcb.view.k)?.track;
      if (!hit) return toast('Click the track that is to become longer.');
      const target = goalOf(hit.net);
      if (!target) return toast('Type the length to reach in the bar at the top, or put the net in a group under Lengths, on the right.');
      try {
        begin({ kind: 'tune', id: hit.id, at: [at.x, at.y], target, height: opts().height, gap: opts().gap });
      } catch (e) {
        return say(e);
      }
      state.pcb.highlightNet = hit.net || null;
      emit('highlight');
      pressed = [at.event?.clientX, at.event?.clientY];
      if (routing().lengths[0] >= target) { toast(`${hit.net || 'The track'} is long enough: ${routing().lengths[0].toFixed(2)} mm.`); cancel(); }
    } else if (what === 'move' && routing()) aim([at.x, at.y]);
    else if (what === 'up' && routing() && pressed) {
      // Pressed, moved along and let go: done. A click only begins it.
      const far = Math.hypot(at.event.clientX - pressed[0], at.event.clientY - pressed[1]) > 5;
      pressed = null;
      if (far && place()) finish();
    }
  },
};

// ---- dragging, with the select tool ------------------------------------------------------------------------

/**
 * Take hold of a track or via at a point. Gives a function that moves it along with the pointer, or
 * null when the core cannot move it, for the editor to move it plainly.
 */
export function grab(key, x, y) {
  const b = M.board();
  const id = key.slice(2);
  const via = key.startsWith('v:') && b.vias.find((v) => v.id === id);
  const track = key.startsWith('t:') && b.tracks.find((t) => t.id === id);
  if (!via && !track) return null;
  // The place that goes onto the grid: the middle of the via, or the nearest corner of the track.
  const on = track && trackAt(x, y, 3 / state.pcb.view.k);
  const curve = on?.track === track && isArc(track, on.segment);
  const near = via ? [via.x, via.y] : track.pts.reduce((a, p) => (Math.hypot(p[0] - x, p[1] - y) < Math.hypot(a[0] - x, a[1] - y) ? p : a));
  try {
    begin({ kind: 'drag', id, at: [x, y] });
  } catch {
    return null;
  }
  // The radius of an arc follows the pointer itself.
  if (curve) return (mx, my) => aim([mx, my].map(M.tidy));
  const g = state.pcb.grid;
  return (mx, my) => aim([x + M.snapTo(near[0] + mx - x, g) - near[0], y + M.snapTo(near[1] + my - y, g) - near[1]].map(M.tidy));
}

/** Let go. */
export function release() {
  if (!routing()?.want) return cancel();
  if (!place()) {
    // Blocked where it was let go: it stays as far as it came.
    toast(routing().blocked.why);
    placeLast();
  }
  finish();
}

// ---- what the canvas shows ---------------------------------------------------------------------------------

export function drawRouting(ctx, { px, colors }) {
  const s = routing();
  if (!s) return;
  const shown = live();
  if (!shown) return;
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  const path = (pts) => { ctx.beginPath(); pts.forEach((p, i) => (i ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1]))); };
  // The clearance the rules ask for, as a faint halo.
  ctx.globalAlpha = 0.14;
  ctx.strokeStyle = s.blocked ? colors.error : colors.highlight;
  for (const t of shown.drawn) {
    traceTrack(ctx, t);
    ctx.lineWidth = t.width + 2 * M.rulesFor(t.net).clearance;
    ctx.stroke();
  }
  ctx.globalAlpha = 1;
  if (!s.blocked) return;
  // Where it cannot go, and what is in the way.
  const [x, y] = s.blocked.at;
  const [ex, ey] = s.step.end;
  ctx.strokeStyle = colors.error;
  ctx.lineWidth = 1.5 * px;
  ctx.setLineDash([4 * px, 4 * px]);
  if (s.kind !== 'drag') { path([[ex, ey], [x, y]]); ctx.stroke(); }
  ctx.setLineDash([]);
  for (const { item } of s.blocked.items) {
    const id = item.slice(2);
    const t = item.startsWith('t:') && shown.tracks.find((o) => o.id === id);
    const v = item.startsWith('v:') && shown.vias.find((o) => o.id === id);
    ctx.globalAlpha = 0.5;
    if (t) { traceTrack(ctx, t); ctx.lineWidth = t.width + 3 * px; ctx.stroke(); }
    if (v) { ctx.beginPath(); ctx.arc(v.x, v.y, v.diameter / 2 + 2 * px, 0, Math.PI * 2); ctx.lineWidth = 2 * px; ctx.stroke(); }
    ctx.globalAlpha = 1;
  }
  path([[x - 5 * px, y - 5 * px], [x + 5 * px, y + 5 * px]]);
  ctx.moveTo(x + 5 * px, y - 5 * px);
  ctx.lineTo(x - 5 * px, y + 5 * px);
  ctx.lineWidth = 2 * px;
  ctx.stroke();
}

/** The radius of new corners, kept for the next track too. */
export const radiusOption = () => h('label', { class: 'opt', title: 'Radius of the corners of new tracks; empty for sharp ones. Where there is no room for it a corner gets less.' }, 'Corner radius', h('input', {
  id: 'route-radius', value: settings.radius || '', placeholder: 'sharp', inputMode: 'decimal',
  onchange: (e) => {
    const v = parseFloat(e.target.value.replace(',', '.'));
    settings.radius = v > 0 ? v : 0;
    e.target.value = settings.radius || '';
    e.target.blur();
    requestBoardDraw();
  },
  onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); e.stopPropagation(); },
}), 'mm');

const MODES = [['push', 'Push aside'], ['around', 'Walk around'], ['free', 'Ignore the rules']];

export const modeOption = () => h('label', { class: 'opt', title: 'What to do about tracks and vias that are in the way' }, 'In the way', h('select', {
  id: 'route-mode', onchange: (e) => { settings.mode = e.target.value; e.target.blur(); requestBoardDraw(); },
}, MODES.map(([v, name]) => h('option', { value: v, selected: v === settings.mode }, name))));

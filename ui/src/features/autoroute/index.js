// Automatic routing: a dialog with what to route, the search itself with the tracks drawn over the
// board while it runs, the result as a proposal, and a list of what stayed open with what is in the
// way. The work is done by crates/electura-autoroute.

import { register, style, openDialog, showPanel, refresh, helpButton } from '../../shell.js';
import { state, on, emit, setMode, selectBoard, findBoard, layoutInView } from '../../store.js';
import { layoutSeen } from '../../view.js';
import { h, toast, fail } from '../../ui.js';
import { runJob } from '../../jobs.js';
import { showProposal } from '../../proposal/index.js';
import { requestBoardDraw, centerOnBoard, setLayer } from '../../board/editor.js';
import { layerColor } from '../../board/render.js';
import * as M from '../../board/model.js';

style(new URL('./autoroute.css', import.meta.url));

/** The tracks so far while the search runs: { lines: [[layer, width, x1, y1, x2, y2]], vias: [[x, y, diameter]] }. */
let laid = null;
let running = false;
/** What the last routing left open, and the one that is looked at. */
let left = [];
let looking = null;
/** Whether the board was changed since, so that the reasons may not be true any more. */
let stale = false;
/** Counts the projects opened, to know a result that came too late. */
let opened = 0;
on('project', () => { opened++; forget(); });
on('config', ({ layout }) => { if (layout && !deciding) forget(); });
on('change', () => {
  if (!left.length || deciding || stale) return;
  stale = true;
  looking = null;
  emit('autoroute');
});
// What has been connected since is no longer open.
on('drc', () => {
  if (!left.length || deciding) return;
  const nets = new Map((state.pcb.report?.ratsnest?.nets || []).map((n) => [n.name, n]));
  const still = left.filter((l) => (nets.get(l.net)?.islands ?? 1) > 1);
  if (still.length !== left.length) show(still);
});
/** While the proposal is open the board does not have the new tracks yet. */
let deciding = false;

function show(list) {
  left = list;
  if (!left.includes(looking)) looking = null;
  refresh();
  emit('autoroute');
  requestBoardDraw();
}
const forget = () => { if (left.length) show([]); };

// ---- what to route ------------------------------------------------------------------------------------

const count = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;

/** Nets with something open: [{ name, open }]. */
const openNets = () => (state.pcb.report?.ratsnest?.nets || []).filter((n) => n.name && n.islands > 1).map((n) => ({ name: n.name, open: n.islands - 1 }));

/** What the selection stands for: components with all that leads to them, tracks and vias with their nets. */
function ofSelection() {
  const items = [...state.pcb.selection].map((key) => findBoard(key)).filter(Boolean);
  const components = items.filter((i) => i.kind === 'component' && !i.item.free).map((i) => i.item.ref);
  const nets = [...new Set(items.filter((i) => ['track', 'via'].includes(i.kind) && i.item.net).map((i) => i.item.net))];
  const words = [components.length ? count(components.length, 'component') : '', nets.length ? count(nets.length, 'net') : ''].filter(Boolean).join(', ');
  return { components, nets, words };
}

const automatic = () => [...(M.board().tracks || []), ...(M.board().vias || [])].filter((t) => t.auto && !t.locked).length;

function open() {
  const board = M.board();
  if (!board?.components.length) return toast('There are no components on the board yet. Update the board from the schematic first.');
  if (running) return toast('A routing is already running.');
  if (!openNets().length && !automatic()) return toast('Everything is connected already.');
  openDialog('autoroute');
}

function radios(name, options, value, pick) {
  return h('div', { class: 'autoroute-choices', role: 'radiogroup' }, options.map((o) => h('label', { class: o.disabled ? 'off' : '' },
    h('input', { type: 'radio', name, value: String(o.value), checked: o.value === value, disabled: !!o.disabled, onchange: () => pick(o.value) }),
    h('span', {}, o.label), o.note ? h('span', { class: 'muted' }, o.note) : null)));
}

function fill(dialog) {
  const nets = openNets(), chosen = ofSelection(), earlier = automatic();
  const lit = nets.find((n) => n.name === state.pcb.highlightNet);
  const unrouted = nets.reduce((n, x) => n + x.open, 0);
  // Any net can be laid anew, one that is open is most likely meant.
  const names = earlier ? M.netNames().filter((n) => M.placedPads().filter((p) => p.net === n).length > 1) : nets.map((n) => n.name);
  const opens = new Map(nets.map((n) => [n.name, n.open]));
  const net = h('select', { 'aria-label': 'Net', onchange: () => { scope = 'net'; dialog.querySelectorAll('input').forEach((x) => { if (x.name === 'autoroute-what') x.checked = x.value === 'net'; }); } },
    names.map((n) => h('option', { value: n, selected: n === lit?.name }, opens.has(n) ? `${n} (${opens.get(n)} open)` : n)));
  let scope = chosen.words ? 'selection' : lit ? 'net' : 'all';
  let redo = false;
  const go = () => {
    dialog.close();
    const what = scope === 'selection' ? { components: chosen.components.length ? chosen.components : null, nets: chosen.nets.length ? chosen.nets : null } : scope === 'net' ? { nets: [net.value] } : {};
    route({ ...what, redo });
  };
  const field = (label, control, note) => h('div', { class: 'autoroute-field' }, h('div', { class: 'autoroute-label' }, label), h('div', {}, control, note ? h('div', { class: 'muted autoroute-note' }, note) : null));
  dialog.replaceChildren(
    h('div', { class: 'dialog-head' }, h('strong', {}, 'Route automatically')),
    h('div', { class: 'autoroute-body' },
      field('Route', [
        radios('autoroute-what', [
          { value: 'all', label: 'Everything that is open', note: count(unrouted, 'connection') },
          { value: 'selection', label: 'What leads to the selection', note: chosen.words, disabled: !chosen.words },
          { value: 'net', label: 'One net', disabled: !names.length },
        ], scope, (v) => { scope = v; }), net],
      'Tracks you drew and locked ones stay as they are. Lock (L) an automatic one to keep it.'),
      earlier ? field('Earlier automatic tracks', radios('autoroute-redo', [
        { value: false, label: 'Keep, change where needed' },
        { value: true, label: 'Lay them anew' },
      ], redo, (v) => { redo = v; })) : null),
    h('div', { class: 'dialog-foot' }, helpButton('dialog/autoroute'), h('span', { class: 'spacer' }),
      h('button', { class: 'outline', onclick: () => dialog.close() }, 'Cancel'),
      h('button', { class: 'primary', onclick: go }, 'Route')),
  );
}

// ---- routing -----------------------------------------------------------------------------------------

/** Route and show what is proposed. Resolves to 'accepted', 'rejected' or null. */
export async function route(options = {}) {
  if (running) return null;
  running = true;
  const base = structuredClone(state.project), at = opened;
  let done;
  try {
    done = await runJob('autoroute.run', { project: base, ...options }, {
      title: 'Routing', keep: true,
      onProgress: (p) => { if (p.preview && at === opened) { laid = layoutSeen(base) === layoutInView() ? p.preview : null; requestBoardDraw(); } },
    });
  } catch (err) {
    fail(err);
    return null;
  } finally {
    running = false;
    laid = null;
    requestBoardDraw();
  }
  // Stopped before there was anything to keep, or another project is open by now.
  if (!done.result || at !== opened) return null;
  return decide(done.result, base);
}

/**
 * Show a proposal with `report.open`, and after the decision what stayed open with what is in the way.
 * Resolves to 'accepted' or 'rejected'. For everything that ends with a routing.
 */
export async function decide(result, base) {
  const { report, changes } = result, at = opened;
  deciding = true;
  stale = false;
  show(report.open);
  let decision;
  try {
    decision = await showProposal(result, { base });
  } finally {
    deciding = false;
  }
  if (at !== opened) return decision;
  // Without the new tracks the reasons are not true any more; where there are none they still are.
  if (decision === 'rejected' && changes.length) forget();
  else if (left.length) showPanel('autoroute-left');
  return decision;
}

// ---- what stayed open --------------------------------------------------------------------------------

function goTo(l) {
  looking = l;
  setMode('board');
  setLayer(l.fromLayer);
  centerOnBoard((l.from[0] + l.to[0]) / 2, (l.from[1] + l.to[1]) / 2, 10);
  emit('autoroute');
}

function goToBlocker(l, b) {
  goTo(l);
  centerOnBoard(b.at[0], b.at[1]);
  if (b.item.startsWith('n:')) {
    state.pcb.highlightNet = b.item.slice(2);
    emit('highlight');
  } else selectBoard(findBoard(b.item) ? [b.item] : []);
}

function drawLeft(el) {
  if (!left.length) return void el.replaceChildren();
  el.replaceChildren(
    h('div', {}, h('h3', {}, 'Still open ', helpButton('panel/autoroute-left')),
      h('div', { class: 'sub' }, `${count(left.length, 'connection is', 'connections are')} not routed. ` + (stale ? 'The board has changed since: route again to see what is in the way now.' : left.some((l) => l.blockers.length)
        ? `Make room by moving a component or a track, or by changing the rules, and route again; or draw ${left.length === 1 ? 'it' : 'them'} by hand.`
        : 'Route again to go on with them.'))),
    h('div', { class: 'autoroute-left' + (stale ? ' stale' : '') }, left.map((l) => h('div', { class: 'autoroute-row' + (l === looking ? ' on' : '') },
      h('button', { class: 'plain', title: 'Show it on the board', onclick: () => goTo(l) }, h('strong', {}, l.net), h('span', {}, `${l.fromItem} to ${l.toItem}`)),
      h('div', { class: 'muted' }, l.why),
      l.blockers.length ? h('div', { class: 'autoroute-blockers' }, l.blockers.slice(0, 6).map((b) => h('button', { class: 'small outline', title: 'Show it on the board', onclick: () => goToBlocker(l, b) }, b.text))) : null))),
    h('div', { class: 'actions' },
      h('button', { class: 'outline', onclick: open }, 'Route again…'),
      h('button', { class: 'outline', onclick: () => { forget(); showPanel('inspector'); } }, 'Close')),
  );
}

// ---- over the board ----------------------------------------------------------------------------------

/** Tracks and vias in the making, as the preview of a job has them. */
export function drawTracks(ctx, { layerVisible, colors }, { lines, vias }) {
  ctx.lineCap = 'round';
  ctx.globalAlpha = 0.85;
  const top = M.bottomLayer();
  for (let i = top; i >= 0; i--) {
    if (!layerVisible(i)) continue;
    ctx.strokeStyle = layerColor(i);
    for (const [layer, width, x1, y1, x2, y2] of lines) {
      if (layer !== i) continue;
      ctx.lineWidth = width;
      ctx.beginPath();
      ctx.moveTo(x1, y1);
      ctx.lineTo(x2, y2);
      ctx.stroke();
    }
  }
  ctx.fillStyle = colors.via;
  for (const [x, y, diameter] of vias) {
    ctx.beginPath();
    ctx.arc(x, y, diameter / 2, 0, Math.PI * 2);
    ctx.fill();
  }
}

/** The connection that is looked at, from end to end. */
function drawLooking(ctx, { px, colors }) {
  const { from, to } = looking;
  ctx.strokeStyle = colors.select;
  ctx.lineWidth = 2.5 * px;
  ctx.setLineDash([6 * px, 4 * px]);
  ctx.beginPath();
  ctx.moveTo(...from);
  ctx.lineTo(...to);
  ctx.stroke();
  ctx.setLineDash([]);
  for (const [x, y] of [from, to]) {
    ctx.beginPath();
    ctx.arc(x, y, 7 * px, 0, Math.PI * 2);
    ctx.stroke();
  }
}

register({
  id: 'autoroute',
  menu: [{ menu: 'tools', group: 'Routing', label: 'Route automatically…', mode: 'board', action: open }],
  dialogs: [{ id: 'autoroute', className: 'sheet-dialog autoroute-dialog', mount() {}, open: fill }],
  panels: [{ id: 'autoroute-left', side: 'right', mode: 'board', title: 'Still open', order: 2, when: () => left.length > 0 && !deciding, on: ['autoroute'], draw: drawLeft }],
  overlays: [
    { id: 'autoroute', mode: 'board', when: () => !!laid, draw: (ctx, view) => drawTracks(ctx, view, laid) },
    { id: 'autoroute-left', mode: 'board', when: () => !!looking && !deciding, draw: drawLooking },
  ],
});

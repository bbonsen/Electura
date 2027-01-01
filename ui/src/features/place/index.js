// Automatic placement: a dialog with what to place and how, the search itself with the arrangement
// drawn over the board while it runs, and the result as a proposal. The work is done by
// crates/electura-place.

import { register, style, openDialog, helpButton } from '../../shell.js';
import { state, on, layoutInView } from '../../store.js';
import { layoutSeen } from '../../view.js';
import { h, toast, fail } from '../../ui.js';
import { runJob } from '../../jobs.js';
import { showProposal } from '../../proposal/index.js';
import { requestBoardDraw } from '../../board/editor.js';
import * as M from '../../board/model.js';
import { outlineOf } from '../../board/shape.js';

style(new URL('./place.css', import.meta.url));

/** What was chosen last, for the next time. */
const chosen = { start: 'fresh', room: 1, seed: 1 };
const ROOM = [[0.5, 'Compact'], [1, 'Normal'], [1.6, 'Roomy']];

/** Places of the components while the search runs: [[ref, x, y, rot]], or null. */
let arrangement = null;
let running = false;
/** Counts the projects opened, to know a result that came too late. */
let opened = 0;
on('project', () => opened++);

/** Mounting holes and logos stay where they were put. */
const movable = () => (M.board()?.components || []).filter((c) => !c.locked && !c.free);

/** Whether a component waits beside the board. */
export function beside(c) {
  const [x1, y1, x2, y2] = M.componentBox(c), outline = outlineOf(M.board());
  return ![[x1, y1], [x2, y1], [x2, y2], [x1, y2], [(x1 + x2) / 2, (y1 + y2) / 2]].some(([x, y]) => M.pointInPolygon(x, y, outline));
}

/** What can be placed: [{ id, label, refs, fresh }]. */
function choices() {
  const all = movable();
  const picked = all.filter((c) => state.pcb.selection.has('c:' + c.ref));
  const waiting = all.filter(beside);
  return [
    { id: 'all', label: 'All components', refs: all.map((c) => c.ref) },
    { id: 'selection', label: 'The selection', refs: picked.map((c) => c.ref) },
    { id: 'waiting', label: 'Those beside the board', refs: waiting.map((c) => c.ref) },
  ];
}

function open() {
  const board = M.board();
  if (!board?.components.length) return toast('There are no components on the board yet. Update the board from the schematic first.');
  if (!(board.outline?.length > 2)) return toast('Draw the outline of the board first, so that there is something to place the components on.');
  if (running) return toast('A placement is already running.');
  if (!movable().length) return toast('There is nothing to place: every component is locked or only on the board.');
  openDialog('place');
}

/** Labelled choices of which one is on. */
function radios(name, options, value, pick) {
  return h('div', { class: 'place-choices', role: 'radiogroup' }, options.map((o) => h('label', { class: o.disabled ? 'off' : '' },
    h('input', { type: 'radio', name, value: String(o.value), checked: o.value === value, disabled: !!o.disabled, onchange: () => pick(o.value) }),
    h('span', {}, o.label), o.note ? h('span', { class: 'muted' }, o.note) : null)));
}

function fill(dialog) {
  const what = choices();
  const [all, selection, waiting] = what;
  // What was selected is most likely what is meant; then what has no place yet beside what has.
  let scope = selection.refs.length ? 'selection' : waiting.refs.length && waiting.refs.length < all.refs.length ? 'waiting' : 'all';
  const locked = M.board().components.filter((c) => c.locked).length;
  const tracks = (M.board().tracks?.length || 0) + (M.board().vias?.length || 0) > 0;
  const seed = h('input', { type: 'number', min: 1, max: 9999, step: 1, value: String(chosen.seed), 'aria-label': 'Variation' });
  const go = () => {
    chosen.seed = Math.min(9999, Math.max(1, Math.round(Number(seed.value)) || 1));
    dialog.close();
    const refs = what.find((w) => w.id === scope).refs;
    place({ components: scope === 'all' ? null : refs, start: chosen.start, room: chosen.room, seed: chosen.seed });
  };
  const field = (label, control, note) => h('div', { class: 'place-field' }, h('div', { class: 'place-label' }, label), h('div', {}, control, note ? h('div', { class: 'muted place-note' }, note) : null));
  dialog.replaceChildren(
    h('div', { class: 'dialog-head' }, h('strong', {}, 'Place components')),
    h('div', { class: 'place-body' },
      field('Place', radios('place-what', what.map((w) => ({ value: w.id, label: w.label, note: String(w.refs.length), disabled: !w.refs.length })), scope, (v) => { scope = v; }),
        [locked ? `${locked} locked ${locked === 1 ? 'component stays' : 'components stay'} in place.` : 'Lock a component (L) to keep it in place.',
          tracks ? 'Components with tracks stay too.' : ''].join(' ').trim()),
      field('Begin', radios('place-start', [{ value: 'fresh', label: 'With a new arrangement' }, { value: 'current', label: 'From where they are now' }], chosen.start, (v) => { chosen.start = v; })),
      field('Room for tracks', radios('place-room', ROOM.map(([value, label]) => ({ value, label })), chosen.room, (v) => { chosen.room = v; })),
      field('Variation', seed, 'Another number gives another arrangement, the same number the same one.')),
    h('div', { class: 'dialog-foot' }, helpButton('dialog/place'), h('span', { class: 'spacer' }),
      h('button', { class: 'outline', onclick: () => dialog.close() }, 'Cancel'),
      h('button', { class: 'primary', onclick: go }, 'Place')),
  );
}

/** Run a placement and show what it proposes. Resolves to 'accepted', 'rejected' or null. */
export async function place(options) {
  if (running) return null;
  running = true;
  const base = structuredClone(state.project), at = opened;
  let done;
  try {
    done = await runJob('place.run', { project: base, ...options }, {
      title: 'Placing components', keep: true,
      onProgress: (p) => { if (p.preview && at === opened) { arrangement = layoutSeen(base) === layoutInView() ? p.preview.components : null; requestBoardDraw(); } },
    });
  } catch (err) {
    fail(err);
    return null;
  } finally {
    running = false;
    arrangement = null;
    requestBoardDraw();
  }
  // Stopped before there was anything to keep, or another project is open by now.
  if (!done.result || at !== opened) return null;
  const decision = await showProposal(done.result, { base });
  // Who did not want this one gets another one the next time.
  if (decision === 'rejected' && done.result.changes.length) chosen.seed = (options.seed || 1) % 9999 + 1;
  return decision;
}

/** Components at places they do not have yet, [[ref, x, y, rot]], over the board. */
export function drawPlaces(ctx, { px, colors }, places) {
  const parts = new Map((M.board()?.components || []).map((c) => [c.ref, c]));
  ctx.strokeStyle = colors.select;
  ctx.lineWidth = 1.5 * px;
  ctx.globalAlpha = 0.8;
  for (const [ref, x, y, rot] of places) {
    const c = parts.get(ref);
    if (!c) continue;
    const b = M.footprintBox(M.footprintOf(c));
    ctx.beginPath();
    for (const [i, [u, v]] of [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]].entries()) {
      const p = M.compXf({ ...c, x, y, rot }, u, v);
      if (i) ctx.lineTo(...p); else ctx.moveTo(...p);
    }
    ctx.closePath();
    ctx.stroke();
  }
}

register({
  id: 'place',
  menu: [{ menu: 'tools', group: 'Placement', label: 'Place components…', mode: 'board', action: open }],
  dialogs: [{ id: 'place', className: 'sheet-dialog place-dialog', mount() {}, open: fill }],
  overlays: [{ id: 'place', mode: 'board', when: () => !!arrangement, draw: (ctx, view) => drawPlaces(ctx, view, arrangement) }],
});

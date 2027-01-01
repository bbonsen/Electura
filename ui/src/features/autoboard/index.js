// Placement and routing together: from a board with its components parked beside it to a placed and
// routed one, in one step. Where a connection finds no way, components that are not locked are moved a
// little. The work is done by crates/electura-core/src/cooptimise.rs with the placer and the router.

import { register, style, openDialog, helpButton } from '../../shell.js';
import { state, on, layoutInView } from '../../store.js';
import { layoutSeen } from '../../view.js';
import { h, toast, fail } from '../../ui.js';
import { runJob } from '../../jobs.js';
import { requestBoardDraw } from '../../board/editor.js';
import * as M from '../../board/model.js';
import { beside, drawPlaces } from '../place/index.js';
import { decide, drawTracks } from '../autoroute/index.js';

style(new URL('./autoboard.css', import.meta.url));

/** What was chosen last, for the next time. */
const chosen = { within: 2, seed: 1 };
const WITHIN = [[0, 'Not at all'], [1, '1 mm'], [2, '2 mm'], [5, '5 mm']];

/** The board so far while the work goes on: { components, lines, vias }, or null. */
let picture = null;
let running = false;
/** Counts the projects opened, to know a result that came too late. */
let opened = 0;
on('project', () => opened++);

/** Mounting holes and logos stay where they were put. */
const movable = () => (M.board()?.components || []).filter((c) => !c.locked && !c.free);
/** Tracks and vias a person drew and did not lock. */
const drawn = () => [...(M.board().tracks || []), ...(M.board().vias || [])].filter((t) => !t.auto && !t.locked).length;
const open = () => (state.pcb.report?.ratsnest?.nets || []).reduce((n, x) => n + Math.max(0, x.islands - 1), 0);
const count = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;

function ask() {
  const board = M.board();
  if (!board?.components.length) return toast('There are no components on the board yet. Update the board from the schematic first.');
  if (!(board.outline?.length > 2)) return toast('Draw the outline of the board first, so that there is something to place the components on.');
  if (running) return toast('The board is being placed and routed already.');
  openDialog('autoboard');
}

/** Labelled choices of which one is on. */
function radios(name, options, value, pick, row = false) {
  return h('div', { class: 'autoboard-choices' + (row ? ' across' : ''), role: 'radiogroup' }, options.map((o) => h('label', { class: o.disabled ? 'off' : '' },
    h('input', { type: 'radio', name, value: String(o.value), checked: o.value === value, disabled: !!o.disabled, onchange: () => pick(o.value) }),
    h('span', {}, o.label), o.note ? h('span', { class: 'muted' }, o.note) : null)));
}

function fill(dialog) {
  const all = movable(), waiting = all.filter(beside), picked = all.filter((c) => state.pcb.selection.has('c:' + c.ref));
  const locked = M.board().components.filter((c) => c.locked).length;
  let place = waiting.length ? 'waiting' : 'none', only = false, change = false, within = chosen.within;
  const go = () => {
    chosen.within = within;
    dialog.close();
    run({ place, within, drawn: change, components: only ? picked.map((c) => c.ref) : null, seed: chosen.seed });
  };
  const field = (label, control, note) => h('div', { class: 'autoboard-field' }, h('div', { class: 'autoboard-label' }, label), h('div', {}, control, note ? h('div', { class: 'muted autoboard-note' }, note) : null));
  dialog.replaceChildren(
    h('div', { class: 'dialog-head' }, h('strong', {}, 'Place and route')),
    h('div', { class: 'autoboard-body' },
      field('Place', radios('autoboard-place', [
        { value: 'waiting', label: 'Those beside the board', note: String(waiting.length), disabled: !waiting.length },
        { value: 'all', label: 'All components anew', note: String(all.length), disabled: !all.length },
        { value: 'none', label: 'None, only route', note: count(open(), 'open connection') },
      ], place, (v) => { place = v; }),
      locked ? `${count(locked, 'locked component stays', 'locked components stay')} in place.` : 'Lock a component (L) to keep it in place.'),
      field('Make room', radios('autoboard-within', WITHIN.map(([value, label]) => ({ value, label })), within, (v) => { within = v; }, true),
        'How far a component may be moved where a track finds no way.'),
      picked.length ? field('Place and move', radios('autoboard-who', [
        { value: false, label: 'Every component that is not locked' },
        { value: true, label: 'Only the selection', note: count(picked.length, 'component') },
      ], only, (v) => { only = v; })) : null,
      drawn() ? field('Tracks you drew', radios('autoboard-drawn', [
        { value: false, label: 'Keep, with the components they lead to' },
        { value: true, label: 'May be changed, unless locked' },
      ], change, (v) => { change = v; })) : null),
    h('div', { class: 'dialog-foot' }, helpButton('dialog/autoboard'), h('span', { class: 'spacer' }),
      h('button', { class: 'outline', onclick: () => dialog.close() }, 'Cancel'),
      h('button', { class: 'primary', onclick: go }, 'Place and route')),
  );
}

/** Place and route, and show what is proposed. Resolves to 'accepted', 'rejected' or null. */
export async function run(options = {}) {
  if (running) return null;
  running = true;
  const base = structuredClone(state.project), at = opened;
  let done;
  try {
    done = await runJob('autoboard.run', { project: base, ...options }, {
      title: 'Placing and routing', keep: true,
      onProgress: (p) => { if (p.preview && at === opened) { picture = layoutSeen(base) === layoutInView() ? p.preview : null; requestBoardDraw(); } },
    });
  } catch (err) {
    fail(err);
    return null;
  } finally {
    running = false;
    picture = null;
    requestBoardDraw();
  }
  // Stopped before there was anything to keep, or another project is open by now.
  if (!done.result || at !== opened) return null;
  const decision = await decide(done.result, base);
  // Who did not want this arrangement gets another one the next time.
  if (decision === 'rejected' && done.result.report.placed.length) chosen.seed = (options.seed || 1) % 9999 + 1;
  return decision;
}

function draw(ctx, view) {
  drawTracks(ctx, view, picture);
  drawPlaces(ctx, view, picture.components);
}

register({
  id: 'autoboard',
  menu: [{ menu: 'tools', group: 'Placement', label: 'Place and route…', mode: 'board', action: ask }],
  dialogs: [{ id: 'autoboard', className: 'sheet-dialog autoboard-dialog', mount() {}, open: fill }],
  overlays: [{ id: 'autoboard', mode: 'board', when: () => !!picture, draw }],
});

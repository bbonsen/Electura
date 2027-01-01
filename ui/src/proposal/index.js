// Proposals: changes to the design made by placement, routing or the assistant, for a person to
// accept, accept in part, or reject. One panel for every feature:
//
//   showProposal(proposal, { base })
//
// `proposal` is what the core returns: { title, summary, project, changes: [{ id, kind, text, items }] }.
// `base` is the project it was made for; with it, work done meanwhile is not overwritten. It also says
// which layout was in view: the proposal is about that one, whatever is on screen by now.

import { call } from '../core.js';
import { register, refresh, showPanel, style, helpButton } from '../shell.js';
import { state, on, replaceProject, setMode, goTo, sheetById, showLayout, layoutInView } from '../store.js';
import { layoutSeen } from '../view.js';
import { h, toast, fail } from '../ui.js';
import { centerOn, requestDraw } from '../editor.js';
import { centerOnBoard, requestBoardDraw } from '../board/editor.js';
import { itemAt, isBoardItem, drawBoardPreview, drawSheetPreview } from './preview.js';

style(new URL('./proposal.css', import.meta.url));

/** { proposal, base, accept: Set of change ids, resolve } or null. */
let open = null;
/** Id of the change the pointer or the last click is on. */
let looking = null;

/** The changes to draw: [{ change, lit }]. */
const shown = () => open.proposal.changes.filter((c) => open.accept.has(c.id)).map((change) => ({ change, lit: change.id === looking }));

/**
 * Show a proposal and wait for the decision. Resolves to 'accepted' or 'rejected'. A proposal that
 * is still open is rejected when the next one comes or another project is opened.
 */
export function showProposal(proposal, { base = state.project } = {}) {
  close('rejected');
  return new Promise((resolve) => {
    if (!proposal.changes.length) {
      toast(proposal.summary || 'There is nothing to change.');
      return resolve('rejected');
    }
    if (!showLayout(layoutSeen(base))) {
      toast('The layout this was made for is not there any more.');
      return resolve('rejected');
    }
    open = { proposal, base: JSON.parse(JSON.stringify(base)), accept: new Set(proposal.changes.map((c) => c.id)), resolve };
    const onBoard = proposal.changes.some((c) => c.items.some(isBoardItem));
    setMode(onBoard ? 'board' : 'schematic');
    showPanel('proposal');
    redraw();
  });
}

function close(decision) {
  if (!open) return;
  const { resolve } = open;
  open = null;
  looking = null;
  refresh();
  redraw();
  resolve(decision);
}

function redraw() {
  requestDraw();
  requestBoardDraw();
}

function accept() {
  const { proposal, base } = open;
  if (!showLayout(layoutSeen(base))) return toast('The layout this was made for is not there any more.');
  try {
    const res = call('proposal.apply', { project: state.project, proposal, base, accept: [...open.accept] });
    const n = open.accept.size - res.skipped.length;
    if (n) replaceProject(res.project);
    const left = res.skipped.length;
    toast(`${n} ${n === 1 ? 'change' : 'changes'} made.${left ? ` ${left} left out: you changed the same things meanwhile.` : ''}`);
    close(n ? 'accepted' : 'rejected');
  } catch (err) {
    fail(err);
  }
}

/** Bring a change into view. */
function goToChange(change) {
  showLayout(layoutSeen(open.base));
  looking = change.id;
  const at = change.items.map((key) => itemAt(open.proposal.project, key) || itemAt(open.base, key)).find(Boolean);
  if (at?.sheet) {
    const path = pathTo(at.sheet);
    setMode('schematic');
    if (path) { goTo(path); centerOn(at.x, at.y); }
  } else if (at) {
    setMode('board');
    centerOnBoard(at.x, at.y, 0);
  }
  redraw();
}

/** The blocks that lead to a sheet of the open project, or null when it is not in there yet. */
function pathTo(id, from = state.project.root, path = [], seen = new Set()) {
  if (from === id) return path;
  if (seen.has(from)) return null;
  seen.add(from);
  for (const b of sheetById(from)?.blocks || []) {
    const hit = pathTo(id, b.sheet, [...path, b.id], seen);
    if (hit) return hit;
  }
  return null;
}

function draw(el) {
  if (!open) return void el.replaceChildren();
  const { proposal, accept: chosen } = open;
  const all = proposal.changes.length;
  const button = h('button', { class: 'primary', onclick: accept });
  const boxes = [];
  const count = () => {
    button.textContent = chosen.size === all ? 'Accept all' : `Accept ${chosen.size} of ${all}`;
    button.disabled = !chosen.size;
    boxes.forEach((b, i) => { b.checked = chosen.has(proposal.changes[i].id); });
    redraw();
  };
  const set = (ids) => { chosen.clear(); ids.forEach((id) => chosen.add(id)); count(); };
  const look = (id) => { looking = id; redraw(); };
  const rows = proposal.changes.map((c) => {
    const box = h('input', { type: 'checkbox', 'aria-label': c.text, onchange: () => { if (box.checked) chosen.add(c.id); else chosen.delete(c.id); count(); } });
    boxes.push(box);
    return h('div', { class: 'proposal-row', onpointerenter: () => look(c.id), onpointerleave: () => look(null) },
      box, h('button', { class: 'plain', title: 'Show it in the drawing', onclick: () => goToChange(c) }, c.text));
  });
  el.replaceChildren(
    h('div', {}, h('h3', {}, proposal.title, ' ', helpButton('panel/proposal')), proposal.summary ? h('div', { class: 'sub' }, proposal.summary) : null),
    h('div', { class: 'actions' }, button, h('button', { class: 'outline', onclick: () => close('rejected') }, 'Reject')),
    h('div', { class: 'section-title' }, all === 1 ? '1 change' : `${all} changes`,
      h('span', {}, h('button', { class: 'small', onclick: () => set(proposal.changes.map((c) => c.id)) }, 'All'), h('button', { class: 'small', onclick: () => set([]) }, 'None'))),
    h('div', { class: 'proposal-list' }, rows),
  );
  count();
}

export function initProposals() {
  register({
    id: 'proposal',
    panels: [{ id: 'proposal', side: 'right', title: 'Proposal', order: 1, when: () => !!open, draw }],
    overlays: [
      { id: 'proposal', mode: 'board', when: () => !!open && layoutSeen(open.base) === layoutInView(), draw: (ctx, view) => drawBoardPreview(ctx, view, open, shown()) },
      { id: 'proposal', mode: 'schematic', when: () => !!open, draw: (ctx, view) => drawSheetPreview(ctx, view, open, shown()) },
    ],
  });
  on('project', () => close('rejected'));
}

// Two versions side by side: the list of changes in words, and the drawing they are in. Merging is
// the same view with a choice per change. The commands `diff.*` of the core find the changes; the
// project is only touched when the user presses the button, as one undo step.

import { register, openDialog, helpButton } from '../../shell.js';
import { wholeProject, replaceWhole, serialize } from '../../store.js';
import { call } from '../../core.js';
import { confirm } from '../../platform.js';
import { h, icon, toast, fail } from '../../ui.js';
import { createViewer, markKey, sceneOf } from './viewer.js';

const plural = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;
const DRAWN = ['sheet', 'board'];
const MARKS = { add: ['+', 'Added'], remove: ['−', 'Removed'], change: ['~', 'Changed'] };
const placeKey = (p) => `${p.kind} ${p.id}`;

/** What the dialog shows; null while it is closed. */
let open = null;
let ui = null;
let viewer = null;
let checkTimer = 0;

/** A project file as this window can draw it: old files leave empty lists out. */
export function readProject(text, name = 'This file') {
  let p = null;
  try { p = JSON.parse(text); } catch { /* said below */ }
  if (p?.format !== 'electura-project' || !Array.isArray(p.sheets)) throw new Error(`${name} is not an Electura project.`);
  p.symbols ||= {};
  p.footprints ||= {};
  for (const s of p.sheets) for (const list of ['parts', 'wires', 'labels', 'blocks', 'flags', 'texts', 'drawings']) s[list] ||= [];
  return p;
}

// ---- what is open ---------------------------------------------------------------------------------------

/**
 * Show what was changed from `before` to `after`, both whole projects.
 * `actions`: [{ label, primary?, run() }], buttons at the bottom; the dialog closes when run() gives true.
 */
export function showComparison({ before, after = wholeProject(), title = 'Compare', from = 'Before', to = 'After', actions = [] }) {
  const found = call('diff.projects', { project: after, before });
  begin({ kind: 'compare', title, before, after, from, to, actions, changes: found.changes, connections: found.connections, show: 'both' });
  return found;
}

/**
 * Merge `theirs` into the project that is open. `base` is the version both come from, or null when
 * nobody knows; `askBase()` then lets the user look for it. `done(project)` puts the result somewhere; by default it becomes the project.
 */
export function showMerge({ theirs, base = null, title = 'Merge', from = 'the other copy', done = null, button = 'Merge', askBase = null }) {
  begin({ kind: 'merge', title, mine: wholeProject(), was: serialize(), theirs, base, from, done, button, askBase, choose: {}, show: 'both', connections: [] });
}

function begin(next) {
  if (next.kind === 'merge') run(next);
  open = { selected: null, place: null, unfolded: false, ...next };
  const first = open.changes.find((c) => DRAWN.includes(c.place.kind) && relevant(c)) || open.changes.find((c) => DRAWN.includes(c.place.kind));
  open.place = first?.place || somewhere();
  openDialog('compare-versions');
  draw();
  later();
}

/** A place to look at when nothing that can be drawn has changed. */
function somewhere() {
  const p = open.after || open.mine;
  const s = p.sheets.find((x) => x.id === p.root) || p.sheets[0];
  return { kind: 'sheet', id: s.id, name: s.name };
}

/** Ask the core for the result with the choices made so far. */
function run(m, check = false) {
  const reply = call('diff.merge', { project: m.mine, base: m.base, theirs: m.theirs, choose: m.choose, check });
  m.reply = reply;
  m.changes = reply.changes;
  m.checked = check;
}

/** The checks take longer than a click should: they come when everything is decided. */
function later() {
  clearTimeout(checkTimer);
  if (open?.kind !== 'merge' || open.checked || open.reply.open) return;
  const mine = open;
  checkTimer = setTimeout(() => {
    if (open !== mine) return;
    try { run(mine, true); drawList(); drawFoot(); } catch (err) { fail(err); }
  }, 250);
}

/** Whether a change makes the result different from what the user has. */
const relevant = (c) => open.kind === 'compare' || c.choice !== 'mine';
const question = (c) => c.by === 'both';

function choose(change, side) {
  const before = { ...open.choose };
  open.choose[change.id] = side;
  open.selected = change.id;
  try {
    run(open);
  } catch (err) {
    open.choose = before;
    fail(err);
  }
  goTo(change);
  draw();
  later();
}

function chooseAll(side) {
  for (const c of open.changes) if (question(c)) open.choose[c.id] = side;
  run(open);
  draw();
  later();
}

// ---- the drawing -------------------------------------------------------------------------------------------

/** Which versions to compare in the drawing, and which changes to mark in it. */
function scene() {
  const { place, show } = open;
  if (open.kind === 'compare') return { before: open.before, after: open.after, place, show, marks: marksOf(open.changes) };
  const { mine, reply, base } = open;
  if (show === 'mine') return { before: base || reply.theirs, after: mine, place, show: 'after', marks: marksOf(open.changes.filter((c) => c.by !== 'theirs')) };
  if (show === 'theirs') return { before: base || mine, after: reply.theirs, place, show: 'after', marks: marksOf(open.changes.filter((c) => c.by !== 'mine')) };
  // While a question is open, the drawing shows what the other copy would bring.
  return { before: mine, after: reply.project, place, show: 'both', marks: marksOf(open.changes.filter(relevant), (c) => (c.choice ? null : reply.theirs)) };
}

function marksOf(changes, after = () => null) {
  const marks = new Map();
  for (const c of changes) for (const i of c.items) if (i.list && isHere(i)) marks.set(markKey(i.list, i.id), { unit: c.id, after: after(c) });
  return marks;
}
const isHere = (item) => (open.place.kind === 'board' ? item.layout : item.sheet) === open.place.id;

const keysOf = (change) => new Set(change.items.filter((i) => i.list && isHere(i)).map((i) => markKey(i.list, i.id)));
const chosen = () => open.changes.find((c) => c.id === open.selected) || null;

function drawScene() {
  const c = chosen();
  viewer.show(scene(), c && keysOf(c));
}

/** Bring a change into view, on the sheet or layout it is on. */
function goTo(change) {
  if (!DRAWN.includes(change.place.kind)) return;
  open.place = change.place;
}

function pick(change) {
  open.selected = open.selected === change.id && open.kind === 'compare' ? null : change.id;
  goTo(change);
  draw();
  if (!open.selected || !DRAWN.includes(change.place.kind)) return;
  // A new sheet as a whole is itself what there is to see.
  const keys = keysOf(change);
  const there = new Set(sceneOf(scene()).map((e) => e.key));
  viewer.fit([...keys].some((k) => there.has(k)) ? keys : null);
}

// ---- the list ----------------------------------------------------------------------------------------------

const markOf = (kind) => h('span', { class: 'diff-mark ' + kind, title: MARKS[kind][1], 'aria-label': MARKS[kind][1] }, MARKS[kind][0]);

function details(told) {
  const lines = told?.details || [];
  return lines.length ? h('ul', { class: 'diff-details' }, lines.map((l) => h('li', {}, l))) : null;
}

/** One change. In a merge it has a box in front: whether it goes into the result. */
function row(c) {
  const on = c.id === open.selected;
  const taken = open.kind === 'merge' && h('input', {
    type: 'checkbox', checked: c.choice === c.by, 'aria-label': `Take over: ${c.text}`,
    onchange: (e) => choose(c, e.target.checked ? c.by : c.by === 'theirs' ? 'mine' : 'theirs'),
  });
  return h('div', { class: 'diff-row' + (on ? ' active' : '') + (open.kind === 'merge' && c.choice !== c.by ? ' declined' : ''), dataset: { change: c.id } },
    taken || null,
    h('button', { class: 'diff-text', 'aria-pressed': String(on), onclick: () => pick(c) }, markOf(c.kind), h('span', {}, c.text)),
    on ? details(c) : null);
}

const NAMES = { mine: 'Yours', theirs: 'Theirs', both: 'Both routes' };

/** Something both copies changed: what each did, to choose from. */
function questionCard(c) {
  const on = c.id === open.selected;
  const says = { mine: c.mine, theirs: c.theirs, both: { text: 'Keep what each of you added' } };
  return h('div', { class: 'diff-question' + (on ? ' active' : '') + (c.choice ? '' : ' open'), dataset: { change: c.id }, role: 'radiogroup', 'aria-label': c.text },
    h('button', { class: 'diff-text', onclick: () => pick(c) }, h('strong', {}, c.text[0].toUpperCase() + c.text.slice(1)), h('span', { class: 'muted' }, c.place.name)),
    c.options.map((side) => h('label', { class: 'diff-option' + (c.choice === side ? ' chosen' : '') },
      h('input', { type: 'radio', name: 'q ' + c.id, checked: c.choice === side, onchange: () => choose(c, side) }),
      h('span', {}, h('b', {}, NAMES[side]), ' ', says[side]?.text || '', details(says[side])))));
}

function groups(changes) {
  const byPlace = new Map();
  for (const c of changes) {
    const key = placeKey(c.place);
    if (!byPlace.has(key)) byPlace.set(key, { place: c.place, list: [] });
    byPlace.get(key).list.push(c);
  }
  return [...byPlace.values()].map(({ place, list }) => h('section', {}, h('h4', {}, place.name, h('span', { class: 'muted' }, place.kind === 'board' ? 'layout' : place.kind === 'sheet' ? 'sheet' : '')), list.map(row)));
}

const lines = (title, list, className = '') => (list?.length ? h('section', { class: 'diff-notes ' + className }, h('h4', {}, title), h('ul', {}, list.map((t) => h('li', {}, t)))) : null);

function mergeList() {
  const questions = open.changes.filter(question);
  const theirs = open.changes.filter((c) => c.by === 'theirs'), mine = open.changes.filter((c) => c.by === 'mine');
  const { reply } = open;
  return [
    open.base ? null : h('section', { class: 'diff-notes warn' },
      h('p', {}, 'Electura does not know the version both copies come from, so it cannot tell who changed what: every difference is a choice.'),
      open.askBase ? h('button', { class: 'outline', onclick: () => giveBase().catch(fail) }, 'Choose the common version…') : null),
    questions.length ? h('section', {},
      h('h3', {}, open.base ? 'Both changed' : 'Differences', h('span', { class: 'diff-both' },
        h('button', { class: 'small', onclick: () => chooseAll('mine') }, 'All yours'), h('button', { class: 'small', onclick: () => chooseAll('theirs') }, 'All theirs'))),
      questions.map(questionCard)) : null,
    theirs.length ? h('section', {}, h('h3', {}, `Changes from ${open.from}`), groups(theirs)) : null,
    !questions.length && !theirs.length ? h('div', { class: 'empty' }, `Nothing in ${open.from} is new to you.`) : null,
    mine.length ? h('section', {},
      h('h3', {}, h('button', { class: 'plain', 'aria-expanded': String(open.unfolded), onclick: () => { open.unfolded = !open.unfolded; drawList(); } }, h('span', { class: 'diff-fold' + (open.unfolded ? ' down' : '') }, icon('enter')), `Your changes: ${mine.length}`)),
      open.unfolded ? groups(mine) : null) : null,
    lines('To look at', reply.notes, 'warn'),
    lines('New findings of the checks', reply.findings, 'warn'),
  ];
}

function drawList() {
  const top = ui.list.scrollTop;
  // Whoever goes through the list with the keyboard stays where they were.
  const focus = document.activeElement?.closest?.('[data-change]')?.dataset.change;
  const input = document.activeElement?.tagName === 'INPUT';
  const empty = h('div', { class: 'empty' }, 'There is no difference.');
  const list = open.kind === 'merge' ? mergeList() : [...groups(open.changes), lines('Connections', open.connections), open.changes.length ? null : empty];
  ui.list.replaceChildren(...list.filter(Boolean));
  ui.list.scrollTop = top;
  const again = focus && [...ui.list.querySelectorAll('[data-change]')].find((x) => x.dataset.change === focus);
  if (again) ((input && ([...again.querySelectorAll('input')].find((x) => x.checked) || again.querySelector('input'))) || again.querySelector('button'))?.focus({ preventScroll: true });
}

// ---- around it ------------------------------------------------------------------------------------------------

function drawHead() {
  const views = open.kind === 'compare' ? [['both', 'Changes'], ['before', open.from], ['after', open.to]] : [['both', 'Result'], ['mine', 'Yours'], ['theirs', 'Theirs']];
  ui.title.textContent = open.title;
  ui.views.replaceChildren(...views.map(([id, label]) => h('button', { class: open.show === id ? 'active' : '', 'aria-pressed': String(open.show === id), onclick: () => { open.show = id; drawHead(); drawScene(); } }, label)));
  // Every sheet and layout with a change, and the one in view.
  const places = new Map([open.place, ...open.changes.map((c) => c.place).filter((p) => DRAWN.includes(p.kind))].map((p) => [placeKey(p), p]));
  ui.place.replaceChildren(...[...places].map(([key, p]) => h('option', { value: key, selected: key === placeKey(open.place) }, p.kind === 'board' ? `Layout ${p.name}` : `Sheet ${p.name}`)));
  ui.place.value = placeKey(open.place);
  ui.place.onchange = () => { open.place = places.get(ui.place.value); open.selected = null; draw(); };
}

function drawFoot() {
  const close = h('button', { onclick: leave }, open.kind === 'merge' || open.actions.length ? 'Cancel' : 'Close');
  if (open.kind === 'compare') {
    const run = async (a, what = open) => {
      if (what.busy) return;
      what.busy = true;
      try { if (await a.run() && open === what) ui.dialog.close(); } catch (err) { fail(err); } finally { what.busy = false; }
    };
    const button = (a) => h('button', { class: a.primary ? 'primary' : 'outline', onclick: () => run(a) }, a.label);
    ui.foot.replaceChildren(h('span', { class: 'muted' }, plural(open.changes.length, 'change')), h('span', { class: 'spacer' }), close, ...open.actions.map(button));
    return;
  }
  const n = open.reply.open;
  const taken = open.changes.filter((c) => c.choice && c.choice !== 'mine').length;
  const text = n ? `${n} to decide` : open.checked ? `${plural(taken, 'change')} will be taken over` : 'Checking the result…';
  ui.foot.replaceChildren(h('span', { class: n ? 'diff-todo' : 'muted' }, text), h('span', { class: 'spacer' }), close, h('button', { class: 'primary', disabled: n > 0, onclick: () => apply().catch(fail) }, open.button));
}

function draw() {
  if (!open) return;
  drawHead();
  drawList();
  drawFoot();
  drawScene();
}

async function apply() {
  const m = open;
  if (m.reply.open) return;
  // The window is covered meanwhile, but a program that works on the design is not.
  if (serialize() !== m.was) {
    m.mine = wholeProject();
    m.was = serialize();
    run(m);
    draw();
    later();
    throw new Error('Your project changed in the meantime. The list is up to date now: look at it again.');
  }
  if (m.done) {
    if (m.busy) return;
    m.busy = true;
    try { await m.done(m.reply.project); } finally { m.busy = false; }
  } else {
    replaceWhole(m.reply.project);
    toast('Merged. Undo brings back your project as it was.');
  }
  if (open === m) { m.finished = true; ui.dialog.close(); }
}

/** Close, but not over choices that took work. */
async function leave() {
  const made = open?.kind === 'merge' && Object.keys(open.choose).length;
  if (made && !await confirm('Close without merging? Your choices are not kept.')) return;
  ui.dialog.close();
}

/** Look for the common version after all. The choices start anew: they were about something else. */
async function giveBase() {
  const m = open;
  const base = await m.askBase();
  if (!base || open !== m) return;
  const before = [m.base, m.choose];
  Object.assign(m, { base, choose: {}, selected: null });
  try { run(m); } catch (err) { [m.base, m.choose] = before; throw err; }
  draw();
  later();
}

/** What is on screen, for tests: { kind, changes, reply, place, selected }. */
export const shown = () => open;

function mount(dialog) {
  const canvas = h('canvas', { class: 'diff-canvas', 'aria-label': 'Drawing of the changes' });
  ui = {
    dialog,
    title: h('strong', { class: 'diff-title' }),
    views: h('div', { class: 'seg', role: 'group', 'aria-label': 'Version to show' }),
    place: h('select', { class: 'diff-place', 'aria-label': 'Sheet or layout' }),
    list: h('div', { class: 'diff-list' }),
    foot: h('div', { class: 'dialog-foot' }),
  };
  const legend = Object.entries(MARKS).map(([kind, [, text]]) => h('span', {}, markOf(kind), text));
  dialog.append(
    h('div', { class: 'dialog-head' }, ui.title, h('span', { class: 'spacer' }), ui.place, ui.views, h('button', { class: 'icon', title: 'Fit to window', 'aria-label': 'Fit to window', onclick: () => viewer.fit() }, icon('fit')), helpButton('dialog/compare-versions')),
    h('div', { class: 'diff-body' }, ui.list, h('div', { class: 'diff-stage' }, canvas, h('div', { class: 'diff-legend' }, legend))),
    ui.foot);
  viewer = createViewer(canvas, {
    onPick: (key) => {
      const c = open.changes.find((x) => keysOf(x).has(key));
      if (!c) return;
      open.selected = c.id;
      if (c.by === 'mine') open.unfolded = true;
      draw();
      [...ui.list.querySelectorAll('.active')].at(-1)?.scrollIntoView({ block: 'nearest' });
    },
  });
  dialog.addEventListener('cancel', (e) => { e.preventDefault(); leave().catch(fail); });
  // The event may come late, when the dialog is open again with something else.
  dialog.addEventListener('close', () => { if (dialog.open) return; clearTimeout(checkTimer); open = null; });
}

register({ id: 'compare', dialogs: [{ id: 'compare-versions', className: 'sheet-dialog diff-dialog', mount }] });

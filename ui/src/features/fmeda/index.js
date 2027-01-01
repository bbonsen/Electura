// FMEDA for functional safety: which failures of which parts endanger a safety goal, and whether the
// target is reached. The core calculates (`fmeda.*`); this dialog shows it and takes what only a
// person can decide. Everything entered is in the project and can be undone.

import { register, style, openDialog, helpButton } from '../../shell.js';
import { state, on, undo, redo, canUndo, canRedo, findBoard, goTo, select, selectBoard, setMode, sheetAt, showConfiguration } from '../../store.js';
import { call } from '../../core.js';
import { openTextFile, saveDataFile } from '../../platform.js';
import { h, icon, toast, fail, showMenu } from '../../ui.js';
import { centerOn } from '../../editor.js';
import { centerOnBoard } from '../../board/editor.js';
import { bytes, stamp } from '../fab/index.js';
import { ask, digits, edit, goals, goalWord, isIso, level, mission, newGoal, safety, shown, STANDARDS } from './model.js';
import { forget, partsTab, pick, view } from './parts.js';
import { conditionsTab, goalsTab, mechanismsTab } from './setup.js';

style(new URL('./fmeda.css', import.meta.url));

const now = { goal: null, tab: 'parts', result: null, start: { name: '', target: 'B' } };
let dialog = null;

const configurations = () => state.project.configurations || [];
const goal = () => goals().find((g) => g.id === now.goal) || goals()[0] || null;
const act = async (fn) => { try { return await fn(); } catch (err) { fail(err); schedule(); } };
const many = (n, word) => `${n} ${word}${n === 1 ? '' : 's'}`;

const VERDICT = { reached: ['Reached', 'ok'], missed: ['Missed', 'error'], incomplete: ['Incomplete', 'warn'], noLimit: ['No limits', 'none'] };

const ctx = {
  act, project: () => state.project,
  get config() { return state.config; },
  get classes() { return call('fmeda.classes', { mission: mission() }); },
  draw: () => draw(),
  choose: (id) => { now.goal = id; schedule(); },
  fill: () => act(() => {
    const { filled, unknown } = ask('fmeda.draft', { config: state.config });
    toast(`Filled in ${many(filled.length, 'part')}.${unknown.length ? ` ${unknown.length} of them ${unknown.length === 1 ? 'needs' : 'need'} numbers from you.` : ''}`);
  }),
  more: (anchor) => {
    const gone = now.result.issues.some((i) => i.code === 'part-gone');
    showMenu(anchor, [
      { label: 'Load a table of failure rates…', action: () => act(loadTable) },
      { label: 'Remove entries of parts that are gone', disabled: !gone, action: () => act(() => { const { removed } = ask('fmeda.draft', { config: state.config, refs: [], tidy: true }); toast(`Removed ${many(removed, 'entry').replace('entrys', 'entries')}.`); }) },
    ]);
  },
  show: showPart,
};

async function loadTable() {
  const file = await openTextFile('Table', ['csv', 'txt']);
  if (!file) return;
  const { filled, unused } = ask('import.failureRates', { config: state.config, text: file.text, name: file.name });
  toast(`Took numbers for ${many(filled.length, 'part')} from ${file.name}.${unused.length ? ` No part for: ${unused.slice(0, 5).join(', ')}${unused.length > 5 ? ' …' : ''}.` : ''}`);
}

/** Close, and show a part in the editor that is open: on the board if it is there, else on its sheet. */
function showPart(part) {
  const onBoard = state.mode === 'board' && findBoard('c:' + part.ref)?.item;
  if (onBoard) {
    dialog.close();
    centerOnBoard(onBoard.x, onBoard.y);
    selectBoard(['c:' + part.ref]);
    return;
  }
  const [path, id] = part.source.split('|');
  const steps = path.split('/').filter(Boolean);
  const item = sheetAt(steps)?.parts.find((p) => p.id === id);
  if (!item) return;
  dialog.close();
  setMode('schematic');
  goTo(steps);
  centerOn(item.x, item.y);
  select([id]);
}

async function save(format) {
  const file = call('fmeda.report', { project: state.project, config: state.config, format, date: stamp() });
  const [description, ext] = { xlsx: ['Workbook', ['xlsx']], csv: ['Table', ['csv']] }[format];
  if (await saveDataFile(file.name, bytes(file.data), { description, ext })) toast(`Saved ${file.name}.`);
}

// ---- left side ---------------------------------------------------------------------------------------

function metric(m) {
  const limit = m.limit == null ? '' : `${m.atLeast ? 'at least' : 'below'} ${shown(m.limit, m.unit)}`;
  return h('div', { class: 'fmeda-metric' + (m.met === false ? ' missed' : m.met ? ' met' : ''), title: `${m.formula}` },
    h('span', {}, m.name), h('strong', {}, shown(m.value, m.unit)),
    h('span', { class: 'fmeda-limit' }, limit, m.met == null ? null : h('span', { class: 'fmeda-met' }, m.met ? '✓' : '✕')));
}

function goalList(result) {
  const chosen = goal();
  return h('section', {}, result.goals.map((g) => {
    const [text, kind] = VERDICT[g.verdict];
    const active = g.id === chosen?.id;
    return h('div', { class: 'fmeda-goal' + (active ? ' active' : '') },
      h('button', { class: 'plain', 'aria-pressed': String(active), 'data-key': `Goal ${g.id}`, onclick: () => { now.goal = g.id; draw(); } },
        h('span', { class: 'fmeda-goal-name' }, h('strong', {}, g.name), h('span', { class: 'muted' }, level(g.target))),
        h('span', { class: 'fmeda-verdict ' + kind }, text)),
      active ? h('div', { class: 'fmeda-metrics' }, g.metrics.map(metric),
        g.verdict === 'incomplete' && g.met != null ? h('p', { class: 'muted' }, `The numbers so far ${g.met ? 'keep' : 'miss'} the limits, but they do not count until nothing is open.`) : null) : null);
  }));
}

function contributors(result) {
  const g = result.goals.find((x) => x.id === goal()?.id);
  if (!g?.contributors.length) return null;
  const most = Math.max(3, Math.min(g.inTheWay || 0, 12));
  const names = { spfm: 'the single-point metric', lfm: 'the latent metric', sff: 'the safe failure fraction' };
  const jump = (c) => { now.tab = 'parts'; view.unfolded.add(c.ref); view.only = { title: c.ref, refs: [c.ref] }; draw(); };
  return h('section', {}, h('h3', {}, g.inTheWay ? 'In the way of the target' : 'Largest contributions'),
    g.contributors.slice(0, most).map((c) => h('button', { class: 'fmeda-contributor', title: c.ifCovered == null ? null : `With 99 % of it covered, ${names[c.metric]} would be ${shown(c.ifCovered, '%')}`, onclick: () => jump(c) },
      h('span', { class: 'fmeda-bar-back' }, h('span', { style: `width:${Math.max(2, c.percent)}%` })),
      h('span', {}, h('strong', {}, c.ref), ` ${c.mode}`), h('span', { class: 'num' }, `${digits(c.harm)} FIT`))),
    g.inTheWay ? h('p', { class: 'muted' }, `Controlling the largest ${g.inTheWay === 1 ? 'one' : g.inTheWay} would be enough to reach ${level(g.target)}.`)
      : g.met === false && g.verdict !== 'incomplete' ? h('p', { class: 'muted' }, 'Controlling single failures is not enough to reach the target.') : null);
}

function openPoints(result) {
  const jump = (i) => {
    if (i.goal) now.goal = i.goal;
    if (i.refs.length) { now.tab = 'parts'; Object.assign(view, { only: { title: `${many(i.refs.length, 'part')}`, refs: i.refs }, filter: '', open: false }); }
    else now.tab = { 'no-goals': 'goals', 'no-target': 'goals', architecture: 'goals', 'mechanism-coverage': 'mechanisms', mission: 'conditions' }[i.code] || 'parts';
    draw();
  };
  const { errors, warnings, issues } = result;
  return h('section', {}, h('h3', {}, h('span', { class: 'badge ' + (errors ? 'error' : warnings ? 'warn' : 'ok') }, errors || warnings || '✓'), errors ? 'Still open' : warnings ? 'To look at' : 'Nothing is open'),
    issues.map((i) => h('div', { class: 'with-help' }, h('button', { class: 'fmeda-issue', onclick: () => jump(i) }, h('span', { class: 'dot ' + i.severity }), h('span', {}, i.message)), helpButton(`finding/fmeda/${i.code}`))));
}

// ---- the dialog --------------------------------------------------------------------------------------

function head(result) {
  const tool = (name, title, can, fn) => h('button', { class: 'icon', title, 'aria-label': title, disabled: !can, onclick: fn }, icon(name));
  const configs = configurations();
  return h('div', { class: 'dialog-head' }, h('strong', { class: 'fmeda-title' }, 'FMEDA'),
    pick('Standard', safety().standard || 'iso26262', STANDARDS, (v) => edit((s) => { s.standard = v; })),
    configs.length ? pick('Configuration', state.config, configs.map((c) => [c.id, c.name]), (id) => { showConfiguration(id); schedule(); }) : null,
    h('span', { class: 'spacer' }),
    tool('undo', 'Undo', canUndo(), undo), tool('redo', 'Redo', canRedo(), redo),
    result.goals.length ? h('button', { class: 'outline', onclick: (e) => showMenu(e.currentTarget, [{ label: 'Workbook with formulas (.xlsx)…', action: () => act(() => save('xlsx')) }, { label: 'Table (.csv)…', action: () => act(() => save('csv')) }]) }, 'Save the report…') : null,
    h('button', { class: 'outline', onclick: () => dialog.close() }, 'Close'), helpButton('dialog/fmeda'));
}

/** The first goal: with it, all parts are filled in. */
function welcome(result) {
  const { start } = now;
  const targets = isIso() ? ['A', 'B', 'C', 'D'].map((x) => [x, `ASIL ${x}`]) : ['1', '2', '3', '4'].map((x) => [x, `SIL ${x}`]);
  if (!targets.some((t) => t[0] === start.target)) start.target = isIso() ? 'B' : '2';
  const name = h('input', { type: 'text', 'aria-label': 'First goal', 'data-key': 'First goal', value: start.name, placeholder: isIso() ? 'The motor does not start by itself' : 'Closes the valve when the pressure is too high', oninput: (e) => { start.name = e.target.value; }, onkeydown: (e) => { if (e.key === 'Enter') begin(); } });
  const begin = () => act(() => {
    if (!start.name.trim()) { name.focus(); return; }
    const project = structuredClone(state.project);
    const g = newGoal(start.name.trim(), start.target);
    project.safety = { standard: 'iso26262', mission: mission(), mechanisms: [], parts: {}, ...project.safety, goals: [g] };
    now.goal = g.id;
    ask('fmeda.draft', { project, config: state.config });
  });
  return h('div', { class: 'fmeda-welcome' },
    h('h2', {}, 'Which failures are dangerous?'),
    h('p', {}, `An FMEDA goes through every part and every way it can fail, and shows whether the device is safe enough for ISO 26262 or IEC 61508. Electura fills in the ${result.parts.length === 1 ? 'part' : `${result.parts.length} parts`} of this design with failure rates and failure modes from public handbooks. What each failure does is for you to say.`),
    h('div', { class: 'fmeda-fields' },
      h('label', { class: 'long' }, h('span', {}, `Start with a ${goalWord()}`), name),
      h('label', {}, h('span', {}, 'Target'), pick('Target of the first goal', start.target, targets, (v) => { start.target = v; })),
      h('button', { class: 'primary', onclick: begin }, 'Start')),
    h('p', { class: 'muted' }, 'Electura is not a qualified tool, and the handbook data is old. Use the result to design and to compare; a claim of safety needs a review by an expert.'));
}

const TABS = [['parts', 'Parts'], ['goals', 'Goals'], ['mechanisms', 'Mechanisms'], ['conditions', 'Conditions']];

function body(result) {
  if (!goals().length && !Object.keys(safety().parts || {}).length) return welcome(result);
  const tab = { parts: () => partsTab(result, goal(), ctx), goals: () => goalsTab(ctx), mechanisms: () => mechanismsTab(ctx), conditions: () => conditionsTab(result, ctx) }[now.tab]();
  const name = (id, text) => (id === 'goals' && !isIso() ? 'Functions' : text);
  return h('div', { class: 'fmeda-body' },
    h('div', { class: 'fmeda-side' }, goalList(result), contributors(result), openPoints(result)),
    h('div', { class: 'fmeda-main' },
      h('div', { class: 'fmeda-tabs', role: 'tablist' }, TABS.map(([id, text]) => h('button', { role: 'tab', 'aria-selected': String(id === now.tab), class: id === now.tab ? 'active' : '', 'data-key': `Tab ${id}`, onclick: () => { now.tab = id; draw(); } }, name(id, text)))),
      tab));
}

/** Draw everything again; what had the focus, and what was scrolled, stays as it was. */
function draw() {
  if (!dialog?.open || !now.result) return;
  const key = dialog.contains(document.activeElement) ? document.activeElement.getAttribute?.('data-key') : null;
  const range = key && document.activeElement.selectionStart != null ? [document.activeElement.selectionStart, document.activeElement.selectionEnd] : null;
  const scrolled = ['.fmeda-side', '.fmeda-list', '.fmeda-page'].map((s) => [s, dialog.querySelector(s)?.scrollTop || 0]);
  dialog.replaceChildren(head(now.result), body(now.result));
  for (const [s, top] of scrolled) { const el = dialog.querySelector(s); if (el && top) el.scrollTop = top; }
  if (!key) return;
  const again = [...dialog.querySelectorAll('[data-key]')].find((el) => el.getAttribute('data-key') === key);
  again?.focus();
  if (range && again?.setSelectionRange) again.setSelectionRange(...range);
}

function update() {
  try {
    now.result = call('fmeda.calculate', { project: state.project, config: state.config });
    const there = new Set(now.result.parts.map((p) => p.ref));
    for (const set of [view.picked, view.unfolded]) for (const ref of set) if (!there.has(ref)) set.delete(ref);
    draw();
  } catch (err) { fail(err); }
}

// A field reports its change while the pointer is still on its way to a button, or the focus to the
// next field. Drawing right then would take that button or field away, so it waits for the end of it.
let waiting = false, pressed = false;
function schedule() {
  if (waiting || !dialog?.open) return;
  waiting = true;
  setTimeout(settle);
}
function settle() {
  if (!waiting || pressed) return;
  waiting = false;
  if (dialog.open) update();
}

function open() {
  openDialog('fmeda');
  update();
  dialog.querySelector('[data-key="First goal"]')?.focus();
}

function keys(e) {
  const mod = e.metaKey || e.ctrlKey;
  // A field that is being typed in undoes its own typing.
  if (!mod || e.altKey || e.target.matches?.('input[type="text"]')) return;
  const key = e.key.toLowerCase();
  if (key !== 'z' && key !== 'y') return;
  e.preventDefault();
  if (key === 'y' || e.shiftKey) redo(); else undo();
}

register({
  id: 'fmeda',
  menu: [{ menu: 'tools', group: 'Analysis', label: 'Functional safety (FMEDA)…', action: open }],
  dialogs: [{
    id: 'fmeda', className: 'sheet-dialog fmeda-dialog',
    mount: (el) => {
      dialog = el;
      el.addEventListener('keydown', keys);
      el.addEventListener('pointerdown', () => { pressed = true; }, true);
      for (const end of ['pointerup', 'pointercancel']) window.addEventListener(end, () => { pressed = false; setTimeout(settle); }, true);
    },
  }],
});
on('change', schedule);
on('project', () => { forget(); Object.assign(now, { goal: null, tab: 'parts', result: null, start: { name: '', target: 'B' } }); dialog?.close?.(); });

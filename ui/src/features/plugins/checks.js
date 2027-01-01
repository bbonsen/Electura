// The checks of plugins: run a moment after every change, like Electura's own, and listed at the bottom.

import { state, on, emit, inGesture, findBoard, selectBoard } from '../../store.js';
import { call } from '../../core.js';
import { h, toast } from '../../ui.js';
import { helpButton } from '../../shell.js';
import { countFindings } from '../../panels/findings.js';
import { centerOnBoard } from '../../board/editor.js';
import { show as showInSchematic } from '../find/index.js';
import { all, askQuietly, trouble } from './live.js';

/** plugin id -> { p, findings, more, problem }, of the project in view. */
const found = new Map();
export const results = () => [...found.values()];
export const forget = (id) => { if (found.delete(id)) emit('plugins'); };

const inMode = (x) => !x.mode || x.mode === state.mode;
const checking = () => all().filter((p) => p.record.plugin.checks?.some(inMode));

let timer = 0, running = false, again = false;
export function scheduleChecks(ms = 600) {
  clearTimeout(timer);
  timer = setTimeout(() => void runChecks(), ms);
  timer.unref?.();
}

/** Ask every plugin that has a check for this view. One that had to be stopped is left alone. */
export async function runChecks() {
  if (running) { again = true; return; }
  if (!state.project || inGesture()) return void (checking().length && scheduleChecks());
  running = true;
  const project = state.project;
  try {
    await Promise.all(checking().filter((p) => !p.trouble).map(async (p) => {
      const list = [];
      let more = 0, problem = null;
      for (const c of p.record.plugin.checks.filter(inMode)) {
        try {
          const r = await askQuietly(p, { event: 'check', id: c.id, mode: state.mode });
          list.push(...r?.findings || []);
          more += r?.moreFindings || 0;
        } catch (err) { problem = String(err.message || err).replace(/[.\s]+$/, ''); }
      }
      if (p.on && project === state.project) found.set(p.record.plugin.id, { p, findings: list, more, problem });
    }));
  } finally {
    running = false;
    emit('plugins');
    if (again || project !== state.project) { again = false; scheduleChecks(); }
  }
}

/** What a command of a plugin found takes the place of what its check said, until that runs again. */
export function show(p, { findings, moreFindings = 0 }) {
  found.set(p.record.plugin.id, { p, findings, more: moreFindings, problem: null });
  emit('plugins');
}

// ---- the list ------------------------------------------------------------------------------------------------

const count = (kind) => results().reduce((n, r) => n + r.findings.filter((f) => f.severity === kind).length, 0);
const stopped = () => all().filter((p) => p.trouble);
const broken = () => results().filter((r) => r.problem && !r.p.trouble);

export const anything = () => checking().length > 0 || results().some((r) => r.findings.length) || stopped().length > 0;

export function status() {
  const errors = count('error'), warnings = count('warning'), bad = stopped().length + broken().length;
  return {
    kind: errors || bad ? 'error' : warnings ? 'warn' : 'ok', badge: errors || warnings || (bad ? '!' : '✓'),
    text: [countFindings({ errors, warnings }), bad ? `${bad} ${bad === 1 ? 'plugin' : 'plugins'} stopped` : null].filter(Boolean).join(', ') || 'No problems found',
  };
}

/** Go to the part or net of a finding, in the view that is open when it is there. */
function goTo({ part, net }) {
  if (part && state.mode === 'board') {
    const at = findBoard('c:' + part);
    if (at) { selectBoard(['c:' + part]); return centerOnBoard(at.item.x, at.item.y); }
  }
  const query = part || net;
  const { hits } = call('schematic.find', { project: state.project, query, limit: 200 });
  const hit = hits.find((x) => x.kind === (part ? 'part' : 'net') && x.text.split(/\s/)[0] === query) || hits.find((x) => x.kind === (part ? 'part' : 'net'));
  if (!hit) return toast(`${query} is not in this design.`);
  setSchematic();
  showInSchematic(hit);
}

let setSchematic = () => {};
export const onSchematic = (fn) => { setSchematic = fn; };

export function draw(el) {
  const rows = [];
  for (const p of stopped()) rows.push(h('div', { class: 'row' }, h('span', { class: 'dot error' }), trouble(p)));
  for (const r of broken()) rows.push(h('div', { class: 'row' }, h('span', { class: 'dot error' }), h('span', {}, `${r.p.record.plugin.name}: ${r.problem}.`)));
  const order = { error: 0, warning: 1, info: 2 };
  const lines = results().flatMap((r) => r.findings.map((f) => ({ f, name: r.p.record.plugin.name }))).sort((a, b) => order[a.f.severity] - order[b.f.severity]);
  for (const { f, name } of lines) {
    rows.push(h('div', { class: 'row', onclick: f.part || f.net ? () => goTo(f) : null },
      h('span', { class: 'dot ' + f.severity }), h('span', {}, f.message), h('span', { class: 'where' }, name), helpButton('panel/plugin-findings')));
  }
  const more = results().reduce((n, r) => n + r.more, 0);
  if (more) rows.push(h('div', { class: 'muted plugin-note' }, `${more} more are not shown.`));
  if (!rows.length) rows.push(h('div', { class: 'muted plugin-note' }, 'The checks of your plugins run as you work. Nothing to fix.'));
  el.replaceChildren(...rows);
}

on('change', () => scheduleChecks());
for (const evt of ['mode', 'config']) on(evt, () => scheduleChecks(50));
on('project', () => { found.clear(); scheduleChecks(50); });

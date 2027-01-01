// The plugins that are switched on, as the window knows them: their commands, panels and checks in the
// registry, and what happens with the answers they give.

import { register, refresh, entries } from '../../shell.js';
import { state, emit, currentTab } from '../../store.js';
import { h, toast, fail } from '../../ui.js';
import { showProposal } from '../../proposal/index.js';
import { isDesktop, openTextFile, saveTextFile } from '../../platform.js';
import { createRunner, Stopped } from './runner.js';
import { installed, codeOf } from './store.js';
import { elements, valuesOf } from './view.js';
import { forget, show as showFindings, scheduleChecks } from './checks.js';

/** id -> { record, runner, on, trouble, panels }. */
const live = new Map();
/** Plugins get a name of their own in the registry every time, as nothing can be taken out of it. */
let made = 0;
/** What a command and its follow-ups may ask the host for, one after the other. */
const MOST_STEPS = 50;

let makeRunner = createRunner;
/** For tests, which have no web workers of a browser. */
export const useRunner = (fn) => { makeRunner = fn; };
export const all = () => [...live.values()];
export const liveAs = (id) => live.get(id) || null;

const sentence = (err) => String(err?.message || err).replace(/[.\s]+$/, '');

/** Bring the registry in step with the plugins that are installed and switched on. */
export function sync() {
  for (const [id, p] of live) {
    const now = installed().find((r) => r.plugin.id === id);
    if (now?.enabled && JSON.stringify([now.plugin, now.may, now.size]) === JSON.stringify([p.record.plugin, p.record.may, p.record.size])) continue;
    p.on = false;
    p.runner.stop();
    live.delete(id);
    forget(id);
  }
  for (const record of installed()) if (record.enabled && !live.has(record.plugin.id)) activate(record);
  refresh();
  scheduleChecks(0);
}

function activate(record) {
  const { plugin, may } = record;
  const p = { record, on: true, trouble: null, panels: [], runner: makeRunner({ code: () => codeOf(plugin.id), may }) };
  const n = ++made;
  const when = () => p.on;
  const taken = (key, mode) => ['menu', 'tools', 'commands', 'shortcuts'].some((kind) => entries(kind, mode || state.mode).some((x) => x.key === key));
  const notes = [];
  const actions = plugin.commands || [];
  const keyed = (c) => {
    if (!c.key) return {};
    if (taken(c.key, c.mode)) { notes.push(`${c.key} is in use already; "${c.title}" has no key.`); return {}; }
    // Read anew each time: a plugin that is switched off gives its key back.
    return { get key() { return p.on ? c.key : undefined; } };
  };
  const act = (c) => () => perform(p, { event: 'command', id: c.id }, c.title);
  p.panels = (plugin.panels || []).map((x) => panel(p, x, `plugin-${n}-${x.id}`));
  register({
    id: `plugin:${n}`,
    menu: actions.filter((c) => c.menu).map((c) => Object.defineProperties({
      menu: c.menu === 'tools' ? 'tools' : 'file', group: c.menu === 'tools' ? `${plugin.name} (plugin)` : c.menu,
      label: c.menu === 'tools' ? c.title : `${c.title} (plugin)`, order: 100, mode: c.mode, when, action: act(c),
    }, Object.getOwnPropertyDescriptors(keyed(c)))),
    commands: actions.filter((c) => !c.menu).map((c) => Object.defineProperties({
      id: `plugin-${n}-${c.id}`, title: `${plugin.name}: ${c.title}`, mode: c.mode, when, run: act(c),
    }, Object.getOwnPropertyDescriptors(keyed(c)))),
    panels: p.panels.map((x) => x.entry),
  });
  p.notes = notes;
  live.set(plugin.id, p);
}

/** Put the plugin's trouble where the user sees it, and say so once. */
export function inTrouble(p, err) {
  if (!p.on) return;
  p.trouble = sentence(err);
  emit('plugins');
}

/**
 * Ask a plugin something without the user having asked: no more after it had to be stopped, until the
 * user wants it again.
 */
export async function askQuietly(p, event) {
  if (p.trouble) return null;
  try {
    return await p.runner.ask(event, { project: state.project, config: state.config, cause: 'change' });
  } catch (err) {
    if (err instanceof Stopped) inTrouble(p, err);
    throw err;
  }
}

export function tryAgain(p) {
  p.trouble = null;
  emit('plugins');
  scheduleChecks(0);
  p.panels.forEach((x) => x.look());
}

/** Something to do for the user: with a card to stop it, and everything that comes of it. */
async function perform(p, event, title, panel = null) {
  const { name } = p.record.plugin;
  const tab = currentTab(), project = structuredClone(state.project), config = state.config;
  p.trouble = null;
  let card = null, stopped = false;
  const stop = () => { stopped = true; p.runner.stop('you stopped it'); };
  const showCard = () => {
    card = h('div', { class: 'job', role: 'status' }, h('strong', {}, title), h('progress', { 'aria-label': title }), h('span', { class: 'muted' }, name), h('button', { class: 'outline small', onclick: stop }, 'Stop'));
    document.getElementById('jobs')?.append(card);
  };
  const ask = async (e) => {
    const timer = setTimeout(showCard, 400);
    try { return await p.runner.ask(e, { project, config, cause: 'user' }); } finally { clearTimeout(timer); card?.remove(); card = null; }
  };
  const values = event.values;
  try {
    for (let i = 0; ; i++) {
      if (i === MOST_STEPS) throw new Stopped(`it asked for more than ${MOST_STEPS} files and requests in a row`);
      const r = await ask(event);
      if (!p.on) return;
      if (r.message) toast(`${name}: ${r.message}`);
      if (r.findings) showFindings(p, r);
      if (r.view && panel) panel.put(r.view);
      if (r.propose) {
        if (tab !== currentTab()) return void toast(`${name} has a proposal for a project that is not in view any more.`);
        if (!r.propose.changes.length) return void toast(`${name}: there is nothing to change.`);
        await showProposal(named(r.propose, name), { base: project });
        return;
      }
      if (!r.next) break;
      event = { ...await carryOut(p, r.next), keep: r.keep ?? null, ...(values ? { values } : {}) };
    }
    emit('plugins');
  } catch (err) {
    if (!p.on || stopped) return;
    if (err instanceof Stopped) {
      p.runner.stop();
      inTrouble(p, err);
      fail(new Error(`The plugin “${name}” was stopped: ${sentence(err)}. Your design is as it was.`));
    } else fail(new Error(`${name}: ${sentence(err)}.`));
  }
}

/** The proposal says who made it. */
const named = (proposal, name) => ({ ...proposal, summary: [proposal.summary, `From the plugin “${name}”.`].filter(Boolean).join(' ') });

/**
 * Do what a plugin asked for and say how it went. The answer was checked against its permissions; in the
 * desktop app the shell looks again, in its own list (crates/electura-app/src/plugins.rs).
 */
async function carryOut(p, { fetch, save, open }) {
  const { id } = p.record.plugin;
  const invoke = (command, args) => window.__TAURI__.core.invoke(command, { id, ...args });
  const failed = (event, err) => ({ event, error: sentence(err) });
  if (fetch) {
    if (!isDesktop) return failed('fetched', 'In the browser, plugins cannot use the internet. The desktop app can do this');
    try { return { event: 'fetched', ...await invoke('plugin_fetch', { request: fetch }) }; } catch (err) { return failed('fetched', err); }
  }
  if (save) {
    const ext = [save.name.split('.').pop()];
    try {
      const name = isDesktop ? await invoke('plugin_save', save) : await saveTextFile(save.name, save.text, { description: 'File', ext });
      return { event: 'saved', name: name ?? null };
    } catch (err) { return failed('saved', err); }
  }
  try {
    const file = isDesktop ? await invoke('plugin_open', open) : await openTextFile(open.title, open.extensions);
    return { event: 'opened', name: file?.name ?? null, text: file?.text ?? null };
  } catch (err) { return failed('opened', err); }
}

// ---- panels ---------------------------------------------------------------------------------------------------

function panel(p, { id, title, mode }, element) {
  let view = null, values = {}, problem = null, seen = null, timer = 0, project = null;
  let body = null;

  /** Ask for the view again, when the panel can be seen. */
  async function look() {
    clearTimeout(timer);
    if (!body?.isConnected || !p.on) return;
    const at = `${state.rev}/${state.config}`;
    seen = at;
    try {
      const r = await askQuietly(p, { event: 'panel', id, values });
      problem = null;
      if (r?.view) view = r.view;
    } catch (err) { problem = sentence(err); }
    // A field that is being filled in stays as it is.
    if (!body.contains(document.activeElement)) paint();
  }
  const set = (key, value) => { values = { ...values, [key]: value }; void look().then(paint); };
  const press = (button) => perform(p, { event: 'press', id, button, values: { ...valuesOf(view), ...values } }, view.find((c) => c.id === button)?.label || title, { put: (v) => { view = v; values = {}; paint(); } });

  function paint() {
    if (!body) return;
    const at = body.contains(document.activeElement) ? document.activeElement.dataset.id : null;
    body.replaceChildren(
      ...(p.trouble ? [trouble(p)] : problem ? [h('p', { class: 'plugin-text error' }, `${problem}.`)] : []),
      h('div', { class: 'plugin-view' }, view ? elements(view, set, press) : p.trouble || problem ? [] : [h('p', { class: 'plugin-text muted' }, 'Starting the plugin…')]),
      h('div', { class: 'plugin-from' }, `From the plugin “${p.record.plugin.name}”`),
    );
    if (at) body.querySelectorAll(`[data-id="${at}"]`)[0]?.focus?.();
  }

  const entry = {
    id: element, side: 'right', title, mode, order: 20, className: 'plugin-panel', when: () => p.on, on: ['change', 'project', 'config', 'plugins'],
    draw(el) {
      body = el;
      const tab = currentTab();
      // What was entered belongs to the project it was entered for.
      if (project !== tab) { project = tab; view = null; values = {}; }
      if (!el.childNodes.length || !view || p.trouble) paint();
      if (seen === `${state.rev}/${state.config}` && view) return;
      clearTimeout(timer);
      timer = setTimeout(look, view ? 400 : 0);
    },
  };
  return { entry, look };
}

/** What is shown in the place of a plugin that had to be stopped. */
export const trouble = (p) => h('div', { class: 'plugin-trouble' },
  h('span', {}, `“${p.record.plugin.name}” was stopped: ${p.trouble}. Your design is as it was.`),
  h('button', { class: 'outline small', onclick: () => tryAgain(p) }, 'Try again'));


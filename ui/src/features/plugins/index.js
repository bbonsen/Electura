// Plugins: programs of others that add commands, panels and checks. See crates/electura-plugin for what one
// is, and docs/help/plugins.md for how to use and make one.
//
//   store.js   which ones are installed, and taking one in
//   live.js    those that are switched on: their entries in the window, and what comes of their answers
//   runner.js  starts a plugin's worker and ends it when it does not behave
//   worker.js  host.js   the other side of that: the plugin itself, and the commands it may use
//   view.js    checks.js the panels they describe, and the list of what their checks found

import { register, style, openDialog, helpButton } from '../../shell.js';
import { on, setMode } from '../../store.js';
import { h, toast, fail } from '../../ui.js';
import { confirm, isDesktop } from '../../platform.js';
import * as store from './store.js';
import { sync, liveAs, tryAgain } from './live.js';
import { anything, draw as drawFindings, onSchematic, status } from './checks.js';

style(new URL('./plugins.css', import.meta.url));
onSchematic(() => setMode('schematic'));

let dialog = null, busy = '', offered = null, problem = '', address = '';

/** Do something with a plugin, with the window saying what is going on. */
async function run(text, work, done) {
  if (busy) return;
  busy = text;
  problem = '';
  draw();
  try {
    const id = await work();
    sync();
    if (id !== null && done) toast(done(store.installedAs(id)?.plugin));
    return id;
  } catch (err) {
    problem = String(err?.message || err);
  } finally {
    busy = '';
    draw();
  }
}

const taken = (p) => `“${p?.name}” ${p?.version} is installed.`;
const fromFile = () => run('Reading the plugin…', store.installFile, taken);
const fromExample = (name) => run('Reading the plugin…', () => store.installExample(name), taken);
const fromAddress = (url) => run('Asking the repository what it has…', () => store.installAddress(url), taken);

async function removeIt({ plugin }) {
  if (!await confirm(`Remove the plugin “${plugin.name}”? Your designs stay as they are.`)) return;
  await run('Removing it…', async () => { await store.remove(plugin.id); return plugin.id; }, () => `“${plugin.name}” is removed.`);
}

/** The permissions in the words of the question. */
const WORDS = [
  [(m) => m.read, 'reads the design'], [(m) => m.propose, 'proposes changes'], [(m) => m.files, 'opens and saves files you pick'],
  [(m) => m.network.length, (m) => `exchanges data with ${m.network.join(', ')}`],
];
const permissions = (may) => WORDS.filter(([has]) => has(may)).map(([, text]) => (typeof text === 'string' ? text : text(may))).join(' · ') || 'no permissions';

function row(r) {
  const { plugin, may, enabled, source } = r;
  const p = liveAs(plugin.id);
  const button = (text, action) => h('button', { class: 'outline small', disabled: !!busy, onclick: action }, text);
  return h('div', { class: 'plugin-row' },
    h('label', { class: 'plugin-on', title: enabled ? 'Switch it off' : 'Switch it on' }, h('input', {
      type: 'checkbox', checked: enabled, disabled: !!busy, 'aria-label': `${plugin.name} is on`,
      onchange: (e) => run(enabled ? 'Switching it off…' : 'Switching it on…', async () => { await store.setEnabled(plugin.id, e.target.checked); return null; }),
    })),
    h('div', { class: 'plugin-about' },
      h('div', {}, h('strong', {}, plugin.name), ' ', h('span', { class: 'muted' }, plugin.version)),
      h('div', {}, plugin.about),
      h('div', { class: 'muted' }, `May: ${permissions(may)}`),
      h('div', { class: 'muted' }, `From ${source}`),
      (p?.notes || []).map((n) => h('div', { class: 'warn' }, n)),
      p?.trouble ? h('div', { class: 'warn' }, `It was stopped: ${p.trouble}. `, button('Try again', () => { tryAgain(p); draw(); })) : null),
    h('div', { class: 'plugin-buttons' },
      r.address && isDesktop ? button('Look for an update…', () => fromAddress(r.address)) : null,
      button('Remove…', () => void removeIt(r))));
}

function draw() {
  if (!dialog) return;
  const list = store.installed();
  const input = h('input', {
    value: address, placeholder: 'https://github.com/owner/name', spellcheck: false, disabled: !!busy, 'aria-label': 'Address of the repository',
    oninput: (e) => { address = e.target.value; }, onkeydown: (e) => { e.stopPropagation(); if (e.key === 'Enter' && address.trim()) void fromAddress(address.trim()); },
  });
  const missing = (offered || []).filter((x) => !store.installedAs(x.plugin.id));
  dialog.replaceChildren(
    h('div', { class: 'dialog-head' }, h('strong', {}, 'Plugins'), h('span', { class: 'spacer' }), helpButton('dialog/plugins')),
    h('div', { class: 'plugins-body' },
      list.length ? list.map(row) : h('p', {}, 'No plugin is installed. A plugin adds commands, panels or checks to Electura. It is a program of somebody else: you see what it wants to do before it is installed, and it gets nothing more.'),
      problem ? h('p', { class: 'plugins-problem', role: 'alert' }, problem) : null,
      busy ? h('p', { class: 'muted', role: 'status' }, busy) : null,
      missing.length ? [h('h3', {}, 'Examples'), ...missing.map(({ name, plugin }) => h('div', { class: 'plugin-row' },
        h('div', { class: 'plugin-about' }, h('strong', {}, plugin.name), h('div', {}, plugin.about)),
        h('button', { class: 'outline small', disabled: !!busy, onclick: () => fromExample(name) }, 'Install…')))] : null,
      h('h3', {}, 'From a repository'),
      isDesktop ? h('div', { class: 'plugins-address' }, input, h('button', { class: 'outline', disabled: !!busy, onclick: () => address.trim() && fromAddress(address.trim()) }, 'Look…'))
        : h('p', { class: 'muted' }, 'Only the desktop app can install from the address of a repository. In a browser, download the .wasm file from there yourself and choose it here.')),
    h('div', { class: 'dialog-foot' }, h('span', { class: 'spacer' }), h('button', { onclick: () => dialog.close() }, 'Close'),
      h('button', { class: 'primary', disabled: !!busy, onclick: fromFile }, 'Install from a file…')),
  );
}

async function open(el) {
  dialog = el;
  problem = '';
  draw();
  if (!offered) {
    try { offered = await store.examples(); } catch (err) { console.warn('Example plugins:', err); offered = []; }
    draw();
  }
}

register({
  id: 'plugins',
  menu: [{ menu: 'tools', group: 'Plugins', label: 'Plugins…', order: 90, action: () => openDialog('plugins') }],
  dialogs: [{ id: 'plugins', className: 'sheet-dialog plugins-dialog', mount: (el) => { dialog = el; }, open }],
  panels: [{ id: 'plugin-findings', side: 'bottom', title: 'Plugin checks', order: 5, when: anything, on: ['plugins'], status, draw: drawFindings }],
});
on('plugins', () => { if (dialog?.open) draw(); });

/** Resolves when the plugins that are installed are in the window. */
export const ready = store.load().then(sync, (err) => {
  // A browser that keeps nothing (a private window) has no plugins; the rest works.
  console.warn('Plugins:', err);
});
void ready.catch(fail);

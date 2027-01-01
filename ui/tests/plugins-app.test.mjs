// Plugins in the whole app, as the desktop app runs it: what one adds to the window, what comes of its
// answers, and that it is gone when it is switched off. The shell is played by a few lines here; what it
// refuses is tested in crates/electura-app/src/plugins.rs.
import test, { after } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
import { startApp } from './app.mjs';
import { DOES, makePlugin, example, coreBytes, nodeWorker } from './plugin-maker.mjs';
import { createRunner } from '../src/features/plugins/runner.js';

const skip = !existsSync(new URL('../core/plugins/ring.wasm', import.meta.url)) && !process.env.CI && 'run "npm run wasm" first';
let page, shell, store, core, plugins, live, checks, mine;
after(() => setTimeout(() => process.exit(), 50)); // timers of the app keep Node running

/** What the shell was asked, and the plugins it has. */
const asked = [], shelf = new Map();
let fetched = null, saved = null;
async function invoke(command, args = {}) {
  asked.push([command, args]);
  if (command === 'plugins_list') return [...shelf.values()].map(({ data, ...shown }) => shown);
  if (command === 'plugin_code') return Uint8Array.from(Buffer.from(shelf.get(args.id).data, 'base64')).buffer;
  if (command === 'plugin_enable') shelf.get(args.id).enabled = args.enabled;
  if (command === 'plugin_remove') shelf.delete(args.id);
  if (command === 'plugin_install_example') return put(example(args.name), 'the examples of Electura');
  if (command === 'plugin_fetch') { if (fetched instanceof Error) throw fetched; return fetched; }
  if (command === 'plugin_save') { saved = args; return args.name; }
  return null;
}
function put(data, source = 'a test') {
  const { plugin, size } = core.call('plugin.open', { data });
  shelf.set(plugin.id, { plugin, may: plugin.may, enabled: true, source, address: null, size, data });
  return plugin.id;
}
/** Take a plugin in that the "user" agreed to, and have it in the window. */
async function install(data) { const id = put(data); await mine.load(); live.sync(); return live.liveAs(id); }
async function uninstall(id) { await mine.remove(id); live.sync(); }

const until = async (what, why) => { for (let i = 0; i < 400; i++) { const v = what(); if (v) return v; await new Promise((r) => setTimeout(r, 20)); } assert.fail(`waited for ${why}`); };
const menu = (label, mode) => shell.entries('menu', mode).concat(shell.entries('menu', 'board')).find((m) => m.label === label);
const command = (title) => shell.entries('commands', store.state.mode).find((c) => c.title === title);
const open = (name) => store.openProject(JSON.parse(readFileSync(new URL(`../examples/${name}.electura`, import.meta.url), 'utf8')));
const project = () => JSON.stringify(store.state.project);
/** Bring the panel of a plugin to the front, as a click on its tab does. */
const look = (title, mode) => shell.showPanel(shell.entries('panels', mode).find((x) => x.title === title).id);
const shown = () => page.body.textContent;

test('start', { skip }, async () => {
  ({ page } = await startApp());
  window.__TAURI__.core.invoke = invoke;
  shell = await import('../src/shell.js');
  store = await import('../src/store.js');
  core = await import('../src/core.js');
  live = await import('../src/features/plugins/live.js');
  checks = await import('../src/features/plugins/checks.js');
  mine = await import('../src/features/plugins/store.js');
  plugins = await import('../src/features/plugins/index.js');
  await plugins.ready;
  live.useRunner((o) => createRunner({ ...o, makeWorker: nodeWorker, core: coreBytes(), time: { start: 60_000, change: 20_000, user: 20_000 } }));
  assert.ok(menu('Plugins…', 'schematic'));
});

test('an example is installed from the dialog, and its export is in the File menu', { skip }, async () => {
  open('blinky');
  shell.openDialog('plugins');
  await until(() => shown().includes('Parts list as Markdown'), 'the examples');
  const button = () => page.body.querySelectorAll('.plugin-row').find((r) => r.textContent.includes('Parts list as Markdown'))?.querySelectorAll('button').find((b) => b.textContent === 'Install…');
  (await until(button, 'its button')).click();
  await until(() => shelf.has('parts-list-markdown') && menu('Parts list as Markdown… (plugin)', 'schematic'), 'the menu entry');
  menu('Parts list as Markdown… (plugin)', 'schematic').action();
  await until(() => saved, 'the file');
  assert.equal(saved.id, 'parts-list-markdown');
  assert.match(saved.name, /\.md$/);
  assert.match(saved.text, /NE555/);
  await until(() => shown().includes('May: reads the design · opens and saves files you pick'), 'what it may do');
});

test('what a check finds is listed, and follows the design', { skip }, async () => {
  const p = await install(example('parts-check'));
  await checks.runChecks();
  const mine = () => checks.results().find((r) => r.p === p);
  const before = (await until(mine, 'the check')).findings;
  assert.ok(before.length && before.every((f) => f.message));
  const { text, badge } = checks.status();
  assert.ok(badge && text);
  assert.ok(shell.entries('panels', 'schematic').some((x) => x.id === 'plugin-findings'));
  const { part } = before.find((f) => f.part);
  store.mutate((p) => { p.sheets.flatMap((x) => x.parts).find((x) => x.ref === part || x.refs?.['/'] === part).dnp = true; });
  await checks.runChecks();
  await until(() => !mine().findings.some((f) => f.part === part), 'the part that is not fitted to be left out');
  store.undo();
  await uninstall('parts-check');
  assert.ok(!mine());
});

test('a generator proposes, the user accepts, and one undo takes it back', { skip }, async () => {
  open('configurations');
  store.setMode('board');
  const p = await install(example('ring'));
  look('Ring', 'board');
  const panel = () => page.body.querySelectorAll('.plugin-panel').find((x) => x.textContent.includes('Place'));
  const el = await until(panel, 'the panel');
  const refs = store.state.project.board.components.slice(0, 3).map((c) => c.ref);
  const field = await until(() => el.querySelectorAll('input').find((i) => i.getAttribute('aria-label') === 'Components'), 'its field');
  field.value = refs.join(' ');
  field.dispatch('change');
  const press = () => el.querySelectorAll('button').find((b) => b.textContent === 'Propose places for 3');
  (await until(press, 'the button that counts them')).click();
  const before = project();
  const accept = await until(() => page.body.querySelectorAll('button').find((b) => /^Accept all/.test(b.textContent)), 'the proposal');
  assert.equal(project(), before, 'nothing changes before the user says so');
  assert.match(shown(), /From the plugin “Ring”/);
  accept.click();
  await until(() => project() !== before, 'the change');
  store.undo();
  assert.equal(project(), before, 'one step back');
  // Switched off: panel, commands and worker are gone; on again they are back.
  const panels = () => shell.entries('panels', 'board').some((x) => x.title === 'Ring' && x.when());
  assert.ok(panels() && p.runner.alive);
  await mine.setEnabled('ring', false); live.sync();
  assert.ok(!panels() && !p.runner.alive);
  await mine.setEnabled('ring', true); live.sync();
  assert.ok(panels());
  await uninstall('ring');
  assert.ok(!panels());
});

test('a request goes through the shell, and its answer back to the plugin', { skip }, async () => {
  const may = { network: ['example.com'] };
  const next = { next: { fetch: { url: 'https://example.com/x' } }, keep: 7 };
  await install(makePlugin({ id: 'net', answer: next, may, more: { commands: [{ id: 'go', title: 'Ask the service' }] } }));
  open('blinky');
  asked.length = 0;
  fetched = { status: 200, body: '{}' };
  command('Test: Ask the service').run();
  // This one never has enough; the chain of steps ends.
  const p = live.liveAs('net');
  await until(() => p.trouble, 'the end of it');
  assert.match(p.trouble, /more than 50/);
  const calls = asked.filter(([c]) => c === 'plugin_fetch');
  assert.ok(calls.length === 50 && calls.every(([, a]) => a.id === 'net' && a.request.url === 'https://example.com/x'));
  await uninstall('net');
});

test('a plugin that crashes is set aside, and the design stays', { skip }, async () => {
  const p = await install(makePlugin({ id: 'bad', body: DOES.crash, may: { read: true }, more: { checks: [{ id: 'one', title: 'One' }] } }));
  const before = project();
  await checks.runChecks();
  await until(() => p.trouble, 'the crash');
  assert.match(checks.status().text, /1 plugin stopped/);
  assert.match(shown(), /was stopped: it crashed/);
  const times = asked.filter(([c]) => c === 'plugin_code').length;
  await checks.runChecks();
  assert.equal(asked.filter(([c]) => c === 'plugin_code').length, times, 'and is not started again by itself');
  assert.equal(project(), before);
  await uninstall('bad');
  assert.ok(!/plugin stopped/.test(checks.status().text));
});

test('what a plugin shows is text, whatever is in it', { skip }, async () => {
  const evil = '<img src=x onerror=alert(1)>';
  const view = [{ kind: 'heading', text: evil }, { kind: 'text', text: evil }, { kind: 'table', columns: [evil], rows: [[evil]] }, { kind: 'button', id: 'b', label: evil }];
  await install(makePlugin({ id: 'text', answer: { view }, more: { commands: [], panels: [{ id: 'text', title: 'Text' }] } }));
  look('Text', store.state.mode);
  const body = await until(() => page.body.querySelectorAll('.plugin-view').find((x) => x.textContent.includes('onerror')), 'the panel');
  assert.equal(body.querySelectorAll('img').length, 0);
  assert.equal(body.textContent.split(evil).length - 1, 5, 'five times as it was written');
  await uninstall('text');
});

test('a panel that is drawn anew leaves the field that is being typed in, and the button under the mouse', { skip }, async () => {
  const { createView } = await import('../src/features/plugins/view.js');
  const pressed = [];
  const v = createView(() => {}, (id) => pressed.push(id));
  page.body.append(v.el);
  const view = (a, b, label) => [{ kind: 'line', id: 'a', label: 'A', value: a }, { kind: 'number', id: 'b', label: 'B', value: b }, { kind: 'button', id: 'go', label }];
  v.show(view('x', 1, 'For 1'));
  const [a, b] = v.el.querySelectorAll('input'), [button] = v.el.querySelectorAll('button');
  document.activeElement = b;
  b.value = '12';
  v.show(view('y', 2, 'For 2'));
  const now = v.el.querySelectorAll('input');
  assert.ok(now[1] === b && b.value === '12', 'the field in hand');
  assert.ok(now[0] !== a && now[0].value === 'y', 'the other one is new');
  assert.ok(v.el.querySelectorAll('button')[0] === button && button.textContent === 'For 2');
  button.click();
  assert.deepEqual(pressed, ['go']);
  document.activeElement = page.body;
  v.el.dispatch('focusout');
  await until(() => v.el.querySelectorAll('input')[1].value === '2', 'the field to follow once it is left');
  v.el.remove();
});

test('a key that is taken stays with who had it, and a free one comes back', { skip }, async () => {
  const taken = 'Ctrl+Shift+S';
  assert.ok(shell.entries('menu', 'schematic').some((m) => m.key === taken));
  const more = { commands: [{ id: 'first', title: 'A', key: taken }, { id: 'second', title: 'B', key: 'Ctrl+Alt+Shift+9' }] };
  const p = await install(makePlugin({ id: 'keys', more }));
  assert.ok(p.notes.length === 1 && p.notes[0].includes(taken));
  const b = command('Test: B');
  assert.equal(b.key, 'Ctrl+Alt+Shift+9');
  await uninstall('keys');
  assert.equal(b.key, undefined);
});

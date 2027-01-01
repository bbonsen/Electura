// Work that is not saved is only thrown away when the user says so, in the desktop app too.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { installPage } from './dom.mjs';

installPage();
globalThis.ResizeObserver = class { observe() {} };
// The desktop app: questions and files go to the shell, and the dialog plugin has replaced
// window.confirm by a function that returns a promise.
let answer = false;
let asked = [];
const files = { open_text_file: null, open_text_files: [] };
let leave = null;
let question;
const invoke = async (cmd, args) => {
  asked.push(cmd);
  if (cmd === 'ready_to_leave') question = args.question;
  return cmd === 'confirm' ? (assert.ok(args.message), answer) : files[cmd];
};
window.__TAURI__ = { core: { invoke }, event: { listen: (name, fn) => { if (name === 'leave') leave = fn; } } };
window.confirm = async () => { asked.push('window.confirm'); return false; };

/** The browser's store; with `full` nothing more fits in it. */
let full = false;
const own = { getItem(k) { return this[k] ?? null; }, setItem(k, v) { if (full) throw new Error('full'); this[k] = String(v); }, removeItem(k) { delete this[k]; } };
const empty = () => Object.create(Object.fromEntries(Object.entries(own)));
let stored = empty();
Object.defineProperty(globalThis, 'localStorage', { configurable: true, get: () => stored });
const platform = await import('../src/platform.js');
const { createFrame } = await import('../src/libedit/frame.js');
const { initFiles, restoreLast } = await import('../src/files.js');
const shell = await import('../src/shell.js');
const { state, setProject, openProject, blankProject, mutate, undo, canUndo, tabs, currentTab, showTab, closeTab, setMode, select } = await import('../src/store.js');
globalThis.fetch = async () => ({ ok: true, json: async () => blankProject('Example') });
initFiles();

const work = (dirty) => {
  while (tabs().length > 1) closeTab(tabs()[0]);
  setProject(blankProject('My work'));
  mutate((p) => p.sheets[0].texts.push({ id: 't1', x: 0, y: 0, text: 'mine' }));
  state.dirty = dirty;
  asked = [];
};
const choose = (label) => shell.run(shell.paletteEntries().find((x) => x.title.includes(label)).run);
const names = () => tabs().map((t) => t.project.name);

test('what is opened gets a tab of its own, and asks nothing', async () => {
  for (const [label, name] of [['New project', 'Untitled'], ['Open the example', 'Example']]) {
    work(true);
    await choose(label);
    assert.deepEqual([names(), state.project.name, state.dirty, asked], [['My work', name], name, false, []], label);
    showTab(tabs()[0]);
    assert.deepEqual([state.project.name, state.dirty, canUndo()], ['My work', true, true]);
  }
});

test('an empty project that nobody touched makes room', async () => {
  work(true);
  await choose('New project');
  await choose('Open the example');
  assert.deepEqual(names(), ['My work', 'Example']);
  files.open_text_file = { name: 'a.electura', path: '/a.electura', text: '{"format":"electura-project","sheets":[null]}' };
  const was = [...tabs()];
  const { error } = console;
  console.error = () => {};
  await choose('Open…');
  console.error = error;
  assert.deepEqual([...tabs()], was, 'a file that cannot be read changes nothing');
});

test('every project keeps its own undo, view and selection', () => {
  work(false);
  const first = currentTab();
  select(['t1']);
  setMode('board');
  state.view.k = 7;
  const second = openProject(blankProject('Other'));
  assert.deepEqual([state.mode, state.view.k, state.selection.size, canUndo()], ['schematic', 2, 0, false]);
  mutate((p) => { p.name = 'Renamed'; });
  showTab(first);
  assert.deepEqual([state.project.name, state.mode, state.view.k, [...state.selection]], ['My work', 'board', 7, ['t1']]);
  undo();
  assert.equal(state.project.sheets[0].texts.length, 0);
  showTab(second);
  assert.equal(state.project.name, 'Renamed', 'undo in one does nothing to the other');
  undo();
  assert.equal(state.project.name, 'Other');
});

test('closing asks when there is something to lose', async () => {
  work(true);
  answer = false;
  await choose('Close project');
  assert.deepEqual([names(), asked], [['My work'], ['confirm']]);
  answer = true;
  await choose('Close project');
  assert.deepEqual(names(), ['Untitled'], 'there is always a project');
  work(false);
  await choose('Close project');
  assert.deepEqual([names(), asked], [['Untitled'], []]);
});

test('a file that is open comes to the front', async () => {
  work(true);
  files.open_text_file = { name: 'a.electura', path: '/a.electura', text: JSON.stringify(blankProject('A')) };
  await choose('Open…');
  mutate((p) => { p.name = 'A, changed'; });
  showTab(tabs()[0]);
  await choose('Open…');
  assert.deepEqual([names(), state.project.name, state.dirty], [['My work', 'A, changed'], 'A, changed', true]);
});

test('what is saved is the project the saving began with', async () => {
  work(true);
  const first = currentTab();
  let chosen;
  files.save_text_file = new Promise((done) => { chosen = done; });
  const saving = choose('Save as…');
  const second = openProject(blankProject('Other'), { dirty: true });
  chosen('/work/mine.electura');
  await saving;
  assert.deepEqual([first.file, first.dirty], [{ name: 'mine.electura', path: '/work/mine.electura' }, false]);
  assert.deepEqual([second.file, second.dirty], [null, true]);
  // And what was changed while the dialog was open is not saved.
  showTab(first);
  files.save_text_file = new Promise((done) => { chosen = done; });
  const again = choose('Save as…');
  mutate((p) => { p.name = 'Later'; });
  chosen('/work/mine.electura');
  await again;
  assert.equal(first.dirty, true);
});

test('there is one question at a time', async () => {
  asked = [];
  answer = true;
  assert.deepEqual(await Promise.all([platform.confirm('One?'), platform.confirm('Two?')]), [true, false]);
  assert.deepEqual(asked, ['confirm']);
  assert.equal(await platform.confirm('Three?'), true, 'and after the answer the next one is asked');
});

test('closing the app keeps every project', async () => {
  work(true);
  stored = empty();
  openProject(blankProject('Second'), { file: { name: 's.electura', path: '/s.electura' } });
  showTab(tabs()[0]);
  await leave();
  assert.equal(question, null, 'the projects come back next time, so nothing is asked');
  const ids = tabs().map((t) => t.id);
  const kept = ids.map((id) => JSON.parse(stored[`electura.tab.${id}`]));
  assert.deepEqual(kept.map((k) => [k.project.name, k.dirty, k.file?.path]), [['My work', true, undefined], ['Second', false, '/s.electura']]);
  assert.deepEqual(JSON.parse(stored['electura.tabs']), { order: ids, front: ids[0] });
  closeTab(tabs()[1]);
  assert.deepEqual(ids.map((id) => !!stored[`electura.tab.${id}`]), [true, false], 'a closed one is forgotten');
});

test('last time is put back: the projects, which was in front, and one from before there were tabs', async () => {
  stored = empty();
  const keep = (key, name, more = {}) => stored.setItem(key, JSON.stringify({ project: blankProject(name), file: null, dirty: false, ...more }));
  keep('electura.tab.a', 'A');
  keep('electura.tab.b', 'B', { dirty: true, file: { name: 'b.electura', path: '/b' } });
  keep('electura.tab.c', 'C, of another window');
  stored.setItem('electura.tab.bad', '{');
  keep('electura.autosave', 'Old');
  stored.setItem('electura.tabs', JSON.stringify({ order: ['b', 'a', 'bad', 'gone'], front: 'a' }));
  while (tabs().length > 1) closeTab(tabs()[0]);
  setProject(blankProject());
  restoreLast();
  assert.deepEqual(names().slice(-4), ['B', 'A', 'C, of another window', 'Old']);
  assert.equal(state.project.name, 'A');
  const b = tabs().find((t) => t.project.name === 'B');
  assert.deepEqual([b.dirty, b.file.path], [true, '/b']);
  // The old one goes only when it is kept the new way; what cannot be read stays as it is.
  assert.ok(stored['electura.autosave']);
  await leave();
  const old = tabs().find((t) => t.project.name === 'Old');
  assert.equal(JSON.parse(stored[`electura.tab.${old.id}`]).project.name, 'Old');
  assert.deepEqual([stored['electura.autosave'], stored['electura.tab.bad']], [undefined, '{']);
});

test('without room to keep them, leaving asks and names what would be lost', async () => {
  work(true);
  full = true;
  openProject(blankProject('Second'), { dirty: true });
  openProject(blankProject('Saved'));
  await leave();
  assert.match(question, /^“My work” and “Second” have changes that are not saved to a file/);
  full = false;
  await leave();
  assert.equal(question, null);
});

test('a library editor asks once, and when the app closes too', async () => {
  const adapter = { keys: () => [], emptyBox: [0, 0, 1, 1], fitZoom: 1, box: () => null, draw() {}, snap: () => 0 };
  const frame = createFrame({ adapter, tools: [], hints: {}, grid: 1, grids: [[1, 'Grid']], drawLeft() {}, drawRight() {}, save() {} });
  frame.dialog.open = true;
  frame.surface.doc = { name: 'Relay' };
  frame.surface.saved = JSON.stringify({ name: 'Relay' });
  await leave();
  assert.equal(question, null, 'nothing drawn yet');
  frame.surface.doc.pads = [1];
  await leave();
  assert.match(question, /Relay is not saved/);
  asked = [];
  answer = false;
  await Promise.all([frame.close(), frame.close()]);
  assert.deepEqual([frame.dialog.open, asked], [true, ['confirm']]);
  answer = true;
  await frame.close();
  assert.equal(frame.dialog.open, false);
  await leave();
  assert.equal(question, null, 'a closed editor has nothing to lose');
});

test('a browser asks with its own dialog', async () => {
  delete window.__TAURI__;
  const { confirm } = await import('../src/platform.js?browser');
  for (const yes of [true, false]) {
    window.confirm = () => yes;
    assert.equal(await confirm('Sure?'), yes);
  }
});

test('nothing in the interface asks past platform.js', () => {
  const root = new URL('../src/', import.meta.url);
  for (const file of readdirSync(root, { recursive: true }).filter((f) => f.endsWith('.js'))) {
    const code = readFileSync(new URL(file.replaceAll('\\', '/'), root), 'utf8').replace(/\/\*[\s\S]*?\*\/|\/\/.*$/gm, '');
    if (file !== 'platform.js') assert.doesNotMatch(code, /window\.(confirm|alert|prompt)\b/, file);
    for (const [call] of code.matchAll(/^.*\b(?:confirm|confirmDiscard)\(.*$/gm)) assert.match(call, /await |return |function /, `${file}: ${call.trim()}`);
  }
});

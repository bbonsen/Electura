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

let stored = {};
Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: { getItem: (k) => stored[k] ?? null, setItem: (k, v) => { if (!stored) throw new Error('full'); stored[k] = v; } } });
const platform = await import('../src/platform.js');
const { createFrame } = await import('../src/libedit/frame.js');
const { initFiles } = await import('../src/files.js');
const shell = await import('../src/shell.js');
const { state, setProject, blankProject } = await import('../src/store.js');
globalThis.fetch = async () => ({ ok: true, json: async () => blankProject('Example') });
initFiles({ saved() {} });

const work = (dirty) => { setProject(blankProject('My work')); state.dirty = dirty; asked = []; };
const choose = (label) => shell.run(shell.paletteEntries().find((x) => x.title.includes(label)).run);
const LOSES_WORK = [['New project', 'Untitled'], ['Open the example', 'Example']];

test('Cancel keeps the work, OK goes on', async () => {
  for (const [label, name] of LOSES_WORK) {
    work(true);
    answer = false;
    await choose(label);
    assert.deepEqual([state.project.name, state.dirty, asked], ['My work', true, ['confirm']], label);
    answer = true;
    await choose(label);
    assert.equal(state.project.name, name, label);
  }
});

test('after Cancel no file is asked for', async () => {
  for (const label of ['Open…', 'KiCad schematic…']) {
    work(true);
    answer = false;
    await choose(label);
    assert.deepEqual(asked, ['confirm'], label);
    answer = true;
    await choose(label);
    assert.equal(asked.length, 3, label);
    assert.equal(state.project.name, 'My work', 'no file was picked');
  }
});

test('without unsaved work there is no question', async () => {
  work(false);
  await choose('New project');
  assert.deepEqual([state.project.name, asked], ['Untitled', []]);
});

test('there is one question at a time', async () => {
  asked = [];
  answer = true;
  assert.deepEqual(await Promise.all([platform.confirm('One?'), platform.confirm('Two?')]), [true, false]);
  assert.deepEqual(asked, ['confirm']);
  assert.equal(await platform.confirm('Three?'), true, 'and after the answer the next one is asked');
});

test('closing the app keeps an edit of a moment ago', async () => {
  work(true);
  stored = {};
  await leave();
  assert.equal(question, null, 'the project comes back next time, so nothing is asked');
  const kept = JSON.parse(stored['electura.autosave']);
  assert.deepEqual([kept.project.name, kept.dirty], ['My work', true]);
  stored = null;
  await leave();
  assert.match(question, /not saved to a file/, 'no room to keep it');
  stored = {};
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

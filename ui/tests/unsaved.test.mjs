// Work that is not saved is only thrown away when the user says so, in the desktop app too.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { installPage } from './dom.mjs';

installPage();
// The desktop app: questions and files go to the shell, and the dialog plugin has replaced
// window.confirm by a function that returns a promise.
let answer = false;
let asked = [];
const files = { open_text_file: null, open_text_files: [] };
window.__TAURI__ = { core: { invoke: async (cmd, args) => { asked.push(cmd); return cmd === 'confirm' ? (assert.ok(args.message), answer) : files[cmd]; } } };
window.confirm = async () => { asked.push('window.confirm'); return false; };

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

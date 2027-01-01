// Designs of other programs through the File menu, with the real core: Eagle and Altium.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

installPage();
for (const id of ['board-banner', 'banner', 'mode-switch', 'toast']) {
  const el = document.createElement('div');
  el.id = id;
  document.body.append(el);
}
globalThis.getComputedStyle = () => ({ getPropertyValue: () => '#888' });
/** The browser's storage, as far as the library needs it. */
const stored = new Map();
const later = (r, result) => { r.result = result; queueMicrotask(() => r.onsuccess?.()); return r; };
globalThis.indexedDB = {
  open: () => later({}, {
    transaction() {
      const tx = { objectStore: () => ({
        getAll: () => later({}, [...stored.values()]),
        put: (v) => { stored.set(v.name, structuredClone(v)); },
        delete: (k) => { stored.delete(k); },
      }) };
      queueMicrotask(() => tx.oncomplete?.());
      return tx;
    },
  }),
};
let answer = true;
const asked = [];
window.confirm = (q) => { asked.push(q); return answer; };

const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const { state, setProject, undo, tabs, currentTab } = await import('../src/store.js');
if (!skip) await loadCore();
const lib = await import('../src/library.js');
await import('../src/features/formats/index.js');
await shell.stylesLoaded();
shell.start();

const $ = (id) => document.getElementById(id);
const wait = () => new Promise((r) => setTimeout(r, 20));
const fixture = (name) => readFileSync(new URL('../../crates/electura-eagle/tests/fixtures/' + name, import.meta.url), 'utf8');
const example = () => JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url), 'utf8'));
const nets = (project) => call('netlist', { project }).nets.map((n) => n.nodes.map((x) => `${x.ref}.${x.pin}`).sort().join(' ')).filter((n) => n.includes(' ')).sort();

/** Choose a menu entry; `files`, as name -> text or bytes, are what the user picks and `saved` what was downloaded. */
async function choose(label, files = {}) {
  const make = document.createElement, saved = {}, blobs = URL.createObjectURL;
  let last;
  URL.createObjectURL = (blob) => { last = blob; return 'blob:'; };
  URL.revokeObjectURL = () => {};
  document.createElement = (tag) => {
    const el = make(tag);
    if (tag === 'input') el.click = () => {
      el.files = Object.entries(files).map(([name, text]) => ({ name, size: text.length, text: async () => text, arrayBuffer: async () => text.buffer }));
      el.onchange?.();
    };
    if (tag === 'a') el.click = () => { saved[el.download] = last; };
    return el;
  };
  try {
    shell.menuItems('file').find((x) => x.label?.startsWith(label)).action();
    await wait();
  } finally {
    document.createElement = make;
    URL.createObjectURL = blobs;
  }
  for (const [name, blob] of Object.entries(saved)) saved[name] = blob.type === 'text/plain' ? await blob.text() : new Uint8Array(await blob.arrayBuffer());
  return saved;
}

test('a schematic and its board open as one project, with what was not carried over', { skip }, async () => {
  setProject(example());
  await choose('Eagle schematic and board…', { 'module.sch': fixture('module.sch'), 'module.brd': fixture('module.brd') });
  assert.equal(state.project.name, 'module');
  assert.equal(state.mode, 'schematic');
  assert.ok(state.dirty, 'it is not in a file of ours yet');
  assert.equal(state.project.board.components.filter((c) => !c.free).length, 8);
  assert.ok($('formats').open);
  assert.match($('formats').textContent, /Eagle design opened.*module: 2 sheets, a board with \d+ components\..*Not carried over: 1 × lines and shapes/);
  assert.ok(state.project.board.tracks.some((t) => t.arcs?.length), 'curved tracks are arcs');
  $('formats').close();
});

test('a design opens beside the project that is open', { skip }, async () => {
  setProject(example());
  state.dirty = true;
  const mine = currentTab(), asks = asked.length;
  await choose('Eagle schematic and board…', { 'module.sch': fixture('module.sch') });
  assert.deepEqual([state.project.name, state.dirty, asked.length], ['module', true, asks]);
  assert.deepEqual([mine.project.name, mine.dirty, tabs().includes(mine)], [example().name, true, true]);
  $('formats').close();
});

test('a design goes to Eagle and comes back the same', { skip }, async () => {
  setProject(call('board.sync', { project: example() }).project);
  const before = nets(state.project);
  const files = await choose('Eagle schematic and board (.sch');
  $('formats').close();
  assert.deepEqual(Object.keys(files).map((n) => n.split('.').pop()), ['sch', 'brd']);
  const placed = state.project.board.components.map((c) => [c.ref, c.x, c.y, c.rot]).sort();
  await choose('Eagle schematic and board…', files);
  assert.deepEqual(nets(state.project), before);
  assert.deepEqual(state.project.board.components.map((c) => [c.ref, c.x, c.y, c.rot]).sort(), placed);
});

test('a board takes the place of the one in the project, as one step', { skip }, async () => {
  setProject(call('import.eagleProject', { files: { 'module.sch': fixture('module.sch') } }).project);
  assert.ok(!state.project.board);
  await choose('Eagle board', { 'module.brd': fixture('module.brd') });
  assert.equal(state.mode, 'board');
  assert.ok(state.project.board.tracks.length);
  $('formats').close();
  undo();
  assert.ok(!state.project.board);
});

test('libraries go in and out', { skip }, async () => {
  await choose('Eagle library…', { 'test.lbr': fixture('test.lbr') });
  $('formats').close();
  assert.ok(lib.findFootprint('eagle:test:SO8'));
  const found = lib.search('DUALD')[0];
  assert.equal((found.sym || found).props.footprint, 'eagle:test:SO8');
  setProject(call('board.sync', { project: example() }).project);
  const saved = await choose('Eagle library of this project');
  const [[name, text]] = Object.entries(saved);
  assert.match(name, /\.lbr$/);
  assert.ok(call('import.eagleLibrary', { text, name: 'x' }).footprints.some((f) => f.name === 'R_0603_1608Metric'));
});

test('an old file is refused with the way out', { skip }, async () => {
  setProject(example());
  await choose('Eagle schematic and board…', { 'old.sch': '\u0010\u0000\ufffd' });
  assert.equal(state.project.name, example().name, 'the project stays');
  assert.throws(() => call('import.eagleProject', { files: { 'old.sch': '\u0010\u0000\ufffd' } }), /binary format of Eagle 5/);
});

test('a design goes to Altium and comes back the same', { skip }, async () => {
  setProject(call('board.sync', { project: example() }).project);
  const before = nets(state.project);
  const files = await choose('Altium project (.PrjPcb');
  assert.match($('formats').textContent, /Exported for Altium.*Keep them in one folder.*nobody has opened them in Altium Designer yet/);
  $('formats').close();
  assert.deepEqual(Object.keys(files).map((n) => n.split('.').pop()), ['PrjPcb', ...state.project.sheets.map(() => 'SchDoc'), 'PcbDoc']);
  // What Altium's files begin with, in bytes: they did not go through text.
  const sheet = files[Object.keys(files).find((n) => n.endsWith('.SchDoc'))];
  assert.deepEqual([...sheet.slice(0, 4)], [0xd0, 0xcf, 0x11, 0xe0]);
  const placed = state.project.board.components.map((c) => [c.ref, c.side || 'top', Math.round(c.rot || 0)]).sort();
  await choose('Altium schematic and board…', files);
  if ($('formats').open) $('formats').close();
  assert.deepEqual(nets(state.project), before);
  assert.deepEqual(state.project.board.components.map((c) => [c.ref, c.side || 'top', Math.round(c.rot || 0)]).sort(), placed);
  assert.ok(state.dirty);
});

test('what is no Altium file is refused, and there is no entry to replace a board by one', { skip }, async () => {
  setProject(example());
  await choose('Altium schematic and board…', { 'a.SchDoc': new Uint8Array([1, 2, 3]) });
  assert.equal(state.project.name, example().name, 'the project stays');
  const labels = shell.menuItems('file').map((x) => x.label).filter((l) => l?.startsWith('Altium'));
  assert.deepEqual(labels, ['Altium schematic and board…', 'Altium library…', 'Altium project (.PrjPcb, .SchDoc, .PcbDoc)']);
});

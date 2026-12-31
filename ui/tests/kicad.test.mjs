// KiCad projects, rules and footprint folders, and taking things out of the library, with the real core.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

installPage();
for (const id of ['board-banner', 'banner', 'mode-switch']) {
  const el = document.createElement('div');
  el.id = id;
  document.body.append(el);
}
globalThis.getComputedStyle = () => ({ getPropertyValue: () => '#888' });

/** The browser's storage as far as the library needs it: what `stored` holds outlives the page. */
const stored = new Map();
const later = (r, result) => { r.result = result; queueMicrotask(() => r.onsuccess?.()); return r; };
globalThis.indexedDB = {
  open: () => later({}, {
    transaction() {
      const tx = { objectStore: () => ({
        getAll: () => later({}, structuredClone([...stored.values()])),
        put: (v) => { stored.set(v.name, structuredClone(v)); },
        delete: (k) => { stored.delete(k); },
      }) };
      queueMicrotask(() => tx.oncomplete?.());
      return tx;
    },
  }),
};
const asked = [];
let answer = true;
window.confirm = (q) => { asked.push(q); return answer; };

const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const { state, setMode, setProject, undo } = await import('../src/store.js');
if (!skip) await loadCore();
const lib = await import('../src/library.js');
const { topSheets } = await import('../src/features/kicad/index.js');
const { initPicker, openPicker } = await import('../src/panels/picker.js');
const { initBoardPanels, openFootprintChooser } = await import('../src/board/panels.js');
initPicker(() => {}, () => {});
initBoardPanels();
await shell.stylesLoaded();
shell.start();
if (!skip) await lib.initLibrary();

const $ = (id) => document.getElementById(id);
const wait = () => new Promise((r) => setTimeout(r, 20));
const button = (el, text) => el.querySelectorAll('button').find((b) => b.textContent.startsWith(text));
const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8');
const example = () => JSON.parse(read('../examples/blinky.electura'));

/** Choose a menu entry; `files`, as name -> text, are what the user picks and `saved` what was downloaded. */
async function choose(label, files = {}) {
  const make = document.createElement, saved = {};
  const blobs = URL.createObjectURL;
  let last;
  URL.createObjectURL = (blob) => { last = blob; return 'blob:'; };
  URL.revokeObjectURL = () => {};
  document.createElement = (tag) => {
    const el = make(tag);
    if (tag === 'input') el.click = () => {
      el.files = Object.entries(files).map(([path, text]) => ({ name: path.split('/').pop(), webkitRelativePath: el.webkitdirectory ? path : '', size: text.length, text: async () => text }));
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
  for (const [name, blob] of Object.entries(saved)) saved[name] = await blob.text();
  return saved;
}

const footprint = (name) => call('export.kicadFootprint', { footprint: { id: 'user:' + name, name, pads: [{ number: '1', kind: 'smd', shape: 'rect', x: 0, y: 0, w: 1, h: 1 }] } });

test('a project goes to KiCad and comes back from its folder', { skip }, async () => {
  const { project } = call('board.sync', { project: example() });
  project.board.rules.classes = { Power: { clearance: 0.4, trackWidth: 0.8, nets: ['VCC'] } };
  setProject(project);
  const files = await choose('KiCad project (all files)');
  assert.deepEqual([...new Set(Object.keys(files).map((n) => n.split('.').pop()))].sort(), ['kicad_dru', 'kicad_pcb', 'kicad_pro', 'kicad_sch']);
  setProject(example());
  state.dirty = false;
  await choose('KiCad project (a folder)', { ...Object.fromEntries(Object.entries(files).map(([n, t]) => ['blinky/' + n, t])), 'blinky/readme.txt': 'x' });
  assert.equal(state.project.board.components.length, project.board.components.length);
  assert.equal(state.project.board.rules.classes.Power.trackWidth, 0.8);
  assert.ok(state.dirty, 'it is not in a file of ours yet');
  assert.equal(state.mode, 'schematic');
});

test('with several projects in a folder the user says which', () => {
  const files = ['a/one.kicad_pro', 'a/one.kicad_sch', 'a/two.kicad_pro', 'a/two.kicad_sch', 'a/part.kicad_sch', 'a/lone.kicad_pro'].map((name) => ({ name, text: '' }));
  assert.deepEqual(topSheets(files), ['a/one.kicad_sch', 'a/two.kicad_sch']);
});

test('net classes and rules come from a project file, as one step', { skip }, async () => {
  const { project } = call('board.sync', { project: example() });
  setProject(project);
  const before = JSON.stringify(state.project.board.rules);
  const pro = { board: { design_settings: { rules: { min_clearance: 0.11 } } }, net_settings: { classes: [{ name: 'Default', clearance: 0.21, track_width: 0.33 }, { name: 'Fast', clearance: 0.3, track_width: 0.2 }] } };
  await choose('KiCad net classes', { 'x.kicad_pro': JSON.stringify(pro) });
  assert.equal(state.project.board.rules.trackWidth, 0.33);
  assert.ok(state.project.board.rules.classes.Fast);
  assert.equal(state.project.board.components.length, project.board.components.length);
  undo();
  assert.equal(JSON.stringify(state.project.board.rules), before);
});

test('a folder of footprints becomes a library, stays, and can be deleted', { skip }, async () => {
  await choose('KiCad footprint library', { 'Parts.pretty/A.kicad_mod': footprint('A'), 'Parts.pretty/B.kicad_mod': footprint('B'), 'Parts.pretty/C.kicad_mod': '(nonsense)' });
  assert.deepEqual(lib.allFootprints().map((f) => f.id), ['kicad:Parts:A', 'kicad:Parts:B']);
  assert.ok($('kicad').open, 'what could not be read is told');
  assert.match($('kicad').textContent, /2 footprints of Parts are in your library.*C\.kicad_mod/);
  $('kicad').close();
  // Once more: what is no longer in the folder is no longer in the library.
  await choose('KiCad footprint library', { 'Parts.pretty/A.kicad_mod': footprint('A'), 'Parts.pretty/D.kicad_mod': footprint('D') });
  await lib.addFootprint({ id: 'user:mine', name: 'mine', pads: [{ number: '1', kind: 'smd', shape: 'rect', x: 0, y: 0, w: 1, h: 1 }] });
  const again = await import('../src/library.js?again');
  await again.initLibrary();
  assert.deepEqual(again.allFootprints().map((f) => [f.id, again.footprintLibrary(f.id)]).sort(), [['kicad:Parts:A', 'Parts'], ['kicad:Parts:D', 'Parts'], ['user:mine', '']]);

  setProject(call('board.sync', { project: example() }).project);
  state.analysis = call('erc', { project: state.project });
  setMode('board');
  openFootprintChooser('R1');
  const dialog = $('footprints');
  const row = (text) => dialog.querySelectorAll('.row').find((r) => r.textContent === text);
  row('My footprints').click();
  dialog.querySelectorAll('.result').find((r) => r.textContent.startsWith('mine')).click();
  await lib.addToLibrary(lib.LIB_MINE, [{ id: 'user:part', name: 'Part', prefix: 'U', pins: [], graphics: [], props: { footprint: 'user:mine' } }]);
  answer = false;
  button(dialog, 'Delete…').click();
  await wait();
  assert.ok(lib.findFootprint('user:mine'), 'not without a yes');
  assert.match(asked.at(-1), /Delete mine from your library\?.*Part in your library uses it/);
  answer = true;
  button(dialog, 'Delete…').click();
  await wait();
  assert.ok(!lib.findFootprint('user:mine') && !row('My footprints'));
  row('Parts').click();
  button(dialog, 'Delete library…').click();
  await wait();
  assert.match(asked.at(-1), /the footprint library Parts with its 2 footprints/);
  assert.deepEqual([lib.allFootprints().length, [...stored.keys()]], [0, [lib.LIB_MINE]]);
  dialog.close();
});

test('a component of one\'s own, and a whole library, can be deleted', { skip }, async () => {
  const sym = (name) => ({ id: 'user:' + name, name, prefix: 'U', pins: [], graphics: [] });
  await lib.addToLibrary(lib.LIB_MINE, [sym('Alpha'), sym('Beta')]);
  await lib.addToLibrary('Vendor', [sym('Gamma'), sym('Delta')]);
  openPicker();
  const dialog = $('picker');
  const row = (text) => dialog.querySelectorAll('.row').find((r) => r.textContent.startsWith(text));
  assert.ok(!button(dialog, 'Delete…'), 'what is built in stays');
  row(lib.LIB_MINE).click();
  dialog.querySelectorAll('.result').find((r) => r.textContent.startsWith('Alpha')).click();
  button(dialog, 'Delete…').click();
  await wait();
  assert.ok(!lib.findSymbol('user:Alpha') && lib.findSymbol('user:Beta'));
  assert.deepEqual(stored.get(lib.LIB_MINE).symbols.map((s) => s.id).filter((id) => id !== 'user:part'), ['user:Beta']);
  row('Vendor').click();
  row('Vendor').querySelector('button').click();
  await wait();
  assert.match(asked.at(-1), /Delete the library Vendor with its 2 components/);
  assert.ok(!stored.has('Vendor') && !row('Vendor') && lib.findSymbol('user:Beta'));
});

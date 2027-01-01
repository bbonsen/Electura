// KiCad's libraries in a browser: a folder is read, searched together with the built-in parts, and a
// part goes from the search to the board. The desktop side is in libraries-desktop.test.mjs.
import test from 'node:test';
import assert from 'node:assert/strict';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';
import { folder } from './kicad-fixture.mjs';

installPage();
for (const id of ['board-banner', 'banner', 'mode-switch']) { const el = document.createElement('div'); el.id = id; document.body.append(el); }
globalThis.getComputedStyle = () => ({ getPropertyValue: () => '#888' });
console.warn = () => {};

const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const { state, setProject, setMode, mutate, blankProject } = await import('../src/store.js');
if (!skip) await loadCore();
const lib = await import('../src/library.js');
const kicad = await import('../src/kicad/index.js');
const { sort } = await import('../src/kicad/reader.js');
const { initPicker, openPicker } = await import('../src/panels/picker.js');
const { initBoardPanels, openFootprintChooser } = await import('../src/board/panels.js');
const { runBoardCheck, updateFromSchematic } = await import('../src/board/board.js');
await import('../src/features/libraries/index.js');
const placed = [];
initPicker((symbol) => placed.push(symbol), () => {});
initBoardPanels();
await shell.stylesLoaded();
shell.start();
if (!skip) await lib.initLibrary();

const $ = (id) => document.getElementById(id);
const until = async (ready) => { for (let i = 0; i < 300 && !ready(); i++) await new Promise((r) => setTimeout(r, 10)); assert.ok(ready(), 'it never came'); };
const button = (el, text) => el.querySelectorAll('button').find((b) => b.textContent.startsWith(text));
const names = (q, c) => lib.search(q, c).map((s) => s.name);
const own = skip ? 0 : lib.libraryCount();

test('files of a folder are told apart by their paths', () => {
  const of = (paths) => { const r = sort(paths.map((path) => ({ path, file: { size: 1 } }))); return [[...r.symbols.keys()], [...r.footprints.keys()], [...r.models.keys()]]; };
  assert.deepEqual(of(['a/b/X.kicad_sym', 'Y.kicad_sym', 'a/Z.kicad_symdir/1.kicad_sym', 'a/Z.kicad_symdir/2.kicad_sym', 'P.pretty/f.kicad_mod', 'f.kicad_mod', 'a/M.3dshapes/f.step', 'a/M.3dshapes/f.wrl', 'a/f.step', 'a/.kicad_sym']), [['X', 'Y', 'Z'], ['P'], ['M.3dshapes/f.step']]);
  assert.equal(sort([{ path: 'X.kicad_sym', file: { size: 1e9 } }]).symbols.size, 0, 'not of any size');
});

test('without KiCad nothing changes', { skip }, async () => {
  assert.equal((await kicad.load()).entries.length, 0);
  assert.equal(lib.libraryCount(), own);
  assert.equal(await lib.fetchFootprint('Odd:Odd_2Pad'), null);
});

test('a folder is read, and searched together with the built-in parts', { skip }, async () => {
  shell.openDialog('kicad-libraries');
  const dialog = $('kicad-libraries');
  await until(() => /Choose the folder KiCad has them in/.test(dialog.textContent));
  assert.match(dialog.textContent, /only in the desktop app/);
  assert.equal(button(dialog, 'Download'), undefined);

  const steps = [];
  await kicad.useFolder(folder(), (done, all) => steps.push([done, all]));
  assert.deepEqual(steps.at(-1), [4, 4]);
  assert.deepEqual(kicad.inUse().skipped, ['Broken']);
  assert.equal(kicad.inUse().version, '9.9');
  assert.equal(lib.libraryCount(), own + 4);
  assert.deepEqual(names('frobnicator').sort(), ['ZX9000', 'ZX9001']);
  assert.deepEqual(names('ZX9001 3.3'), ['ZX9001']);
  assert.deepEqual(names('', 'kicad:Split'), ['AA']);
  const timers = lib.search('ne555');
  assert.ok(timers.length > 1 && !timers[0].outline, 'the one of the app comes first');
  assert.ok(timers.some((s) => s._lib === 'Zeta'));
  shell.openDialog('kicad-libraries');
  await until(() => /4 symbols in 2 libraries, 2 footprints in 1/.test(dialog.textContent));
  assert.match(dialog.textContent, /Could not be read: Broken/);
  dialog.close();
});

test('from the search to the board, with its footprint', { skip }, async () => {
  setProject(blankProject());
  openPicker();
  const picker = $('picker');
  const input = picker.querySelector('input');
  input.value = 'zx9001';
  input.dispatch('input');
  assert.match(picker.querySelector('.detail').textContent, /ZX9001.*2 pins.*Footprint Odd_2Pad/s);
  await until(() => lib.findSymbol('kicad:Zeta:ZX9001'));
  button(picker, 'Place').click();
  await until(() => placed.length);
  const [symbol] = placed;
  assert.deepEqual([symbol.name, symbol.pins.length, symbol.outline, symbol._lib], ['ZX9001', 2, undefined, undefined]);
  assert.equal(lib.findFootprint('Odd:Odd_2Pad').pads.length, 2, 'the footprint came along');

  mutate((p) => {
    p.symbols[symbol.id] = symbol;
    p.sheets[0].parts.push({ id: 'p1', symbol: symbol.id, x: 0, y: 0, rot: 0, unit: 1, ref: 'U1', value: 'ZX9001', props: { footprint: 'Odd:Odd_2Pad' } });
  });
  setMode('board');
  const report = updateFromSchematic({ quiet: true });
  assert.deepEqual(report.unknownFootprint, []);
  assert.equal(state.project.footprints['Odd:Odd_2Pad'].id, 'Odd:Odd_2Pad');
  assert.deepEqual(call('footprint.models', { footprint: state.project.footprints['Odd:Odd_2Pad'] }).map((m) => m.file), ['Odd.3dshapes/Odd_2Pad.step']);
});

test('a footprint a project asks for is found without anyone looking for it', { skip }, async () => {
  mutate((p) => { p.sheets[0].parts[0].props.footprint = 'Odd:Odd_Other'; });
  assert.equal(lib.findFootprint('Odd:Odd_Other'), undefined);
  runBoardCheck();
  await until(() => lib.findFootprint('Odd:Odd_Other'));
  await until(() => state.pcb.sync && !state.pcb.sync.unknownFootprint.length);
});

test('the chooser of footprints has those of KiCad, after its own', { skip }, async () => {
  state.analysis = call('erc', { project: state.project });
  openFootprintChooser('U1');
  const dialog = $('footprints');
  const input = dialog.querySelector('input');
  input.value = 'odd far';
  input.dispatch('input');
  const rows = dialog.querySelectorAll('.result');
  assert.deepEqual(rows.map((r) => r.querySelector('.title').textContent), ['Odd_2Pad']);
  rows[0].click();
  assert.match(dialog.querySelector('.detail').textContent, /Two pads, far apart/);
  button(dialog, 'Use this footprint').click();
  assert.equal(state.project.sheets[0].parts[0].props.footprint, 'Odd:Odd_2Pad');
});

test('models of the folder are there, and those that were used stay', { skip }, async () => {
  assert.equal(await kicad.modelText('Odd.3dshapes/Odd_2Pad.step'), null);
  await kicad.useFolder(folder({ 'share/3dmodels/Odd.3dshapes/Odd_2Pad.step': 'ISO-10303-21;' }));
  assert.equal(await kicad.modelText('Odd.3dshapes/Odd_2Pad.step'), 'ISO-10303-21;');
  await kicad.useFolder(folder());
  assert.equal(await kicad.modelText('Odd.3dshapes/Odd_2Pad.step'), 'ISO-10303-21;');
});

test('they can be given up again, and a folder without any is refused', { skip }, async () => {
  await assert.rejects(kicad.useFolder([Object.assign(new File(['x'], 'a.txt'), { webkitRelativePath: 'x/a.txt' })]), /no KiCad libraries/);
  assert.equal(lib.libraryCount(), own + 4, 'what was there is still there');
  await kicad.addModel('mine.step', 'ISO-10303-21;');
  await kicad.forget();
  assert.equal(lib.libraryCount(), own);
  assert.equal(await kicad.modelText('Odd.3dshapes/Odd_2Pad.step'), null);
  assert.equal(await kicad.modelText('mine.step'), 'ISO-10303-21;', 'a model of the user is no library of KiCad');
});

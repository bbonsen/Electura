// The library of a company in the whole app: taken into use, searched, placed, checked against, and brought
// in line with one step that can be undone.
import test, { after } from 'node:test';
import assert from 'node:assert/strict';
import { skip } from './wasm.mjs';
import { startApp } from './app.mjs';
import { inputOf, sharedFolder, TABLE } from './team-fixture.mjs';

const shared = sharedFolder();
after(() => { shared.remove(); setTimeout(() => process.exit(), 50); }); // timers of the app keep Node running
if (!skip) await startApp({ desktop: false });
const load = async (path) => (skip ? {} : import(path));
const shell = await load('../src/shell.js');
const { state, mutate, undo, redo, setProject, blankProject, select, setTool } = await load('../src/store.js');
const lib = await load('../src/library.js');
const model = await load('../src/features/teamlib/model.js');
const check = await load('../src/features/teamlib/check.js');
const { openPicker } = await load('../src/panels/picker.js');

const $ = (id) => document.getElementById(id);
const until = async (ready, what = 'it') => { for (let i = 0; i < 400 && !ready(); i++) await new Promise((r) => setTimeout(r, 10)); assert.ok(ready(), `${what} never came`); };
const button = (el, text) => el.querySelectorAll('button').find((b) => b.textContent.startsWith(text));
const codes = () => check.checked()?.findings.map((f) => `${f.code} ${f.refs.join(' ')}`) || [];
/** Pick the folder in the file input the app makes. */
async function pickWith(click) {
  const make = document.createElement;
  let input = null;
  document.createElement = (tag) => { const el = make.call(document, tag); if (tag === 'input') { input = el; el.click = () => { el.files = inputOf(shared.dir); void el.onchange(); }; } return el; };
  click();
  await new Promise((r) => setTimeout(r));
  document.createElement = make;
  assert.ok(input?.webkitdirectory);
}
const part = (id, ref, value, props = {}) => ({ id, symbol: 'builtin:R', x: 100, y: 100, rot: 0, mirror: false, unit: 1, ref, value, props });
const add = (...parts) => mutate((project, sheet) => { project.symbols['builtin:R'] ||= structuredClone(lib.findSymbol('builtin:R')); sheet.parts.push(...parts); });

test('without a library there is nothing of it in the window', { skip }, () => {
  assert.ok(!shell.paletteEntries().some((x) => /Refresh the library|approved part/.test(x.title)));
  assert.ok(!shell.entries('panels').find((p) => p.id === 'team').when());
});

test('a folder is taken into use, and its approved parts come first in the search', { skip }, async () => {
  const own = lib.libraryCount();
  shell.openDialog('team-library');
  const dialog = $('team-library');
  await pickWith(() => button(dialog, 'Choose the folder').click());
  await until(() => /Example Works is in use/.test(dialog.textContent), 'the library');
  assert.match(dialog.textContent, /3 approved parts, and 1 that may not be used, with 1 symbol library and 1 footprint/);
  dialog.close();
  assert.equal(lib.libraryCount(), own + 3);
  assert.equal(lib.search('10k')[0].approved.number, 'EX-1');
  assert.ok(!lib.search('ex-3').length, 'what is obsolete is not offered');
  assert.ok(!lib.search('10k', null, 300, { approved: false }).some((s) => s.approved));
  assert.deepEqual(lib.categories().filter((c) => c.team).map((c) => [c.name, c.count]), [['Chips', 2], ['Resistors', 1]]);
  assert.deepEqual(lib.search('', 'approved:Chips').map((s) => s.name), ['Ghost', 'Frobnicator']);
});

test('a part is placed with the number and fields of the library', { skip }, async () => {
  setProject(blankProject());
  openPicker();
  const picker = $('picker'), input = picker.querySelector('input');
  input.value = 'frobnicator';
  input.dispatch('input');
  await until(() => /2 pins/.test(picker.textContent), 'the drawing');
  assert.match(picker.textContent, /Part number EX-2/);
  assert.equal(button(picker, 'Edit a copy'), undefined);
  button(picker, 'Place').click();
  await until(() => state.tool === 'place', 'the part to place');
  assert.equal(state.toolOpts.symbol.id, 'team:Zeta:ZX9000');
  assert.deepEqual(state.toolOpts.props, { mpn: 'XF-9000', manufacturer: 'Example Semiconductors', partNumber: 'EX-2', footprint: 'Odd:Odd_2Pad' });
  setTool('select');
  // One whose symbol is nowhere says so and is not placed.
  openPicker();
  input.value = 'ghost';
  input.dispatch('input');
  await until(() => /Nowhere:GHOST/.test(picker.textContent), 'the reason');
  button(picker, 'Place').click();
  await new Promise((r) => setTimeout(r, 30));
  assert.equal(state.tool, 'select');
  picker.close();
});

test('parts that are not from it or have changed are found, and brought in line in one step', { skip }, async () => {
  setProject(blankProject());
  const good = { partNumber: 'EX-1', footprint: 'R_0603_1608Metric', mpn: 'XR-10K', manufacturer: 'Example Passives', Tolerance: '1 %' };
  add(part('p1', 'R1', '10k', good), part('p2', 'R2', '47k'), part('p3', 'R3', '10k', { mpn: 'XR-10K' }), part('p4', 'R4', '1k', { partNumber: 'EX-3' }));
  await until(() => check.checked()?.parts === 4, 'the check');
  assert.deepEqual(codes(), ['not-in-library R2', 'not-approved R4', 'without-number R3']);
  const list = $('issues-list');
  shell.showPanel('team');
  assert.match(list.textContent, /R4 is EX-3, which the library calls "obsolete"/);

  // A colleague changes the library.
  shared.write('parts.csv', TABLE.replace('0603_1608Metric,10k', '0603_1608Metric,11k'));
  await pickWith(() => button(list, 'Refresh').click());
  await until(() => codes().includes('differs R1'), 'the change');
  assert.match(list.textContent, /R1 differs from EX-1: value is 10k here and 11k there/);
  const value = (i) => state.project.sheets[0].parts[i].value;

  const before = JSON.stringify(state.project);
  button(list, 'Bring all in line').click();
  await until(() => $('proposal')?.textContent.includes('from the library'), 'the proposal');
  assert.equal(value(0), '10k', 'nothing before it is accepted');
  button($('proposal'), 'Accept all').click();
  assert.deepEqual([value(0), value(2), state.project.sheets[0].parts[2].props.partNumber], ['11k', '11k', 'EX-1']);
  await until(() => codes().length === 2, 'the check after it');
  undo();
  assert.equal(JSON.stringify(state.project), before);
  redo();
  assert.equal(value(0), '11k');
});

test('a person chooses an approved part for one that is not from the library', { skip }, async () => {
  await until(() => codes().includes('not-in-library R2'), 'the check');
  select(['p2']);
  shell.paletteEntries().find((x) => x.title === 'Choose an approved part for the selection').run();
  const dialog = $('team-part'), input = dialog.querySelector('input');
  input.value = 'ex-1';
  input.dispatch('input');
  assert.equal(dialog.querySelectorAll('.result').length, 1);
  dialog.querySelector('.result').click();
  await until(() => $('proposal')?.textContent.includes('R2 becomes EX-1'), 'the proposal');
  button($('proposal'), 'Accept all').click();
  assert.equal(state.project.sheets[0].parts[1].props.Tolerance, '1 %');
  undo();
  assert.equal(state.project.sheets[0].parts[1].props?.partNumber, undefined);
});

test('after stopping, nothing of it is left', { skip }, async () => {
  await model.forget();
  await until(() => check.checked() === null, 'the end');
  assert.equal(lib.search('ex-1').some((s) => s.approved), false);
  assert.equal(lib.findFootprint('Odd:Odd_2Pad'), undefined);
});

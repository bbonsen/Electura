// Board configurations: the picker, the table and what sheets and board show, with the real core.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

installPage();
globalThis.requestAnimationFrame = (fn) => setTimeout(fn, 1);
globalThis.cancelAnimationFrame = (id) => clearTimeout(id);
globalThis.getComputedStyle = () => ({ getPropertyValue: () => '#888' });
const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const store = await import('../src/store.js');
const { state, setProject, setMode, undo, redo, emit, serialize, showConfiguration, wholeProject, configuration } = store;
if (!skip) await loadCore();
const { overview, addConfiguration } = await import('../src/features/configurations/index.js');
const { useOf, fitComponents, leaveOut } = await import('../src/panels/fit.js');
const M = await import('../src/board/model.js');
const { showProposal, initProposals } = await import('../src/proposal/index.js');
initProposals();
await shell.stylesLoaded();
shell.start();

const wait = () => new Promise((r) => setTimeout(r, 25));
const example = (name = 'configurations') => JSON.parse(readFileSync(new URL(`../examples/${name}.electura`, import.meta.url)));
const analyse = () => { state.analysis = call('erc', { project: state.project, config: state.config }); emit('analysis'); };
async function open(project = example()) {
  document.getElementById('configurations').close?.();
  setProject(project);
  setMode('schematic');
  analyse();
  await wait();
}
const dialog = () => document.getElementById('configurations');
const table = async () => { shell.menuItems('tools').find((x) => x.label === 'Board configurations…').action(); await wait(); };
const by = (root, tag, label) => root.querySelectorAll(tag).find((x) => x.getAttribute('aria-label') === label);
const press = async (text) => { dialog().querySelectorAll('button').find((b) => b.textContent.startsWith(text)).dispatch('click'); await wait(); };
const cell = async (label) => { dialog().querySelectorAll('button').find((b) => b.getAttribute('aria-label')?.startsWith(label)).dispatch('click'); await wait(); };
const copper = (p) => JSON.stringify([p.board.tracks, p.board.vias, p.board.zones, p.board.components]);

test('the example: two sizes, three products, each layout clean', { skip }, () => {
  const p = example();
  const view = call('config.overview', { project: p });
  assert.equal(view.configurations.length, 3);
  assert.notDeepEqual(view.layouts[0].size, view.layouts[1].size);
  assert.deepEqual(view.configurations.map((c) => c.notFitted), [0, 0, 4]);
  assert.equal(view.configurations[1].layout, view.configurations[2].layout);
  for (const c of view.configurations) {
    const drc = call('board.drc', { project: p, config: c.id });
    assert.deepEqual([drc.issues.filter((i) => i.severity !== 'info'), drc.ratsnest.unrouted], [[], 0], c.name);
  }
  const lists = view.configurations.map((c) => call('export.bomCsv', { project: p, config: c.id, style: 'generic' }));
  assert.equal(lists[0], lists[1]);
  assert.notEqual(lists[1], lists[2]);
});

test('schematic and board follow the picker', { skip }, async () => {
  await open();
  const saved = serialize();
  const picker = by(document.body, 'select', 'Configuration');
  assert.match(document.getElementById('configuration').textContent, /Large, 50 × 36 mm/);
  const c3 = state.project.configurations[2].id;
  assert.doesNotMatch(document.getElementById('configuration').textContent, /null/);
  picker.value = c3;
  picker.dispatch('change');
  await wait();
  assert.equal(state.config, c3);
  assert.equal(state.project.board.name, 'Small');
  assert.match(document.getElementById('configuration').textContent, /4 not fitted/);
  assert.deepEqual(state.project.board.components.filter(M.isUnfitted).map((c) => c.ref).sort(), ['D1', 'D2', 'R3', 'R4']);
  assert.equal(useOf('/blkA|p40'), 'notFitted');
  const small = copper(state.project);
  showConfiguration(state.project.configurations[1].id);
  assert.equal(useOf('/blkA|p40'), 'fitted');
  assert.equal(copper(state.project), small, 'the same copper');
  assert.equal(serialize(), saved);
});

test('"do not fit" belongs to the configuration in view and to one use of the sheet', { skip }, async () => {
  await open();
  showConfiguration(state.project.configurations[1].id);
  analyse();
  fitComponents(['/blkA|p40'], false);
  assert.deepEqual(state.project.configurations.map((c) => Object.keys(c.fitted || {}).length), [0, 1, 4]);
  assert.equal(useOf('/blkB|p40'), 'fitted');
  assert.ok(!state.project.sheets.flatMap((s) => s.parts).some((p) => p.dnp), 'the part itself says nothing');
  leaveOut(['/blkA|p40'], true);
  assert.equal(useOf('/blkA|p40'), 'leftOut');
  assert.ok(wholeProject().board.components.some((c) => c.ref === 'D1'), 'the other layout keeps it');
  assert.ok(!wholeProject().layouts[0].board.components.some((c) => c.ref === 'D1'));
  undo(); undo();
  assert.equal(useOf('/blkA|p40'), 'fitted');
});

test('the table: change one mark, several at once, and undo', { skip }, async () => {
  await open();
  const saved = serialize();
  await table();
  assert.equal(dialog().querySelectorAll('tbody tr').length || dialog().querySelectorAll('tr').length - 1, 11);
  await cell('R1 in Small: fitted');
  assert.ok(dialog().querySelectorAll('button').some((b) => b.getAttribute('aria-label') === 'R1 in Small: not fitted'));
  for (const ref of ['C1', 'C2']) { const box = by(dialog(), 'input', `Select ${ref}`); box.checked = true; box.dispatch('change'); await wait(); }
  const target = by(dialog(), 'select', 'Configuration to change');
  target.value = state.project.configurations[1].id;
  target.dispatch('change');
  await press('Leave out of Small');
  const view = overview();
  assert.deepEqual(view.components.find((c) => c.ref === 'C1').uses, ['fitted', 'leftOut', 'leftOut']);
  assert.equal(view.layouts[1].behind, null, 'left out is not behind');
  await press('Take in again');
  assert.deepEqual(overview().components.find((c) => c.ref === 'C2').uses, ['fitted', 'fitted', 'fitted']);
  undo(); undo(); undo();
  assert.equal(serialize(), saved);
});

test('a part added to the schematic reaches both layouts', { skip }, async () => {
  await open();
  store.mutate((p) => {
    const sheet = p.sheets.find((s) => s.id === p.root);
    const like = sheet.parts.find((x) => x.ref === 'R1');
    sheet.parts.push({ ...structuredClone(like), id: store.uid('p'), ref: 'R9', x: like.x + 400 });
  });
  analyse();
  await wait();
  const panel = document.getElementById('configuration');
  assert.match(panel.textContent, /Behind the schematic: Large, Small/);
  panel.querySelectorAll('button').find((b) => b.textContent === 'Update all layouts').dispatch('click');
  await wait();
  const p = wholeProject();
  for (const b of [p.board, p.layouts[0].board]) assert.ok(b.components.some((c) => c.ref === 'R9'));
  assert.ok(overview().layouts.every((l) => !l.behind));
  undo();
  assert.ok(!wholeProject().board.components.some((c) => c.ref === 'R9'));
});

test('a project from before opens and saves unchanged, and can get its first configuration', { skip }, async () => {
  const old = call('board.sync', { project: example('blinky') }).project;
  await open(structuredClone(old));
  assert.equal(state.config, null);
  assert.ok(!('configurations' in JSON.parse(serialize())) || !JSON.parse(serialize()).configurations.length);
  assert.deepEqual(JSON.parse(serialize()).board, old.board);
  assert.equal(document.getElementById('configuration'), null, 'nothing about configurations is in the way');
  const saved = serialize();

  await table();
  await press('Add a configuration…');
  by(dialog(), 'input', 'Name of the new configuration').value = 'Small';
  by(dialog(), 'select', 'Layout').value = 'empty';
  dialog().querySelector('form').dispatch('submit');
  await wait();
  assert.deepEqual(state.project.configurations.map((c) => c.name), ['Standard', 'Small']);
  assert.equal(configuration().name, 'Small');
  assert.equal(state.project.board.name, 'Small');
  assert.equal(state.project.board.components.length, old.board.components.length);
  undo();
  assert.equal(serialize(), saved, 'one step');
  redo();
  assert.equal(state.project.configurations.length, 2);
});

test('a copy of a layout, another name, and taking things away', { skip }, async () => {
  await open();
  const large = copper(wholeProject());
  addConfiguration({ name: 'Heavy', layout: 'copy:', like: state.project.configurations[2].id });
  assert.equal(copper(state.project), large);
  assert.equal(overview().configurations.at(-1).notFitted, 4);
  await table();
  const name = dialog().querySelectorAll('input').filter((i) => i.getAttribute('aria-label') === 'Name of the configuration').at(-1);
  name.value = 'Heavy duty';
  name.dispatch('change');
  await wait();
  assert.equal(configuration().name, 'Heavy duty');
  assert.notEqual(by(dialog(), 'button', 'Delete the layout Heavy').getAttribute('disabled') ?? null, null, 'in use');
  by(dialog(), 'button', 'Delete Heavy duty').dispatch('click');
  await wait();
  assert.equal(state.config, state.project.configurations[0].id);
  by(dialog(), 'button', 'Delete the layout Heavy').dispatch('click');
  await wait();
  assert.equal(wholeProject().layouts.length, 1);
});

test('a proposal is applied to the layout it was made for', { skip }, async () => {
  await open();
  setMode('board');
  const [c1, c2] = state.project.configurations.map((c) => c.id);
  showConfiguration(c2);
  const base = structuredClone(state.project);
  const after = structuredClone(base);
  after.board.components[0].x += 3;
  const decided = showProposal(call('proposal.between', { title: 'Move', summary: '', before: base, after }), { base });
  showConfiguration(c1);
  const large = copper(wholeProject());
  document.body.querySelectorAll('button').find((b) => b.textContent === 'Accept all').dispatch('click');
  assert.equal(await decided, 'accepted');
  assert.equal(state.config, c2);
  assert.equal(state.project.board.components[0].x, after.board.components[0].x);
  assert.equal(copper(wholeProject()), large);
});

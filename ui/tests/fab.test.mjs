// The dialog for fabrication files, with the real core.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

installPage();
globalThis.getComputedStyle = () => ({ getPropertyValue: () => '#888' });
const asked = [];
let answer = false;
window.confirm = (q) => { asked.push(q); return answer; };
const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const { state, setMode, setProject, undo } = await import('../src/store.js');
if (!skip) await loadCore();
const { rows, stamp, partRows } = await import('../src/features/fab/index.js');
const { layersOf } = await import('../src/features/fab/preview.js');
await shell.stylesLoaded();
shell.start();
const dialog = document.getElementById('fab');
const wait = () => new Promise((r) => setTimeout(r, 10));
const button = (text) => dialog.querySelectorAll('button').find((b) => b.textContent.startsWith(text));
const pick = async (label, value) => {
  const el = dialog.querySelectorAll('select').find((s) => s.getAttribute('aria-label') === label);
  el.value = value;
  el.dispatch('change');
  await wait();
};

function open(configurations = []) {
  const example = JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url)));
  const { project } = call('board.sync', { project: example });
  Object.assign(project, { configurations });
  setProject(project);
  setMode('board');
  shell.menuItems('file').find((x) => x.label === 'Fabrication files…').action();
}

test('the menu entry opens the files with what the check says', { skip }, async () => {
  open();
  await wait();
  assert.ok(dialog.open);
  assert.match(dialog.textContent, /Do not order yet/);
  assert.match(dialog.textContent, /connections are not routed yet/);
  assert.match(dialog.textContent, /-generic\.zip/);
  assert.equal(dialog.querySelectorAll('select').length, 2, 'house and format; one service and one board: nothing more to choose');
});

test('a house belongs to the project and can be undone', { skip }, async () => {
  open();
  await wait();
  await pick('Board house', 'jlcpcb');
  assert.equal(state.project.meta.fab, 'jlcpcb');
  assert.match(dialog.textContent, /-jlcpcb\.zip/);
  assert.match(dialog.textContent, /LCSC number/);
  await pick('Service', 'multilayer');
  assert.equal(state.project.meta.fab, 'jlcpcb/multilayer');
  assert.match(dialog.textContent, /does not make that/);
  undo();
  assert.equal(state.project.meta.fab, 'jlcpcb');
});

test('the rules of a house go into the board as one step', { skip }, async () => {
  open();
  state.project.board.rules = { ...state.project.board.rules, clearance: 0.05 };
  await pick('Board house', 'jlcpcb');
  button('Use these rules').click();
  await wait();
  assert.equal(state.project.board.rules.clearance, 0.1);
  undo();
  assert.equal(state.project.board.rules.clearance, 0.05);
});

test('with errors the user is asked before anything is saved', { skip }, async () => {
  open();
  await wait();
  asked.length = 0;
  answer = false;
  button('Save everything').click();
  await wait();
  assert.equal(asked.length, 1);
  assert.match(asked[0], /errors/);
});

test('one configuration or all of them', { skip }, async () => {
  open([{ id: 'c1', name: 'Basic' }, { id: 'c2', name: 'Extra' }]);
  await wait();
  assert.match(dialog.textContent, /-Basic-generic\.zip/);
  await pick('Configuration', '*');
  assert.equal(dialog.querySelectorAll('.fab-set').length, 2);
  dialog.querySelectorAll('.fab-set')[1].click();
  assert.match(dialog.textContent, /-Extra-generic\.zip/);
  assert.ok(button('Save all configurations'));
});

test('lists are shown as tables', { skip }, async () => {
  open();
  await wait();
  button('Parts list').click();
  assert.ok(dialog.querySelectorAll('td').some((c) => c.textContent.includes('R1')));
  button('Board').click();
  assert.equal(dialog.querySelectorAll('table').length, 0);
  assert.ok(dialog.querySelectorAll('.fab-layer').some((l) => l.textContent.startsWith('Copper, top')));
});

test('IPC-2581 is one file with the parts in it, those that are not fitted too', { skip }, async () => {
  open([{ id: 'c1', name: 'Basic' }, { id: 'c2', name: 'Extra', dnp: [] }]);
  await wait();
  await pick('Configuration', 'c1');
  state.project.sheets[0].parts.find((p) => p.ref === 'R1').dnp = true;
  await pick('Format', 'ipc2581');
  assert.match(dialog.textContent, /-Basic-ipc2581\.xml/);
  assert.match(dialog.textContent, /marked there as not fitted: R1\./);
  assert.doesNotMatch(dialog.textContent, /\.zip|\.csv/);
  const layers = dialog.querySelectorAll('.fab-layer').map((l) => l.textContent);
  for (const name of ['Copper, top', 'Plated holes', 'Board outline', 'Silkscreen, top', 'Parts, top', 'Not fitted, top']) assert.ok(layers.some((l) => l.startsWith(name)), name);
  button('Parts').click();
  const line = dialog.querySelectorAll('tr').find((r) => r.textContent.startsWith('R1'));
  assert.match(line.textContent, /^R1not fitted/);
  assert.equal(dialog.querySelectorAll('tr').filter((r) => r.className === 'missing').length, 1);
  asked.length = 0;
  button('Save the file').click();
  await wait();
  assert.match(asked[0], /errors/);
  await pick('Configuration', '*');
  assert.ok(button('Save all configurations'));
  await pick('Format', 'gerber');
  assert.match(dialog.textContent, /-generic\.zip/);
  assert.match(dialog.textContent, /not in the parts list and the placement file: R1/);
});

test('small readers', () => {
  const part = (ref, more) => ({ ref, value: '1k', package: 'R', at: [1, 2.345], rotation: 90, bottom: false, fitted: true, facts: [], ...more });
  assert.deepEqual(partRows([part('R10'), part('R2', { fitted: false, bottom: true, facts: [['LCSC', 'C1']] })]).map((r) => [...r]),
    [['R2', 'not fitted', '1k', 'R', 'C1', 'bottom', '1.00', '2.35', '90°'], ['R10', 'yes', '1k', 'R', '', 'top', '1.00', '2.35', '90°']]);
  assert.deepEqual(rows('a,"b ""c"", d",\r\n1,,3\n'), [['a', 'b "c", d', ''], ['1', '', '3']]);
  assert.match(stamp(new Date(2026, 11, 30, 9, 5, 7)), /^2026-12-30T09:05:07[+-]\d\d:\d\d$/);
  const file = (name, ...f) => ({ name, image: { attributes: { FileFunction: f }, items: [], notes: [] } });
  const layers = layersOf([file('b', 'Copper', 'L2', 'Bot'), file('t', 'Copper', 'L1', 'Top'), file('d', 'Plated', '1', '2', 'PTH'), { name: 'x.gbrjob', text: '{}' }], 2);
  assert.deepEqual(layers.map((l) => l.title), ['Plated holes', 'Copper, top', 'Copper, bottom']);
});

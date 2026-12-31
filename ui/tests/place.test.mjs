// Placement from the menu to the undo step, with the real core.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

installPage();
const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const { state, setMode, setProject, blankProject, mutate, undo, selectBoard } = await import('../src/store.js');
const { initProposals } = await import('../src/proposal/index.js');
const { blankBoard } = await import('../src/board/model.js');
const { place } = await import('../src/features/place/index.js');
const $ = (id) => document.getElementById(id);

if (!skip) await loadCore();
initProposals();
await shell.stylesLoaded();
shell.start();
console.warn = () => {};

const quick = { effort: 0.05 };
const menu = () => shell.menuItems('tools').find((x) => x.label?.startsWith('Place components')).action();
const button = (id, text) => $(id).querySelectorAll('button').find((b) => b.textContent.startsWith(text));
const choice = (value) => $('place').querySelectorAll('input').find((x) => x.value === value);
/** The page here keeps what a browser has as a property as an attribute. */
const has = (value, what) => choice(value).getAttribute(what) !== null;
const until = async (ready) => { for (let i = 0; i < 2000 && !ready(); i++) await new Promise((r) => setTimeout(r, 10)); assert.ok(ready()); };
const comps = () => state.project.board.components;

function open() {
  const p = JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url), 'utf8'));
  p.board = { ...blankBoard(), outline: [[0, 0], [60, 0], [60, 40], [0, 40]] };
  setProject(call('board.sync', { project: p }).project);
  setMode('board');
  shell.refresh();
}

test('the dialog offers what there is and says what stays', { skip }, () => {
  open();
  mutate((p) => { Object.assign(p.board.components[0], { x: 30, y: 20, locked: true }); });
  menu();
  assert.equal($('place').open, true);
  assert.ok(has('all', 'checked') && has('selection', 'disabled'));
  assert.match($('place').textContent, /1 locked component stays in place/);
  button('place', 'Cancel').click();
  assert.equal($('place').open, false);
  selectBoard(['c:' + comps()[1].ref]);
  menu();
  assert.ok(has('selection', 'checked'));
  button('place', 'Cancel').click();
});

test('placing proposes, accepting is one undo step, and what is locked stays', { skip }, async () => {
  open();
  mutate((p) => { Object.assign(p.board.components[0], { x: 30, y: 20, locked: true }); });
  const before = structuredClone(comps());
  menu();
  button('place', 'Place').click();
  await until(() => $('proposal'));
  assert.deepEqual(comps(), before, 'nothing changes before the user says so');
  assert.match($('proposal').textContent, /Connections \d+ mm → \d+ mm, crossings/);
  button('proposal', 'Accept all').click();
  await until(() => !$('proposal'));
  assert.deepEqual(comps()[0], before[0]);
  assert.equal(call('place.measure', { project: state.project }).outside, 0);
  undo();
  assert.deepEqual(comps(), before);
});

test('one placement at a time, and none for a project that was closed meanwhile', { skip }, async () => {
  open();
  const first = place(quick);
  assert.equal(await place(quick), null);
  setProject(blankProject());
  assert.equal(await first, null);
  assert.equal($('proposal'), null);
});

test('without a board or an outline it says what to do first', { skip }, () => {
  setProject(blankProject());
  setMode('board');
  menu();
  assert.match($('toast').textContent, /no components on the board/);
  open();
  mutate((p) => { p.board.outline = []; });
  menu();
  assert.match($('toast').textContent, /outline of the board first/);
  assert.equal($('place').open, false);
});

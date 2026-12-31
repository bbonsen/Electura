// FMEDA: the words and numbers, and the dialog from the menu to the undo step.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { El, installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

const { body } = installPage();
const stage = new El('div');
stage.id = 'stage';
body.append(stage);
Object.assign(globalThis, { ResizeObserver: class { observe() {} }, Path2D: class { moveTo() {} lineTo() {} closePath() {} } });
const shell = await import('../src/shell.js');
const { state, setProject, undo, redo, on } = await import('../src/store.js');
const { initEditor } = await import('../src/editor.js');
const { call } = await import('../src/core.js');
const M = await import('../src/features/fmeda/model.js');
await import('../src/features/fmeda/index.js');

if (!skip) await loadCore();
const canvas = Object.assign(new El('canvas'), { clientWidth: 400, clientHeight: 300 });
stage.append(canvas);
initEditor(canvas);
await shell.stylesLoaded();
shell.start();

const example = () => JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url), 'utf8'));
const dialog = () => document.getElementById('fmeda');
/** Changes are drawn once the event that made them is over. */
const settled = () => new Promise((r) => setTimeout(r, 5));
const at = (key) => dialog().all().find((e) => e.getAttribute('data-key') === key);
const button = (text) => dialog().querySelectorAll('button').find((b) => b.textContent === text);
const set = async (key, value) => { const el = at(key); assert.ok(el, `there is ${key}`); el.value = value; el.dispatch('change'); await settled(); };
const verdicts = () => dialog().querySelectorAll('.fmeda-verdict').map((e) => e.textContent);
const entry = (value) => Object.values(state.project.safety.parts).find((p) => p.checked.value === value);
async function open(change = () => {}) {
  const p = example();
  change(p);
  setProject(p);
  shell.paletteEntries().find((x) => x.title.includes('FMEDA')).run();
  await settled();
}

test('numbers are read and written as people do', () => {
  for (const [text, value] of [['12', 12], ['0,5', 0.5], ['1e-3', 0.001], ['99 %', 99], ['1 000', 1000], ['.5', 0.5]]) assert.equal(M.readNumber(text), value, text);
  for (const text of ['', '-1', '12 apples', '1.2.3', '1,2,3', 'NaN', 'Infinity']) assert.equal(M.readNumber(text), null, text);
  assert.deepEqual([[99.48, '%'], [99.95, '%'], [100, '%'], [21.5, 'FIT'], [1668.5, 'FIT'], [0, 'FIT'], [2e-7, '1/h'], [1e-7, '1/h'], [6.9e-4, ''], [2, 'SIL'], [0, 'SIL'], [null, '%']].map(([v, u]) => M.shown(v, u)),
    ['99.48 %', '99.95 %', '100 %', '21.5 FIT', '1,669 FIT', '0 FIT', '2.0 · 10⁻⁷ 1/h', '10⁻⁷ 1/h', '6.9 · 10⁻⁴', 'SIL 2', 'none', 'nothing counts']);
});

test('a value just below its limit is never shown as the limit', () => {
  for (const [value, limit] of [[89.96, 90], [96.99, 97], [98.97, 99], [59.99, 60], [99.9999, 100]]) assert.ok(parseFloat(M.shown(value, '%')) < limit, `${value}`);
  assert.deepEqual([90, 97, 99, 90.1].map((v) => M.shown(v, '%')), ['90 %', '97 %', '99 %', '90.1 %']);
});

test('the example: one target reached, one missed, and what is in the way', { skip }, async () => {
  await open();
  assert.deepEqual(verdicts(), ['Missed', 'Reached']);
  assert.ok(dialog().textContent.includes('In the way of the target'));
  assert.equal(dialog().querySelectorAll('.fmeda-part').length, 12);
  assert.ok(dialog().textContent.includes('Nothing is open'));
  dialog().querySelector('.fmeda-contributor').click();
  assert.equal(dialog().querySelectorAll('.fmeda-part').length, 2, 'only the part it is about');
});

test('one change is one undo step, and shows at once', { skip }, async () => {
  await open();
  let changes = 0;
  on('change', () => changes++);
  at('Open C1').click();
  await set('Rate of C1 in FIT', '12,5');
  assert.deepEqual([entry('10u').rate, entry('10u').basis, entry('10u').source, changes], [12.5, 'own', '', 1]);
  await set('Share in percent of C1, Short', '9');
  assert.deepEqual(verdicts(), ['Incomplete', 'Incomplete']);
  undo();
  await settled();
  assert.deepEqual(verdicts(), ['Missed', 'Reached']);
  undo();
  await settled();
  assert.deepEqual([entry('10u').rate, entry('10u').basis], [530, 'handbook']);
  redo();
  await settled();
  assert.equal(entry('10u').rate, 12.5);
  // What is no number is put back.
  const before = JSON.stringify(state.project);
  for (const [key, text] of [['Rate of C1 in FIT', 'much'], ['Share in percent of C1, Short', '120'], ['Share in percent of C1, Short', '']]) {
    const old = at(key).value;
    await set(key, text);
    assert.equal(at(key).value, old);
  }
  assert.equal(JSON.stringify(state.project), before);
});

test('an effect keeps what still applies to it', { skip }, async () => {
  await open();
  at('Open C1').click();
  const effect = () => entry('10u').modes[0].effects.light;
  await set('Mechanism of C1, Short', 'limit');
  await set('Reported by of C1, Short', 'limit');
  await set('Reason of C1, Short', 'The fuse blows');
  assert.deepEqual(effect(), { kind: 'violates', mechanism: 'limit', reportedBy: 'limit', note: 'The fuse blows' });
  await set('Effect of C1, Short', 'contributes');
  assert.deepEqual(effect(), { kind: 'contributes', reportedBy: 'limit', note: 'The fuse blows' });
  await set('Effect of C1, Short', 'safe');
  assert.deepEqual(effect(), { kind: 'safe', note: 'The fuse blows' });
  await set('Effect of C1, Short', '');
  assert.equal(effect(), undefined);
  assert.equal(verdicts()[0], 'Incomplete');
});

test('several parts are judged at once', { skip }, async () => {
  await open();
  for (const ref of ['C2', 'R1']) { const box = at(`Choose ${ref}`); box.checked = true; box.dispatch('change'); }
  await set('Effect for all chosen', 'violates');
  await set('Mechanism for all chosen', 'limit');
  button('Apply').click();
  await settled();
  for (const value of ['10n', '1k']) assert.ok(entry(value).modes.every((m) => m.effects.light.kind === 'violates' && m.effects.light.mechanism === 'limit'), value);
  assert.ok(entry('47k').modes.every((m) => !m.effects.light.mechanism));
});

test('suggestions count only after a person accepts them', { skip }, async () => {
  await open((p) => { for (const e of Object.values(p.safety.parts)) for (const m of e.modes) m.effects.heat.suggested = true; });
  assert.deepEqual(verdicts(), ['Missed', 'Incomplete']);
  at('Goal heat').click();
  at('all').dispatch('change');
  button('Accept suggestions').click();
  await settled();
  assert.deepEqual(verdicts(), ['Missed', 'Reached']);
});

test('a changed part has to be looked at again', { skip }, async () => {
  await open((p) => { p.sheets.flatMap((s) => s.parts).find((x) => x.ref === 'C1').value = '22u'; });
  assert.deepEqual(verdicts(), ['Incomplete', 'Incomplete']);
  at('Open C1').click();
  assert.ok(dialog().textContent.includes('The value was "10u" and is now "22u".'));
  button('They still fit').click();
  await settled();
  assert.deepEqual(verdicts(), ['Missed', 'Reached']);
});

test('the place of use changes the rates of the handbook, in one step', { skip }, async () => {
  await open();
  at('Open C1').click();
  await set('Rate of C1 in FIT', '7');
  at('Tab conditions').click();
  await set('Where it is used', 'benign');
  assert.deepEqual([entry('10u').rate, entry('1k').rate, state.project.safety.mission.environment], [7, 37, 'benign']);
  undo();
  assert.deepEqual([entry('10u').rate, entry('1k').rate, state.project.safety.mission.environment], [7, 160, 'fixed']);
});

test('from nothing to the first goal, and the other standard', { skip }, async () => {
  await open((p) => { delete p.safety; });
  assert.ok(dialog().textContent.includes('Which failures are dangerous?'));
  await set('Standard', 'iec61508');
  const name = at('First goal');
  name.value = 'Closes the valve';
  name.dispatch('input');
  button('Start').click();
  await settled();
  const { safety } = state.project;
  assert.deepEqual([safety.standard, safety.goals.length, safety.goals[0].target, Object.keys(safety.parts).length], ['iec61508', 1, '2', 11]);
  assert.deepEqual(verdicts(), ['Incomplete']);
  assert.ok(Object.values(safety.parts).every((p) => p.modes.every((m) => !Object.keys(m.effects || {}).length)), 'nothing is judged by itself');
  at('Tab goals').click();
  await set('Channels of goal 1', '1oo2');
  assert.ok(at('β of goal 1'));
  undo(); undo(); undo();
  assert.equal(state.project.safety, undefined);
});

test('a part is shown where it is, also on a sheet that is used twice', { skip }, async () => {
  await open();
  at('Open D2').click();
  button('Show the part').click();
  assert.equal(dialog().open, false);
  assert.equal(state.path.length, 1);
  assert.equal(state.selection.size, 1);
});

test('the FMEDA is that of the configuration in view, and choosing one there shows it everywhere', { skip }, async () => {
  const d2 = call('fmeda.calculate', { project: example() }).parts.find((x) => x.ref === 'D2').source;
  await open((p) => { p.configurations = [{ id: 'k1', name: 'Full' }, { id: 'k2', name: 'Small', fitted: { [d2]: false } }]; });
  assert.ok(at('Open D2'));
  await set('Configuration', 'k2');
  assert.equal(state.config, 'k2');
  assert.ok(at('Open D1') && !at('Open D2'));
  dialog().close();
  await open();
  assert.equal(state.config, null);
});

test('a mechanism that goes leaves its failures without control', { skip }, async () => {
  globalThis.window.confirm = () => true;
  await open();
  at('Tab mechanisms').click();
  assert.ok(dialog().textContent.includes('Used for 3 failures'));
  dialog().querySelectorAll('button').find((b) => b.getAttribute('aria-label') === 'Remove Current limit of the 5 V supply').click();
  await settled();
  assert.deepEqual(verdicts(), ['Missed', 'Missed']);
  assert.ok(!JSON.stringify(state.project.safety).includes('"limit"'));
});

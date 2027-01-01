// Comparing versions and merging copies in the window, with the real core.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

installPage();
let answers = [];
const asked = [];
window.confirm = (q) => { asked.push(q); return answers.shift() ?? true; };
globalThis.requestAnimationFrame = (fn) => setTimeout(fn, 1);
globalThis.cancelAnimationFrame = (id) => clearTimeout(id);
globalThis.getComputedStyle = () => ({ getPropertyValue: () => '#888' });
const shell = await import('../src/shell.js');
const store = await import('../src/store.js');
const { state, setProject, serialize, undo, wholeProject, mutate } = store;
if (!skip) await loadCore();
const { showComparison, showMerge, shown, readProject } = await import('../src/features/github/compare.js');
const { sceneOf, entryBox, markKey } = await import('../src/features/github/viewer.js');
await import('../src/features/github/index.js');
await shell.stylesLoaded();
shell.start();

const wait = (ms = 20) => new Promise((r) => setTimeout(r, ms));
const text = readFileSync(new URL('../examples/configurations.electura', import.meta.url), 'utf8');
const example = (change = () => {}) => { const p = readProject(text); change(p); return p; };
const part = (p, ref) => p.sheets.flatMap((s) => s.parts).find((x) => x.ref === ref);
const dialog = () => document.getElementById('compare-versions');
const button = (label) => dialog().querySelectorAll('button').find((b) => b.textContent === label);
const inputs = (type) => dialog().querySelectorAll('input').filter((x) => x.getAttribute('type') === type);
/** Without a real page, an attribute that is on is there and empty. */
const is = (el, what) => el[what] === true || el.getAttribute(what) === '';

test('a comparison lists the changes and draws where they are', { skip }, async () => {
  setProject(example((p) => { part(p, 'R1').value = '2k2'; p.layouts[0].board.components[0].x += 2; p.layouts[0].board.tracks.pop(); }));
  const found = showComparison({ before: example(), from: 'old', to: 'new' });
  await wait();
  assert.ok(dialog().open);
  assert.equal(found.changes.length, 3);
  const said = dialog().textContent;
  assert.ok(said.includes('R1: value 1k → 2k2') && said.includes('3 changes'), said);
  assert.equal(shown().place.kind, 'sheet');
  dialog().querySelectorAll('button').find((b) => b.textContent.includes('track removed')).click();
  await wait();
  assert.deepEqual([shown().place.kind, shown().place.name], ['board', 'Small']);
  button('Close').click();
  await wait();
  assert.equal(dialog().open, false);
  assert.equal(shown(), null);
});

test('what is drawn: new, gone and moved, with the rest behind it', { skip }, () => {
  const before = example();
  const after = example((p) => { part(p, 'R1').x += 10; p.sheets[0].wires.shift(); p.sheets[0].texts.push({ id: 'n99', x: 0, y: 0, text: 'New' }); });
  const gone = before.sheets[0].wires[0].id;
  const marks = new Map([['parts', part(before, 'R1').id], ['wires', gone], ['texts', 'n99']].map(([l, id]) => [markKey(l, id), { unit: l }]));
  const place = { kind: 'sheet', id: before.sheets[0].id };
  const of = (show) => sceneOf({ before, after, place, marks, show }).filter((e) => e.key).map((e) => `${e.list} ${e.status}${e.ghost ? ' ghost' : ''}`).sort();
  assert.deepEqual(of('both'), ['parts change', 'parts change ghost', 'texts add', 'wires remove']);
  assert.deepEqual(of('before'), ['parts change', 'wires remove']);
  assert.deepEqual(of('after'), ['parts change', 'texts add']);
  // Every item of the sheets and layouts has a place.
  for (const p of [...before.sheets.map((s) => ({ kind: 'sheet', id: s.id })), { kind: 'board', id: '' }, { kind: 'board', id: 'l1' }]) {
    const all = sceneOf({ before, after: before, place: p, marks: new Map(), show: 'both' });
    assert.ok(all.length && all.every((e) => isFinite(entryBox(e).x1) && entryBox(e).x2 >= entryBox(e).x1), p.id);
  }
});

test('drawings are marked as any other change, behind the circuit', { skip }, () => {
  const box = (x) => ({ id: 'd91', t: 'box', x, y: 0, w: 50, h: 20, words: { text: 'Inputs', size: 5 } });
  const before = example((p) => { p.sheets[0].drawings.push(box(0), { id: 'd92', t: 'rect', x: 0, y: 0, w: 9, h: 9, fill: 'solid' }, { id: 'd93', t: 'picture', x: 0, y: 0, w: 9, h: 9, picture: 'gone' }); });
  const after = example((p) => { p.sheets[0].drawings.push(box(100), before.sheets[0].drawings[1], before.sheets[0].drawings[2]); });
  const marks = new Map([[markKey('drawings', 'd91'), {}]]);
  const scene = sceneOf({ before, after, place: { kind: 'sheet', id: before.sheets[0].id }, marks, show: 'both' });
  assert.deepEqual(scene.slice(0, 2).map((e) => e.item.id), ['d93', 'd92'], 'the picture is behind');
  const marked = scene.filter((e) => e.key);
  assert.deepEqual(marked.map((e) => [e.ghost, e.status, entryBox(e).x1]), [[true, 'change', 0], [false, 'change', 100]]);
  showComparison({ before, after });
  assert.match(dialog().textContent, /Text box "Inputs": moved/);
  dialog().close();
});

test('merging asks only about what both changed, and is one step to undo', { skip }, async () => {
  const mine = example((p) => { part(p, 'R1').value = '2k2'; });
  const theirs = example((p) => { part(p, 'R1').value = '4k7'; part(p, 'R2').value = '33k'; part(p, 'C1').value = '1u'; p.layouts[0].board.components[1].x += 3; });
  setProject(mine);
  const saved = serialize();
  showMerge({ theirs, base: example(), from: 'theirs' });
  await wait();
  const merge = () => button('Merge');
  assert.ok(is(merge(), 'disabled') && dialog().textContent.includes('1 to decide'));
  // Theirs for R1; and their C1 stays out.
  let radios = inputs('radio');
  assert.deepEqual(radios.map((r) => is(r, 'checked')), [false, false]);
  radios[1].dispatch('change');
  const c1 = inputs('checkbox').find((x) => x.getAttribute('aria-label').includes('C1: value'));
  assert.ok(is(c1, 'checked'));
  c1.checked = false;
  c1.dispatch('change');
  await wait(400);
  assert.deepEqual(shown().reply.findings, []);
  assert.ok(!is(merge(), 'disabled'));
  merge().click();
  await wait();
  assert.equal(dialog().open, false);
  assert.deepEqual(['R1', 'R2', 'C1'].map((r) => part(state.project, r).value), ['4k7', '33k', '10u']);
  assert.equal(wholeProject().layouts[0].board.components[1].x, theirs.layouts[0].board.components[1].x);
  undo();
  assert.equal(serialize(), saved);
});

test('without a common version everything is a choice, and one can still be given', { skip }, async () => {
  setProject(example((p) => { part(p, 'R1').value = '2k2'; }));
  showMerge({ theirs: example((p) => { part(p, 'R2').value = '33k'; }), from: 'theirs', askBase: async () => example() });
  assert.equal(shown().reply.open, 2);
  button('Choose the common version…').click();
  await wait();
  assert.equal(shown().reply.open, 0);
  assert.equal(shown().changes.filter((c) => c.by === 'theirs').length, 1);
  dialog().close();
});

test('nothing is lost by accident', { skip }, async () => {
  setProject(example((p) => { part(p, 'R1').value = '2k2'; }));
  const theirs = example((p) => { part(p, 'R1').value = '4k7'; });
  showMerge({ theirs, base: example() });
  inputs('radio')[1].dispatch('change');
  // Escape asks first when choices were made.
  answers = [false];
  dialog().dispatch('cancel');
  await wait();
  assert.ok(dialog().open && asked.at(-1).includes('choices'));
  // The project changed behind the dialog: the merge is worked out again and not applied over it.
  mutate((p) => { part(p, 'C2').value = '1n'; });
  button('Merge').click();
  await wait();
  assert.ok(dialog().open);
  assert.equal(part(state.project, 'R1').value, '2k2');
  assert.equal(shown().reply.project.sheets.flatMap((s) => s.parts).find((x) => x.ref === 'C2').value, '1n');
  button('Merge').click();
  await wait();
  assert.deepEqual(['R1', 'C2'].map((r) => part(state.project, r).value), ['4k7', '1n']);
});

test('a file that is no project is refused by name', () => {
  assert.throws(() => readProject('{}', 'notes.json'), /notes\.json is not an Electura project/);
  assert.throws(() => readProject('no json', 'x'), /x is not/);
});

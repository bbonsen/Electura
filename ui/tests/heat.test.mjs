// Heat: the map from a real result, and the panel from the menu to the undo step.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { El, installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

const { body } = installPage();
const stage = new El('div');
stage.id = 'stage';
body.append(stage);
Object.assign(globalThis, {
  ResizeObserver: class { observe() {} }, Path2D: class { moveTo() {} lineTo() {} closePath() {} }, ImageData: class { constructor(data) { this.data = data; } },
});
const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const { driveJob } = await import('../src/job-loop.js');
const { state, setMode, setProject, undo, redo, canUndo } = await import('../src/store.js');
const { blankBoard } = await import('../src/board/model.js');
const { initBoardEditor } = await import('../src/board/editor.js');
await import('../src/features/analysis/index.js');
const F = await import('../src/features/analysis/field.js');
const T = await import('../src/features/analysis/temperature.js');
const $ = (id) => document.getElementById(id);

if (!skip) await loadCore();
initBoardEditor(Object.assign(new El('canvas'), { clientWidth: 400, clientHeight: 300 }));
await shell.stylesLoaded();
shell.start();
console.warn = () => {};
/** What went wrong while drawing: a broken overlay is only told of in the console. */
const wrong = [];
const log = console.error;
console.error = (...what) => { wrong.push(what.join(' ')); log(...what); };

/** The example with everything on the board, which is as large as that takes. */
function project() {
  const p = JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url), 'utf8'));
  p.board = { ...blankBoard(), outline: [[0, 0], [60, 0], [60, 40], [0, 40]] };
  const out = call('board.sync', { project: p }).project;
  out.board.components.forEach((c, i) => Object.assign(c, { x: 8 + 13 * (i % 4), y: 5 + 12 * Math.floor(i / 4) }));
  return out;
}
const near = (a, b, part, what) => assert.ok(Math.abs(a - b) <= Math.abs(b) * part, `${what}: ${a}, not ${b}`);

const panel = () => $('heat');
const all = (tag) => panel().querySelectorAll(tag);
const labelled = (name) => all('select').concat(all('input')).find((x) => x.getAttribute('aria-label') === name);
const button = (text) => all('button').find((b) => b.textContent.startsWith(text));
const enter = async (name, value) => { const el = labelled(name); el.value = value; el.dispatch('change'); await new Promise((r) => setTimeout(r, 5)); };
const until = async (ready) => { for (let i = 0; i < 6000 && !ready(); i++) await new Promise((r) => setTimeout(r, 10)); assert.ok(ready()); };
const props = (ref) => state.project.sheets.flatMap((s) => s.parts).find((p) => p.ref === ref).props || {};
const choose = (label) => shell.menuItems('tools').find((x) => x.label?.startsWith(label)).action();

test('the map has the temperature of the result at every place', { skip }, async () => {
  const p = call('sim.assignHeat', { project: project(), ref: 'U1', power: 0.5 }).project;
  const { result: r } = await driveJob(call, 'sim.heat', { project: p, air: 30 }, { report() {}, stopped: () => null, pause: async () => {} });
  const map = T.heatMap(r);
  assert.deepEqual([...map.fields.keys()], [0, 1]);
  const f = map.fields.get(r.hottest.layer);
  const [least, most] = F.extent([f], 'temperature');
  assert.ok(least > 30 && most <= r.hottest.temperature + 0.1, `${least} to ${most}`);
  near(most - 30, r.hottest.temperature - 30, 0.05, 'the warmest place');
  // All of the board is covered, without a hole in the mesh.
  const view = { x: 0, y: 0, k: 4 };
  const where = F.raster(f, view, 240, 160);
  assert.ok(where.every((n) => n > 0));
  const at = (x, y) => map.rows(f, where[Math.floor(y * 4) * 240 + Math.floor(x * 4)] - 1, x, y);
  const [[name, warm], [, rise]] = at(r.hottest.x, r.hottest.y);
  assert.equal(name, 'Temperature');
  near(parseFloat(warm) - 30, r.hottest.temperature - 30, 0.06, 'under the pointer');
  near(parseFloat(rise), parseFloat(warm) - 30, 0.02, 'above the air');
  const levels = map.quantities.temperature.levels([f]);
  assert.ok(levels.length >= 3 && levels.every((v) => v > least && v < most), `${levels}`);
  assert.deepEqual(map.quantities.temperature.levels([{ temperature: [25, 25.1] }]), []);
});

test('parts are given their heat, the board is calculated, and all of it is undone', { skip }, async () => {
  setProject(project());
  state.analysis = call('erc', { project: state.project });
  setMode('board');
  choose('Heat');
  assert.ok(panel()?.isConnected);
  button('Calculate').click();
  await until(() => /Nothing on this board gives heat yet/.test(panel().textContent) && button('Calculate'));

  await enter('Watts of U1', '600m');
  assert.equal(props('U1').power, '0.6');
  await enter('Thermal resistance of U1', '25 K/W');
  assert.equal(props('U1').rth, '25');
  await enter('Thermal resistance of U1', '20');
  assert.equal(props('U1').rth, '20');
  undo();
  await enter('Watts of U1', 'a lot');
  await enter('Watts of U1', '-1');
  assert.equal(props('U1').power, '0.6');
  await enter('Cooling', 'flow');
  assert.ok(labelled('Air moves at') && !labelled('Gives off'));
  await enter('Air is at', '500');
  assert.equal(labelled('Air is at').value, '25');
  await enter('Air is at', '40');

  // A heat sink, and without it again.
  await enter('Resistance to the air of U1', '30 K/W');
  assert.equal(props('U1').rair, '30');
  button('Calculate').click();
  await until(() => /go straight from parts to the air/.test(panel().textContent) && button('Calculate again'));
  assert.match(panel().textContent, /To the air.*U1 also gives heat to the air past the board, through 30 K\/W as entered/s);
  await enter('Resistance to the air of U1', '');
  assert.ok(!props('U1').rair);
  undo(); undo();
  assert.ok(!props('U1').rair);

  button('Calculate').click();
  await until(() => !/go straight from parts/.test(panel().textContent) && /warmest place/.test(panel().textContent) && button('Calculate again'));
  assert.match(panel().textContent, /above the air of 40 °C.*600 mW from parts/s);
  assert.match(panel().textContent, /What this rests on.*Air of 40 °C flows along both sides at 1 m\/s.*no net has both a source and a load/s);
  const legend = $('analysis-legend');
  assert.match(legend.textContent, /Temperature of the board.*on Top, in °C.*and more.*below.*warmest/s);

  // Two entries, two steps; the result says that it is no longer about this design, until it is again.
  undo();
  assert.ok(!props('U1').rth);
  assert.match(panel().textContent, /The design has changed/);
  assert.match(legend.textContent, /changed since/);
  redo();
  assert.doesNotMatch(panel().textContent + legend.textContent, /changed/);

  // Drawn without a hitch.
  await new Promise((r) => setTimeout(r, 300));
  assert.deepEqual(wrong, []);

  // A finding leads to the place.
  all('button').find((b) => /gets warmest at the pads of U1/.test(b.textContent)).click();
  assert.deepEqual([...state.pcb.selection], ['c:U1']);

  // One map at a time; the result is still there afterwards.
  choose('Voltage drop');
  assert.ok($('analysis')?.isConnected && !panel()?.isConnected && legend.hidden);
  choose('Heat');
  assert.ok(!$('analysis')?.isConnected && !legend.hidden && /warmest place/.test(panel().textContent));

  await enter('Watts of U1', '');
  assert.ok(!props('U1').power);
  undo(); undo(); undo();
  assert.ok(!canUndo() && !props('U1').power && !props('U1').rth);
  button('Close').click();
  assert.ok(!panel()?.isConnected && legend.hidden);
});

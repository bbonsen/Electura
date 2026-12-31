// Voltage drop: numbers and colours of the map, the picture from a real result, and the panel from the
// menu to the undo step.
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
const { state, setMode, setProject, blankProject, mutate, undo, redo, canUndo } = await import('../src/store.js');
const { blankBoard } = await import('../src/board/model.js');
const { initBoardEditor } = await import('../src/board/editor.js');
const { namedVoltage } = await import('../src/features/analysis/index.js');
const S = await import('../src/features/analysis/scale.js');
const F = await import('../src/features/analysis/field.js');
const $ = (id) => document.getElementById(id);

if (!skip) await loadCore();
initBoardEditor(Object.assign(new El('canvas'), { clientWidth: 400, clientHeight: 300 }));
await shell.stylesLoaded();
shell.start();
console.warn = () => {};

const near = (a, b, part, what) => assert.ok(Math.abs(a - b) <= Math.abs(b) * part, `${what}: ${a}, not ${b}`);

test('numbers are read and written as people do', () => {
  for (const [text, value] of [['0.5', 0.5], ['500m', 0.5], ['500 mA', 0.5], ['0,5 A', 0.5], ['-1.2', -1.2], ['250uA', 250e-6], ['.1', 0.1]]) assert.equal(S.readNumber(text, 'A'), value, text);
  for (const text of ['', 'much', '1 2', '5V']) assert.equal(S.readNumber(text, 'A'), null, text);
  assert.deepEqual([0.0132, 1.5, 0, 0.99996, 25.1e-9, -0.0569].map((v) => S.withUnit(v, 'V')), ['13.2 mV', '1.5 V', '0 V', '1 V', '25.1 nV', '-56.9 mV']);
  assert.deepEqual(['+5V', '+3V3', '1V8_IO', 'VCC_3.3V', '+12V', 'VBUS'].map(namedVoltage), [5, 3.3, 1.8, 3.3, 12, null]);
});

test('levels are round numbers, few enough to tell apart', () => {
  assert.deepEqual(S.evenLevels(0, 0.0569), [0.01, 0.02, 0.03, 0.04, 0.05]);
  for (const most of [0.0011, 0.3, 7, 99, 1234]) {
    const n = S.evenLevels(0, most).length;
    assert.ok(n >= 3 && n <= 10, `${n} levels up to ${most}`);
  }
  assert.deepEqual(S.growingLevels(13), [0.1, 0.2, 0.5, 1, 2, 5, 10]);
  assert.deepEqual([S.evenLevels(1, 1), S.growingLevels(0)], [[], []]);
  const { unit, number } = S.commonUnit([0.0001, 0.001, 0.02], 'W/mm²');
  assert.deepEqual([unit, number(0.0001), number(0.02)], ['mW/mm²', '0.1', '20']);
});

test('more is always further from the background, whatever the hue', () => {
  for (const theme of ['dark', 'light']) {
    for (const count of [2, 6, 11]) {
      const seen = S.ramp(count, theme).map(S.brightness);
      for (let i = 1; i < count; i++) assert.ok(theme === 'dark' ? seen[i] > seen[i - 1] : seen[i] < seen[i - 1], `${theme}, ${count}: ${seen}`);
    }
  }
});

/** The example on a board, with +5V routed by these tracks. */
function project(tracks) {
  const p = JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url), 'utf8'));
  p.board = { ...blankBoard(), outline: [[0, 0], [90, 0], [90, 60], [0, 60]] };
  const out = call('board.sync', { project: p }).project;
  const pads = call('board.pads', { project: out }).filter((x) => x.net === '+5V');
  out.board.tracks = tracks(pads.find((x) => x.ref === 'J1'), pads.find((x) => x.ref === 'R1'));
  return out;
}
const track = (id, width, ...pts) => ({ id, net: '+5V', layer: 0, width, pts });
const fed = (p, amperes) => [['J1', 'source', 5], ['R1', 'load', amperes]].reduce((q, [ref, kind, value]) => call('sim.assign', { project: q, ref, net: '+5V', kind, value }).project, p);
const solve = async (p, options = {}) => (await driveJob(call, 'sim.run', { project: p, net: '+5V', ...options }, { report() {}, stopped: () => null, pause: async () => {} })).result;

test('the picture shows the current and voltage of a track', { skip }, async () => {
  const r = await solve(fed(project((a, b) => [track('t1', 0.5, [a.x, a.y], [20, 50], [60, 50], [b.x, b.y])]), 2));
  const f = F.unpack(r.fields.find((x) => x.layer === 0), r.step);
  // 2 A through 0.5 mm of 35 µm, and 2 A · 0.4926 mΩ · 1.01965 per square at 25 °C.
  const view = { x: 39, y: 49.5, k: 40 }, w = 80, h = 40;
  const where = F.raster(f, view, w, h);
  const n = where[20 * w + 40] - 1;
  near(F.flow(f, n).density, 2 / (0.5 * 0.035), 0.01, 'A/mm²');
  near(F.flow(f, n).loss, (2 / 0.5) ** 2 / f.sheet, 0.02, 'W/mm²');
  const drop = F.valueAt(f, where[20 * w + 79] - 1, f.lost, 40.9, 50) - F.valueAt(f, where[20 * w] - 1, f.lost, 39.1, 50);
  near(Math.abs(drop), (2 * (1.8 / 0.5) * 1.01965) / (58e6 * 35e-6), 0.01, 'V over 1.8 mm');
  near(F.extent([f], 'lost')[1], r.drop.volts, 0.01, 'the most that is lost');
  // At the pads it is a little higher, and at their very corners without a limit.
  const common = F.commonMost([f], 'density') / (2 / (0.5 * 0.035));
  assert.ok(common > 0.98 && common < 2 && F.extent([f], 'density')[1] >= common, `${common}`);
  // Two bands with a line between them, straight across the track.
  const middle = F.valueAt(f, n, f.lost, 40, 50);
  const { pixels, lines } = F.paint(f, where, view, w, h, f.lost, [middle], [[1, 1, 1], [2, 2, 2]], [[9, 9, 9], [9, 9, 9]]);
  assert.deepEqual([pixels[4 * (20 * w + 10)], pixels[4 * (20 * w + 70)]].sort(), [1, 2]);
  assert.ok(lines.length >= 20 && lines.every(([at, level]) => level === 0 && Math.abs((at % w) - 40) <= 1), JSON.stringify(lines.slice(0, 3)));
  const labels = F.placeLabels(lines, w, h, 0.2, [], () => true);
  assert.equal(labels.length, 1, 'one label for one line');
  assert.equal(F.placeLabels(lines, w, h, 0.2, [{ x: 40, y: 20 }, { x: 40, y: 14 }, { x: 40, y: 26 }, { x: 40, y: 32 }, { x: 40, y: 8 }], () => true).length, 0, 'not over what is written there');
});

test('copper on the two sides of a narrow gap keeps its own voltage', { skip }, async () => {
  // There and back with 0.1 mm between: the far end of the loop is on the way.
  const p = fed(project((a, b) => [track('t1', 0.2, [a.x, a.y], [a.x, 62], [5, 62], [5, 50], [75, 50], [75, 50.3], [16, 50.3], [16, 58], [b.x, 58], [b.x, b.y])]), 1);
  const r = await solve(p, { fineness: 0.25 });
  const f = F.unpack(r.fields.find((x) => x.layer === 0), r.step);
  assert.ok(f.shared.size > 50, `${f.shared.size} triangles with a gap`);
  const view = { x: 20, y: 49.8, k: 100 }, w = 400, h = 70;
  const where = F.raster(f, view, w, h);
  const at = (x, y) => F.valueAt(f, where[Math.floor((y - view.y) * view.k) * w + Math.floor((x - view.x) * view.k)] - 1, f.lost, x, y);
  // 103 mm of 0.2 mm wide track lie between the two at x = 23.5.
  for (const [upper, lower] of [[50, 50.3], [50.08, 50.22]]) near(at(23.5, lower) - at(23.5, upper), (103.3 / 0.2) * 1.01965 / (58e6 * 35e-6), 0.02, `V between ${upper} and ${lower}`);
});

/** What went wrong while drawing: a broken overlay is only told of in the console. */
const wrong = [];
const log = console.error;
console.error = (...what) => { wrong.push(what.join(' ')); log(...what); };

const panel = () => $('analysis');
const all = (tag) => panel().querySelectorAll(tag);
const labelled = (name) => all('select').concat(all('input')).find((x) => x.getAttribute('aria-label') === name);
const button = (text) => all('button').find((b) => b.textContent.startsWith(text));
const enter = async (name, value) => { const el = labelled(name); el.value = value; el.dispatch('change'); await new Promise((r) => setTimeout(r, 5)); };
const until = async (ready) => { for (let i = 0; i < 1000 && !ready(); i++) await new Promise((r) => setTimeout(r, 10)); assert.ok(ready()); };
const props = (ref) => state.project.sheets.flatMap((s) => s.parts).find((p) => p.ref === ref).props || {};

function open() {
  setProject(project((a, b) => [track('t1', 0.25, [a.x, a.y], [20, 50], [b.x, b.y])]));
  state.analysis = call('erc', { project: state.project });
  setMode('board');
  shell.menuItems('tools').find((x) => x.label?.startsWith('Voltage drop')).action();
}

test('sources and loads are entered, calculated and undone', { skip }, async () => {
  open();
  assert.ok(panel()?.isConnected);
  button('Calculate').click();
  await until(() => /has no source/.test(panel().textContent) && button('Calculate'));

  await enter('What J1 does', 'source');
  assert.equal(props('J1').supply, '1=5', 'the voltage the net is named after');
  await enter('What R1 does', 'load');
  await enter('Amperes of R1', '1500m');
  assert.equal(props('R1').current, '1=1.5');
  await enter('Amperes of R1', 'a lot');
  assert.equal(props('R1').current, '1=1.5');

  button('Calculate').click();
  await until(() => /lost/.test(panel().textContent) && button('Calculate again'));
  assert.match(panel().textContent, /carries 1\.5 A\. Above 875 mA/);
  assert.match(panel().textContent, /What this rests on.*58 MS\/m.*not from the standard.*rule of thumb/s);
  const legend = $('analysis-legend');
  assert.match(legend.textContent, /Voltage lost on \+5V.*on Top, in mV.*and more.*below/s);
  assert.doesNotMatch(legend.textContent, /changed since|null/);
  button('Current').click();
  assert.match(legend.textContent, /Current density in \+5V.*A\/mm²/s);

  // Three entries, three steps; the result says that it is no longer about this design, until it is again.
  undo();
  assert.equal(props('R1').current, '1=0.1');
  assert.match(panel().textContent, /The design has changed/);
  assert.match(legend.textContent, /changed since/);
  redo();
  assert.doesNotMatch(panel().textContent + legend.textContent, /changed/);
  undo(); undo(); undo();
  assert.ok(!canUndo() && !props('J1').supply && !props('R1').current);

  // Drawn without a hitch.
  await new Promise((r) => setTimeout(r, 300));
  assert.deepEqual(wrong, []);

  // A finding leads to the place.
  redo(); redo(); redo();
  all('button').find((b) => /wide track on Top/.test(b.textContent) && b.className === 'analysis-finding').click();
  assert.deepEqual([...state.pcb.selection], ['t:t1']);
  button('Close').click();
  assert.ok(!panel()?.isConnected && legend.hidden);
});

test('on ground a part gives current back, and the number is a plain one', { skip }, async () => {
  open();
  const net = labelled('Net');
  net.value = 'GND';
  net.dispatch('change');
  await enter('What J1 does', 'source');
  await enter('What U1 does', 'load');
  await enter('Amperes of U1', '0.2');
  assert.deepEqual([props('J1').supply, props('U1').current], ['2=0', '1=-0.2']);
  assert.equal(labelled('Amperes of U1').value, '0.2');
  button('Close').click();
});

test('a result for a project that was closed meanwhile is dropped', { skip }, async () => {
  open();
  await enter('What J1 does', 'source');
  await enter('What R1 does', 'load');
  button('Calculate').click();
  setProject(blankProject());
  await until(() => !$('jobs').children.length);
  assert.ok(!panel()?.isConnected && $('analysis-legend').hidden);
  mutate((p) => { p.name = 'Other'; });
});

// Simulation of the circuit: numbers as people write them, the graph, and the panel from an empty
// circuit to curves, with its undo steps.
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
globalThis.getComputedStyle ||= () => ({ getPropertyValue: () => '#888' });
const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const store = await import('../src/store.js');
const { state, setMode, setProject, undo, redo, canUndo } = store;
const { initEditor } = await import('../src/editor.js');
const S = await import('../src/features/simulation/index.js');
const U = await import('../src/features/simulation/units.js');
const P = await import('../src/features/simulation/plot.js');
const M = await import('../src/features/simulation/marks.js');
const $ = (id) => document.getElementById(id);

if (!skip) await loadCore();
const canvas = Object.assign(new El('canvas'), { clientWidth: 800, clientHeight: 500 });
stage.append(canvas);
initEditor(canvas);
await shell.stylesLoaded();
shell.register({ id: 'base', tools: [{ id: 'select', mode: 'schematic', group: 'a', tip: 'Select' }] });
shell.start();
console.warn = () => {};
const wrong = [];
const log = console.error;
console.error = (...what) => { wrong.push(what.join(' ')); log(...what); };

test('values are read as people write them, and shown with a prefix', () => {
  const cases = [['4.7k', 'Ω', 4700], ['4,7 kΩ', 'Ω', 4700], ['100n', 'F', 1e-7], ['100 nF', 'F', 1e-7], ['2.2 µs', 's', 2.2e-6], ['2.2us', 's', 2.2e-6], ['5', 'V', 5], ['-12 V', 'V', -12], ['−3.3V', 'V', -3.3],
    ['10m', 's', 0.01], ['10 ms', 's', 0.01], ['2M', 'Hz', 2e6], ['2 MHz', 'Hz', 2e6], ['2 mhz', 'Hz', 0.002], ['1e-3', 'A', 0.001], ['1e3', 'Hz', 1000], ['.5', 'V', 0.5], ['50 %', '%', 50], ['-40', '°C', -40], ['85 °C', '°C', 85], ['101', '', 101], ['10 ohm', 'Ω', 10]];
  for (const [text, unit, value] of cases) assert.equal(U.read(text, unit), value, `${text} in ${unit}`);
  for (const [text, unit] of [['a lot', 'V'], ['', 'V'], ['5 kg', 'V'], ['5m', '%'], ['1.2.3', 'V'], ['5 V 3', 'V']]) assert.equal(U.read(text, unit), null, text);
  assert.deepEqual([U.show(0.0047, 'F'), U.show(4799.6, 'Hz'), U.show(-0.0125, 'A'), U.show(0, 'V'), U.show(50.257, '%'), U.show(-45, '°', 3), U.show(0.99999999, 'V'), U.show(null, 'V')], ['4.7 mF', '4.8 kHz', '−12.5 mA', '0 V', '50.26 %', '−45°', '1 V', '–']);
  // What a field shows can be typed back.
  for (const [v, unit] of [[1234567, 'Hz'], [4.7e-9, 'F'], [-0.001234, 'A'], [0, 'V'], [33, '%']]) assert.equal(U.read(U.written(v, unit), unit), v);
  assert.deepEqual(['+5V', '+3V3', '-12V', '/Power/+3.3V', 'VCC', 'OUT1', '+12VA'].map(U.namedVoltage), [5, 3.3, -12, 3.3, null, null, 12]);
});

test('the graph: round ticks, values between points, cursors and zoom', () => {
  assert.deepEqual(P.ticks(0, 5, 5), [0, 1, 2, 3, 4, 5]);
  assert.deepEqual(P.ticks(-0.013, 0.021, 4), [-0.01, 0, 0.01, 0.02]);
  assert.deepEqual(P.ticks(1, 1, 4), []);
  assert.deepEqual(P.decades(10, 1e6), [10, 100, 1e3, 1e4, 1e5, 1e6]);
  assert.deepEqual(P.decades(20, 600), [20, 50, 100, 200, 500]);
  assert.equal(P.valueAt([0, 1, 3], [0, 10, 30], 2), 20);
  assert.equal(P.valueAt([0, 1, 1, 3], [0, 0, 5, 5], 1), 5);
  assert.equal(P.valueAt([3, 1, 0], [30, 10, 0], 2), 20);
  assert.equal(Math.round(P.valueAt([10, 1000], [0, -40], 100, true) * 1e6), -20e6);
  assert.equal(P.valueAt([0, 1], [0, 1], 2), null);

  let told = 0;
  const g = new P.Graph({ changed: () => { told++; } });
  const box = { left: 0, top: 0, width: 1074, height: 200 };
  Object.assign(g.canvas, { clientWidth: 1074, clientHeight: 200, getBoundingClientRect: () => box });
  const data = (last = 10) => ({ x: { label: 'Time', unit: 's', log: false, values: [0, 5, last] }, curves: [{ id: 'a', name: 'a', unit: 'V', values: [0, 1, 0], slot: 0 }] });
  g.set(data());
  const at = (type, x, more = {}) => g.canvas.dispatch(type, { clientX: 62 + x * 100, clientY: 50, button: 0, pointerId: 1, ...more });
  at('pointerdown', 2); at('pointerup', 2);
  at('pointerdown', 7, { shiftKey: true }); at('pointerup', 7, { shiftKey: true });
  assert.deepEqual([g.a, g.b].map((v) => Math.round(v * 1e6) / 1e6), [2, 7]);
  // A cursor can be dragged; a drag elsewhere zooms in.
  at('pointerdown', 2); at('pointermove', 3); at('pointerup', 3);
  assert.equal(Math.round(g.a), 3);
  at('pointerdown', 4); at('pointermove', 6); at('pointerup', 6);
  assert.deepEqual(g.seen.map((v) => Math.round(v * 1e6) / 1e6), [4, 6]);
  // Another result over the same stretch keeps what is seen; one of another length shows all.
  g.set(data());
  assert.ok(g.range && g.a !== null);
  g.zoom(100);
  assert.equal(g.range, null);
  g.set(data(20));
  assert.deepEqual([g.range, g.a, g.b], [null, null, null]);
  g.paint();
  assert.ok(told > 3);
});

const example = () => JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url), 'utf8'));
const begin = (p) => { setProject(p); state.analysis = call('erc', { project: state.project }); setMode('schematic'); };
const panel = () => $('simulation');
const all = (tag) => panel().querySelectorAll(tag);
const labelled = (name) => ['select', 'input', 'textarea'].flatMap(all).find((x) => x.getAttribute('aria-label') === name);
const button = (text) => all('button').find((b) => b.textContent.startsWith(text));
const soon = () => new Promise((r) => setTimeout(r, 5));
const enter = async (name, value) => { const el = labelled(name); assert.ok(el, name); el.value = value; el.dispatch('change'); await soon(); };
const until = async (ready) => { for (let i = 0; i < 2000 && !ready(); i++) await new Promise((r) => setTimeout(r, 10)); assert.ok(ready(), panel()?.textContent); };
const open = () => shell.menuItems('tools').find((x) => x.label?.startsWith('Simulate')).action();
const sim = () => state.project.simulation;

test('the example blinks at the frequency of its note', { skip }, async () => {
  begin(example());
  open();
  assert.ok(panel()?.isConnected);
  assert.match(panel().textContent, /V1.*5 V on \+5V.*OUT.*voltage.*C1 pin 1/s);
  button('Run').click();
  await until(() => button('Run again'));
  const out = S.now().result.signals.find((s) => s.name === 'OUT').measures;
  const formula = 1 / (Math.LN2 * (1e3 + 2 * 47e3) * 10e-6);
  assert.ok(Math.abs(out.frequency / formula - 1) < 0.01, `${out.frequency} Hz, not ${formula}`);
  const values = body.querySelector('.sim-values').textContent;
  assert.match(values, /OUT.*Frequency 1\.51 Hz.*C1 pin 1/s);
  assert.match($('issues-head').textContent, /Signals.*2 signals, up to 5 s/s);
  await new Promise((r) => setTimeout(r, 300));
  assert.deepEqual(wrong, []);

  // A probe that is taken away is an undo step, and the result still holds.
  all('button').find((b) => b.getAttribute('aria-label') === 'Remove OUT').click();
  assert.equal(sim().probes.length, 1);
  assert.doesNotMatch(panel().textContent, /has changed/);
  undo();
  assert.equal(sim().probes.length, 2);
  // Another voltage is another circuit, until it is undone.
  button('V1').click();
  await enter('Voltage', '9 V');
  assert.equal(sim().sources[0].wave.value, 9);
  assert.match(panel().textContent, /The design has changed/);
  await enter('Voltage', 'nine');
  assert.equal(sim().sources[0].wave.value, 9);
  undo();
  assert.doesNotMatch(panel().textContent, /has changed/);
  redo();
  undo();
});

test('without anything set up: what is missing is named, and can be put right from the panel', { skip }, async () => {
  const p = example();
  delete p.simulation;
  begin(p);
  open();
  assert.match(panel().textContent, /Before it can run/);
  assert.ok(button('Run').getAttribute('disabled') !== null, panel().textContent);
  const fix = all('button').find((b) => b.classList.contains('outline') && /5 V/.test(b.textContent));
  assert.ok(fix, panel().textContent);
  fix.click();
  assert.deepEqual([sim().sources.length, sim().sources[0].wave], [1, { kind: 'steady', value: 5 }]);
  assert.ok(button('Run').getAttribute('disabled') === null, panel().textContent);

  // Every kind of run, with settings to begin with.
  for (const [name, kind] of [['Over time', 'time'], ['With other values', 'sweep'], ['At each frequency', 'frequency'], ['Where it settles', 'point']]) {
    button(name).click();
    assert.equal(sim().run.kind, kind);
  }
  assert.deepEqual(sim().run.time, { length: 0.01, fromOff: true });
  assert.deepEqual(sim().run.sweep, { what: sim().sources[0].id, from: 0, to: 5, points: 101 });
  assert.equal(sim().run.frequency.input, sim().sources[0].id);

  // An oscillator does not settle: that is said, with the way on.
  button('Run').click();
  await until(() => button('Look over time'));
  assert.match(panel().textContent, /A circuit that oscillates never settles/);
  // Without the 555 it does.
  button('U1').click();
  await enter('What U1 is calculated as', 'none');
  const u1 = state.project.sheets.flatMap((s) => s.parts).find((x) => x.ref === 'U1');
  assert.equal(u1.props.model, 'none');
  assert.ok(!button('Look over time'));
  button('Run').click();
  await until(() => button('Run again'));
  const nets = S.now().result.point.nets;
  assert.ok(Math.abs(nets.DIS - 5) < 1e-3, JSON.stringify(nets));
  undo();
  assert.ok(!state.project.sheets.flatMap((s) => s.parts).find((x) => x.ref === 'U1').props?.model);

  // The signals of a source: each keeps the height of the one before it.
  const made = sim().sources[0].id;
  if (!labelled('Signal')) button('V1').click();
  for (const [kind, want] of [['sine', { amplitude: 5 }], ['square', { low: 0, high: 5 }], ['step', { to: 5 }], ['points', { points: [[0, 0], [1e-3, 5]] }], ['steady', { value: 5 }]]) {
    await enter('Signal', kind);
    const w = sim().sources.find((s) => s.id === made).wave;
    assert.equal(w.kind, kind);
    for (const [k, v] of Object.entries(want)) assert.deepEqual(w[k], v, `${kind} ${k}`);
  }
  await enter('Signal', 'points');
  await enter('Time and value, a line for each point', '0 0\n1 ms  5 V\n2ms; -3V');
  assert.deepEqual(sim().sources[0].wave.points, [[0, 0], [1e-3, 5], [2e-3, -3]]);
  await enter('Time and value, a line for each point', '1ms 5\n0 0');
  assert.equal(sim().sources[0].wave.points.length, 3);
  let steps = 0;
  while (canUndo()) { undo(); steps++; }
  assert.ok(steps > 10 && !sim()?.sources?.length);
});

test('many parts without a model are one finding, which leads to the first', { skip }, async () => {
  const p = example();
  for (const part of p.sheets.flatMap((s) => s.parts)) if (/^[RC]/.test(part.ref)) part.value = '';
  begin(p);
  open();
  assert.match(panel().textContent, /7 parts have no model and are left out of the simulation: \S+, \S+, \S+, \S+ and 3 more\./);
  button('Choose a model').click();
  assert.match(panel().textContent, /does not say the capacitance/);
  await enter('Capacitance of C1', '10u');
  assert.match(panel().textContent, /6 parts have no model/);
  undo();
});

test('the model of a maker: read from a file, chosen, matched with the pins', { skip }, async () => {
  begin(example());
  open();
  const text = '* made up for this test\n.MODEL RED D(IS=1E-18 N=2 RS=3)\n.SUBCKT LAMP A K\nD1 A K RED\n.ENDS\n';
  const make = document.createElement;
  // The dialog for a file, answered.
  document.createElement = (t) => { const el = make(t); if (t === 'input') el.click = function () { this.files = [{ name: 'lamp.lib', text: async () => text }]; if (this.type === 'file') this.onchange(); else this.dispatch('click'); }; return el; };
  const d1 = check().parts.find((p) => p.ref === 'D1');
  assert.ok(d1);
  if (!labelled('What D1 is calculated as')) button('D1').click();
  button('Load a model').click();
  await soon();
  document.createElement = make;
  assert.match(panel().textContent, /lamp\.lib has 2 models/);
  await enter('Model', 'LAMP');
  button('Use it').click();
  assert.equal(sim().models.LAMP.file, 'lamp.lib');
  assert.match(sim().models.LAMP.text, /RED/);
  const now = check().parts.find((p) => p.ref === 'D1');
  assert.equal(now.status, 'model', JSON.stringify(now));
  assert.match(panel().textContent, /Which pin is which connection of the model/);
  // The pins the other way round, by hand, in one step each.
  const [first, second] = now.pins;
  await enter(`Connection of pin ${first.number} of D1`, second.node);
  await enter(`Connection of pin ${second.number} of D1`, first.node);
  const turned = check().parts.find((p) => p.ref === 'D1').pins;
  assert.deepEqual(turned.map((x) => x.node), [second.node, first.node]);
  undo(); undo();
  undo();
  assert.ok(!sim().models?.LAMP);
});
const check = () => call('spice.check', { project: state.project, config: state.config });

test('source and probe are placed on wires, picked, moved and taken away on the sheet', { skip }, async () => {
  const p = example();
  delete p.simulation;
  begin(p);
  open();
  state.view = { x: 0, y: 0, k: 2 };
  const sheet = store.currentSheet(), key = (w) => `${store.pathKey()}|${w.id}`;
  // The longest wire of a net, as a click close to a pin takes the pin.
  const on = (net) => sheet.wires.filter((w) => state.analysis.netlist.nets[state.analysis.netlist.itemNets[key(w)]]?.name === net).sort((a, b) => Math.hypot(b.x1 - b.x2, b.y1 - b.y2) - Math.hypot(a.x1 - a.x2, a.y1 - a.y2))[0];
  const middle = (w) => [(w.x1 + w.x2) / 2, (w.y1 + w.y2) / 2];
  const a = M.aim(...middle(on('OUT')));
  assert.equal(a.net.name, 'OUT');
  assert.equal(M.netOf(a.at).name, 'OUT');
  assert.equal(M.aim(-5000, -5000), null);
  const press = (w, kind = 'down') => { const [x, y] = Array.isArray(w) ? w : middle(w); return shell.toolPointer(kind, { x, y }); };
  // Ground is no place for a source; the supply is, and its voltage is in its name.
  store.setTool('sim-source');
  press(on('GND'));
  assert.ok(!sim()?.sources?.length);
  press(on('+5V'));
  assert.equal(sim().sources[0].wave.value, 5);
  assert.equal(state.tool, 'select');
  store.setTool('sim-probe');
  press(on('OUT'));
  press(on('OUT'));
  assert.equal(sim().probes.length, 1);
  assert.match(panel().textContent, /OUT.*voltage/s);

  // With the select tool a mark is picked, dragged to another net, and taken away.
  store.setTool('select');
  const spot = middle(on('OUT'));
  assert.equal(press(spot), true);
  press(middle(on('+5V')), 'move');
  press(middle(on('+5V')), 'up');
  assert.equal(M.netOf(sim().probes[0].at).name, '+5V');
  undo();
  assert.equal(M.netOf(sim().probes[0].at).name, 'OUT');
  press(spot); press(spot, 'up');
  assert.equal(shell.toolPress({ key: 'Delete' }), true);
  assert.equal(sim().probes.length, 0);
  undo(); undo(); undo();
  assert.ok(!canUndo() && !sim()?.sources?.length);
  assert.deepEqual(wrong, []);
});

// Finishing touches of the schematic, with the real core: find, print, the flag "Supplied", "do not
// fit" and dragging block pins on the canvas.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage, El } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

const { body, key } = installPage();
globalThis.getComputedStyle = () => ({ getPropertyValue: () => '#888' });
globalThis.ResizeObserver = class { observe() {} };
El.prototype.select = () => {};
// The preview in the inspector asks the canvas for its scale.
const context = El.prototype.getContext;
El.prototype.getContext = function getContext() { return Object.assign(context.call(this), { getTransform: () => ({ a: 1 }) }); };
const saved = [];
URL.createObjectURL = (blob) => { saved.push({ blob }); return 'blob:'; };
URL.revokeObjectURL = () => {};
El.prototype.click = function click() { if (this.download) saved.at(-1).name = this.download; else this.dispatch('click'); };

const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const store = await import('../src/store.js');
const { state, setProject, setMode, goTo, select, undo, redo, canUndo, blankProject, mutate, emit } = store;
const lib = await import('../src/library.js');
const { initEditor, toScreen } = await import('../src/editor.js');
const { initInspector } = await import('../src/panels/inspector.js');
const { partTexts } = await import('../src/render.js');
const { setFitted, leftOut } = await import('../src/panels/fit.js');
const { blockPinPoint, partPins } = await import('../src/geom.js');
const { pinAt, placesFor, grabPin, dragPin } = await import('../src/blockpins.js');
if (!skip) {
  await loadCore();
  await lib.initLibrary();
}
const { show } = await import('../src/features/find/index.js');
const { today } = await import('../src/features/plot/index.js');
await import('../src/features/supplied/index.js');

const stage = Object.assign(new El('main'), { clientWidth: 1000, clientHeight: 700 });
const canvas = Object.assign(new El('canvas'), { clientWidth: 1000, clientHeight: 700, getBoundingClientRect: () => ({ left: 0, top: 0 }), setPointerCapture() {}, hasPointerCapture: () => false });
canvas.id = 'canvas';
body.append(stage);
stage.append(canvas);
initEditor(canvas);
initInspector();
await shell.stylesLoaded();
shell.start();

const wait = (ms = 10) => new Promise((r) => setTimeout(r, ms));
const $ = (id) => document.getElementById(id);
const example = () => JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url)));
const analyse = () => { state.analysis = call('erc', { project: state.project }); emit('analysis'); };
function open(project = example()) {
  setProject(project);
  setMode('schematic');
  analyse();
  shell.refresh();
}
const run = (title) => shell.paletteEntries().find((e) => e.title.startsWith(title)).run();
const type = (input, value) => { input.value = value; input.dispatch('input'); };
const rows = () => $('find').querySelectorAll('.row').map((r) => r.textContent);

// ---- find ----------------------------------------------------------------------------------------------

test('find opens on Ctrl+F, goes to the sheet of what it found and closes again', { skip }, () => {
  open();
  assert.equal($('find'), null, 'not there until it is asked for');
  assert.ok(key({ key: 'f', ctrlKey: true }));
  const input = $('find').querySelector('input');
  type(input, 'r4');
  assert.deepEqual(rows(), ['R4330/LED B']);
  input.dispatch('keydown', { key: 'Enter' });
  assert.deepEqual(state.path, ['blkB']);
  assert.deepEqual([...state.selection].map((id) => store.find(id).item.value), ['330']);
  assert.equal(canUndo(), false, 'looking changes nothing');
  input.dispatch('keydown', { key: 'Escape' });
  assert.equal($('find'), null);
});

test('arrow keys walk through the hits and a net lights up', { skip }, () => {
  open();
  key({ key: 'f', ctrlKey: true });
  const input = $('find').querySelector('input');
  type(input, 'gnd');
  assert.equal(rows().length, 3);
  input.dispatch('keydown', { key: 'ArrowUp' });
  input.dispatch('keydown', { key: 'Enter' });
  assert.deepEqual(state.path, ['blkB'], 'up from the first is the last');
  assert.equal(state.analysis.netlist.nets[state.highlightNet].name, 'GND');
  type(input, 'no such thing');
  assert.match($('find').textContent, /Nothing found for "no such thing"/);
  // What was found follows the drawing.
  type(input, 'r1');
  const before = rows();
  mutate((p) => { p.sheets.find((s) => s.id === 'main').parts.find((x) => x.ref === 'R1').value = '2k2'; });
  analyse();
  assert.notDeepEqual(rows(), before);
  undo();
  input.dispatch('keydown', { key: 'Escape' });
});

test('a net without wires is shown without lighting up another one', { skip }, () => {
  open();
  show({ path: '/', x: 0, y: 0, item: 'nothing', net: 'gone' });
  assert.equal(state.highlightNet, null);
});

// ---- print ---------------------------------------------------------------------------------------------

test('print shows every page, fills in the title block and saves', { skip }, async () => {
  open();
  goTo(['blkA']);
  shell.menuItems('file').find((x) => x.label?.startsWith('Sheets as PDF')).action();
  const dialog = $('plot');
  const picture = () => decodeURIComponent(dialog.querySelector('img').getAttribute('src'));
  const button = (text) => dialog.querySelectorAll('button').find((b) => (b.textContent || b.getAttribute('aria-label')).startsWith(text));
  const change = (label, value) => { const el = dialog.querySelectorAll('select, input').find((s) => s.getAttribute('aria-label') === label); el.value = value; el.dispatch('change'); return el; };
  assert.match(dialog.textContent, /Main \/ LED A · page 2 of 3/, 'it starts with the sheet on screen');
  button('Previous page').click();
  assert.match(dialog.textContent, /Main · page 1 of 3/);
  assert.ok(picture().includes('>Blinky</text>') && picture().includes(`>${today()}</text>`));

  const field = change('Title', ' Two lamps ');
  assert.equal(state.project.meta.title, 'Two lamps');
  assert.ok(picture().includes('>Two lamps</text>'));
  assert.ok(field.isConnected, 'the field stays, so the cursor does too');
  change('Title', '');
  assert.equal('title' in state.project.meta, false);
  undo();
  assert.equal(state.project.meta.title, 'Two lamps');
  undo();
  assert.equal(state.project.meta?.title, undefined);

  change('Size', 'A3');
  assert.match(dialog.textContent, /This sheet is on A3 at/);
  change('Colours', 'mono');
  assert.ok(!picture().includes('#059669'));
  saved.length = 0;
  button('Save as PDF').click();
  button('Save as SVG files').click();
  await wait();
  assert.deepEqual(saved.map((s) => s.name), ['Blinky.pdf', 'Blinky-1-Main.svg', 'Blinky-2-LED_A.svg', 'Blinky-3-LED_B.svg']);
  assert.equal(await saved[0].blob.slice(0, 5).text(), '%PDF-');
  change('Sheets', 'one');
  assert.match(dialog.textContent, /page 2 of 3/);
  assert.ok(button('Save as SVG') && !button('Next page'));
  dialog.close();
});

test('the day is written the same way everywhere', () => {
  assert.equal(today(new Date(2026, 0, 5)), '2026-01-05');
});

// ---- the flag --------------------------------------------------------------------------------------------

test('the flag is placed like a part and settles the check', { skip }, async () => {
  const p = blankProject();
  const chip = { id: 'c', name: 'C', prefix: 'U', units: 1, graphics: [], pins: [{ number: '1', name: 'VIN', x: 0, y: 0, length: 10, dir: 'right', type: 'power_in' }] };
  p.symbols.c = chip;
  p.sheets[0].parts.push({ id: 'p1', symbol: 'c', ref: 'U1', value: 'C', x: 100, y: 100, unit: 1 });
  p.sheets[0].labels.push({ id: 'l1', x: 100, y: 100, rot: 180, text: 'VIN', kind: 'local' });
  open(p);
  const codes = () => state.analysis.issues.map((i) => i.code).sort();
  assert.deepEqual(codes(), ['net-single-pin', 'power-unsupplied']);
  run('Tool: Flag "Supplied"');
  assert.equal(state.toolOpts.symbol.id, 'builtin:Supplied');
  pointer('pointermove', 100, 100);
  pointer('pointerdown', 100, 100);
  const flag = store.currentSheet().parts.at(-1);
  assert.deepEqual([flag.symbol, flag.value, flag.ref, flag.x, flag.y], ['builtin:Supplied', 'Supplied', '#FLG1', 100, 100]);
  analyse();
  assert.deepEqual(codes(), []);
  store.setTool('select');
  // It shows its name, and has nothing to order or to fit.
  assert.deepEqual(partTexts(flag, store.symbolOf(flag), flag.ref).map((t) => t.text), ['Supplied']);
  select([flag.id]);
  await wait(300);
  assert.match($('inspector').textContent, /Supplied/);
  assert.doesNotMatch($('inspector').textContent, /Do not fit|Footprint|Reference/);
  undo();
  assert.equal(store.currentSheet().parts.length, 1);
});

// ---- do not fit --------------------------------------------------------------------------------------------

test('"do not fit" is kept with the part and can be undone', { skip }, async () => {
  open();
  const r1 = () => store.currentSheet().parts.find((p) => p.ref === 'R1');
  select([r1().id]);
  await wait(300);
  const box = () => $('inspector').querySelectorAll('input').find((i) => i.attributes.type === 'checkbox' || i.type === 'checkbox');
  assert.match($('inspector').textContent, /Footprint.*Do not fit/s);
  box().checked = true;
  box().dispatch('change');
  assert.equal(r1().dnp, true);
  assert.ok(call('erc', { project: state.project }).netlist.components.find((c) => c.ref === 'R1').dnp);
  undo();
  assert.equal(r1().dnp, undefined);
});

test('several parts at once, and what is mixed says so', { skip }, () => {
  open();
  const parts = () => store.currentSheet().parts.filter((p) => ['R1', 'R2'].includes(p.ref));
  assert.equal(leftOut(parts()), 'no');
  setFitted(parts().slice(0, 1), false);
  analyse();
  assert.equal(leftOut(parts()), 'mixed');
  setFitted(parts(), false);
  analyse();
  assert.equal(leftOut(parts()), 'yes');
  setFitted(parts(), true);
  assert.ok(parts().every((p) => !('dnp' in p)));
});

test('the units of a device go together, also on another sheet', { skip }, () => {
  const p = blankProject();
  const pin = (number, unit) => ({ number, name: '', x: 0, y: 0, length: 0, dir: 'right', type: 'passive', unit });
  p.symbols.d = { id: 'd', name: 'D', prefix: 'U', units: 2, graphics: [], pins: [pin('1', 1), pin('2', 2)] };
  p.sheets.push({ ...store.blankSheet('s2', 'Two'), parts: [{ id: 'q', symbol: 'd', ref: 'U1', value: 'D', x: 0, y: 0, unit: 2 }] });
  p.sheets[0].blocks.push({ id: 'b', name: 'Two', sheet: 's2', x: 200, y: 0, w: 60, h: 40, pins: [] });
  p.sheets[0].parts.push({ id: 'p', symbol: 'd', ref: 'U1', value: 'D', x: 0, y: 0, unit: 1 });
  open(p);
  setFitted([store.currentSheet().parts[0]], false);
  assert.deepEqual(state.project.sheets.map((s) => s.parts[0].dnp), [true, true]);
  analyse();
  setFitted([store.currentSheet().parts[0]], true);
  assert.deepEqual(state.project.sheets.map((s) => s.parts[0].dnp), [undefined, undefined]);
});

// ---- block pins --------------------------------------------------------------------------------------------

/** A pointer event at a point of the sheet. */
function pointer(event, x, y, more = {}) {
  const [clientX, clientY] = toScreen(x, y);
  canvas.dispatch(event, { clientX, clientY, button: 0, pointerId: 1, ...more });
}

test('dragging a pin on the canvas is one step, and Esc takes it back', { skip }, () => {
  open();
  const block = () => store.currentSheet().blocks[0];
  const start = JSON.stringify(state.project);
  const [x, y] = blockPinPoint(block(), block().pins[0]);
  const drag = (to) => {
    pointer('pointermove', x + 3, y);
    assert.equal(canvas.style.cursor, 'ns-resize');
    pointer('pointerdown', x + 3, y);
    for (let i = 5; i <= to; i += 5) pointer('pointermove', x + 3, y + i);
  };
  drag(10);
  assert.equal(block().pins[0].pos, 20);
  key({ key: 'Escape' });
  assert.equal(JSON.stringify(state.project), start);
  pointer('pointerup', x, y);

  drag(10);
  pointer('pointerup', x, y + 10);
  assert.equal(block().pins[0].pos, 20);
  const moved = JSON.stringify(state.project);
  undo();
  assert.equal(JSON.stringify(state.project), start);
  redo();
  assert.equal(JSON.stringify(state.project), moved);
  undo();

  // Back where it was: nothing to undo.
  drag(10);
  pointer('pointermove', x + 3, y);
  pointer('pointerup', x + 3, y);
  assert.equal(canUndo(), false);
  assert.equal(JSON.stringify(state.project), start);
  // A click is only a click.
  pointer('pointerdown', x + 3, y);
  pointer('pointerup', x + 3, y);
  assert.deepEqual([[...state.selection], canUndo()], [[block().id], false]);
});

test('whatever is around it, a pin that moves connects just what it did', { skip }, () => {
  let seed = 7;
  const random = (n) => { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; return Math.floor((seed / 2 ** 32) * n); };
  const nets = (p) => call('netlist', { project: p }).nets.map((n) => n.nodes.map((x) => `${x.ref}.${x.pin}`).sort().join(' ')).sort();
  let moved = 0, refused = 0;
  for (let round = 0; round < 300; round++) {
    const p = blankProject();
    const pin = { number: '1', name: '', x: 0, y: 0, length: 0, dir: 'right', type: 'passive' };
    p.symbols.r = { id: 'r', name: 'R', prefix: 'R', units: 1, graphics: [], pins: [pin] };
    const names = ['A', 'B', 'C'];
    // Inside, every port has a part of its own, so that the nets of the block pins can be told apart.
    p.sheets.push({
      ...store.blankSheet('in', 'In'),
      labels: names.map((text, i) => ({ id: `i${i}`, x: 0, y: i * 50, rot: 0, text, kind: 'port', dir: 'in' })),
      parts: names.map((_, i) => ({ id: `k${i}`, symbol: 'r', ref: `K${i}`, value: '', x: 0, y: i * 50, unit: 1 })),
    });
    const sheet = p.sheets[0];
    const block = { id: 'b', name: 'In', sheet: 'in', x: 100, y: 0, w: 60, h: 80, pins: names.map((name, i) => ({ name, side: round % 2 ? 'left' : 'top', pos: 10 + i * 20 })) };
    if (round % 2 === 0) Object.assign(block, { x: 0, y: 100, w: 80, h: 60 });
    sheet.blocks.push(block);
    const add = (x1, y1, x2, y2) => { if (x1 !== x2 || y1 !== y2) sheet.wires.push({ id: `w${sheet.wires.length}`, x1, y1, x2, y2 }); };
    for (const q of block.pins) {
      const [x, y] = blockPinPoint(block, q);
      const far = 10 * (1 + random(5));
      const [fx, fy] = round % 2 ? [x - far, y] : [x, y - far];
      if (random(5)) add(x, y, fx, fy);
      if (random(3) === 0) add(fx, fy, ...(round % 2 ? [fx, 10 * random(9)] : [10 * random(9), fy]));
    }
    // Parts and loose wires close by, up to the edge itself.
    const near = () => { const [a, b] = [50 + 5 * random(11), 10 * random(9)]; return round % 2 ? [a, b] : [b, a]; };
    for (let i = 0; i < 6; i++) {
      const [x, y] = near();
      sheet.parts.push({ id: `p${i}`, symbol: 'r', ref: `R${i}`, value: '', x, y, unit: 1 });
      const [a, b] = [near(), near()];
      if (i % 2) add(...a, ...(random(2) ? [a[0], b[1]] : [b[0], a[1]]));
    }
    const before = nets(p);
    const q = block.pins[random(3)];
    const points = [
      ...sheet.parts.flatMap((part) => partPins(part, p.symbols.r).map((e) => ({ x: e.x, y: e.y, kind: 'pin' }))),
      ...block.pins.map((e) => { const [x, y] = blockPinPoint(block, e); return { x, y, kind: 'pin' }; }),
    ];
    const grab = grabPin(sheet, block, q, points);
    for (const pos of placesFor(block, q, random(90), random(90)).slice(0, 4)) {
      const same = JSON.stringify(sheet);
      if (dragPin(grab, pos)) moved++;
      else { refused++; assert.equal(JSON.stringify(sheet), same, `round ${round}: a refused place changes nothing`); }
      assert.deepEqual(nets(p), before, `round ${round}, pin ${q.name} to ${pos}: ${JSON.stringify(sheet.wires)}`);
    }
  }
  assert.ok(moved > 500 && refused > 20, `${moved} moved, ${refused} refused`);
  assert.equal(pinAt({ blocks: [] }, 0, 0), null);
});

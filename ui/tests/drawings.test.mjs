// Lines, shapes, text boxes, tables and pictures on a sheet, with the real core and a schematic of KiCad
// that has every kind: shown, selected, moved, turned, deleted, undone, drawn by hand, and saved.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { startApp } from './app.mjs';
import { El } from './dom.mjs';
import { skip } from './wasm.mjs';

const asked = [];
/** A browser reads the picture later than it is asked for. */
globalThis.Image = class { set src(v) { asked.push(v); setTimeout(() => this.onload?.()); } };

El.prototype.select = () => {};

let page;
if (!skip) ({ page } = await startApp());
globalThis.requestAnimationFrame = (fn) => setTimeout(fn, 1);
globalThis.cancelAnimationFrame = clearTimeout;
// What the start asked to have drawn comes without a frame, by a timer.
if (!skip) await new Promise((r) => setTimeout(r, 300));
const store = await import('../src/store.js');
const { state, setProject, select, undo, redo, find, mutate, serialize, blankProject, currentSheet, openProject, emit } = store;
const { call } = await import('../src/core.js');
const editor = await import('../src/editor.js');
const D = await import('../src/drawings.js');
const { setTool } = store;

const file = (path) => readFileSync(new URL(path, import.meta.url), 'utf8');
const fixture = () => call('import.kicadSchematic', { files: { 'drawings.kicad_sch': file('../../crates/electura-kicad/tests/fixtures/drawings.kicad_sch') }, root: 'drawings.kicad_sch' }).project;
const wait = (ms = 20) => new Promise((r) => setTimeout(r, ms));
const canvas = () => document.getElementById('canvas');
const on = (event, x, y, more = {}) => {
  const [clientX, clientY] = editor.toScreen(x, y);
  for (const fn of canvas().listeners[event]) fn({ clientX, clientY, button: 0, pointerId: 1, detail: 1, preventDefault() {}, ...more });
};
function drag(from, to, more) { on('pointerdown', ...from, more); on('pointermove', ...to, more); on('pointerup', ...to, more); }
const click = (x, y, more) => { on('pointerdown', x, y, more); on('pointerup', x, y, more); };
const ready = () => Object.assign(canvas().parentElement, { clientWidth: 1000, clientHeight: 700 }) && Object.assign(canvas(), { getBoundingClientRect: () => ({ left: 0, top: 0 }), setPointerCapture() {}, hasPointerCapture: () => false, clientWidth: 1000, clientHeight: 700 });
const copy = (x) => JSON.parse(JSON.stringify(x));
const all = () => currentSheet().drawings;
const kinds = () => all().map((d) => d.t);
const inspector = () => document.getElementById('inspector');

test('every kind of drawing of KiCad is there, and is drawn without a complaint', { skip }, async () => {
  ready();
  setProject(fixture());
  assert.deepEqual([...new Set(kinds())].sort(), ['arc', 'box', 'circle', 'curve', 'line', 'picture', 'rect', 'table']);
  assert.ok(editor.fitView() === undefined);
  await wait();
  assert.ok(asked.length >= 2 && asked.every((src) => /^data:image\/(png|jpeg);base64,[A-Za-z0-9+/=]+$/.test(src)));
  const n = asked.length;
  emit('draw');
  await wait();
  assert.equal(asked.length, n, 'a picture is read once');
});

test('drawings can be moved, turned, copied and deleted, and every step undone', { skip }, async () => {
  ready();
  setProject(fixture());
  const before = serialize();
  for (const d of copy(all())) {
    select([d.id]);
    await wait(5);
    assert.match(inspector().textContent, new RegExp(D.KIND_NAMES[d.t]), d.t);
    const was = D.drawingBox(d);
    editor.rotateSelection();
    const turned = D.drawingBox(find(d.id).item);
    const size = (b) => [b.x2 - b.x1, b.y2 - b.y1].map((v) => Math.round(v * 100));
    assert.deepEqual(size(turned), D.canTurn(d) ? size(was).reverse() : size(was), d.t);
    if (D.canTurn(d)) undo();
    editor.duplicateSelection();
    const [id] = state.selection;
    assert.deepEqual([find(id).item.t, Math.round(D.drawingBox(find(id).item).x1 - was.x1)], [d.t, 10]);
    undo();
    select([d.id]);
    editor.deleteSelection();
    assert.equal(find(d.id), null);
    undo();
    assert.deepEqual(find(d.id).item, d, `${d.t} is as it was`);
  }
  assert.equal(serialize(), before);
  redo();
  assert.equal(all().length, JSON.parse(before).sheets[0].drawings.length - 1);
});

test('a click takes a shape by its line, a text box anywhere, and the circuit before both', { skip }, () => {
  ready();
  const p = blankProject('Hits');
  p.sheets[0].drawings = [
    { id: 'd1', t: 'rect', x: 0, y: 0, w: 200, h: 100 },
    { id: 'd2', t: 'box', x: 20, y: 20, w: 60, h: 40, words: { text: 'In a box', size: 5 } },
    { id: 'd3', t: 'rect', x: 120, y: 20, w: 60, h: 40, fill: 'solid', fillColor: '#dbeafe' },
  ];
  p.sheets[0].wires = [{ id: 'w1', x1: 0, y1: 40, x2: 200, y2: 40 }];
  const box = copy(p.sheets[0].drawings[1]);
  setProject(p);
  Object.assign(state.view, { x: -50, y: -50, k: 3 });
  const hit = (x, y) => { select([]); click(x, y); return [...state.selection].join(); };
  assert.equal(hit(100, 0), 'd1');
  assert.equal(hit(100, 80), '', 'the inside of a frame is free');
  assert.equal(hit(30, 50), 'd2');
  assert.equal(hit(150, 50), 'd3', 'a filled one is there all over');
  assert.equal(hit(30, 40), 'w1');
  // Moving is one step, and keeps to the grid.
  drag([30, 50], [61, 92]);
  assert.deepEqual([find('d2').item.x, find('d2').item.y], [50, 60]);
  // Its corner changes the size.
  drag([110, 100], [132, 121]);
  assert.deepEqual([find('d2').item.w, find('d2').item.h], [80, 60]);
  undo();
  undo();
  assert.deepEqual(all()[1], box);
});

test('lines, rectangles and text boxes are drawn with the tool', { skip }, async () => {
  ready();
  setProject(blankProject('Drawn'));
  const before = serialize();
  assert.ok(!before.includes('drawings'), 'a file without drawings does not speak of them');
  Object.assign(state.view, { x: -50, y: -50, k: 3 });
  page.key({ key: 'd' });
  assert.equal(state.tool, 'draw');
  click(0, 0); click(51, 1); click(50, 50);
  page.key({ key: 'Enter' });
  assert.deepEqual(copy(all()[0].pts), [[0, 0], [50, 0], [50, 50]]);
  // Back at the start it is closed.
  click(0, 100); click(50, 100); click(50, 150); click(0, 100);
  assert.deepEqual([all()[1].closed, all()[1].pts.length], [true, 3]);
  // Another tool ends a line, Escape drops it.
  click(0, 0); click(100, 0);
  page.key({ key: 'Escape' });
  assert.equal(all().length, 2);
  assert.equal(state.tool, 'draw');
  setTool('draw', { kind: 'rect' });
  drag([0, 200], [100, 250]);
  drag([0, 200], [2, 202]);
  assert.deepEqual(copy(all()[2]), { id: all()[2].id, t: 'rect', x: 0, y: 200, w: 100, h: 50 });
  assert.equal(all().length, 3, 'a click is no rectangle');
  setTool('draw', { kind: 'box' });
  click(200, 0);
  assert.equal(all()[3].t, 'box');
  assert.equal(state.tool, 'select');
  await wait();
  const text = inspector().querySelector('textarea');
  assert.ok(!inspector().textContent.includes('[object'), 'every field is a field');
  assert.equal(inspector().querySelectorAll('select').length, 7);
  text.value = 'Supply\nof the sensor';
  text.dispatch('change');
  assert.equal(all()[3].words.text, 'Supply\nof the sensor');
  // What was drawn is understood by the core: saved, compared, on paper.
  const kept = JSON.parse(serialize());
  assert.equal(kept.sheets[0].drawings.length, 4);
  assert.match(call('plot.svg', { project: kept }).pages[0].svg, /of the sensor/);
  for (let i = 0; i < 5; i++) undo();
  assert.equal(serialize(), before);
});

test('the circuit does not see drawings', { skip }, () => {
  const p = JSON.parse(file('../examples/blinky.electura'));
  const same = (x) => JSON.stringify([call('erc', { project: x }), call('bom', { project: x })]);
  const before = same(p);
  p.sheets[0].drawings = fixture().sheets[0].drawings;
  p.pictures = fixture().pictures;
  assert.equal(same(p), before);
});

test('pictures are shared by every step back, and go when nothing shows them', { skip }, () => {
  setProject(fixture());
  const { pictures } = state.project;
  assert.ok(Object.keys(pictures).length >= 2);
  const [first] = all().filter((d) => d.t === 'picture');
  mutate((_, sheet) => { sheet.drawings = sheet.drawings.filter((d) => d.picture !== first.picture); });
  assert.ok(!(first.picture in JSON.parse(serialize()).pictures));
  undo();
  assert.equal(state.project.pictures, pictures, 'the same object, not a copy');
  assert.ok(first.picture in JSON.parse(serialize()).pictures);
  // Copied to another project, the picture comes along.
  select([first.id]);
  editor.copySelection();
  openProject(blankProject('Other'));
  editor.paste([0, 0]);
  assert.deepEqual(Object.keys(JSON.parse(serialize()).pictures), [first.picture]);
  undo();
  assert.equal(JSON.parse(serialize()).pictures, undefined);
});

test('what is no picture is never handed to the window', { skip }, async () => {
  ready();
  const p = fixture(), svg = Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"/>').toString('base64');
  for (const id of Object.keys(p.pictures)) p.pictures[id] = { kind: 'png', data: svg };
  p.sheets[0].drawings.push({ id: 'd999', t: 'picture', x: 0, y: 0, w: 10, h: 10, picture: 'gone' });
  const n = asked.length, written = [], context = El.prototype.getContext;
  El.prototype.getContext = function getContext() { return new Proxy(context.call(this), { get: (own, key) => (key === 'fillText' ? (t) => written.push(t) : own[key]) }); };
  setProject(p);
  editor.fitView();
  await wait();
  El.prototype.getContext = context;
  assert.equal(asked.length, n);
  assert.ok(written.includes('picture missing'));
});

test('text is wrapped, tables are ruled and areas hatched as on paper', { skip }, () => {
  const p = fixture();
  const svg = call('plot.svg', { project: p }).pages[0].svg;
  const onPaper = new Set([...svg.matchAll(/<text[^>]*>([^<]*)<\/text>/g)].map((m) => m[1]));
  let lines = 0;
  for (const d of p.sheets[0].drawings.filter((x) => x.t === 'box')) {
    for (const line of D.linesOf(d.words, d.w, d.h).filter((l) => l.trim())) { lines++; assert.ok(onPaper.has(line.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')), line); }
  }
  assert.ok(lines > 5);
  const table = { x: 0, y: 0, cols: [10, 20], rows: [5, 5, 5], border: true, header: true, rowLines: true, colLines: true, cells: [{ span: [2, 1] }, { span: [0, 0] }, {}, { span: [1, 2] }, {}, { span: [0, 0] }] };
  const ruled = D.tableLines(table).map(({ from, to, inner }) => `${from} ${to}${inner ? ' inner' : ''}`);
  assert.deepEqual(ruled, ['0,5 30,5', '0,10 10,10 inner', '10,5 10,15 inner', '0,0 30,0', '30,0 30,15', '30,15 0,15', '0,15 0,0']);
  const square = [[0, 0], [60, 0], [60, 60], [0, 60]];
  assert.deepEqual(D.hatchLines(square, 'hatch').map((l) => l.flat().map(Math.round).join()), ['0,20,20,0', '0,40,40,0', '0,60,60,0', '20,60,60,20', '40,60,60,40']);
});

test('notes keep their looks, and one of several lines is edited beside the sheet', { skip }, async () => {
  // The page of the tests gives every letter the same small width.
  const one = 'one'.repeat(40), p = blankProject('Notes');
  p.sheets[0].texts = [{ id: 't1', x: 0, y: 0, text: one, size: 6.9, color: '#123456', align: 'end' }, { id: 't2', x: 0, y: 50, text: 'two\nlines', size: 5 }];
  setProject(p);
  assert.ok(D.noteBox(p.sheets[0].texts[0]).x2 === 0);
  select(['t1']);
  await wait();
  const [size, color] = inspector().querySelectorAll('select');
  assert.ok(size.textContent.includes('6.9') && color.textContent.includes('#123456'));
  editor.rotateSelection();
  const t = find('t1').item;
  assert.equal(t.rot, 270);
  const b = D.noteBox(t);
  assert.ok(b.y2 - b.y1 > b.x2 - b.x1);
  undo();
  assert.deepEqual(find('t1').item, { id: 't1', x: 0, y: 0, text: one, size: 6.9, color: '#123456', align: 'end' });
});

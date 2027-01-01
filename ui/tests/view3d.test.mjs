// The 3D view: the camera, what lies under the pointer, and the panel from the menu to the undo step.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { El, installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

const page = installPage();
const { body } = page;
const stage = new El('div');
stage.id = 'stage';
body.append(stage);
Object.assign(globalThis, { ResizeObserver: class { observe() {} }, getComputedStyle: () => ({ getPropertyValue: () => '#0e1014' }) });
// Everything the view asks of the graphics card succeeds; what it loads and draws is counted.
const gl = { drawn: 0, loaded: 0 };
El.prototype.getContext = (kind) => (kind !== 'webgl2' ? null : new Proxy({}, {
  get: (_, key) => ({
    getShaderParameter: () => true, getProgramParameter: () => true, isContextLost: () => false,
    drawElements: () => { gl.drawn++; }, bufferData: (_t, data) => { gl.loaded += data.byteLength; },
  })[key] ?? (/^[A-Z_0-9]+$/.test(String(key)) ? 1 : () => ({})),
}));
El.prototype.getBoundingClientRect = () => ({ left: 0, top: 0 });
Object.defineProperty(El.prototype, 'clientWidth', { value: 800, configurable: true });
Object.defineProperty(El.prototype, 'clientHeight', { value: 600, configurable: true });

const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const { state, setMode, setProject, selectBoard, undo, mutate, showConfiguration } = await import('../src/store.js');
const { Camera, FROM } = await import('../src/features/view3d/camera.js');
const { bytes, decode, boxOf, pick } = await import('../src/features/view3d/scene.js');
const { Renderer } = await import('../src/features/view3d/render.js');
const view = await import('../src/features/view3d/index.js');
const { compose, modelOf } = await import('../src/features/view3d/models.js');
const { addModel } = await import('../src/kicad/index.js');
if (!skip) await loadCore();
await shell.stylesLoaded();
shell.start();
console.warn = () => {};

const near = (a, b, by = 1e-6) => a.forEach((v, i) => assert.ok(Math.abs(v - b[i]) <= by, `${a}, not ${b}`));
const until = async (ready) => { for (let i = 0; i < 400 && !ready(); i++) await new Promise((r) => setTimeout(r, 10)); assert.ok(ready(), 'it never came'); };

test('from above the board looks as it is drawn, from below as if turned over like a page', () => {
  const c = Object.assign(new Camera(), { width: 800, height: 600 });
  Object.assign(c, FROM.above);
  let [x, y] = c.project([10, 5, 0]);
  assert.ok(x > 400 && y < 300, 'right and up');
  Object.assign(c, FROM.below);
  [x, y] = c.project([10, 5, 0]);
  assert.ok(x < 400 && y < 300, 'left and still up');
});

test('the matrix, the projection and the line of sight agree', () => {
  const c = Object.assign(new Camera(), { width: 800, height: 600, target: [20, 10, 1], turn: 33, tilt: 25, distance: 80, box: [[0, -30, -3], [50, 30, 12]] });
  const p = [31, -4, 6];
  const m = c.matrix();
  const clip = [0, 1, 2, 3].map((r) => m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r]);
  const [x, y] = c.project(p);
  near([(clip[0] / clip[3] + 1) * 400, (1 - clip[1] / clip[3]) * 300], [x, y], 1e-2);
  assert.ok(Math.abs(clip[2]) < clip[3], 'between the near and the far plane');
  const { from, dir } = c.ray(x, y);
  const t = (p[2] - from[2]) / dir[2];
  near(from.map((v, k) => v + dir[k] * t), p, 1e-6);
});

test('zooming keeps the place under the pointer, fitting shows all of it', () => {
  const box = [[0, -40, -3], [60, 0, 15]];
  const c = Object.assign(new Camera(), { width: 800, height: 600, box });
  for (const from of Object.values(FROM)) {
    Object.assign(c, c.fitting(box, from));
    const seen = [0, 1, 2, 3, 4, 5, 6, 7].map((i) => c.project([0, 1, 2].map((k) => box[(i >> k) & 1][k])));
    assert.ok(seen.every(([x, y]) => x > 0 && x < 800 && y > 0 && y < 600), JSON.stringify(seen));
    assert.ok(seen.some(([x, y]) => x < 100 || x > 700 || y < 75 || y > 525), 'and fills the window');
  }
  Object.assign(c, FROM.above, { target: [30, -20, 0] });
  const at = c.ray(700, 100), on = at.from.map((v, k) => v - (at.dir[k] * at.from[2]) / at.dir[2]);
  c.zoom(0.5, 700, 100);
  near(c.project(on), [700, 100], 1e-6);
  c.orbit(0, 9999);
  assert.equal(c.tilt, 90, 'it does not tip over');
  const a = { target: [0, 0, 0], turn: 170, tilt: 0, distance: 10 };
  c.between(a, { ...a, turn: -170 }, 0.5);
  assert.equal(c.turn, 180, 'the shorter way round');
});

test('the first thing on the line of sight is picked, and not through the board', () => {
  // A square 2 x 2 at z = 5 over (10, 10), and one under the board at z = -1.
  const square = (x, y, z) => [x, y, z, x + 2, y, z, x + 2, y + 2, z, x, y + 2, z];
  const mesh = { points: new Float32Array([...square(9, 9, 5), ...square(9, 9, -1)]), triangles: new Uint32Array([0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7]) };
  const parts = [{ ref: 'A', triangles: [0, 2], points: [0, 4] }, { ref: 'B', triangles: [2, 4], points: [4, 8] }].map((p) => ({ ...p, box: boxOf(mesh.points, ...p.points) }));
  const board = { thickness: 1.6, outline: [[0, 0], [30, 0], [30, -30], [0, -30]], cutouts: [[[20, -20], [25, -20], [25, -25], [20, -25]]] };
  const down = (x, y, b = board, list = parts) => pick({ from: [x, y, 50], dir: [0, 0, -1] }, list, mesh, b);
  assert.equal(down(10, 10).part.ref, 'A');
  assert.equal(down(10, 10, board, [parts[1]]).part, null, 'B is behind the board');
  assert.equal(down(10, 10, null, [parts[1]]).part.ref, 'B');
  near(down(5, 5).at, [5, 5, 1.6]);
  assert.equal(down(22, 22), null, 'through the cut-out');
  assert.equal(down(50, 50), null);
});

test('base64 and meshes', () => {
  assert.deepEqual([...bytes(Buffer.from([0, 255, 7]).toString('base64'))], [0, 255, 7]);
  const of = (typed) => Buffer.from(typed.buffer).toString('base64');
  const m = decode({ points: of(new Float32Array([1, 2, 3])), normals: of(new Int8Array([0, 0, -127])), materials: of(new Uint8Array([5])), triangles: of(new Uint32Array([0, 0, 0])) });
  assert.deepEqual([[...m.points], [...m.looks], [...m.triangles]], [[1, 2, 3], [0, 0, 129, 5], [0, 0, 0]]);
});

test('copies of a model stand where the core says, also turned, stretched and mirrored', () => {
  const body = { points: new Float32Array(9), looks: new Uint8Array(12), triangles: new Uint32Array([0, 1, 2]) };
  const model = { points: new Float32Array([0, 0, 0, 2, 0, 0, 0, 1, 0]), normals: new Int8Array([0, 0, 127, 0, 90, 90, 0, 0, 127]), colors: new Uint8Array([0, 0, 1]), triangles: new Uint32Array([0, 1, 2]), palette: [[10, 20, 30], [210, 209, 199]] };
  const parts = [{ ref: 'A', points: [0, 3], triangles: [0, 1] }, { ref: 'B', models: [{ file: 'm', at: [0, 1, 0, -1, 0, 0, 0, 0, 1, 5, 6, 7] }, { file: 'm', at: [1, 0, 0, 0, 1, 0, 0, 0, -2, 0, 0, 0] }] }, { ref: 'C', models: [{ file: 'not there', at: [] }] }];
  const materials = [{ color: [0, 0, 0], metal: false }];
  const all = compose(body, parts, materials, (f) => (f === 'm' ? model : null));
  assert.deepEqual([parts[1].points, parts[1].triangles, parts[2].points], [[3, 9], [1, 3], [9, 9]]);
  near([...all.points.slice(9, 18)], [5, 6, 7, 5, 8, 7, 4, 6, 7]);
  assert.deepEqual([...all.triangles], [0, 1, 2, 3, 4, 5, 6, 8, 7], 'the mirrored one runs the other way');
  const normal = (i) => [...new Int8Array(all.looks.buffer, i * 4, 3)];
  assert.deepEqual([normal(3), normal(4), normal(6)], [[0, 0, 127], [-90, 0, 90], [0, 0, -127]]);
  near(normal(7), [0, 114, -57], 1);
  assert.deepEqual(materials.slice(1), [{ color: [10, 20, 30], metal: false }, { color: [210, 209, 199], metal: true }]);
  assert.deepEqual([all.looks[3 * 4 + 3], all.looks[5 * 4 + 3]], [1, 2]);
});

// ---- in the window -----------------------------------------------------------------------------------------

function example() {
  const project = call('board.sync', { project: JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url))) }).project;
  project.board.outline = [[0, 0], [100, 0], [100, 60], [0, 60]];
  project.board.components.forEach((c, i) => Object.assign(c, { x: 8 + 8 * i, y: 12, rot: 0 }));
  Object.assign(project.board.components.find((c) => c.ref === 'U1'), { x: 40, y: 40 });
  project.configurations = [{ id: 'c0', name: 'Full' }, { id: 'c1', name: 'Bare', fitted: { [project.board.components.find((c) => c.ref === 'U1').source]: false } }];
  return project;
}
const panel = () => document.getElementById('view3d-panel');
const root = () => document.getElementById('view3d');
const click = (text) => panel().all().find((x) => x.tagName === 'BUTTON' && x.textContent.includes(text)).click();
const key = (k, more = {}) => page.key({ key: k, stopImmediatePropagation() {}, ...more });

test('it opens over the board, follows the project and leaves nothing behind', { skip }, async () => {
  setProject(example());
  shell.menuItems('tools').find((x) => x.label === '3D view').action();
  assert.equal(state.mode, 'board');
  assert.equal(root().hidden, false);
  const before = gl.loaded;
  await until(() => gl.loaded > before && root().querySelector('.view3d-message').hidden);
  await until(() => gl.drawn > 3);
  assert.match(panel().textContent, /Nothing collides/);

  mutate((p) => { Object.assign(p.board.components.find((c) => c.ref === 'C1'), { x: 43.8, y: 43.8 }); });
  assert.match(panel().textContent, /1 Collision/);
  assert.match(panel().textContent, /C1 and U1 stand in the same place/);
  click('C1 and U1');
  assert.deepEqual([...state.pcb.selection].sort(), ['c:C1', 'c:U1']);
  await until(() => root().querySelector('.view3d-labels').textContent.includes('C1 × U1'));
  undo();
  assert.match(panel().textContent, /Nothing collides/);
  view.close();
  assert.equal(root().hidden, true);
  assert.equal(panel(), null);
});

test('a height is entered for a part, and undone', { skip }, () => {
  setProject(example());
  view.open();
  const height = () => { const p = view.bodies().parts.find((x) => x.ref === 'C1'); return [p.height, p.basis]; };
  assert.deepEqual(height(), [1.25, 'usual']);
  selectBoard(['c:C1']);
  const field = panel().all().find((x) => x.dataset.height === 'C1');
  field.value = '2,5 mm';
  field.dispatch('change');
  assert.deepEqual(height(), [2.5, 'given']);
  view.setHeight('C1', 'tall');
  assert.deepEqual(height(), [2.5, 'given'], 'no height, no change');
  view.setHeight('C1', '');
  assert.deepEqual(height(), [1.25, 'usual']);
  undo();
  undo();
  assert.deepEqual(height(), [1.25, 'usual']);
  view.close();
});

/** A block of 10 x 8 mm, written as a STEP file by the core. */
function block(thickness) {
  const project = example();
  Object.assign(project.board, { outline: [[-5, -4], [5, -4], [5, 4], [-5, 4]], components: [], tracks: [], vias: [], zones: [] });
  project.board.stackup.thickness = thickness;
  return call('export.step', { project }).text;
}

test('a model of one\'s own takes the place of the body, in the picture and in the STEP file, and can be undone', { skip }, async () => {
  setProject(example());
  view.open();
  const part = () => view.bodies().parts.find((x) => x.ref === 'C1');
  const footprint = part().footprint, before = part().height;
  await until(() => !modelOf('block.step') && !part().models);
  await addModel('block.step', block(3));
  view.setModels(footprint, [{ file: 'block.step', offset: [0, 0, 0.5] }]);
  await until(() => part().models);
  assert.deepEqual([part().height, part().basis], [3.5, 'model']);
  const [a, b] = part().box;
  near([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [10, 8, 3], 1e-4);
  selectBoard(['c:C1']);
  assert.match(panel().textContent, /block\.step is shown/);
  const field = panel().all().find((x) => x.dataset.place === 'offset2');
  field.value = '1,5';
  field.dispatch('change');
  assert.equal(part().height, 4.5);

  const saved = [];
  globalThis.Blob = class extends Blob { constructor(data, o) { super(data, o); saved.push(data[0]); } };
  click('Export STEP');
  await until(() => saved.some((t) => typeof t === 'string' && t.startsWith('ISO-10303-21')));
  assert.match(saved.find((t) => typeof t === 'string' && t.startsWith('ISO')), /'Circuit board, 3 mm'/, 'the file of the model is in it');

  click('Simple body');
  assert.deepEqual([part().models, part().height], [undefined, before]);
  assert.match(panel().textContent, /None: a simple body/);
  click('Reset');
  assert.equal(state.project.footprints[footprint].models, undefined);
  for (let i = 0; i < 4; i++) undo();
  assert.equal(part().height, before);
  view.setModels(footprint, [{ file: 'lost.step' }]);
  await until(() => /lost\.step is not on this computer/.test(panel().textContent));
  assert.equal(part().height, before);
  view.close();
});

test('a configuration shows what it fits', { skip }, () => {
  setProject(example());
  view.open();
  assert.ok(view.bodies().parts.some((p) => p.ref === 'U1'));
  showConfiguration('c1');
  assert.ok(!view.bodies().parts.some((p) => p.ref === 'U1'));
  assert.match(panel().textContent, /1 component not fitted/);
  view.close();
});

test('another layout takes the place of the one on screen, whole', { skip }, async () => {
  const project = JSON.parse(readFileSync(new URL('../examples/configurations.electura', import.meta.url)));
  setProject(project);
  view.open();
  const c1 = () => { const [a, b] = view.bodies().parts.find((p) => p.ref === 'C1').box; return [(a[0] + b[0]) / 2, -(a[1] + b[1]) / 2]; };
  near(c1(), [28.75, 6], 0.1);
  const first = view.bodies().parts.length;
  await until(() => root().querySelector('.view3d-foot').textContent.includes('Drag to turn'));
  assert.ok(showConfiguration(project.configurations[2].id));
  near(c1(), [3.5, 11.75], 0.1);
  assert.equal(view.bodies().parts.length, first - 4);
  assert.match(panel().textContent, /4 components not fitted/);
  const before = gl.loaded;
  await until(() => gl.loaded > before && root().querySelector('.view3d-foot').textContent.includes('Drag to turn'));
  assert.equal(root().hidden, false, 'the view stays open');
  view.setHeight('C1', '3');
  assert.equal(view.bodies().parts.find((p) => p.ref === 'C1').height, 3);
  near(c1(), [3.5, 11.75], 0.1);
  view.close();
});

test('keys of tools that cannot be seen do nothing, Esc goes back', { skip }, () => {
  setProject(example());
  setMode('board');
  view.open();
  let stopped = 0;
  const press = (k, more) => { stopped = 0; key(k, { stopImmediatePropagation() { stopped++; }, ...more }); return stopped > 0; };
  assert.deepEqual(['t', 'v', 'r', 'Delete', 'F5'].map((k) => press(k)), [true, true, false, false, false]);
  assert.equal(press('z', { metaKey: true }), false);
  selectBoard(['c:C1']);
  press('Escape');
  assert.deepEqual([state.pcb.selection.size, root().hidden], [0, false]);
  press('Escape');
  assert.equal(root().hidden, true);
  assert.equal(press('t'), false, 'closed, it takes no keys');
});

test('without WebGL 2 it says so', () => {
  assert.throws(() => new Renderer({ getContext: () => null }), /WebGL 2/);
});

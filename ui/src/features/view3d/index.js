// The board in three dimensions: it lies over the board editor, follows every change, shows which
// components are in each other's way, and writes the STEP file. The shapes come from the core
// (`solid.*`); camera.js, scene.js and render.js turn them into a picture.

import { register, style, refresh, showPanel, helpButton } from '../../shell.js';
import { state, on, setMode, setBoardTool, selectBoard, findBoard, replaceProject, layoutInView, mutate, currentTab } from '../../store.js';
import { h, icon, toast, fail } from '../../ui.js';
import { call } from '../../core.js';
import { startJob } from '../../jobs.js';
import { nextFrame } from '../../frame.js';
import { saveTextFile, openTextFile, confirm } from '../../platform.js';
import { outlineOf, cutoutsOf } from '../../board/shape.js';
import { addModel, hasOwnModel, modelText, onLibraries } from '../../kicad/index.js';
import { Camera, FROM } from './camera.js';
import { around, boxOf, decode, pick } from './scene.js';
import { Renderer } from './render.js';
import * as models from './models.js';

style(new URL('./view3d.css', import.meta.url));

/** What can be hidden, and which meshes of the core belong to it. */
const SHOWN = [['parts', 'Components'], ['silk', 'Silkscreen'], ['mask', 'Solder mask'], ['copper', 'Copper'], ['board', 'Board']];
/** Numbers of materials in the core's list that need a treatment of their own. */
const LAMINATE = 0, MASK = 1, MASK_ON_COPPER = 2;
const RED = { color: [255, 48, 40], part: 0.68 }, AMBER = { color: [255, 196, 40], part: 0.85, ghost: true }, BLUE = { color: [79, 140, 255], part: 0.58 };
/** More labels than this would hide the board. */
const LABELS = 24;
const SPECIAL = { Escape: 1, f: 1, '+': 1, '=': 1, '-': 1, 1: 1, 2: 1, 3: 1, ArrowLeft: 1, ArrowRight: 1, ArrowUp: 1, ArrowDown: 1 };
/** Keys of the board editor that work on the selection, which is to be seen here as well. */
const EDITING = new Set(['r', 'x', 'l', 'delete', 'backspace']);

const now = { open: false, fit: false, hidden: new Set(), building: false, waiting: false, error: null, from: 'angle' };
const camera = new Camera();
let ui = null;
let renderer = null;
/** The parts as the core has them, for one revision and configuration of the project. */
let known = { rev: -1, seen: null, models: -1, data: null };
let shape = null; // { thickness, box, mesh } of what is drawn
let opened = 0;
let asked = null;
let flight = null;

const natural = (a, b) => a.localeCompare(b, 'en', { numeric: true });
const request = () => ({ project: state.project, ...(state.config ? { config: state.config } : {}) });
/** Which board is on screen, and with which components. */
const seen = () => `${state.config}|${layoutInView()}`;
const plural = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;
const mm = (v) => `${Number(v.toFixed(2))} mm`;

// ---- what there is to see -----------------------------------------------------------------------------

/** The board of the configuration in view. */
const board = () => state.project.board;

/** Bodies and collisions: { parts, collisions, notFitted, thickness, mesh, materials } or { error }. */
export function bodies() {
  if (known.rev !== state.rev || known.seen !== seen() || known.models !== models.version) {
    let data;
    try {
      data = withModels();
      data.mesh = models.compose(decode(data.mesh), data.parts, data.materials);
      for (const p of data.parts) p.box = boxOf(data.mesh.points, ...p.points);
    } catch (err) {
      data = { error: String(err?.message || err), parts: [], collisions: [], files: [], tooMuch: [], notFitted: [], thickness: 1.6, mesh: null, materials: known.data?.materials || [] };
    }
    known = { rev: state.rev, seen: seen(), models: models.version, data };
  }
  return known.data;
}

/** What the core says, with the models that have been read in the place of simple bodies. */
function withModels() {
  const ask = ({ sizes, left }) => ({ ...call('solid.parts', { ...request(), mesh: true, sizes }), tooMuch: left });
  const data = ask(models.sizes());
  const used = new Map();
  for (const m of data.parts.flatMap((p) => p.models || [])) used.set(m.file, (used.get(m.file) || 0) + 1);
  const fits = models.sizes(used);
  return fits.left.length ? ask(fits) : data;
}

/** Read the models the board asks for; the picture follows as they come in. */
function fetchModels() {
  void models.load(bodies().files, () => { if (now.open) { showBodies(); say(); drawPanel(); } }).catch((err) => { if (now.open) fail(err); });
}

const collided = () => new Set(bodies().collisions.flatMap((c) => [c.a, c.b]));
/** Of every two that collide the smaller one, which may well be inside the other: it shows through. */
function buried() {
  const size = new Map(bodies().parts.map((p) => [p.ref, p.box[1].reduce((v, x, k) => v * (x - p.box[0][k]), 1)]));
  return new Set(bodies().collisions.map((c) => (size.get(c.a) < size.get(c.b) ? c.a : c.b)));
}
const chosen = () => new Set([...state.pcb.selection].filter((k) => k.startsWith('c:')).map((k) => k.slice(2)));

function whole() {
  const { parts } = bodies();
  const flat = shape?.box || edges();
  let box = flat ? [[flat[0], flat[1], 0], [flat[2], flat[3], shape?.thickness ?? 1.6]] : null;
  for (const p of parts) box = box ? around(box, p.box) : p.box;
  return box || [[0, 0, 0], [50, 50, 2]];
}

/** The box around the outline, y up: known before the board has been built. */
function edges() {
  if ((board()?.outline?.length || 0) < 3) return null;
  const pts = outlineOf(board());
  const xs = pts.map((p) => p[0]), ys = pts.map((p) => -p[1]);
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

// ---- building -----------------------------------------------------------------------------------------

/** Bring the picture in step with the project: bodies at once, the board as soon as it is built. */
function update() {
  if (!now.open) return;
  tell('');
  showBodies();
  if (now.fit) { now.fit = false; look('angle'); }
  fetchModels();
  void build();
}

function showBodies() {
  const { mesh, parts } = bodies();
  if (renderer) {
    const owners = mesh && new Uint32Array(mesh.points.length / 3);
    parts.forEach((p, i) => owners.fill(i + 1, p.points[0], p.points[1]));
    renderer.load('parts', mesh, owners);
  }
  camera.box = whole();
  tint();
}

/** Take the board out of the picture; the components stay. */
function dropBoard() {
  for (const name of ['laminate', 'copper', 'covered', 'inner', 'mask', 'silk']) renderer?.drop(name);
  shape = null;
}

async function build() {
  if (!renderer) return;
  // One at a time: what came in meanwhile is built after this one.
  if (now.building) { now.waiting = true; return; }
  now.building = true;
  const at = opened, rev = state.rev, what = seen();
  say();
  try {
    const { result } = await startJob('solid.board', request()).done;
    if (at !== opened || !now.open) return;
    // An older state is still nearer to the truth than the one before it.
    if (what === seen()) {
      for (const [name, m] of Object.entries(result.layers)) renderer.load(name, decode(m));
      shape = result;
      now.error = null;
      camera.box = whole();
      draw();
    }
    now.waiting ||= rev !== state.rev || what !== seen();
  } catch (err) {
    if (at !== opened) return;
    now.error = String(err?.message || err);
    dropBoard();
    draw();
  } finally {
    now.building = false;
    say();
    if (now.waiting && now.open) {
      now.waiting = false;
      void build();
    }
  }
}

// ---- drawing ------------------------------------------------------------------------------------------

function tint() {
  if (!renderer) return;
  const bad = collided(), mine = chosen(), through = buried();
  // The colour of a collision stays when a part is selected: that is what the label says.
  renderer.tint([null, ...bodies().parts.map((p) => (through.has(p.ref) ? AMBER : bad.has(p.ref) ? RED : mine.has(p.ref) ? BLUE : null))]);
  draw();
}

function draw() {
  if (!now.open) return;
  asked?.();
  asked = nextFrame(paint);
}

/** Colour of the drawing area in this theme, as [red, green, blue]. */
function background() {
  const m = /^#(..)(..)(..)$/.exec(getComputedStyle(document.documentElement).getPropertyValue('--sch-bg').trim());
  return m ? m.slice(1).map((v) => parseInt(v, 16)) : [128, 128, 128];
}

function paint() {
  asked = null;
  if (!now.open) return;
  if (flight) {
    const t = Math.min(1, (performance.now() - flight.start) / 320);
    camera.between(flight.from, flight.to, t);
    if (t >= 1) flight = null;
  }
  Object.assign(camera, { width: ui.canvas.clientWidth || 1, height: ui.canvas.clientHeight || 1 });
  const shows = (k) => !now.hidden.has(k);
  if (renderer) {
    const names = [
      shows('board') || shows('copper') ? 'laminate' : null, // the walls of plated holes are in it
      ...(shows('copper') ? ['copper', shows('mask') ? null : 'covered', shows('board') ? null : 'inner'] : []),
      shows('mask') ? 'mask' : null, shows('silk') ? 'silk' : null, shows('parts') ? 'parts' : null,
    ].filter(Boolean);
    let materials = bodies().materials;
    // Without copper there is nothing for the mask to show through.
    if (!shows('copper') && materials.length) materials = materials.map((m, i) => (i === MASK_ON_COPPER ? materials[MASK] : m));
    renderer.draw(camera, names, materials, shows('board') ? [] : [LAMINATE], background());
  }
  drawLabels();
  if (flight) draw();
}

/** Names of what is selected and marks where components collide. Colour alone would not be enough. */
function drawLabels() {
  const { parts, collisions } = bodies();
  const out = [];
  if (!now.hidden.has('parts')) {
    const z = (c) => (c.z[0] + c.z[1]) / 2;
    for (const c of collisions) out.push({ at: [c.x, -c.y, z(c)], text: `${c.a} × ${c.b}`, bad: c });
    const mine = chosen();
    for (const p of parts) {
      if (!mine.has(p.ref)) continue;
      const top = p.side === 'bottom' ? p.box[0][2] : p.box[1][2];
      out.push({ at: [(p.box[0][0] + p.box[1][0]) / 2, (p.box[0][1] + p.box[1][1]) / 2, top], text: p.ref });
    }
  }
  const list = [];
  for (const l of out) {
    const xy = camera.project(l.at);
    // One label over another can be read no more; the first is the more important one.
    const covered = xy && list.some((o) => Math.abs(o.xy[1] - xy[1]) < 22 && Math.abs(o.xy[0] - xy[0]) < (o.text.length + l.text.length) * 4 + 16);
    if (xy && !covered && list.length < LABELS) list.push({ ...l, xy });
  }
  const key = list.map((l) => l.text).join('|');
  if (ui.labels.dataset.key !== key) {
    ui.labels.dataset.key = key;
    ui.labels.replaceChildren(...list.map((l) => (l.bad
      ? h('button', { class: 'view3d-label bad', title: l.bad.message, onclick: () => goTo(l.bad) }, h('b', {}, '!'), l.text)
      : h('span', { class: 'view3d-label' }, l.text))));
  }
  list.forEach((l, i) => { ui.labels.children[i].style.transform = `translate(${l.xy[0].toFixed(1)}px, ${l.xy[1].toFixed(1)}px) translate(-50%, calc(-100% - 6px))`; });
}

/** What is going on, over the picture. */
function say() {
  if (!ui) return;
  const { error, parts } = bodies();
  const empty = (board()?.outline?.length || 0) < 3;
  ui.message.textContent = ui.broken || (empty ? 'The board has no outline yet. Draw one, or update the board from the schematic.' : error || now.error || (now.building && !shape ? 'Building the board…' : ''));
  ui.message.hidden = !ui.message.textContent;
  ui.about.textContent = now.building && shape ? 'Updating…' : models.isLoading() ? 'Reading the 3D models…' : parts.length ? 'Drag to turn · right button to move · wheel to zoom' : 'No component has been placed on the board yet';
}

// ---- moving about -------------------------------------------------------------------------------------

const calm = () => !!globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches;

function flyTo(place) {
  flight = calm() ? null : { from: camera.place(), to: place, start: performance.now() };
  if (!flight) Object.assign(camera, place);
  draw();
}

function look(from) {
  now.from = from;
  flyTo(camera.fitting(whole(), FROM[from]));
  drawBar();
}

/** The user moves the view by hand. */
function moved(fn) {
  flight = null;
  fn();
  if (now.from && ['turn', 'tilt'].some((k) => camera[k] !== FROM[now.from][k])) { now.from = null; drawBar(); }
  draw();
}

/** Go to a collision: both components selected, from low enough to see the height. */
function goTo(c) {
  selectBoard([`c:${c.a}`, `c:${c.b}`].filter((k) => findBoard(k)));
  const { parts, mesh } = bodies();
  const two = parts.filter((p) => p.ref === c.a || p.ref === c.b);
  const at = [c.x, -c.y, (c.z[0] + c.z[1]) / 2];
  const places = [0, 45, -45, 90, -90, 135, -135, 180].map((turn) => camera.fitting(two.map((p) => p.box).reduce(around), { turn: FROM.angle.turn + turn, tilt: at[2] < 0 ? -24 : 24 }, 0.6));
  // From where nothing else stands in front of them.
  const free = places.find((place) => {
    const from = Object.assign(new Camera(), place).eye();
    const first = pick({ from, dir: at.map((v, k) => v - from[k]) }, parts, mesh, null)?.part;
    return !first || two.includes(first);
  });
  now.from = null;
  drawBar();
  flyTo(free || places[0]);
}

function under(e) {
  const r = ui.canvas.getBoundingClientRect();
  const b = board();
  const solid = b && !now.hidden.has('board') && b.outline?.length > 2 ? { thickness: bodies().thickness, outline: outlineOf(b), cutouts: cutoutsOf(b) } : null;
  const { parts, mesh } = bodies();
  return pick(camera.ray(e.clientX - r.left, e.clientY - r.top), now.hidden.has('parts') ? [] : parts, mesh, solid);
}

const HOW = { model: 'as in its 3D model', given: 'as entered', name: 'from the name of the footprint', usual: 'usual for this package', guess: 'a guess from its size' };

function watchPointer(canvas) {
  const down = new Map();
  let start = null;
  const spread = () => { const [a, b] = [...down.values()]; return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, d: Math.hypot(a.x - b.x, a.y - b.y) || 1 }; };
  canvas.addEventListener('pointerdown', (e) => {
    canvas.setPointerCapture?.(e.pointerId);
    down.set(e.pointerId, { x: e.clientX, y: e.clientY });
    start = { x: e.clientX, y: e.clientY, pan: e.button !== 0 || e.shiftKey, still: down.size === 1 && e.button === 0 };
    document.activeElement?.blur?.();
  });
  canvas.addEventListener('pointermove', (e) => {
    const was = down.get(e.pointerId);
    if (!was) return hover(e);
    if (start.still && Math.hypot(e.clientX - start.x, e.clientY - start.y) < 4) return;
    start.still = false;
    const [dx, dy] = [e.clientX - was.x, e.clientY - was.y];
    if (down.size === 2) {
      const a = spread();
      down.set(e.pointerId, { x: e.clientX, y: e.clientY });
      const b = spread(), r = canvas.getBoundingClientRect();
      return moved(() => { camera.pan(b.x - a.x, b.y - a.y); camera.zoom(a.d / b.d, b.x - r.left, b.y - r.top); });
    }
    down.set(e.pointerId, { x: e.clientX, y: e.clientY });
    moved(() => (start.pan ? camera.pan(dx, dy) : camera.orbit(dx, dy)));
  });
  const up = (e) => {
    if (down.delete(e.pointerId) && start?.still && e.type === 'pointerup') {
      const ref = under(e)?.part?.ref;
      const key = ref && findBoard(`c:${ref}`) ? [`c:${ref}`] : [];
      selectBoard(key, { toggle: e.shiftKey && key.length > 0 });
    }
    if (!down.size) start = null;
  };
  canvas.addEventListener('pointerup', up);
  canvas.addEventListener('pointercancel', up);
  canvas.addEventListener('pointerleave', () => tell(''));
  canvas.addEventListener('contextmenu', (e) => e.preventDefault());
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    const r = canvas.getBoundingClientRect();
    const step = e.deltaY * (e.deltaMode === 1 ? 16 : 1) * (e.ctrlKey ? 0.01 : 0.0016);
    moved(() => camera.zoom(Math.exp(Math.max(-0.5, Math.min(0.5, step))), e.clientX - r.left, e.clientY - r.top));
  }, { passive: false });
  canvas.addEventListener('dblclick', (e) => {
    const hit = under(e);
    if (hit?.part) return flyTo(camera.fitting(hit.part.box, camera, 0.5));
    if (hit) flyTo({ ...camera.place(), target: hit.at, distance: camera.distance / 2 });
  });
}

/** What is under the pointer, in the place of the help. */
function tell(text) {
  ui.under.textContent = text;
  ui.about.hidden = !!text;
}

let hovering = null;
function hover(e) {
  hovering?.();
  hovering = nextFrame(() => {
    hovering = null;
    if (!now.open) return;
    const part = under(e)?.part;
    tell(part ? `${part.ref} · ${mm(part.height)} high, ${HOW[part.basis]}` : '');
    ui.canvas.style.cursor = part ? 'pointer' : 'grab';
  });
}

function onKey(e) {
  if (!now.open || e.defaultPrevented || document.querySelector('dialog[open]')) return;
  if (document.activeElement?.closest?.('input:not([type="checkbox"]), textarea, select, [contenteditable]')) return;
  const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  if (e.ctrlKey || e.metaKey || e.altKey || /^F\d+$/.test(k) || k === '?' || EDITING.has(k.toLowerCase())) return;
  // The tools of the board cannot be seen here, so their keys do nothing.
  e.stopImmediatePropagation();
  if (!SPECIAL[k]) return;
  e.preventDefault();
  if (k === 'Escape') return state.pcb.selection.size ? selectBoard([]) : close();
  if (k === 'f') return flyTo(camera.fitting(whole()));
  if (k === '1' || k === '2' || k === '3') return look(['above', 'below', 'angle'][k - 1]);
  if (k === '+' || k === '=' || k === '-') return moved(() => camera.zoom(k === '-' ? 1.25 : 0.8));
  const [dx, dy] = { ArrowLeft: [30, 0], ArrowRight: [-30, 0], ArrowUp: [0, 30], ArrowDown: [0, -30] }[k];
  moved(() => camera.orbit(dx, dy));
}

// ---- opening and closing --------------------------------------------------------------------------------

function mount() {
  const canvas = h('canvas', { class: 'view3d-canvas', role: 'img', 'aria-label': 'The board in three dimensions' });
  ui = {
    canvas, bar: h('div', { class: 'view3d-bar', role: 'toolbar', 'aria-label': '3D view' }), labels: h('div', { class: 'view3d-labels' }),
    message: h('div', { class: 'view3d-message', role: 'status', hidden: true }), about: h('span', {}), under: h('span', { class: 'view3d-under' }), broken: null,
  };
  ui.root = h('div', { id: 'view3d', hidden: true }, canvas, ui.labels, ui.message, ui.bar, h('div', { class: 'view3d-foot' }, ui.about, ui.under));
  document.getElementById('stage').append(ui.root);
  try {
    renderer = new Renderer(canvas);
  } catch (err) {
    ui.broken = `${err.message} The STEP file can be exported all the same.`;
  }
  watchPointer(canvas);
  canvas.addEventListener('webglcontextlost', (e) => e.preventDefault());
  canvas.addEventListener('webglcontextrestored', () => { renderer.setUp(); shape = null; update(); });
  new ResizeObserver(draw).observe(canvas);
  // The switch of the window says "Board" already; pressing it again leaves this view.
  document.querySelector('#mode-switch [data-mode="board"]')?.addEventListener('click', close);
}

function drawBar() {
  if (!ui) return;
  const views = [['above', 'From above', '1'], ['below', 'From below', '2'], ['angle', 'At an angle', '3']];
  ui.bar.replaceChildren(
    h('div', { class: 'seg', role: 'group', 'aria-label': 'Look from' }, views.map(([id, text, key]) => h('button', { class: now.from === id ? 'active' : '', 'aria-pressed': String(now.from === id), title: `${text} (${key})`, onclick: () => look(id) }, text))),
    h('button', { class: 'icon', title: 'Fit to window (F)', 'aria-label': 'Fit to window', onclick: () => flyTo(camera.fitting(whole())) }, icon('fit')),
    h('button', { class: 'outline', title: 'Back to the drawing of the board (F3 or Esc)', onclick: close }, 'Close 3D'));
}

export function open() {
  if (!state.project.board) return toast('There is no board yet. Open the board and update it from the schematic first.');
  if (now.open) return;
  if (!ui) mount();
  setMode('board');
  setBoardTool('select');
  now.open = true;
  ui.root.hidden = false;
  Object.assign(camera, { width: ui.canvas.clientWidth || 1, height: ui.canvas.clientHeight || 1 });
  update();
  Object.assign(camera, camera.fitting(whole(), FROM.angle));
  now.from = 'angle';
  flight = null;
  drawBar();
  say();
  refresh();
  showPanel('view3d-panel');
}

export function close() {
  if (!now.open) return;
  now.open = false;
  now.waiting = false;
  opened++;
  asked?.();
  asked = null;
  ui.root.hidden = true;
  // Nothing of it stays in the graphics card.
  for (const name of [...(renderer?.meshes.keys() || [])]) renderer.drop(name);
  shape = null;
  models.forget();
  known = { rev: -1, seen: null, models: -1, data: null };
  refresh();
}

const toggle = () => (now.open ? close() : open());

// ---- the panel -----------------------------------------------------------------------------------------

async function exportStep() {
  const tab = currentTab();
  const texts = {};
  for (const file of call('solid.parts', request()).files) {
    const text = await modelText(file).catch(() => null);
    if (text !== null) texts[file] = text;
  }
  // Another design may have come to the front meanwhile.
  if (currentTab() !== tab) return;
  const file = call('export.step', { ...request(), date: new Date().toISOString().slice(0, 19), models: texts });
  const path = await saveTextFile(file.name, file.text, { description: 'STEP file', ext: ['step', 'stp'] });
  if (path) toast(file.notes.length ? `Saved ${file.name}. ${file.notes[0]}` : `Saved ${file.name}.`);
}

/** Give a part a height, or take it away with ''. One undo step. */
export function setHeight(ref, text) {
  const value = text.trim().replace(',', '.').replace(/\s*mm$/i, '');
  if (value && !(Number(value) > 0 && Number(value) <= 500)) {
    toast('A height is a number of millimetres above 0, such as 5.2.', 'error');
    return drawPanel();
  }
  replaceProject(call('design.edit', { project: state.project, edits: [{ op: 'set', ref, props: { height: value } }] }).project);
}

/** The components on the board with this footprint. */
const alike = (footprint) => state.project.board.components.filter((c) => c.footprint === footprint);

/** Give a footprint other models, [] for the simple body, or null for those it came with. One undo step. */
export function setModels(footprint, list) {
  mutate((p) => {
    const fp = p.footprints[footprint];
    if (!fp) throw new Error(`The footprint ${footprint} is not in this project.`);
    if (list) fp.models = list; else delete fp.models;
  });
}

/** Let the user pick a STEP file for a footprint. The file stays on this computer, the project has its name. */
async function chooseModel(footprint) {
  const tab = currentTab();
  const file = await openTextFile('STEP model of a component', ['step', 'stp']);
  if (!file) return;
  // What the core would make of this name, should the project go by way of another program.
  const name = file.name.replace(/[/\\:*?"<>|]|^\.+/g, '_').replace(/\.(step|stp)$/i, (e) => e.toLowerCase());
  const { result } = await startJob('solid.models', { files: { [name]: file.text } }).done;
  const read = result?.models?.[name];
  if (!read || read.error || !read.size) throw new Error(`${file.name} cannot be used: ${read?.error || 'there is no shape in it.'}`);
  if (await hasOwnModel(name) && await modelText(name) !== file.text
    && !await confirm(`You added another model called ${name} before. Replace it? Every design that uses it will show the new one.`)) return;
  await addModel(name, file.text);
  if (currentTab() !== tab || !now.open) return;
  models.retry(name);
  setModels(footprint, [{ file: name }]);
}

const AXES = ['x', 'y', 'z'];
/** Where a model stands on its footprint, and how it is turned. */
function placing(footprint, list) {
  const [m] = list;
  const change = (what, k, e) => {
    const v = Number(e.target.value.trim().replace(',', '.') || 0);
    if (!Number.isFinite(v) || Math.abs(v) > 1000) { toast('That is not a number this can be.', 'error'); return drawPanel(); }
    const next = [...(m[what] || [0, 0, 0])];
    if (next[k] === v) return;
    next[k] = v;
    setModels(footprint, [{ ...m, [what]: next }, ...list.slice(1)]);
  };
  const row = (what, title, unit) => h('div', { class: 'view3d-place' }, h('span', {}, title), AXES.map((axis, k) => h('input', {
    value: String(Number((m[what]?.[k] || 0).toFixed(4))), inputMode: 'decimal', title: `${axis}, ${unit}`, 'aria-label': `${title} ${axis} in ${unit}`, dataset: { place: what + k },
    onchange: (e) => { try { change(what, k, e); } catch (err) { fail(err); } },
    onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); e.stopPropagation(); },
  })), h('span', {}, unit === 'degrees' ? '°' : 'mm'));
  return [row('offset', 'Shift', 'millimetres'), row('rotate', 'Turn', 'degrees')];
}

/** The detailed model of a component: which it is, whether it is there, and another one. */
function modelFields(part) {
  const fp = state.project.footprints?.[part.footprint];
  if (!fp) return [];
  const list = call('footprint.models', { footprint: fp, component: state.project.board.components.find((c) => c.ref === part.ref) });
  const many = alike(part.footprint).length;
  const short = (file) => file.split('/').pop();
  const how = (file) => {
    const m = models.modelOf(file);
    if (!m) return 'is being read.';
    if (m.problem === 'missing') return 'is not on this computer, so a simple body stands in.';
    if (m.problem) return `cannot be read: ${m.problem}`;
    if (bodies().tooMuch.includes(file)) return 'is too detailed to be shown this often, so a simple body stands in.';
    return m.skipped ? `is shown. ${plural(m.skipped, 'face')} of it could not be read.` : 'is shown.';
  };
  const act = (fn) => async () => { try { await fn(); } catch (err) { fail(err); } };
  return [
    h('h4', {}, '3D model'),
    ...(list.length ? list.map((m) => h('p', {}, `${short(m.file)} ${how(m.file)}`)) : [h('p', {}, 'None: a simple body of the size of the package.')]),
    ...(list.length ? placing(part.footprint, list) : []),
    h('div', { class: 'view3d-actions' },
      h('button', { class: 'outline', title: 'Take the shape from a STEP file, such as the maker of the part offers', onclick: act(() => chooseModel(part.footprint)) }, 'STEP file…'),
      list.length ? h('button', { class: 'outline', onclick: act(() => setModels(part.footprint, [])) }, 'Simple body') : null,
      fp.models ? h('button', { class: 'outline', title: 'Back to the model the footprint came with', onclick: act(() => setModels(part.footprint, null)) }, 'Reset') : null),
    many > 1 ? h('p', {}, `This goes for all ${many} components with this footprint.`) : null,
  ];
}

function selection() {
  const { parts, notFitted } = bodies();
  const refs = [...chosen()];
  if (refs.length !== 1) return null;
  const part = parts.find((p) => p.ref === refs[0]);
  if (!part) {
    const comp = board().components.find((c) => c.ref === refs[0]);
    return h('section', {}, h('h3', {}, refs[0]), h('p', {}, notFitted.includes(refs[0]) ? 'Not fitted, so it has no body.' : 'It has no body: only copper, a hole or print, or it lies beside the board.'),
      comp && !notFitted.includes(comp.ref) ? modelFields(comp) : null);
  }
  // A footprint without a part in the schematic has nowhere to keep a height.
  const own = !state.project.board.components.find((c) => c.ref === part.ref)?.free;
  return h('section', {}, h('h3', {}, part.ref),
    h('p', {}, part.footprint),
    h('label', { class: 'view3d-height' }, h('span', {}, 'Height'),
      own ? h('input', {
        value: part.basis === 'given' ? String(part.height) : '', placeholder: String(Number(part.height.toFixed(2))), inputMode: 'decimal', 'aria-label': `Height of ${part.ref} in millimetres`, dataset: { height: part.ref },
        onchange: (e) => { try { setHeight(part.ref, e.target.value); } catch (err) { fail(err); } },
        onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); e.stopPropagation(); },
      }) : h('b', {}, String(part.height)), h('span', {}, 'mm')),
    h('p', {}, part.basis === 'given' ? 'As entered. Empty the field to go back to the usual height.' : `${mm(part.height)} is ${HOW[part.basis]}.${part.basis === 'model' ? '' : ' The data sheet knows better.'}`),
    modelFields(part));
}

/** How many components have a detailed model, and what the others have. */
function modelled() {
  const { parts } = bodies(), n = parts.filter((p) => p.models).length;
  if (!n) return 'Bodies are simple shapes of the size of each package, not models of one maker’s part.';
  return n === parts.length ? 'Every component has a detailed 3D model.' : `${n} of ${parts.length} components have a detailed 3D model. The others are simple shapes of the size of their package.`;
}

function drawPanel(el = document.getElementById('view3d-panel')) {
  if (!now.open || !el) return;
  const { parts, collisions, notFitted } = bodies();
  const tallest = (side) => parts.filter((p) => p.side === side).sort((a, b) => b.height - a.height)[0];
  const facts = [['top', 'Highest on top'], ['bottom', 'Highest below']].map(([side, text]) => [text, tallest(side)]).filter((f) => f[1]);
  const guesses = parts.filter((p) => p.basis === 'guess').map((p) => p.ref).sort(natural);
  const pickOne = (ref) => { if (findBoard(`c:${ref}`)) selectBoard([`c:${ref}`]); };
  const link = (ref, text = ref) => h('button', { class: 'view3d-link', onclick: () => pickOne(ref) }, text);
  el.replaceChildren(...[
    h('section', {}, h('h3', {}, h('span', { class: 'badge ' + (collisions.length ? 'error' : 'ok') }, collisions.length || '✓'), collisions.length ? ` ${collisions.length === 1 ? 'Collision' : 'Collisions'}` : ' Nothing collides', helpButton('panel/view3d-panel')),
      collisions.map((c) => h('button', { class: 'view3d-finding', title: 'Go there', onclick: () => goTo(c) }, h('span', { class: 'dot error' }), h('span', {}, c.message)))),
    selection(),
    h('section', {}, h('h3', {}, 'Show'), SHOWN.map(([id, text]) => h('label', { class: 'view3d-show' },
      h('input', { type: 'checkbox', checked: !now.hidden.has(id), onchange: (e) => { if (e.target.checked) now.hidden.delete(id); else now.hidden.add(id); draw(); },
        // After a click the keys belong to the view again; who came here with Tab stays.
        onclick: (e) => { if (e.detail) e.target.blur(); } }), text))),
    parts.length ? h('section', {}, h('h3', {}, 'Heights'),
      facts.map(([text, p]) => h('p', {}, `${text}: `, link(p.ref), ` ${mm(p.height)}`)),
      guesses.length ? h('p', {}, `${plural(guesses.length, 'height is a guess', 'heights are guesses')}: `, guesses.slice(0, 12).flatMap((r, i) => [i ? ', ' : '', link(r)]), guesses.length > 12 ? ` and ${guesses.length - 12} more` : '', '. Select one to enter its height.') : null,
      notFitted.length ? h('p', {}, `${plural(notFitted.length, 'component')} not fitted and left out.`) : null,
      h('p', {}, modelled())) : null,
    h('section', {}, h('button', { class: 'primary', disabled: !!bodies().error, onclick: async () => { try { await exportStep(); } catch (err) { fail(err); } } }, 'Export STEP…'),
      h('p', {}, 'The board with its components as solids, for the design of an enclosure.')),
  ].filter(Boolean));
}

register({
  id: 'view3d',
  menu: [
    { menu: 'tools', group: 'Board', label: '3D view', key: 'F3', action: toggle },
    { menu: 'file', group: 'export', label: 'Board as STEP (3D)', when: () => !!state.project?.board, action: exportStep },
  ],
  tools: [{ id: 'view3d', mode: 'board', group: 'view3d', order: 90, icon: 'M12 3l8 4.5v9L12 21l-8-4.5v-9z M4 7.5l8 4.500 8-4.500 M12 12v9', tip: '3D view  ·  F3', choose: toggle, active: () => now.open }],
  panels: [{ id: 'view3d-panel', side: 'right', title: '3D', mode: 'board', when: () => now.open, on: ['change', 'selection'], draw: drawPanel }],
  keys: [
    ['1', 'From above'], ['2', 'From below'], ['3', 'At an angle'], ['ArrowLeft / ArrowRight / ArrowUp / ArrowDown', 'Turn the board'], ['+ / = / -', 'Nearer or further away'],
    ['F', 'Fit to window'], ['Esc', 'Let go of the selection, then back to the drawing'],
  ].map(([key, title]) => ({ key, title, group: 'In the 3D view', mode: 'board' })),
});

onLibraries(() => { if (now.open) { models.retry(); update(); drawPanel(); } });
on('change', () => { update(); say(); });
on('selection', () => { if (now.open) tint(); });
on('mode', () => { if (state.mode !== 'board') close(); });
on('theme', draw);
on('project', close);
// Another layout is another board: nothing of the one before it may stay in the picture.
on('config', ({ layout }) => {
  if (!layout || !now.open) return;
  dropBoard();
  now.fit = true;
});
if (typeof window !== 'undefined') window.addEventListener('keydown', onKey, { capture: true });

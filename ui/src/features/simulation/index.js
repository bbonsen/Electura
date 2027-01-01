// Simulation of the circuit: the panel, the tools for sources and probes, and the run. The graph is in
// plot.js, the marks on the sheet in marks.js, and the work is done by crates/electura-spice.

import { register, style, refresh, showPanel, helpButton } from '../../shell.js';
import { state, on, emit, currentTab, goTo, select, setMode, setTool, configuration } from '../../store.js';
import { h, toast, fail, icon } from '../../ui.js';
import { call } from '../../core.js';
import { runJob } from '../../jobs.js';
import { saveTextFile } from '../../platform.js';
import { centerOn, requestDraw } from '../../editor.js';
import { foldedIn, refill, staleView, table } from '../analysis/widgets.js';
import { colour, Graph, MOST, valueAt } from './plot.js';
import { aim, drawMarks, drawVoltages, markAt, netOf } from './marks.js';
import { addProbe, addSource, chooseKind, itemView, moveItem, probes, refAt, removeItem, runOf, runView, sources } from './setup.js';
import { partsView } from './parts.js';
import { show } from './units.js';

style(new URL('./simulation.css', import.meta.url));

/** What is known of the simulation in each tab. */
const all = new WeakMap();
const fresh = () => ({
  open: false, running: false, error: null, result: null, basis: null, stale: false,
  /** The source or probe whose fields show, and the part. */
  chosen: null, part: null, offer: null,
  /** Curves: id -> colour, and what was hidden or added by hand. */
  slots: new Map(), hidden: new Set(), added: [],
  /** Show voltages on the sheet; null: as suits the kind of run. */
  onSheet: null,
});
const now = (tab = currentTab()) => { if (!all.has(tab)) all.set(tab, fresh()); return all.get(tab); };
const unfolded = new Set();
const folded = foldedIn(unfolded);
let panel = null;
/** The mark that is being moved: { item, target, started, x0, y0 }. */
let moving = null;

// ---- what is set up -----------------------------------------------------------------------------------------

let known = { rev: -1, check: null };
/** What each part is, and what is missing. */
function check() {
  if (known.rev !== state.rev) known = { rev: state.rev, check: call('spice.check', { project: state.project, config: state.config }) };
  return known.check;
}

/** All that a result depends on. A probe for a voltage only looks. */
function basis() {
  const { sheets, symbols, simulation: sim } = state.project;
  const used = (sim?.sources || []).filter((s) => !s.off).map(({ offset, ...s }) => s);
  return JSON.stringify([sheets.map(({ texts, drawings, ...s }) => s), symbols, used, (sim?.probes || []).filter((p) => p.current).map((p) => p.at), sim?.models, { ...sim?.run }, configuration()?.fitted]);
}

/** What a probe is called. */
function label(p) {
  if (p.name) return p.name;
  const net = netOf(p.at);
  const called = (at, n) => (!n ? '?' : n.named ? n.name : `${refAt(at)} pin ${at.split('|').pop()}`);
  if (p.current) return `Current into ${refAt(p.at)} pin ${p.at.split('|').pop()}`;
  return p.to ? `${called(p.at, net)} to ${called(p.to, netOf(p.to))}` : called(p.at, net);
}

// ---- curves ------------------------------------------------------------------------------------------------

const signal = (id) => now().result?.signals?.find((s) => s.id === id);
/** The signal a probe shows: its own, or that of its net when it was placed after the run. */
function signalOf(p) {
  const own = signal(p.id), net = netOf(p.at)?.name;
  if (p.current) return own?.unit === 'A' ? own : null;
  const at = signal(`net:${net}`);
  return p.to ? own || null : at || null;
}

/** The curves that show: [{ id, name, signal, slot }]. Each keeps its colour; a probe has one before the run. */
function curves() {
  const n = now();
  const list = probes().filter((p) => !n.hidden.has(p.id)).map((p) => ({ id: p.id, name: label(p), signal: signalOf(p) }));
  for (const id of n.added) { const s = signal(id); if (s) list.push({ id, name: s.name, signal: s }); }
  const there = new Set(list.map((c) => c.id));
  for (const id of [...n.slots.keys()]) if (!there.has(id)) n.slots.delete(id);
  const out = [];
  for (const c of list) {
    if (!n.slots.has(c.id)) {
      const free = Array.from({ length: MOST }, (_, i) => i).find((i) => ![...n.slots.values()].includes(i));
      if (free === undefined) continue;
      n.slots.set(c.id, free);
    }
    if (c.signal) out.push({ ...c, slot: n.slots.get(c.id) });
  }
  return out;
}
const slotOf = (p) => { curves(); return now().slots.get(p.id) ?? null; };

const graph = new Graph({ changed: () => { drawValues(); if (showsVolts()) requestDraw(); } });
const values = h('div', { class: 'sim-values' });
const grip = h('div', { class: 'sim-grip', title: 'Drag to make the graph higher', role: 'separator', 'aria-orientation': 'horizontal' });
const graphEl = h('div', { class: 'sim-graph' }, grip, graph.el, values);
grip.addEventListener('pointerdown', (e) => {
  const from = e.clientY, was = graphEl.clientHeight;
  grip.setPointerCapture?.(e.pointerId);
  grip.onpointermove = (m) => { graphEl.style.height = `${Math.max(140, Math.min(window.innerHeight * 0.75, was + from - m.clientY))}px`; };
  grip.onpointerup = () => { grip.onpointermove = null; };
});

function plot() {
  const r = now().result;
  if (!r?.signals) return graph.set(null);
  const list = curves();
  const drawn = list.map((c) => ({ id: c.id, name: c.name, unit: r.kind === 'frequency' ? 'dB' : c.signal.unit, values: c.signal.values, slot: c.slot }));
  if (r.kind === 'frequency') for (const c of list) drawn.push({ id: c.id + ':phase', name: c.name, unit: '°', values: c.signal.phase, slot: c.slot });
  graph.set({ x: r.x, curves: drawn });
}

/** Decibels that stand for no signal at all. */
const NOTHING = -250;
const MEASURES = [['frequency', 'Frequency', 'Hz'], ['duty', 'High for', '%'], ['min', 'Lowest'], ['max', 'Highest'], ['mean', 'Average'], ['rms', 'RMS'], ['at', 'Highest at', 'Hz'], ['lower', '−3 dB from', 'Hz'], ['upper', '−3 dB to', 'Hz']];

/** The table beside the graph: what each curve is at the cursors, and its measures. */
function drawValues() {
  const r = now().result;
  if (!r?.signals) return;
  const { a, b, here } = graph, xs = r.x.values, unit = (c) => (r.kind === 'frequency' ? 'dB' : c.signal.unit);
  const at = (c, x, of = 'values') => valueAt(xs, c.signal[of], x, r.x.log);
  const silent = (c) => r.kind === 'frequency' && c.signal.measures?.max <= NOTHING;
  const cell = (c, x) => (r.kind !== 'frequency' ? show(at(c, x), unit(c)) : at(c, x) <= NOTHING ? 'nothing' : `${show(at(c, x), 'dB')}, ${show(at(c, x, 'phase'), '°', 3)}`);
  const list = curves();
  const cols = [...(here !== null ? [[show(here, r.x.unit), (c) => cell(c, here)]] : []), ...(a !== null ? [[`A  ${show(a, r.x.unit)}`, (c) => cell(c, a)]] : []), ...(b !== null ? [[`B  ${show(b, r.x.unit)}`, (c) => cell(c, b)]] : []),
    ...(a !== null && b !== null ? [['B − A', (c) => (silent(c) ? '–' : show(at(c, b) - at(c, a), unit(c)))]] : [])];
  const extra = r.signals.filter((s) => !list.some((c) => c.signal === s));
  const scrolled = values.scrollTop;
  // A list that is open must not go while the pointer passes over the graph.
  if (values.contains(document.activeElement) && document.activeElement.tagName === 'SELECT') return;
  values.replaceChildren(...[
    h('div', { class: 'sim-head' },
      h('select', { 'aria-label': 'Add a signal to the graph', onchange: (e) => { add(e.target.value); e.target.blur(); } }, h('option', { value: '' }, 'Add a signal…'),
        [['Voltages', 'net:'], ['Currents', 'source:']].map(([t, head]) => { const mine = extra.filter((s) => s.id.startsWith(head)); return mine.length ? h('optgroup', { label: t }, mine.map((s) => h('option', { value: s.id }, s.name))) : null; }),
        probes().filter((p) => now().hidden.has(p.id)).map((p) => h('option', { value: p.id }, label(p)))),
      h('button', { class: 'icon small', title: 'Show all of it', 'aria-label': 'Show all of it', onclick: () => graph.whole() }, icon('fit')), helpButton('panel/sim-graph'),
      a !== null || b !== null ? h('button', { class: 'small', onclick: () => graph.clear() }, 'Clear cursors') : null),
    a !== null && b !== null && r.x.unit === 's' ? h('p', {}, `From A to B: ${show(Math.abs(b - a), 's')}, which is ${show(1 / Math.abs(b - a), 'Hz')}`) : null,
    ...list.map((c) => h('div', { class: 'sim-curve' },
      h('div', { class: 'sim-name' }, h('span', { class: 'sim-key', style: `background:${colour(c.slot)}` }), h('strong', {}, c.name), h('button', { class: 'icon small', title: 'Hide', 'aria-label': `Hide ${c.name}`, onclick: () => hide(c.id) }, icon('close'))),
      cols.map(([t, f]) => h('div', { class: 'sim-at' }, h('span', {}, t), h('span', {}, f(c)))),
      h('div', { class: 'sim-measures' }, silent(c) ? 'Nothing of the signal gets here.' : MEASURES.filter(([k]) => c.signal.measures?.[k] != null).map(([k, t, u]) => h('span', {}, `${t} `, h('b', {}, show(c.signal.measures[k], u || unit(c)))))))),
    list.length ? null : h('p', {}, 'Nothing is shown. Place a probe on a wire, or choose a signal above.'),
    h('p', { class: 'sim-keys' }, 'Click: cursor A. Shift+click: cursor B. Drag: zoom in. Double-click: all of it.')].filter(Boolean));
  values.scrollTop = scrolled;
}

function add(id) {
  const n = now();
  if (!id) return;
  if (curves().length >= MOST) return toast(`The graph shows ${MOST} signals at most. Hide one first.`);
  if (!n.hidden.delete(id)) n.added.push(id);
  redraw();
}
function hide(id) {
  const n = now();
  if (n.added.includes(id)) n.added = n.added.filter((x) => x !== id); else n.hidden.add(id);
  n.slots.delete(id);
  redraw();
}

/** Without a probe there is something to see all the same: nets with a name that do something. */
function pickSignals(r) {
  const n = now();
  n.added = n.added.filter((id) => r.signals?.some((s) => s.id === id));
  if (!r.signals || probes().length || n.added.length) return;
  const moves = (s) => s.measures && s.measures.max - s.measures.min > 1e-6;
  const nets = r.signals.filter((s) => s.id.startsWith('net:'));
  const good = nets.filter((s) => moves(s) && !/^(Net-|unconnected)/i.test(s.name));
  n.added = (good.length ? good : nets.filter(moves).length ? nets.filter(moves) : nets).slice(0, 3).map((s) => s.id);
}

// ---- voltages on the sheet -----------------------------------------------------------------------------------

const showsVolts = () => { const n = now(); return n.open && !!n.result && !n.stale && n.result.kind !== 'frequency' && (n.onSheet ?? n.result.kind === 'point'); };
/** The moment or value the voltages on the sheet are of. */
const moment = () => graph.here ?? graph.a ?? now().result?.x?.values.at(-1);
let bySignal = { of: null, map: null };
function volts(net) {
  const r = now().result;
  if (r.point) return r.point.nets[net];
  if (net === r.ground) return 0;
  if (bySignal.of !== r) bySignal = { of: r, map: new Map(r.signals.filter((s) => s.id.startsWith('net:')).map((s) => [s.id.slice(4), s.values])) };
  const ys = bySignal.map.get(net);
  return ys ? valueAt(r.x.values, ys, moment(), r.x.log) : null;
}

// ---- running ------------------------------------------------------------------------------------------------

export async function simulate() {
  const tab = currentTab(), n = now(tab);
  if (n.running) return;
  n.running = true;
  n.error = null;
  redraw();
  const from = basis();
  try {
    const { result } = await runJob('spice.run', { project: state.project, config: state.config }, { title: 'Simulation', keep: true });
    if (!result) return;
    n.result = result.signals || result.point ? result : null;
    n.basis = from;
    n.error = result.failed || null;
    n.stale = false;
    n.over = !!result.failed && result.kind !== 'time' && result.findings.some((f) => f.code === 'sim-no-solution');
    n.findings = result.findings;
    if (tab === currentTab() && n.result) pickSignals(result);
  } catch (err) {
    n.error = String(err?.message || err);
  } finally {
    n.running = false;
    if (tab === currentTab()) {
      changed();
      refresh();
      if (n.result?.signals && state.mode === 'schematic') showPanel('sim-graph');
      emit('draw');
    }
  }
}

function open() {
  if (state.mode !== 'schematic') setMode('schematic');
  now().open = true;
  refresh();
  showPanel('simulation');
  emit('draw');
}
function close() {
  Object.assign(now(), { open: false, result: null, error: null, chosen: null, stale: false });
  if (state.tool.startsWith('sim-')) setTool('select');
  refresh();
  emit('draw');
}

/** Go to where something is on the sheets. */
function reveal(path, x, y, items = []) {
  const steps = path.split('/').filter(Boolean);
  if (steps.join('/') !== state.path.join('/')) goTo(steps);
  if (x != null) centerOn(x, y, 2);
  if (items.length) select(items);
}
function revealItem(item) {
  const [path, id] = item.at.split('|');
  const part = state.project.sheets.flatMap((s) => s.parts).find((p) => p.id === id);
  if (part) reveal(path, part.x + (item.offset?.[0] || 0), part.y + (item.offset?.[1] || 0));
  emit('draw');
}

function fix(f) {
  try {
    if (f.kind === 'source') now().chosen = addSource(f.at, null, f.value);
    else if (f.kind === 'removeProbe') removeItem(f.id);
  } catch (err) { fail(err); }
}

/** Many parts without a model are one finding: each is marked in the list of parts. */
function grouped(list) {
  const without = list.filter((f) => f.code === 'sim-no-model');
  if (without.length <= FEW) return list;
  const names = without.slice(0, FEW).map((f) => f.message.split(/[ ,]/)[0]);
  return [...list.filter((f) => f.code !== 'sim-no-model'), { ...without[0], x: null, message: `${without.length} parts have no model and are left out of the simulation: ${names.join(', ')} and ${without.length - FEW} more.` }];
}
/** More than this is a crowd. */
const FEW = 4;

const SEVERE = { error: 'Error', warning: 'Warning', info: 'Note' };
function findingView(f) {
  const place = f.x != null;
  return h('div', { class: 'sim-finding' },
    h('span', { class: 'dot ' + f.severity, role: 'img', 'aria-label': SEVERE[f.severity] }),
    h('div', {}, place ? h('button', { title: 'Show it on the sheet', onclick: () => reveal(f.path, f.x, f.y, f.items) }, f.message) : h('span', {}, f.message),
      f.fix ? h('button', { class: 'outline small', onclick: () => fix(f.fix) }, f.fix.label || 'Take it away') : null,
      f.code === 'sim-no-source' ? h('button', { class: 'outline small', onclick: () => setTool('sim-source') }, 'Place a source') : null,
      f.code === 'sim-no-model' ? h('button', { class: 'outline small', onclick: () => { const p = check().parts.find((x) => x.parts.some((k) => f.items.includes(k.split('|').pop()))); now().part = p?.ref || null; unfolded.add('parts'); draw(); panel?.querySelector(`[data-key="part:${p?.ref}"]`)?.scrollIntoView({ block: 'center' }); } }, 'Choose a model') : null),
    helpButton(`finding/simulation/${f.code}`));
}

function resultView(r) {
  const n = now(), p = r.point;
  const power = p ? Object.entries(p.power).filter(([, w]) => Math.abs(w) > 1e-9).sort((a, b) => b[1] - a[1]) : [];
  return h('section', {}, h('h3', {}, 'Result'),
    n.stale ? staleView() : null,
    r.stopped ? h('p', {}, 'The run was stopped: this is what there was until then.') : null,
    r.kind !== 'frequency' ? h('label', { class: 'sim-check' }, h('input', { type: 'checkbox', checked: n.onSheet ?? r.kind === 'point', onchange: (e) => { n.onSheet = e.target.checked; emit('draw'); } }), p ? 'Show the voltages on the sheet' : 'Show the voltages on the sheet, at the cursor') : null,
    p ? [
      p.probes.length ? table(['Probes and sources', ''], p.probes.map((x) => [x.name, show(x.value, x.unit)])) : null,
      power.length ? [h('p', {}, 'What each part turns into heat:'), table(['Part', 'Power'], power.map(([ref, w]) => [ref, show(w, 'W', 3)]))] : null,
    ].flat() : h('p', {}, `The graph is below the sheet.${probes().length ? '' : ' Place a probe on a wire to see its signal.'}`),
    h('div', { class: 'actions' }, h('button', { class: 'outline small', onclick: saveCsv }, 'Save as CSV…')));
}

async function saveCsv() {
  const r = now().result, list = curves();
  const own = { ...r, signals: r.signals && list.map((c) => ({ ...c.signal, id: c.id, name: c.name })) };
  await saveTextFile(`${state.project.name} simulation.csv`, call('spice.csv', { result: own }), { description: 'CSV table', ext: ['csv'] });
}
async function saveNetlist() {
  await saveTextFile(`${state.project.name}.cir`, call('spice.netlist', { project: state.project, config: state.config }), { description: 'SPICE netlist', ext: ['cir'] });
}

// ---- the panel ------------------------------------------------------------------------------------------------

function redraw() { plot(); drawValues(); draw(); refresh(); emit('draw'); }

function draw(el = panel) {
  panel = el;
  const n = now();
  if (!el || !n.open || !state.project || state.mode !== 'schematic') return;
  const c = check(), item = { view: n, ground: c.ground, redraw: () => { draw(); emit('draw'); }, show: revealItem };
  const broken = c.findings.some((f) => f.severity === 'error');
  const missing = c.parts.filter((p) => p.status === 'missing').length;
  // What the run found besides what the check says already.
  const found = [...c.findings, ...(n.stale ? [] : n.findings || []).filter((f) => f.message !== n.error && !c.findings.some((x) => x.message === f.message))];
  refill(el, [
    runView(c, folded),
    h('section', {}, h('h3', {}, 'Sources'),
      sources().length ? null : h('p', {}, 'What the circuit gets from outside: its supply, or a signal. Click on the wire where it comes in.'),
      sources().map((s) => itemView(s, { ...item, kind: 'source', label: s.name })),
      h('button', { class: 'outline small' + (state.tool === 'sim-source' ? ' active' : ''), onclick: () => setTool(state.tool === 'sim-source' ? 'select' : 'sim-source') }, 'Place a source')),
    h('section', {}, h('h3', {}, 'Probes'),
      probes().length ? null : h('p', {}, 'Where you want to look. Click on a wire, as you would with the probe of an oscilloscope.'),
      probes().map((p) => itemView(p, { ...item, kind: 'probe', label: label(p), tint: slotOf(p) === null ? null : colour(slotOf(p)) })),
      h('button', { class: 'outline small' + (state.tool === 'sim-probe' ? ' active' : ''), onclick: () => setTool(state.tool === 'sim-probe' ? 'select' : 'sim-probe') }, 'Place a probe')),
    found.length ? h('section', {}, h('h3', {}, broken ? 'Before it can run' : 'Findings'), grouped(found).map(findingView)) : null,
    h('div', { class: 'actions' },
      h('button', { class: 'primary', disabled: n.running || broken, dataset: { key: 'go' }, onclick: simulate }, n.running ? 'Running…' : n.result ? 'Run again' : 'Run'),
      h('button', { class: 'outline', onclick: close }, 'Close'), helpButton('panel/simulation')),
    n.error ? h('div', { class: 'sim-finding' }, h('div', {}, h('div', { class: 'sim-error', role: 'alert' }, n.error),
      n.over ? h('button', { class: 'outline small', onclick: () => { chooseKind('time'); simulate(); } }, 'Look over time') : null), helpButton('finding/simulation/sim-no-solution')) : null,
    n.result ? resultView(n.result) : null,
    h('section', {},
      folded('parts', missing ? `Models of the parts (${missing} without)` : 'Models of the parts', h('p', {}, 'What each part is calculated as. Click on one to change it, or to load the model of its maker.'), partsView(c, n, draw)),
      c.assumptions.length ? folded('rests', 'What this rests on', h('ul', {}, c.assumptions.map((a) => h('li', {}, a)), h('li', {}, 'Typical parts are of no maker: for exact values, load a model of the part. Wires have no resistance.'))) : null,
      folded('others', 'For other simulators', h('p', {}, 'The same circuit as a SPICE netlist.'), h('button', { class: 'outline small', onclick: () => saveNetlist().catch(fail) }, 'Save the netlist…'))),
  ]);
}

// ---- tools and marks --------------------------------------------------------------------------------------------

const marksView = () => ({ chosen: now().chosen, label, slot: slotOf, moving });
/** The pointer while a tool is in use, to show where a click lands. */
let hover = null;

function tool(id, place) {
  return {
    pointer: (kind, at) => {
      if (kind === 'move') { hover = aim(at.x, at.y); return; }
      if (kind !== 'down') return;
      const there = markAt(at.x, at.y, marksView());
      if (there) { now().chosen = there.item.id; draw(); return; }
      const to = aim(at.x, at.y);
      if (!to) return toast('Click on a pin or a wire.');
      if (!now().open) open();
      place(to);
      hover = null;
    },
  };
}

function placeSource(to) {
  if (to.net.name === check().ground) return toast(`${to.net.name} is ground: the minus side of a source is there already. Click on the net that gets the voltage.`);
  const id = addSource(to.at, to.offset);
  now().chosen = id;
  setTool('select');
  redraw();
}
function placeProbe(to) {
  const twin = probes().find((p) => !p.current && !p.to && netOf(p.at)?.name === to.net.name);
  if (twin) { now().chosen = twin.id; redraw(); return toast(`There is a probe on ${label(twin)} already.`); }
  now().chosen = addProbe(to.at, to.offset);
  redraw();
}

/** With the select tool: pick a mark, or drag it to another wire. */
function pointer(kind, at) {
  if (kind === 'down') {
    const m = markAt(at.x, at.y, marksView());
    if (!m) { if (now().chosen) { now().chosen = null; draw(); } return false; }
    now().chosen = m.item.id;
    moving = { item: m.item, kind: m.kind, x0: at.x, y0: at.y, dx: m.x - at.x, dy: m.y - at.y, started: false, target: null };
    select([]);
    draw();
    return true;
  }
  if (!moving) return false;
  if (kind === 'move') {
    moving.started ||= Math.hypot(at.x - moving.x0, at.y - moving.y0) * state.view.k > 4;
    if (moving.started) moving.target = aim(at.x + moving.dx, at.y + moving.dy);
  } else {
    const { item, target, started } = moving;
    moving = null;
    if (started && target) moveItem(item.id, target);
    else if (started) toast('It has to be on a pin or a wire.');
  }
  emit('draw');
  return true;
}
function press(e) {
  const id = now().chosen;
  if (!id || state.selection.size) return false;
  if (e.key === 'Delete' || e.key === 'Backspace') { now().chosen = null; removeItem(id); return true; }
  if (e.key === 'Escape') { now().chosen = null; draw(); emit('draw'); return true; }
  return false;
}

/** What was known does not hold for what is there now. */
function changed() {
  const n = now();
  if (n.chosen && ![...sources(), ...probes()].some((x) => x.id === n.chosen)) n.chosen = null;
  if (!n.result && !n.error) return;
  n.stale = basis() !== n.basis;
  // What went wrong then need not go wrong now.
  if (n.stale) { n.error = null; n.findings = null; }
  plot();
  drawValues();
}
on('change', changed);
on('project', () => { known.rev = -1; moving = null; hover = null; Object.assign(graph, { a: null, b: null, here: null, range: null }); changed(); refresh(); });
on('config', () => { known.rev = -1; changed(); refresh(); });
on('analysis', () => { if (now().result) { plot(); drawValues(); } if (now().open) emit('draw'); });
on('theme', () => { graph.draw(); drawValues(); draw(); });
on('tool', () => { hover = null; if (now().open) draw(); });

const shown = () => !!state.project && now().open;
const hasCurves = () => shown() && !!now().result?.signals;
const SOURCE = 'M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14z M12 9v6 M9 12h6 M12 2v3 M12 19v3';
const PROBE = 'M4 20l6-6 M9 11l4 4 M11 13l7.500-7.500a1.800 1.800 0 0 0-2.500-2.500L8.500 10.500';

register({
  id: 'simulation',
  keys: [
    ['ArrowLeft / ArrowRight', 'Move cursor A; with Shift further'], ['Alt+ArrowLeft / Alt+ArrowRight', 'Move cursor B'],
    ['+ / = / -', 'Zoom in or out'], ['0', 'Show all of it'], ['Esc', 'Take the cursors away'],
  ].map(([key, title]) => ({ key, title, mode: 'schematic', group: 'In the graph of a simulation' })),
  menu: [{ menu: 'tools', group: 'Simulation', label: 'Simulate the circuit…', action: open }],
  tools: [
    { id: 'sim-source', mode: 'schematic', group: 'simulation', order: 20, icon: SOURCE, tip: 'Source for the simulation', hint: 'Click on the wire or pin that gets a voltage', ...tool('sim-source', placeSource) },
    { id: 'sim-probe', mode: 'schematic', group: 'simulation', order: 20, icon: PROBE, tip: 'Probe for the simulation', hint: 'Click on a wire to see its voltage · Esc to finish', ...tool('sim-probe', placeProbe) },
  ],
  panels: [
    { id: 'simulation', side: 'right', title: 'Simulation', mode: 'schematic', order: 5, when: shown, on: ['change', 'analysis'], draw },
    {
      id: 'sim-graph', side: 'bottom', title: 'Signals', mode: 'schematic', order: 5, when: hasCurves, on: ['change', 'analysis'],
      status: () => { const n = curves().length, r = now().result; return { kind: 'ok', badge: '', text: n ? `${n} ${n === 1 ? 'signal' : 'signals'}${r.x ? `, up to ${show(r.x.values.at(-1), r.x.unit)}` : ''}${now().stale ? ', before the last change' : ''}` : 'none shown' }; },
      draw: (el) => { if (graphEl.parentNode !== el) el.replaceChildren(graphEl); plot(); drawValues(); },
    },
  ],
  overlays: [{
    id: 'simulation', mode: 'schematic', when: shown, pointer, press,
    draw: (ctx, view) => {
      if (showsVolts()) drawVoltages(ctx, view, volts, marksView());
      drawMarks(ctx, view, marksView());
      if (hover && state.tool.startsWith('sim-')) { ctx.strokeStyle = view.colors.net; ctx.lineWidth = Math.max(1.2, 2 * view.px); ctx.beginPath(); ctx.arc(hover.x, hover.y, 4, 0, Math.PI * 2); ctx.stroke(); }
    },
  }],
});

export { now };

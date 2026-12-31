// Voltage drop: which parts supply a net and which draw from it, the calculation, and what it says.
// The map over the board is in map.js, the work is done by crates/electura-sim.

import { register, style, refresh, showPanel } from '../../shell.js';
import { state, on, configuration, replaceProject, findBoard, selectBoard } from '../../store.js';
import { h, toast, fail } from '../../ui.js';
import { call } from '../../core.js';
import { runJob } from '../../jobs.js';
import { centerOnBoard, setLayer } from '../../board/editor.js';
import * as M from '../../board/model.js';
import { drawLegend, drawMap, setQuantity, setStale, showResult, shownLayers, shownQuantity, watchPointer } from './map.js';
import { QUANTITIES } from './field.js';
import { digits, readNumber, withUnit } from './scale.js';

style(new URL('./analysis.css', import.meta.url));

const DEFAULTS = { temperature: 25, rise: 10, plating: 20, drop: 5, fineness: 1 };
const now = { open: false, net: null, options: { ...DEFAULTS }, more: false, running: false, error: null, result: null, basis: null, stale: false };
/** What is folded out, by name: redrawing the panel must not fold it in. */
const unfolded = new Set();
/** Counts the projects opened, to know a result that came too late. */
let opened = 0;
let panel = null;

// ---- the net and its parts ------------------------------------------------------------------------------

const natural = (a, b) => a.localeCompare(b, 'en', { numeric: true });
let known = { rev: -1, all: null };
/** Sources and loads of all nets. */
function feeds() {
  if (known.rev !== state.rev) known = { rev: state.rev, all: call('sim.feeds', { project: state.project, config: state.config }) };
  return known.all;
}
const isGround = (net) => feeds().grounds.includes(net);

/** The net a person most likely means. */
function likelyNet() {
  const names = M.netNames();
  const picked = [...state.pcb.selection].map((k) => findBoard(k)?.item.net).find((n) => names.includes(n));
  const fed = feeds().feeds.map((f) => f.net);
  return [state.pcb.highlightNet, picked, fed.find((n) => !isGround(n)), fed[0], names.find((n) => /^\+|vcc|vdd|vbus|vin|vbat/i.test(n))].find((n) => names.includes(n)) || names[0] || null;
}

/** The voltage a net is named after: +5V is 5, +3V3 is 3.3. */
export function namedVoltage(net) {
  const m = /(\d+)(?:[.,](\d+)V?|V(\d*))/i.exec(net);
  return m ? Number(`${m[1]}.${m[2] || m[3] || 0}`) : null;
}

/** So many parts are listed as they are; of more, those with a source or load come first. */
const FEW = 8;

/** The parts on the net with their pins and what was said about them. */
function parts() {
  const net = (state.analysis?.netlist?.nets || []).find((n) => n.name === now.net);
  const map = new Map();
  for (const { ref, pin } of net?.nodes || []) {
    if (!map.has(ref)) map.set(ref, { ref, pins: [], feeds: [] });
    map.get(ref).pins.push(pin);
  }
  for (const f of [...feeds().feeds, ...feeds().notFitted]) if (f.net === now.net) map.get(f.ref)?.feeds.push(f);
  const all = [...map.values()].sort((a, b) => natural(a.ref, b.ref));
  return all.length <= FEW ? all : all.sort((a, b) => !!b.feeds.length - !!a.feeds.length);
}

/** Give a part a source or load, or take it away: one undo step. */
export function assign(part, kind, value, pins = null) {
  try {
    const { project, twins } = call('sim.assign', { project: state.project, ref: part, net: now.net, kind: kind || null, value: value ?? 0, pins });
    if (JSON.stringify(project) === JSON.stringify(state.project)) return draw();
    now.error = null;
    replaceProject(project);
    if (twins.length) toast(`${twins.join(', ')} ${twins.length === 1 ? 'uses' : 'use'} the same sheet as ${part} and ${twins.length === 1 ? 'changes' : 'change'} with it.`);
  } catch (err) {
    fail(err);
    draw();
  }
}

// ---- calculating ----------------------------------------------------------------------------------------

/** All that a result depends on. */
const basis = () => { const { board, sheets, symbols, footprints } = state.project; return JSON.stringify([board, sheets, symbols, footprints, configuration()?.fitted]); };

export async function calculate() {
  if (now.running) return;
  now.running = true;
  now.error = null;
  draw();
  const at = opened, from = basis();
  try {
    const { result } = await runJob('sim.run', { project: state.project, config: state.config, net: now.net, ...now.options }, { title: 'Voltage drop' });
    if (!result || at !== opened || !now.open) return;
    if (result.failed) throw new Error(result.failed);
    Object.assign(now, { result, basis: from });
    const quantity = shownQuantity();
    showResult(result);
    setQuantity(quantity);
    checkStale();
    if (!shownLayers().includes(state.pcb.layer) && shownLayers().length) setLayer(shownLayers()[0]);
  } catch (err) {
    if (at === opened) now.error = String(err?.message || err);
  } finally {
    now.running = false;
    refresh();
  }
}

function forget() {
  Object.assign(now, { result: null, basis: null, stale: false, error: null });
  showResult(null);
}

function checkStale() {
  now.stale = !!now.result && basis() !== now.basis;
  setStale(now.stale);
}

function choose(net) {
  now.net = net;
  forget();
  draw();
}

function open() {
  if (!M.board()?.components.length) return toast('There are no components on the board yet. Update the board from the schematic first.');
  if (!M.netNames().length) return toast('There are no nets yet: connect the parts in the schematic first.');
  if (!now.open || !now.net) now.net = likelyNet();
  now.open = true;
  refresh();
  showPanel('analysis');
}

function close() {
  now.open = false;
  forget();
  refresh();
}

function goTo({ x, y, layer = null, items = [] }) {
  if (layer !== null) setLayer(layer);
  const there = items.filter((k) => findBoard(k));
  if (there.length) selectBoard(there);
  if (x != null) centerOnBoard(x, y);
}

// ---- the panel ------------------------------------------------------------------------------------------

const segment = (label, options, value, pick) => h('div', { class: 'seg', role: 'group', 'aria-label': label },
  options.map(([v, text]) => h('button', { class: v === value ? 'active' : '', 'aria-pressed': String(v === value), dataset: { key: `${label}:${v}` }, onclick: () => pick(v) }, text)));

const folded = (name, summary, ...body) => h('details', { open: unfolded.has(name), ontoggle: (e) => { if (e.target.open) unfolded.add(name); else unfolded.delete(name); } }, h('summary', {}, summary), ...body);

function netView() {
  const fed = new Set(feeds().feeds.map((f) => f.net));
  const names = M.netNames().sort(natural);
  const list = (some) => some.map((n) => h('option', { value: n, selected: n === now.net }, n));
  const used = names.filter((n) => fed.has(n));
  return h('div', { class: 'field' }, h('label', {}, 'Net'),
    h('select', { 'aria-label': 'Net', dataset: { key: 'net' }, onchange: (e) => choose(e.target.value) },
      used.length ? [h('optgroup', { label: 'With sources and loads' }, list(used)), h('optgroup', { label: 'Others' }, list(names.filter((n) => !fed.has(n))))] : list(names)));
}

/** One line per part. On ground, what a part gives back is shown as a plain number and kept as a negative load. */
function partView(p, ground) {
  const [feed] = p.feeds;
  const several = p.feeds.length > 1;
  const sign = ground && feed?.kind !== 'source' ? -1 : 1;
  const unit = feed?.kind === 'source' ? 'V' : 'A';
  const pins = feed && !several && feed.pins.length < p.pins.length ? feed.pins : null;
  const pick = (kind) => {
    // A guess to begin with, which the user can correct.
    const value = kind === 'source' ? (ground ? 0 : namedVoltage(now.net) ?? 5) : ground ? -0.1 : 0.1;
    later(() => assign(p.ref, kind, value));
  };
  const enter = (e) => {
    const value = readNumber(e.target.value, unit);
    if (value === null) { toast(`'${e.target.value}' is not a number.`, 'error'); e.target.value = shown; return; }
    if (value * sign !== feed.value) later(() => assign(p.ref, feed.kind, value * sign, pins));
  };
  const shown = feed ? String(Number((feed.value * sign).toPrecision(6))) : '';
  return h('div', { class: 'analysis-part' },
    h('div', {}, h('strong', {}, p.ref), h('small', { title: `Pins ${p.pins.join(', ')}` }, `${(pins || p.pins).length === 1 ? 'pin' : 'pins'} ${(pins || p.pins).join(', ')}`)),
    h('select', { 'aria-label': `What ${p.ref} does`, dataset: { key: `kind:${p.ref}` }, onchange: (e) => pick(e.target.value) },
      [['', '–'], ['source', ground ? 'Return' : 'Source'], ['load', ground ? 'Gives back' : 'Load']].map(([v, text]) => h('option', { value: v, selected: v === (feed?.kind || '') }, text))),
    !feed ? h('span', {}) : several ? h('span', { title: p.feeds.map((f) => `pin ${f.pins.join(', ')}: ${f.value}`).join('; ') }, `${p.feeds.length} values`)
      : h('input', { value: shown, inputmode: 'decimal', spellcheck: false, 'aria-label': `${unit === 'V' ? 'Volts' : 'Amperes'} of ${p.ref}`, dataset: { key: `value:${p.ref}` }, onchange: enter }),
    h('span', {}, feed && !several ? unit : ''));
}

function partsView() {
  const ground = isGround(now.net);
  const all = parts();
  const set = all.filter((p) => p.feeds.length);
  // A long list only when it is asked for.
  const listed = now.more || all.length <= FEW ? all : [...set, ...all.filter((p) => !p.feeds.length).slice(0, Math.max(0, 6 - set.length))];
  const problems = feeds().problems.filter((x) => all.some((p) => p.ref === x.ref));
  return h('section', {}, h('h3', {}, 'Sources and loads'),
    h('p', {}, ground ? 'Where does the current go back to, and how much does each part give back?' : 'Which part supplies this net, and how much current does each other part draw?'),
    h('div', { class: 'analysis-parts' }, listed.map((p) => partView(p, ground))),
    all.length > listed.length ? h('button', { class: 'outline small', onclick: () => { now.more = true; draw(); } }, `Show ${all.length - listed.length} more`) : null,
    problems.map((x) => h('div', { class: 'analysis-finding' }, h('span', { class: 'dot warning' }), h('span', {}, x.message))));
}

function optionsView() {
  const field = (key, label, unit, min, max, title) => h('div', { class: 'field', title }, h('label', {}, label), h('div', { class: 'inline' },
    h('input', { type: 'number', min, max, step: 'any', value: String(now.options[key]), 'aria-label': label, dataset: { key }, onchange: (e) => {
      const v = Number(e.target.value);
      if (e.target.value === '' || !(v >= min && v <= max)) { toast(`${label}: from ${min} to ${max} ${unit}.`, 'error'); e.target.value = String(now.options[key]); return; }
      now.options[key] = v;
    } }), h('span', { class: 'muted' }, unit)));
  return folded('options', 'Assumed values', h('div', { class: 'fields' },
    field('temperature', 'Copper is at', '°C', -60, 200, 'Temperature of all copper'),
    field('rise', 'May warm by', 'K', 1, 200, 'How much warmer than the air tracks and vias may get'),
    field('plating', 'Hole plating', 'µm', 1, 200, 'Thickness of the copper in vias and plated holes'),
    field('drop', 'Warn above', '%', 0, 100, 'A larger loss than this part of the supply is a warning'),
    h('div', { class: 'field' }, h('label', {}, 'Mesh'), segment('Mesh', [[1, 'Normal'], [2, 'Finer']], now.options.fineness, (v) => { now.options.fineness = v; draw(); }))));
}

function table(head, rows) {
  return h('div', { class: 'analysis-scroll' }, h('table', { class: 'analysis-table' }, h('thead', {}, h('tr', {}, head.map((t) => h('th', {}, t)))), h('tbody', {}, rows.map((r) => h('tr', {}, r.map((c) => h('td', {}, c)))))));
}

function resultView(r) {
  const severe = { error: 'Error', warning: 'Warning', info: 'Note' };
  const link = (text, place) => h('button', { title: 'Show it on the board', onclick: () => goTo(place) }, text);
  const what = (c) => (c.kind === 'track' ? `Track ${digits(c.width)} mm, ${M.layerName(c.layer)}` : c.kind === 'via' ? `Via ${digits(c.width)} mm` : `Pin of ${c.item.slice(2)}`);
  const busiest = r.carriers.filter((c) => c.current != null).sort((a, b) => b.current / b.limit - a.current / a.limit).slice(0, 30);
  const reached = r.loads.filter((l) => l.drop != null).sort((a, b) => Math.abs(b.drop) - Math.abs(a.drop));
  return [
    h('section', {},
      now.stale ? h('div', { class: 'analysis-stale' }, 'The design has changed since this was calculated.') : null,
      r.drop ? h('div', { class: 'analysis-headline' }, withUnit(Math.abs(r.drop.volts), 'V'), ' ', h('small', {}, `${r.drop.percent != null ? `${digits(r.drop.percent)} % ` : ''}${r.drop.volts < 0 ? 'above the source' : 'lost'}`)) : h('div', { class: 'analysis-error' }, 'No load is connected to a source.'),
      r.drop ? h('p', {}, `At most, from ${r.drop.from} to ${r.drop.to}. ${withUnit(r.power, 'W')} turns into heat in the copper.`) : null),
    h('section', {},
      segment('Map', Object.entries(QUANTITIES).map(([k, q]) => [k, q.label]), shownQuantity(), (q) => { setQuantity(q); draw(); }),
      shownLayers().length > 1 ? segment('Layer', shownLayers().map((l) => [l, M.layerName(l)]), state.pcb.layer, setLayer) : null),
    h('section', {}, h('h3', {}, 'Findings'),
      r.findings.map((f) => {
        const place = f.x != null || f.items.length;
        return h(place ? 'button' : 'div', { class: 'analysis-finding', title: place ? 'Show it on the board' : null, onclick: place ? () => goTo(f) : null },
          h('span', { class: 'dot ' + f.severity, role: 'img', 'aria-label': severe[f.severity] }), h('span', {}, f.message));
      })),
    h('section', {},
      folded('loads', `Loads (${reached.length})`, table(['Load', 'Draws', 'Gets', 'Loss'], reached.map((l) => [link(`${l.ref} pad ${l.pin}`, { ...l, items: ['c:' + l.ref] }), withUnit(l.current, 'A'), `${l.voltage.toFixed(3)} V`, withUnit(l.drop, 'V')]))),
      busiest.length ? folded('carriers', 'Tracks and vias that carry most', table(['', 'Carries', 'Sensible', 'Loss'], busiest.map((c) => [
        link(what(c), { ...c, items: [c.item] }), h('span', { class: c.current > c.limit * 1.005 ? 'over' : '' }, withUnit(c.current, 'A'), c.current > c.limit * 1.005 ? ' ▲' : ''), withUnit(c.limit, 'A'), withUnit(c.power, 'W')]))) : null),
    h('section', {}, h('h3', {}, 'What this rests on'), h('ul', {}, r.assumptions.map((a) => h('li', {}, a)))),
  ];
}

function draw(el = panel) {
  panel = el;
  if (!el || !now.open || !M.board()) return;
  if (!M.netNames().includes(now.net)) {
    // Renamed or gone, or the net list is not there yet.
    if (!state.analysis) return;
    now.net = likelyNet();
    forget();
    if (!now.net) return void el.replaceChildren(h('p', {}, 'There are no nets.'));
  }
  const focused = el.contains(document.activeElement) ? document.activeElement.dataset.key : null;
  const scrolled = el.querySelector('.analysis-parts')?.scrollTop;
  el.replaceChildren(...[
    h('section', {}, netView()),
    partsView(),
    optionsView(),
    h('div', { class: 'actions' },
      h('button', { class: 'primary', disabled: now.running, dataset: { key: 'go' }, onclick: () => calculate() }, now.running ? 'Calculating…' : now.result ? 'Calculate again' : 'Calculate'),
      h('button', { class: 'outline', onclick: close }, 'Close')),
    now.error ? h('div', { class: 'analysis-error', role: 'alert' }, now.error) : null,
    ...(now.result ? resultView(now.result) : []),
  ].filter(Boolean));
  if (scrolled) el.querySelector('.analysis-parts').scrollTop = scrolled;
  if (focused) [...el.querySelectorAll('[data-key]')].find((x) => x.dataset.key === focused)?.focus();
}

/** After the browser has moved on to the next field, so that the focus can be put back there. */
const later = (fn) => setTimeout(fn);

on('project', () => { opened++; now.net = null; now.open = false; now.more = false; forget(); refresh(); });
// The result of one layout says nothing about another.
on('config', ({ layout }) => { if (layout) { opened++; forget(); } });
on('change', () => { if (now.result) checkStale(); });
on('theme', drawLegend);
on('layers', drawLegend);
watchPointer();

register({
  id: 'analysis',
  menu: [{ menu: 'tools', group: 'Analysis', label: 'Voltage drop…', mode: 'board', action: open }],
  panels: [{ id: 'analysis', side: 'right', title: 'Voltage drop', mode: 'board', order: 5, when: () => now.open, on: ['change', 'analysis', 'layers'], draw }],
  overlays: [{ id: 'analysis', mode: 'board', title: 'Voltage drop', when: () => now.open && !!now.result, draw: drawMap }],
});

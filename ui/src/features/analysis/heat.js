// Heat: what the parts dissipate, how the board is cooled, the calculation, and what it says. The map is in
// map.js with temperature.js, the work is done by crates/electura-sim (thermal.rs).

import { refresh, showPanel, helpButton } from '../../shell.js';
import { state, on, replaceProject } from '../../store.js';
import { h, toast, fail } from '../../ui.js';
import { call } from '../../core.js';
import { runJob } from '../../jobs.js';
import { setLayer } from '../../board/editor.js';
import * as M from '../../board/model.js';
import { drawMap, leaveMap, setStale, showMap, shownLayers, takeMap } from './map.js';
import { degrees, heatMap } from './temperature.js';
import { digits, readNumber, withUnit } from './scale.js';
import { assumptionsView, basis, findingsView, foldedIn, later, link, natural, numberField, refill, segment, staleView, table, tellTwins } from './widgets.js';

const DEFAULTS = { air: 25, cooling: 'flat', speed: 1, coefficient: 10, emissivity: 0.9, along: 0.81, through: 0.29, plating: 20, boardLimit: 105, partLimit: 125, fineness: 1 };
const COOLING = [['flat', 'Lies flat in still air'], ['upright', 'Stands upright in still air'], ['flow', 'Air blows along it'], ['fixed', 'A number of my own']];
const now = { open: false, options: { ...DEFAULTS }, more: false, running: false, error: null, result: null, basis: null, stale: false };
const folded = foldedIn(new Set());
/** Counts the projects opened, to know a result that came too late. */
let opened = 0;
let panel = null;

// ---- what gives heat --------------------------------------------------------------------------------------

let known = { rev: -1 };
/** What is said about heat in the parts, and the nets with a source and a load. */
function given() {
  if (known.rev !== state.rev) {
    const args = { project: state.project, config: state.config };
    const { feeds } = call('sim.feeds', args);
    const has = (net, kind) => feeds.some((f) => f.net === net && f.kind === kind);
    known = { rev: state.rev, ...call('sim.heatParts', args), nets: [...new Set(feeds.map((f) => f.net))].filter((n) => has(n, 'source') && has(n, 'load')).sort(natural) };
  }
  return known;
}

/** What is likely to get warm comes first among the parts nothing is said about. */
const LIKELY = ['U', 'IC', 'Q', 'T', 'D', 'L', 'R'];
const likely = (ref) => { const i = LIKELY.indexOf(/^\D*/.exec(ref)[0]); return i < 0 ? LIKELY.length : i; };
/** So many parts are listed as they are; of more, only some that nothing is said about. */
const FEW = 8;

function parts() {
  const { parts: fitted, notFitted } = given();
  const said = new Map([...fitted, ...notFitted.map((p) => ({ ...p, unfitted: true }))].map((p) => [p.ref, p]));
  const all = [...new Set(M.board().components.map((c) => c.ref))].filter((ref) => M.schematicComponent(ref)).map((ref) => ({ ref, value: M.schematicComponent(ref)?.value || '', said: said.get(ref) || null }));
  return all.sort((a, b) => !!b.said - !!a.said || likely(a.ref) - likely(b.ref) || natural(a.ref, b.ref));
}

/** Set `power`, `rth` or `rair` of a part: one undo step. */
export function assignHeat(ref, change) {
  try {
    const { project, twins } = call('sim.assignHeat', { project: state.project, config: state.config, ref, ...change });
    if (JSON.stringify(project) === JSON.stringify(state.project)) return draw();
    now.error = null;
    replaceProject(project);
    tellTwins(ref, twins);
  } catch (err) {
    fail(err);
    draw();
  }
}

// ---- calculating ------------------------------------------------------------------------------------------

export async function calculate() {
  if (now.running) return;
  now.running = true;
  now.error = null;
  draw();
  const at = opened, from = basis();
  try {
    const { result } = await runJob('sim.heat', { project: state.project, config: state.config, ...now.options }, { title: 'Heat' });
    if (!result || at !== opened) return;
    if (result.failed) throw new Error(result.failed);
    Object.assign(now, { result, basis: from });
    if (now.open) show();
  } catch (err) {
    if (at === opened) now.error = String(err?.message || err);
  } finally {
    now.running = false;
    refresh();
  }
}

function show() {
  if (!now.result) return;
  showMap(heatMap(now.result));
  checkStale();
  if (!shownLayers().includes(state.pcb.layer)) setLayer(now.result.hottest.layer);
}

function forget() {
  Object.assign(now, { result: null, basis: null, stale: false, error: null });
  showMap(null, 'heat');
}

function checkStale() {
  now.stale = !!now.result && basis() !== now.basis;
  if (now.open) setStale(now.stale);
}

function open() {
  if (!M.board()?.components.length) return toast('There are no components on the board yet. Update the board from the schematic first.');
  const before = now.open;
  takeMap('heat', close);
  now.open = true;
  if (!before) show();
  refresh();
  showPanel('heat');
}

/** The result stays, for when the panel is opened again: it may have taken a while. */
function close() {
  now.open = false;
  leaveMap('heat');
  showMap(null, 'heat');
  refresh();
}

// ---- the panel --------------------------------------------------------------------------------------------

function partView({ ref, value, said }) {
  const several = said?.pins.length > 1;
  const input = (key, unit, what) => {
    const shown = said?.[key] ? String(Number(said[key].toPrecision(6))) : '';
    const enter = (e) => {
      const v = e.target.value.trim() === '' ? 0 : readNumber(e.target.value, unit);
      if (v === null || v < 0) { toast(`'${e.target.value}' is not a number of ${unit}.`, 'error'); e.target.value = shown; return; }
      if (v !== (said?.[key] || 0)) later(() => assignHeat(ref, { [key]: v }));
    };
    return h('input', { value: shown, placeholder: '–', inputmode: 'decimal', spellcheck: false, 'aria-label': `${what} of ${ref}`, dataset: { key: `${key}:${ref}` }, onchange: enter });
  };
  const small = [value, said?.unfitted && 'not fitted', said?.pins.length === 1 && `through ${said.pins[0][0].length === 1 ? 'pin' : 'pins'} ${said.pins[0][0].join(', ')}`].filter(Boolean).join(', ');
  return h('div', { class: 'heat-part' },
    h('div', {}, h('strong', {}, ref), h('small', { title: small }, small)),
    several ? h('span', { title: said.pins.map(([pins, v]) => `pin ${pins.join(', ')}: ${withUnit(v, 'W')}`).join('; ') }, withUnit(said.power, 'W')) : input('power', 'W', 'Watts'),
    input('rth', 'K/W', 'Thermal resistance'),
    input('rair', 'K/W', 'Resistance to the air'));
}

function partsView() {
  const all = parts();
  const set = all.filter((p) => p.said).length;
  const listed = now.more || all.length <= FEW ? all : all.slice(0, Math.max(set, 6));
  const { nets, problems } = given();
  return h('section', {}, h('h3', {}, 'What gives heat'),
    h('p', {}, 'How much does each part dissipate? With its thermal resistance from chip to pads (R θJB or θJC in the datasheet, not θJA) you also learn how warm it gets inside. A heat sink, or a housing that stands up from the board, takes heat straight to the air: enter its resistance from chip to air.'),
    h('div', { class: 'heat-part heat-head' }, h('span', {}, 'Part'), h('span', {}, 'W'), h('span', { title: 'Thermal resistance from chip to pads' }, 'K/W to pads'), h('span', { title: 'Thermal resistance from chip to air past the board: heat sink or housing alone. Not the θJA of a part that is soldered to a board, which has the board in it.' }, 'K/W to air')),
    h('div', { class: 'analysis-parts' }, listed.map(partView)),
    all.length > listed.length ? h('button', { class: 'outline small', onclick: () => { now.more = true; draw(); } }, `Show ${all.length - listed.length} more`) : null,
    problems.map((x) => h('div', { class: 'analysis-finding' }, h('span', { class: 'dot warning' }), h('span', {}, x.message))),
    h('p', {}, nets.length ? `The current in ${nets.join(', ')} warms the copper as well, as entered under Voltage drop.` : 'Current warms the copper too: give a net a source and a load under Voltage drop, and its loss counts.'));
}

function coolingView() {
  const o = now.options;
  const field = (...what) => numberField(o, ...what);
  return h('section', {}, h('h3', {}, 'Cooling'), h('div', { class: 'fields' },
    h('div', { class: 'field' }, h('label', {}, 'The board'), h('select', { 'aria-label': 'Cooling', dataset: { key: 'cooling' }, onchange: (e) => { o.cooling = e.target.value; draw(); } }, COOLING.map(([v, text]) => h('option', { value: v, selected: v === o.cooling }, text)))),
    field('air', 'Air is at', '°C', -60, 150, 'Temperature of the air around the board: inside a housing it is warmer than in the room'),
    o.cooling === 'flow' ? field('speed', 'Air moves at', 'm/s', 0.1, 20, 'A small fan makes about 1 m/s') : null,
    o.cooling === 'fixed' ? field('coefficient', 'Gives off', 'W/(m² K)', 0.5, 5000, 'Heat each side gives off, radiation included') : null),
  folded('options', 'Assumed values', h('div', { class: 'fields' },
    field('boardLimit', 'Board up to', '°C', 0, 400, 'Warmer than this is a warning'),
    field('partLimit', 'Parts up to', '°C', 0, 400, 'Warmer than this inside is a warning'),
    field('emissivity', 'Emissivity', '', 0, 1, 'Radiation as a part of what a black surface does: 0.9 for solder mask of any colour, 0.1 for bare metal'),
    field('along', 'Along board', 'W/(m K)', 0.05, 500, 'How well the board material conducts along the layers'),
    field('through', 'Through board', 'W/(m K)', 0.05, 500, 'How well the board material conducts from side to side'),
    field('plating', 'Hole plating', 'µm', 1, 200, 'Thickness of the copper in vias and plated holes'),
    h('div', { class: 'field' }, h('label', {}, 'Mesh'), segment('Mesh', [[1, 'Normal'], [2, 'Finer']], o.fineness, (v) => { o.fineness = v; draw(); })))));
}

const over = (value, limit) => h('span', { class: value > limit ? 'over' : '' }, degrees(value), value > limit ? ' ▲' : '');

function resultView(r) {
  const { hottest, power, options } = r;
  const aside = r.parts.some((p) => p.aside != null);
  const what = (c) => `${c.kind === 'track' ? `Track ${digits(c.width)} mm, ${M.layerName(c.layer)}` : c.kind === 'via' ? `Via ${digits(c.width)} mm` : `Pin of ${c.item.slice(2)}`} (${c.net})`;
  const from = [power.parts > 0 && `${withUnit(power.parts, 'W')} from parts`, power.copper > 0 && `${withUnit(power.copper, 'W')} from the copper`].filter(Boolean).join(' and ');
  return [
    h('section', {},
      now.stale ? staleView() : null,
      h('div', { class: 'analysis-headline' }, degrees(hottest.temperature), ' ', h('small', {}, 'at the warmest place')),
      h('p', {}, `${digits(hottest.temperature - options.air)} K above the air of ${digits(options.air)} °C; the board is at ${degrees(r.mean)} on average. ${from ? `It has to get rid of ${from}.` : 'Nothing on it gives heat.'}${power.aside > 0 ? ` Of that, ${withUnit(power.aside, 'W')} go straight from parts to the air.` : ''}`),
      shownLayers().length > 1 ? segment('Layer', shownLayers().map((l) => [l, M.layerName(l)]), state.pcb.layer, setLayer) : null),
    findingsView(r, 'heat'),
    h('section', {},
      r.parts.length ? folded('parts', `Parts (${r.parts.length})`, table(['Part', 'Gives', ...(aside ? ['To the air'] : []), 'At its pads', 'Inside'], r.parts.map((p) => [
        link(p.ref, { ...p, items: ['c:' + p.ref] }), withUnit(p.power, 'W'), ...(aside ? [p.aside == null ? '–' : withUnit(p.aside, 'W')] : []), over(p.board, options.boardLimit), p.inside == null ? '–' : over(p.inside, options.partLimit)]))) : null,
      r.nets.length ? folded('nets', `Nets with current (${r.nets.length})`, table(['Net', 'Loss', 'Drop, warm', 'Drop, cold'], r.nets.map((n) => [
        n.net, withUnit(n.power, 'W'), n.drop ? withUnit(Math.abs(n.drop.volts), 'V') : '–', n.coldDrop == null ? '–' : withUnit(Math.abs(n.coldDrop), 'V')]))) : null,
      r.carriers.length ? folded('carriers', 'Warmest tracks and vias', table(['', 'Warmest', 'Carries', 'Loss'], r.carriers.slice(0, 30).map((c) => [
        link(what(c), { ...c, items: [c.item] }), over(c.temperature, options.boardLimit), c.current == null ? '–' : withUnit(c.current, 'A'), withUnit(c.power, 'W')]))) : null),
    assumptionsView(r),
  ];
}

function draw(el = panel) {
  panel = el;
  if (!el || !now.open || !M.board()) return;
  refill(el, [
    partsView(),
    coolingView(),
    h('div', { class: 'actions' },
      h('button', { class: 'primary', disabled: now.running, dataset: { key: 'go' }, onclick: () => calculate() }, now.running ? 'Calculating…' : now.result ? 'Calculate again' : 'Calculate'),
      h('button', { class: 'outline', onclick: close }, 'Close'), helpButton('panel/heat')),
    now.error ? h('div', { class: 'analysis-error', role: 'alert' }, now.error) : null,
    ...(now.result ? resultView(now.result) : []),
  ]);
}

on('project', () => { opened++; now.open = false; now.more = false; leaveMap('heat'); forget(); refresh(); });
on('config', ({ layout }) => { if (layout) { opened++; forget(); } });
on('change', () => { if (now.result) checkStale(); });

/** What it adds to the window; index.js puts it after the voltage drop. */
export const heatFeature = {
  id: 'heat',
  menu: [{ menu: 'tools', group: 'Analysis', label: 'Heat…', mode: 'board', action: open }],
  panels: [{ id: 'heat', side: 'right', title: 'Heat', mode: 'board', order: 5, when: () => now.open, on: ['change', 'analysis', 'layers'], draw }],
  overlays: [{ id: 'heat', mode: 'board', title: 'Heat', when: () => now.open && !!now.result, draw: drawMap }],
};

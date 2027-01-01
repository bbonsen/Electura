// What is set up for a simulation: sources, probes and the run. Every change is one undo step.

import { state, mutate } from '../../store.js';
import { h, toast, icon } from '../../ui.js';
import { later, natural, segment } from '../analysis/widgets.js';
import { netOf, pinOf, waveWords } from './marks.js';
import { namedVoltage, read, written } from './units.js';

export const simulation = () => state.project?.simulation || {};
export const sources = () => simulation().sources || [];
export const probes = () => simulation().probes || [];
export const runOf = () => ({ kind: 'point', ...simulation().run });

/** Change what is set up. */
export const change = (fn) => mutate((project) => {
  const sim = (project.simulation ||= {});
  sim.sources ||= [];
  sim.probes ||= [];
  sim.run ||= { kind: 'point' };
  fn(sim);
});
const freeId = (sim) => `sim${1 + Math.max(0, ...[...sim.sources, ...sim.probes].map((x) => Number(/^sim(\d+)$/.exec(x.id)?.[1] || 0)))}`;
const freeName = (sim, letter) => { for (let n = 1; ; n++) if (!sim.sources.some((s) => s.name.toUpperCase() === `${letter}${n}`)) return `${letter}${n}`; };

/** Put a source on a pin; the voltage is what the net is called after, or 5 V. Returns its id. */
export function addSource(at, offset = null, value = null) {
  let id;
  change((sim) => {
    id = freeId(sim);
    sim.sources.push({ id, name: freeName(sim, 'V'), at, ...(offset ? { offset } : {}), wave: { kind: 'steady', value: value ?? namedVoltage(netOf(at)?.name) ?? 5 } });
  });
  return id;
}
export function addProbe(at, offset = null) {
  let id;
  change((sim) => { id = freeId(sim); sim.probes.push({ id, at, ...(offset ? { offset } : {}) }); });
  return id;
}
export const editItem = (id, fn) => change((sim) => { const x = [...sim.sources, ...sim.probes].find((i) => i.id === id); if (x) fn(x); });
export const removeItem = (id) => change((sim) => { for (const k of ['sources', 'probes']) sim[k] = sim[k].filter((x) => x.id !== id); });
export function moveItem(id, { at, offset }) {
  editItem(id, (x) => { x.at = at; if (offset) x.offset = offset; else delete x.offset; });
}

/** A value with a unit. An empty one is `null` where that means something (`empty`). */
function valueField(key, label, value, unit, set, { empty = null, title = null, least = -Infinity } = {}) {
  return h('div', { class: 'field', title }, h('label', {}, label), h('input', {
    value: written(value, unit), placeholder: empty || '', spellcheck: false, 'aria-label': label, dataset: { key },
    onchange: (e) => {
      const text = e.target.value.trim(), v = text === '' ? null : read(text, unit);
      const wrong = text === '' ? !empty && 'It needs a value.' : v === null ? `'${text}' is not a number${unit ? ` in ${unit}` : ''}.` : v < least || (least === 0 && v === 0) ? 'It has to be above 0.' : null;
      if (wrong) { toast(`${label}: ${wrong}`, 'error'); e.target.value = written(value, unit); return; }
      if (v !== value) later(() => set(v));
    },
  }));
}
const choice = (key, label, options, value, set) => h('div', { class: 'field' }, h('label', {}, label),
  h('select', { 'aria-label': label, dataset: { key }, onchange: (e) => later(() => set(e.target.value)) }, options.map(([v, t]) => h('option', { value: v, selected: v === value }, t))));

const netNames = () => (state.analysis?.netlist?.nets || []).filter((n) => n.nodes.length).map((n) => n.name).sort(natural);
/** Ground or another net, kept as a pin of it. */
function againstField(x, label, ground) {
  const now = x.to ? netOf(x.to)?.name ?? '?' : '';
  return choice(`to:${x.id}`, label, [['', ground ? `${ground} (ground)` : 'Ground'], ...(now === '?' ? [['?', 'A pin that is gone']] : []), ...netNames().filter((n) => n !== ground).map((n) => [n, n])], now,
    (n) => editItem(x.id, (i) => { const pin = n && pinOf(n); if (pin) i.to = pin; else delete i.to; }));
}

const WAVES = [['steady', 'Steady'], ['sine', 'Sine'], ['square', 'Square wave'], ['step', 'One step'], ['points', 'By points']];
/** Another signal keeps the height of the one before it. */
function otherWave(w, kind) {
  const high = { steady: w.value, sine: (w.offset || 0) + (w.amplitude ?? 0), square: w.high, step: w.to, points: w.points?.at(-1)?.[1] }[w.kind] ?? 5;
  const f = w.frequency || 1000;
  switch (kind) {
    case 'sine': return { kind, offset: 0, amplitude: high || 1, frequency: f };
    case 'square': return { kind, low: 0, high: high || 5, frequency: f, duty: 50 };
    case 'step': return { kind, from: 0, to: high || 5, at: 1e-3 };
    case 'points': return { kind, points: [[0, 0], [1e-3, high || 5]] };
    default: return { kind: 'steady', value: high };
  }
}

function pointsField(s, unit) {
  const text = s.wave.points.map(([t, v]) => `${written(t, 's')}  ${written(v, unit)}`).join('\n');
  return h('div', { class: 'field' }, h('label', {}, 'Time, value'), h('textarea', {
    rows: Math.min(8, s.wave.points.length + 1), value: text, spellcheck: false, 'aria-label': 'Time and value, a line for each point', dataset: { key: `points:${s.id}` },
    onchange: (e) => {
      const points = [];
      for (const line of e.target.value.split('\n').filter((l) => l.trim())) {
        const parts = line.trim().split(/\s{2,}|[;\t]/).filter(Boolean);
        const [t, v] = parts.length === 2 ? parts : line.trim().split(/\s+/);
        const p = [read(t ?? '', 's'), read(v ?? '', unit)];
        if (p.includes(null)) { toast(`'${line.trim()}' is not a time and a value, such as 1 ms  5 V.`, 'error'); return; }
        points.push(p);
      }
      if (!points.length || points.some((p, i) => i && p[0] <= points[i - 1][0])) return toast('Each time has to be later than the one above it.', 'error');
      later(() => editItem(s.id, (x) => { x.wave.points = points; }));
    },
  }));
}

function sourceFields(s, ground) {
  const unit = s.current ? 'A' : 'V', w = s.wave;
  const f = (key, label, u, options = {}, value = w[key]) => valueField(`${key}:${s.id}`, label, value, u, (v) => editItem(s.id, (x) => { if (v === null) delete x.wave[key]; else x.wave[key] = v; }), options);
  return [
    h('div', { class: 'field' }, h('label', {}, 'Name'), h('input', { value: s.name, spellcheck: false, 'aria-label': 'Name of the source', dataset: { key: `name:${s.id}` }, onchange: (e) => { const n = e.target.value.trim(); if (n && !sources().some((x) => x !== s && x.name === n)) later(() => editItem(s.id, (x) => { x.name = n; })); else { toast('It needs a name of its own.', 'error'); e.target.value = s.name; } } })),
    h('div', { class: 'field' }, h('label', {}, 'Gives a'), segment('Gives a', [[false, 'Voltage'], [true, 'Current']], !!s.current, (v) => editItem(s.id, (x) => { if (v) x.current = true; else delete x.current; }))),
    choice(`wave:${s.id}`, 'Signal', WAVES, w.kind, (k) => editItem(s.id, (x) => { x.wave = otherWave(x.wave, k); })),
    w.kind === 'steady' ? f('value', s.current ? 'Current' : 'Voltage', unit) : null,
    w.kind === 'sine' ? [f('offset', 'Middle', unit, {}, w.offset ?? 0), f('amplitude', 'Amplitude', unit, { title: 'From the middle to the top' }), f('frequency', 'Frequency', 'Hz', { least: 0 }), f('phase', 'Phase', '°', { empty: '0°' })] : null,
    w.kind === 'square' ? [f('low', 'Low', unit, {}, w.low ?? 0), f('high', 'High', unit), f('frequency', 'Frequency', 'Hz', { least: 0 }), f('duty', 'High for', '%', { title: 'The part of each period that it is high' }, w.duty ?? 50), f('edge', 'Edges take', 's', { empty: 'very short', least: 0 })] : null,
    w.kind === 'step' ? [f('from', 'From', unit, {}, w.from ?? 0), f('to', 'To', unit), f('at', 'After', 's', {}, w.at ?? 0), f('edge', 'The step takes', 's', { empty: 'very short', least: 0 })] : null,
    w.kind === 'points' ? pointsField(s, unit) : null,
    againstField(s, s.current ? 'Current from' : 'Minus side', ground),
    s.current ? null : valueField(`resistance:${s.id}`, 'Resistance', s.resistance ?? null, 'Ω', (v) => editItem(s.id, (x) => { if (v) x.resistance = v; else delete x.resistance; }), { empty: 'none', title: 'Within the source, as a battery has' }),
  ];
}

function probeFields(p, ground) {
  const pin = p.at.split('|').pop();
  return [
    h('div', { class: 'field' }, h('label', {}, 'Name'), h('input', { value: p.name || '', placeholder: 'automatic', spellcheck: false, 'aria-label': 'Name of the probe', dataset: { key: `name:${p.id}` }, onchange: (e) => later(() => editItem(p.id, (x) => { const n = e.target.value.trim(); if (n) x.name = n; else delete x.name; })) })),
    h('div', { class: 'field' }, h('label', {}, 'Measures'), segment('Measures', [[false, 'Voltage'], [true, 'Current']], !!p.current, (v) => editItem(p.id, (x) => { if (v) { x.current = true; delete x.to; } else delete x.current; }))),
    p.current ? h('p', {}, `The current that flows into pin ${pin} of ${refAt(p.at)}.`) : againstField(p, 'Against', ground),
  ];
}

/** The reference of the part a pin belongs to. */
export function refAt(at) {
  const [path, part] = at.split('|');
  return (netOf(at)?.nodes || []).find((n) => n.path === path && n.part === part)?.ref || 'the part';
}

/** One source or probe: a line, and its fields when it is the one that was picked. */
export function itemView(x, { kind, view, label, tint, ground, redraw, show: reveal }) {
  const open = view.chosen === x.id, source = kind === 'source';
  const text = source ? waveWords(x) : x.current ? 'current' : x.to ? 'voltage between two nets' : 'voltage';
  const where = netOf(x.at)?.name;
  return h('div', { class: 'sim-part' + (open ? ' open' : '') },
    h('div', { class: 'sim-line' },
      source ? h('input', { type: 'checkbox', checked: !x.off, title: x.off ? 'Switch it on' : 'Switch it off for now', 'aria-label': `${x.name} is on`, onchange: (e) => later(() => editItem(x.id, (i) => { if (e.target.checked) delete i.off; else i.off = true; })) })
        : h('span', { class: 'sim-key', style: `background:${tint || 'var(--muted)'}` }),
      h('button', { class: 'sim-row', 'aria-expanded': String(open), dataset: { key: `item:${x.id}` }, onclick: () => { view.chosen = open ? null : x.id; if (!open) reveal(x); redraw(); } },
        h('strong', {}, label), h('span', { class: 'sim-what' }, source ? `${text} on ${where ?? 'a pin that is gone'}` : where === undefined ? 'on a pin that is gone' : text)),
      h('button', { class: 'icon small', title: 'Remove', 'aria-label': `Remove ${label}`, onclick: () => removeItem(x.id) }, icon('trash'))),
    open ? h('div', { class: 'sim-inside' }, (source ? sourceFields(x, ground) : probeFields(x, ground)).flat()) : null);
}

// ---- the run ---------------------------------------------------------------------------------------------

export const KINDS = [
  ['point', 'Where it settles', 'All voltages and currents once nothing changes any more.'],
  ['time', 'Over time', 'How the signals go, as on an oscilloscope.'],
  ['sweep', 'With other values', 'What happens when one source or part goes through a range of values.'],
  ['frequency', 'At each frequency', 'How much of a small signal gets through at each frequency: for filters and amplifiers.'],
];

/** Settings to begin with when a kind of run is chosen for the first time. */
export function usual(kind) {
  const on = sources().filter((s) => !s.off);
  if (kind === 'time') {
    const f = Math.min(...on.map((s) => s.wave.frequency).filter(Boolean));
    const late = Math.max(0, ...on.map((s) => (s.wave.kind === 'points' ? s.wave.points.at(-1)[0] : s.wave.kind === 'step' ? s.wave.at || 0 : 0)));
    const changes = on.some((s) => s.wave.kind !== 'steady');
    return { length: Number.isFinite(f) ? Number((5 / f).toPrecision(3)) : late ? late * 5 : 0.01, ...(changes ? {} : { fromOff: true }) };
  }
  if (kind === 'sweep') {
    const s = on[0];
    return { what: s?.id || '', from: 0, to: (s?.wave.value ?? s?.wave.high ?? 5) || 5, points: 101 };
  }
  if (kind === 'frequency') return { from: 10, to: 1e6, perDecade: 20, input: (on.find((s) => s.wave.kind !== 'steady') || on.at(-1))?.id || '' };
  return undefined;
}

export const chooseKind = (kind) => change((sim) => { sim.run.kind = kind; const u = usual(kind); if (u && !sim.run[kind]) sim.run[kind] = u; });

export function runView(check, folded) {
  const run = runOf(), set = (fn) => change((sim) => { sim.run[run.kind] ||= usual(run.kind); fn(sim.run[run.kind], sim.run); });
  const t = run.time || {}, s = run.sweep || {}, f = run.frequency || {};
  const put = (key) => (v) => set((x) => { if (v === null) delete x[key]; else x[key] = v; });
  const refs = new Map(check.parts.flatMap((p) => p.parts.map((k) => [k, p.ref])));
  const swept = [...sources().map((x) => [x.id, x.name]), ...check.sweeps.map((k) => [k, refs.get(k) || k]).sort((a, b) => natural(a[1], b[1]))];
  const source = sources().find((x) => x.id === s.what), unit = source ? (source.current ? 'A' : 'V') : check.parts.find((p) => p.parts.includes(s.what))?.kind === 'battery' ? 'V' : 'Ω';
  const gone = (list, id) => (list.some((x) => x[0] === id) ? list : [[id, id ? 'Something that is gone' : 'Choose…'], ...list]);
  return h('section', {}, h('h3', {}, 'What do you want to know?'),
    segment('What do you want to know?', KINDS.map(([k, name]) => [k, name]), run.kind, chooseKind),
    h('p', {}, KINDS.find((k) => k[0] === run.kind)[2]),
    h('div', { class: 'fields' },
      run.kind === 'time' ? [
        valueField('length', 'Length', t.length ?? null, 's', put('length'), { least: 0, title: 'How long the circuit is followed' }),
        choice('from', 'Begins', [['off', 'at switch-on'], ['settled', 'once settled']], t.fromOff ? 'off' : 'settled', (v) => set((x) => { if (v === 'off') x.fromOff = true; else delete x.fromOff; }))] : null,
      run.kind === 'sweep' ? [
        choice('what', 'Changes', gone(swept, s.what || ''), s.what || '', (v) => set((x) => { const part = !sources().some((i) => i.id === v); if (part && !(x.from > 0)) { x.from = 100; x.to = 1e4; x.log = true; } x.what = v; })),
        valueField('sweep-from', 'From', s.from ?? null, unit, put('from')), valueField('sweep-to', 'To', s.to ?? null, unit, put('to')),
        valueField('points', 'Points', s.points ?? null, '', (v) => set((x) => { x.points = Math.round(v); }), { least: 2 }),
        choice('log', 'Steps', [['', 'equal'], ['log', 'equal factors']], s.log ? 'log' : '', (v) => set((x) => { if (v) x.log = true; else delete x.log; }))] : null,
      run.kind === 'frequency' ? [
        choice('input', 'Signal from', gone(sources().map((x) => [x.id, x.name]), f.input || ''), f.input || '', (v) => set((x) => { x.input = v; })),
        valueField('f-from', 'From', f.from ?? null, 'Hz', put('from'), { least: 0 }), valueField('f-to', 'To', f.to ?? null, 'Hz', put('to'), { least: 0 })] : null),
    folded('run', 'More settings', h('div', { class: 'fields' },
      run.kind === 'time' ? valueField('step', 'Longest step', t.step ?? null, 's', put('step'), { empty: 'chosen for you', least: 0, title: 'Shorter steps are more exact and take longer' }) : null,
      run.kind === 'frequency' ? valueField('decade', 'Points', f.perDecade ?? 20, '', (v) => set((x) => { x.perDecade = Math.round(v); }), { least: 1, title: 'For every tenfold of the frequency' }) : null,
      valueField('temperature', 'Temperature', run.temperature ?? null, '°C', (v) => change((sim) => { if (v === null) delete sim.run.temperature; else sim.run.temperature = v; }), { empty: '27 °C', title: 'Of all parts' }),
      choice('ground', 'Ground', [['', check.ground && !run.ground ? `${check.ground} (found by its name)` : 'Found by its name'], ...netNames().map((n) => [n, n])], run.ground || '', (v) => change((sim) => { if (v) sim.run.ground = v; else delete sim.run.ground; })))));
}

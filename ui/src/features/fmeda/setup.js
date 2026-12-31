// The other tabs: goals, mechanisms, and the conditions the numbers hold for.

import { h, icon } from '../../ui.js';
import { confirm } from '../../platform.js';
import { ask, edit, goals, goalWord, isIso, levels, mechanisms, mission, newGoal, newMechanism, safety } from './model.js';
import { numberInput, pick } from './parts.js';

const field = (label, input, cls = '') => h('label', { class: cls }, h('span', {}, label), input);
const name = (label, value, onchange, placeholder) => h('input', { type: 'text', 'aria-label': label, 'data-key': label, value, placeholder, onchange: (e) => onchange(e.target.value.trim()) });

/** How many failures were judged for a goal, or rely on a mechanism. */
const uses = (test) => Object.values(safety().parts || {}).flatMap((p) => p.modes || []).flatMap((m) => Object.entries(m.effects || {})).filter(([goal, e]) => test(goal, e)).length;

const ARCHITECTURES = [['1oo1', '1oo1: one channel'], ['1oo2', '1oo2: two, one is enough'], ['2oo2', '2oo2: two, both needed'], ['2oo3', '2oo3: three, two needed']];

async function removeGoal(g) {
  const n = uses((goal) => goal === g.id);
  if (n && !await confirm(`Remove "${g.name}"? What was said about ${n} ${n === 1 ? 'failure' : 'failures'} for it goes with it.`)) return;
  edit((s) => {
    s.goals = s.goals.filter((x) => x.id !== g.id);
    for (const p of Object.values(s.parts)) for (const m of p.modes || []) if (m.effects) delete m.effects[g.id];
  });
}

function goalCard(g, i, ctx) {
  const set = (fn) => edit((s) => fn(s.goals[i]));
  const number = i + 1;
  const redundant = g.architecture === '1oo2' || g.architecture === '2oo3';
  return h('div', { class: 'fmeda-card' },
    h('div', { class: 'fmeda-fields' },
      field(isIso() ? 'What must not happen, or must always hold' : 'What the function does', name(`Name of goal ${number}`, g.name, (v) => set((x) => { x.name = v || `Goal ${number}`; })), 'long'),
      field('Target', pick(`Target of goal ${number}`, levels().some((l) => l[0] === g.target) ? g.target : '', [['', 'Choose…', 'off'], ...levels()], (v) => set((x) => { x.target = v; }))),
      h('button', { class: 'icon', title: 'Remove', 'aria-label': `Remove ${g.name}`, onclick: () => ctx.act(() => removeGoal(g)) }, icon('trash'))),
    isIso() ? null : h('div', { class: 'fmeda-fields' },
      field('How often it is needed', pick(`Demand of goal ${number}`, g.lowDemand ? 'low' : 'high', [['low', 'At most once a year'], ['high', 'More often, or always']], (v) => set((x) => { x.lowDemand = v === 'low'; }))),
      field('Type of element', pick(`Element of goal ${number}`, g.element || 'B', [['A', 'A: all failures are known'], ['B', 'B: complex, such as a processor']], (v) => set((x) => { x.element = v; }))),
      field('Channels like this one', pick(`Channels of goal ${number}`, g.architecture || '1oo1', ARCHITECTURES, (v) => set((x) => { x.architecture = v; }))),
      redundant ? field('Common cause β, %', numberInput(`β of goal ${number}`, g.beta ?? 10, (v) => set((x) => { x.beta = v; }), { most: 100 }), 'short') : null,
      redundant ? field('Detected βD, %', numberInput(`βD of goal ${number}`, g.betaDetected ?? 5, (v) => set((x) => { x.betaDetected = v; }), { most: 100 }), 'short') : null));
}

export function goalsTab(ctx) {
  const add = () => { const g = newGoal(`Goal ${goals().length + 1}`, isIso() ? 'B' : '2'); edit((s) => { s.goals.push(g); }); ctx.choose(g.id); };
  return h('div', { class: 'fmeda-page' },
    h('p', {}, isIso()
      ? 'A safety goal says what the device must never do, or must always do, with the ASIL from your hazard analysis. Every failure of every part is judged for each goal.'
      : 'A safety function brings the equipment into a safe state, with the SIL from your risk analysis. Every failure of every part is judged for each function.'),
    goals().map((g, i) => goalCard(g, i, ctx)),
    h('button', { class: 'outline small', onclick: add }, `Add a ${goalWord()}`));
}

async function removeMechanism(m) {
  const n = uses((_, e) => e.mechanism === m.id || e.reportedBy === m.id);
  if (n && !await confirm(`Remove "${m.name}"? ${n} ${n === 1 ? 'failure relies' : 'failures rely'} on it and will count as not controlled.`)) return;
  edit((s) => {
    s.mechanisms = s.mechanisms.filter((x) => x.id !== m.id);
    for (const p of Object.values(s.parts)) {
      for (const e of (p.modes || []).flatMap((x) => Object.values(x.effects || {}))) {
        if (e.mechanism === m.id) delete e.mechanism;
        if (e.reportedBy === m.id) delete e.reportedBy;
      }
    }
  });
}

export function mechanismsTab(ctx) {
  const set = (i, fn) => edit((s) => fn(s.mechanisms[i]));
  const put = (key) => (i, v) => set(i, (x) => { if (v == null) delete x[key]; else x[key] = v; });
  const [covers, reports] = [put('coverage'), put('latentCoverage')];
  return h('div', { class: 'fmeda-page' },
    h('p', {}, 'A mechanism notices or controls failures: a watchdog, a comparison of two sensors, a fuse. State which part of the failures it covers. The standards give typical values of 60, 90 and 99 %, which you have to justify.',
      isIso() ? ' A failure that is controlled but never reported stays hidden until a second one comes: state which part of the covered failures the driver, or a test, gets to know about.' : ''),
    mechanisms().map((m, i) => {
      const n = uses((_, e) => e.mechanism === m.id || e.reportedBy === m.id);
      return h('div', { class: 'fmeda-card' }, h('div', { class: 'fmeda-fields' },
        field('Mechanism', name(`Name of mechanism ${i + 1}`, m.name, (v) => set(i, (x) => { x.name = v || `Mechanism ${i + 1}`; })), 'long'),
        field('Covers, %', numberInput(`Mechanism ${i + 1} covers`, m.coverage, (v) => covers(i, v), { empty: true, most: 100 }), 'short'),
        isIso() ? field('Reports of these, %', numberInput(`Mechanism ${i + 1} reports`, m.latentCoverage, (v) => reports(i, v), { empty: true, most: 100 }), 'short') : null,
        h('span', { class: 'muted fmeda-uses' }, n ? `Used for ${n} ${n === 1 ? 'failure' : 'failures'}` : 'Not used yet'),
        h('button', { class: 'icon', title: 'Remove', 'aria-label': `Remove ${m.name}`, onclick: () => ctx.act(() => removeMechanism(m)) }, icon('trash'))));
    }),
    h('button', { class: 'outline small', onclick: () => edit((s) => { s.mechanisms.push(newMechanism(`Mechanism ${s.mechanisms.length + 1}`)); }) }, 'Add a mechanism'));
}

export function conditionsTab(result, ctx) {
  const m = mission();
  const hours = (label, key) => field(label, numberInput(label, m[key], (v) => edit((s) => { s.mission[key] = v; })), 'short');
  // The rates from the handbook hold for a place: look them up again in the same undo step.
  const place = (key) => (v) => ctx.act(() => {
    const project = structuredClone(ctx.project());
    project.safety = { ...safety(), mission: { ...m, [key]: v } };
    ask('fmeda.draft', { project, config: ctx.config, refs: [], refresh: true });
  });
  return h('div', { class: 'fmeda-page' },
    h('h3', {}, 'Use'),
    h('div', { class: 'fmeda-fields' },
      field('Where it is used', pick('Where it is used', m.environment, [['benign', 'Indoors, 30 °C, no vibration'], ['fixed', 'Fixed equipment, 40 °C'], ['mobile', 'In a vehicle, 45 °C, vibration']], place('environment'))),
      field('Quality of the parts', pick('Quality of the parts', m.quality, [['commercial', 'Commercial'], ['military', 'Military']], place('quality'))),
      isIso() ? hours('Hours in use, in its life', 'lifetime') : null,
      isIso() ? null : hours('Hours between tests', 'proofTest'),
      isIso() ? null : hours('Repair after a test, hours', 'repair'),
      isIso() ? null : hours('Repair after detection, hours', 'restoration')),
    h('p', { class: 'muted' }, 'The place and the quality change the failure rates from the handbook. Rates you entered or loaded stay as they are.'),
    h('h3', {}, 'What the result rests on'),
    h('ul', {}, result.assumptions.map((a) => h('li', {}, a))),
    h('h3', {}, 'Where the numbers to begin with are from'),
    h('ul', {}, h('li', {}, 'Failure rates: MIL-HDBK-217F, Notice 2 (1995), appendix A, parts count.'), h('li', {}, 'Failure modes: MIL-HDBK-338B (1998), table 7.8-1.')),
    h('p', { class: 'muted' }, 'Tables such as SN 29500 and IEC 61709 are not included, as they may not be passed on. If you have one, load your values with Parts → More… → Load a table.'),
    h('h3', {}, 'A table of your own'),
    h('p', {}, 'A CSV file with titles in its first line. A column ', h('code', {}, 'ref'), ', ', h('code', {}, 'part'), ' (part number, LCSC number or value) or ', h('code', {}, 'class'), ' (a kind of component, by its name in the list) says what a line is for, and ', h('code', {}, 'rate'), ' gives the failure rate in FIT. For failure modes add ', h('code', {}, 'mode'), ' and ', h('code', {}, 'share'), ' in percent, one line for each; ', h('code', {}, 'source'), ' says where the numbers are from.'));
}

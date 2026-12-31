// What the FMEDA screen works on: the entries in the project, and the words for them.

import { state, mutate, replaceProject, uid } from '../../store.js';
import { call } from '../../core.js';

export const STANDARDS = [['iso26262', 'ISO 26262'], ['iec61508', 'IEC 61508']];
export const MISSION = { environment: 'mobile', quality: 'commercial', lifetime: 10000, proofTest: 8760, repair: 8, restoration: 8 };

export const safety = () => state.project.safety || { standard: 'iso26262', goals: [], mechanisms: [], parts: {}, mission: MISSION };
export const isIso = () => safety().standard !== 'iec61508';
export const goals = () => safety().goals || [];
export const mechanisms = () => safety().mechanisms || [];
export const mission = () => ({ ...MISSION, ...safety().mission });
export const levels = () => (isIso() ? ['A', 'B', 'C', 'D'] : ['1', '2', '3', '4']).map((x) => [x, `${isIso() ? 'ASIL' : 'SIL'} ${x}`]);
export const level = (target) => levels().find((l) => l[0] === target)?.[1] || 'No target';
export const goalWord = () => (isIso() ? 'safety goal' : 'safety function');

/** What a failure can do to a goal, in the words of the standard. */
export const effects = () => (isIso()
  ? [['violates', 'Violates the goal'], ['contributes', 'Only with another fault'], ['safe', 'Safe'], ['unrelated', 'Not related']]
  : [['violates', 'Dangerous'], ['safe', 'Safe'], ['unrelated', 'Not related']]);
/** The same in a word or two, for `n` failures of a part. */
export const short = (kind, n = 1) => ({ violates: !isIso() ? 'dangerous' : n > 1 ? 'violate' : 'violates', contributes: 'with another', safe: 'safe', unrelated: 'not related' })[kind];

/** Change what was entered: one undo step. */
export const edit = (fn) => mutate((p) => {
  p.safety ||= { standard: 'iso26262', mission: { ...MISSION } };
  for (const [key, empty] of [['goals', []], ['mechanisms', []], ['parts', {}]]) p.safety[key] ||= empty;
  p.safety.mission ||= { ...MISSION };
  fn(p.safety);
});

export const newGoal = (name, target = 'B') => ({ id: uid('goal'), name, target, ...(isIso() ? {} : { element: 'B', architecture: '1oo1', beta: 10, betaDetected: 5 }) });
export const newMechanism = (name) => ({ id: uid('mechanism'), name });

/** Let the core change the project: one undo step. Returns what it says besides the project. */
export function ask(cmd, args) {
  const { project, ...rest } = call(cmd, { project: state.project, ...args });
  replaceProject(project);
  return rest;
}

/** A number as people write it, or null. */
export function readNumber(text) {
  const t = String(text).trim().replace(/\s|%$/g, '').replace(',', '.');
  return /^\+?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?$/i.test(t) ? Number(t) : null;
}

/** Three digits that count; four from 10 on. */
export function digits(x) {
  if (!Number.isFinite(x)) return '';
  if (x !== 0 && Math.abs(x) < 0.001) return x.toExponential(1);
  return Number(x.toPrecision(Math.abs(x) >= 10 ? 4 : 3)).toLocaleString('en', { maximumFractionDigits: 6 });
}

const TENTH = '⁰¹²³⁴⁵⁶⁷⁸⁹';
const power = (n) => '10' + [...String(n)].map((c) => (c === '-' ? '⁻' : TENTH[c])).join('');

/** A metric or its limit, with the unit. */
export function shown(value, unit) {
  if (value == null) return 'nothing counts';
  if (unit === 'SIL') return value ? `SIL ${value}` : 'none';
  if (unit === '%') {
    // Rounded down: 89.96 % must not look like the 90 % it misses.
    const places = value > 99.9 ? 3 : value >= 99 ? 2 : 1;
    return `${Number((Math.floor(value * 10 ** places + 1e-6) / 10 ** places).toFixed(places))} %`;
  }
  if (unit === 'FIT') return `${digits(value)} FIT`;
  if (!value) return `0 ${unit}`.trim();
  const [m, e] = value.toExponential(1).split('e');
  return `${m === '1.0' ? '' : m + ' · '}${power(Number(e))} ${unit}`.trim();
}

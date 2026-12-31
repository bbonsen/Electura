// The table of parts: one row for each, which folds out to its failure modes.

import { h, icon, toast } from '../../ui.js';
import { ask, digits, edit, effects, goals, isIso, mechanisms, readNumber, safety, short } from './model.js';

const STEP = 200;
/** What is folded out, chosen and looked for. Kept while the dialog redraws itself. */
export const view = { unfolded: new Set(), picked: new Set(), filter: '', open: false, only: null, most: STEP, bulk: { kind: '', mechanism: '' } };
export const forget = () => { view.unfolded.clear(); view.picked.clear(); Object.assign(view, { filter: '', open: false, only: null, most: STEP }); };

const REASONS = {
  'no-entry': 'not in the table', 'no-rate': 'no failure rate', 'no-modes': 'no failure modes', shares: 'shares are not 100 %', 'part-changed': 'part has changed',
  'mechanism-gone': 'mechanism is gone', 'not-judged': 'not judged', 'not-accepted': 'suggestions to accept', 'all-safe': 'cannot do harm',
};

export const pick = (label, value, options, onchange, attrs = {}) => h('select', { 'aria-label': label, 'data-key': label, onchange: (e) => onchange(e.target.value), ...attrs },
  options.map(([v, text, group]) => h('option', { value: v, selected: v === value, disabled: group === 'off' }, text)));

/** An input for a number. What is no number is put back, with a message. */
export function numberInput(label, value, onchange, { empty = false, unit = '', most = Infinity } = {}) {
  return h('input', {
    type: 'text', inputMode: 'decimal', 'aria-label': label, 'data-key': label, value: value == null ? '' : String(value), title: unit,
    onchange: (e) => {
      const text = e.target.value.trim();
      const n = readNumber(text);
      if ((!text && empty) || (n != null && n <= most)) return onchange(text ? n : null);
      e.target.value = value == null ? '' : String(value);
      toast(`"${text}" is not a number${most === 100 ? ' from 0 to 100' : ''}.`, 'error');
    },
  });
}

const words = (label, value, onchange, attrs = {}) => h('input', { type: 'text', 'aria-label': label, 'data-key': label, value: value || '', spellcheck: false, onchange: (e) => onchange(e.target.value.trim()), ...attrs });

function classOptions(classes) {
  const groups = Map.groupBy ? Map.groupBy(classes, (c) => c.group) : classes.reduce((m, c) => m.set(c.group, [...(m.get(c.group) || []), c]), new Map());
  return (value) => [...groups].map(([name, list]) => h('optgroup', { label: name }, list.map((c) => h('option', { value: c.id, selected: c.id === value }, c.name))));
}

/** Rows that pass the filter. */
export function visible(result) {
  const wordsOf = view.filter.toLowerCase().split(/\s+/).filter(Boolean);
  return result.parts.filter((p) => {
    if (view.open && !p.open.length) return false;
    if (view.only && !view.only.refs.includes(p.ref)) return false;
    const text = `${p.ref} ${p.value} ${p.mpn} ${p.className}`.toLowerCase();
    return wordsOf.every((w) => text.includes(w));
  });
}

/** What the failures of a part do to the goal, in a few words. */
function summary(part, entry, goal) {
  if (!entry) return h('span', { class: 'fmeda-open' }, 'not in the table');
  if (!entry.modes?.length) return h('span', { class: 'muted' }, entry.class === 'none' ? 'cannot fail' : '');
  if (!goal) return null;
  const kinds = entry.modes.map((m) => m.effects?.[goal.id]);
  const count = (test) => kinds.filter(test).length;
  const out = [];
  for (const [kind] of effects()) {
    const n = count((e) => e?.kind === kind);
    if (n) out.push(h('span', { class: 'fmeda-tag ' + kind }, n === kinds.length ? short(kind) : `${n} ${short(kind, n)}`));
  }
  const open = count((e) => !e || !effects().some((x) => x[0] === e.kind));
  if (open) out.push(h('span', { class: 'fmeda-tag open' }, open === kinds.length ? 'not judged' : `${open} not judged`));
  return out;
}

function modeRow(part, entry, mode, i, goal, change) {
  const of = (label) => `${label} of ${part.ref}, ${mode.name || 'failure mode ' + (i + 1)}`;
  const effect = goal && mode.effects?.[goal.id];
  const set = (fn) => change((x) => fn(x.modes[i]));
  const harmful = effect && ['violates', 'contributes'].includes(effect.kind);
  const list = (none) => [['', none], ...mechanisms().map((m) => [m.id, m.name])];
  const known = effects().some((x) => x[0] === effect?.kind);
  const left = part.modes[i]?.splits[goal?.id];
  const harm = left ? left.single + left.residual + left.latent + left.undetected : null;
  return h('tr', {},
    h('td', {}, words(of('Name'), mode.name, (v) => set((m) => { m.name = v; }))),
    h('td', { class: 'num' }, numberInput(of('Share in percent'), mode.share, (v) => set((m) => { m.share = v; }), { most: 100 })),
    h('td', { class: 'num muted' }, part.modes[i]?.rate == null ? '' : digits(part.modes[i].rate)),
    h('td', {}, goal ? pick(of('Effect'), known ? effect.kind : '', [['', 'Not judged'], ...effects()], (kind) => set((m) => {
      m.effects ||= {};
      if (!kind) delete m.effects[goal.id];
      else {
        const { mechanism, reportedBy, note } = m.effects[goal.id] || {};
        const keep = kind === 'violates' || kind === 'contributes';
        m.effects[goal.id] = { kind, ...(note ? { note } : {}), ...(keep && kind === 'violates' && mechanism ? { mechanism } : {}), ...(keep && reportedBy ? { reportedBy } : {}) };
      }
    }), { class: 'fmeda-effect ' + (known ? effect.kind : 'open') }) : null,
    effect?.suggested ? h('button', { class: 'outline small', onclick: () => set((m) => { delete m.effects[goal.id].suggested; }) }, 'Accept suggestion') : null),
    h('td', {}, effect?.kind === 'violates' && known ? pick(of('Mechanism'), effect.mechanism || '', list('Nothing controls it'), (v) => set((m) => { if (v) m.effects[goal.id].mechanism = v; else delete m.effects[goal.id].mechanism; })) : null),
    isIso() ? h('td', {}, harmful && (effect.kind === 'contributes' || effect.mechanism) ? pick(of('Reported by'), effect.reportedBy || '', list(effect.mechanism ? 'The same mechanism' : 'Nobody'), (v) => set((m) => { if (v) m.effects[goal.id].reportedBy = v; else delete m.effects[goal.id].reportedBy; })) : null) : null,
    h('td', { class: 'num' + (harm > 0 ? ' fmeda-harm' : ' muted') }, harm == null ? '' : digits(harm)),
    h('td', {}, effect ? words(of('Reason'), effect.note, (v) => set((m) => { if (v) m.effects[goal.id].note = v; else delete m.effects[goal.id].note; }), { placeholder: 'Why' }) : null),
    h('td', {}, h('button', { class: 'icon small', title: 'Remove this failure mode', 'aria-label': of('Remove'), onclick: () => change((x) => { x.modes.splice(i, 1); }) }, icon('trash'))));
}

function details(part, entry, goal, ctx) {
  const change = (fn) => edit((s) => fn(s.parts[part.entry]));
  // A number a person enters is theirs from then on: a change of the conditions leaves it alone.
  const own = (fn) => change((x) => { fn(x); if (x.basis !== 'own') { x.basis = 'own'; x.source = ''; } });
  const reclass = (id) => ctx.act(() => ask('fmeda.draft', { config: ctx.config, refs: [part.ref], class: id }));
  const modes = entry.modes || [];
  const sum = modes.reduce((n, m) => n + (m.share || 0), 0);
  return h('div', { class: 'fmeda-details' },
    h('div', { class: 'fmeda-fields' },
      h('label', {}, h('span', {}, 'Kind of component'), h('select', { 'aria-label': `Kind of ${part.ref}`, 'data-key': `Kind of ${part.ref}`, onchange: (e) => reclass(e.target.value) }, ctx.classOptions(entry.class || 'other'))),
      h('label', { class: 'short' }, h('span', {}, 'Failure rate in FIT'), numberInput(`Rate of ${part.ref} in FIT`, entry.rate, (v) => own((x) => { if (v == null) delete x.rate; else x.rate = v; }), { empty: true, unit: 'Failures in 1,000,000,000 hours' })),
      h('label', { class: 'long' }, h('span', {}, 'Where the numbers are from'), words(`Source for ${part.ref}`, entry.source, (v) => change((x) => { x.source = v; }), { placeholder: 'Data sheet, reliability report or table' })),
      h('button', { class: 'outline small', onclick: () => ctx.show(part) }, 'Show the part')),
    part.open.includes('part-changed') ? h('div', { class: 'fmeda-changed' },
      h('span', {}, changed(entry, part), ' Check that the kind, the rate and the failure modes still fit.'),
      h('button', { class: 'outline small', onclick: () => ctx.act(() => ask('fmeda.confirm', { config: ctx.config, refs: [part.ref] })) }, 'They still fit')) : null,
    modes.length ? h('table', { class: 'fmeda-modes' },
      h('thead', {}, h('tr', {}, ['Failure mode', 'Share, %', 'FIT', goal ? 'What it does' : '', 'Controlled by', ...(isIso() ? ['Reported by'] : []), 'Left, FIT', 'Reason', ''].map((t) => h('th', { class: /^(Share|FIT|Left)/.test(t) ? 'num' : null }, t)))),
      h('tbody', {}, modes.map((m, i) => modeRow(part, entry, m, i, goal, change)))) : null,
    h('div', { class: 'fmeda-row' },
      h('button', { class: 'outline small', onclick: () => change((x) => { x.modes = [...(x.modes || []), { name: 'Failure', share: Math.max(0, Math.round((100 - sum) * 10) / 10) }]; }) }, 'Add a failure mode'),
      modes.length && Math.abs(sum - 100) > 1 ? h('span', { class: 'fmeda-open' }, `The shares add up to ${digits(sum)} %.`) : null));
}

const changed = (entry, part) => {
  const was = entry.checked || {};
  return was.value !== part.value ? `The value was "${was.value || 'empty'}" and is now "${part.value || 'empty'}".` : (was.mpn || '') !== part.mpn ? `The part number was "${was.mpn || 'empty'}" and is now "${part.mpn || 'empty'}".` : 'The footprint has changed.';
};

function row(part, goal, ctx) {
  const entry = part.entry && safety().parts[part.entry];
  const open = view.unfolded.has(part.ref);
  const toggle = () => {
    if (!entry) return ctx.act(() => { ask('fmeda.draft', { config: ctx.config, refs: [part.ref] }); view.unfolded.add(part.ref); });
    if (open) view.unfolded.delete(part.ref); else view.unfolded.add(part.ref);
    ctx.draw();
  };
  const splits = goal ? part.modes.map((m) => m.splits[goal.id]).filter(Boolean) : [];
  const harm = splits.reduce((n, s) => n + s.single + s.residual + s.latent + s.undetected, 0);
  const why = part.open.map((c) => REASONS[c] || c).join(', ');
  return [
    h('div', { class: 'fmeda-part' + (open ? ' open' : '') },
      h('input', { type: 'checkbox', 'aria-label': `Choose ${part.ref}`, 'data-key': `Choose ${part.ref}`, checked: view.picked.has(part.ref), onchange: (e) => { if (e.target.checked) view.picked.add(part.ref); else view.picked.delete(part.ref); ctx.draw(); } }),
      h('button', { class: 'plain fmeda-name', 'data-key': `Open ${part.ref}`, 'aria-expanded': String(open), onclick: toggle },
        h('span', { class: 'fmeda-turn' }, icon('enter')),
        h('strong', {}, part.ref), h('span', { class: 'fmeda-value' }, part.value),
        h('span', { class: 'fmeda-class' }, part.className),
        h('span', { class: 'num' }, part.rate == null ? h('span', { class: 'fmeda-open' }, entry ? 'no rate' : '') : digits(part.rate)),
        h('span', { class: 'fmeda-tags' }, summary(part, entry, goal)),
        h('span', { class: 'num' + (harm > 0 ? ' fmeda-harm' : ' muted') }, splits.length ? digits(harm) : ''),
        h('span', { class: 'fmeda-why', title: why }, why ? h('span', { class: 'dot ' + (part.open.every((c) => c === 'all-safe') ? 'warning' : 'error') }) : null))),
    open && entry ? details(part, entry, goal, ctx) : null,
  ];
}

/** What can be done to all chosen parts at once. */
function bulkBar(result, goal, ctx) {
  const refs = result.parts.filter((p) => view.picked.has(p.ref)).map((p) => p.ref);
  if (!refs.length) return null;
  const { bulk } = view;
  const modes = result.parts.filter((p) => refs.includes(p.ref) && p.entry).map((p) => safety().parts[p.entry]);
  const suggested = goal && modes.some((e) => e?.modes?.some((m) => m.effects?.[goal.id]?.suggested));
  const judge = () => ctx.act(() => {
    if (result.parts.some((p) => refs.includes(p.ref) && !p.entry)) ask('fmeda.draft', { config: ctx.config, refs });
    ask('fmeda.judge', { config: ctx.config, refs, goal: goal.id, kind: bulk.kind, mechanism: bulk.kind === 'violates' && bulk.mechanism ? bulk.mechanism : null });
  });
  const accept = () => edit((s) => {
    for (const p of result.parts) if (refs.includes(p.ref) && p.entry) for (const m of s.parts[p.entry].modes || []) if (m.effects?.[goal.id]) delete m.effects[goal.id].suggested;
  });
  return h('div', { class: 'fmeda-bulk' },
    h('strong', {}, refs.length === 1 ? refs[0] : `${refs.length} parts`),
    goal ? h('span', {}, `All failures, for "${goal.name}":`) : h('span', {}, `Add a goal to say what their failures do.`),
    goal ? pick('Effect for all chosen', bulk.kind, [['', 'Choose…'], ...effects()], (v) => { bulk.kind = v; ctx.draw(); }) : null,
    goal && bulk.kind === 'violates' && mechanisms().length ? pick('Mechanism for all chosen', bulk.mechanism, [['', 'Nothing controls it'], ...mechanisms().map((m) => [m.id, m.name])], (v) => { bulk.mechanism = v; }) : null,
    goal ? h('button', { class: 'primary small', disabled: !bulk.kind, onclick: judge }, 'Apply') : null,
    suggested ? h('button', { class: 'outline small', onclick: accept }, 'Accept suggestions') : null,
    h('span', { class: 'spacer' }),
    h('button', { class: 'plain small', onclick: () => { view.picked.clear(); ctx.draw(); } }, 'Clear'));
}

export function partsTab(result, goal, ctx) {
  ctx.classOptions = classOptions(ctx.classes);
  const all = visible(result);
  const rows = all.slice(0, view.most);
  const missing = result.parts.filter((p) => !p.entry).length;
  const filter = h('input', { type: 'text', class: 'fmeda-filter', 'aria-label': 'Filter the parts', 'data-key': 'filter', placeholder: 'Reference, value or kind', value: view.filter, spellcheck: false, oninput: (e) => { view.filter = e.target.value; view.most = STEP; ctx.draw(); } });
  const everything = all.length > 0 && all.every((p) => view.picked.has(p.ref));
  return [
    h('div', { class: 'fmeda-bar' }, filter,
      h('label', { class: 'fmeda-check' }, h('input', { type: 'checkbox', 'data-key': 'only open', checked: view.open, onchange: (e) => { view.open = e.target.checked; ctx.draw(); } }), 'Only open'),
      view.only ? h('button', { class: 'outline small', title: 'Show all parts again', onclick: () => { view.only = null; ctx.draw(); } }, `${view.only.title} ✕`) : null,
      h('span', { class: 'spacer' }),
      missing ? h('button', { class: 'primary small', onclick: () => ctx.fill() }, `Fill in ${missing} ${missing === 1 ? 'part' : 'parts'}`) : null,
      h('button', { class: 'outline small', onclick: (e) => ctx.more(e.currentTarget) }, 'More…')),
    h('div', { class: 'fmeda-list' },
      h('div', { class: 'fmeda-part fmeda-titles' },
        h('input', { type: 'checkbox', 'aria-label': 'Choose all parts shown', 'data-key': 'all', checked: everything, onchange: () => { for (const p of all) if (everything) view.picked.delete(p.ref); else view.picked.add(p.ref); ctx.draw(); } }),
        h('div', { class: 'fmeda-name' }, h('span', { class: 'fmeda-turn' }), h('span', {}, 'Part'), h('span', {}, 'Value'), h('span', {}, 'Kind'), h('span', { class: 'num' }, 'FIT'), h('span', {}, goal ? 'What its failures do' : ''), h('span', { class: 'num' }, goal ? 'Left, FIT' : ''), h('span', {}))),
      rows.flatMap((p) => row(p, goal, ctx)),
      all.length > rows.length ? h('button', { class: 'outline small fmeda-more', onclick: () => { view.most += STEP; ctx.draw(); } }, `Show more (${all.length - rows.length} left)`) : null,
      all.length ? null : h('div', { class: 'empty' }, result.parts.length ? 'No part fits this filter.' : 'There are no parts on the sheets yet.')),
    // Below the list: above it, choosing a part would push the next one away from the pointer.
    bulkBar(result, goal, ctx),
  ];
}

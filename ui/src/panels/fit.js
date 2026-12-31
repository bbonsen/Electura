// "Do not fit": whether a component goes on the board. In a project with configurations it is the
// configuration in view that says so, in one without it is the part (`dnp`). A device drawn in several
// units is one component, so its units go together, on whatever sheet they are.

import { call } from '../core.js';
import { h } from '../ui.js';
import { state, mutate, pathKey, symbolOf, refOf, configuration, replaceProject } from '../store.js';

/** Whether a part is something that can be fitted: no supply symbol and no flag. */
export const isComponent = (part) => !symbolOf(part)?.power && !refOf(part).startsWith('#');

/** The key of a part in the use of the sheet that is on screen, as `source` on the board. */
export const sourceOf = (part) => `${pathKey()}|${part.id}`;

let index = { analysis: null, units: new Map() };
/** The units of the component that a key belongs to: [{ source, part }]. */
function unitsOf(source) {
  if (index.analysis !== state.analysis) {
    index = { analysis: state.analysis, units: new Map() };
    for (const c of state.analysis?.netlist?.components || []) for (const u of c.units) index.units.set(`${u.path}|${u.part}`, c.units);
  }
  const at = source.lastIndexOf('|');
  const own = { path: source.slice(0, at), part: source.slice(at + 1) };
  const units = index.units.get(source) || [own];
  const partOf = (u) => state.project.sheets.filter((s) => !u.sheet || s.id === u.sheet).flatMap((s) => s.parts).find((p) => p.id === u.part);
  return units.map((u) => ({ source: `${u.path}|${u.part}`, part: partOf(u) }));
}

let known = { rev: -1, analysis: null, config: null, uses: new Map() };
/** What becomes of the component with this key as things are on screen: 'fitted', 'notFitted' or 'leftOut'. */
export function useOf(source) {
  if (known.rev !== state.rev || known.analysis !== state.analysis || known.config !== state.config) {
    known = { rev: state.rev, analysis: state.analysis, config: state.config, uses: new Map() };
  }
  if (!known.uses.has(source)) known.uses.set(source, find(source));
  return known.uses.get(source);
}

function find(source) {
  const units = unitsOf(source);
  if (state.project.board?.omitted?.some((s) => units.some((u) => u.source === s))) return 'leftOut';
  const said = configuration()?.fitted || {};
  const one = units.find((u) => u.source in said);
  return (one ? said[one.source] : !units.some((u) => u.part?.dnp)) ? 'fitted' : 'notFitted';
}

/** Say of components, by their keys and as one step, whether they are fitted. */
export function fitComponents(sources, fitted) {
  if (state.config) {
    const { project } = call('config.fit', { project: state.project, config: state.config, components: sources, fitted });
    return replaceProject(project);
  }
  const parts = sources.flatMap(unitsOf).map((u) => u.part).filter(Boolean);
  mutate(() => { for (const part of parts) { if (fitted) delete part.dnp; else part.dnp = true; } });
}

/** Leave components out of the layout in view altogether, or take them in again. */
export function leaveOut(sources, out) {
  // Whatever layout is in view is the first one here, see view.js.
  replaceProject(call('config.leaveOut', { project: state.project, layout: '', components: sources, out }).project);
}

/** The same for parts of the sheet on screen. */
export const setFitted = (parts, fitted) => fitComponents(parts.map(sourceOf), fitted);

/** 'yes', 'no' or 'mixed' for the parts that are not fitted. */
export function leftOut(parts) {
  const n = parts.filter((p) => useOf(sourceOf(p)) !== 'fitted').length;
  return !n ? 'no' : n === parts.length ? 'yes' : 'mixed';
}

/** The field of the inspectors, for one component or several. */
export function fitField(sources) {
  const uses = sources.map(useOf);
  const off = uses.filter((u) => u !== 'fitted').length;
  const config = configuration();
  const gone = uses.every((u) => u === 'leftOut');
  const field = (...content) => h('div', { class: 'field' }, h('label', {}, 'Assembly'), h('div', { class: 'fit' }, ...content));
  if (gone) {
    return field(h('span', {}, 'Left out of this layout'),
      h('button', { class: 'outline small', title: 'Put it below the board outline, to be placed', onclick: () => leaveOut(sources, false) }, 'Take in again'));
  }
  const box = h('input', { type: 'checkbox', checked: off === uses.length, onchange: (e) => fitComponents(sources.filter((_, i) => uses[i] !== 'leftOut'), !e.target.checked) });
  box.indeterminate = off > 0 && off < uses.length;
  return field(
    h('label', { class: 'inline', title: 'It keeps its place on the board, but the parts list and the placement file leave it out.' }, box, 'Do not fit', config ? h('span', { class: 'muted' }, `in ${config.name}`) : null),
    config && state.project.board ? h('button', { class: 'outline small', title: 'No footprint at all on this layout, in every configuration that uses it. Nothing asks for it any more.', onclick: () => leaveOut(sources, true) }, 'Leave out of this layout') : null);
}

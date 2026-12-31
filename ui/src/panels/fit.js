// "Do not fit": whether a part goes on the board (`dnp` on the part). A device drawn in several units
// is one component, so its units change together, on whatever sheet they are.

import { state, mutate, pathKey, symbolOf, refOf } from '../store.js';

/** Whether a part is something that can be fitted: no supply symbol and no flag. */
export const isComponent = (part) => !symbolOf(part)?.power && !refOf(part).startsWith('#');

/** Every unit of the devices these parts of the current sheet belong to, as [sheet id, part id]. */
function unitsOf(parts) {
  const nl = state.analysis?.netlist;
  const sheetOf = new Map((nl?.instances || []).map((i) => [i.key, i.sheet]));
  const here = pathKey();
  const out = new Map();
  for (const { id } of parts) {
    const own = nl?.components.find((c) => c.units.some((u) => u.path === here && u.part === id));
    for (const u of own?.units || []) out.set(`${u.path}|${u.part}`, [sheetOf.get(u.path), u.part]);
    out.set(`${here}|${id}`, [sheetOf.get(here), id]);
  }
  return [...out.values()];
}

/** Say of these parts, as one step, whether they are fitted. */
export function setFitted(parts, fitted) {
  const units = unitsOf(parts);
  mutate((project, current) => {
    for (const [sheet, id] of units) {
      const part = (project.sheets.find((s) => s.id === sheet) || current).parts.find((p) => p.id === id);
      if (!part) continue;
      if (fitted) delete part.dnp; else part.dnp = true;
    }
  });
}

/** 'yes', 'no' or 'mixed' for the parts that are left out. */
export function leftOut(parts) {
  const out = new Set(state.analysis?.netlist.components.filter((c) => c.dnp).flatMap((c) => c.units.map((u) => `${u.path}|${u.part}`)));
  const n = parts.filter((p) => p.dnp || out.has(`${pathKey()}|${p.id}`)).length;
  return !n ? 'no' : n === parts.length ? 'yes' : 'mixed';
}

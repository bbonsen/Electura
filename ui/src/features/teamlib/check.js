// The design in view against the library, kept up to date while one works, and bringing parts in line.

import { state, on, emit, inGesture, currentTab } from '../../store.js';
import { call } from '../../core.js';
import { showProposal } from '../../proposal/index.js';
import * as model from './model.js';

/** { findings, parts, good } of the design in view; null while it is not known or there is no library. The event `team` says it is new. */
let now = null;
let timer = 0, round = 0;
export const checked = () => now;

function set(result) {
  now = result;
  emit('team');
  emit('draw');
}

export function schedule(wait = 250) {
  clearTimeout(timer);
  if (model.inUse()) timer = setTimeout(() => void run(), wait);
  else if (now) set(null);
}

export async function run() {
  // While the app starts there may be a library and no project yet; the event `project` comes later.
  if (!model.inUse() || !state.project) return;
  if (inGesture()) return schedule();
  const mine = ++round, tab = currentTab(), { project, config } = state;
  try {
    const needed = await model.needed(project);
    // Drawings may have had to be read, and the design has gone on meanwhile.
    if (mine !== round || tab !== currentTab()) return;
    set(call('team.check', { project: state.project, config: state.config, ...needed }));
  } catch (err) {
    console.error('Library check:', err);
  }
}

for (const event of ['change', 'config', 'analysis']) on(event, () => schedule());
on('project', () => { if (now) set(null); schedule(50); });
model.onLibrary(() => schedule(0));

/**
 * Propose to make parts what the library says. `refs` are the parts; without, all that differ. `assign`
 * gives parts another number: { ref: number }. Resolves to 'accepted' or 'rejected'.
 */
export async function bringInLine({ refs, assign } = {}) {
  const base = state.project;
  const needed = await model.needed(base, Object.values(assign || {}));
  const proposal = call('team.take', { project: base, config: state.config, ...needed, ...(refs && { refs }), ...(assign && { assign }) });
  await model.bringFootprints(needed.parts);
  return showProposal(proposal, { base });
}

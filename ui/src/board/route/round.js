// Round corners for tracks that are there, and the teardrops of the design rules.

import { state, mutate, selectBoard } from '../../store.js';
import { call } from '../../core.js';
import { toast } from '../../ui.js';
import { nextFrame } from '../../frame.js';
import * as M from '../model.js';
import { cornersOf } from './arcs.js';

const mm = (v) => String(Math.round(v * 1000) / 1000);

/** Give the corners of tracks a radius, 0 for sharp ones, as one undo step. Says where there is less room. */
export function roundCorners(ids, radius) {
  const r = call('route.round', { project: state.project, ids, radius });
  const { tracks } = r.project.board;
  if (JSON.stringify(tracks) !== JSON.stringify(state.project.board.tracks)) mutate((p) => { p.board.tracks = tracks; });
  const n = r.limited.length;
  if (r.locked.length === ids.length) return toast('Locked. Press L to unlock.');
  const kept = r.locked.length ? ' Locked tracks stay as they are.' : '';
  if (n) {
    const least = Math.min(...r.limited.map((l) => l.got));
    return toast(`${n === 1 ? 'One corner has' : `${n} corners have`} no room for ${mm(radius)} mm and got less${least < 1e-3 ? ', or stayed sharp' : `; the smallest is ${mm(least)} mm`}.${kept}`);
  }
  if (radius > 0 && !r.round) return toast(`There is no corner to round.${kept}`);
  if (kept) toast(kept.trim());
}

/** The corners of several tracks together: { count, radius }, with null for radii that differ. */
export function cornersOfAll(tracks) {
  const all = tracks.map(cornersOf).filter((c) => c.count);
  const first = all[0]?.radius ?? null;
  return { count: all.reduce((s, c) => s + c.count, 0), radius: all.every((c) => c.radius != null && Math.abs(c.radius - first) < 1e-3) ? first : null };
}

/** The command: to the field for it, with all tracks when none is selected. */
export function askRadius() {
  const tracks = M.board()?.tracks || [];
  if (!tracks.length) return toast('There are no tracks yet.');
  if (![...state.pcb.selection].some((k) => k.startsWith('t:'))) selectBoard(tracks.map((t) => 't:' + t.id));
  nextFrame(() => { const field = document.querySelector('.track-radius input'); field?.focus(); field?.select(); });
}

// ---- teardrops ------------------------------------------------------------------------------------------

/** What the core takes for a setting that is switched on: Teardrops::default there. */
export const TEARDROPS = { length: 0.5, maxLength: 1, width: 1, maxWidth: 2 };
const KINDS = [['off', 'None'], ['straight', 'Straight sides'], ['hollow', 'Hollow sides']];
export const kindOf = (t) => (!t || t.off ? 'off' : t.curved ? 'hollow' : 'straight');

/** The command: teardrops for all nets that no class decides about, or none. */
export function switchTeardrops() {
  if (!M.board()) return toast('There is no board yet.');
  const on = kindOf(M.rules().teardrops) === 'off';
  mutate((p) => { const r = (p.board.rules ||= { ...M.DEFAULT_RULES }); if (on) r.teardrops = { ...TEARDROPS }; else delete r.teardrops; });
  toast(on ? 'Tracks get teardrops at pads and vias, where there is room.' : 'No teardrops, except for net classes that ask for them.');
}

/**
 * The fields for teardrops. `value` is the setting of the board or of a class, `set` takes a new one or
 * null; a class can leave it to the board. The fields themselves come from the panel.
 */
export function teardropFields(value, set, { selectField, numberField }, ofClass = false) {
  const kind = value || !ofClass ? kindOf(value) : '';
  const change = (k) => {
    if (k === '') return set(null);
    if (k === 'off') return set(ofClass ? { ...TEARDROPS, off: true } : null);
    const { off, curved, ...sizes } = value || {};
    set({ ...TEARDROPS, ...sizes, ...(k === 'hollow' && { curved: true }) });
  };
  const size = (label, key, unit, times, title) => {
    const f = numberField(label, Math.round(value[key] * times * 1000) / 1000, (v) => set({ ...value, [key]: v / times }), { unit, min: 0.01 });
    f.title = title;
    return f;
  };
  const first = selectField('Teardrops', kind, [...(ofClass ? [['', 'As the board']] : []), ...KINDS], change);
  first.title = 'Makes a track wider where it meets a pad or a via';
  return [first, ...(kind === 'off' || kind === '' ? [] : [
    size('Drop length', 'length', '%', 100, 'How far it reaches from the pad, in percent of the smaller side of the pad'),
    size('… at most', 'maxLength', 'mm', 1, 'The longest teardrop, also at large pads'),
    size('Drop width', 'width', '%', 100, 'How wide it is at the pad, in percent of the smaller side of the pad'),
    size('… at most', 'maxWidth', 'mm', 1, 'The widest teardrop, also at large pads'),
  ])];
}

/** The teardrops of a layer as one path, of the tracks that are as they were when the core made them. */
let made = { report: null, tracks: null, rev: -1, paths: null };
export function teardropPaths(tracks) {
  const { report } = state.pcb;
  if (!report?.teardrops?.length) return null;
  if (made.report !== report || made.tracks !== tracks || made.rev !== state.rev) {
    const now = new Map(tracks.map((t) => [t.id, t]));
    if (made.report !== report) {
      // What the core had in front of it.
      const then = new Map(M.board().tracks.map((t) => [t.id, t]));
      for (const d of report.teardrops) d.of ??= sign(then.get(d.track));
    }
    const paths = new Map();
    for (const d of report.teardrops) {
      if (!d.of || d.of !== sign(now.get(d.track))) continue;
      if (!paths.has(d.layer)) paths.set(d.layer, []);
      let list = paths.get(d.layer).find((l) => l.net === d.net);
      if (!list) paths.get(d.layer).push(list = { net: d.net, path: new Path2D() });
      d.outline.forEach((p, i) => (i ? list.path.lineTo(p[0], p[1]) : list.path.moveTo(p[0], p[1])));
      list.path.closePath();
    }
    made = { report, tracks, rev: state.rev, paths };
  }
  return made.paths;
}
const sign = (t) => t && [t.layer, t.width, t.pts.length, ...t.pts[0], ...t.pts[1] || [], ...t.pts.at(-2) || [], ...t.pts.at(-1)].join(' ');

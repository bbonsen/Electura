// The track, pair or drag in progress. The core keeps it (`route.*`) and shows after every move what
// the board would be like; the project itself changes once, when it is finished.

import { state, on, emit, mutate, uid } from '../../store.js';
import { call } from '../../core.js';

/**
 * How things in the way are dealt with: 'push', 'around' or 'free', and the radius of corners in mm, 0
 * for sharp ones. Kept for the next track.
 */
export const settings = { mode: 'push', posture: 'diagonal', radius: 0 };

let now = null;

/**
 * What is in progress, or null: { kind, nets, at, layer, placed, step, blocked, target, tolerance }.
 * `at` is where it goes on from, `step` what the last move gave, `good` the last aim that had room.
 */
export const routing = () => now;

/** Begin with the arguments of `route.begin`. Throws what the core says when it cannot. */
export function begin(args) {
  cancel();
  const project = state.project;
  const r = call('route.begin', { project, ...args });
  const rule = (project.board.rules?.lengths || []).find((l) => l.nets.includes(r.nets[0]));
  let goal = null;
  if (rule) {
    const own = call('route.lengths', { project }).rules[project.board.rules.lengths.indexOf(rule)];
    // The longest net of the group is what the others are to reach, but not a goal for itself.
    const others = own.nets.filter((n) => n.net !== r.nets[0]).map((n) => n.length);
    goal = { length: rule.target ?? Math.max(0, ...others), tolerance: rule.tolerance || 0 };
  }
  if (args.target) goal = { length: args.target, tolerance: goal?.tolerance || 0 };
  now = { ...r, kind: args.kind, placed: 0, step: null, blocked: null, goal, want: null, good: null, shown: null };
  emit('route');
  return now;
}

/** Aim at a point. What that gives is worked out once, when it is drawn or placed. */
export function aim(to, how = {}) {
  if (now) now.want = { to, ...how };
}

function step(place = false) {
  const s = now;
  const how = { mode: settings.mode, posture: settings.posture, ...s.want };
  // What is dragged keeps the corners it has.
  if (s.kind !== 'drag' && settings.radius > 0) how.radius = settings.radius;
  const key = JSON.stringify(how);
  if (!place && key === s.shown) return;
  s.shown = place ? null : key;
  take(call('route.step', { session: s.session, ...how, place }));
  if (!s.blocked) s.good = s.want;
}

function take(r) {
  Object.assign(now, { step: r, at: r.at, layer: r.layer, placed: r.placed, blocked: r.blocked, lengths: r.lengths });
  now.lists = null;
  emit('route');
}

/** Keep what is shown. False when it is blocked, or there is nothing to keep. */
export function place(how = {}) {
  if (!now?.want) return false;
  Object.assign(now.want, how);
  step(true);
  return !now.blocked;
}

/** Place it where it last had room, which is what the screen shows while it is blocked. */
export function placeLast() {
  if (!now?.good) return false;
  now.want = now.good;
  return place();
}

/** Take back what was placed last; with nothing placed, all of it. */
export function back() {
  if (!now) return;
  if (!now.placed) return cancel();
  now.shown = null;
  take(call('route.back', { session: now.session }));
}

export function cancel() {
  if (!now) return;
  const { session } = now;
  now = null;
  call('route.cancel', { session });
  emit('route');
}

/** Put what was placed on the board, as one undo step. Gives the ids of what is new. */
export function finish() {
  if (!now) return [];
  const { session } = now;
  now = null;
  const { patch } = call('route.finish', { session });
  const made = [];
  if (patch.tracks.length || patch.vias.length || patch.removed.length) {
    mutate((p) => {
      for (const [list, items, letter] of [['tracks', patch.tracks, 't'], ['vias', patch.vias, 'v']]) {
        const changed = new Map(items.filter((x) => x.id).map((x) => [x.id, x]));
        p.board[list] = p.board[list].filter((x) => !patch.removed.includes(x.id)).map((x) => changed.get(x.id) || x);
        for (const x of items.filter((i) => !i.id)) {
          made.push(uid(letter));
          p.board[list].push({ ...x, id: made.at(-1) });
        }
      }
    });
  }
  emit('route');
  return made;
}

/** The tracks and vias of the board as they would be now, or null when nothing is in progress. */
export function live() {
  if (!now) return null;
  if (now.want) step();
  if (!now?.step) return null;
  if (!now.lists) {
    const { tracks, vias, removed } = now.step.patch;
    const { board } = state.project;
    const list = (old, items) => {
      const changed = new Map(items.filter((x) => x.id).map((x) => [x.id, x]));
      return [...old.filter((x) => !removed.includes(x.id)).map((x) => changed.get(x.id) || x), ...items.filter((x) => !x.id)];
    };
    now.lists = { tracks: list(board.tracks, tracks), vias: list(board.vias, vias), drawn: tracks.filter((t) => !t.id) };
  }
  return now.lists;
}

// Whatever else changes the project ends it: the core has the board as it was.
for (const event of ['change', 'config', 'project', 'mode', 'tool']) on(event, cancel);

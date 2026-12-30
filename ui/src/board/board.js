// Board actions that involve the core: keeping the board in step with the schematic, the design
// rule check, and giving parts a footprint.

import { call } from '../core.js';
import { state, on, emit, mutate, inGesture, selectBoard } from '../store.js';
import { nextFrame } from '../frame.js';
import * as lib from '../library.js';
import { toast, fail } from '../ui.js';
import * as M from './model.js';
import { fitBoard } from './editor.js';

const plural = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;

/** The project with the footprints of imported parts (LCSC, KiCad) the user's library knows. */
function withLibraryFootprints(project) {
  const extra = {};
  const want = (name) => {
    if (!name || project.footprints[name] || extra[name]) return;
    const fp = lib.findFootprint(name);
    if (fp) extra[name] = fp;
  };
  for (const sheet of project.sheets) for (const part of sheet.parts) want(part.props?.footprint);
  for (const sym of Object.values(project.symbols)) want(sym.props?.footprint);
  return Object.keys(extra).length ? { ...project, footprints: { ...project.footprints, ...extra } } : project;
}

function syncedProject(project = state.project) {
  return call('board.sync', { project: withLibraryFootprints(project) });
}

// ---- the running check ---------------------------------------------------------------------------

let timer = 0;
export function scheduleBoardCheck() {
  clearTimeout(timer);
  timer = setTimeout(runBoardCheck, 150);
}

export function runBoardCheck() {
  if (state.mode !== 'board') return;
  if (inGesture()) return scheduleBoardCheck();
  const pcb = state.pcb;
  try {
    const res = syncedProject();
    const r = res.report;
    pcb.sync = r;
    pcb.pending = !state.project.board || r.added.length || r.removed.length || r.changed.length ? r : null;
    pcb.report = state.project.board ? call('board.drc', { project: state.project }) : null;
  } catch (err) {
    console.error(err);
    pcb.report = null;
  }
  emit('drc');
}

// ---- schematic -> board ------------------------------------------------------------------------------

function summary(r) {
  const parts = [];
  if (r.added.length) parts.push(`${plural(r.added.length, 'component')} added`);
  if (r.removed.length) parts.push(`${r.removed.length} removed`);
  if (r.changed.length) parts.push(`${r.changed.length} changed`);
  return parts.join(', ');
}

/** What still keeps parts off the board, as one sentence, or ''. */
export function syncNotes(r = state.pcb.sync) {
  if (!r) return '';
  const notes = [];
  if (r.withoutFootprint.length) notes.push(`${plural(r.withoutFootprint.length, 'part')} without a footprint`);
  if (r.unknownFootprint.length) notes.push(`${plural(r.unknownFootprint.length, 'footprint')} not found`);
  if (r.unannotated) notes.push(`${plural(r.unannotated, 'part')} not numbered yet`);
  return notes.join(', ');
}

/** Bring the board in step with the schematic, creating it the first time. */
export function updateFromSchematic({ quiet = false } = {}) {
  try {
    const first = !state.project.board;
    const res = syncedProject();
    const r = res.report;
    const changed = first || r.added.length || r.removed.length || r.changed.length;
    if (changed) {
      mutate((p) => {
        p.board = res.project.board;
        p.footprints = res.project.footprints || {};
      });
      if (r.added.length) selectBoard(r.added.map((ref) => 'c:' + ref));
      if (first) nextFrame(fitBoard);
    }
    if (!quiet) {
      const notes = syncNotes(r);
      const what = changed ? (first ? `Board created with ${plural(r.added.length, 'component')}.` : `Board updated: ${summary(r)}.`) : 'The board already matches the schematic.';
      toast(notes ? `${what} Still waiting: ${notes}.` : what);
    }
    scheduleBoardCheck();
    return r;
  } catch (err) {
    fail(err);
    return null;
  }
}

// ---- footprints --------------------------------------------------------------------------------------

let catalogCache = null;
/** The generated standard packages: [{ id, name, description, category, pads }]. */
export function catalog() {
  if (!catalogCache) {
    try { catalogCache = call('footprint.catalog', {}); } catch (err) { console.error(err); catalogCache = []; }
  }
  return catalogCache;
}

const generated = new Map();
/** A footprint by name: from the project, the user's library, or generated. */
export function footprintByName(name) {
  if (!name) return null;
  const known = state.project.footprints?.[name] || lib.findFootprint(name);
  if (known) return known;
  if (!generated.has(name)) {
    let fp = null;
    try { fp = call('footprint.generate', { name }); } catch { fp = null; }
    if (fp) fp.id = name;
    generated.set(name, fp);
  }
  return generated.get(name);
}

/** The distinct pin numbers of the schematic component: what its footprint has to offer. */
export function pinNumbers(ref) {
  const comp = M.schematicComponent(ref);
  const sym = comp && state.project.symbols[comp.symbol];
  return sym ? [...new Set((sym.pins || []).map((p) => p.number))].filter(Boolean) : [];
}
export const pinCount = (ref) => pinNumbers(ref).length;

export function suggestions(ref) {
  try {
    return call('footprint.suggest', { prefix: ref.replace(/[\d?]+.*$/, ''), pads: pinCount(ref) });
  } catch (err) {
    console.error(err);
    return [];
  }
}

/** Schematic components that would get the same footprint: same symbol and value, none assigned yet. */
export function alike(ref) {
  const me = M.schematicComponent(ref);
  if (!me) return [];
  return (state.analysis?.netlist?.components || [])
    .filter((c) => c.ref !== ref && c.symbol === me.symbol && !c.footprint && !c.ref.includes('?'))
    .map((c) => c.ref);
}

/** Give schematic components a footprint and carry the change over to the board. */
export function assignFootprint(refs, name) {
  const fp = footprintByName(name);
  if (!fp) return fail(new Error(`The footprint ${name} could not be found.`));
  try {
    const comps = refs.map((r) => M.schematicComponent(r)).filter(Boolean);
    const had = !!state.project.board;
    mutate((p) => {
      p.footprints[name] = JSON.parse(JSON.stringify({ ...fp, id: name }));
      for (const comp of comps) {
        for (const u of comp.units || []) {
          const part = p.sheets.find((s) => s.id === u.sheet)?.parts.find((x) => x.id === u.part);
          if (part) (part.props ||= {}).footprint = name;
        }
      }
      if (had) {
        const res = syncedProject(p);
        p.board = res.project.board;
        p.footprints = res.project.footprints || {};
      }
    });
    toast(`${refs.length === 1 ? refs[0] : plural(refs.length, 'part')} now ${refs.length === 1 ? 'uses' : 'use'} ${name.split(':').pop()}.`);
    if (had) selectBoard(refs.filter((r) => state.project.board.components.some((c) => c.ref === r)).map((r) => 'c:' + r));
    scheduleBoardCheck();
  } catch (err) {
    fail(err);
  }
}

// ---- board set-up ------------------------------------------------------------------------------------

/** Replace the outline by a rectangle of this size, keeping its top-left corner. */
export function setRectOutline(w, h) {
  if (!(w > 0 && h > 0)) return;
  mutate((p) => {
    const o = p.board.outline || [];
    const x = o.length ? Math.min(...o.map((q) => q[0])) : 0;
    const y = o.length ? Math.min(...o.map((q) => q[1])) : 0;
    p.board.outline = [[x, y], [M.tidy(x + w), y], [M.tidy(x + w), M.tidy(y + h)], [x, M.tidy(y + h)]];
  });
}

/** Switch between 2, 4 and 6 copper layers. Tracks on the old bottom layer move to the new one. */
export function setLayerCount(n) {
  const b = M.board();
  const old = M.bottomLayer(b);
  if (!b || n - 1 === old) return;
  if (n - 1 < old && b.tracks.some((t) => t.layer > 0 && t.layer < old && t.layer >= n - 1)) {
    return toast('Some tracks are on inner layers that would disappear. Move or delete them first.');
  }
  mutate((p) => {
    const copper = [{ name: 'Top', thicknessUm: p.board.stackup?.copper?.[0]?.thicknessUm ?? 35 }];
    for (let i = 1; i < n - 1; i++) copper.push({ name: `Inner ${i}`, thicknessUm: 35 });
    copper.push({ name: 'Bottom', thicknessUm: p.board.stackup?.copper?.[old]?.thicknessUm ?? 35 });
    p.board.stackup = { ...(p.board.stackup || {}), copper, thickness: p.board.stackup?.thickness ?? 1.6 };
    const map = (l) => (l === old ? n - 1 : l);
    for (const t of p.board.tracks) t.layer = map(t.layer);
    for (const z of p.board.zones || []) z.layer = map(z.layer);
    for (const v of p.board.vias) { v.from = map(v.from); v.to = map(v.to); }
  });
  state.pcb.layer = Math.min(state.pcb.layer, n - 1);
  emit('layers');
}

/** Fit once per project; after that the view is the user's. */
function fitOnce() {
  if (state.mode !== 'board' || state.pcb.fitted) return;
  state.pcb.fitted = true;
  nextFrame(fitBoard);
}

export function initBoard() {
  on('analysis', scheduleBoardCheck);
  on('mode', () => {
    if (state.mode !== 'board') return;
    runBoardCheck();
    fitOnce();
  });
  on('project', () => { generated.clear(); fitOnce(); });
}

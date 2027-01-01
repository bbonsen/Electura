// Board actions that involve the core: keeping the board in step with the schematic, the design
// rule check, and giving parts a footprint.

import { call } from '../core.js';
import { state, on, emit, mutate, inGesture, selectBoard, currentTab } from '../store.js';
import { nextFrame } from '../frame.js';
import * as lib from '../library.js';
import { inUse, onLibraries } from '../kicad/index.js';
import { toast, fail } from '../ui.js';
import { showProposal } from '../proposal/index.js';
import * as M from './model.js';
import { putRing } from './shape.js';
import { rectOf, resized } from './shape-panel.js';
import { fitBoard } from './editor.js';

const plural = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;

/** What the generator makes of a name, or null. */
const generated = new Map();
function standard(name) {
  if (!generated.has(name)) {
    let fp = null;
    try { fp = call('footprint.generate', { name }); } catch { fp = null; }
    if (fp) fp.id = name;
    generated.set(name, fp);
  }
  return generated.get(name);
}

/** The project with the footprints the core cannot make: of imported parts, and of KiCad's libraries. */
export function withLibraryFootprints(project) {
  const extra = {};
  const want = (name) => {
    if (!name || project.footprints[name] || extra[name]) return;
    const fp = lib.ownFootprint(name) || (!standard(name) && lib.findFootprint(name));
    if (fp) extra[name] = fp;
  };
  for (const sheet of project.sheets) for (const part of sheet.parts) want(part.props?.footprint);
  for (const sym of Object.values(project.symbols)) want(sym.props?.footprint);
  return Object.keys(extra).length ? { ...project, footprints: { ...project.footprints, ...extra } } : project;
}

function syncedProject(project = state.project) {
  return call('board.sync', { project: withLibraryFootprints(project) });
}

/** Names that KiCad's libraries were asked for, so that what is in none of them is asked for once. */
const asked = new Set();
onLibraries(() => asked.clear());

/** Read footprints that were not found from KiCad's libraries; `then()` is called when there are any. */
async function fetchMissing(report, then) {
  const names = [...new Set(report.unknownFootprint.map(([, name]) => name))].filter((n) => !asked.has(n));
  if (!names.length || inUse() === null) return;
  const tab = currentTab();
  names.forEach((n) => asked.add(n));
  const found = [];
  for (const n of names) if (await lib.fetchFootprint(n).catch((err) => { console.warn(n, err); return null; })) found.push(n);
  if (found.length && tab === currentTab()) then(found);
}

// ---- the running check ---------------------------------------------------------------------------

let timer = 0;
export function scheduleBoardCheck() {
  clearTimeout(timer);
  timer = setTimeout(runBoardCheck, 150);
}

export function runBoardCheck() {
  if (state.mode !== 'board' || !state.project) return;
  if (inGesture()) return scheduleBoardCheck();
  const pcb = state.pcb;
  try {
    const res = syncedProject();
    const r = res.report;
    pcb.sync = r;
    void fetchMissing(r, scheduleBoardCheck);
    pcb.pending = !state.project.board || r.added.length || r.removed.length || r.changed.length ? r : null;
    pcb.report = state.project.board ? call('board.drc', { project: state.project, copper: true }) : null;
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
    void fetchMissing(r, () => updateFromSchematic({ quiet }));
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

/** A footprint by name: from the project, the user's library, generated, or of KiCad's once it was read. */
export function footprintByName(name) {
  if (!name) return null;
  return state.project.footprints?.[name] || lib.ownFootprint(name) || standard(name) || lib.findFootprint(name) || null;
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

// ---- components that are not in the schematic ----------------------------------------------------------

/** Mounting holes are H1, H2, ..., logos and the like G1, G2, ... */
const prefixFor = (fp) => ((fp.pads || []).some((p) => p.drill) ? 'H' : 'G');

/** Put a footprint on the board that has no part in the schematic: a mounting hole, a logo. */
export function placeFree(name, { x, y, rot = 0, side = 'top' }) {
  const fp = footprintByName(name);
  if (!fp) return fail(new Error(`The footprint ${name} could not be found.`));
  const ref = M.freeReference(prefixFor(fp));
  mutate((p) => {
    p.footprints[name] ||= JSON.parse(JSON.stringify({ ...fp, id: name }));
    p.board.components.push({ ref, footprint: name, x, y, rot, side, free: true });
  });
  return ref;
}

/** Another footprint for a component that is only on the board. */
export function changeFreeFootprint(ref, name) {
  const fp = footprintByName(name);
  if (!fp) return fail(new Error(`The footprint ${name} could not be found.`));
  mutate((p) => {
    p.footprints[name] ||= JSON.parse(JSON.stringify({ ...fp, id: name }));
    const c = p.board.components.find((x) => x.ref === ref);
    if (c) c.footprint = name;
  });
}

/** Give a component that is only on the board another name, if that is free. */
export function renameFree(ref, to) {
  if (!to || to === ref) return;
  if (state.project.board.components.some((c) => c.ref === to) || M.schematicComponent(to)) return toast(`${to} is taken.`);
  mutate((p) => { p.board.components.find((c) => c.ref === ref).ref = to; });
  selectBoard(['c:' + to]);
}

// ---- numbering -----------------------------------------------------------------------------------------

/** Propose new numbers for the parts, in the order in which they lie on the board. */
export function renumberByPlace() {
  if (!state.project.board) return toast('There is no board yet. Switch to Board and create it first.');
  const r = syncedProject().report;
  if (r.added.length || r.removed.length || r.changed.length) return toast('Update the board from the schematic first, so that both have the same parts.');
  const base = state.project;
  return showProposal(call('board.renumber', { project: base }), { base });
}

// ---- board set-up ------------------------------------------------------------------------------------

/** Make the outline a rectangle of this size, keeping its top-left corner; one that is there keeps its round corners. */
export function setRectOutline(w, h) {
  if (!(w > 0 && h > 0)) return;
  mutate((p) => {
    const o = p.board.outline || [], was = rectOf(o);
    if (was) { p.board.outline = resized(o, was, { ...was, w, h }); return; }
    const x = o.length ? Math.min(...o.map((q) => q[0])) : 0;
    const y = o.length ? Math.min(...o.map((q) => q[1])) : 0;
    putRing(p.board, 'outline', { pts: [[x, y], [M.tidy(x + w), y], [M.tidy(x + w), M.tidy(y + h)], [x, M.tidy(y + h)]] });
  });
}

/** Switch between 2, 4 and 6 copper layers. Tracks on the old bottom layer move to the new one. */
export function setLayerCount(n) {
  const b = M.board();
  const old = M.bottomLayer(b);
  if (!b || n - 1 === old) return;
  const lost = (l) => l > 0 && l < old && l >= n - 1;
  if ([...b.tracks, ...(b.zones || [])].some((t) => lost(t.layer))) {
    return toast('Some tracks or zones are on inner layers that would disappear. Move or delete them first.');
  }
  mutate((p) => {
    const copper = [{ name: 'Top', thicknessUm: p.board.stackup?.copper?.[0]?.thicknessUm ?? 35 }];
    for (let i = 1; i < n - 1; i++) copper.push({ name: `Inner ${i}`, thicknessUm: 35 });
    copper.push({ name: 'Bottom', thicknessUm: p.board.stackup?.copper?.[old]?.thicknessUm ?? 35 });
    p.board.stackup = { ...(p.board.stackup || {}), copper, thickness: p.board.stackup?.thickness ?? 1.6 };
    const map = (l) => (l === old ? n - 1 : l);
    for (const t of p.board.tracks) t.layer = map(t.layer);
    for (const z of p.board.zones || []) z.layer = map(z.layer);
    for (const k of p.board.keepouts || []) {
      if (!k.layers?.length) continue;
      const left = k.layers.filter((l) => !lost(l)).map(map);
      // None means every layer, so one that was only on layers that are gone goes too.
      if (left.length) k.layers = left; else k.gone = true;
    }
    if (p.board.keepouts) p.board.keepouts = p.board.keepouts.filter((k) => !k.gone);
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
  on('config', fitOnce);
}

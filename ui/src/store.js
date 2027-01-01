// Application state: the open projects, where we are in the hierarchy, selection, undo history.
// Everything that changes the project goes through mutate() or a gesture so it can be undone.

import { seenAs, layoutSeen, hasLayout, markAs } from './view.js';

export const KINDS = ['parts', 'wires', 'labels', 'blocks', 'flags', 'texts', 'drawings'];

/** What the interface shows. What belongs to the project in view is that of its tab: see newTab(). */
export const state = {
  tool: 'select',
  /** Options of the active tool, e.g. the symbol being placed or the label kind. */
  toolOpts: {},
  /** Bumped on every project change; caches key on it. */
  rev: 0,
  /** Board editor state. */
  pcb: {
    tool: 'select',
    toolOpts: {},
    /** Hidden layer keys: 'cu0', 'cu1', ..., 'silk-top', 'silk-bottom', 'fab', 'courtyard', 'ratsnest'. */
    hidden: new Set(['fab']),
    grid: 0.25,
  },
};

// ---------------------------------------------------------------------------------------------
// Several projects can be open, each in a tab. What belongs to one of them is kept in its tab; `state`
// reads and writes that of the tab in front, so the rest of the interface knows only one project.
// Whoever waits for something (a dialog, a reply) and then writes, keeps the tab it began with:
// by then another one may be in front.

let tabsMade = 0;
function newTab(id = `${Date.now().toString(36)}-${++tabsMade}`) {
  const own = {
    project: null,
    /** Block ids from the root sheet down to the sheet being edited. */
    path: [],
    selection: new Set(),
    view: { x: -200, y: -150, k: 2 },
    /** Latest result of the electrical rule check: { issues, errors, warnings, netlist }. */
    analysis: null,
    /** Index into analysis.netlist.nets of the highlighted net, or null. */
    highlightNet: null,
    dirty: false,
    /** { name, path } of the file the project was opened from or saved to. */
    file: null,
    /**
     * Id of the configuration that schematic and board show, or null when the project has none.
     * `project.board` is the layout it uses, see view.js.
     */
    config: null,
    /** Which editor is showing: 'schematic' or 'board'. */
    mode: 'schematic',
  };
  const pcb = {
    view: { x: -10, y: -10, k: 8 },
    /** Keys: 'c:<ref>', 't:<track id>', 'v:<via id>', 'z:<zone id>', 'outline'. */
    selection: new Set(),
    /** Active copper layer. */
    layer: 0,
    /** Name of the highlighted net, or null. */
    highlightNet: null,
    /** Latest design rule check: { issues, errors, warnings, ratsnest }. */
    report: null,
    /** What updating from the schematic would change: a sync report, or null when in step. */
    pending: null,
    sync: null,
    fitted: false,
  };
  return { ...own, pcb, id, undo: [], redo: [], lastId: 0 };
}
let tab = newTab();
let open = [tab];
const inTab = (target, of, not = []) => {
  for (const k of Object.keys(of())) {
    if (!not.includes(k)) Object.defineProperty(target, k, { enumerable: true, get: () => of()[k], set: (v) => { of()[k] = v; } });
  }
};
inTab(state, () => tab, ['pcb', 'id', 'undo', 'redo', 'lastId']);
inTab(state.pcb, () => tab.pcb);

// ---------------------------------------------------------------------------------------------
// Events: 'project' (another project in view: loaded, or its tab came to the front), 'tabs' (a tab
// was opened or closed, or is called something else), 'change' (project edited), 'draw' (repaint only),
// 'nav' (moved to another sheet), 'selection', 'tool', 'analysis', 'mode' (schematic <-> board),
// 'config' (another configuration in view), 'drc' (board check finished),
// 'layers' (visible or active layer), 'highlight', 'view', 'theme'.

const handlers = new Map();
export function on(evt, fn) {
  if (!handlers.has(evt)) handlers.set(evt, []);
  handlers.get(evt).push(fn);
}
export function emit(evt, data) {
  for (const fn of handlers.get(evt) || []) fn(data);
}

// ---------------------------------------------------------------------------------------------
// Ids

function scanIds(node) {
  if (Array.isArray(node)) node.forEach(scanIds);
  else if (node && typeof node === 'object') {
    if (typeof node.id === 'string') {
      const m = /(\d+)$/.exec(node.id);
      if (m) tab.lastId = Math.max(tab.lastId, +m[1]);
    }
    for (const k in node) if (k !== 'symbols' && k !== 'footprints') scanIds(node[k]);
  }
}
export const uid = (prefix) => prefix + ++tab.lastId;
/** Keep new ids clear of those of items that came from elsewhere. */
export function learnIds(project) {
  scanIds(project.sheets);
  scanIds(project.board);
  scanIds(project.layouts);
  scanIds(project.configurations);
  // What is said about components that are gone must not come to belong to a new one.
  const keys = [project.board, ...(project.layouts || []).map((l) => l.board)].flatMap((b) => b?.omitted || []);
  for (const c of project.configurations || []) keys.push(...[c.fitted, ...Object.values(c.foreign || {})].flatMap((said) => Object.keys(said || {})));
  scanIds(keys.map((k) => ({ id: k.split('|').pop() })));
}

// ---------------------------------------------------------------------------------------------
// Project and navigation

export function blankSheet(id, name) {
  return { id, name, parts: [], wires: [], labels: [], blocks: [], flags: [], texts: [], drawings: [] };
}

export function blankProject(name = 'Untitled') {
  return { format: 'electura-project', version: 1, name, root: 's1', sheets: [blankSheet('s1', 'Main')], symbols: {}, footprints: {} };
}

function normalize(project) {
  project.symbols ||= {};
  project.footprints ||= {};
  for (const s of project.sheets) for (const k of KINDS) s[k] ||= [];
  return project;
}

let gesture = null;

/** Put a project in the tab in front, without a word to the rest of the interface. */
function load(project, file, dirty) {
  state.project = normalize(project);
  state.config = null;
  look();
  state.path = [];
  state.selection.clear();
  state.highlightNet = null;
  state.analysis = null;
  state.file = file;
  state.dirty = dirty;
  tab.undo.length = 0;
  tab.redo.length = 0;
  tab.lastId = 0;
  learnIds(project);
  state.pcb.highlightNet = null;
  forgetBoard();
  syncBlocks();
  state.rev++;
}

function tellProject() {
  emit('project');
  emit('nav');
  emit('selection');
  emit('change');
}

/** Put another project in the place of the one in view. To open one beside it: openProject(). */
export function setProject(project, file = null, { dirty = false } = {}) {
  load(project, file, dirty);
  tellProject();
}

// ---------------------------------------------------------------------------------------------
// Tabs

export const tabs = () => open;
export const currentTab = () => tab;

/** An empty project nobody has touched: what is opened takes its place. */
const untouched = (t) => !t.dirty && !t.file && !t.undo.length && !t.project?.board && !t.project?.configurations?.length
  && (t.project?.sheets || []).every((s, i) => !i && KINDS.every((k) => !s[k].length));

/** Bring a tab to the front. What is being drawn belongs to the one that goes. */
function front(t) {
  cancelGesture();
  const was = state.mode;
  tab = t;
  Object.assign(state, { tool: 'select', toolOpts: {} });
  Object.assign(state.pcb, { tool: 'select', toolOpts: {} });
  state.rev++;
  emit('tabs');
  if (was !== state.mode) emit('mode');
  tellProject();
  emit('tool');
  emit('view');
}

/** A tab with a project in it. One that cannot be read changes nothing of what is open. */
function filled(project, file, dirty, id) {
  const now = tab, t = newTab(id);
  tab = t;
  try { load(project, file, dirty); } finally { tab = now; }
  return t;
}

/** Open a project in a tab of its own, in the schematic. */
export function openProject(project, { file = null, dirty = false } = {}) {
  const t = filled(project, file, dirty);
  const at = open.indexOf(tab);
  if (at >= 0 && untouched(tab)) open[at] = t; else open.push(t);
  front(t);
  return t;
}

/** Have a project open behind the others, as it was when Electura was closed. */
export function addTab(project, { file = null, dirty = false, id } = {}) {
  const t = filled(project, file, dirty, id);
  open = [...open.filter((x) => x.project), t];
  return t;
}

export function showTab(t) {
  if (t !== tab && open.includes(t)) front(t);
}

/** Close a tab, whatever is in it: ask first. Without any left there is an empty project. */
export function closeTab(t) {
  const at = open.indexOf(t);
  if (at < 0) return;
  open.splice(at, 1);
  if (t !== tab) return void emit('tabs');
  if (open.length) return front(open[Math.min(at, open.length - 1)]);
  openProject(blankProject());
}

/** Nothing that is known of the board on screen holds any more: another one takes its place. */
function forgetBoard() {
  const pcb = state.pcb;
  pcb.selection.clear();
  Object.assign(pcb, { report: null, pending: null, sync: null, layer: 0, fitted: false });
}

export const sheetById = (id) => state.project.sheets.find((s) => s.id === id);

/** The sheet at a path of block ids, or null when the path no longer exists or no project is open. */
export function sheetAt(path) {
  if (!state.project) return null;
  let s = sheetById(state.project.root);
  for (const id of path) {
    const b = s?.blocks.find((x) => x.id === id);
    s = b && sheetById(b.sheet);
    if (!s) return null;
  }
  return s;
}

export const currentSheet = () => sheetAt(state.path);
export const pathKey = (path = state.path) => (path.length ? '/' + path.join('/') : '/');

/** [{ name, path }] from the root to the current sheet. */
export function breadcrumb() {
  const out = [];
  let s = sheetById(state.project.root);
  out.push({ name: s.name, path: [] });
  state.path.forEach((id, i) => {
    const b = s.blocks.find((x) => x.id === id);
    out.push({ name: b.name, path: state.path.slice(0, i + 1) });
    s = sheetById(b.sheet);
  });
  return out;
}

export function goTo(path) {
  if (!sheetAt(path)) return;
  state.path = [...path];
  state.selection.clear();
  state.highlightNet = null;
  emit('nav');
  emit('selection');
  emit('draw');
}

function repairNavigation() {
  while (state.path.length && !sheetAt(state.path)) state.path.pop();
  const sheet = currentSheet();
  for (const id of [...state.selection]) if (!find(id, sheet)) state.selection.delete(id);
  for (const key of [...state.pcb.selection]) if (!findBoard(key)) state.pcb.selection.delete(key);
}

/** The board item behind a selection key, as { kind, item }, or null. */
export function findBoard(key) {
  const b = state.project.board;
  if (!b) return null;
  if (key === 'outline') return b.outline?.length ? { kind: 'outline', item: b } : null;
  const id = key.slice(2);
  const pick = (kind, list, test) => { const item = (list || []).find(test); return item ? { kind, item } : null; };
  if (key.startsWith('c:')) return pick('component', b.components, (c) => c.ref === id);
  if (key.startsWith('t:')) return pick('track', b.tracks, (t) => t.id === id);
  if (key.startsWith('v:')) return pick('via', b.vias, (v) => v.id === id);
  if (key.startsWith('z:')) return pick('zone', b.zones, (z) => z.id === id);
  if (key.startsWith('k:')) return pick('keepout', b.keepouts, (k) => k.id === id);
  if (key.startsWith('d:')) return pick('drawing', b.drawings, (d) => d.id === id);
  // Cut-outs are plain polygons without an id: 'x:' and the place in the list.
  if (key.startsWith('x:')) return pick('cutout', b.cutouts, (_, i) => String(i) === id);
  return null;
}

export function setMode(mode) {
  if (state.mode === mode) return;
  state.mode = mode;
  emit('mode');
  emit('tool');
  emit('selection');
  emit('draw');
}

export function selectBoard(keys, { add = false, toggle = false } = {}) {
  const sel = state.pcb.selection;
  if (!add && !toggle) sel.clear();
  for (const k of keys) {
    if (toggle && sel.has(k)) sel.delete(k); else sel.add(k);
  }
  emit('selection');
  emit('draw');
}

export function setBoardTool(tool, opts = {}) {
  state.pcb.tool = tool;
  state.pcb.toolOpts = opts;
  emit('tool');
  emit('draw');
}

// ---------------------------------------------------------------------------------------------
// Configurations

/** The configuration in view, or the one with this id; null when there is none. */
export const configuration = (id = state.config) => state.project?.configurations?.find((c) => c.id === id) || null;

/** The layout in view: its id, or '' for the first one. */
export const layoutInView = () => layoutSeen(state.project);

/** Show the project as this configuration sees it, or as the first one that has a layout. */
function look(id = state.config) {
  const p = seenAs(state.project);
  const usable = (c) => !!c && hasLayout(p, c.layout || '');
  const c = usable(configuration(id)) ? configuration(id) : p.configurations?.find(usable);
  state.config = c?.id ?? null;
  seenAs(p, c?.layout || '');
}

/** Tell everyone, when something put another configuration or layout on screen than `was`. */
function announce(was) {
  if (was.config === state.config && was.layout === layoutInView()) return;
  if (was.layout !== layoutInView()) {
    forgetBoard();
    // A track or shape that is being drawn belongs to the board that has gone.
    if (state.pcb.tool !== 'select') setBoardTool('select');
    emit('layers');
    emit('drc');
  }
  emit('config', { layout: was.layout !== layoutInView() });
}
const inView = () => ({ config: state.config, layout: layoutInView() });

/** Show another configuration, on the sheets and on the board. False when its layout is gone. */
export function showConfiguration(id) {
  if (gesture !== null || !configuration(id)) return false;
  const was = inView();
  look(id);
  if (state.config !== id) { look(was.config); return false; }
  if (was.config === id) return true;
  repairNavigation();
  state.rev++;
  announce(was);
  emit('selection');
  emit('change');
  return true;
}

/** Show a layout, in the configuration in view when that uses it. False when none does. */
export function showLayout(id) {
  if (id === layoutInView()) return true;
  const c = wholeProject().configurations?.find((x) => (x.layout || '') === id);
  return !!c && showConfiguration(c.id);
}

// The pictures of a project can be megabytes of text. Nobody changes one: they are taken out, and put
// back as they were, wherever a copy of the project is made.
const textOf = (project) => JSON.stringify(project.pictures ? { ...project, pictures: 0 } : project);
function fromText(text, pictures) {
  const project = JSON.parse(text);
  if (pictures) project.pictures = pictures;
  return project;
}

/** A copy of the project with every layout in its own place: as it is saved. It shares the pictures. */
export const wholeProject = (project = state.project) => seenAs(fromText(textOf(project), project.pictures));

/** Put a changed copy from wholeProject() in the place of the project, as one undo step. */
export function replaceWhole(next, config = state.config) {
  mutate(() => { state.project = normalize(next); state.config = config; });
  learnIds(next);
}

// ---------------------------------------------------------------------------------------------
// Editing with undo. Every step remembers the configuration it was made in, and undo goes back there.

/** The project as it is, for going back to. */
const snapshot = () => ({ text: textOf(state.project), pictures: state.project.pictures });

function committed(before, config) {
  syncBlocks();
  tab.undo.push({ ...before, config });
  if (tab.undo.length > 100) tab.undo.shift();
  tab.redo.length = 0;
  state.dirty = true;
  state.rev++;
  emit('change');
}

/** Apply an edit as one undo step. `fn` receives the project and the current sheet. */
export function mutate(fn) {
  const before = snapshot(), was = inView();
  fn(state.project, currentSheet());
  look();
  repairNavigation();
  announce(was);
  committed(before, was.config);
}

/**
 * Put a changed version of the project (from the core, or an accepted proposal) in the place of the
 * one that is open, as one undo step.
 */
export function replaceProject(next) {
  // The core does not know which layout is in view.
  mutate((p) => { state.project = normalize(markAs(next, p)); });
  learnIds(next);
}

/** Start a drag or other multi-step edit: change the project directly, calling touch(). */
export function beginGesture() {
  gesture = snapshot();
}
export function touch() {
  state.rev++;
  emit('draw');
}
export function endGesture() {
  if (gesture === null) return;
  const before = gesture;
  gesture = null;
  if (before.text !== textOf(state.project)) committed(before, state.config);
}
export function cancelGesture() {
  if (gesture === null) return;
  state.project = fromText(gesture.text, gesture.pictures);
  gesture = null;
  repairNavigation();
  state.rev++;
  emit('draw');
}
export const inGesture = () => gesture !== null;

function restore(from, to) {
  if (!from.length) return;
  const { text, pictures, config } = from.pop(), was = inView();
  to.push({ ...snapshot(), config });
  state.project = fromText(text, pictures);
  look(config);
  repairNavigation();
  state.dirty = true;
  state.rev++;
  announce(was);
  emit('nav');
  emit('selection');
  emit('change');
}
export const undo = () => restore(tab.undo, tab.redo);
export const redo = () => restore(tab.redo, tab.undo);
export const canUndo = () => tab.undo.length > 0;
export const canRedo = () => tab.redo.length > 0;

// ---------------------------------------------------------------------------------------------
// Items and selection

export function find(id, sheet = currentSheet()) {
  for (const kind of KINDS) {
    const item = sheet[kind].find((i) => i.id === id);
    if (item) return { kind, item };
  }
  return null;
}

export function selected() {
  const sheet = currentSheet();
  return [...state.selection].map((id) => find(id, sheet)).filter(Boolean);
}

export function select(ids, { add = false, toggle = false } = {}) {
  if (!add && !toggle) state.selection.clear();
  for (const id of ids) {
    if (toggle && state.selection.has(id)) state.selection.delete(id);
    else state.selection.add(id);
  }
  emit('selection');
  emit('draw');
}

export function removeIds(sheet, ids) {
  for (const kind of KINDS) sheet[kind] = sheet[kind].filter((i) => !ids.has(i.id));
}

export function setTool(tool, opts = {}) {
  state.tool = tool;
  state.toolOpts = opts;
  emit('tool');
  emit('draw');
}

// ---------------------------------------------------------------------------------------------
// Symbols and references

export const symbolOf = (part) => state.project.symbols[part.symbol];

/** Copy a library symbol into the project so the file stays self-contained. */
export function ensureSymbol(sym) {
  if (!state.project.symbols[sym.id]) state.project.symbols[sym.id] = JSON.parse(JSON.stringify(sym));
  return state.project.symbols[sym.id];
}

/** Reference of a part in the sheet instance being viewed. */
export function refOf(part, key = pathKey()) {
  return state.project.instanceRefs?.[key]?.[part.id] ?? part.ref;
}

export function setRef(part, value) {
  const map = state.project.instanceRefs?.[pathKey()];
  if (map && part.id in map) map[part.id] = value;
  else part.ref = value;
}

function usedRefs() {
  const used = new Set();
  for (const s of state.project.sheets) for (const p of s.parts) used.add(p.ref);
  for (const map of Object.values(state.project.instanceRefs || {})) for (const r of Object.values(map)) used.add(r);
  return used;
}

export function nextRef(prefix) {
  const used = usedRefs();
  let n = 1;
  while (used.has(prefix + n)) n++;
  return prefix + n;
}

/**
 * Reference and unit for a part about to be placed. Units of a multi-unit device fill up an
 * incomplete device on the current sheet before a new device is started.
 */
export function refForNew(sym) {
  if (sym.power) return { ref: '#PWR', unit: 1 };
  const prefix = sym.prefix || 'U';
  if ((sym.units || 1) > 1) {
    const byRef = new Map();
    for (const p of currentSheet().parts) {
      if (p.symbol !== sym.id) continue;
      const r = refOf(p);
      if (!byRef.has(r)) byRef.set(r, new Set());
      byRef.get(r).add(p.unit || 1);
    }
    for (const [ref, units] of byRef) {
      for (let u = 1; u <= sym.units; u++) if (!units.has(u)) return { ref, unit: u };
    }
  }
  return { ref: nextRef(prefix), unit: 1 };
}

export const unitSuffix = (sym, unit) => ((sym?.units || 1) > 1 ? String.fromCharCode(64 + (unit || 1)) : '');

// ---------------------------------------------------------------------------------------------
// Blocks mirror the ports of the sheet they show

function portsOf(sheet) {
  const ports = new Map();
  for (const l of sheet.labels) {
    const name = (l.text || '').trim();
    if (l.kind === 'port' && name && !ports.has(name)) ports.set(name, l.dir || 'passive');
  }
  return ports;
}

const SIDE_FOR_DIR = { in: 'left', out: 'right', bidir: 'right', passive: 'left' };

/** Add block pins for new ports, drop pins of removed ports, and grow blocks to fit. */
export function syncBlocks() {
  for (const sheet of state.project.sheets) {
    for (const b of sheet.blocks) {
      const child = sheetById(b.sheet);
      if (!child) continue;
      const ports = portsOf(child);
      b.pins = (b.pins || []).filter((p) => ports.has(p.name));
      for (const [name, dir] of ports) {
        if (b.pins.some((p) => p.name === name)) continue;
        const side = SIDE_FOR_DIR[dir] || 'left';
        const taken = new Set(b.pins.filter((p) => p.side === side).map((p) => p.pos));
        let pos = 10;
        while (taken.has(pos)) pos += 10;
        b.pins.push({ name, side, pos });
      }
      for (const p of b.pins) {
        if (p.side === 'left' || p.side === 'right') b.h = Math.max(b.h, p.pos + 10);
        else b.w = Math.max(b.w, p.pos + 10);
      }
    }
  }
}

/** Rename a port label and the matching pins on every block that shows the sheet. */
export function renamePort(sheet, label, text) {
  const old = label.text.trim();
  label.text = text;
  const still = sheet.labels.some((l) => l !== label && l.kind === 'port' && l.text.trim() === old);
  if (still || !text.trim()) return;
  for (const s of state.project.sheets) {
    for (const b of s.blocks) {
      if (b.sheet !== sheet.id) continue;
      const pin = b.pins.find((p) => p.name === old);
      if (pin && !b.pins.some((p) => p.name === text.trim())) pin.name = text.trim();
    }
  }
}

/** How many blocks show a sheet, across the project. */
export const usesOf = (sheetId) => state.project.sheets.reduce((n, s) => n + s.blocks.filter((b) => b.sheet === sheetId).length, 0);

/** Project as saved: without symbols and pictures nothing uses any more. */
export function serialize(project = state.project) {
  const p = wholeProject(project);
  const used = new Set();
  for (const s of p.sheets) for (const part of s.parts) used.add(part.symbol);
  for (const id of Object.keys(p.symbols)) if (!used.has(id)) delete p.symbols[id];
  // Footprints stay while a part names them or a layout uses them.
  const boards = [p.board, ...(p.layouts || []).map((l) => l.board)];
  const fps = new Set(boards.flatMap((b) => b?.components || []).map((c) => c.footprint));
  for (const s of p.sheets) for (const part of s.parts) if (part.props?.footprint) fps.add(part.props.footprint);
  for (const sym of Object.values(p.symbols)) if (sym.props?.footprint) fps.add(sym.props.footprint);
  for (const id of Object.keys(p.footprints || {})) if (!fps.has(id)) delete p.footprints[id];
  const shown = new Set(p.sheets.flatMap((s) => s.drawings || []).map((d) => d.picture));
  if (p.pictures) p.pictures = Object.fromEntries(Object.entries(p.pictures).filter(([id]) => shown.has(id)));
  if (!Object.keys(p.pictures || {}).length) delete p.pictures;
  // A file without drawings stays as it was before there were any.
  for (const s of p.sheets) if (!s.drawings?.length) delete s.drawings;
  return JSON.stringify(p, null, 1) + '\n';
}

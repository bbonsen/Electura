// Application state: the open project, where we are in the hierarchy, selection, undo history.
// Everything that changes the project goes through mutate() or a gesture so it can be undone.

export const KINDS = ['parts', 'wires', 'labels', 'blocks', 'flags', 'texts'];

export const state = {
  project: null,
  /** Block ids from the root sheet down to the sheet being edited. */
  path: [],
  selection: new Set(),
  tool: 'select',
  /** Options of the active tool, e.g. the symbol being placed or the label kind. */
  toolOpts: {},
  view: { x: -200, y: -150, k: 2 },
  /** Latest result of the electrical rule check: { issues, errors, warnings, netlist }. */
  analysis: null,
  /** Index into analysis.netlist.nets of the highlighted net, or null. */
  highlightNet: null,
  /** Bumped on every project change; caches key on it. */
  rev: 0,
  dirty: false,
  /** { name, path } of the file the project was opened from or saved to. */
  file: null,
  /** Which editor is showing: 'schematic' or 'board'. */
  mode: 'schematic',
  /** Board editor state. Selection keys are 'c:<ref>', 't:<track id>', 'v:<via id>', 'z:<zone id>', 'outline'. */
  pcb: {
    view: { x: -10, y: -10, k: 8 },
    selection: new Set(),
    tool: 'select',
    toolOpts: {},
    /** Active copper layer. */
    layer: 0,
    /** Hidden layer keys: 'cu0', 'cu1', ..., 'silk-top', 'silk-bottom', 'fab', 'courtyard', 'ratsnest'. */
    hidden: new Set(['fab']),
    /** Name of the highlighted net, or null. */
    highlightNet: null,
    grid: 0.25,
    /** Latest design rule check: { issues, errors, warnings, ratsnest }. */
    report: null,
    /** What updating from the schematic would change: a sync report, or null when in step. */
    pending: null,
  },
};

// ---------------------------------------------------------------------------------------------
// Events: 'project' (another project loaded), 'change' (project edited), 'draw' (repaint only),
// 'nav' (moved to another sheet), 'selection', 'tool', 'analysis', 'mode' (schematic <-> board),
// 'drc' (board check finished), 'layers' (visible or active layer), 'highlight', 'view', 'theme'.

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

let idCounter = 0;
function scanIds(node) {
  if (Array.isArray(node)) node.forEach(scanIds);
  else if (node && typeof node === 'object') {
    if (typeof node.id === 'string') {
      const m = /(\d+)$/.exec(node.id);
      if (m) idCounter = Math.max(idCounter, +m[1]);
    }
    for (const k in node) if (k !== 'symbols' && k !== 'footprints') scanIds(node[k]);
  }
}
export const uid = (prefix) => prefix + ++idCounter;
/** Keep new ids clear of those of items that came from elsewhere. */
export function learnIds(project) {
  scanIds(project.sheets);
  scanIds(project.board);
  scanIds(project.layouts);
  scanIds(project.configurations);
}

// ---------------------------------------------------------------------------------------------
// Project and navigation

export function blankSheet(id, name) {
  return { id, name, parts: [], wires: [], labels: [], blocks: [], flags: [], texts: [] };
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

const undoStack = [];
const redoStack = [];
let gesture = null;

export function setProject(project, file = null) {
  state.project = normalize(project);
  state.path = [];
  state.selection.clear();
  state.highlightNet = null;
  state.analysis = null;
  state.file = file;
  state.dirty = false;
  undoStack.length = 0;
  redoStack.length = 0;
  idCounter = 0;
  learnIds(project);
  state.pcb.selection.clear();
  state.pcb.highlightNet = null;
  state.pcb.report = null;
  state.pcb.pending = null;
  state.pcb.layer = 0;
  state.pcb.sync = null;
  state.pcb.fitted = false;
  syncBlocks();
  state.rev++;
  emit('project');
  emit('nav');
  emit('selection');
  emit('change');
}

export const sheetById = (id) => state.project.sheets.find((s) => s.id === id);

/** The sheet at a path of block ids, or null when the path no longer exists. */
export function sheetAt(path) {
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
// Editing with undo

function committed(before) {
  syncBlocks();
  undoStack.push(before);
  if (undoStack.length > 100) undoStack.shift();
  redoStack.length = 0;
  state.dirty = true;
  state.rev++;
  emit('change');
}

/** Apply an edit as one undo step. `fn` receives the project and the current sheet. */
export function mutate(fn) {
  const before = JSON.stringify(state.project);
  fn(state.project, currentSheet());
  repairNavigation();
  committed(before);
}

/**
 * Put a changed version of the project (from the core, or an accepted proposal) in the place of the
 * one that is open, as one undo step.
 */
export function replaceProject(next) {
  mutate(() => { state.project = normalize(next); });
  learnIds(next);
}

/** Start a drag or other multi-step edit: change the project directly, calling touch(). */
export function beginGesture() {
  gesture = JSON.stringify(state.project);
}
export function touch() {
  state.rev++;
  emit('draw');
}
export function endGesture() {
  if (gesture === null) return;
  const before = gesture;
  gesture = null;
  if (before !== JSON.stringify(state.project)) committed(before);
}
export function cancelGesture() {
  if (gesture === null) return;
  state.project = JSON.parse(gesture);
  gesture = null;
  repairNavigation();
  state.rev++;
  emit('draw');
}
export const inGesture = () => gesture !== null;

function restore(from, to) {
  if (!from.length) return;
  to.push(JSON.stringify(state.project));
  state.project = JSON.parse(from.pop());
  repairNavigation();
  state.dirty = true;
  state.rev++;
  emit('nav');
  emit('selection');
  emit('change');
}
export const undo = () => restore(undoStack, redoStack);
export const redo = () => restore(redoStack, undoStack);
export const canUndo = () => undoStack.length > 0;
export const canRedo = () => redoStack.length > 0;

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

/** Project as saved: without symbols no part uses any more. */
export function serialize() {
  const p = JSON.parse(JSON.stringify(state.project));
  const used = new Set();
  for (const s of p.sheets) for (const part of s.parts) used.add(part.symbol);
  for (const id of Object.keys(p.symbols)) if (!used.has(id)) delete p.symbols[id];
  // Footprints stay while a part names them or a layout uses them.
  const boards = [p.board, ...(p.layouts || []).map((l) => l.board)];
  const fps = new Set(boards.flatMap((b) => b?.components || []).map((c) => c.footprint));
  for (const s of p.sheets) for (const part of s.parts) if (part.props?.footprint) fps.add(part.props.footprint);
  for (const sym of Object.values(p.symbols)) if (sym.props?.footprint) fps.add(sym.props.footprint);
  for (const id of Object.keys(p.footprints || {})) if (!fps.has(id)) delete p.footprints[id];
  return JSON.stringify(p, null, 1) + '\n';
}

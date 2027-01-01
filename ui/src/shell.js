// The shell: one place where every part of the interface registers what it adds to the window.
//
//   register({ id, menu, tools, panels, dialogs, overlays, commands, shortcuts, keys })
//
// Today's schematic and board use it like any later feature. A feature lives in a folder of its own,
// `src/features/<name>/index.js`, and is loaded because the folder is there; see features/README.md
// for the shape of each entry and an example.

import { state, on, setMode, setTool, setBoardTool } from './store.js';
import { h, icon, showMenu, keyLabel, fail } from './ui.js';
import { setSystemMenus, onSystemMenu } from './platform.js';

// ---- the registry ----------------------------------------------------------------------------------

const KINDS = ['menu', 'tools', 'panels', 'dialogs', 'overlays', 'commands', 'shortcuts', 'keys'];
const registry = Object.fromEntries(KINDS.map((k) => [k, []]));
const features = new Set();
let started = false;

/** The menus of the top bar. One without entries does not show. Groups: [id, heading]. */
const MENUS = [
  { id: 'file', label: 'File', icon: 'file', title: 'Open, save, import and export', groups: [['project'], ['import', 'Import'], ['export', 'Export']] },
  { id: 'tools', label: 'Tools', icon: 'tools', title: 'Work Electura does for you', groups: [] },
  { id: 'help', label: 'Help', icon: 'help', title: 'How to do things, and all keys', groups: [['pages'], ['about']] },
];
const SIDES = ['left', 'right', 'bottom'];

const sameMode = (a, b) => !a.mode || !b.mode || a.mode === b.mode;
const inMode = (x, mode = state.mode) => !x.mode || x.mode === mode;
const possible = (x) => inMode(x) && (!x.when || !!x.when());
const byOrder = (list) => list.map((x, i) => [x, i]).sort((a, b) => (a[0].order || 0) - (b[0].order || 0) || a[1] - b[1]).map((x) => x[0]);

/** 'Ctrl+Shift+S' -> 'ctrl+shift+s'; Cmd and Ctrl are the same key here. */
const keyId = (key) => {
  const parts = key.split('+').map((p) => p.toLowerCase());
  const last = parts.pop() || '+';
  return [...['ctrl', 'alt', 'shift'].filter((m) => parts.includes(m)), last].join('+');
};
const eventKeyId = (e) => {
  const k = e.key.toLowerCase();
  // On a Mac, Alt turns a letter into another character.
  const letter = e.altKey && /^Key([A-Z])$/.exec(e.code || '')?.[1].toLowerCase();
  // Shift is part of a character such as '?', but not of a letter or a named key.
  const shift = e.shiftKey && (k.length > 1 || k !== k.toUpperCase());
  return [(e.ctrlKey || e.metaKey) && 'ctrl', e.altKey && 'alt', shift && 'shift', letter || k].filter(Boolean).join('+');
};

function check(feature) {
  const bad = (what) => { throw new Error(`Feature "${feature.id}": ${what}`); };
  if (!feature.id || features.has(feature.id)) bad('it needs an id of its own.');
  for (const k of Object.keys(feature)) if (k !== 'id' && !KINDS.includes(k)) bad(`the shell knows no "${k}".`);
  const seen = Object.fromEntries(KINDS.map((k) => [k, [...registry[k]]]));
  for (const kind of KINDS) {
    for (const x of feature[kind] || []) {
      const name = `${kind} "${x.id || x.label || x.key}"`;
      if (['tools', 'panels', 'dialogs', 'overlays', 'commands'].includes(kind)) {
        if (!x.id) bad(`${name} needs an id.`);
        if (seen[kind].some((o) => o.id === x.id && sameMode(o, x))) bad(`${name} is there already.`);
      }
      if (kind === 'menu' && !(x.label && x.action && MENUS.some((m) => m.id === x.menu))) bad(`${name} needs a label, an action and one of the menus ${MENUS.map((m) => m.id).join(', ')}.`);
      if (kind === 'panels' && !(SIDES.includes(x.side) && (x.draw || x.mount))) bad(`${name} needs a side (${SIDES.join(', ')}) and draw or mount.`);
      if (kind === 'overlays' && !x.draw) bad(`${name} needs draw(ctx, view).`);
      if ((kind === 'commands' || kind === 'shortcuts') && !x.run) bad(`${name} needs run().`);
      if ((kind === 'keys' || kind === 'shortcuts') && !(x.key && x.title)) bad(`${name} needs a key and a title.`);
      // What the drawings read themselves is only listed: there a key depends on what is being done.
      if (x.key && kind !== 'keys') {
        const other = [...seen.menu, ...seen.tools, ...seen.commands, ...seen.shortcuts].find((o) => o.key && keyId(o.key) === keyId(x.key) && sameMode(o, x));
        if (other) bad(`${name} wants the key ${x.key}, which belongs to "${other.id || other.label || other.title}".`);
      }
      seen[kind].push(x);
    }
  }
}

/** Add a feature to the window. Throws, and adds nothing, when an entry is wrong or taken. */
export function register(feature) {
  check(feature);
  features.add(feature.id);
  for (const kind of KINDS) registry[kind].push(...(feature[kind] || []));
  if (!started) return;
  feature.dialogs?.forEach(addDialog);
  feature.panels?.forEach(addPanel);
  refresh();
}

/** The entries of one kind that apply to a mode, in order. */
export const entries = (kind, mode = state.mode) => byOrder(registry[kind].filter((x) => inMode(x, mode)));

// ---- styles ------------------------------------------------------------------------------------------

const styles = [];
/** Load a style sheet that belongs to a feature: style(new URL('./name.css', import.meta.url)). */
export function style(url) {
  if (typeof document === 'undefined') return;
  const link = h('link', { rel: 'stylesheet', href: String(url) });
  styles.push(new Promise((done) => {
    link.onload = done;
    link.onerror = () => { console.error(`Style sheet not found: ${url}`); done(); };
  }));
  document.head.append(link);
}
export const stylesLoaded = () => Promise.all(styles);

// ---- tools --------------------------------------------------------------------------------------------

const selectedTool = () => (state.mode === 'board' ? state.pcb.tool : state.tool);
/** The tool in use, as registered: the one that says it is active, else the one with that id. */
export function activeTool() {
  const tools = entries('tools');
  return tools.find((t) => t.active?.()) || tools.find((t) => t.id === selectedTool() && !t.active) || null;
}

export function chooseTool(tool) {
  if (tool.choose) return tool.choose();
  if (state.mode === 'board') setBoardTool(tool.id, { ...(tool.opts || {}) });
  else setTool(tool.id, { ...(tool.opts || {}) });
}

/** Take the tool with this key, if there is one. For the editors' keyboard handlers. */
export function toolKey(key) {
  const tool = entries('tools').find((t) => t.key && keyId(t.key) === key.toLowerCase());
  if (tool) chooseTool(tool);
  return !!tool;
}

/** The overlay whose mark is being held with the select tool. */
let held = null;
const seen = (mode) => entries('overlays', mode).filter((o) => !broken.has(o) && (!o.when || o.when()) && !state.pcb.hidden.has('overlay:' + o.id));

/**
 * Hand a pointer or key event of the drawing to the active tool, if it wants it: tools of features
 * have `pointer(kind, at)` with kind 'down', 'move' or 'up', and `press(event)` for keys, which
 * returns true when it used the key. With the select tool, overlays are asked the same: one that
 * returns true for 'down' has the pointer until 'up', as its mark lies over the drawing.
 */
export function toolPointer(kind, at) {
  const tool = activeTool();
  if (tool?.pointer) {
    tool.pointer(kind, at);
    return true;
  }
  if (kind === 'down') held = tool?.id === 'select' ? seen(state.mode).find((o) => o.pointer?.('down', at) === true) || null : null;
  else held?.pointer(kind, at);
  const took = !!held;
  if (kind === 'up') held = null;
  return took;
}
export const toolPress = (e) => !!activeTool()?.press?.(e) || (activeTool()?.id === 'select' && seen(state.mode).some((o) => o.press?.(e) === true));

function drawToolbar() {
  const bar = $('toolbar');
  bar.replaceChildren();
  let last = null;
  for (const t of entries('tools')) {
    if (last && t.group !== last.group) bar.append(h('div', { class: 'divider' }));
    last = t;
    bar.append(h('button', {
      dataset: { tool: t.id, tip: t.key ? `${t.tip}  ·  ${t.key}` : t.tip }, 'aria-label': t.tip, onclick: () => chooseTool(t),
    }, icon(t.icon)));
  }
}

function drawTool() {
  const tool = activeTool();
  for (const b of document.querySelectorAll('#toolbar button')) b.classList.toggle('active', b.dataset.tool === tool?.id);
  $('hint').replaceChildren(...(tool?.hint ? [tool.hint, helpButton(`tool/${state.mode}/${tool.id}`)] : []));
  const opts = $('tool-options');
  opts.replaceChildren();
  tool?.options?.(opts);
}

// ---- menus --------------------------------------------------------------------------------------------

/** The entries of a menu as showMenu() wants them, with headings and lines between the groups. */
export function menuItems(id) {
  const items = entries('menu').filter((x) => x.menu === id && possible(x));
  const known = MENUS.find((m) => m.id === id).groups;
  const groups = [...known, ...new Set(items.map((x) => x.group))].filter((g, i, all) => typeof g !== 'string' || !all.some((k) => Array.isArray(k) && k[0] === g));
  const out = [];
  for (const g of groups) {
    // A group of a feature's own is headed by its name.
    const [name, heading] = Array.isArray(g) ? g : [g, g];
    const mine = items.filter((x) => x.group === name);
    if (!mine.length) continue;
    if (out.length) out.push({ divider: true });
    if (heading) out.push({ heading });
    out.push(...mine.map((x) => ({ ...x, action: () => run(x.action) })));
  }
  return out;
}

function drawMenus() {
  $('menus').replaceChildren(...MENUS.filter((m) => menuItems(m.id).length).map((m) => {
    const button = h('button', { id: 'btn-' + m.id, title: m.title, onclick: () => showMenu(button, menuItems(m.id)) }, h('span', { dataset: { icon: m.icon } }, icon(m.icon)), m.label);
    return button;
  }));
  const menus = systemMenus(), now = JSON.stringify(menus);
  if (now !== shownInSystem) setSystemMenus(menus);
  shownInSystem = now;
}

let shownInSystem = '';
export const entryId = (x) => [x.menu, x.group, x.label].join('/');

/** The same menus for the menu bar of a Mac. There the groups of File with a heading are menus in it. */
export function systemMenus() {
  return MENUS.map((m) => {
    const items = [];
    let into = items;
    for (const x of menuItems(m.id)) {
      if (x.divider) { into = items; items.push({ divider: true }); }
      else if (x.heading && m.id === 'file') items.push({ label: x.heading, items: (into = []) });
      else if (x.heading) items.push({ heading: x.heading });
      // A key of letters alone, such as Alt+A, would be taken from text that is being typed.
      else into.push({ id: entryId(x), label: x.label, ...(/^(Ctrl\+|F\d)/.test(x.key || '') ? { key: x.key } : {}) });
    }
    return { id: m.id, label: m.label, items };
  }).filter((m) => m.items.length);
}

/** The user picked an entry in the menu bar, which is there over a dialog too. */
export function pickFromSystem(id) {
  if (document.querySelector('dialog[open]')) return;
  document.activeElement?.blur?.(); // what is being typed in a field counts
  const x = entries('menu').find((e) => entryId(e) === id && possible(e));
  if (x) run(x.action);
}

// ---- panels ------------------------------------------------------------------------------------------

/** Panel -> { box: element around it, body: element it draws in }. */
const views = new Map();
let rightPanel = null;
let bottomPanel = null;

const available = (side) => entries('panels').filter((p) => p.side === side && possible(p));
const current = (side, wanted) => { const list = available(side); return list.find((p) => p.id === wanted) || list[0] || null; };

function showing(p) {
  if (!possible(p)) return false;
  return p.side === 'left' || (p.side === 'right' ? current('right', rightPanel) === p : true);
}

/** Draw into a panel; one that fails says so in the console and leaves the others alone. */
function paint(p, el) {
  try { p.draw(el); } catch (err) { console.error(`Panel "${p.id}":`, err); }
}

function drawPanel(p) {
  const v = views.get(p);
  if (!v || !p.draw || !showing(p)) return;
  // One that is about to come on screen is drawn by the refresh() that puts it there.
  if (p.side !== 'bottom') return void (v.body.isConnected && paint(p, v.body));
  const status = p.status?.();
  if (status) {
    v.summary.textContent = status.text;
    if (current('bottom') === p) {
      $('check-badge').className = 'badge ' + status.kind;
      $('check-badge').textContent = status.badge;
    }
  }
  if (current('bottom', bottomPanel) === p) paint(p, $('issues-list'));
}

function addPanel(p) {
  const body = h('div', { id: p.id, class: p.className || '' });
  if (p.side === 'left') {
    const box = h('section', { class: 'panel' + (p.grow ? ' grow' : '') }, h('h2', {}, p.title, ' ', p.head?.() || null), body);
    views.set(p, { box, body });
  } else if (p.side === 'right') views.set(p, { box: body, body });
  else views.set(p, { summary: h('span', { class: 'muted' }) });
  p.mount?.(body);
  for (const evt of new Set(p.on || [])) on(evt, () => drawPanel(p));
}

function layOutPanels() {
  const left = entries('panels').filter((p) => p.side === 'left');
  const place = (host, boxes) => { if (boxes.length !== host.children.length || boxes.some((b, i) => host.children[i] !== b)) host.replaceChildren(...boxes); };
  place($('left'), left.filter(possible).map((p) => views.get(p).box));

  const right = available('right');
  const shown = current('right', rightPanel);
  $('right-tabs').replaceChildren(...(right.length > 1 ? right.map((p) => h('button', { class: p === shown ? 'active' : '', onclick: () => showPanel(p.id) }, p.title)) : []));
  place($('right-body'), shown ? [views.get(shown).box] : []);

  const bottom = available('bottom');
  const open = current('bottom', bottomPanel);
  $('issues-head').replaceChildren(...bottom.map((p) => h('button', {
    class: 'plain' + (bottom.length > 1 && p === open ? ' active' : ''),
    onclick: () => (p === current('bottom', bottomPanel) ? toggleBottom() : showPanel(p.id)),
  }, p === bottom[0] ? h('span', { dataset: { icon: 'chevron' } }, icon('chevron')) : null, h('strong', {}, p.title), ' ', views.get(p).summary)));
}

/** Lay out and draw everything again, after something that `when()` depends on has changed. */
export function refresh() {
  if (!started) return;
  layOutPanels();
  drawMenus();
  drawToolbar();
  drawTool();
  for (const p of registry.panels) drawPanel(p);
}

/** Bring a panel into view: the tab on the right, the open list at the bottom. */
export function showPanel(id) {
  const p = entries('panels').find((x) => x.id === id && possible(x));
  if (!p) return;
  if (p.side === 'right') rightPanel = id;
  if (p.side === 'bottom') { bottomPanel = id; toggleBottom(true); }
  refresh();
}

/** The panel on the right that shows, or null. */
export const rightPanelNow = () => current('right', rightPanel);

/** Open or close the list at the bottom. */
export function toggleBottom(open) {
  $('issues').classList.toggle('collapsed', open === undefined ? undefined : !open);
}

// ---- dialogs -----------------------------------------------------------------------------------------

function addDialog(d) {
  const el = h('dialog', { id: d.id, class: d.className || 'sheet-dialog' });
  document.body.append(el);
  d.mount?.(el);
}

/** Open a registered dialog; `args` go to its `open(dialog, ...args)`. */
export function openDialog(id, ...args) {
  const d = registry.dialogs.find((x) => x.id === id);
  if (!d) throw new Error(`There is no dialog "${id}".`);
  const el = $(id);
  d.open?.(el, ...args);
  if (!el.open) el.showModal();
}

// ---- help ------------------------------------------------------------------------------------------------

let helper = null;
/** `fn(topic)` shows the help; features/help gives it. */
export const onHelp = (fn) => { helper = fn; };
/**
 * Show the help about a thing, by its topic: 'tool/board/route', 'dialog/fab', 'panel/heat',
 * 'menu/file/project/Save', 'finding/drc/short'. Which page that is stands in the pages (docs/help).
 */
export const help = (topic) => helper?.(topic);
/** A small question mark that does so, to put beside the thing. */
export const helpButton = (topic) => h('button', {
  type: 'button', class: 'help-link', title: 'Help about this', 'aria-label': 'Help about this', dataset: { help: topic }, onclick: (e) => { e.stopPropagation(); help(topic); },
}, icon('help'));

// ---- overlays ----------------------------------------------------------------------------------------

const broken = new Set();
/**
 * Paint the overlays of one editor; `mode` is the one that paints, which is not always the one that
 * shows. A broken overlay is reported once and left out after that.
 */
export function drawOverlays(mode, ctx, view) {
  for (const o of entries('overlays', mode)) {
    if (broken.has(o) || (o.when && !o.when()) || state.pcb.hidden.has('overlay:' + o.id)) continue;
    ctx.save();
    try {
      o.draw(ctx, view);
    } catch (err) {
      broken.add(o);
      console.error(`Overlay "${o.id}":`, err);
    }
    ctx.restore();
  }
}

// ---- commands and shortcuts ----------------------------------------------------------------------------

/** Everything a person can call by name now: [{ title, key, run }]. Menu entries and tools are in it. */
export function paletteEntries() {
  const of = (kind, make) => entries(kind).filter(possible).map(make);
  return [
    ...of('commands', (c) => ({ title: c.title, key: c.key, run: c.run })),
    ...of('tools', (t) => ({ title: `Tool: ${t.tip}`, key: t.key, run: () => chooseTool(t) })),
    ...of('menu', (m) => ({ title: `${MENUS.find((x) => x.id === m.menu).groups.find((g) => g[0] === m.group)?.[1] || MENUS.find((x) => x.id === m.menu).label}: ${m.label}`, key: m.key, run: m.action })),
  ];
}

/** The action a key press stands for, among menu entries, commands and shortcuts, or null. */
export function actionFor(e) {
  const id = eventKeyId(e);
  const hit = ['shortcuts', 'commands', 'menu'].flatMap((kind) => entries(kind)).find((x) => x.key && keyId(x.key) === id && possible(x));
  return hit ? hit.run || hit.action : null;
}

function onKeyDown(e) {
  // The editors come first: a key they used is not looked at again.
  if (e.defaultPrevented || document.querySelector('dialog[open]')) return;
  const named = /^F\d+$/.test(e.key);
  if (!named && document.activeElement?.closest?.('input, textarea, select, [contenteditable]')) return;
  const action = actionFor(e);
  if (!action) return;
  e.preventDefault();
  run(action);
}

/** Run an action and tell the user when it fails. */
export async function run(action) {
  try { await action(); } catch (err) { fail(err); }
}

function mountPalette(dialog) {
  const input = h('input', { placeholder: 'What do you want to do?', spellcheck: false, 'aria-label': 'Command' });
  const list = h('div', { class: 'list' });
  let hits = [];
  let at = 0;
  const choose = (x) => { dialog.close(); if (x) run(x.run); };
  const draw = () => {
    const words = input.value.toLowerCase().split(/\s+/).filter(Boolean);
    hits = paletteEntries().filter((x) => words.every((w) => x.title.toLowerCase().includes(w)));
    at = Math.max(0, Math.min(at, hits.length - 1));
    list.replaceChildren(...hits.map((x, i) => h('div', { class: 'row' + (i === at ? ' active' : ''), onclick: () => choose(x) },
      h('span', { class: 'name' }, x.title), x.key ? h('span', { class: 'count' }, keyLabel(x.key)) : null)));
    if (!hits.length) list.append(h('div', { class: 'empty' }, 'Nothing by that name.'));
    list.children[at]?.scrollIntoView({ block: 'nearest' });
  };
  input.addEventListener('input', () => { at = 0; draw(); });
  input.addEventListener('keydown', (e) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (step) { at += step; draw(); } else if (e.key === 'Enter') choose(hits[at]); else return;
    e.preventDefault();
  });
  dialog.append(h('div', { class: 'dialog-head' }, input), list);
  dialog.addEventListener('click', (e) => { if (e.target === dialog) dialog.close(); });
  dialog.addEventListener('close', () => { input.value = ''; });
  return () => { at = 0; draw(); };
}

let drawPalette;
register({
  id: 'shell',
  dialogs: [{ id: 'palette', mount: (el) => { drawPalette = mountPalette(el); }, open: () => drawPalette() }],
  shortcuts: [
    { key: 'Ctrl+Shift+P', title: 'Everything you can do, by name', run: () => openDialog('palette') },
    { key: 'F1', title: 'Go to the schematic', run: () => setMode('schematic') },
    { key: 'F2', title: 'Go to the board', run: () => setMode('board') },
  ],
});

// ---- set-up -------------------------------------------------------------------------------------------

const $ = (id) => document.getElementById(id);

/** Build the window from what has been registered. Later registrations join in at once. */
export function start() {
  started = true;
  registry.dialogs.forEach(addDialog);
  registry.panels.forEach(addPanel);
  on('mode', () => { document.body.dataset.mode = state.mode; refresh(); });
  on('project', () => registry.panels.forEach(drawPanel));
  on('tool', drawTool);
  on('layers', () => { if (state.mode === 'board') drawTool(); });
  window.addEventListener('keydown', onKeyDown);
  onSystemMenu(pickFromSystem);
  document.body.dataset.mode = state.mode;
}

// Board mode panels: layers, components and nets on the left, the inspector on the right, the
// design rule check along the bottom, and the footprint chooser.

import { register, entries, openDialog, helpButton } from '../shell.js';
import { h, icon, toast, fail } from '../ui.js';
import { confirm } from '../platform.js';
import { nextFrame } from '../frame.js';
import { state, on, emit, mutate, findBoard, selectBoard, setBoardTool, setMode, goTo, select } from '../store.js';
import * as M from './model.js';
import { outlineOf } from './shape.js';
import { rectOf, shapeSize, shapeFields, describe, cutterHint, SHAPE_TIPS } from './shape-panel.js';
import { layerColor, colors, renderFootprintPreview } from './render.js';
import {
  requestBoardDraw, centerOnBoard, setLayer, rotateBoardSelection, flipBoardSelection, lockBoardSelection, deleteBoardSelection,
} from './editor.js';
import {
  updateFromSchematic, syncNotes, catalog, footprintByName, suggestions, alike, assignFootprint, pinCount, pinNumbers, setRectOutline,
  setLayerCount, changeFreeFootprint, renameFree,
} from './board.js';
import { call } from '../core.js';
import { roundCorners, cornersOfAll, teardropFields } from './route/round.js';
import { openFootprintEditor } from '../libedit/footprint.js';
import { countFindings } from '../panels/findings.js';
import { fitField, useOf } from '../panels/fit.js';
import * as lib from '../library.js';
import * as kicad from '../kicad/index.js';

const pcb = () => state.pcb;
const $ = (id) => document.getElementById(id);
const fmt = (v) => String(Math.round(v * 1000) / 1000);
const short = (name) => (name || '').split(':').pop();
const byName = new Intl.Collator('en', { numeric: true }).compare;

// ---- left: layers ----------------------------------------------------------------------------------

function toggleHidden(key) {
  if (pcb().hidden.has(key)) pcb().hidden.delete(key); else pcb().hidden.add(key);
  emit('layers');
}

function drawLayers(list) {
  const b = M.board();
  const rows = [];
  const eye = (key) => h('button', {
    class: 'icon small eye' + (pcb().hidden.has(key) ? ' off' : ''), title: pcb().hidden.has(key) ? 'Show' : 'Hide',
    onclick: (e) => { e.stopPropagation(); toggleHidden(key); },
  }, icon(pcb().hidden.has(key) ? 'eyeOff' : 'eye'));
  const n = M.bottomLayer(b) + 1;
  for (let i = 0; i < n; i++) {
    rows.push(h('div', {
      class: 'row' + (pcb().layer === i ? ' active' : ''), title: `Work on ${M.layerName(i, b)} (${i + 1})`,
      onclick: () => setLayer(i),
    }, h('span', { class: 'swatch', style: `background:${layerColor(i, b)}` }), h('span', { class: 'name' }, M.layerName(i, b)),
    h('span', { class: 'count' }, 'copper'), eye('cu' + i)));
  }
  for (const [key, name, color] of [
    ['silk-top', 'Silkscreen top', colors['silk-top']], ['silk-bottom', 'Silkscreen bottom', colors['silk-bottom']],
    ['pour', 'Copper of zones', layerColor(pcb().layer, b)], ['keepouts', 'Areas to keep free', colors.keepout],
    ['courtyard', 'Courtyards', colors.courtyard], ['fab', 'Component outlines', colors.fab], ['ratsnest', 'Unrouted connections', colors.ratsnest],
  ]) {
    rows.push(h('div', { class: 'row', onclick: () => toggleHidden(key) },
      h('span', { class: 'swatch line', style: `background:${color}` }), h('span', { class: 'name' }, name), eye(key)));
  }
  // What features draw on the board can be hidden like a layer.
  for (const o of entries('overlays', 'board')) {
    if (!o.title) continue;
    const key = 'overlay:' + o.id;
    rows.push(h('div', { class: 'row', onclick: () => toggleHidden(key) }, h('span', { class: 'swatch line', style: `background:${o.color || 'var(--muted)'}` }), h('span', { class: 'name' }, o.title), eye(key)));
  }
  list.replaceChildren(...rows);
}

// ---- left: components --------------------------------------------------------------------------------

function drawComponents(list) {
  const b = M.board();
  const comps = (state.analysis?.netlist?.components || []).filter((c) => !c.ref.startsWith('#'));
  const placed = new Map((b?.components || []).map((c) => [c.ref, c]));
  const rows = comps.map((c) => {
    const on = placed.get(c.ref);
    const missing = !c.footprint;
    const unknown = !missing && !on && !c.ref.includes('?');
    const use = c.units[0] ? useOf(`${c.units[0].path}|${c.units[0].part}`) : 'fitted';
    return h('div', {
      class: 'row' + (pcb().selection.has('c:' + c.ref) ? ' active' : ''),
      title: use === 'leftOut' ? `${c.ref} · left out of this layout` : missing ? 'No footprint yet: click to choose one' : `${c.ref} · ${c.value || ''} · ${c.footprint}`,
      onclick: (e) => {
        if (on) {
          selectBoard(['c:' + c.ref], { toggle: e.shiftKey });
          if (!e.shiftKey) centerOnBoard(on.x, on.y, 0);
        } else if (use === 'leftOut') toast(`${c.ref} is left out of this layout. Take it in again in the schematic, or in the table of configurations.`);
        else if (c.ref.includes('?')) toast('Number this part first: Annotate in the schematic.');
        else openFootprintChooser(c.ref);
      },
    }, h('span', { class: 'name' }, h('strong', {}, c.ref), ' ', h('span', { class: 'muted' }, c.value || '')),
    use === 'leftOut' ? h('span', { class: 'tag' }, 'left out') : use === 'notFitted' ? h('span', { class: 'tag' }, 'not fitted') : null,
    use === 'leftOut' ? null : missing ? h('span', { class: 'tag warn' }, 'footprint?')
      : unknown ? h('span', { class: 'tag warn' }, pcb().pending ? 'not placed' : 'unknown')
        : h('span', { class: 'count' }, short(c.footprint)),
    on?.locked ? h('span', { class: 'lock', title: 'Locked' }, icon('lock')) : null);
  });
  for (const c of b?.components || []) {
    if (!c.free) continue;
    rows.push(h('div', {
      class: 'row' + (pcb().selection.has('c:' + c.ref) ? ' active' : ''), title: `${c.ref} · ${c.footprint} · only on the board`,
      onclick: (e) => {
        selectBoard(['c:' + c.ref], { toggle: e.shiftKey });
        if (!e.shiftKey) centerOnBoard(c.x, c.y, 0);
      },
    }, h('span', { class: 'name' }, h('strong', {}, c.ref)), h('span', { class: 'count' }, short(c.footprint)), c.locked ? h('span', { class: 'lock', title: 'Locked' }, icon('lock')) : null));
  }
  list.replaceChildren(...(rows.length ? rows : [h('div', { class: 'muted', style: 'padding:4px 8px;font-size:12px' }, 'Parts of the schematic appear here.')]));
  $('component-count').textContent = comps.length ? `${comps.filter((c) => placed.has(c.ref)).length}/${comps.length}` : '';
}

// ---- left: nets ----------------------------------------------------------------------------------------

function drawBoardNets(list) {
  const status = new Map((pcb().report?.ratsnest?.nets || []).map((n) => [n.name, n]));
  const rows = [];
  for (const net of state.analysis?.netlist?.nets || []) {
    const pins = net.nodes.length;
    if (pins < 2) continue;
    if (rows.length > 400) break;
    const st = status.get(net.name);
    const open = st ? Math.max(0, st.islands - 1) : null;
    rows.push(h('div', {
      class: 'row' + (pcb().highlightNet === net.name ? ' active' : ''),
      title: net.nodes.map((n) => `${n.ref}.${n.pin}`).join(', '),
      onclick: () => {
        pcb().highlightNet = pcb().highlightNet === net.name ? null : net.name;
        emit('highlight');
        requestBoardDraw();
      },
    }, h('span', { class: 'name' }, net.name),
    open == null ? h('span', { class: 'count' }, pins)
      : open ? h('span', { class: 'count todo', title: `${open} still to route` }, `${open} open`)
        : h('span', { class: 'count done', title: 'Fully routed' }, '✓')));
  }
  list.replaceChildren(...(rows.length ? rows : [h('div', { class: 'muted', style: 'padding:4px 8px;font-size:12px' }, 'Nets of the schematic appear here.')]));
}

// ---- stage: banner and empty state --------------------------------------------------------------------

function drawBanner() {
  const el = $('board-banner');
  if (state.mode !== 'board') { el.hidden = true; return; }
  const b = M.board();
  const r = pcb().sync;
  const comps = (state.analysis?.netlist?.components || []).filter((c) => !c.ref.startsWith('#'));
  const notes = syncNotes(r);
  const fix = r?.withoutFootprint?.length
    ? h('button', { class: 'outline', onclick: () => openFootprintChooser(r.withoutFootprint[0]) }, 'Choose footprints')
    : null;
  if (!b) {
    el.className = 'board-start';
    el.hidden = false;
    const ready = r ? r.added.length : 0;
    el.replaceChildren(...[
      h('strong', {}, 'No board yet'),
      h('div', {}, comps.length
        ? `The schematic has ${comps.length} ${comps.length === 1 ? 'part' : 'parts'}; ${ready} ${ready === 1 ? 'has' : 'have'} a footprint and can be placed.`
        : 'Draw the schematic first: the board gets its parts and connections from it.'),
      notes ? h('div', { class: 'muted' }, `Waiting: ${notes}.`) : null,
      h('div', { class: 'actions', style: 'justify-content:center;margin-top:8px' },
        h('button', { class: 'primary', disabled: !comps.length, onclick: () => updateFromSchematic() }, 'Create the board'), fix),
    ].filter(Boolean));
    return;
  }
  const p = pcb().pending;
  if (!p && !notes) { el.hidden = true; return; }
  el.className = 'board-note';
  el.hidden = false;
  const bits = [];
  if (p?.added.length) bits.push(`${p.added.length} new`);
  if (p?.removed.length) bits.push(`${p.removed.length} removed`);
  if (p?.changed.length) bits.push(`${p.changed.length} changed`);
  if (fix) fix.classList.add('small');
  el.replaceChildren(...[
    h('span', {}, p ? `The schematic has changed: ${bits.join(', ')}.` : `Not on the board yet: ${notes}.`),
    p ? h('button', { class: 'primary small', onclick: () => updateFromSchematic() }, 'Update board') : null,
    fix,
  ].filter(Boolean));
}

// ---- bottom: design rule check ---------------------------------------------------------------------

function keysOf(items) {
  const b = M.board();
  const keys = [];
  for (const id of items || []) {
    if (b.components.some((c) => c.ref === id)) keys.push('c:' + id);
    else if (b.tracks.some((t) => t.id === id)) keys.push('t:' + id);
    else if (b.vias.some((v) => v.id === id)) keys.push('v:' + id);
    else if ((b.zones || []).some((z) => z.id === id)) keys.push('z:' + id);
    else if ((b.keepouts || []).some((k) => k.id === id)) keys.push('k:' + id);
    else if ((b.drawings || []).some((d) => d.id === id)) keys.push('d:' + id);
  }
  return keys;
}

function status() {
  const r = pcb().report;
  if (!r) return { kind: 'ok', badge: '–', text: 'No board yet' };
  return {
    kind: r.errors ? 'error' : r.warnings ? 'warn' : 'ok',
    badge: r.errors || r.warnings || '✓',
    text: countFindings(r) || 'The board meets its design rules',
  };
}

function drawBoardIssues(list) {
  const r = pcb().report;
  if (!r) return void list.replaceChildren();
  const b = M.board();
  list.replaceChildren(...r.issues.slice(0, 500).map((issue) => h('div', {
    class: 'row',
    onclick: () => {
      if (issue.layer != null) setLayer(issue.layer);
      if (issue.x != null) centerOnBoard(issue.x, issue.y);
      selectBoard(keysOf(issue.items));
    },
  }, h('span', { class: 'dot ' + issue.severity }), h('span', {}, issue.message),
  h('span', { class: 'where' }, issue.layer != null ? M.layerName(issue.layer, b) : ''), helpButton(`finding/drc/${issue.code}`))));
  if (!r.issues.length) list.replaceChildren(h('div', { class: 'muted', style: 'padding:6px 8px' }, 'The design rule check runs as you work. Nothing to fix.'));
}

// ---- right: inspector ----------------------------------------------------------------------------------

/** With `optional`, an emptied field commits null: the usual value, shown as the placeholder, holds again. */
function numberField(label, value, commit, opts = {}) {
  const input = h('input', {
    value: value == null ? '' : fmt(value), inputMode: 'decimal', spellcheck: false, placeholder: opts.placeholder ?? '',
    onchange: (e) => {
      const v = parseFloat(e.target.value.replace(',', '.'));
      if (opts.optional && !e.target.value.trim()) commit(null);
      else if (Number.isFinite(v) && (opts.min == null || v >= opts.min)) commit(v);
      else e.target.value = value == null ? '' : fmt(value);
    },
    onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); e.stopPropagation(); },
  });
  return h('div', { class: 'field' }, h('label', {}, label), h('div', { class: 'inline' }, input, opts.unit ? h('span', { class: 'muted' }, opts.unit) : null));
}

function selectField(label, value, options, commit) {
  return h('div', { class: 'field' }, h('label', {}, label),
    h('select', { onchange: (e) => commit(e.target.value) }, options.map(([v, text]) => h('option', { value: v, selected: String(v) === String(value) }, text))));
}

function checkField(label, value, commit, note) {
  return h('div', { class: 'field' }, h('label', {}, label),
    h('label', { class: 'inline' }, h('input', { type: 'checkbox', checked: !!value, onchange: (e) => commit(e.target.checked) }), note ? h('span', { class: 'muted' }, note) : null));
}

function textField(label, value, commit) {
  return h('div', { class: 'field' }, h('label', {}, label), h('input', {
    value, spellcheck: false, onchange: (e) => { const v = e.target.value.trim(); if (v) commit(v); else e.target.value = value; },
    onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); e.stopPropagation(); },
  }));
}

/** Set a value that need not be there: null takes it away. */
const put = (o, key, v) => { if (v == null || v === false) delete o[key]; else o[key] = v; };

const readField = (label, value) => h('div', { class: 'field' }, h('label', {}, label), h('span', { style: 'user-select:text' }, value));
const actions = (...buttons) => h('div', { class: 'actions' }, ...buttons);
const act = (label, iconName, fn, cls = '') => h('button', { class: 'outline ' + cls, onclick: fn }, iconName ? icon(iconName) : null, label);

/** Edit a board item found again by its key, as one undo step. */
function edit(key, fn) {
  mutate(() => {
    const hit = findBoard(key);
    if (!hit) return;
    const locked = hit.item.locked;
    fn(hit.item);
    // The autorouter leaves alone what a person changed; locking says so by itself.
    if (hit.item.locked === locked) delete hit.item.auto;
  });
}

function netOptions(current) {
  const names = M.netNames();
  if (current && !names.includes(current)) names.unshift(current);
  return [['', '(none)'], ...names.map((n) => [n, n])];
}

function layerOptions() {
  const b = M.board();
  return Array.from({ length: M.bottomLayer(b) + 1 }, (_, i) => [i, M.layerName(i, b)]);
}

function showInSchematic(ref) {
  const comp = M.schematicComponent(ref);
  const u = comp?.units?.[0];
  if (!u) return;
  setMode('schematic');
  goTo(u.path === '/' ? [] : u.path.slice(1).split('/'));
  select([u.part]);
}

function componentView(key, c) {
  const sc = M.schematicComponent(c.ref);
  const fp = M.footprintOf(c);
  const canvas = h('canvas', { class: 'preview' });
  nextFrame(() => renderFootprintPreview(canvas, fp));
  const nets = M.placedPads().filter((p) => p.comp === c);
  const stranger = !sc && !c.free;
  return [
    h('div', {}, h('h3', {}, c.ref, c.locked ? h('span', { class: 'lock', title: 'Locked' }, icon('lock')) : null),
      h('div', { class: 'sub' }, [sc?.value, sc?.description].filter(Boolean).join(' · ') || (c.free ? 'Only on the board, not in the schematic' : sc ? '' : 'Not in the schematic any more'))),
    canvas,
    stranger ? h('div', { class: 'muted', style: 'font-size:12px' }, 'The next update from the schematic takes it off the board, unless you keep it: for a mounting hole, a logo or a test point.') : null,
    stranger ? actions(act('Keep on the board', 'lock', () => edit(key, (o) => { o.free = true; }))) : null,
    h('div', { class: 'fields' },
      c.free ? textField('Name', c.ref, (v) => renameFree(c.ref, v)) : null,
      h('div', { class: 'field' }, h('label', {}, 'Footprint'),
        h('button', { class: 'outline pick', title: c.footprint, onclick: () => (c.free ? openFreeChooser(c.ref) : openFootprintChooser(c.ref)) }, h('span', {}, short(c.footprint)))),
      numberField('X', c.x, (v) => edit(key, (o) => { o.x = v; }), { unit: 'mm' }),
      numberField('Y', c.y, (v) => edit(key, (o) => { o.y = v; }), { unit: 'mm' }),
      numberField('Rotation', c.rot || 0, (v) => edit(key, (o) => { o.rot = ((v % 360) + 360) % 360; }), { unit: '°' }),
      selectField('Side', c.side || 'top', [['top', 'Top'], ['bottom', 'Bottom']], (v) => edit(key, (o) => { o.side = v; })),
      checkField('Locked', c.locked, (v) => edit(key, (o) => { if (v) o.locked = true; else delete o.locked; }), 'keep this placement'),
      sc && c.source ? fitField([c.source]) : null,
    ),
    actions(act('Rotate', 'rotate', () => rotateBoardSelection(90)), act('Flip side', 'flip', flipBoardSelection),
      sc ? act('Show in schematic', 'enter', () => showInSchematic(c.ref)) : null,
      c.free ? act('Delete', 'trash', deleteBoardSelection, 'danger') : null),
    nets.length ? h('div', { class: 'section-title', style: 'margin:6px 0 0' }, 'Pads') : null,
    h('div', { class: 'padlist' }, nets.map((p) => h('div', {
      class: 'row', onclick: () => { pcb().highlightNet = p.net || null; emit('highlight'); requestBoardDraw(); },
    }, h('span', { class: 'name' }, p.number || '–'), h('span', { class: 'count' }, p.net || 'not connected')))),
  ];
}

/** The radius of the corners of tracks, where they have corners. */
function cornerField(tracks) {
  const { count, radius } = cornersOfAll(tracks);
  if (!count) return null;
  const f = numberField('Corner radius', radius || null, (v) => roundCorners(tracks.map((t) => t.id), v || 0), { unit: 'mm', min: 0, optional: true, placeholder: radius == null ? 'mixed' : 'sharp' });
  f.classList.add('track-radius');
  f.title = 'Empty or 0 for sharp corners. Where there is no room for the radius a corner gets less.';
  return f;
}

function trackView(key, t) {
  const r = M.rulesFor(t.net);
  return [
    h('div', {}, h('h3', {}, 'Track'), h('div', { class: 'sub' }, `${t.net || 'No net'} · ${fmt(M.trackLength(t))} mm long${r.class ? ' · class ' + r.class : ''}`)),
    h('div', { class: 'fields' },
      selectField('Net', t.net, netOptions(t.net), (v) => edit(key, (o) => { o.net = v; })),
      selectField('Layer', t.layer, layerOptions(), (v) => edit(key, (o) => { o.layer = +v; })),
      numberField('Width', t.width, (v) => edit(key, (o) => { o.width = v; }), { unit: 'mm', min: 0.01 }),
      cornerField([t]),
      checkField('Locked', t.locked, (v) => edit(key, (o) => { if (v) o.locked = true; else delete o.locked; }), 'keep when rerouting'),
    ),
    actions(act('Delete', 'trash', deleteBoardSelection, 'danger')),
  ];
}

function viaView(key, v) {
  return [
    h('div', {}, h('h3', {}, 'Via'), h('div', { class: 'sub' }, `${v.net || 'No net'} · ${M.layerName(v.from)} to ${M.layerName(v.to)}`)),
    h('div', { class: 'fields' },
      selectField('Net', v.net, netOptions(v.net), (n) => edit(key, (o) => { o.net = n; })),
      numberField('X', v.x, (n) => edit(key, (o) => { o.x = n; }), { unit: 'mm' }),
      numberField('Y', v.y, (n) => edit(key, (o) => { o.y = n; }), { unit: 'mm' }),
      numberField('Diameter', v.diameter, (n) => edit(key, (o) => { o.diameter = n; }), { unit: 'mm', min: 0.05 }),
      numberField('Drill', v.drill, (n) => edit(key, (o) => { o.drill = n; }), { unit: 'mm', min: 0.05 }),
      checkField('Locked', v.locked, (n) => edit(key, (o) => { if (n) o.locked = true; else delete o.locked; })),
    ),
    actions(act('Delete', 'trash', deleteBoardSelection, 'danger')),
  ];
}

const RESHAPE = 'Drag a corner or an edge to reshape. Double-click an edge to add a corner, Alt-click a corner to remove it.';

function zoneView(key, z) {
  const r = M.rulesFor(z.net);
  const t = z.thermal || M.THERMAL;
  const joined = t.gap <= 0 ? 'solid' : t.bridge <= 0 ? 'none' : 'bridges';
  const poured = M.pouredCopper(z);
  const pieces = poured?.areas.length;
  const thermal = (v) => edit(key, (o) => put(o, 'thermal', v && v.gap === M.THERMAL.gap && v.bridge === M.THERMAL.bridge ? null : v));
  return [
    h('div', {}, h('h3', {}, 'Copper zone', z.locked ? h('span', { class: 'lock', title: 'Locked' }, icon('lock')) : null),
      h('div', { class: 'sub' }, !poured ? `${z.outline.length} corners`
        : !pieces ? 'No copper: it reaches no pad of its net' : `${Math.round(M.copperArea(poured) * 10) / 10} mm² of copper in ${pieces} ${pieces === 1 ? 'piece' : 'pieces'}`)),
    h('div', { class: 'fields' },
      selectField('Net', z.net, netOptions(z.net), (n) => edit(key, (o) => { o.net = n; })),
      selectField('Layer', z.layer, layerOptions(), (n) => edit(key, (o) => { o.layer = +n; })),
      numberField('Clearance', z.clearance, (v) => edit(key, (o) => put(o, 'clearance', v)), { unit: 'mm', min: 0, optional: true, placeholder: fmt(r.clearance) }),
      numberField('Priority', z.priority || 0, (v) => edit(key, (o) => put(o, 'priority', Math.round(v) || null)), { min: 0 }),
      selectField('Pads', joined, [['bridges', 'Thermal bridges'], ['solid', 'Solid copper'], ['none', 'Not connected']],
        (v) => thermal(v === 'solid' ? { gap: 0, bridge: 0 } : v === 'none' ? { gap: t.gap || M.THERMAL.gap, bridge: 0 } : M.THERMAL)),
      joined !== 'solid' ? numberField('Gap', t.gap, (v) => thermal({ ...t, gap: v }), { unit: 'mm', min: 0.05 }) : null,
      joined === 'bridges' ? numberField('Bridge', t.bridge, (v) => thermal({ ...t, bridge: v }), { unit: 'mm', min: 0.05 }) : null,
      checkField('Locked', z.locked, (v) => edit(key, (o) => put(o, 'locked', v)), 'keep this shape'),
    ),
    h('div', { class: 'tips' }, RESHAPE),
    h('div', { class: 'muted', style: 'font-size:12px' }, 'Where zones of different nets overlap, the higher priority gets the copper. Copper that reaches no pad of its net is left out.'),
    actions(act('Delete', 'trash', deleteBoardSelection, 'danger')),
  ];
}

const FIELDS = { numberField, selectField };

function cutoutView(key) {
  const { name, size } = describe(key);
  const own = shapeFields(key, FIELDS);
  return [
    h('div', {}, h('h3', {}, name), h('div', { class: 'sub' }, size)),
    h('div', { class: 'fields' }, shapeSize(key, FIELDS)),
    own,
    cutterHint(key, (label, fn) => actions(act(label, 'outline', fn))),
    h('div', { class: 'muted shape-note' }, 'Milled out of the board. Copper keeps the same distance from it as from the board edge.'),
    h('div', { class: 'muted shape-note' }, own.length ? SHAPE_TIPS : 'Drag the edge to move it, the squares to change its size.'),
    actions(act('Delete', 'trash', deleteBoardSelection, 'danger')),
  ];
}

function keepoutView(key, k) {
  const n = M.bottomLayer() + 1;
  const on = (i) => M.keepoutOn(k, i);
  const setLayer = (i, v) => edit(key, (o) => {
    const left = Array.from({ length: n }, (_, j) => j).filter((j) => (j === i ? v : on(j)));
    // Not listed means every layer; an area on no layer at all makes no sense.
    if (left.length === n) delete o.layers; else if (left.length) o.layers = left;
  });
  const no = (label, what) => checkField(label, k[what], (v) => edit(key, (o) => put(o, what, v)), 'not allowed');
  return [
    h('div', {}, h('h3', {}, 'Area to keep free'), h('div', { class: 'sub' }, `${k.outline.length} corners`)),
    h('div', { class: 'fields' }, no('Tracks', 'tracks'), no('Vias', 'vias'), no('Zone copper', 'copper'), no('Components', 'components')),
    h('div', { class: 'section-title', style: 'margin:6px 0 0' }, 'Layers'),
    h('div', { class: 'fields' }, Array.from({ length: n }, (_, i) => checkField(M.layerName(i), on(i), (v) => setLayer(i, v)))),
    h('div', { class: 'tips' }, RESHAPE),
    actions(act('Delete', 'trash', deleteBoardSelection, 'danger')),
  ];
}

function drawingView(key, d) {
  const set = (k) => (v) => edit(key, (o) => put(o, k, v));
  const text = d.t === 'text';
  return [
    h('div', {}, h('h3', {}, text ? 'Text' : 'Line'), h('div', { class: 'sub' }, M.DRAWING_LAYERS.find((l) => l[0] === d.layer)?.[1] || d.layer)),
    h('div', { class: 'fields' },
      text ? textField('Text', d.text, set('text')) : null,
      selectField('Layer', d.layer, M.DRAWING_LAYERS, set('layer')),
      text ? numberField('Height', d.size, set('size'), { unit: 'mm', min: 0.2 }) : null,
      numberField(text ? 'Stroke' : 'Width', d.width, set('width'), { unit: 'mm', min: 0.01, optional: true, placeholder: fmt(M.drawingWidth({ ...d, width: undefined })) }),
      text ? numberField('X', d.x, (v) => edit(key, (o) => { o.x = v; }), { unit: 'mm' }) : null,
      text ? numberField('Y', d.y, (v) => edit(key, (o) => { o.y = v; }), { unit: 'mm' }) : null,
      d.t === 'line' ? checkField('Closed', d.closed, set('closed')) : null,
      d.t === 'line' && d.closed ? checkField('Filled', d.fill === 'solid', (v) => edit(key, (o) => put(o, 'fill', v ? 'solid' : null))) : null,
    ),
    d.t === 'line' ? h('div', { class: 'tips' }, RESHAPE) : null,
    actions(act('Delete', 'trash', deleteBoardSelection, 'danger')),
  ];
}

function sizeFields(b) {
  const pts = b.outline || [];
  const rect = rectOf(pts) || (pts.length ? null : { w: 0, h: 0 });
  const all = rect || boxOfOutline(b);
  return [
    numberField('Width', all.w, (v) => setRectOutline(v, all.h || v), { unit: 'mm', min: 1 }),
    numberField('Height', all.h, (v) => setRectOutline(all.w || v, v), { unit: 'mm', min: 1 }),
    rect ? null : h('div', { class: 'muted shape-note' }, 'The outline is not a rectangle: entering a size replaces it by one.'),
  ];
}

function boxOfOutline(b) {
  const pts = outlineOf(b), xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1]);
  return { w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) };
}

function outlineView(b) {
  const { name, size } = describe('outline');
  return [
    h('div', {}, h('h3', {}, name), h('div', { class: 'sub' }, size)),
    h('div', { class: 'fields' }, sizeFields(b)),
    shapeFields('outline', FIELDS),
    h('div', { class: 'muted shape-note' }, SHAPE_TIPS),
    h('div', { class: 'muted shape-note' }, 'The outline tool draws a new shape.'),
  ];
}

/** The ways to change the shape of the board, where they are seen without knowing the tools. */
function shapeView(b) {
  if ((b.outline || []).length < 3) return [h('div', { class: 'section-title', style: 'margin:8px 0 0' }, 'Shape'), actions(act('Draw the outline', 'outline', () => setBoardTool('outline')))];
  const cut = (label, shape, iconName) => act(label, iconName, () => setBoardTool('cutout', { shape }));
  return [
    h('div', { class: 'section-title', style: 'margin:8px 0 0' }, 'Corners and holes'),
    actions(
      act('Round or cut corners', 'outline', () => selectBoard(['outline'])),
      act('Mounting hole', 'hole', () => openFreeChooser()),
      cut('Round hole', 'round', 'M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14z'),
      cut('Slot', 'slot', 'M8 8h8a4 4 0 0 1 0 8H8a4 4 0 0 1 0-8z'),
      cut('Rectangle', 'rect', 'M5 7h14v10H5z'),
      cut('Other cut-out', 'free', 'M5 6l9-1 5 7-6 7-8-3z'),
    ),
    h('div', { class: 'muted shape-note' }, 'A mounting hole is drilled and made for a screw. The others are milled, in any size.'),
  ];
}

function multiView(items) {
  const count = (kind) => items.filter((s) => s.kind === kind).length;
  const bits = [['component', 'component'], ['track', 'track'], ['via', 'via'], ['zone', 'zone'], ['cutout', 'cut-out'], ['keepout', 'area to keep free', 'areas to keep free'], ['drawing', 'text or line', 'texts and lines']]
    .map(([k, name, many = name + 's']) => (count(k) ? `${count(k)} ${count(k) === 1 ? name : many}` : null)).filter(Boolean);
  const tracks = items.filter((s) => s.kind === 'track');
  const out = [
    h('div', {}, h('h3', {}, `${items.length} selected`), h('div', { class: 'sub' }, bits.join(', '))),
    actions(
      count('component') ? act('Rotate', 'rotate', () => rotateBoardSelection(90)) : null,
      count('component') ? act('Flip side', 'flip', flipBoardSelection) : null,
      act('Lock / unlock', 'lock', lockBoardSelection),
      items.some((s) => (s.kind === 'component' ? s.item.free : s.kind !== 'outline')) ? act('Delete', 'trash', deleteBoardSelection, 'danger') : null,
    ),
  ];
  if (tracks.length) {
    const same = tracks.every((s) => s.item.width === tracks[0].item.width);
    out.push(h('div', { class: 'fields' }, numberField('Track width', same ? tracks[0].item.width : null,
      (v) => mutate(() => { for (const s of tracks) { const hit = findBoard(s.key); if (hit) { hit.item.width = v; delete hit.item.auto; } } }), { unit: 'mm', min: 0.01, placeholder: 'mixed' }), cornerField(tracks.map((s) => s.item))));
  }
  return out;
}

function ruleField(label, key, title) {
  const r = M.rules();
  const usual = M.USUAL_RULES[key];
  const f = numberField(label, r[key], (v) => mutate((p) => put(p.board.rules ||= {}, key, v)), { unit: 'mm', min: 0, optional: usual != null, placeholder: usual });
  f.title = title;
  return f;
}

function classesView(b) {
  const classes = b.rules?.classes || {};
  const setClass = (name, fn) => mutate((p) => {
    const cls = ((p.board.rules ||= {}).classes ||= {});
    fn(cls, cls[name]);
  });
  const rows = Object.entries(classes).map(([name, c]) => h('div', { class: 'netclass' },
    h('div', { class: 'inline' },
      h('input', { value: name, spellcheck: false, title: 'Name of the class', onchange: (e) => {
        const to = e.target.value.trim();
        if (to && to !== name && !classes[to]) setClass(name, (cls) => { cls[to] = cls[name]; delete cls[name]; });
      }, onkeydown: (e) => e.stopPropagation() }),
      h('button', { class: 'icon small', title: 'Remove this class', onclick: () => setClass(name, (cls) => { delete cls[name]; }) }, icon('trash'))),
    h('div', { class: 'field' }, h('label', {}, 'Nets'), h('input', {
      value: (c.nets || []).join(', '), placeholder: 'e.g. +5V, VBUS, PWR_*', spellcheck: false, title: 'Net names, separated by commas; * stands for any text',
      onchange: (e) => setClass(name, (_, x) => { x.nets = e.target.value.split(',').map((s) => s.trim()).filter(Boolean); }),
      onkeydown: (e) => e.stopPropagation(),
    })),
    numberField('Track width', c.trackWidth, (v) => setClass(name, (_, x) => { x.trackWidth = v; }), { unit: 'mm', min: 0.01, placeholder: 'default' }),
    numberField('Clearance', c.clearance, (v) => setClass(name, (_, x) => { x.clearance = v; }), { unit: 'mm', min: 0, placeholder: 'default' }),
    teardropFields(c.teardrops, (v) => setClass(name, (_, x) => put(x, 'teardrops', v)), FIELDS, true),
  ));
  return [
    h('div', { class: 'section-title', style: 'margin:8px 0 0' }, 'Net classes',
      h('button', { class: 'icon small', title: 'Add a net class, e.g. wider tracks for power', onclick: () => {
        let n = 1;
        while (classes['Class ' + n]) n++;
        const name = classes.Power ? 'Class ' + n : 'Power';
        setClass(name, (cls) => { cls[name] = { nets: [], trackWidth: 0.5 }; });
      } }, icon('plus'))),
    rows.length ? rows : h('div', { class: 'muted', style: 'font-size:12px' }, 'Give some nets their own track width and clearance, for instance wider tracks for power.'),
  ];
}

function boardView(b) {
  const rats = pcb().report?.ratsnest;
  const placedInside = b.components.length;
  return [
    h('div', {}, h('h3', {}, 'Board'), h('div', { class: 'sub' },
      `${placedInside} ${placedInside === 1 ? 'component' : 'components'} · ${b.tracks.length} ${b.tracks.length === 1 ? 'track' : 'tracks'} · ${b.vias.length} ${b.vias.length === 1 ? 'via' : 'vias'}`
      + (rats ? ` · ${rats.unrouted} to route` : ''))),
    h('div', { class: 'fields' },
      sizeFields(b),
      selectField('Copper layers', M.bottomLayer(b) + 1, [[2, '2 layers'], [4, '4 layers'], [6, '6 layers']], (v) => setLayerCount(+v)),
      numberField('Thickness', b.stackup?.thickness ?? 1.6, (v) => mutate((p) => { (p.board.stackup ||= { copper: [] }).thickness = v; }), { unit: 'mm', min: 0.1 }),
    ),
    shapeView(b),
    h('div', { class: 'section-title', style: 'margin:8px 0 0' }, 'Design rules'),
    h('div', { class: 'fields' },
      ruleField('Clearance', 'clearance', 'Smallest gap between copper of different nets'),
      ruleField('Track width', 'trackWidth', 'Width of new tracks'),
      ruleField('Min. track', 'minTrackWidth', 'Narrowest track the manufacturer can make'),
      ruleField('Via diameter', 'viaDiameter', 'Outer diameter of new vias'),
      ruleField('Via drill', 'viaDrill', 'Hole of new vias'),
      ruleField('Min. drill', 'minDrill', 'Smallest hole the manufacturer can drill'),
      ruleField('Annular ring', 'minAnnularRing', 'Smallest copper ring around a hole'),
      ruleField('To board edge', 'edgeClearance', 'Smallest distance between copper and the board edge'),
      ruleField('Between holes', 'holeClearance', 'Smallest distance between two holes, and between an unplated hole and copper'),
      ruleField('Milling tool', 'cutter', 'Diameter of the tool that mills slots and cut-outs; their inner corners get half of it as radius'),
      ruleField('Silk to pads', 'silkClearance', 'Smallest distance between silkscreen and pads; 0 only finds ink on a pad'),
      ruleField('Between parts', 'componentClearance', 'Smallest distance between component courtyards'),
      teardropFields(b.rules?.teardrops, (v) => mutate((p) => put(p.board.rules ||= { ...M.DEFAULT_RULES }, 'teardrops', v)), FIELDS),
    ),
    classesView(b),
    h('hr'),
    h('div', { class: 'tips' },
      h('div', {}, 'Route a track', h('kbd', {}, 'W')),
      h('div', {}, 'Via while routing', h('kbd', {}, 'V')),
      h('div', {}, 'Rotate / flip side', h('span', {}, h('kbd', {}, 'R'), ' ', h('kbd', {}, 'X'))),
      h('div', {}, 'Lock in place', h('kbd', {}, 'L')),
      h('div', {}, 'Layer', h('span', {}, h('kbd', {}, '1'), ' ', h('kbd', {}, '2'), ' …')),
    ),
  ];
}

/** Content of the inspector in board mode. */
export function boardInspector() {
  const b = M.board();
  if (!b) {
    return [h('div', {}, h('h3', {}, 'Board'), h('div', { class: 'sub' }, 'The board is made from the schematic: every part with a footprint becomes a component, every net a set of connections to route.'))];
  }
  const items = [...pcb().selection].map((key) => ({ key, ...(findBoard(key) || {}) })).filter((s) => s.item);
  if (!items.length) return boardView(b);
  if (items.length > 1) return multiView(items);
  const { key, kind, item } = items[0];
  return kind === 'component' ? componentView(key, item) : kind === 'track' ? trackView(key, item) : kind === 'via' ? viaView(key, item)
    : kind === 'zone' ? zoneView(key, item) : kind === 'cutout' ? cutoutView(key) : kind === 'keepout' ? keepoutView(key, item)
      : kind === 'drawing' ? drawingView(key, item) : outlineView(b);
}

// ---- footprint chooser -----------------------------------------------------------------------------

/** `free`: for a component that is only on the board; then `ref` is the one to change, or null for a new one. */
const chooser = { free: false, ref: null, query: '', category: 'Suggested', pick: null, all: true };

/** How the pads of a footprint and the pins of a component disagree. */
function pinFindings(fp, ref) {
  try {
    return call('footprint.check', { footprint: { ...fp, id: fp.id || '', name: fp.name || '' }, pins: pinNumbers(ref) }).filter((i) => i.code === 'pin-without-pad' || i.code === 'pad-without-pin');
  } catch (err) {
    console.error(err);
    return [];
  }
}

/** What the category of a library of KiCad begins with. */
const KICAD = 'kicad:';

function chooserEntries() {
  const entries = new Map();
  for (const e of catalog()) entries.set(e.id || e.name, { id: e.id || e.name, name: e.name || e.id, description: e.description || '', category: e.category || 'Standard', pads: e.pads });
  const add = (fp, category) => {
    if (fp?.id && !entries.has(fp.id)) entries.set(fp.id, { id: fp.id, name: short(fp.name || fp.id), description: fp.description || '', category, pads: new Set((fp.pads || []).map((p) => p.number).filter(Boolean)).size });
  };
  const inLibrary = (fp) => (fp.id.startsWith('user:') ? 'My footprints' : lib.footprintLibrary(fp.id) || 'Imported parts');
  for (const fp of Object.values(state.project.footprints || {})) if (fp?.id) add(fp, lib.ownFootprint(fp.id) ? inLibrary(fp) : 'In this project');
  for (const fp of lib.allFootprints()) add(fp, inLibrary(fp));
  for (const f of kicad.contents().footprints) if (!entries.has(f.id)) entries.set(f.id, { id: f.id, name: f.name, description: f.description, category: KICAD + f.library, pads: f.pads, hay: f.hay, kicad: true });
  return [...entries.values()];
}

export function openFootprintChooser(ref) {
  const sc = M.schematicComponent(ref);
  if (!sc) return toast('This component is not in the schematic any more.');
  chooser.free = false;
  chooser.ref = ref;
  chooser.query = '';
  chooser.pick = sc.footprint || null;
  chooser.suggested = suggestions(ref);
  chooser.category = chooser.suggested.length ? 'Suggested' : 'All';
  if (!chooser.pick && chooser.suggested.length) chooser.pick = chooser.suggested[0];
  chooser.all = true;
  drawChooser();
  openDialog('footprints');
  $('footprints').querySelector('input')?.focus();
  withKicad();
}

/** Choose a footprint without a part in the schematic: a mounting hole, a logo. For `ref`, or to put down. */
export function openFreeChooser(ref = null) {
  Object.assign(chooser, { free: true, ref, query: '', category: 'Mounting holes', suggested: [], pick: M.board().components.find((c) => c.ref === ref)?.footprint || 'MountingHole:MountingHole_3.2mm_M3' });
  drawChooser();
  openDialog('footprints');
  $('footprints').querySelector('input')?.focus();
  withKicad();
}

/** Take footprints out of the library, after asking: one, or those of the library `library`. */
async function removeFootprints(ids, library = '') {
  const names = [...new Set(ids.flatMap((id) => lib.usersOfFootprint(id)))];
  const what = library ? `the footprint library ${library} with ${ids.length === 1 ? 'its one footprint' : `its ${ids.length} footprints`}` : short(lib.ownFootprint(ids[0]).name || ids[0]);
  const users = names.length ? ` ${names.slice(0, 3).join(', ')}${names.length > 3 ? ` and ${names.length - 3} more` : ''} in your library ${names.length === 1 ? 'uses' : 'use'} ${ids.length === 1 ? 'it' : 'them'} and will have no footprint on a new board.` : '';
  if (!await confirm(`Delete ${what} from your library? This cannot be undone. Boards that use ${ids.length === 1 ? 'it' : 'them'} keep ${ids.length === 1 ? 'it' : 'them'}.${users}`)) return;
  try {
    await lib.removeFootprints(ids);
    toast(library ? `The footprint library ${library} is deleted.` : 'The footprint is no longer in your library.');
  } catch (err) {
    fail(err);
  }
  if (!footprintByName(chooser.pick)) chooser.pick = null;
  if (chooser.category === library || !chooserEntries().some((e) => e.category === chooser.category)) chooser.category = 'All';
  drawChooser();
}

/** Read the footprint in view from KiCad's libraries. */
async function fetchPick(name) {
  if (chooser.fetching === name) return;
  chooser.fetching = name;
  let fp = null;
  try { fp = await lib.fetchFootprint(name); } catch (err) { fail(err); }
  chooser.fetching = null;
  if (!fp) chooser.failed = name;
  if ($('footprints').open && chooser.pick === name) drawChooser();
}

/** KiCad's footprints come into the list once they have been read. */
function withKicad() {
  if (kicad.isReady()) return;
  kicad.load().then(() => { if ($('footprints').open) { const { selectionStart: at } = document.activeElement || {}; drawChooser(); const f = $('footprints').querySelector('input'); f?.focus(); if (at != null) f?.setSelectionRange?.(at, at); } }).catch(fail);
}

function drawChooser() {
  const dlg = $('footprints');
  const { ref, free } = chooser;
  const sc = free ? null : M.schematicComponent(ref);
  const pins = free ? 0 : pinCount(ref);
  const entries = chooserEntries();
  const byId = new Map(entries.map((e) => [e.id, e]));
  const categories = ['All', ...new Set(entries.map((e) => e.category))];
  if (chooser.suggested.length) categories.unshift('Suggested');
  const q = chooser.query.trim().toLowerCase();
  let shown;
  if (q) {
    const words = q.split(/\s+/);
    shown = entries.filter((e) => { const hay = e.hay || (e.name + ' ' + e.description + ' ' + e.id).toLowerCase(); return words.every((w) => hay.includes(w)); });
  } else if (chooser.category === 'Suggested') {
    shown = chooser.suggested.map((id) => byId.get(id) || { id, name: short(id), description: '', category: 'Suggested', pads: pins });
  } else {
    shown = chooser.category === 'All' ? entries : entries.filter((e) => e.category === chooser.category);
  }
  // Packages with the right number of pads first.
  if (free) shown = [...shown].sort((a, b) => !!a.kicad - !!b.kicad || byName(a.name, b.name));
  else if (q || chooser.category !== 'Suggested') shown = [...shown].sort((a, b) => (a.pads === pins ? 0 : 1) - (b.pads === pins ? 0 : 1) || !!a.kicad - !!b.kicad || byName(a.name, b.name));
  const more = shown.length > 300;
  shown = shown.slice(0, 300);

  const pick = chooser.pick;
  const fp = pick ? footprintByName(pick) : null;
  const coming = !!pick && !fp && !!byId.get(pick)?.kicad && chooser.failed !== pick;
  if (coming) void fetchPick(pick);
  const others = free ? [] : alike(ref);
  const canvas = h('canvas', { class: 'preview' });
  const mismatch = fp && !free ? pinFindings(fp, ref) : [];
  const search = h('input', {
    value: chooser.query, placeholder: 'Search footprints: 0603, SOIC-8, TO-220, 2.54 header…', spellcheck: false,
    oninput: (e) => { chooser.query = e.target.value; drawChooser(); $('footprints').querySelector('input').focus(); },
    onkeydown: (e) => { if (e.key === 'Enter' && chooser.pick) use(); },
  });
  function use() {
    if (!chooser.pick || !fp) return;
    dlg.close();
    if (!free) assignFootprint(chooser.all && others.length ? [ref, ...others] : [ref], chooser.pick);
    else if (ref) changeFreeFootprint(ref, chooser.pick);
    else setBoardTool('footprint', { footprint: chooser.pick, side: pcb().layer === M.bottomLayer() ? 'bottom' : 'top' });
  }
  const draw = (footprint) => openFootprintEditor({
    footprint, pins: free ? [] : pinNumbers(ref), name: short(sc?.value || '').replace(/[^\w.+-]+/g, '_'),
    onSave: (made) => { chooser.pick = made.id; chooser.category = 'My footprints'; chooser.query = ''; drawChooser(); },
  });
  dlg.replaceChildren(
    h('div', { class: 'dialog-head' }, h('span', { dataset: { icon: 'search' }, class: 'muted' }, icon('search')), search, h('button', { class: 'outline', onclick: () => dlg.close() }, 'Close'), helpButton('dialog/footprints')),
    h('div', { class: 'picker-body' },
      h('div', {}, categories.flatMap((c, i) => [c.startsWith(KICAD) && !categories[i - 1]?.startsWith(KICAD) ? h('div', { class: 'cat-head' }, 'KiCad’s libraries') : null, h('div', {
        class: 'row' + (!q && chooser.category === c ? ' active' : ''),
        onclick: () => { chooser.category = c; chooser.query = ''; drawChooser(); },
      }, h('span', { class: 'name', title: c.startsWith(KICAD) ? `${c.slice(KICAD.length)}, of KiCad` : c }, c.startsWith(KICAD) ? c.slice(KICAD.length) : c))].filter(Boolean))),
      h('div', {}, shown.length ? shown.map((e) => h('div', {
        class: 'result' + (e.id === pick ? ' active' : ''),
        onclick: () => { chooser.pick = e.id; drawChooser(); },
        ondblclick: use,
      }, h('span', { class: 'title' }, e.name), h('span', { class: 'meta' }, e.pads ? `${e.pads} pads` : ''), h('span', { class: 'desc' }, e.description || e.category.replace(KICAD, ''))))
        : h('div', { class: 'empty' }, q ? 'No footprint matches. Parts from LCSC bring their own footprint; or draw your own with the button below.' : 'Nothing here yet.'),
      more ? h('div', { class: 'empty' }, 'More than 300 matches: type a few more letters.') : null),
      h('div', { class: 'detail' },
        h('div', {}, h('h3', {}, free ? (ref ? `Footprint for ${ref}` : 'Mounting hole or logo') : `Footprint for ${ref}`),
          h('p', {}, free ? 'It is only on the board. Updating from the schematic leaves it alone.' : [sc?.value, `${pins} ${pins === 1 ? 'pin' : 'pins'}`].filter(Boolean).join(' · '))),
        canvas,
        pick ? h('div', {}, h('h3', {}, short(pick)), h('p', {}, fp ? (fp.description || byId.get(pick)?.description || '') : coming ? 'Reading it from KiCad’s library…' : 'This footprint could not be found.')) : h('p', {}, 'Pick a footprint from the list.'),
        mismatch.map((i) => h('p', { style: 'color:var(--warn)' }, i.message)),
        others.length ? h('label', { class: 'inline', style: 'display:flex;gap:6px;align-items:center;font-size:12px' },
          h('input', { type: 'checkbox', checked: chooser.all, onchange: (e) => { chooser.all = e.target.checked; } }),
          `Also use it for ${others.length} other ${others.length === 1 ? 'part' : 'parts'} of the same kind without a footprint`) : null,
      ),
    ),
    h('div', { class: 'dialog-foot' },
      h('button', { class: 'outline', onclick: () => draw(null) }, 'New footprint…'),
      h('button', { class: 'outline', disabled: !fp, onclick: () => draw(fp) }, pick?.startsWith('user:') ? 'Edit…' : 'Edit a copy…'),
      pick && lib.ownFootprint(pick) ? h('button', { class: 'outline', title: 'Take this footprint out of your library', onclick: () => removeFootprints([pick]) }, 'Delete…') : null,
      !q && lib.allFootprints().some((f) => lib.footprintLibrary(f.id) === chooser.category)
        ? h('button', { class: 'outline', title: `Delete the library ${chooser.category}`, onclick: () => removeFootprints(lib.allFootprints().filter((f) => lib.footprintLibrary(f.id) === chooser.category).map((f) => f.id), chooser.category) }, 'Delete library…') : null,
      h('span', { class: 'muted' }, free ? 'Draw a logo of your own with New footprint: lines and areas on the silkscreen.' : 'Check the datasheet of your part before ordering boards.'),
      h('span', { class: 'spacer' }),
      h('button', { class: 'primary', disabled: !fp, onclick: use }, free && !ref ? 'Place it' : 'Use this footprint')),
  );
  nextFrame(() => renderFootprintPreview(canvas, fp));
}

// ---- set-up ----------------------------------------------------------------------------------------

export function initBoardPanels() {
  register({
    id: 'board-panels',
    panels: [
      { id: 'layer-list', side: 'left', mode: 'board', title: 'Layers', on: ['drc', 'layers'], draw: drawLayers },
      {
        id: 'component-list', side: 'left', mode: 'board', title: 'Components', grow: true, className: 'list',
        head: () => h('span', { id: 'component-count', class: 'count' }), on: ['drc', 'layers', 'selection', 'analysis'], draw: drawComponents,
      },
      { id: 'board-net-list', side: 'left', mode: 'board', title: 'Nets', grow: true, className: 'list', on: ['drc', 'layers', 'highlight', 'analysis'], draw: drawBoardNets },
      { id: 'drc', side: 'bottom', mode: 'board', title: 'Check', on: ['drc'], status, draw: drawBoardIssues },
    ],
    dialogs: [{ id: 'footprints' }],
  });
  for (const evt of ['mode', 'drc', 'project']) on(evt, drawBanner);
}

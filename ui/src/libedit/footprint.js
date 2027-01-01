// The footprint editor: pads of any shape, holes, drawings on the silkscreen, fabrication and
// courtyard layers, a wizard for standard arrangements, and a running check.

import { h, icon, toast, fail, showMenu } from '../ui.js';
import { call } from '../core.js';
import * as platform from '../platform.js';
import * as lib from '../library.js';
import { state, mutate } from '../store.js';
import { colors, padPath, drawPadShape, drawHole, drawGraphics, drawPaste, strokeGraphic } from '../board/render.js';
import { FONT } from '../render.js';
import { lineWidth, tidy, fitPolygons } from '../board/pads.js';
import * as S from './shapes.js';
import { createFrame, findings, keysOf, slug } from './frame.js';
import { register } from '../shell.js';
import { num, text, pick, check, common, MIXED, section, buttons, button, fmt } from './fields.js';

const LAYERS = [['silk', 'Silkscreen'], ['fab', 'Part outline'], ['courtyard', 'Courtyard'], ['edge', 'Board cut-out']];
const layerColor = (l) => ({ silk: colors['silk-top'], fab: colors.fab, courtyard: colors.courtyard, edge: colors.edge }[l] || colors.fab);
const clone = (o) => JSON.parse(JSON.stringify(o));

let frame = null;
let ctxt = { pins: null, onSave: null, wizard: null };
const tool = { layer: 'silk', showPaste: false };
/** Settings of the last pad: new ones look like it. */
let lastPad = null;

// ---- what is on the surface: pads `p0`…, drawings `g0`… -------------------------------------------------

const isPad = (key) => key[0] === 'p';
const at = (key) => +key.slice(1);
const byNumber = (doc) => doc.pads.map((p) => p.number);

const adapter = {
  emptyBox: [-4, -3, 4, 3],
  fitZoom: 160,
  keys: (d) => [...(d.graphics || []).map((_, i) => 'g' + i), ...(d.pads || []).map((_, i) => 'p' + i)],
  item: (d, key) => (isPad(key) ? d.pads?.[at(key)] : d.graphics?.[at(key)]),
  box: (it, key) => (isPad(key) ? S.padBox(it) : S.graphicBox(it)),
  hit: (it, key, x, y, slack) => (isPad(key) ? S.hitPad(it, x, y) : S.hitGraphic(it, x, y, slack)),
  anchor: (it, key) => (isPad(key) ? [it.x, it.y] : it.t === 'line' ? it.pts[0] : it.t === 'rect' ? [it.x, it.y] : [it.cx ?? it.x, it.cy ?? it.y]),
  move(it, key, dx, dy) { if (isPad(key)) { it.x = tidy(it.x + dx); it.y = tidy(it.y + dy); } else S.moveGraphic(it, dx, dy); },
  rotate: (it, key, cx, cy) => (isPad(key) ? S.rotatePad(it, cx, cy) : S.rotateGraphic(it, cx, cy)),
  mirror: (it, key, cx) => (isPad(key) ? S.mirrorPad(it, cx) : S.mirrorGraphic(it, cx)),
  handles: (it, key) => (isPad(key) ? S.padHandles(it) : S.graphicHandles(it)),
  dragHandle: (it, key, id, x, y) => (isPad(key) ? S.dragPadHandle(it, id, x, y) : S.dragGraphicHandle(it, id, x, y)),
  remove(d, keys) {
    const gone = new Set(keys);
    d.pads = d.pads.filter((_, i) => !gone.has('p' + i));
    d.graphics = d.graphics.filter((_, i) => !gone.has('g' + i));
  },
  copy(d, key) {
    if (!isPad(key)) return 'g' + (d.graphics.push(clone(d.graphics[at(key)])) - 1);
    const p = clone(d.pads[at(key)]);
    if (p.number) p.number = S.freeNumber(byNumber(d));
    return 'p' + (d.pads.push(p) - 1);
  },
  turnGhost() { const p = padTemplate(); lastPad = { ...p, w: p.h, h: p.w }; },
  place(d, t, x, y) {
    const pad = t === 'hole' ? holeTemplate() : { ...padTemplate(), number: S.freeNumber(byNumber(d)) };
    return 'p' + (d.pads.push({ ...clone(pad), x, y }) - 1);
  },
  shape(d, t, g) {
    if (t === 'polygon') return 'p' + (d.pads.push(S.polygonPad(S.freeNumber(byNumber(d)), g.pts)) - 1);
    return 'g' + (d.graphics.push({ layer: tool.layer, ...g }) - 1);
  },
  colors: () => ({ bg: colors.bg, grid: colors.grid, select: colors.select, axis: colors.grid }),
  stroke: (ctx, g) => strokeGraphic(ctx, { ...g, fill: null }),

  draw(ctx, surface, px) {
    const d = surface.doc;
    drawGraphics(ctx, d, 'courtyard', colors.courtyard, px);
    drawGraphics(ctx, d, 'fab', colors.fab, px);
    const pads = [...d.pads].sort((a, b) => (b.side === 'bottom') - (a.side === 'bottom'));
    for (const p of pads) {
      if (p.kind !== 'npth') drawPadShape(ctx, p, p.kind === 'through' ? colors.pad : p.side === 'bottom' ? colors.bottom : colors.top);
      if (tool.showPaste && (p.kind || 'smd') === 'smd') drawPaste(ctx, p, 'rgba(225, 228, 235, 0.75)');
      drawHole(ctx, p);
      if (p.kind === 'npth') outline(ctx, p, colors.via, px);
    }
    drawGraphics(ctx, d, 'edge', colors.edge, px);
    drawGraphics(ctx, d, 'silk', colors['silk-top'], px);
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    for (const p of d.pads) {
      if (!p.number || p.kind === 'npth') continue;
      const e = S.padBox(p);
      const free = p.shape === 'polygon' ? Math.min(p.w, p.h) * 0.5 : Math.min(e[2] - e[0], e[3] - e[1]);
      const size = Math.min(free * 0.62, ((e[2] - e[0]) * 1.35) / p.number.length, 1);
      if (size / px < 6) continue;
      ctx.font = `600 ${size}px ${FONT}`;
      ctx.lineWidth = size * 0.22;
      ctx.strokeStyle = 'rgba(0, 0, 0, 0.55)';
      ctx.lineJoin = 'round';
      ctx.strokeText(p.number, p.x, p.y);
      ctx.fillStyle = '#fff';
      ctx.fillText(p.number, p.x, p.y);
    }
  },
  drawSelected(ctx, it, key, px) {
    if (isPad(key)) return outline(ctx, it, colors.select, 2 * px);
    ctx.strokeStyle = colors.select;
    ctx.lineWidth = Math.max(lineWidth(it), 2 * px);
    strokeGraphic(ctx, it);
  },
  drawGhost(ctx, surface, x, y) {
    const p = { ...(surface.tool === 'hole' ? holeTemplate() : padTemplate()), x, y };
    if (p.kind !== 'npth') drawPadShape(ctx, p, p.kind === 'through' ? colors.pad : colors.top);
    else drawPadShape(ctx, p, colors.via);
    drawHole(ctx, p);
  },
};

function outline(ctx, p, color, width) {
  ctx.save();
  ctx.translate(p.x, p.y);
  ctx.rotate(((p.rot || 0) * Math.PI) / 180);
  padPath(ctx, p);
  ctx.strokeStyle = color;
  ctx.lineWidth = width;
  ctx.stroke();
  ctx.restore();
}

function padTemplate() {
  const p = lastPad || { shape: 'roundrect', kind: 'smd', w: 1.5, h: 0.6, rot: 0, radius: 0.25 };
  const { shape, kind, w, h: height, rot, drill, slot, radius, side, paste, maskMargin } = p;
  return JSON.parse(JSON.stringify({ shape, kind, w, h: height, rot, drill, slot, radius, side, paste, maskMargin }));
}
const holeTemplate = () => ({ number: '', shape: 'round', kind: 'npth', w: 3.2, h: 3.2, rot: 0, drill: 3.2 });

// ---- right panel ---------------------------------------------------------------------------------------------

/** Change every selected item. */
const change = (fn) => frame.surface.edit(() => { for (const s of frame.surface.selected) fn(s.item, s.key); });

function padFields(pads) {
  const get = (f) => common(pads, f);
  const kind = get((p) => p.kind || 'smd'), shape = get((p) => p.shape || 'rect');
  const polygon = pads.some((p) => p.shape === 'polygon');
  const drilled = pads.every((p) => p.kind === 'through' || p.kind === 'npth');
  const one = pads.length === 1;
  const paste = get((p) => { const c = p.paste?.coverage ?? 1; return c <= 0 ? 'none' : !p.paste || p.shape === 'polygon' ? 'full' : 'windows'; });
  const out = [section(one ? (pads[0].number ? `Pad ${pads[0].number}` : pads[0].kind === 'npth' ? 'Hole' : 'Pad') : `${pads.length} pads`,
    kind === 'npth' ? null : text('Number', get((p) => p.number), (v) => change((p) => { p.number = v; }), { title: 'The pin number of the symbol this pad belongs to' }),
    pick('Type', kind, [['smd', 'Surface mount'], ['through', 'Plated hole'], ['npth', 'Hole without copper']], (v) => change((p) => {
      p.kind = v;
      if (v === 'smd') { delete p.drill; delete p.slot; }
      else { p.drill ??= tidy(Math.min(p.w, p.h) * (v === 'npth' ? 1 : 0.6)); delete p.paste; if (v === 'npth') { p.number = ''; p.shape = 'round'; delete p.polygons; p.w = p.h = p.drill; } }
    })),
    kind === 'npth' ? null : pick('Shape', shape, [['rect', 'Rectangle'], ['roundrect', 'Rounded'], ['oval', 'Oval'], ['round', 'Round'], ['polygon', 'Free form']], (v) => change((p) => {
      if (v === 'polygon' && p.shape !== 'polygon') p.polygons = [[[-p.w / 2, -p.h / 2], [p.w / 2, -p.h / 2], [p.w / 2, p.h / 2], [-p.w / 2, p.h / 2]].map((q) => q.map(tidy))];
      if (v !== 'polygon') delete p.polygons;
      // Paste in windows is for pads with a width and a height.
      else if (p.paste?.coverage > 0) delete p.paste;
      if (v === 'round') p.w = p.h = Math.min(p.w, p.h);
      if (v === 'roundrect') p.radius ??= 0.25; else delete p.radius;
      p.shape = v;
    }), 'Free form: drag the corners; drag the middle of an edge to add one'),
    num('X', get((p) => p.x), (v) => change((p) => { p.x = v; })),
    num('Y', get((p) => p.y), (v) => change((p) => { p.y = v; }), { title: 'Down is positive' }),
    kind === 'npth' ? null : polygon ? h('p', {}, one ? `${fmt(pads[0].w)} × ${fmt(pads[0].h)} mm. Drag the corners to change the shape.` : 'Free-form pads are changed one at a time.')
      : shape === 'round' ? num('Diameter', get((p) => p.w), (v) => change((p) => { p.w = p.h = v; }), { min: 0.01 })
        : [num('Width', get((p) => p.w), (v) => change((p) => { p.w = v; }), { min: 0.01 }), num('Height', get((p) => p.h), (v) => change((p) => { p.h = v; }), { min: 0.01 })],
    shape === 'roundrect' ? num('Corners', get((p) => tidy((p.radius ?? 0.25) * 100)), (v) => change((p) => { p.radius = tidy(Math.min(50, v) / 100); }), { unit: '%', min: 0, title: 'Corner radius as a part of the shorter side, up to 50 %' }) : null,
    shape === 'round' || kind === 'npth' ? null : num('Rotation', get((p) => p.rot || 0), (v) => change((p) => { p.rot = ((v % 360) + 360) % 360; }), { unit: '°' }),
    drilled ? num('Hole', get((p) => p.drill), (v) => change((p) => { p.drill = v; if (p.kind === 'npth') p.w = p.h = v; }), { min: 0.05 }) : null,
    kind === 'through' ? num('Slot length', get((p) => p.slot), (v) => change((p) => { if (v == null) delete p.slot; else p.slot = v; }), { min: 0.05, optional: true, placeholder: 'round hole', title: 'For a slotted hole: its length along the longer side of the pad' }) : null,
    kind === 'smd' ? pick('Side', get((p) => p.side || 'top'), [['top', 'Part side'], ['bottom', 'Other side']], (v) => change((p) => { if (v === 'bottom') p.side = v; else delete p.side; }), 'Pads on the other side, such as an edge connector has') : null)];
  if (kind === 'smd') {
    const setPaste = (key) => (v) => change((p) => { if (p.paste) p.paste[key] = v; });
    out.push(section('Solder paste and mask',
      pick('Paste', paste, [['full', 'Whole pad'], ...(polygon ? [] : [['windows', 'Windows']]), ['none', 'None']], (v) => {
        if (v !== 'full') { tool.showPaste = true; frame.drawTools(); }
        change((p) => {
          if (v === 'full') delete p.paste;
          else if (v === 'none') p.paste = { coverage: 0, cols: 1, rows: 1 };
          else p.paste = { coverage: 0.65, cols: Math.max(1, Math.ceil(p.w / 1.5)), rows: Math.max(1, Math.ceil(p.h / 1.5)) };
        });
      }, 'Large pads under a chip get paste in windows, so the part does not float'),
      paste === 'windows' ? [
        num('Coverage', get((p) => tidy(p.paste.coverage * 100)), (v) => setPaste('coverage')(tidy(Math.min(100, v) / 100)), { unit: '%', min: 1 }),
        num('Columns', get((p) => p.paste.cols), (v) => setPaste('cols')(Math.max(1, Math.round(v))), { unit: '', min: 1 }),
        num('Rows', get((p) => p.paste.rows), (v) => setPaste('rows')(Math.max(1, Math.round(v))), { unit: '', min: 1 }),
      ] : null,
      num('Mask margin', get((p) => p.maskMargin), (v) => change((p) => { if (v == null) delete p.maskMargin; else p.maskMargin = v; }), { optional: true, placeholder: 'standard', title: 'How far the opening in the solder mask reaches beyond the copper' })));
  } else if (kind !== 'npth') {
    out.push(section('Solder mask', num('Mask margin', get((p) => p.maskMargin), (v) => change((p) => { if (v == null) delete p.maskMargin; else p.maskMargin = v; }), { optional: true, placeholder: 'standard' })));
  }
  return out;
}

function graphicFields(items) {
  const get = (f) => common(items, f);
  const one = items.length === 1 ? items[0] : null;
  const set = (key) => (v) => change((g) => { g[key] = v; });
  const names = { line: 'Line', rect: 'Rectangle', circle: 'Circle', arc: 'Arc', text: 'Text' };
  return [section(one ? names[one.t] : `${items.length} drawings`,
    pick('Layer', get((g) => g.layer), LAYERS, (v) => change((g) => { g.layer = v; })),
    num('Line width', get((g) => g.width), (v) => change((g) => { if (v == null) delete g.width; else g.width = v; }), { min: 0.01, optional: true, placeholder: `${lineWidth({ layer: items[0].layer })} standard` }),
    one?.t === 'rect' ? [num('X', one.x, set('x')), num('Y', one.y, set('y')), num('Width', one.w, set('w'), { min: 0.01 }), num('Height', one.h, set('h'), { min: 0.01 })] : null,
    one?.t === 'circle' || one?.t === 'arc' ? [num('Centre X', one.cx, set('cx')), num('Centre Y', one.cy, set('cy')), num('Radius', one.r, set('r'), { min: 0.01 })] : null,
    one?.t === 'line' && one.pts.length > 2 ? check('Closed', !!one.closed, (v) => change((g) => { if (v) g.closed = true; else { delete g.closed; delete g.fill; } })) : null,
    items.every((g) => g.t === 'rect' || g.t === 'circle' || g.closed) ? check('Filled', get((g) => g.fill === 'solid'), (v) => change((g) => { if (v) g.fill = 'solid'; else delete g.fill; })) : null)];
}

const repeat = { count: 1, dx: 0, dy: 1.27 };
function arrangeSection(sel) {
  const s = frame.surface;
  const two = sel.length === 2 && sel.map((x) => adapter.anchor(x.item, x.key));
  return section('Arrange',
    two ? h('p', {}, `Distance ${fmt(Math.hypot(two[1][0] - two[0][0], two[1][1] - two[0][1]))} mm (${fmt(Math.abs(two[1][0] - two[0][0]))} across, ${fmt(Math.abs(two[1][1] - two[0][1]))} down)`) : null,
    num('Copies', repeat.count, (v) => { repeat.count = Math.min(500, Math.max(1, Math.round(v))); }, { unit: '', min: 1 }),
    num('Step X', repeat.dx, (v) => { repeat.dx = v; }),
    num('Step Y', repeat.dy, (v) => { repeat.dy = v; }),
    buttons(
      button('Make copies', () => s.repeat(repeat.count, repeat.dx, repeat.dy), 'Copies at this step, numbered on'),
      button('Rotate', () => s.rotate(), 'R'), button('Mirror', () => s.mirror(), 'X'), button('Delete', () => s.remove(), 'Del', 'outline danger')));
}

function moveOrigin(d, x, y) {
  for (const key of adapter.keys(d)) adapter.move(adapter.item(d, key), key, -x, -y);
}

function drawCourtyard() {
  frame.surface.edit((d) => {
    const boxes = [...d.pads.map(S.padBox), ...d.graphics.filter((g) => g.layer === 'fab').map(S.graphicBox)];
    if (!boxes.length) return;
    const b = S.joinBoxes(boxes);
    const out = (v, sign) => (Math.ceil(v * sign * 100 + 25 - 1e-6) * sign) / 100;
    const [x1, y1, x2, y2] = [out(b[0], -1), out(b[1], -1), out(b[2], 1), out(b[3], 1)];
    d.graphics = d.graphics.filter((g) => g.layer !== 'courtyard');
    d.graphics.push({ layer: 'courtyard', t: 'rect', x: tidy(x1), y: tidy(y1), w: tidy(x2 - x1), h: tidy(y2 - y1) });
  });
}

function drawRight(el) {
  const s = frame.surface, d = s.doc, sel = s.selected;
  const pads = sel.filter((x) => isPad(x.key)).map((x) => x.item), drawings = sel.filter((x) => !isPad(x.key)).map((x) => x.item);
  if (pads.length) lastPad = pads.at(-1).shape === 'polygon' || pads.at(-1).kind === 'npth' ? lastPad : clone(pads.at(-1));
  if (sel.length) {
    el.replaceChildren(...[
      ...(pads.length && !drawings.length ? padFields(pads) : drawings.length && !pads.length ? graphicFields(drawings) : [section(`${sel.length} selected`, h('p', {}, 'Pads and drawings together can be moved, copied, turned and deleted.'))]),
      arrangeSection(sel)].flat().filter(Boolean));
    return;
  }
  el.replaceChildren(
    section('Footprint',
      text('Description', d.description, (v) => s.edit((x) => { x.description = v; }), { placeholder: 'Package, size, pitch' }),
      h('p', {}, `${d.pads.length} pads. Click a pad or a drawing to change it, drag around several, or pick a tool on the left.`)),
    section('Origin', h('p', {}, 'The point the part turns about and is placed by.'),
      buttons(
        button('Centre of pads', () => s.edit((x) => { if (!x.pads.length) return; const b = S.joinBoxes(x.pads.map(S.padBox)); moveOrigin(x, tidy((b[0] + b[2]) / 2), tidy((b[1] + b[3]) / 2)); })),
        button('Pad 1', () => s.edit((x) => { const p = x.pads.find((q) => q.number === '1') || x.pads[0]; if (p) moveOrigin(x, p.x, p.y); })))),
    section('Courtyard', h('p', {}, 'The area other parts have to stay out of.'),
      buttons(button('Draw around pads and part', drawCourtyard, '0.25 mm outside everything'))));
}

// ---- left panel: wizard, pads, check ---------------------------------------------------------------------------------

const KINDS = [['dual', 'Two rows'], ['quad', 'Four sides'], ['chip', 'Two pads'], ['grid', 'Ball grid'], ['header', 'Pin header'], ['dip', 'DIP']];
const DEFAULTS = {
  dual: { pins: 8, pitch: 1.27, bodyW: 3.9, bodyL: 4.9, distance: 4.95, padLength: 1.95, padWidth: 0.6, epW: 0, epL: 0 },
  quad: { pins: 32, sidePins: 0, pitch: 0.5, bodyW: 5, bodyL: 5, distance: 4.9, distanceY: 0, padLength: 0.85, padWidth: 0.25, epW: 3.1, epL: 3.1 },
  chip: { bodyW: 1.6, bodyL: 0.8, distance: 1.65, padLength: 0.8, padWidth: 0.95, polarized: false },
  grid: { columns: 8, rows: 8, emptyMiddle: 0, pitch: 0.8, padWidth: 0.4, bodyW: 7, bodyL: 7 },
  header: { pins: 6, columns: 1, pitch: 2.54, padWidth: 1.7, drill: 1, bodyW: 2.54, bodyL: 15.24 },
  dip: { pins: 8, pitch: 2.54, distance: 7.62, padWidth: 1.6, drill: 0.8, bodyW: 6.35, bodyL: 10.16 },
};
const FIELD = {
  pins: ['Pins', '', 'Without the exposed pad'], sidePins: ['Left and right', 'pins', 'Pins on the left and on the right side, when they differ from top and bottom'],
  columns: ['Columns', ''], rows: ['Rows', ''], emptyMiddle: ['Empty middle', '', 'Columns and rows without balls in the middle'],
  pitch: ['Pitch', 'mm'], bodyW: ['Body width', 'mm', 'Across, from left to right'], bodyL: ['Body length', 'mm', 'From top to bottom'],
  distance: ['Row distance', 'mm', 'From the centre of a pad on the left to the centre of the one across'], distanceY: ['Top to bottom', 'mm', 'The same distance from top to bottom, when it differs'],
  padLength: ['Pad length', 'mm', 'Away from the body'], padWidth: ['Pad width', 'mm', 'Along the row'], drill: ['Hole', 'mm'],
  epW: ['Middle pad width', 'mm', 'Exposed pad under the part; 0 for none'], epL: ['Middle pad length', 'mm'],
};
const OPTIONAL = new Set(['sidePins', 'distanceY', 'epW', 'epL', 'emptyMiddle']);
const wizard = { kind: 'dual', values: clone(DEFAULTS), error: '', made: null };

/** The drawing part of a footprint: what the wizard makes and what makes a footprint "untouched". */
const drawing = (d) => JSON.stringify([d.pads, d.graphics]);

function runWizard() {
  const d = frame.surface.doc;
  try {
    const fp = call('footprint.wizard', { spec: { kind: wizard.kind, ...wizard.values[wizard.kind] } });
    wizard.error = '';
    const autoName = !d.name || d.name === wizard.name;
    frame.surface.selection.clear();
    frame.surface.edit((x) => {
      x.pads = fp.pads;
      x.graphics = fp.graphics;
      if (autoName) x.name = fp.name;
      if (!x.description || x.description === wizard.description) x.description = fp.description;
    });
    wizard.name = fp.name;
    wizard.description = fp.description;
    wizard.made = drawing(frame.surface.doc);
    frame.surface.fit();
  } catch (err) {
    wizard.error = err.message;
  }
  frame.panels();
}

function wizardSection(d) {
  const untouched = !d.pads.length && !d.graphics.length ? 'empty' : drawing(d) === wizard.made ? 'made' : '';
  const v = wizard.values[wizard.kind];
  // While nothing was changed by hand, the drawing follows the numbers.
  const set = (key) => (value) => { v[key] = value ?? 0; if (untouched) runWizard(); else frame.panels(); };
  return section('Package',
    pick('Arrangement', wizard.kind, KINDS, (k) => { wizard.kind = k; wizard.error = ''; if (untouched === 'made') runWizard(); else frame.panels(); }),
    Object.keys(v).map((key) => {
      if (key === 'polarized') return check('Mark pad 1', v.polarized, set(key));
      const [label, unit, title] = FIELD[key];
      return num(label, OPTIONAL.has(key) && !v[key] ? null : v[key], set(key), { unit, title, min: 0, optional: OPTIONAL.has(key), placeholder: key === 'sidePins' ? 'a quarter' : key === 'distanceY' ? 'the same' : 'none' });
    }),
    wizard.error ? h('p', { class: 'error' }, wizard.error) : null,
    buttons(button(untouched ? 'Draw' : 'Replace the drawing', runWizard, 'Draws pads, outline and courtyard from these numbers')));
}

function runCheck(d) {
  try {
    return call('footprint.check', { footprint: { ...d, id: d.id || 'user:new', name: d.name || '' }, ...(ctxt.pins ? { pins: ctxt.pins } : {}) });
  } catch (err) {
    return [{ severity: 'error', message: err.message }];
  }
}

function drawLeft(el) {
  const s = frame.surface, d = s.doc;
  const pickPads = (items) => { s.setTool('select'); s.select(items.map((i) => 'p' + i)); };
  const kinds = { smd: '', through: 'hole', npth: 'no copper' };
  el.replaceChildren(
    section('Check', findings(runCheck(d), ctxt.pins ? 'Pads and pins match, nothing to complain about.' : 'Nothing to complain about.', pickPads)),
    wizardSection(d),
    section(`Pads (${d.pads.length})`, h('div', { class: 'le-list' }, d.pads.map((p, i) => h('div', {
      class: 'row' + (s.selection.has('p' + i) ? ' active' : ''),
      onclick: (e) => { s.setTool('select'); s.select(e.shiftKey ? [...s.selection, 'p' + i] : ['p' + i]); },
    }, h('span', {}, p.number || '–'), h('span', {}, `${fmt(p.w)} × ${fmt(p.h)}`), h('span', { class: 'muted' }, kinds[p.kind || 'smd']))))));
}

// ---- files and saving -------------------------------------------------------------------------------------------------------

async function importKicad() {
  try {
    const f = await platform.openTextFile('KiCad footprint', ['kicad_mod']);
    if (!f) return;
    const fp = call('import.kicadFootprint', { text: f.text, library: 'user' });
    frame.surface.edit((d) => { Object.assign(d, { name: fp.name, description: fp.description, pads: fp.pads, graphics: fp.graphics }); });
    frame.surface.select([]);
    frame.surface.fit();
  } catch (err) {
    fail(err);
  }
}

async function exportKicad() {
  const d = frame.surface.doc;
  try {
    const name = slug(d.name || 'footprint');
    const path = await platform.saveTextFile(name + '.kicad_mod', call('export.kicadFootprint', { footprint: { ...d, id: 'user:' + name, name } }), { description: 'KiCad footprint', ext: ['kicad_mod'] });
    if (path) toast(`Exported ${name}.kicad_mod.`);
  } catch (err) {
    fail(err);
  }
}

async function save() {
  const d = frame.surface.doc;
  if (!d.name?.trim()) { frame.el.name.focus(); return toast('Give the footprint a name first.', 'error'); }
  if (!d.pads.length) return toast('A footprint needs at least one pad.', 'error');
  const fp = { ...clone(d), id: 'user:' + slug(d.name) };
  if (fp.id !== ctxt.id && lib.findFootprint(fp.id) && !await platform.confirm(`You already have a footprint called ${fp.name}. Replace it?`)) return;
  try {
    await lib.addFootprint(fp);
    // Boards keep their own copy; bring it along.
    if (state.project.footprints?.[fp.id]) mutate((p) => { p.footprints[fp.id] = clone(fp); });
    const done = ctxt.onSave;
    frame.close(true);
    toast(`${fp.name} is in your library.`);
    done?.(fp);
  } catch (err) {
    fail(err);
  }
}

// ---- opening -----------------------------------------------------------------------------------------------------------------

export const TOOLS = [
  { id: 'select', icon: 'select', tip: 'Select and move', key: 'V' },
  { divider: true },
  { id: 'pad', icon: 'pad', tip: 'Pad', key: 'P' },
  { id: 'polygon', icon: 'polygon', tip: 'Free-form pad', key: 'O' },
  { id: 'hole', icon: 'hole', tip: 'Hole without copper', key: 'H' },
  { divider: true },
  { id: 'line', icon: 'line', tip: 'Line', key: 'L' },
  { id: 'rect', icon: 'rect', tip: 'Rectangle', key: 'B' },
  { id: 'circle', icon: 'circle', tip: 'Circle', key: 'C' },
  { id: 'arc', icon: 'arc', tip: 'Arc', key: 'A' },
];
register({ id: 'footprint-editor', keys: keysOf(TOOLS, 'In the footprint editor') });

function build() {
  const file = button('KiCad', () => showMenu(file, [
    { label: 'Open a .kicad_mod file…', action: importKicad },
    { label: 'Export as .kicad_mod…', action: exportKicad },
  ]), 'Open or export a KiCad footprint');
  frame = createFrame({
    id: 'footprint-editor',
    adapter, save, drawLeft, drawRight, actions: [file],
    zoom: { minZoom: 2, maxZoom: 3000 },
    grid: 0.1,
    grids: [0.01, 0.05, 0.1, 0.25, 0.5, 1, 0.635, 1.27, 2.54].map((g) => [g, `Grid ${g} mm`]),
    tools: TOOLS,
    hints: {
      select: 'Drag to move · drag around to select · R turns · X mirrors · hold Alt to leave the grid',
      pad: 'Click to place pads, numbered on · they look like the last pad you changed · R turns · Esc when done',
      polygon: 'Click the corners · Enter or a click on the first corner closes the pad',
      hole: 'Click to place a hole for a screw or a peg',
      line: 'Click the corners · Enter ends · click the first corner to close',
      rect: 'Drag from corner to corner', circle: 'Drag from the centre', arc: 'Click both ends, then a point in between',
    },
    options: (t) => {
      const seg = (items, active, fn) => h('div', { class: 'seg' }, items.map(([v, label]) => h('button', { class: v === active ? 'active' : '', onclick: () => { fn(v); frame.drawTools(); frame.surface.redraw(); } }, label)));
      if (['line', 'rect', 'circle', 'arc'].includes(t)) return [seg(LAYERS, tool.layer, (v) => { tool.layer = v; })];
      return [seg([[false, 'Copper'], [true, 'With paste']], tool.showPaste, (v) => { tool.showPaste = v; })];
    },
  });
}

/**
 * Open the editor. `footprint`: one to start from (a copy is edited); `pins`: pin numbers of the
 * symbol it is for; `spec`: numbers for the wizard to draw from, as footprint.wizard takes them;
 * `onSave(footprint)`.
 */
export function openFootprintEditor({ footprint = null, pins = null, name = '', spec = null, onSave = null } = {}) {
  if (!frame) build();
  const own = footprint?.id?.startsWith('user:');
  const doc = footprint ? clone(footprint) : { name, description: '', pads: [], graphics: [] };
  doc.pads ||= [];
  doc.graphics ||= [];
  if (footprint && !own) doc.name = `${(doc.name || doc.id).split(':').pop()}_custom`;
  for (const p of doc.pads) if (p.shape === 'polygon') fitPolygons(p);
  ctxt = { pins: pins?.length ? [...new Set(pins)] : null, onSave, id: own ? footprint.id : null };
  // On a copy, the wizard may replace the name and the text that came with the original.
  Object.assign(wizard, { made: null, name: footprint && !own ? doc.name : null, description: footprint ? doc.description : null, error: '' });
  tool.showPaste = false;
  if (!footprint && spec) {
    const { kind, ...values } = spec;
    wizard.kind = kind;
    wizard.values[kind] = { ...clone(DEFAULTS[kind]), ...values };
  } else if (!footprint && ctxt.pins) {
    // Start from the number of pins there are.
    const n = ctxt.pins.length;
    wizard.kind = n <= 2 ? 'chip' : 'dual';
    // An odd number is most often an even one and the exposed pad.
    if (n > 2) {
      const v = clone(DEFAULTS.dual), pins = n > 4 ? n - (n % 2) : n + (n % 2);
      const bodyL = tidy((pins / 2 - 1) * v.pitch + 1.09);
      wizard.values.dual = { ...v, pins, bodyL, ...(n > 4 && n % 2 ? { epW: 2.3, epL: Math.round(bodyL * 7) / 10 } : {}) };
    }
  }
  lastPad = null;
  frame.open(doc, {
    title: footprint ? (own ? 'Edit footprint' : 'New footprint from a copy') : 'New footprint',
    note: ctxt.pins ? `For a symbol with ${ctxt.pins.length} pins. Saved to your library.` : 'Saved to your library.',
  });
  if (!footprint && spec) runWizard();
}

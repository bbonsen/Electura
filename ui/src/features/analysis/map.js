// The map over the board: bands of colour with labelled lines between them, a legend, and the values
// under the pointer.

import { state } from '../../store.js';
import { h } from '../../ui.js';
import { FONT } from '../../render.js';
import { nextFrame } from '../../frame.js';
import { requestBoardDraw } from '../../board/editor.js';
import { colors } from '../../board/render.js';
import * as M from '../../board/model.js';
import { QUANTITIES, commonMost, extent, flow, paint, placeLabels, raster, unpack, valueAt } from './field.js';
import { brightness, commonUnit, digits, evenLevels, growingLevels, ramp, withUnit } from './scale.js';

/** The picture has no more pixels than this. */
const MOST_PIXELS = 2.4e6;
/** So long, in ms, the view has to rest before the picture is made anew for it. */
const REST = 110;

/** What is shown, or null: { result, fields: Map(layer -> field), sign, quantity, levels }. */
let shown = null;
/** The picture as it was last made: { canvas, x, y, k, width, height, field, quantity, theme, labels, triangles }. */
let picture = null;
let resting = 0;
let waitsFor = null;
let legend = null;
let readout = null;
let stale = false;

const theme = () => document.documentElement.dataset?.theme || 'dark';
const quantity = () => QUANTITIES[shown.quantity];

/** Show a result of `sim.run`, or nothing. */
export function showResult(result) {
  shown = null;
  picture = null;
  if (result) {
    const sign = (result.drop?.volts ?? 0) < 0 ? -1 : 1;
    shown = { result, sign, fields: new Map(result.fields.map((f) => [f.layer, unpack(f, result.step, sign)])) };
    setQuantity('lost');
  }
  drawLegend();
  hideReadout();
  requestBoardDraw();
}

export function setQuantity(name) {
  if (!shown) return;
  shown.quantity = name;
  const fields = [...shown.fields.values()];
  shown.levels = name === 'lost' ? evenLevels(...extent(fields, 'lost')) : growingLevels(commonMost(fields, QUANTITIES[name].at));
  drawLegend();
  requestBoardDraw();
}
export const shownQuantity = () => shown?.quantity || 'lost';
/** The layers the net has copper on. */
export const shownLayers = () => (shown ? [...shown.fields.keys()] : []);

export function setStale(is) {
  stale = is;
  drawLegend();
}

// ---- the picture -------------------------------------------------------------------------------------

function copperPath(f) {
  if (f.path) return f.path;
  f.path = new Path2D();
  for (const ring of f.copper) {
    for (let i = 0; i < ring.length; i += 2) {
      if (i) f.path.lineTo(ring[i] / 1000, ring[i + 1] / 1000); else f.path.moveTo(ring[i] / 1000, ring[i + 1] / 1000);
    }
    f.path.closePath();
  }
  return f.path;
}

const probe = () => (probe.ctx ||= document.createElement('canvas').getContext('2d'));
const onCopper = (f, x, y) => probe().isPointInPath(copperPath(f), x, y, 'evenodd');

function makePicture(f, view) {
  const scale = Math.min(window.devicePixelRatio || 1, Math.sqrt(MOST_PIXELS / (view.width * view.height)));
  const width = Math.max(1, Math.round(view.width * scale)), height = Math.max(1, Math.round(view.height * scale));
  const at = { x: view.x, y: view.y, k: view.k * scale };
  const same = picture?.field === f && ['x', 'y', 'k'].every((key) => picture[key] === at[key]) && picture.width === width && picture.height === height;
  const triangles = same ? picture.triangles : raster(f, at, width, height);
  const palette = ramp(shown.levels.length + 1, theme());
  // Lines are darker on bright bands and brighter on dark ones.
  const lines = palette.map((c) => c.map((v) => Math.round(v + ((brightness(c) > 0.2 ? 0 : 255) - v) * 0.6)));
  const { pixels, lines: found } = paint(f, triangles, at, width, height, f[quantity().at], shown.levels, palette, lines);
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext('2d');
  ctx.putImageData(new ImageData(pixels, width, height), 0, 0);
  ctx.setTransform(at.k, 0, 0, at.k, -at.x * at.k, -at.y * at.k);
  ctx.globalCompositeOperation = 'destination-in';
  ctx.fill(copperPath(f), 'evenodd');
  // The edge of the copper, for bands close to the colour of the board.
  ctx.globalCompositeOperation = 'source-over';
  ctx.globalAlpha = 0.45;
  ctx.strokeStyle = colors.text;
  ctx.lineWidth = scale / at.k;
  ctx.stroke(copperPath(f));
  const taken = named().map((p) => ({ x: (p.x - at.x) * at.k, y: (p.y - at.y) * at.k - 14 * scale }));
  const { unit, number } = commonUnit(shown.levels, quantity().unit);
  // Volts with their unit; what is per mm² would be too long, and the legend has it.
  const text = (v) => (shown.quantity === 'lost' ? `${number(v)} ${unit}` : number(v));
  const labels = placeLabels(found, width, height, scale, taken, (x, y) => onCopper(f, at.x + (x + 0.5) / at.k, at.y + (y + 0.5) / at.k))
    .map((l) => ({ x: at.x + l.x / at.k, y: at.y + l.y / at.k, text: text(shown.levels[l.level]) }));
  picture = { canvas, ...at, width, height, field: f, quantity: shown.quantity, theme: theme(), labels, triangles, view: [view.x, view.y, view.k, view.width, view.height] };
}

/** Whether the picture is of this field at all, and whether it is made for this view. */
const fits = (f) => picture?.field === f && picture.quantity === shown.quantity && picture.theme === theme();
const sharp = (view) => [view.x, view.y, view.k, view.width, view.height].every((v, i) => v === picture.view[i]);

/** The overlay of the board. */
export function drawMap(ctx, view) {
  const f = shown?.fields.get(view.layer);
  const { px } = view;
  // The rest of the board steps back.
  ctx.globalAlpha = 0.62;
  ctx.fillStyle = colors.bg;
  ctx.fillRect(view.x, view.y, view.width * px, view.height * px);
  ctx.globalAlpha = 1;
  if (!f || !view.layerVisible(view.layer)) return;
  if (!fits(f)) makePicture(f, view);
  else if (!sharp(view)) {
    // Until the view rests the old picture does, moved and enlarged with the board.
    const next = [view.x, view.y, view.k, view.width, view.height].join();
    if (next !== waitsFor) {
      waitsFor = next;
      clearTimeout(resting);
      resting = setTimeout(() => nextFrame(() => { waitsFor = null; if (picture) picture.theme = null; requestBoardDraw(); }), REST);
    }
  }
  ctx.drawImage(picture.canvas, picture.x, picture.y, picture.width / picture.k, picture.height / picture.k);

  const net = shown.result.options.net;
  ctx.fillStyle = colors.hole;
  const hole = (x, y, d) => { ctx.beginPath(); ctx.arc(x, y, d / 2, 0, Math.PI * 2); ctx.fill(); };
  for (const v of M.board()?.vias || []) if (v.net === net) hole(v.x, v.y, v.drill);
  for (const p of M.placedPads()) if (p.net === net && p.kind === 'through' && !p.slot) hole(p.x, p.y, p.drill);
  drawPins(ctx, px);
  for (const l of picture.labels) label(ctx, l.x, l.y, l.text, px);
}

function label(ctx, x, y, text, px, weight = 500) {
  ctx.font = `${weight} ${11 * px}px ${FONT}`;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.lineJoin = 'round';
  ctx.lineWidth = 3.5 * px;
  ctx.strokeStyle = colors.bg;
  ctx.strokeText(text, x, y);
  ctx.fillStyle = colors.text;
  ctx.fillText(text, x, y);
}

/** Sources as squares, loads as rings: dashed when nothing reaches them. */
function drawPins(ctx, px) {
  const { sources, loads } = shown.result;
  ctx.lineWidth = 2 * px;
  for (const l of loads) {
    ctx.beginPath();
    ctx.setLineDash(l.voltage == null ? [3 * px, 3 * px] : []);
    ctx.arc(l.x, l.y, 5 * px, 0, Math.PI * 2);
    ctx.strokeStyle = l.voltage == null ? colors.error : colors.text;
    ctx.stroke();
  }
  ctx.setLineDash([]);
  ctx.fillStyle = colors.text;
  for (const s of sources) ctx.fillRect(s.x - 5 * px, s.y - 5 * px, 10 * px, 10 * px);
  for (const p of named()) label(ctx, p.x, p.y - 14 * px, p.text, px, 700);
}

/** The pins with their name on the map: the sources, and the load that gets least. */
function named() {
  const { sources, loads, drop } = shown.result;
  const worst = drop && loads.find((l) => `${l.ref} pad ${l.pin}` === drop.to);
  return [...sources.map((s) => ({ ...s, text: `${s.ref} ${withUnit(s.voltage, 'V')}` })), ...(worst ? [{ ...worst, text: `${worst.ref} ${withUnit(-worst.drop, 'V')}` }] : [])];
}

// ---- legend -------------------------------------------------------------------------------------------

function title() {
  const net = shown.result.options.net;
  return { lost: shown.sign > 0 ? `Voltage lost on ${net}` : `Voltage above the source on ${net}`, density: `Current density in ${net}`, loss: `Loss in the copper of ${net}` }[shown.quantity];
}

export function drawLegend() {
  const stage = document.getElementById('stage');
  if (!stage) return;
  legend ||= h('div', { id: 'analysis-legend', class: 'board-only' });
  if (legend.parentNode !== stage) stage.append(legend);
  legend.hidden = !shown || state.pcb.hidden.has('overlay:analysis');
  if (legend.hidden) return;
  const { levels } = shown;
  const palette = ramp(levels.length + 1, theme());
  const { unit, number } = commonUnit(levels, quantity().unit);
  const says = (i) => (!levels.length ? 'the same all over' : i === 0 ? `below ${number(levels[0])}` : i === levels.length ? `${number(levels[i - 1])} and more` : `${number(levels[i - 1])} to ${number(levels[i])}`);
  const layer = state.pcb.layer;
  legend.replaceChildren(
    h('strong', {}, title()),
    h('div', { class: 'muted' }, shown.fields.has(layer) ? `on ${M.layerName(layer)}, in ${unit}` : `none on ${M.layerName(layer)}: choose another layer`),
    // The highest on top, as on a map.
    h('div', { class: 'analysis-bands', role: 'list' }, palette.map((c, i) => h('div', { role: 'listitem' }, h('span', { class: 'analysis-band', style: `background: rgb(${c.join(' ')})` }), says(i))).reverse()),
    h('div', { class: 'muted analysis-marks' }, h('span', {}, '■ source'), h('span', {}, '○ load')),
    ...(stale ? [h('div', { class: 'analysis-stale' }, 'The design has changed since. Calculate again.')] : []),
  );
}

// ---- under the pointer ----------------------------------------------------------------------------------

function hideReadout() { if (readout) readout.hidden = true; }

/** What the copper does at a point of the board: { voltage, lost, density, loss }, or null. */
export function lookUp(x, y) {
  const f = shown?.fields.get(state.pcb.layer);
  if (!f || picture?.field !== f || !onCopper(f, x, y)) return null;
  const col = Math.floor((x - picture.x) * picture.k), row = Math.floor((y - picture.y) * picture.k);
  const n = col >= 0 && row >= 0 && col < picture.width && row < picture.height ? picture.triangles[row * picture.width + col] : 0;
  if (!n) return null;
  const lost = valueAt(f, n - 1, f.lost, x, y);
  const { density, loss } = flow(f, n - 1);
  return { lost, voltage: shown.result.reference - shown.sign * lost, density, loss };
}

function onMove(e) {
  if (!shown || state.mode !== 'board' || state.pcb.hidden.has('overlay:analysis')) return hideReadout();
  const box = e.currentTarget.getBoundingClientRect();
  const sx = e.clientX - box.left, sy = e.clientY - box.top;
  const v = state.pcb.view;
  const got = lookUp(v.x + sx / v.k, v.y + sy / v.k);
  if (!got) return hideReadout();
  readout ||= h('div', { id: 'analysis-readout', class: 'board-only' });
  if (!readout.parentNode) document.getElementById('stage').append(readout);
  const row = (name, value) => h('div', {}, h('span', {}, name), h('span', {}, value));
  readout.replaceChildren(...(Number.isNaN(got.lost) ? [h('div', {}, 'Not connected to a source')] : [
    row('Voltage', `${volts(got.voltage)} V`), row(shown.sign > 0 ? 'Lost' : 'Above source', withUnit(got.lost, 'V')),
    row('Current', withUnit(got.density, 'A/mm²')), row('Loss', withUnit(got.loss, 'W/mm²')),
  ]));
  readout.hidden = false;
  // Beside the pointer, on the side where there is room.
  readout.style.left = `${sx > box.width - 190 ? sx - 176 : sx + 16}px`;
  readout.style.top = `${sy > box.height - 130 ? sy - 96 : sy + 16}px`;
}
const volts = (v) => (Math.abs(v) >= 100 ? digits(v) : v.toFixed(4));

export function watchPointer() {
  const canvas = document.getElementById('board-canvas');
  canvas?.addEventListener('pointermove', onMove);
  canvas?.addEventListener('pointerleave', hideReadout);
}

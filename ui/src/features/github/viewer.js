// A drawing of a sheet or a layout of any project, with what changed in it marked. It has a view of
// its own and takes nothing from the project that is open: versions are only looked at here.

import * as G from '../../geom.js';
import * as M from '../../board/model.js';
import { trackPoints, traceTrack } from '../../board/route/arcs.js';
import { outlineOf, cutoutsOf } from '../../board/shape.js';
import { theme, FONT, drawSymbol, drawLabel, labelBox, partTexts, partColors } from '../../render.js';
import { colors, layerColor, drawPadShape, drawHole, drawGraphics, strokeGraphic } from '../../board/render.js';
import { drawDrawings, drawingBox, drawNote, noteBox } from '../../drawings.js';
import { nextFrame } from '../../frame.js';

export const SHEET_LISTS = ['drawings', 'blocks', 'wires', 'parts', 'labels', 'flags', 'texts'];
export const BOARD_LISTS = ['zones', 'keepouts', 'components', 'tracks', 'vias', 'drawings'];

/** Status -> CSS custom property. Removed things are dashed too, so that colour is not all there is. */
export const STATUS = { add: '--ok', remove: '--danger', change: '--warn' };

/** The id a component goes by in the changes: its symbol, or its name when it is on the board only. */
export const itemId = (list, x) => (list !== 'components' ? x.id : x.free || !x.source ? '=' + x.ref : x.source);
export const markKey = (list, id) => `${list} ${id}`;

export const boardOf = (project, layout) => (layout ? project?.layouts?.find((l) => l.id === layout)?.board : project?.board) || null;
const sheetOf = (project, id) => project?.sheets.find((s) => s.id === id) || null;
const holder = (project, place) => (place.kind === 'board' ? boardOf(project, place.id) : sheetOf(project, place.id));

/** The item a change speaks of, in one version; null when that version does not have it. */
function itemIn(project, place, list, id) {
  return (holder(project, place)?.[list] || []).find((x) => itemId(list, x) === id) || null;
}

/**
 * What to draw of a place: [{ list, item, project, status, ghost, key }], what did not change first.
 * `marks` is a Map from markKey() to { after }: the version that has the new state of the item.
 */
export function sceneOf({ before, after, place, marks, show }) {
  const lists = place.kind === 'board' ? BOARD_LISTS : SHEET_LISTS;
  const shown = show === 'before' ? before : after;
  const plain = [], marked = [];
  for (const list of lists) {
    for (const item of holder(shown, place)?.[list] || []) {
      if (!marks.has(markKey(list, itemId(list, item)))) plain.push({ list, item, project: shown });
    }
  }
  for (const [key, mark] of marks) {
    const cut = key.indexOf(' ');
    const list = key.slice(0, cut), id = key.slice(cut + 1);
    if (!lists.includes(list)) continue;
    const old = itemIn(before, place, list, id), now = itemIn(mark.after || after, place, list, id);
    const status = !old ? 'add' : !now ? 'remove' : 'change';
    const entry = (item, project, ghost = false) => ({ list, item, project, status, ghost, key });
    if (old && show !== 'after' && (show === 'before' || !now)) marked.push(entry(old, before));
    else if (old && show === 'both') marked.push(entry(old, before, true));
    if (now && show !== 'before') marked.push(entry(now, mark.after || after));
  }
  // Of the drawings on a sheet the pictures are behind, then the coloured areas.
  const order = (e) => lists.indexOf(e.list) + (e.list !== 'drawings' || place.kind === 'board' ? 0 : e.item.t === 'picture' ? 0 : e.item.fill ? 0.3 : 0.6);
  plain.sort((a, b) => order(a) - order(b));
  marked.sort((a, b) => b.ghost - a.ghost || order(a) - order(b));
  return [...plain, ...marked];
}

// ---- where things are ---------------------------------------------------------------------------------

function boxOf(points, by = 0) {
  const b = { x1: Infinity, y1: Infinity, x2: -Infinity, y2: -Infinity };
  for (const [x, y] of points) { b.x1 = Math.min(b.x1, x - by); b.y1 = Math.min(b.y1, y - by); b.x2 = Math.max(b.x2, x + by); b.y2 = Math.max(b.y2, y + by); }
  return b;
}

/** The area an entry of a scene takes. */
export function entryBox({ list, item, project }) {
  switch (list) {
    case 'parts': return G.partBox(item, project.symbols?.[item.symbol]);
    case 'labels': return labelBox(item);
    case 'blocks': return { x1: item.x, y1: item.y - 8, x2: item.x + item.w, y2: item.y + item.h };
    case 'wires': return boxOf([[item.x1, item.y1], [item.x2, item.y2]], 1);
    case 'texts': return noteBox(item);
    case 'components': { const b = M.componentBox(item, project.footprints?.[item.footprint]); return { x1: b[0], y1: b[1], x2: b[2], y2: b[3] }; }
    case 'tracks': return boxOf(trackPoints(item), item.width / 2);
    case 'vias': return boxOf([[item.x, item.y]], item.diameter / 2);
    case 'drawings': { if (!item.layer) return drawingBox(item); const b = M.drawingBox(item); return { x1: b[0], y1: b[1], x2: b[2], y2: b[3] }; }
    case 'zones': case 'keepouts': return boxOf(item.outline || []);
    default: return boxOf([[item.x, item.y]], 3);
  }
}

const join = (boxes) => boxes.filter((b) => isFinite(b.x1)).reduce((a, b) => (a ? { x1: Math.min(a.x1, b.x1), y1: Math.min(a.y1, b.y1), x2: Math.max(a.x2, b.x2), y2: Math.max(a.y2, b.y2) } : b), null);

// ---- painting --------------------------------------------------------------------------------------------

const only = (color) => ({ outline: color, body: 'transparent', pin: color, pinText: color, ref: color, value: color, power: color });

function polygon(ctx, pts) {
  ctx.beginPath();
  pts.forEach((p, i) => (i ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1])));
  ctx.closePath();
}

function write(ctx, text, x, y, size, color, { weight = 400, align = 'left', baseline = 'middle' } = {}) {
  ctx.font = `${weight} ${size}px ${FONT}`;
  ctx.fillStyle = color;
  ctx.textAlign = align;
  ctx.textBaseline = baseline;
  ctx.fillText(text, x, y);
}

const onSheet = {
  parts(ctx, { item, project }, color, px, detail) {
    const sym = project.symbols?.[item.symbol];
    const c = color ? only(color) : partColors(false);
    if (!sym) { ctx.strokeStyle = c.outline; ctx.strokeRect(item.x - 10, item.y - 10, 20, 20); return; }
    drawSymbol(ctx, sym, item, c, detail);
    const unit = (sym.units || 1) > 1 ? String.fromCharCode(64 + (item.unit || 1)) : '';
    for (const t of partTexts(item, sym, item.ref + unit)) write(ctx, t.text, t.x, t.y, 4.8, c[t.kind], { weight: t.kind === 'ref' ? 600 : 400, align: t.align, baseline: t.baseline });
  },
  wires(ctx, { item }, color, px) {
    ctx.beginPath();
    ctx.moveTo(item.x1, item.y1);
    ctx.lineTo(item.x2, item.y2);
    ctx.strokeStyle = color || (item.bus ? theme.bus : theme.wire);
    ctx.lineWidth = Math.max(item.bus ? 2.6 : color ? 1.6 : 1, px * (color ? 2.4 : 1.2));
    ctx.stroke();
  },
  labels(ctx, { item }, color) { drawLabel(ctx, item, color || theme[item.kind === 'global' ? 'global' : item.kind === 'port' ? 'port' : 'label']); },
  blocks(ctx, { item, project }, color, px, detail) {
    const c = color || theme.block;
    ctx.fillStyle = theme['block-fill'];
    ctx.strokeStyle = c;
    ctx.lineWidth = Math.max(1, px);
    ctx.beginPath();
    ctx.roundRect(item.x, item.y, item.w, item.h, 2.5);
    ctx.fill();
    ctx.stroke();
    write(ctx, item.name, item.x, item.y - 2, 5, c, { weight: 600, baseline: 'bottom' });
    const child = sheetOf(project, item.sheet)?.name;
    if (child && child !== item.name) write(ctx, child, item.x, item.y + item.h + 2, 3.8, c, { baseline: 'top' });
    for (const pin of item.pins || []) {
      const [x, y] = G.blockPinPoint(item, pin);
      const [ix, iy] = { left: [1, 0], right: [-1, 0], top: [0, 1], bottom: [0, -1] }[pin.side || 'left'];
      ctx.fillStyle = c;
      ctx.fillRect(x + ix * 1.8 - 1.2, y + iy * 1.8 - 1.2, 2.4, 2.4);
      if (!detail) continue;
      if (iy) {
        ctx.save();
        ctx.translate(x, y + iy * 6);
        ctx.rotate(-Math.PI / 2);
        write(ctx, pin.name, 0, 0, 4.2, c, { align: iy > 0 ? 'right' : 'left' });
        ctx.restore();
      } else write(ctx, pin.name, x + ix * 6, y, 4.2, c, { align: ix > 0 ? 'left' : 'right' });
    }
  },
  flags(ctx, { item: f }, color, px) {
    ctx.strokeStyle = color || theme.outline;
    ctx.lineWidth = Math.max(0.9, px);
    ctx.beginPath();
    ctx.moveTo(f.x - 2.5, f.y - 2.5); ctx.lineTo(f.x + 2.5, f.y + 2.5);
    ctx.moveTo(f.x + 2.5, f.y - 2.5); ctx.lineTo(f.x - 2.5, f.y + 2.5);
    ctx.stroke();
  },
  texts(ctx, { item: t }, color) { drawNote(ctx, t, color); },
  drawings(ctx, { item, project, ready }, color, px) { drawDrawings(ctx, [item], { project, px, ready }, () => color); },
};

function withComponent(ctx, c, fn) {
  ctx.save();
  ctx.translate(c.x, c.y);
  ctx.rotate(((c.rot || 0) * Math.PI) / 180);
  if (c.side === 'bottom') ctx.scale(-1, 1);
  fn();
  ctx.restore();
}

const onBoard = {
  zones(ctx, { item, board }, color, px) {
    if ((item.outline || []).length < 3) return;
    polygon(ctx, item.outline);
    ctx.strokeStyle = ctx.fillStyle = color || layerColor(item.layer || 0, board);
    const alpha = ctx.globalAlpha;
    ctx.globalAlpha = alpha * 0.14;
    ctx.fill();
    ctx.globalAlpha = alpha;
    ctx.lineWidth = (color ? 2 : 1.2) * px;
    ctx.stroke();
  },
  keepouts(ctx, { item }, color, px) {
    polygon(ctx, item.outline || []);
    ctx.strokeStyle = color || colors.keepout;
    ctx.lineWidth = (color ? 2 : 1.2) * px;
    ctx.stroke();
  },
  components(ctx, { item, project, board }, color, px) {
    const fp = project.footprints?.[item.footprint];
    const side = item.side === 'bottom' ? M.bottomLayer(board) : 0;
    withComponent(ctx, item, () => {
      for (const pad of fp?.pads || []) {
        drawPadShape(ctx, pad, color || (pad.kind === 'through' ? colors.pad : layerColor(side, board)));
        if (pad.drill) drawHole(ctx, pad);
      }
      if (fp) drawGraphics(ctx, fp, 'silk', color || colors[side ? 'silk-bottom' : 'silk-top'], px);
    });
    const b = M.componentBox(item, fp);
    if (color) {
      polygon(ctx, M.componentCorners(item, fp));
      ctx.strokeStyle = color;
      ctx.lineWidth = 1.6 * px;
      ctx.stroke();
    }
    const size = Math.max(0.4, Math.min(1.4, (b[2] - b[0]) * 0.4, (b[3] - b[1]) * 0.7));
    if (size / px > 6) write(ctx, item.ref, (b[0] + b[2]) / 2, (b[1] + b[3]) / 2, size, colors.text, { weight: 600, align: 'center' });
  },
  tracks(ctx, { item, board }, color, px) {
    traceTrack(ctx, item);
    ctx.strokeStyle = color || layerColor(item.layer || 0, board);
    ctx.lineWidth = Math.max(item.width, (color ? 2 : 1) * px);
    ctx.stroke();
  },
  vias(ctx, { item }, color) {
    for (const [r, fill] of [[item.diameter, color || colors.via], [item.drill, colors.hole]]) {
      ctx.beginPath();
      ctx.arc(item.x, item.y, r / 2, 0, Math.PI * 2);
      ctx.fillStyle = fill;
      ctx.fill();
    }
  },
  drawings(ctx, { item: d }, color, px) {
    ctx.strokeStyle = color || colors[d.layer] || colors.fab;
    ctx.lineWidth = Math.max(M.drawingWidth(d), px);
    if (d.t !== 'text') return strokeGraphic(ctx, d);
    const b = M.drawingBox(d);
    write(ctx, d.text, (b[0] + b[2]) / 2, d.y, d.size * 1.38, ctx.strokeStyle, { weight: 600, align: 'center' });
  },
};

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const rings = (b) => [outlineOf(b), ...cutoutsOf(b)];

function drawEdges(ctx, scene, px, css) {
  const { before, after, place, show } = scene;
  const old = boardOf(before, place.id), now = boardOf(after, place.id);
  const board = (show === 'before' ? old : now) || old;
  const moved = old && now && !(same(rings(old), rings(now)));
  const edge = (b, color, dash) => {
    ctx.setLineDash(dash ? [6 * px, 4 * px] : []);
    ctx.strokeStyle = color;
    ctx.lineWidth = 2 * px;
    for (const ring of rings(b)) if (ring.length > 2) { polygon(ctx, ring); ctx.stroke(); }
    ctx.setLineDash([]);
  };
  if ((board?.outline || []).length > 2) {
    polygon(ctx, outlineOf(board));
    ctx.fillStyle = colors.board;
    ctx.fill();
    ctx.fillStyle = colors.bg;
    for (const cut of cutoutsOf(board)) { polygon(ctx, cut); ctx.fill(); }
  }
  if (moved && show === 'both') edge(old, css('remove'), true);
  if (board) edge(board, moved ? css('change') : colors.edge);
}

/** Paint a scene on a canvas. `view` is { x, y, k }: the corner of the canvas and the scale. */
export function paint(canvas, scene, view, lit, ready) {
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth, h = canvas.clientHeight;
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  const ctx = canvas.getContext('2d');
  const board = scene.place.kind === 'board';
  const styles = getComputedStyle(document.documentElement);
  const css = (name) => styles.getPropertyValue(STATUS[name] || name).trim();
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.globalAlpha = 1;
  ctx.fillStyle = board ? colors.bg : theme.bg;
  ctx.fillRect(0, 0, w, h);
  ctx.setTransform(view.k * dpr, 0, 0, view.k * dpr, -view.x * view.k * dpr, -view.y * view.k * dpr);
  const px = 1 / view.k;
  ctx.lineCap = ctx.lineJoin = 'round';
  if (board) drawEdges(ctx, scene, px, css);
  // What the chosen change is about has a glow behind it.
  for (const e of scene.entries) {
    if (!e.key || !lit?.has(e.key) || e.ghost) continue;
    const b = entryBox(e);
    ctx.fillStyle = css('--accent');
    ctx.globalAlpha = 0.18;
    ctx.beginPath();
    ctx.roundRect(b.x1 - 5 * px, b.y1 - 5 * px, b.x2 - b.x1 + 10 * px, b.y2 - b.y1 + 10 * px, 4 * px);
    ctx.fill();
  }
  const quiet = scene.marks.size > 0;
  const draw = board ? onBoard : onSheet;
  for (const e of scene.entries) {
    ctx.save();
    ctx.globalAlpha = e.ghost ? 0.4 : e.key ? 1 : quiet ? 0.45 : 1;
    if (e.ghost || e.status === 'remove') ctx.setLineDash([4 * px, 3 * px]);
    const color = e.key ? css(e.status) : null;
    draw[e.list](ctx, board ? { ...e, board: boardOf(e.project, scene.place.id) } : { ...e, ready }, color, px, view.k >= 1.1);
    ctx.restore();
  }
  // Where a thing that moved came from.
  ctx.globalAlpha = 0.8;
  for (const e of scene.entries) {
    if (!e.ghost || e.item.x == null) continue;
    const now = scene.entries.find((x) => x.key === e.key && !x.ghost);
    if (!now || (now.item.x === e.item.x && now.item.y === e.item.y)) continue;
    ctx.strokeStyle = css('change');
    ctx.lineWidth = 1.2 * px;
    ctx.setLineDash([3 * px, 3 * px]);
    ctx.beginPath();
    ctx.moveTo(e.item.x, e.item.y);
    ctx.lineTo(now.item.x, now.item.y);
    ctx.stroke();
    ctx.setLineDash([]);
  }
}

// ---- the viewer --------------------------------------------------------------------------------------------

/** A canvas that shows scenes: drag to move, wheel to zoom, click on a change to choose it. */
export function createViewer(canvas, { onPick } = {}) {
  let scene = null, lit = null;
  let view = { x: 0, y: 0, k: 1 };
  let cancel = null;
  const redraw = () => { cancel?.(); cancel = nextFrame(() => { cancel = null; if (scene && canvas.clientWidth) paint(canvas, scene, view, lit, redraw); }); };

  /** Bring everything, or the entries with these keys, into view. */
  function fit(keys = null) {
    if (!scene) return;
    const board = scene.place.kind === 'board';
    const list = keys?.size ? scene.entries.filter((e) => keys.has(e.key)) : scene.entries;
    let box = join(list.map(entryBox));
    const shown = board && !keys?.size && (boardOf(scene.after, scene.place.id) || boardOf(scene.before, scene.place.id));
    if (shown?.outline?.length) box = join([boxOf(outlineOf(shown)), ...(box ? [box] : [])]);
    if (!box) return;
    const w = canvas.clientWidth || 600, h = canvas.clientHeight || 400;
    // A single thing is shown with what is around it.
    const pad = keys?.size ? (board ? 10 : 60) : board ? 2 : 20;
    const k = Math.min(w / (box.x2 - box.x1 + 2 * pad), h / (box.y2 - box.y1 + 2 * pad), board ? 60 : 4);
    view = { k, x: (box.x1 + box.x2) / 2 - w / 2 / k, y: (box.y1 + box.y2) / 2 - h / 2 / k };
    redraw();
  }

  const at = (e) => { const r = canvas.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    const [mx, my] = at(e);
    // As in the editors: a mouse wheel zooms, two fingers move.
    const wheelMouse = e.deltaX === 0 && Number.isInteger(e.deltaY) && Math.abs(e.deltaY) >= 50;
    if (e.ctrlKey || e.metaKey || wheelMouse) {
      const k = Math.max(0.05, Math.min(400, view.k * Math.exp(-e.deltaY * (e.ctrlKey && !wheelMouse ? 0.012 : 0.0016))));
      view = { k, x: view.x + mx / view.k - mx / k, y: view.y + my / view.k - my / k };
    } else view = { ...view, x: view.x + e.deltaX / view.k, y: view.y + e.deltaY / view.k };
    redraw();
  }, { passive: false });
  let drag = null;
  canvas.addEventListener('pointerdown', (e) => { drag = { from: at(e), view, moved: false }; canvas.setPointerCapture?.(e.pointerId); });
  canvas.addEventListener('pointermove', (e) => {
    if (!drag) return;
    const [x, y] = at(e);
    const dx = x - drag.from[0], dy = y - drag.from[1];
    if (!drag.moved && Math.hypot(dx, dy) < 4) return;
    drag.moved = true;
    view = { ...drag.view, x: drag.view.x - dx / view.k, y: drag.view.y - dy / view.k };
    redraw();
  });
  canvas.addEventListener('pointercancel', () => { drag = null; });
  canvas.addEventListener('pointerup', (e) => {
    const click = drag && !drag.moved;
    drag = null;
    if (!click || !scene) return;
    const [mx, my] = at(e);
    const x = view.x + mx / view.k, y = view.y + my / view.k, slack = 4 / view.k;
    const hits = scene.entries.filter((en) => en.key && G.inBox(entryBox(en), x, y, slack));
    // The smallest one: a part and not the zone it is in.
    const size = (en) => { const b = entryBox(en); return (b.x2 - b.x1) * (b.y2 - b.y1); };
    const hit = hits.sort((a, b) => size(a) - size(b))[0];
    if (hit) onPick?.(hit.key);
  });
  if (typeof ResizeObserver !== 'undefined') new ResizeObserver(redraw).observe(canvas);

  return {
    /** Show something else. The view stays when it is the same place. */
    show(next, chosen = null) {
      const moved = !scene || scene.place.kind !== next.place.kind || scene.place.id !== next.place.id;
      scene = { ...next, entries: sceneOf(next) };
      lit = chosen;
      if (moved) fit();
      redraw();
    },
    fit,
    redraw,
    get scene() { return scene; },
    get view() { return view; },
  };
}

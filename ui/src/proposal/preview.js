// What a proposal would change, drawn over the board or the sheet. Item keys are described in
// crates/electura-core/src/proposal.rs.

import { currentSheet } from '../store.js';
import * as M from '../board/model.js';
import { trackPoints } from '../board/route/arcs.js';
import { outlineOf } from '../board/shape.js';
import { labelBox, drawSymbol, partColors, theme } from '../render.js';
import { drawDrawings, drawingBox } from '../drawings.js';
import { partBox } from '../geom.js';

const LISTS = { c: 'components', t: 'tracks', v: 'vias', z: 'zones', k: 'keepouts', d: 'drawings' };
const SHEET_LISTS = ['parts', 'wires', 'labels', 'blocks', 'flags', 'texts', 'drawings'];

export const isBoardItem = (key) => /^[ctvzkd]:/.test(key) || ['board', 'outline', 'cutouts', 'stackup', 'rules'].includes(key);

/** The item behind a key: { kind, item } on the board, { kind, item, sheet } on a sheet, or null. */
export function itemOf(project, key) {
  const [prefix, id] = [key.slice(0, key.indexOf(':')), key.slice(key.indexOf(':') + 1)];
  if (key === 'outline') return project.board?.outline?.length ? { kind: 'outline', item: project.board } : null;
  if (LISTS[prefix]) {
    const item = (project.board?.[LISTS[prefix]] || []).find((x) => (prefix === 'c' ? x.ref : x.id) === id);
    return item ? { kind: LISTS[prefix], item } : null;
  }
  if (prefix !== 's') return null;
  const cut = id.indexOf('/');
  const sheet = project.sheets.find((s) => s.id === id.slice(0, cut));
  for (const kind of sheet ? SHEET_LISTS : []) {
    const item = (sheet[kind] || []).find((x) => x.id === id.slice(cut + 1));
    if (item) return { kind, item, sheet: sheet.id };
  }
  return null;
}

/** Where an item is, for bringing it into view: { x, y, sheet? }, or null. */
export function itemAt(project, key) {
  const hit = itemOf(project, key);
  if (!hit) return null;
  const { item, sheet } = hit;
  const pts = item.pts || item.outline;
  if (pts?.length) return { x: pts.reduce((s, p) => s + p[0], 0) / pts.length, y: pts.reduce((s, p) => s + p[1], 0) / pts.length, ...(sheet && { sheet }) };
  const x = item.x ?? item.x1 ?? item.cx, y = item.y ?? item.y1 ?? item.cy;
  return x == null ? null : { x, y, ...(sheet && { sheet }) };
}

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/** Walk over the items of the shown changes: fn(old hit or null, new hit or null, lit). */
function each({ proposal, base }, shown, fn) {
  for (const { change, lit } of shown) {
    for (const key of change.items) {
      const old = itemOf(base, key), now = itemOf(proposal.project, key);
      if ((old || now) && !same(old?.item, now?.item)) fn(old, now, lit);
    }
  }
}

function path(ctx, pts, closed = false) {
  ctx.beginPath();
  pts.forEach((p, i) => (i ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1])));
  if (closed) ctx.closePath();
  ctx.stroke();
}

function drawBoardItem(ctx, { kind, item }, project, px) {
  if (kind === 'tracks') { ctx.lineWidth = Math.max(item.width, 2 * px); return path(ctx, trackPoints(item)); }
  ctx.lineWidth = 2 * px;
  if (kind === 'components') {
    const b = M.footprintBox(project.footprints?.[item.footprint]);
    return path(ctx, [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]].map((p) => M.compXf(item, p[0], p[1])), true);
  }
  if (item.outline) return path(ctx, kind === 'outline' ? outlineOf(item) : item.outline, true);
  if (kind === 'vias') { ctx.beginPath(); ctx.arc(item.x, item.y, item.diameter / 2, 0, Math.PI * 2); return ctx.stroke(); }
  if (item.pts) path(ctx, item.pts, item.closed);
}

/** New places in the selection colour, joined to the old ones; what goes away dashed in red. */
export function drawBoardPreview(ctx, view, open, shown) {
  const { px, colors } = view;
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  each(open, shown, (old, now, lit) => {
    ctx.globalAlpha = lit ? 1 : 0.6;
    ctx.strokeStyle = lit ? colors.highlight : now ? colors.select : colors.error;
    if (!now) ctx.setLineDash([5 * px, 4 * px]);
    drawBoardItem(ctx, now || old, now ? open.proposal.project : open.base, px);
    if (old && now?.kind === 'components' && (old.item.x !== now.item.x || old.item.y !== now.item.y)) {
      ctx.lineWidth = px;
      ctx.setLineDash([3 * px, 3 * px]);
      path(ctx, [[old.item.x, old.item.y], [now.item.x, now.item.y]]);
    }
    ctx.setLineDash([]);
  });
}

function sheetBox({ kind, item }, project) {
  if (kind === 'parts') return partBox(item, project.symbols[item.symbol]);
  if (kind === 'labels') return labelBox(item);
  if (kind === 'blocks') return { x1: item.x, y1: item.y, x2: item.x + item.w, y2: item.y + item.h };
  if (kind === 'drawings') return drawingBox(item);
  return { x1: item.x - 4, y1: item.y - 4, x2: item.x + 4, y2: item.y + 4 };
}

export function drawSheetPreview(ctx, { px }, open, shown) {
  const here = currentSheet()?.id;
  each(open, shown, (old, now, lit) => {
    const hit = now || old;
    if (hit.sheet !== here) return;
    const project = now ? open.proposal.project : open.base;
    ctx.globalAlpha = lit ? 1 : 0.7;
    ctx.strokeStyle = lit ? theme.net : now ? theme.select : theme.error;
    ctx.lineWidth = 1.6 * px;
    if (hit.kind === 'wires') {
      ctx.lineWidth = 2.4 * px;
      return path(ctx, [[hit.item.x1, hit.item.y1], [hit.item.x2, hit.item.y2]]);
    }
    const symbol = now && hit.kind === 'parts' && project.symbols[hit.item.symbol];
    if (symbol) { ctx.save(); drawSymbol(ctx, symbol, hit.item, partColors(false)); ctx.restore(); }
    if (now && hit.kind === 'drawings') drawDrawings(ctx, [hit.item], { project, px });
    const b = sheetBox(hit, project);
    ctx.setLineDash(now ? [] : [5 * px, 4 * px]);
    ctx.strokeRect(b.x1 - 3 * px, b.y1 - 3 * px, b.x2 - b.x1 + 6 * px, b.y2 - b.y1 + 6 * px);
    ctx.setLineDash([]);
  });
}

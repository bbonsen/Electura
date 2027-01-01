// Drawings on a sheet: lines, shapes, text boxes, tables and pictures, and the notes. What is computed
// here is what crates/electura-core/src/drawing.rs computes, and the order in which it is painted that
// of crates/electura-plot/src/drawing.rs, so that screen and paper show the same.

import { call } from './core.js';
import { distToSegment } from './geom.js';
import { theme, FONT, textWidth } from './render.js';

/** Width of a line that does not say its own, and the size of a text that does not. */
export const LINE = 0.6;
export const SIZE = 5;
const LINE_PITCH = 1.17, NOTE_PITCH = 1.3, TEXT_SCALE = 1.38;
const HATCH = { alpha: 0.4, width: 0.5, pitch: 20 };

export const KIND_NAMES = { line: 'Line', curve: 'Line', rect: 'Rectangle', circle: 'Circle', arc: 'Arc', box: 'Text box', table: 'Table', picture: 'Picture' };

// ---- where it is ------------------------------------------------------------------------------------------

const sum = (list) => list.reduce((a, b) => a + b, 0);
const around = (pts) => pts.reduce((b, [x, y]) => ({ x1: Math.min(b.x1, x), y1: Math.min(b.y1, y), x2: Math.max(b.x2, x), y2: Math.max(b.y2, y) }), { x1: Infinity, y1: Infinity, x2: -Infinity, y2: -Infinity });

export function drawingBox(d) {
  if (d.t === 'line' && d.pts.length) return around(d.pts);
  if (d.t === 'curve' || d.t === 'arc') return around(outline(d));
  if (d.t === 'circle') return { x1: d.cx - d.r, y1: d.cy - d.r, x2: d.cx + d.r, y2: d.cy + d.r };
  if (d.t === 'table') return { x1: d.x, y1: d.y, x2: d.x + sum(d.cols), y2: d.y + sum(d.rows) };
  const { x = 0, y = 0, w = 0, h = 0 } = d;
  return { x1: Math.min(x, x + w), y1: Math.min(y, y + h), x2: Math.max(x, x + w), y2: Math.max(y, y + h) };
}

const cornerOf = (d) => Math.max(0, Math.min(d.r || 0, Math.abs(d.w) / 2, Math.abs(d.h) / 2));
const sweep = (a1, a2) => (((a2 - a1) % 360) + 360) % 360 || 360;

function arcPoints(cx, cy, r, a1, a2) {
  const angle = sweep(a1, a2), n = Math.max(1, Math.ceil(angle / 6));
  return Array.from({ length: n + 1 }, (_, i) => ((a1 + (angle * i) / n) * Math.PI) / 180).map((a) => [cx + r * Math.cos(a), cy + r * Math.sin(a)]);
}

/** The shape as points, curves in short pieces. */
function outline(d) {
  switch (d.t) {
    case 'line': return d.pts;
    case 'curve': {
      const [a, b, c, e] = d.pts;
      return Array.from({ length: 25 }, (_, i) => i / 24).map((t) => {
        const u = 1 - t;
        return [0, 1].map((k) => u * u * u * a[k] + 3 * u * u * t * b[k] + 3 * u * t * t * c[k] + t * t * t * e[k]);
      });
    }
    case 'circle': return arcPoints(d.cx, d.cy, d.r, 0, 360);
    case 'arc': return arcPoints(d.cx, d.cy, d.r, d.a1, d.a2);
    default: {
      const r = d.t === 'rect' ? cornerOf(d) : 0;
      const b = drawingBox(d);
      if (!r) return [[b.x1, b.y1], [b.x2, b.y1], [b.x2, b.y2], [b.x1, b.y2]];
      return [[b.x2 - r, b.y1 + r, 270], [b.x2 - r, b.y2 - r, 0], [b.x1 + r, b.y2 - r, 90], [b.x1 + r, b.y1 + r, 180]].flatMap(([x, y, from]) => arcPoints(x, y, r, from, from + 90));
    }
  }
}

const isOpen = (d) => (d.t === 'line' && !d.closed) || d.t === 'curve' || d.t === 'arc';
const filled = (d) => !!d.fill && d.fill !== 'none';

function within(pts, x, y) {
  let inside = false;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
    const [ax, ay] = pts[i], [bx, by] = pts[j];
    if ((ay > y) !== (by > y) && x < ((bx - ax) * (y - ay)) / (by - ay) + ax) inside = !inside;
  }
  return inside;
}

/** Whether a click at (x, y) is on it: on its line, or anywhere on one that covers what is behind it. */
export function onDrawing(d, x, y, tol) {
  const b = drawingBox(d);
  if (x < b.x1 - tol || x > b.x2 + tol || y < b.y1 - tol || y > b.y2 + tol) return false;
  if (d.t === 'box' || d.t === 'table' || d.t === 'picture') return true;
  const pts = outline(d);
  if (filled(d) && within(pts, x, y)) return true;
  const ends = isOpen(d) ? pts.length - 1 : pts.length;
  for (let i = 0; i < ends; i++) if (distToSegment(x, y, ...pts[i], ...pts[(i + 1) % pts.length]) < tol) return true;
  return false;
}

// ---- changing it -----------------------------------------------------------------------------------------

export function shiftDrawing(d, dx, dy) {
  if (d.pts) d.pts = d.pts.map(([x, y]) => [x + dx, y + dy]);
  else if (d.cx !== undefined) { d.cx += dx; d.cy += dy; } else { d.x += dx; d.y += dy; }
}

export const canTurn = (d) => d.t !== 'table' && d.t !== 'picture';
/** Text reads to the right or upward, never upside down. */
const turnText = (t) => { if (t.rot) delete t.rot; else t.rot = 270; };

/** Turn it clockwise by 90 degrees; `turn(x, y)` says where a point goes. Tables and pictures only move. */
export function turnDrawing(d, turn) {
  if (d.pts) { d.pts = d.pts.map(([x, y]) => turn(x, y)); return; }
  if (d.cx !== undefined) {
    [d.cx, d.cy] = turn(d.cx, d.cy);
    if (d.t === 'arc') { d.a1 = (d.a1 + 90) % 360; d.a2 = (d.a2 + 90) % 360; }
    return;
  }
  const b = drawingBox(d);
  const [x, y] = turn((b.x1 + b.x2) / 2, (b.y1 + b.y2) / 2);
  if (!canTurn(d)) return shiftDrawing(d, x - (b.x1 + b.x2) / 2, y - (b.y1 + b.y2) / 2);
  const w = b.y2 - b.y1, h = b.x2 - b.x1;
  Object.assign(d, { x: x - w / 2, y: y - h / 2, w, h });
  if (d.words) {
    turnText(d.words);
    const m = d.words.margins;
    if (m) d.words.margins = [m[3], m[0], m[1], m[2]];
  }
}

/** Turn a note: its middle goes where `turn` says, on the grid. */
export function turnNote(t, turn, snap) {
  const middle = () => { const b = noteBox(t); return [(b.x1 + b.x2) / 2, (b.y1 + b.y2) / 2]; };
  const [x, y] = turn(...middle());
  turnText(t);
  const now = middle();
  t.x = snap(t.x + x - now[0]);
  t.y = snap(t.y + y - now[1]);
}

/** The corner one can pull to change its size, or null. */
export const gripOf = (d) => (['rect', 'box', 'picture'].includes(d.t) ? { x: d.x + d.w, y: d.y + d.h } : null);

/** Pull that corner to a point. A picture keeps its shape: `ratio` is its height by its width. */
export function resizeDrawing(d, x, y, ratio) {
  d.w = Math.max(5, x - d.x);
  d.h = d.t === 'picture' ? d.w * ratio : Math.max(5, y - d.y);
}

// ---- text ------------------------------------------------------------------------------------------------

/** See WIDTHS in crates/electura-core/src/drawing.rs. */
const WIDTHS = [
  16, 10, 16, 21, 20, 24, 26, 10, 14, 14, 16, 26, 10, 26, 10, 22, 20, 20, 20, 20, 20, 20, 20, 20, 20, 20, 10, 10, 26, 26, 26, 18, 27, 18, 21, 21, 21, 19, 18,
  21, 22, 10, 16, 21, 17, 24, 22, 22, 21, 22, 21, 20, 16, 22, 18, 24, 20, 18, 20, 14, 14, 14, 12, 16, 8, 19, 19, 18, 19, 18, 12, 19, 19, 10, 10, 17, 11, 28, 19,
  19, 19, 19, 13, 17, 12, 19, 16, 22, 17, 16, 17, 14, 20, 14, 15,
];
const lengthOf = (word) => [...word].reduce((n, c) => n + (WIDTHS[c.codePointAt(0) - 32] ?? 21) / 21, 0);

const marginsOf = (w) => w.margins || Array(4).fill(((w.size ?? SIZE) / TEXT_SCALE) * 0.75 + LINE / 2);

/** The lines of a text in a frame of this size. A word that is too long stays whole. */
export function linesOf(words, w, h) {
  const [left, top, right, bottom] = marginsOf(words);
  const room = (words.rot ? h - top - bottom : w - left - right) / Math.max((words.size ?? SIZE) / TEXT_SCALE, 1e-6);
  const out = [];
  for (const paragraph of (words.text || '').split('\n')) {
    let line = '', used = 0;
    for (const word of paragraph.match(/[^ ]* |[^ ]+$/g) || []) {
      if (line.trim() && used + lengthOf(word.trimEnd()) > room) { out.push(line.trimEnd()); line = ''; used = 0; }
      line += word;
      used += lengthOf(word);
    }
    out.push(line.trimEnd());
  }
  return out;
}

const weight = (t) => (t.bold ? 700 : 400);
const isUp = (t) => (((t.rot || 0) % 180) + 180) % 180 === 90;

/** From the point of a text to the baseline of its first line. */
const firstLine = (valign, size, rest) => (valign === 'middle' ? 0.33 * size - rest / 2 : valign === 'end' ? -0.1 * size - rest : 0.76 * size);

function write(ctx, x, y, lines, t, pitch, color) {
  const size = t.size ?? SIZE;
  ctx.save();
  ctx.translate(x, y);
  if (isUp(t)) ctx.rotate(-Math.PI / 2);
  ctx.font = `${t.italic ? 'italic ' : ''}${weight(t)} ${size}px ${FONT}`;
  ctx.fillStyle = color;
  ctx.textAlign = { middle: 'center', end: 'right' }[t.align] || 'left';
  ctx.textBaseline = 'alphabetic';
  const first = firstLine(t.valign, size, pitch * size * (lines.length - 1));
  lines.forEach((line, i) => { if (line.trim()) ctx.fillText(line, 0, first + i * pitch * size); });
  ctx.restore();
}

const pitchOf = (t) => t.lineHeight || NOTE_PITCH;

/** The area a note takes. */
export function noteBox(t) {
  const size = t.size ?? SIZE, lines = (t.text || '').split('\n');
  const w = Math.max(...lines.map((l) => textWidth(l, size, weight(t))), 4), h = (1 + (lines.length - 1) * pitchOf(t)) * size;
  const along = { middle: -w / 2, end: -w }[t.align] || 0, across = { middle: -h / 2, end: -h }[t.valign] || 0;
  // Upward, the line begins below.
  if (isUp(t)) return { x1: t.x + across, y1: t.y - along - w, x2: t.x + across + h, y2: t.y - along };
  return { x1: t.x + along, y1: t.y + across, x2: t.x + along + w, y2: t.y + across + h };
}

/** `color` in place of its own, for what is selected or marked. */
export function drawNote(ctx, t, color = null) {
  write(ctx, t.x, t.y, (t.text || '').split('\n'), t, pitchOf(t), color || ink(t.color) || theme.note);
}

// ---- colours ---------------------------------------------------------------------------------------------

const rgb = (text) => { const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})?$/i.exec(text || ''); return m && m.slice(1).map((d) => parseInt(d ?? 'ff', 16)); };
const light = ([r, g, b]) => { const f = (v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4); return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b); };
const isDark = () => { const bg = rgb(theme.bg); return !!bg && light(bg) < 0.2; };
/** The same hue, as dark as it was light. */
function turned([r, g, b, a]) {
  const by = 255 - Math.max(r, g, b) - Math.min(r, g, b);
  return `rgba(${r + by}, ${g + by}, ${b + by}, ${a / 255})`;
}
const css = ([r, g, b, a]) => `rgba(${r}, ${g}, ${b}, ${a / 255})`;

/** Colours are chosen for white paper. On a dark sheet, black lines become light and light areas dark. */
function ink(text) {
  const c = rgb(text);
  return c && (isDark() && light(c) < 0.12 ? turned(c) : css(c));
}
function area(text) {
  const c = rgb(text);
  return c && (isDark() && light(c) > 0.3 ? turned(c) : css(c));
}

// ---- pictures -------------------------------------------------------------------------------------------

/** What came of a picture, by its data: { image } once it can be shown, { bad } when it never will. */
const pictures = new Map();

/**
 * The image of a picture of the project. It is data from others: the core first looks whether it is a
 * PNG or JPEG of a sensible size and gives back only what makes up the picture.
 */
function imageOf(picture, ready) {
  if (typeof picture?.data !== 'string') return { bad: true };
  let known = pictures.get(picture.data);
  if (known) { if (!known.image && !known.bad) known.ready.add(ready); return known; }
  known = { image: null, bad: false, ready: new Set([ready]) };
  if (pictures.size >= 100) pictures.delete(pictures.keys().next().value);
  pictures.set(picture.data, known);
  const done = (what) => { Object.assign(known, what); for (const fn of known.ready) fn?.(); known.ready.clear(); };
  try {
    const { kind, data } = call('picture.read', { picture: { kind: picture.kind, data: picture.data } });
    const image = new Image();
    image.onload = () => done({ image });
    image.onerror = () => done({ bad: true });
    image.src = `data:image/${kind === 'jpeg' ? 'jpeg' : 'png'};base64,${data}`;
  } catch {
    known.bad = true;
  }
  return known;
}

function drawPicture(ctx, d, { project, px, ready }, color) {
  const b = drawingBox(d), w = b.x2 - b.x1, h = b.y2 - b.y1;
  const { image, bad } = imageOf(project?.pictures?.[d.picture], ready);
  if (image) {
    // Black lines on nothing would be lost on a dark sheet.
    if (isDark()) { ctx.fillStyle = '#ffffff'; ctx.fillRect(b.x1, b.y1, w, h); }
    ctx.drawImage(image, b.x1, b.y1, w, h);
  }
  if (!bad && !color) return;
  ctx.strokeStyle = color || theme.note;
  ctx.lineWidth = Math.max(LINE, px);
  ctx.strokeRect(b.x1, b.y1, w, h);
  if (bad) write(ctx, b.x1 + w / 2, b.y1 + h / 2, ['picture missing'], { align: 'middle', valign: 'middle' }, 1, color || theme.note);
}

// ---- tables ---------------------------------------------------------------------------------------------

const spanOf = (cell) => cell?.span || [1, 1];

/** The cells that show, each with its frame: [cell, { x, y, w, h }]. */
function cellsOf(t) {
  const n = Math.max(1, t.cols.length), out = [];
  t.cells.forEach((cell, i) => {
    const row = Math.floor(i / n), col = i % n, [wide, high] = spanOf(cell);
    if (!wide || !high || row >= t.rows.length) return;
    out.push([cell, { x: t.x + sum(t.cols.slice(0, col)), y: t.y + sum(t.rows.slice(0, row)), w: sum(t.cols.slice(col, col + wide)), h: sum(t.rows.slice(row, row + high)) }]);
  });
  return out;
}

/** The lines of a table: [{ from, to, inner }], `inner` for those between the cells. */
export function tableLines(t) {
  const nc = t.cols.length, nr = t.rows.length, out = [];
  const along = (start, list) => list.reduce((v, d) => [...v, v.at(-1) + d], [start]);
  const xs = along(t.x, t.cols), ys = along(t.y, t.rows);
  const owner = Array(nc * nr).fill(-1);
  t.cells.forEach((cell, i) => {
    const [wide, high] = spanOf(cell), row = Math.floor(i / nc), col = i % nc;
    for (let r = row; r < Math.min(nr, row + high); r++) for (let c = col; c < Math.min(nc, col + wide); c++) owner[r * nc + c] = i;
  });
  const shown = (r, c) => (owner[r * nc + c] < 0 ? r * nc + c : owner[r * nc + c]);
  // Pieces in a row are one line, so that its dashes go on.
  const add = (from, to, inner) => {
    const last = out.at(-1);
    if (last && last.inner === inner && last.to[0] === from[0] && last.to[1] === from[1] && (last.from[0] === from[0]) === (from[0] === to[0])) last.to = to;
    else out.push({ from, to, inner });
  };
  for (let r = 1; r < nr; r++) {
    const header = r === 1 && !!t.header;
    if (header || t.rowLines) for (let c = 0; c < nc; c++) if (shown(r - 1, c) !== shown(r, c)) add([xs[c], ys[r]], [xs[c + 1], ys[r]], !header);
  }
  if (t.colLines) for (let c = 1; c < nc; c++) for (let r = 0; r < nr; r++) if (shown(r, c - 1) !== shown(r, c)) add([xs[c], ys[r]], [xs[c], ys[r + 1]], !(r === 0 && t.header));
  if (t.border && nc && nr) {
    const [l, p, r, b] = [xs[0], ys[0], xs[nc], ys[nr]];
    for (const [from, to] of [[[l, p], [r, p]], [[r, p], [r, b]], [[r, b], [l, b]], [[l, b], [l, p]]]) out.push({ from, to, inner: false });
  }
  return out;
}

// ---- painting -------------------------------------------------------------------------------------------

const DASHES = { dash: [11, 4], dot: [0.2, 4], dashDot: [11, 4, 0.2, 4], dashDotDot: [11, 4, 0.2, 4, 0.2, 4] };

function trace(ctx, pts, closed) {
  ctx.beginPath();
  pts.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
  if (closed) ctx.closePath();
}

/** Draw the path with a pen: { width, dash, color }. */
function stroke(ctx, pen, px, color) {
  const width = pen.width ?? LINE;
  if (!(width > 0)) return;
  // What is marked as gone is dashed already.
  const dashes = ctx.getLineDash?.() || [];
  ctx.strokeStyle = color || ink(pen.color) || theme.note;
  ctx.lineWidth = Math.max(width, px);
  if (DASHES[pen.dash] && !dashes.length) ctx.setLineDash(DASHES[pen.dash].map((d) => d * Math.max(width, 0.1)));
  ctx.stroke();
  ctx.setLineDash(dashes);
}

/** The lines that fill an area: where x + way * y is a multiple of the pitch, all over the sheet. */
export function hatchLines(pts, fill) {
  const ways = { hatch: [1], hatchBack: [-1], hatchCross: [1, -1] }[fill] || [];
  const pitch = HATCH.pitch * (fill === 'hatchCross' ? Math.SQRT2 : 1), out = [];
  for (const way of ways) {
    const values = pts.map(([x, y]) => x + way * y), lo = Math.min(...values), hi = Math.max(...values);
    if (!isFinite(hi - lo) || (hi - lo) / pitch > 5000) continue;
    for (let c = Math.ceil(lo / pitch) * pitch; c <= hi; c += pitch) {
      const cuts = [];
      pts.forEach((a, i) => {
        const b = pts[(i + 1) % pts.length], va = values[i] - c, vb = values[(i + 1) % pts.length] - c;
        if ((va < 0) !== (vb < 0)) { const t = va / (va - vb); cuts.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]); }
      });
      cuts.sort((p, q) => p[0] - q[0]);
      for (let i = 0; i + 1 < cuts.length; i += 2) if (cuts[i + 1][0] - cuts[i][0] > 1e-6) out.push([cuts[i], cuts[i + 1]]);
    }
  }
  return out;
}

const frameOf = ({ x, y, w, h }) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];

/** An area in a colour of its own goes behind every line. */
function behind(ctx, pts, x) {
  const color = x.fill === 'body' ? theme.body : x.fill === 'solid' ? area(x.fillColor) : null;
  if (!color) return;
  trace(ctx, pts, true);
  ctx.fillStyle = color;
  ctx.fill();
}

/** An area in the colour of its line, or hatched in it. */
function inFront(ctx, pts, x, pen, px, color) {
  if (!filled(x)) return;
  const c = color || ink(pen.color) || theme.note;
  if (x.fill === 'solid' && !rgb(x.fillColor)) { trace(ctx, pts, true); ctx.fillStyle = c; ctx.fill(); }
  const lines = hatchLines(pts, x.fill);
  if (!lines.length) return;
  ctx.save();
  ctx.globalAlpha *= HATCH.alpha;
  ctx.strokeStyle = c;
  ctx.lineWidth = Math.max(HATCH.width, px);
  ctx.beginPath();
  for (const [a, b] of lines) { ctx.moveTo(...a); ctx.lineTo(...b); }
  ctx.stroke();
  ctx.restore();
}

function drawWords(ctx, words, { x, y, w, h }, px, color) {
  if (!words?.text || (words.size ?? SIZE) < 2 * px) return;
  const [left, top, right, bottom] = marginsOf(words);
  const place = (a, from, to) => (a === 'middle' ? (from + to) / 2 : a === 'end' ? to : from);
  const [l, t, r, b] = [x + left, y + top, x + w - right, y + h - bottom];
  // Upward, a line starts at the bottom and the first line is at the left.
  const at = isUp(words) ? [place(words.valign, l, r), place(words.align, b, t)] : [place(words.align, l, r), place(words.valign, t, b)];
  write(ctx, ...at, linesOf(words, w, h), words, LINE_PITCH, color || ink(words.color) || theme.note);
}

/**
 * Paint drawings in the order KiCad has: the pictures, then areas, then lines and text.
 * `view` is { project, px, ready }: whose pictures they are, the size of a pixel, and what to call when
 * a picture has been read. `colorOf(d)` gives a colour in place of its own, for what is selected.
 */
export function drawDrawings(ctx, list, view, colorOf = () => null) {
  const { px } = view;
  const rest = list.filter((d) => d.t !== 'picture');
  ctx.save();
  ctx.lineCap = ctx.lineJoin = 'round';
  for (const d of list) if (d.t === 'picture') drawPicture(ctx, d, view, colorOf(d));
  for (const d of rest) {
    if (d.t === 'table') for (const [cell, frame] of cellsOf(d)) behind(ctx, frameOf(frame), cell);
    else if (filled(d)) behind(ctx, outline(d), d);
  }
  for (const d of rest) {
    const color = colorOf(d);
    if (d.t === 'table') {
      const cells = cellsOf(d);
      for (const [cell, frame] of cells) inFront(ctx, frameOf(frame), cell, d, px, color);
      const lines = tableLines(d);
      for (const { from, to, inner } of lines) { trace(ctx, [from, to]); stroke(ctx, inner && d.inner ? d.inner : d, px, color); }
      if (color && !lines.length) { trace(ctx, outline(d), true); stroke(ctx, {}, px, color); }
      for (const [cell, frame] of cells) drawWords(ctx, cell, frame, px, color);
      continue;
    }
    const pts = outline(d);
    inFront(ctx, pts, d, d, px, color);
    trace(ctx, pts, !isOpen(d));
    // A frame without a line shows while it is selected.
    stroke(ctx, color && d.width === 0 ? {} : d, px, color);
    if (d.t === 'box') drawWords(ctx, d.words, d, px, color);
  }
  ctx.restore();
}

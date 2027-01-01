// The graph: curves over time, a swept value or frequency, with cursors. What it shows comes from
// outside; it knows only numbers, names and colours.

import { h } from '../../ui.js';
import { nextFrame } from '../../frame.js';
import { scaleFor, show } from './units.js';

/** Colours of the curves, in the order they are given out. Made to be told apart by everyone. */
const COLOURS = {
  light: ['#257de0', '#f47230', '#00b894', '#f2a600', '#ee7fac', '#008a17', '#6a4ce2', '#ec4647'],
  dark: ['#338ced', '#e76624', '#00a888', '#d28e05', '#e24d8b', '#0aac23', '#9887ef', '#eb6263'],
};
export const MOST = COLOURS.light.length;
export const colour = (slot) => COLOURS[document.documentElement.dataset.theme === 'light' ? 'light' : 'dark'][slot % MOST];

/** Round values between two ends, at most `count` of them. */
export function ticks(least, most, count) {
  const range = most - least;
  if (!(range > 0) || count < 1) return [];
  const ten = 10 ** Math.floor(Math.log10(range / count));
  const step = ten * [1, 2, 5, 10].find((f) => range / (ten * f) <= count);
  const out = [];
  for (let i = Math.ceil(least / step - 1e-9); i * step <= most + step * 1e-9; i++) out.push(Number((i * step).toPrecision(10)));
  return out;
}
/** Powers of ten, and 2 and 5 between them when there are few. */
export function decades(least, most) {
  const a = Math.floor(Math.log10(least)), b = Math.ceil(Math.log10(most)), out = [];
  for (let e = a; e <= b; e++) for (const f of b - a > 2 ? [1] : [1, 2, 5]) out.push(Number((f * 10 ** e).toPrecision(6)));
  return out.filter((v) => v >= least * 0.9999 && v <= most * 1.0001);
}

/** Index of the last value that is not above `at`. */
function before(xs, at) {
  let a = 0, b = xs.length - 1;
  while (a < b) { const m = (a + b + 1) >> 1; if (xs[m] <= at) a = m; else b = m - 1; }
  return a;
}
/** The value of a curve at a place, on the line between its points. */
export function valueAt(xs, ys, at, log = false) {
  if (!(at >= Math.min(xs[0], xs.at(-1)) && at <= Math.max(xs[0], xs.at(-1)))) return null;
  const up = xs.at(-1) >= xs[0];
  const i = up ? before(xs, at) : xs.findIndex((x) => x <= at) - 1;
  if (i < 0) return ys[0];
  if (i >= xs.length - 1) return ys.at(-1);
  const f = (x) => (log ? Math.log(x) : x), d = f(xs[i + 1]) - f(xs[i]);
  return d ? ys[i] + ((ys[i + 1] - ys[i]) * (f(at) - f(xs[i]))) / d : ys[i];
}

const LEFT = 62, RIGHT = 12, TOP = 8, BOTTOM = 24, GAP = 12;

/**
 * `new Graph({ changed })`; then `set(data)` with { x: { label, unit, log, values }, curves: [{ id,
 * name, unit, values, slot }] }. Curves with the same unit share a field with an axis of its own.
 * `changed()` is called when a cursor or the pointer moves.
 */
export class Graph {
  constructor({ changed }) {
    Object.assign(this, { changed, data: null, range: null, a: null, b: null, here: null, drag: null, queued: false });
    this.canvas = h('canvas', { tabIndex: 0, role: 'img', 'aria-label': 'Graph of the signals. The values are in the table beside it. Arrow keys move the cursor.' });
    this.el = h('div', { class: 'sim-plot' }, this.canvas);
    const on = (type, fn, options) => this.canvas.addEventListener(type, fn, options);
    on('pointerdown', (e) => this.down(e));
    on('pointermove', (e) => this.move(e));
    on('pointerup', (e) => this.up(e));
    on('pointerleave', () => { if (!this.drag) { this.here = null; this.tell(); } });
    on('dblclick', () => this.whole());
    on('wheel', (e) => this.wheel(e), { passive: false });
    on('keydown', (e) => this.key(e));
    if (globalThis.ResizeObserver) new ResizeObserver(() => this.draw()).observe(this.el);
  }

  set(data) {
    const was = this.data?.x;
    this.data = data;
    // Another run over the same stretch keeps the zoom.
    if (!data || !was || was.unit !== data.x.unit || was.log !== data.x.log || was.label !== data.x.label || was.values.at(-1) !== data.x.values.at(-1)) Object.assign(this, { range: null, a: null, b: null });
    this.draw();
  }

  get ends() {
    const xs = this.data.x.values;
    return [Math.min(xs[0], xs.at(-1)), Math.max(xs[0], xs.at(-1))];
  }
  get seen() { return this.range || this.ends; }
  get log() { return this.data.x.log; }
  get width() { return this.canvas.clientWidth; }
  toX(px) {
    const [a, b] = this.seen, t = (px - LEFT) / Math.max(1, this.width - LEFT - RIGHT);
    return this.log ? a * (b / a) ** t : a + (b - a) * t;
  }
  toPx(x) {
    const [a, b] = this.seen;
    return LEFT + (this.width - LEFT - RIGHT) * (this.log ? Math.log(x / a) / Math.log(b / a) : (x - a) / (b - a));
  }
  inside(x) { const [a, b] = this.ends; return Math.min(b, Math.max(a, x)); }

  tell() { this.changed?.(); this.draw(); }
  whole() { this.range = null; this.draw(); }
  zoom(factor, at = null) {
    if (!this.data) return;
    const f = this.log ? Math.log : (v) => v, g = this.log ? Math.exp : (v) => v;
    const [a, b] = this.seen.map(f), [lo, hi] = this.ends.map(f);
    const c = at === null ? (a + b) / 2 : f(at);
    if ((b - a) * factor < (hi - lo) * 1e-6) return;
    const next = [Math.max(lo, c - (c - a) * factor), Math.min(hi, c + (b - c) * factor)];
    this.range = next[0] <= lo && next[1] >= hi ? null : next.map(g);
    this.draw();
  }
  pan(px) {
    if (!this.range) return;
    const f = this.log ? Math.log : (v) => v, g = this.log ? Math.exp : (v) => v;
    const [a, b] = this.seen.map(f), [lo, hi] = this.ends.map(f);
    const d = Math.min(hi - b, Math.max(lo - a, (px / Math.max(1, this.width - LEFT - RIGHT)) * (b - a)));
    this.range = [g(a + d), g(b + d)];
    this.draw();
  }
  clear() { Object.assign(this, { a: null, b: null }); this.tell(); }

  spot(e) { const r = this.canvas.getBoundingClientRect(); return e.clientX - r.left; }
  down(e) {
    if (!this.data || e.button !== 0) return;
    const px = this.spot(e);
    const held = ['a', 'b'].find((c) => this[c] !== null && Math.abs(this.toPx(this[c]) - px) < 6);
    this.drag = { from: px, to: px, held: held || null };
    this.canvas.setPointerCapture?.(e.pointerId);
  }
  move(e) {
    if (!this.data) return;
    const px = this.spot(e);
    if (this.drag) {
      this.drag.to = px;
      if (this.drag.held) this[this.drag.held] = this.inside(this.toX(px));
    }
    this.canvas.style.cursor = this.drag?.held || ['a', 'b'].some((c) => this[c] !== null && Math.abs(this.toPx(this[c]) - px) < 6) ? 'ew-resize' : 'crosshair';
    this.here = px >= LEFT && px <= this.width - RIGHT ? this.inside(this.toX(px)) : null;
    this.tell();
  }
  up(e) {
    const d = this.drag;
    this.drag = null;
    if (!d || !this.data) return;
    if (!d.held) {
      const [a, b] = [d.from, d.to].sort((p, q) => p - q).map((p) => this.inside(this.toX(Math.max(LEFT, p))));
      if (Math.abs(d.from - d.to) < 4) this[e.shiftKey ? 'b' : 'a'] = this.inside(this.toX(d.from));
      else if (b > a) this.range = [a, b];
    }
    this.tell();
  }
  wheel(e) {
    if (!this.data) return;
    e.preventDefault();
    if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) this.pan(e.deltaX);
    else this.zoom(Math.exp(Math.max(-60, Math.min(60, e.deltaY)) * 0.006), this.inside(this.toX(this.spot(e))));
  }
  key(e) {
    if (!this.data) return;
    const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (step) {
      const c = e.altKey ? 'b' : 'a';
      const [a, b] = this.seen;
      this[c] = this[c] === null ? (this.log ? Math.sqrt(a * b) : (a + b) / 2) : this.inside(this.toX(this.toPx(this[c]) + step * (e.shiftKey ? 20 : 2)));
      this.tell();
    } else if (e.key === '+' || e.key === '=') this.zoom(0.6);
    else if (e.key === '-') this.zoom(1 / 0.6);
    else if (e.key === '0') this.whole();
    else if (e.key === 'Escape') this.clear();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  draw() {
    if (this.queued) return;
    this.queued = true;
    nextFrame(() => { this.queued = false; this.paint(); });
  }

  paint() {
    const { canvas, data } = this;
    const w = canvas.clientWidth, height = canvas.clientHeight, dpr = window.devicePixelRatio || 1;
    if (!w || !height) return;
    if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
    if (canvas.height !== Math.round(height * dpr)) canvas.height = Math.round(height * dpr);
    const ctx = canvas.getContext('2d');
    const css = getComputedStyle(document.documentElement), ink = (n) => css.getPropertyValue(n).trim();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, height);
    if (!data?.curves.length) return;
    ctx.font = '11px ' + ink('--font');
    ctx.lineWidth = 1;
    const units = [...new Set(data.curves.map((c) => c.unit))];
    const each = (height - TOP - BOTTOM - GAP * (units.length - 1)) / units.length;
    const xs = data.x.values, right = w - RIGHT, [x0, x1] = this.seen;
    const count = Math.max(2, Math.floor((right - LEFT) / 90));
    const xt = this.log && x1 / x0 > 5 ? decades(x0, x1) : ticks(x0, x1, count);
    const xScale = this.log ? null : scaleFor(Math.max(Math.abs(x0), Math.abs(x1)), data.x.unit);
    units.forEach((unit, row) => {
      const top = TOP + row * (each + GAP), bottom = top + each;
      const mine = data.curves.filter((c) => c.unit === unit);
      let lo = Infinity, hi = -Infinity;
      for (const c of mine) {
        for (let i = 0; i < xs.length; i++) if (xs[i] >= x0 && xs[i] <= x1) { lo = Math.min(lo, c.values[i]); hi = Math.max(hi, c.values[i]); }
        for (const x of [x0, x1]) { const v = valueAt(xs, c.values, x, this.log); if (v !== null) { lo = Math.min(lo, v); hi = Math.max(hi, v); } }
      }
      if (!(hi >= lo)) return;
      // Where nothing gets through the decibels have no end.
      if (unit === 'dB') lo = Math.max(lo, Math.min(hi, 0) - 160);
      // A straight line stays in the middle, and noise does not fill the height.
      const room = Math.max((hi - lo) * 0.06, Math.abs(hi + lo) * 1e-4, 1e-15);
      [lo, hi] = [lo - room, hi + room];
      const y = (v) => bottom - ((v - lo) / (hi - lo)) * each;
      const scale = scaleFor(Math.max(Math.abs(lo), Math.abs(hi)), unit);
      ctx.strokeStyle = ink('--border');
      ctx.fillStyle = ink('--muted');
      ctx.textAlign = 'right';
      ctx.textBaseline = 'middle';
      const names = ticks(lo, hi, Math.max(1, Math.floor(each / 26)));
      for (const v of names) {
        const at = Math.round(y(v)) + 0.5;
        ctx.beginPath(); ctx.moveTo(LEFT, at); ctx.lineTo(right, at); ctx.stroke();
        ctx.fillText(Number((v / scale[1]).toPrecision(6)).toString().replace('-', '−'), LEFT - 6, at);
      }
      for (const v of xt) { const at = Math.round(this.toPx(v)) + 0.5; ctx.beginPath(); ctx.moveTo(at, top); ctx.lineTo(at, bottom); ctx.stroke(); }
      ctx.textAlign = 'left';
      ctx.textBaseline = 'top';
      ctx.fillText(scale[0] + unit, 4, top);
      ctx.save();
      ctx.beginPath(); ctx.rect(LEFT, top, right - LEFT, each); ctx.clip();
      ctx.lineWidth = 2;
      ctx.lineJoin = 'round';
      for (const c of mine) {
        ctx.strokeStyle = colour(c.slot);
        ctx.setLineDash(c.dashed ? [5, 4] : []);
        ctx.beginPath();
        let begun = false;
        for (let i = 0; i < xs.length; i++) {
          // One point on either side of what is seen, so that the line goes on to the edge.
          if ((xs[i + 1] ?? xs[i]) < x0 && xs[i] < x0 && (xs[i + 1] ?? -Infinity) < x0) continue;
          if (xs[i] > x1 && (xs[i - 1] ?? Infinity) > x1) continue;
          const px = this.toPx(Math.max(xs[i], this.log ? 1e-30 : -Infinity)), py = y(c.values[i]);
          if (begun) ctx.lineTo(px, py); else ctx.moveTo(px, py);
          begun = true;
        }
        ctx.stroke();
      }
      ctx.setLineDash([]);
      ctx.restore();
      ctx.lineWidth = 1;
    });
    const bottom = height - BOTTOM;
    ctx.fillStyle = ink('--muted');
    ctx.textBaseline = 'top';
    let free = -Infinity;
    for (const v of xt) {
      const text = xScale ? Number((v / xScale[1]).toPrecision(8)).toString().replace('-', '−') : show(v, data.x.unit, 3);
      const at = this.toPx(v), half = ctx.measureText(text).width / 2;
      const left = Math.min(right - half * 2, Math.max(LEFT, at - half));
      if (left < free) continue;
      ctx.textAlign = 'left';
      ctx.fillText(text, left, bottom + 5);
      free = left + half * 2 + 10;
    }
    ctx.textAlign = 'left';
    ctx.fillText(xScale ? xScale[0] + data.x.unit : '', 4, bottom + 5);
    if (this.drag && !this.drag.held && Math.abs(this.drag.from - this.drag.to) >= 4) {
      ctx.globalAlpha = 0.18;
      ctx.fillStyle = ink('--accent');
      ctx.fillRect(Math.min(this.drag.from, this.drag.to), TOP, Math.abs(this.drag.from - this.drag.to), bottom - TOP);
      ctx.globalAlpha = 1;
    }
    const line = (x, name) => {
      if (x === null) return;
      const at = Math.round(this.toPx(x)) + 0.5;
      if (at < LEFT || at > right + 1) return;
      ctx.strokeStyle = name ? ink('--text') : ink('--muted');
      ctx.setLineDash(name ? [] : [3, 3]);
      ctx.beginPath(); ctx.moveTo(at, TOP); ctx.lineTo(at, bottom); ctx.stroke();
      ctx.setLineDash([]);
      if (!name) return;
      const left = Math.min(at, right - 14);
      ctx.fillStyle = ink('--text');
      ctx.fillRect(left, TOP, 14, 14);
      ctx.fillStyle = ink('--panel');
      ctx.textBaseline = 'middle';
      ctx.fillText(name, left + 3.5, TOP + 7.5);
      ctx.textBaseline = 'top';
    };
    if (!this.drag) line(this.here, '');
    line(this.a, 'A');
    line(this.b, 'B');
  }
}

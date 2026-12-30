// The drawing surface the symbol and footprint editors share: view, grid, selection, dragging,
// handles, drawing tools, undo. What is on it comes from an adapter:
//
//   keys(doc)                    every item, bottom first
//   item(doc, key)               the item behind a key, or undefined
//   box(item, key), hit(item, key, x, y, slack), anchor(item, key)
//   move(item, key, dx, dy), rotate(item, key, cx, cy), mirror(item, key, cx)
//   handles(item, key), dragHandle(item, key, id, x, y) -> id
//   remove(doc, keys), copy(doc, key) -> key of the copy
//   place(doc, tool, x, y) -> key       tools that need one click
//   shape(doc, tool, graphic) -> key    drawing tools
//   snap(tool, keys) -> smallest grid step allowed, or 0
//   draw(ctx, surface, px)              everything below the selection
//   drawSelected(ctx, item, key, px), drawGhost(ctx, surface, x, y, px)
//   colors() -> { bg, grid, select, axis }

import { nextFrame } from '../frame.js';
import { arcThrough, joinBoxes } from './shapes.js';
import { tidy } from '../board/pads.js';

const CLICK_SLOP = 4;
const DRAW_TOOLS = new Set(['line', 'rect', 'circle', 'arc', 'polygon']);

export class Surface {
  constructor(canvas, adapter, { grid = 0.1, maxZoom = 2000, minZoom = 1 } = {}) {
    Object.assign(this, { canvas, adapter, grid, maxZoom, minZoom });
    this.view = { x: 0, y: 0, k: 20 };
    this.listeners = {};
    this.reset({});
    canvas.tabIndex = 0;
    canvas.addEventListener('pointerdown', (e) => this.down(e));
    canvas.addEventListener('pointermove', (e) => this.move(e));
    canvas.addEventListener('pointerup', (e) => this.up(e));
    canvas.addEventListener('pointercancel', () => this.abort());
    canvas.addEventListener('pointerleave', () => { this.cursor = null; this.redraw(); });
    canvas.addEventListener('dblclick', (e) => this.finish(e));
    canvas.addEventListener('contextmenu', (e) => { e.preventDefault(); this.finish(e); });
    canvas.addEventListener('wheel', (e) => this.wheel(e), { passive: false });
    this.observer = new ResizeObserver(() => this.redraw());
    this.observer.observe(canvas);
  }

  /** Start with a document: nothing selected, nothing to undo. */
  reset(doc) {
    this.doc = doc;
    this.undoStack = [];
    this.redoStack = [];
    this.selection = new Set();
    this.tool = 'select';
    this.draft = null;
    this.gesture = null;
    this.saved = JSON.stringify(doc);
    this.emit('selection');
    this.emit('tool');
    this.emit('change');
  }

  on(name, fn) { (this.listeners[name] ||= []).push(fn); }
  emit(name) { for (const fn of this.listeners[name] || []) fn(); this.redraw(); }
  get dirty() { return JSON.stringify(this.doc) !== this.saved; }

  // ---- changes -------------------------------------------------------------------------------------

  /** Change the document as one undo step. */
  edit(fn) {
    const before = JSON.stringify(this.doc);
    const result = fn(this.doc);
    this.record(before);
    return result;
  }
  record(before) {
    if (JSON.stringify(this.doc) === before) return;
    this.undoStack.push(before);
    if (this.undoStack.length > 200) this.undoStack.shift();
    this.redoStack = [];
    this.prune();
    this.emit('change');
  }
  step(from, to) {
    if (!from.length || this.gesture) return;
    to.push(JSON.stringify(this.doc));
    this.doc = JSON.parse(from.pop());
    this.draft = null;
    this.prune();
    this.emit('selection');
    this.emit('change');
  }
  undo() { this.step(this.undoStack, this.redoStack); }
  redo() { this.step(this.redoStack, this.undoStack); }

  // ---- selection --------------------------------------------------------------------------------------

  item(key) { return this.adapter.item(this.doc, key); }
  get selected() { return [...this.selection].map((key) => ({ key, item: this.item(key) })).filter((s) => s.item); }
  select(keys) { this.selection = new Set([...keys].filter((k) => this.item(k))); this.emit('selection'); }
  prune() { for (const key of this.selection) if (!this.item(key)) this.selection.delete(key); }
  selectAll() { this.select(this.adapter.keys(this.doc)); }

  remove() {
    if (!this.selection.size) return;
    const keys = [...this.selection];
    this.selection.clear();
    this.edit((d) => this.adapter.remove(d, keys));
    this.emit('selection');
  }
  center() {
    const b = joinBoxes(this.selected.map((s) => this.adapter.box(s.item, s.key)));
    const g = this.stepFor([...this.selection]);
    return [Math.round((b[0] + b[2]) / 2 / g) * g, Math.round((b[1] + b[3]) / 2 / g) * g];
  }
  rotate() {
    if (!this.selection.size) { this.adapter.turnGhost?.(); return this.redraw(); }
    const sel = this.selected;
    const [cx, cy] = sel.length === 1 ? this.adapter.anchor(sel[0].item, sel[0].key) : this.center();
    this.edit(() => { for (const s of this.selected) this.adapter.rotate(s.item, s.key, cx, cy); });
  }
  mirror() {
    if (!this.selection.size) return;
    const [cx] = this.center();
    this.edit(() => { for (const s of this.selected) this.adapter.mirror(s.item, s.key, cx); });
  }
  nudge(dx, dy) {
    const g = this.stepFor([...this.selection]);
    this.edit(() => { for (const s of this.selected) this.adapter.move(s.item, s.key, dx * g, dy * g); });
  }
  /** Copies of the selection, each `dx`, `dy` further than the last. */
  repeat(count, dx, dy) {
    const keys = [...this.selection];
    const made = this.edit((d) => {
      const out = [];
      for (let i = 1; i <= count; i++) {
        for (const key of keys) {
          const k = this.adapter.copy(d, key);
          this.adapter.move(this.item(k), k, dx * i, dy * i);
          out.push(k);
        }
      }
      return out;
    });
    this.select(count === 1 ? made : [...keys, ...made]);
  }
  duplicate() { const g = this.stepFor([...this.selection]) * 2; if (this.selection.size) this.repeat(1, g, g); }

  // ---- view ---------------------------------------------------------------------------------------------

  redraw() {
    if (this.frame) return;
    this.frame = true;
    nextFrame(() => { this.frame = false; this.paint(); });
  }
  toDoc(e) {
    const r = this.canvas.getBoundingClientRect();
    return [(e.clientX - r.left - r.width / 2) / this.view.k + this.view.x, (e.clientY - r.top - r.height / 2) / this.view.k + this.view.y];
  }
  stepFor(keys = [], tool = this.tool) { return Math.max(this.grid, this.adapter.snap?.(tool, keys) || 0); }
  snap(p, free = false, keys = []) {
    if (free) return p.map(tidy);
    const g = this.stepFor(keys);
    return p.map((v) => tidy(Math.round(v / g) * g));
  }
  fit() {
    const w = this.canvas.clientWidth, h = this.canvas.clientHeight;
    if (!w || !h) return;
    const boxes = this.adapter.keys(this.doc).map((k) => this.adapter.box(this.item(k), k));
    const b = boxes.length ? joinBoxes(boxes) : this.adapter.emptyBox;
    const bw = Math.max(b[2] - b[0], 1e-3), bh = Math.max(b[3] - b[1], 1e-3);
    this.view = { x: (b[0] + b[2]) / 2, y: (b[1] + b[3]) / 2, k: Math.min((w - 170) / bw, (h - 110) / bh, this.adapter.fitZoom || Infinity) };
    this.redraw();
  }
  wheel(e) {
    e.preventDefault();
    if (!e.ctrlKey && !e.metaKey && (e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY))) {
      this.view.x += (e.deltaX || e.deltaY) / this.view.k;
      return this.redraw();
    }
    const at = this.toDoc(e);
    const k = Math.min(this.maxZoom, Math.max(this.minZoom, this.view.k * Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0016))));
    // The point under the cursor stays where it is.
    this.view.x = at[0] - ((at[0] - this.view.x) * this.view.k) / k;
    this.view.y = at[1] - ((at[1] - this.view.y) * this.view.k) / k;
    this.view.k = k;
    this.redraw();
  }

  // ---- pointer ------------------------------------------------------------------------------------------------

  setTool(tool) {
    this.tool = tool;
    this.draft = null;
    if (tool !== 'select') this.selection.clear();
    this.emit('selection');
    this.emit('tool');
  }
  handles() {
    if (this.selection.size !== 1 || this.tool !== 'select') return [];
    const [s] = this.selected;
    return s ? this.adapter.handles(s.item, s.key) : [];
  }
  /** Topmost item at a point; what is selected already comes first, then smaller before larger. */
  hit(x, y) {
    const slack = 5 / this.view.k;
    const hits = this.adapter.keys(this.doc).filter((k) => this.adapter.hit(this.item(k), k, x, y, slack));
    return hits.find((k) => this.selection.has(k)) ?? hits.at(-1);
  }

  down(e) {
    this.canvas.focus({ preventScroll: true });
    if (e.button === 1 || (e.button === 0 && this.panKey)) {
      this.gesture = { type: 'pan', at: [e.clientX, e.clientY], view: { ...this.view } };
      return this.canvas.setPointerCapture(e.pointerId);
    }
    if (e.button !== 0) return;
    this.canvas.setPointerCapture(e.pointerId);
    const raw = this.toDoc(e), p = this.snap(raw, e.altKey);
    this.cursor = p;
    if (this.tool !== 'select') return this.toolDown(p, e);

    const near = 7 / this.view.k;
    // Corners before the points in the middle of an edge.
    const handle = this.handles().sort((a, b) => !!a.mid - !!b.mid).find((q) => Math.hypot(q.x - raw[0], q.y - raw[1]) <= near);
    const before = JSON.stringify(this.doc);
    if (handle) return void (this.gesture = { type: 'handle', key: this.selected[0].key, id: handle.id, before });
    const key = this.hit(...raw);
    if (key === undefined) {
      if (!e.shiftKey) this.select([]);
      return void (this.gesture = { type: 'band', from: raw, to: raw, keep: [...this.selection] });
    }
    if (e.shiftKey) {
      const next = new Set(this.selection);
      if (next.has(key)) next.delete(key); else next.add(key);
      this.select(next);
    } else if (!this.selection.has(key)) this.select([key]);
    if (!this.selection.has(key)) return;
    this.gesture = { type: 'drag', from: raw, screen: [e.clientX, e.clientY], anchor: this.adapter.anchor(this.item(key), key), done: [0, 0], before, moved: false };
  }

  move(e) {
    const raw = this.toDoc(e);
    this.cursor = this.snap(raw, e.altKey);
    this.emit('cursor');
    const g = this.gesture;
    if (!g) return;
    if (g.type === 'pan') {
      this.view.x = g.view.x - (e.clientX - g.at[0]) / this.view.k;
      this.view.y = g.view.y - (e.clientY - g.at[1]) / this.view.k;
    } else if (g.type === 'handle') {
      g.id = this.adapter.dragHandle(this.item(g.key), g.key, g.id, ...this.cursor);
      this.emit('live');
    } else if (g.type === 'band') g.to = raw;
    else if (g.type === 'drag') {
      if (!g.moved && Math.hypot(e.clientX - g.screen[0], e.clientY - g.screen[1]) < CLICK_SLOP) return;
      g.moved = true;
      let d = [raw[0] - g.from[0], raw[1] - g.from[1]];
      if (e.shiftKey) d = Math.abs(d[0]) > Math.abs(d[1]) ? [d[0], 0] : [0, d[1]];
      // The item under the cursor lands on the grid, the others keep their distance to it. An item
      // that is off the grid stays off it across the direction of a straight drag.
      const to = this.snap([g.anchor[0] + d[0], g.anchor[1] + d[1]], e.altKey, [...this.selection]);
      const want = [d[0] ? to[0] - g.anchor[0] : 0, d[1] ? to[1] - g.anchor[1] : 0];
      for (const s of this.selected) this.adapter.move(s.item, s.key, want[0] - g.done[0], want[1] - g.done[1]);
      g.done = want;
      this.emit('live');
    } else if (g.type === 'shape') { g.moved ||= Math.hypot(e.clientX - g.screen[0], e.clientY - g.screen[1]) >= CLICK_SLOP; }
    this.redraw();
  }

  up(e) {
    const g = this.gesture;
    this.gesture = null;
    if (!g) return;
    if (g.type === 'band') {
      const [x1, y1, x2, y2] = [Math.min(g.from[0], g.to[0]), Math.min(g.from[1], g.to[1]), Math.max(g.from[0], g.to[0]), Math.max(g.from[1], g.to[1])];
      const inside = this.adapter.keys(this.doc).filter((k) => {
        const b = this.adapter.box(this.item(k), k);
        // Dragged to the left also takes what it only touches.
        return g.to[0] >= g.from[0] ? b[0] >= x1 && b[1] >= y1 && b[2] <= x2 && b[3] <= y2 : b[0] <= x2 && b[2] >= x1 && b[1] <= y2 && b[3] >= y1;
      });
      this.select([...g.keep, ...inside]);
    } else if (g.type === 'handle' || (g.type === 'drag' && g.moved)) this.record(g.before);
    // A rectangle or circle can be dragged as well as clicked.
    else if (g.type === 'shape' && g.moved && this.draft) this.toolDown(this.snap(this.toDoc(e), e.altKey), e);
    this.redraw();
  }

  /** Give up a drag that is under way. */
  abort() {
    const g = this.gesture;
    this.gesture = null;
    if (g?.before) { this.doc = JSON.parse(g.before); this.emit('change'); }
    this.redraw();
  }

  // ---- drawing tools ----------------------------------------------------------------------------------------

  toolDown(p, e) {
    if (!DRAW_TOOLS.has(this.tool)) {
      const key = this.edit((d) => this.adapter.place(d, this.tool, ...p));
      this.placed = key;
      return void this.emit('placed');
    }
    const pts = this.draft?.pts;
    if (!pts) {
      this.draft = { pts: [p] };
      if (this.tool === 'rect' || this.tool === 'circle') this.gesture = { type: 'shape', screen: [e.clientX, e.clientY], moved: false };
      return this.redraw();
    }
    const last = pts.at(-1);
    if (last[0] === p[0] && last[1] === p[1]) return;
    if ((this.tool === 'line' || this.tool === 'polygon') && pts.length > 2 && Math.hypot(p[0] - pts[0][0], p[1] - pts[0][1]) <= 7 / this.view.k) return this.close(true);
    pts.push(p);
    const g = this.draftShape();
    if (g && (this.tool === 'rect' || this.tool === 'circle' || (this.tool === 'arc' && pts.length === 3))) this.add(g);
    else if (this.tool === 'arc' && pts.length === 3) pts.pop();
    this.redraw();
  }

  /** The shape the draft makes, with the cursor as its next point. */
  draftShape(next = null) {
    const pts = [...(this.draft?.pts || []), ...(next ? [next] : [])];
    const [a, b, m] = pts;
    if (!b) return null;
    if (this.tool === 'rect') return a[0] === b[0] || a[1] === b[1] ? null : { t: 'rect', x: Math.min(a[0], b[0]), y: Math.min(a[1], b[1]), w: tidy(Math.abs(b[0] - a[0])), h: tidy(Math.abs(b[1] - a[1])) };
    if (this.tool === 'circle') return { t: 'circle', cx: a[0], cy: a[1], r: tidy(Math.hypot(b[0] - a[0], b[1] - a[1])) };
    if (this.tool === 'arc') { const arc = m && arcThrough(a, b, m); return arc ? { t: 'arc', ...arc } : { t: 'line', pts: [a, b] }; }
    return { t: 'line', pts };
  }
  add(graphic) {
    this.draft = null;
    const key = this.edit((d) => this.adapter.shape(d, this.tool, graphic));
    this.placed = key;
    this.emit('placed');
  }
  /** End a line or outline: `closed` joins it to its start. */
  close(closed) {
    const pts = this.draft?.pts;
    const enough = this.tool === 'polygon' ? 3 : 2;
    if (!pts || pts.length < enough) { this.draft = null; return this.redraw(); }
    this.add({ t: 'line', pts, ...(closed || this.tool === 'polygon' ? { closed: true } : {}) });
  }
  finish(e) {
    if (this.draft && (this.tool === 'line' || this.tool === 'polygon')) this.close(false);
    else if (e?.type === 'contextmenu' && this.tool !== 'select') { if (this.draft) { this.draft = null; this.redraw(); } else this.setTool('select'); }
  }

  /** Keys of the surface. Returns whether the key was used. */
  key(e) {
    const mod = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
    if (mod && k === 'z') e.shiftKey ? this.redo() : this.undo();
    else if (mod && k === 'y') this.redo();
    else if (mod && k === 'a') { this.setTool('select'); this.selectAll(); }
    else if (mod && k === 'd') this.duplicate();
    else if (mod) return false;
    else if (k === 'escape') {
      if (this.gesture) this.abort();
      else if (this.draft) { this.draft = null; this.redraw(); }
      else if (this.tool !== 'select') this.setTool('select');
      else if (this.selection.size) this.select([]);
      else return false;
    } else if (k === 'delete' || (k === 'backspace' && !this.draft)) this.remove();
    else if (k === 'backspace') { this.draft.pts.pop(); if (!this.draft.pts.length) this.draft = null; this.redraw(); }
    else if (k === 'enter') this.finish();
    else if (k === 'r') this.rotate();
    else if (k === 'x') this.mirror();
    else if (k === 'f') this.fit();
    else if (k === ' ') this.panKey = true;
    else if (k.startsWith('arrow')) {
      const n = e.shiftKey ? 10 : 1;
      this.nudge(k === 'arrowleft' ? -n : k === 'arrowright' ? n : 0, k === 'arrowup' ? -n : k === 'arrowdown' ? n : 0);
    } else return false;
    return true;
  }

  // ---- painting -----------------------------------------------------------------------------------------------

  paint() {
    const { canvas, view } = this;
    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth, h = canvas.clientHeight;
    if (!w || !h) return;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    const ctx = canvas.getContext('2d');
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    const colors = this.adapter.colors();
    ctx.fillStyle = colors.bg;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.setTransform(dpr * view.k, 0, 0, dpr * view.k, (w / 2 - view.x * view.k) * dpr, (h / 2 - view.y * view.k) * dpr);
    const px = 1 / view.k;
    const b = [view.x - (w / 2) * px, view.y - (h / 2) * px, view.x + (w / 2) * px, view.y + (h / 2) * px];

    // Grid: a coarser one when the dots would crowd.
    let g = this.grid;
    while (g * view.k < 9) g *= Math.abs(Math.log10(g / this.grid) % 1) < 1e-9 ? 5 : 2;
    ctx.fillStyle = colors.grid;
    const dot = 1.2 * px;
    for (let x = Math.ceil(b[0] / g) * g; x <= b[2]; x += g) for (let y = Math.ceil(b[1] / g) * g; y <= b[3]; y += g) ctx.fillRect(x - dot / 2, y - dot / 2, dot, dot);
    ctx.strokeStyle = colors.axis;
    ctx.lineWidth = px;
    ctx.beginPath();
    ctx.moveTo(b[0], 0); ctx.lineTo(b[2], 0);
    ctx.moveTo(0, b[1]); ctx.lineTo(0, b[3]);
    ctx.stroke();

    this.adapter.draw(ctx, this, px);
    for (const s of this.selected) this.adapter.drawSelected(ctx, s.item, s.key, px);

    ctx.lineWidth = 1.5 * px;
    for (const q of this.handles()) {
      const r = (q.mid ? 2.5 : 4) * px;
      ctx.beginPath();
      if (q.mid) ctx.arc(q.x, q.y, r, 0, Math.PI * 2); else ctx.rect(q.x - r, q.y - r, 2 * r, 2 * r);
      ctx.fillStyle = q.mid ? colors.select : colors.bg;
      ctx.strokeStyle = colors.select;
      ctx.fill();
      ctx.stroke();
    }
    if (this.draft) {
      const shape = this.draftShape(this.cursor);
      ctx.strokeStyle = colors.select;
      ctx.lineWidth = 1.5 * px;
      if (shape) this.adapter.stroke(ctx, shape);
      for (const p of this.draft.pts) { ctx.fillStyle = colors.select; ctx.fillRect(p[0] - 2.5 * px, p[1] - 2.5 * px, 5 * px, 5 * px); }
    } else if (this.cursor && this.tool !== 'select' && !DRAW_TOOLS.has(this.tool)) {
      ctx.globalAlpha = 0.55;
      this.adapter.drawGhost(ctx, this, this.cursor[0], this.cursor[1], px);
      ctx.globalAlpha = 1;
    }
    if (this.cursor && this.tool !== 'select') {
      ctx.strokeStyle = colors.select;
      ctx.lineWidth = px;
      ctx.beginPath();
      ctx.moveTo(this.cursor[0] - 7 * px, this.cursor[1]); ctx.lineTo(this.cursor[0] + 7 * px, this.cursor[1]);
      ctx.moveTo(this.cursor[0], this.cursor[1] - 7 * px); ctx.lineTo(this.cursor[0], this.cursor[1] + 7 * px);
      ctx.stroke();
    }
    if (this.gesture?.type === 'band') {
      const { from, to } = this.gesture;
      ctx.strokeStyle = colors.select;
      ctx.lineWidth = px;
      ctx.setLineDash(to[0] < from[0] ? [4 * px, 3 * px] : []);
      ctx.strokeRect(from[0], from[1], to[0] - from[0], to[1] - from[1]);
      ctx.setLineDash([]);
    }
  }

  /** What to show about a draft next to the cursor position. */
  measure() {
    const shape = this.draft && this.cursor && this.draftShape(this.cursor);
    if (!shape) return '';
    const n = (v) => String(Math.round(v * 1000) / 1000);
    if (shape.t === 'rect') return `${n(shape.w)} × ${n(shape.h)}`;
    if (shape.t === 'circle' || shape.t === 'arc') return `radius ${n(shape.r)}`;
    const [a, b] = shape.pts.slice(-2);
    return `length ${n(Math.hypot(b[0] - a[0], b[1] - a[1]))}`;
  }
}


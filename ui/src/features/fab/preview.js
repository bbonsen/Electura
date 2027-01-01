// The files of an archive as a picture: every layer is painted from what the reader found in its file.

import { layerColor, colors, readBoardTheme } from '../../board/render.js';
import { nextFrame } from '../../frame.js';

const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

/**
 * What to show of the files `fab.read` returned, from the top of the board to the bottom:
 * { key, name, title, side, color, image, visible }. Files that are lists have no layer.
 */
export function layersOf(files, count) {
  const out = [];
  for (const { name, image } of files) {
    if (!image) continue;
    const [kind, a, b] = image.attributes.FileFunction || [];
    const side = [a, b].includes('Top') ? 'top' : [a, b].includes('Bot') ? 'bottom' : null;
    const at = side === 'bottom' ? 1 : 0;
    const where = side === 'bottom' ? 'bottom' : 'top';
    const layer = { key: name, name, image, side, visible: true };
    if (kind === 'Copper') {
      const i = Number(a.slice(1)) - 1;
      Object.assign(layer, { order: 40 + i, copper: i, title: side ? `Copper, ${where}` : `Copper, inner ${i}`, alpha: 0.85 });
    } else if (kind === 'Legend') Object.assign(layer, { order: at ? 92 : 10, tint: at ? '--pcb-silk-bottom' : '--pcb-silk-top', title: `Silkscreen, ${where}` });
    else if (kind === 'Soldermask') Object.assign(layer, { order: at ? 91 : 21, tint: '--pcb-courtyard', title: `Solder mask openings, ${where}`, alpha: 0.45, visible: false });
    else if (kind === 'Paste') Object.assign(layer, { order: at ? 90 : 22, tint: '--pcb-via', title: `Solder paste, ${where}`, alpha: 0.7, visible: false });
    else if (kind === 'Profile') Object.assign(layer, { order: 5, tint: '--pcb-edge', title: 'Board outline', always: true });
    else if (kind === 'Plated') Object.assign(layer, { order: 1, hole: true, title: Number(a) === 1 && Number(b) === count ? 'Plated holes' : `Plated holes, layers ${a} to ${b}`, always: true });
    else if (kind === 'NonPlated') Object.assign(layer, { order: 2, hole: true, bare: true, title: 'Unplated holes', always: true });
    // The parts of an IPC-2581 file: their places, and with a cross those that are not fitted.
    else if (kind === 'Parts') Object.assign(layer, { order: at ? 94 : 8, tint: '--pcb-fab', title: `Parts, ${where}` });
    else if (kind === 'NotFitted') Object.assign(layer, { order: at ? 93 : 7, tint: '--pcb-error', title: `Not fitted, ${where}` });
    // The outline once more, as the lines it is drawn with, and layers of other programs.
    else if (kind === 'Other') Object.assign(layer, { order: 96, tint: '--pcb-text', title: a.startsWith('BOARD_OUTLINE') ? 'Board outline, as drawn' : name, visible: false });
    else Object.assign(layer, { order: 95, tint: '--pcb-text', title: name });
    out.push(layer);
  }
  return out.sort((x, y) => x.order - y.order);
}

export const colorOf = (layer) => (layer.hole ? css(layer.bare ? '--pcb-edge' : '--pcb-via') : layer.copper != null ? layerColor(layer.copper, { stackup: { copper: { length: layer.count || 2 } } }) : css(layer.tint));

/** Paint forms in millimetres, y up; lines at least `least` wide. */
function paintForms(ctx, items, least) {
  const discs = new Path2D();
  const lines = new Map();
  for (const f of items) {
    if (f.t === 'dot') {
      discs.moveTo(f.x + f.r, f.y);
      discs.arc(f.x, f.y, f.r, 0, 2 * Math.PI);
    } else if (f.t === 'line') {
      if (!lines.has(f.r)) lines.set(f.r, new Path2D());
      lines.get(f.r).moveTo(...f.a);
      lines.get(f.r).lineTo(...f.b);
    } else if (f.pts.length) {
      // Even-odd counts within one area only, so each is filled by itself.
      const area = new Path2D();
      area.moveTo(...f.pts[0]);
      for (const p of f.pts.slice(1)) area.lineTo(...p);
      ctx.fill(area, 'evenodd');
    }
  }
  ctx.fill(discs);
  for (const [r, path] of lines) {
    ctx.lineWidth = Math.max(r * 2, least);
    ctx.stroke(path);
  }
}

export class Preview {
  /** `onMove(text)` gets the place under the pointer. */
  constructor(canvas, onMove = () => {}) {
    Object.assign(this, { canvas, onMove, layers: [], side: 'top', view: null, drag: null, frame: 0 });
    this.sheet = document.createElement('canvas');
    canvas.addEventListener('wheel', (e) => {
      e.preventDefault();
      const [x, y] = this.pointer(e);
      this.zoom(Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0018)), x, y);
    }, { passive: false });
    canvas.addEventListener('pointerdown', (e) => { this.drag = this.pointer(e); canvas.setPointerCapture?.(e.pointerId); });
    canvas.addEventListener('pointerup', () => { this.drag = null; });
    canvas.addEventListener('pointercancel', () => { this.drag = null; });
    canvas.addEventListener('pointerleave', () => this.onMove(''));
    canvas.addEventListener('dblclick', () => this.fit());
    canvas.addEventListener('pointermove', (e) => {
      const [x, y] = this.pointer(e);
      if (!this.view) return;
      if (this.drag) {
        this.view.x += x - this.drag[0];
        this.view.y += y - this.drag[1];
        this.drag = [x, y];
        this.draw();
      }
      const { k } = this.view;
      this.onMove(`${((x - this.view.x) / k * this.flip).toFixed(2)}, ${((this.view.y - y) / k).toFixed(2)} mm`);
    });
    if (globalThis.ResizeObserver) new ResizeObserver(() => { if (canvas.clientWidth) { if (this.view?.fitted) this.fit(); else this.draw(); } }).observe(canvas);
  }

  /** Seen from below, the board is mirrored. */
  get flip() { return this.side === 'bottom' ? -1 : 1; }

  pointer(e) {
    const r = this.canvas.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  }

  show(layers, side) {
    // The view stays when only the choice of layers changes.
    const same = this.layers.length && side === this.side && JSON.stringify(this.box()) === JSON.stringify(this.box(layers));
    this.layers = layers;
    this.side = side;
    if (same && this.view) this.draw(); else this.fit();
  }

  /** The board outline, or everything there is. */
  box(layers = this.layers) {
    const all = layers.map((l) => l.image.box).filter(Boolean);
    const edge = layers.find((l) => l.order === 5)?.image.box;
    if (edge || !all.length) return edge || null;
    return [Math.min(...all.map((b) => b[0])), Math.min(...all.map((b) => b[1])), Math.max(...all.map((b) => b[2])), Math.max(...all.map((b) => b[3]))];
  }

  fit() {
    const b = this.box(), { clientWidth: w, clientHeight: height } = this.canvas;
    if (!b || !w) return this.draw();
    const k = Math.min((w - 48) / Math.max(b[2] - b[0], 1), (height - 48) / Math.max(b[3] - b[1], 1));
    this.view = { k, x: w / 2 - this.flip * k * (b[0] + b[2]) / 2, y: height / 2 + k * (b[1] + b[3]) / 2, fitted: true };
    this.draw();
  }

  zoom(factor, x = this.canvas.clientWidth / 2, y = this.canvas.clientHeight / 2) {
    if (!this.view) return;
    const k = Math.min(Math.max(this.view.k * factor, 0.5), 2000), f = k / this.view.k;
    this.view = { k, x: x - (x - this.view.x) * f, y: y - (y - this.view.y) * f, fitted: false };
    this.draw();
  }

  draw() {
    if (this.frame) return;
    this.frame = nextFrame(() => { this.frame = 0; this.paint(); });
  }

  paint() {
    const { canvas, sheet, view } = this;
    const dpr = window.devicePixelRatio || 1;
    const w = Math.round(canvas.clientWidth * dpr), height = Math.round(canvas.clientHeight * dpr);
    if (!w || !height) return;
    for (const c of [canvas, sheet]) if (c.width !== w || c.height !== height) { c.width = w; c.height = height; }
    readBoardTheme();
    const ctx = canvas.getContext('2d'), on = sheet.getContext('2d');
    ctx.fillStyle = colors.bg;
    ctx.fillRect(0, 0, w, height);
    if (!view) return;
    const px = 1 / view.k;
    // From the far side to the near one.
    const shown = this.layers.filter((l) => l.visible);
    const far = (l) => (this.side === 'top' || l.always ? -l.order : l.order);
    for (const l of [...shown].sort((a, b) => (a.always ? 1 : 0) - (b.always ? 1 : 0) || far(a) - far(b))) {
      on.setTransform(1, 0, 0, 1, 0, 0);
      on.globalCompositeOperation = 'source-over';
      on.clearRect(0, 0, w, height);
      on.setTransform(dpr * view.k * this.flip, 0, 0, -dpr * view.k, dpr * view.x, dpr * view.y);
      on.lineCap = 'round';
      on.fillStyle = on.strokeStyle = l.hole ? colors.hole : colorOf(l);
      this.paintItems(on, l, px);
      ctx.globalAlpha = l.alpha || 1;
      ctx.drawImage(sheet, 0, 0);
      ctx.globalAlpha = 1;
    }
  }

  paintItems(on, layer, px) {
    // Runs of things that add, and of things that take away.
    const runs = [];
    for (const item of layer.image.items) {
      if (!runs.length || runs.at(-1).clear !== !!item.clear) runs.push({ clear: !!item.clear, items: [] });
      runs.at(-1).items.push(item);
    }
    for (const run of runs) {
      on.globalCompositeOperation = run.clear ? 'destination-out' : 'source-over';
      paintForms(on, run.items, px);
    }
    if (!layer.hole) return;
    // A ring around every hole, to see it on any colour.
    on.strokeStyle = colorOf(layer);
    on.lineWidth = 1.2 * px;
    for (const f of layer.image.items) {
      on.beginPath();
      if (f.t === 'dot') on.arc(f.x, f.y, f.r, 0, 2 * Math.PI);
      else if (f.t === 'line') {
        const t = Math.atan2(f.b[1] - f.a[1], f.b[0] - f.a[0]);
        on.arc(...f.b, f.r, t - Math.PI / 2, t + Math.PI / 2);
        on.arc(...f.a, f.r, t + Math.PI / 2, t + 3 * Math.PI / 2);
        on.closePath();
      }
      on.stroke();
    }
  }
}

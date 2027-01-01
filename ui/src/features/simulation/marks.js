// Sources and probes on the sheet: where they are, how they are drawn, and picking and moving them.

import { state, pathKey, currentSheet, symbolOf } from '../../store.js';
import { FONT, textWidth } from '../../render.js';
import * as G from '../../geom.js';
import { colour } from './plot.js';
import { show } from './units.js';

const netlist = () => state.analysis?.netlist || { nets: [], itemNets: {} };
/** The net of a pin that is written `<path>|<part>|<pin>`, or null. */
export function netOf(at) {
  const i = at == null ? undefined : netlist().itemNets[at];
  return i === undefined ? null : netlist().nets[i];
}
/** A pin of a net, one on the sheet in view when there is one. */
export function pinOf(name) {
  const net = netlist().nets.find((n) => n.name === name);
  const here = pathKey(), n = net?.nodes.find((x) => x.path === here) || net?.nodes[0];
  return n ? `${n.path}|${n.part}|${n.pin}` : null;
}

/** Pins on the sheet in view with their place. */
function pins() {
  const path = pathKey();
  return currentSheet().parts.flatMap((part) => G.partPins(part, symbolOf(part)).map((p) => ({ key: `${path}|${part.id}|${p.pin.number}`, x: p.x, y: p.y, power: !!symbolOf(part)?.power })));
}
/** Where a pin is on the sheet in view, or null. */
function placeOf(at) {
  const [path, id, number] = at.split('|');
  if (path !== pathKey()) return null;
  const part = currentSheet().parts.find((p) => p.id === id);
  const pin = part && G.partPins(part, symbolOf(part)).find((p) => p.pin.number === number);
  return pin ? [pin.x, pin.y] : null;
}

/**
 * What is under a click: { at, offset, net, x, y }, the pin of the net that holds the mark and the way
 * from there; null beside everything that conducts.
 */
export function aim(x, y) {
  const reach = Math.max(3.5, 9 / state.view.k), path = pathKey(), sheet = currentSheet(), all = pins();
  let found = null, x0 = x, y0 = y, best = reach;
  for (const p of all) {
    const d = Math.hypot(p.x - x, p.y - y);
    if (d < best) { best = d; found = netlist().itemNets[p.key]; [x0, y0] = [p.x, p.y]; if (!p.power) return { at: p.key, offset: null, net: netlist().nets[found] || null, x: p.x, y: p.y }; }
  }
  if (found === undefined || found === null) {
    for (const l of sheet.labels) if (Math.hypot(l.x - x, l.y - y) < reach) { found = netlist().itemNets[`${path}|${l.id}`]; [x0, y0] = [l.x, l.y]; }
    for (const w of sheet.wires) {
      if (w.bus || G.distToSegment(x, y, w.x1, w.y1, w.x2, w.y2) >= reach) continue;
      found = netlist().itemNets[`${path}|${w.id}`];
      [x0, y0] = G.closestOnWire(x, y, w);
    }
  }
  const net = netlist().nets[found];
  if (!net) return null;
  const on = all.filter((p) => netlist().itemNets[p.key] === found);
  const near = (list) => list.sort((p, q) => Math.hypot(p.x - x0, p.y - y0) - Math.hypot(q.x - x0, q.y - y0))[0];
  const pin = near(on.filter((p) => !p.power)) || near(on);
  // A wire that only leads to another sheet has its pin there; the mark shows on that sheet.
  if (!pin) { const at = pinOf(net.name); return at && { at, offset: null, net, x: x0, y: y0 }; }
  const offset = [Math.round((x0 - pin.x) * 100) / 100, Math.round((y0 - pin.y) * 100) / 100];
  return { at: pin.key, offset: offset[0] || offset[1] ? offset : null, net, x: x0, y: y0 };
}

/** The signal of a source in a few words. */
export function waveWords(s) {
  const unit = s.current ? 'A' : 'V', w = s.wave, v = (x) => show(x, unit);
  switch (w.kind) {
    case 'sine': return `${w.offset ? v(w.offset) + ' ± ' : '± '}${v(w.amplitude)}, ${show(w.frequency, 'Hz')}`;
    case 'square': return `${v(w.low || 0)} to ${v(w.high)}, ${show(w.frequency, 'Hz')}`;
    case 'step': return `${v(w.from || 0)} to ${v(w.to)}`;
    case 'points': return `${w.points.length} points`;
    default: return v(w.value);
  }
}

/** Whether a wire or a pin of this net is at a place. While the nets are being worked out it is taken to be so. */
function onNet(x, y, net) {
  if (net === undefined) return true;
  const path = pathKey();
  return currentSheet().wires.some((w) => G.distToSegment(x, y, w.x1, w.y1, w.x2, w.y2) < 1 && netlist().itemNets[`${path}|${w.id}`] === net)
    || pins().some((p) => Math.hypot(p.x - x, p.y - y) < 1 && netlist().itemNets[p.key] === net)
    || currentSheet().labels.some((l) => Math.hypot(l.x - x, l.y - y) < 1 && netlist().itemNets[`${path}|${l.id}`] === net);
}

/** All marks on the sheet in view: [{ kind, item, x, y, box, text, tint }]. */
function marks(now) {
  const out = [], sim = state.project.simulation, size = 5.5;
  const add = (kind, item, text, tint, side) => {
    const pin = placeOf(item.at);
    if (!pin) return;
    let [x, y] = [pin[0] + (item.offset?.[0] || 0), pin[1] + (item.offset?.[1] || 0)];
    // The wire it was put on may have been moved since: then it is at its pin.
    if (item.offset && !onNet(x, y, netlist().itemNets[item.at])) [x, y] = pin;
    const w = textWidth(text, size, 600) * 1.16 + 7 + (kind === 'source' ? 10 : 0), tall = 10;
    const left = side < 0 ? x - 5 - w : x + 5;
    out.push({ kind, item, x, y, text, tint, side, size, box: { x1: left, y1: y - 9 - tall, x2: left + w, y2: y - 9 } });
  };
  for (const s of sim?.sources || []) add('source', s, `${s.name}  ${waveWords(s)}`, s.off ? 'off' : 'source', -1);
  for (const p of sim?.probes || []) add('probe', p, now.label(p), now.slot(p), 1);
  return out;
}

const DARK_INK = '#0b0b0b';
export function drawMarks(ctx, view, now) {
  const { px, colors } = view;
  const css = getComputedStyle(document.documentElement), accent = css.getPropertyValue('--accent').trim(), muted = css.getPropertyValue('--muted').trim();
  for (const m of marks(now)) {
    const fill = m.tint === 'source' ? accent : m.tint === 'off' || m.tint == null ? muted : colour(m.tint);
    const b = m.box, chosen = now.chosen === m.item.id;
    ctx.globalAlpha = m.item.off ? 0.6 : 1;
    ctx.strokeStyle = ctx.fillStyle = fill;
    ctx.lineWidth = Math.max(0.8, px);
    ctx.beginPath(); ctx.moveTo(m.x, m.y); ctx.lineTo(m.side < 0 ? b.x2 - 3 : b.x1 + 3, b.y2); ctx.stroke();
    ctx.beginPath(); ctx.arc(m.x, m.y, 1.6, 0, Math.PI * 2); ctx.fill();
    ctx.fillStyle = colors.bg;
    ctx.beginPath(); ctx.roundRect(b.x1, b.y1, b.x2 - b.x1, b.y2 - b.y1, 2.5); ctx.fill();
    ctx.lineWidth = chosen ? Math.max(1.6, 2.4 * px) : Math.max(0.8, px);
    ctx.stroke();
    let left = b.x1 + 3;
    const middle = (b.y1 + b.y2) / 2;
    if (m.kind === 'source') {
      // A circle with a plus, as the symbol of a source.
      const cx = b.x1 + 6.5;
      ctx.fillStyle = fill;
      ctx.beginPath(); ctx.arc(cx, middle, 3.4, 0, Math.PI * 2); ctx.fill();
      ctx.strokeStyle = m.tint === 'off' ? DARK_INK : css.getPropertyValue('--accent-text').trim() || '#fff';
      ctx.lineWidth = 0.9;
      ctx.beginPath();
      if (m.item.current) { ctx.moveTo(cx, middle + 2); ctx.lineTo(cx, middle - 2); ctx.moveTo(cx - 1.3, middle - 0.6); ctx.lineTo(cx, middle - 2); ctx.lineTo(cx + 1.3, middle - 0.6); }
      else { ctx.moveTo(cx - 1.9, middle); ctx.lineTo(cx + 1.9, middle); ctx.moveTo(cx, middle - 1.9); ctx.lineTo(cx, middle + 1.9); }
      ctx.stroke();
      left = b.x1 + 12;
    }
    ctx.fillStyle = colors.ref;
    ctx.font = `600 ${m.size}px ${FONT}`;
    ctx.textAlign = 'left';
    ctx.textBaseline = 'middle';
    ctx.fillText(m.text, left, middle + 0.2);
    // The other end, when that is not ground.
    const to = m.item.to && placeOf(m.item.to);
    if (to && chosen) {
      ctx.strokeStyle = fill;
      ctx.lineWidth = Math.max(0.8, px);
      ctx.setLineDash([3, 2]);
      ctx.beginPath(); ctx.moveTo(m.x, m.y); ctx.lineTo(to[0], to[1]); ctx.stroke();
      ctx.setLineDash([]);
      ctx.beginPath(); ctx.arc(to[0], to[1], 2, 0, Math.PI * 2); ctx.stroke();
    }
    ctx.globalAlpha = 1;
  }
  const d = now.moving;
  if (d?.target) { ctx.strokeStyle = accent; ctx.lineWidth = Math.max(1.2, 2 * px); ctx.beginPath(); ctx.arc(d.target.x, d.target.y, 4, 0, Math.PI * 2); ctx.stroke(); }
}

/** The mark under a point, the one drawn last first. */
export const markAt = (x, y, now) => marks(now).reverse().find((m) => G.inBox(m.box, x, y, 1) || Math.hypot(m.x - x, m.y - y) < 2.5) || null;

/** A voltage on every net of the sheet in view: on its longest wire or at a pin, and beside the marks. */
export function drawVoltages(ctx, view, volts, now) {
  const { px, colors } = view, sheet = currentSheet(), path = pathKey(), best = new Map(), taken = marks(now);
  const reach = Math.max(8, 14 * px);
  const offer = (net, x, y, weight) => {
    if (net === undefined) return;
    if (taken.some((m) => G.inBox(m.box, x, y, reach * 0.7) || (Math.abs(m.x - x) < reach * 2.2 && Math.abs(m.y - y) < reach))) weight -= 1000;
    if (!(best.get(net)?.weight >= weight)) best.set(net, { x, y, weight });
  };
  for (const w of sheet.wires) {
    if (w.bus) continue;
    const net = netlist().itemNets[`${path}|${w.id}`], long = Math.hypot(w.x1 - w.x2, w.y1 - w.y2) + (Math.abs(w.y1 - w.y2) < 0.1 ? 15 : 0);
    for (const [f, less] of [[0.5, 0], [0.25, 5], [0.75, 5]]) offer(net, w.x1 + (w.x2 - w.x1) * f, w.y1 + (w.y2 - w.y1) * f, 1 + long - less);
  }
  for (const p of pins()) offer(netlist().itemNets[p.key], p.x, p.y, 0);
  const size = Math.max(5, 10 * px);
  ctx.font = `600 ${size}px ${FONT}`;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  for (const [i, p] of best) {
    const v = volts(netlist().nets[i]?.name);
    if (v == null) continue;
    const text = show(Math.abs(v) < 1e-6 ? 0 : v, 'V', 3), w = textWidth(text, size, 600) + size * 0.7, tall = size * 1.35;
    ctx.fillStyle = colors.bg;
    ctx.strokeStyle = colors.net;
    ctx.lineWidth = Math.max(0.5, px);
    ctx.beginPath(); ctx.roundRect(p.x - w / 2, p.y - tall / 2, w, tall, tall / 2); ctx.fill(); ctx.stroke();
    ctx.fillStyle = colors.ref;
    ctx.fillText(text, p.x, p.y + size * 0.05);
  }
}

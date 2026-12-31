// What the map shows of a result of `sim.heat`: how warm the board is on each copper layer.

import { colors, padPath } from '../../board/render.js';
import { state } from '../../store.js';
import * as M from '../../board/model.js';
import { extent, unpack, valueAt } from './field.js';
import { digits, evenLevels } from './scale.js';

/** Less difference than this, in kelvin, is not worth a line. */
const EVEN = 0.2;

export const QUANTITIES = {
  temperature: { label: 'Temperature', unit: '°C', at: 'temperature', labelled: true, levels: (fields) => { const [least, most] = extent(fields, 'temperature'); return most - least < EVEN ? [] : evenLevels(least, most); } },
};

export const degrees = (v) => `${Math.abs(v) < 99.95 ? v.toFixed(1) : digits(v)} °C`;

/** So many parts have their temperature on the map, the warmest. */
const NAMED = 12;

export function heatMap(result) {
  const { air } = result.options;
  const corners = unpack({ ...result, layer: 0, copper: result.outline, shared: [], sheet: 0, thickness: 1, volts: result.points.filter((_, i) => i % 2) }, 0);
  const fields = new Map(result.fields.map((f) => [f.layer, { ...corners, layer: f.layer, whole: true, temperature: Float64Array.from(f.rises, (v) => air + v * result.step) }]));
  const warm = result.parts.filter((p) => p.power > 0).sort((a, b) => b.board - a.board).slice(0, NAMED);
  const { hottest } = result;
  return {
    overlay: 'heat', fields, quantities: QUANTITIES, quantity: 'temperature',
    title: () => 'Temperature of the board',
    marks: ['✕ warmest'],
    none: 'none on this layer: choose another',
    // Below the part, as its name is above it.
    named: () => warm.map((p) => {
      const c = M.board()?.components.find((x) => x.ref === p.ref);
      const b = c && M.componentBox(c);
      return { x: b ? (b[0] + b[2]) / 2 : p.x, y: b ? b[3] : p.y, above: -9, text: degrees(p.board) };
    }),
    // The copper below shows where one is.
    under(ctx, px) {
      const { layer } = state.pcb;
      ctx.strokeStyle = colors.text;
      ctx.globalAlpha = 0.4;
      ctx.lineWidth = px;
      ctx.lineCap = ctx.lineJoin = 'round';
      for (const p of M.placedPads()) {
        if (layer < p.first || layer > p.last) continue;
        ctx.save();
        ctx.translate(p.x, p.y);
        ctx.rotate((p.rot * Math.PI) / 180);
        padPath(ctx, p);
        ctx.stroke();
        ctx.restore();
      }
      for (const t of M.board()?.tracks || []) {
        if (t.layer !== layer) continue;
        ctx.beginPath();
        t.pts.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
        ctx.stroke();
      }
      ctx.globalAlpha = 1;
    },
    over(ctx, px) {
      if (hottest.layer !== state.pcb.layer || !(hottest.temperature - air > EVEN)) return;
      const cross = () => { ctx.beginPath(); for (const s of [1, -1]) { ctx.moveTo(hottest.x - 5 * px, hottest.y - 5 * px * s); ctx.lineTo(hottest.x + 5 * px, hottest.y + 5 * px * s); } ctx.stroke(); };
      ctx.strokeStyle = colors.bg;
      ctx.lineWidth = 5 * px;
      cross();
      ctx.strokeStyle = colors.text;
      ctx.lineWidth = 2 * px;
      cross();
    },
    rows(f, n, x, y) {
      const t = valueAt(f, n, f.temperature, x, y);
      return [['Temperature', degrees(t)], ['Above the air', `${digits(t - air)} K`]];
    },
  };
}

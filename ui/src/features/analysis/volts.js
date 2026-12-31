// What the map shows of a result of `sim.run`: the voltage in the copper of one net.

import { colors } from '../../board/render.js';
import * as M from '../../board/model.js';
import { commonMost, extent, flow, unpack, valueAt } from './field.js';
import { digits, evenLevels, growingLevels, withUnit } from './scale.js';

export const QUANTITIES = {
  lost: { label: 'Voltage', unit: 'V', at: 'lost', labelled: true, levels: (fields) => evenLevels(...extent(fields, 'lost')) },
  // What is per mm² would be too long on the lines, and the legend has it.
  density: { label: 'Current', unit: 'A/mm²', at: 'density', levels: (fields) => growingLevels(commonMost(fields, 'density')) },
  loss: { label: 'Loss', unit: 'W/mm²', at: 'loss', levels: (fields) => growingLevels(commonMost(fields, 'loss')) },
};

const volts = (v) => (Math.abs(v) >= 100 ? digits(v) : v.toFixed(4));

export function voltageMap(result) {
  const { net } = result.options;
  const { sources, loads, drop } = result;
  // On a net that takes current back the voltage rises.
  const sign = (drop?.volts ?? 0) < 0 ? -1 : 1;
  /** The pins with their name on the map: the sources, and the load that gets least. */
  const named = () => {
    const worst = drop && loads.find((l) => `${l.ref} pad ${l.pin}` === drop.to);
    return [...sources.map((s) => ({ ...s, text: `${s.ref} ${withUnit(s.voltage, 'V')}` })), ...(worst ? [{ ...worst, text: `${worst.ref} ${withUnit(-worst.drop, 'V')}` }] : [])];
  };
  return {
    overlay: 'analysis', fields: new Map(result.fields.map((f) => [f.layer, unpack(f, result.step, sign)])), quantities: QUANTITIES, quantity: 'lost', named,
    title() { return { lost: sign > 0 ? `Voltage lost on ${net}` : `Voltage above the source on ${net}`, density: `Current density in ${net}`, loss: `Loss in the copper of ${net}` }[this.quantity]; },
    marks: ['■ source', '○ load'],
    none: 'none on this layer: choose another',
    under(ctx, px) {
      ctx.fillStyle = colors.hole;
      const hole = (x, y, d) => { ctx.beginPath(); ctx.arc(x, y, d / 2, 0, Math.PI * 2); ctx.fill(); };
      for (const v of M.board()?.vias || []) if (v.net === net) hole(v.x, v.y, v.drill);
      for (const p of M.placedPads()) if (p.net === net && p.kind === 'through' && !p.slot) hole(p.x, p.y, p.drill);
      drawPins(ctx, px);
    },
    over() {},
    rows(f, n, x, y) {
      const lost = valueAt(f, n, f.lost, x, y);
      if (Number.isNaN(lost)) return [['Not connected to a source']];
      const { density, loss } = flow(f, n);
      return [['Voltage', `${volts(result.reference - sign * lost)} V`], [sign > 0 ? 'Lost' : 'Above source', withUnit(lost, 'V')], ['Current', withUnit(density, 'A/mm²')], ['Loss', withUnit(loss, 'W/mm²')]];
    },
  };

  /** Sources as squares, loads as rings: dashed when nothing reaches them. */
  function drawPins(ctx, px) {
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
  }
}

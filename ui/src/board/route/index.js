// Interactive routing in the window: the readout over the canvas, the overlay and the panel. The tools
// themselves are in the list of `../index.js`, with the others of the board.

import { register, style } from '../../shell.js';
import { on } from '../../store.js';
import { h } from '../../ui.js';
import { requestBoardDraw } from '../editor.js';
import { routing, settings } from './session.js';
import { drawRouting } from './tools.js';
import { panel } from './nets.js';

style(new URL('./route.css', import.meta.url));

const mm = (v) => v.toFixed(2);

/** How long it is now, what it is to be, and what is in the way. */
export function readout(s) {
  if (!s?.lengths || (s.kind === 'drag' && !s.blocked && !s.goal)) return [];
  const [a, b] = s.lengths;
  const out = [];
  if (s.nets[0]) out.push(h('span', { class: 'net' }, s.nets.filter(Boolean).join(' · ')));
  out.push(h('strong', {}, s.kind === 'pair' ? `${mm(a)} · ${mm(b)} mm` : `${mm(a)} mm`));
  if (s.kind === 'pair') out.push(h('span', { class: 'sub' }, `${mm(Math.abs(a - b))} apart`));
  if (s.goal?.length > 0) {
    const off = a - s.goal.length;
    const ok = Math.abs(off) <= Math.max(s.goal.tolerance, 5e-3);
    out.push(h('span', { class: `goal ${ok ? 'ok' : 'off'}` }, ok ? `${mm(s.goal.length)} reached` : `${mm(Math.abs(off))} ${off > 0 ? 'longer' : 'shorter'} than ${mm(s.goal.length)}`));
  }
  const least = s.step?.radius;
  if (!s.blocked && least != null && settings.radius && s.kind !== 'drag') out.push(h('span', { class: 'sub' }, least < 5e-3 ? `a corner without room for its radius` : `radius ${mm(least)}, no room for ${mm(settings.radius)}`));
  if (s.blocked) out.push(h('span', { class: 'blocked' }, s.blocked.why));
  return out;
}

export function initRoute() {
  const el = h('div', { id: 'route-readout', hidden: true, 'aria-live': 'off' });
  document.getElementById('stage')?.append(el);
  on('route', () => {
    const parts = readout(routing());
    el.hidden = !parts.length;
    el.replaceChildren(...parts);
    requestBoardDraw();
  });
  register({
    id: 'route',
    panels: [panel],
    overlays: [{ id: 'route', mode: 'board', draw: drawRouting }],
  });
}

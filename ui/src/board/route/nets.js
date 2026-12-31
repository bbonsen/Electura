// The panel "Lengths": which nets are a differential pair, which are to be equally long, and how long
// they are now.

import { state, mutate, emit } from '../../store.js';
import { call } from '../../core.js';
import { h, icon } from '../../ui.js';
import * as M from '../model.js';
import { routing } from './session.js';

let known = { of: null, rev: -1, value: null };
/** `route.lengths` of the project: { rules, nets }. Asked again only when the project has changed. */
export function netLengths() {
  if (known.of !== state.project || known.rev !== state.rev) known = { of: state.project, rev: state.rev, value: call('route.lengths', { project: state.project }) };
  return known.value;
}

/** The other name of a pair: 'USB_D+' and 'USB_D-', 'CLK_P' and 'CLK_N', 'DP' and 'DM'. */
export function partnerName(net, all) {
  for (const [a, b] of [['+', '-'], ['_P', '_N'], ['_p', '_n'], ['P', 'N'], ['DP', 'DM'], ['H', 'L']]) {
    if (net.endsWith(a) && net.length > a.length - (a === 'DP') && all.has(net.slice(0, -a.length) + b)) return net.slice(0, -a.length) + b;
  }
  return null;
}

/** Pairs the names of the nets suggest and that are not in the rules: [[positive, negative]]. */
export function suggestedPairs(names = M.netNames(), pairs = M.board()?.rules?.pairs || []) {
  const all = new Set(names);
  const taken = new Set(pairs.flatMap((p) => p.nets));
  return names.filter((n) => !taken.has(n)).map((n) => [n, partnerName(n, all)]).filter(([, b]) => b && !taken.has(b))
    // CANH and CANL are a pair, but not every name with an H and one with an L is.
    .filter(([a]) => !a.endsWith('H') || /can/i.test(a));
}

const pairName = (net) => net.split('/').pop().replace(/[_-]?[+PH]$/i, '') || net;

const change = (fn) => mutate((p) => {
  const r = (p.board.rules ||= {});
  fn(r);
  for (const k of ['pairs', 'lengths']) if (r[k] && !r[k].length) delete r[k];
});

function addPair(nets) {
  const r = M.rulesFor(nets[0]);
  change((rules) => { (rules.pairs ||= []).push({ name: pairName(nets[0]), nets, width: r.trackWidth, gap: Math.max(r.clearance, 0.15) }); });
}

function number(label, value, commit, { placeholder = '', title } = {}) {
  return h('label', { class: 'route-number', title }, label, h('input', {
    value: value ?? '', placeholder, inputMode: 'decimal',
    onchange: (e) => {
      const v = parseFloat(e.target.value.replace(',', '.'));
      if (v > 0 || (e.target.value.trim() === '' && placeholder)) commit(v > 0 ? v : null); else e.target.value = value ?? '';
    },
    onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); e.stopPropagation(); },
  }));
}

const remove = (title, run) => h('button', { class: 'icon small', title, 'aria-label': title, onclick: run }, icon('trash'));

function show(net) {
  state.pcb.highlightNet = state.pcb.highlightNet === net ? null : net;
  emit('highlight');
}
const netButton = (net) => h('button', { class: `route-net${state.pcb.highlightNet === net ? ' on' : ''}`, title: 'Show this net on the board', onclick: () => show(net) }, net);

function netPicker(label, names, pick) {
  return h('select', { 'aria-label': label, onchange: (e) => { if (e.target.value) pick(e.target.value); } }, h('option', { value: '' }, label), names.map((n) => h('option', { value: n }, n)));
}

let half = null;

function pairs(b) {
  const list = b.rules?.pairs || [];
  const names = M.netNames().filter((n) => !list.some((p) => p.nets.includes(n)));
  const hints = suggestedPairs();
  return h('section', {},
    h('div', { class: 'section-title' }, 'Differential pairs'),
    list.length ? null : h('div', { class: 'sub' }, 'Two nets whose tracks run side by side at a set gap, such as those of USB.'),
    list.map((p, i) => h('div', { class: 'route-card' },
      h('div', { class: 'route-head' }, h('input', {
        value: p.name, 'aria-label': 'Name of the pair', spellcheck: false, onchange: (e) => change((r) => { r.pairs[i].name = e.target.value.trim() || p.name; }),
        onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); e.stopPropagation(); },
      }), remove('Remove this pair', () => change((r) => { r.pairs.splice(i, 1); }))),
      h('div', { class: 'route-nets' }, p.nets.map(netButton)),
      h('div', { class: 'route-fields' },
        number('Width', p.width, (v) => change((r) => { r.pairs[i].width = v; })),
        number('Gap', p.gap, (v) => change((r) => { r.pairs[i].gap = v; }), { title: 'Copper to copper. Between these two nets it counts instead of the clearance, where it is less.' }),
        h('span', { class: 'unit' }, 'mm')))),
    hints.map((nets) => h('div', { class: 'route-hint' }, h('span', {}, nets.join('  ·  ')), h('button', { class: 'small', onclick: () => addPair(nets) }, 'Make a pair'))),
    names.length < 2 ? null : h('div', { class: 'route-add' },
      half ? netPicker(`${half} with…`, names.filter((n) => n !== half), (n) => { const first = half; half = null; addPair([first, n]); })
        : netPicker('Add a pair…', names, (n) => { half = n; emit('route'); })));
}

function lengths(b) {
  const list = b.rules?.lengths || [];
  const { rules, nets } = netLengths();
  const now = routing();
  const names = M.netNames();
  return h('section', {},
    h('div', { class: 'section-title' }, 'Equal lengths'),
    list.length ? null : h('div', { class: 'sub' }, 'Nets that are to be equally long. The tool “Make a track longer” (U) brings a net to the length of its group.'),
    list.map((l, i) => {
      const { target } = rules[i];
      const row = (n) => {
        // What is being drawn counts already.
        const live = now ? now.nets.indexOf(n.net) : -1;
        const long = live >= 0 ? now.lengths[live] : n.length;
        const off = long - target;
        const ok = Math.abs(off) <= l.tolerance + 1e-4;
        return h('div', { class: `route-row ${ok ? 'ok' : 'off'}` },
          netButton(n.net),
          h('span', { class: 'bar' }, h('i', { style: `width:${Math.min(100, target ? (long / target) * 100 : 0).toFixed(1)}%` })),
          h('span', { class: 'num' }, long.toFixed(2)),
          h('span', { class: 'num diff' }, ok ? '✓' : `${off > 0 ? '+' : '−'}${Math.abs(off).toFixed(2)}`),
          remove(`Take ${n.net} out of the group`, () => change((r) => { const g = r.lengths[i]; g.nets = g.nets.filter((x) => x !== n.net); if (!g.nets.length) r.lengths.splice(i, 1); })));
      };
      return h('div', { class: 'route-card' },
        h('div', { class: 'route-fields' },
          number('Length', l.target, (v) => change((r) => { if (v) r.lengths[i].target = v; else delete r.lengths[i].target; }), { placeholder: target ? target.toFixed(2) : 'longest', title: 'Empty: as long as the longest net' }),
          number('Within', l.tolerance, (v) => change((r) => { r.lengths[i].tolerance = v; })),
          h('span', { class: 'unit' }, 'mm'),
          remove('Remove this group', () => change((r) => { r.lengths.splice(i, 1); }))),
        rules[i].nets.map(row),
        netPicker('Add a net…', names.filter((n) => !l.nets.includes(n)), (n) => change((r) => { r.lengths[i].nets.push(n); })));
    }),
    h('div', { class: 'route-add' }, netPicker('New group with…', names, (n) => change((r) => { (r.lengths ||= []).push({ nets: [n], tolerance: 0.5 }); }))),
    state.pcb.highlightNet && nets[state.pcb.highlightNet] ? h('div', { class: 'sub' }, `${state.pcb.highlightNet} is ${nets[state.pcb.highlightNet].toFixed(2)} mm long.`) : null);
}

export const panel = {
  id: 'route-nets', side: 'right', mode: 'board', title: 'Lengths', order: 5, on: ['change', 'analysis', 'highlight', 'route', 'project'], when: () => !!M.board(),
  draw: (el) => {
    const b = M.board();
    if (b) el.replaceChildren(pairs(b), lengths(b));
  },
};

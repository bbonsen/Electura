// What the parts of the design cost: ask the suppliers for the prices of everything that is fitted, or
// read a price list, and see what a number of boards costs. The core works it out (`parts.cost`).
//
// Prices are never part of the project. They are in memory until the page is closed, each with its
// source and the time it was asked for.

import { register, style, openDialog, helpButton } from '../../shell.js';
import { state } from '../../store.js';
import { call } from '../../core.js';
import { isDesktop, openTextFile, saveTextFile } from '../../platform.js';
import { h, toast, fail } from '../../ui.js';
import { openPicker } from '../../panels/picker.js';
import * as suppliers from '../../suppliers.js';
import { openSetup } from './setup.js';

style(new URL('./parts.css', import.meta.url));

let dialog = null;
/** `offers` by source; `sources` how each is doing; `choose` the offers the user picked, by line. */
const now = { boards: 1, config: null, currency: '', offers: new Map(), sources: new Map(), choose: {}, report: null, error: '', asking: null };

const configurations = () => state.project.configurations || [];
const request = () => ({
  project: state.project, ...(now.config ? { config: now.config } : {}), offers: [...now.offers.values()].flat(), boards: now.boards,
  ...(now.currency ? { currency: now.currency } : {}), choose: now.choose,
});
const count = (n, one, many = `${one}s`) => `${n.toLocaleString()} ${n === 1 ? one : many}`;

function update() {
  try {
    now.report = call('parts.cost', request());
    now.error = '';
  } catch (err) {
    now.report = null;
    now.error = String(err.message || err);
  }
  draw();
}

/** Ask the sources that are ticked, all at the same time. */
async function askPrices() {
  now.asking?.abort();
  const asking = now.asking = new AbortController();
  const { signal } = asking;
  const about = { project: state.project, config: now.config };
  const ids = suppliers.sources().map((s) => s.id).filter(suppliers.isOn);
  await Promise.all(ids.map(async (id) => {
    const set = (s) => { if (now.asking === asking) { now.sources.set(id, s); draw(); } };
    try {
      if (suppliers.needsKey(id) && !await suppliers.hasKey(id)) return set({ state: 'nokey' });
      set({ state: 'asking', done: 0, of: 0 });
      const { parts, problem } = await suppliers.lookup(id, about, { signal, onStep: (done, of) => set({ state: 'asking', done, of }) });
      if (now.asking !== asking) return;
      now.offers.set(id, parts);
      now.sources.set(id, problem ? { state: problem.kind, message: problem.message } : { state: 'done', n: parts.length });
      update();
    } catch (err) {
      set(signal.aborted ? { state: 'stopped' } : { state: 'failed', message: String(err?.message || err) });
    }
  }));
  if (now.asking === asking) { now.asking = null; draw(); }
}

async function readList() {
  const file = await openTextFile('Price list', ['csv', 'txt']);
  if (!file) return;
  now.offers.set('list', call('parts.readPrices', { text: file.text, date: new Date().toISOString() }));
  now.sources.set('list', { state: 'done', n: now.offers.get('list').length, message: file.name });
  update();
}

async function save() {
  const name = (state.project.name || 'design').replace(/[^\w.-]+/g, '-');
  const config = configurations().find((c) => c.id === now.config);
  const path = await saveTextFile(`${name}${config ? `-${config.name.replace(/[^\w.-]+/g, '-')}` : ''}-cost-${now.boards}.csv`, call('export.costCsv', request()), { description: 'Table', ext: ['csv'] });
  if (path) toast('Saved the parts list with costs.');
}

const act = (fn) => async () => { try { await fn(); } catch (err) { fail(err); } };

// ---- drawing -----------------------------------------------------------------------------------------

const pick = (label, value, options, onchange) => h('label', { class: 'cost-pick' }, h('span', {}, label),
  h('select', { 'aria-label': label, onchange: (e) => onchange(e.target.value) }, options.map(([v, text]) => h('option', { value: v, selected: v === value }, text))));

function head() {
  const boards = h('input', { type: 'number', min: 1, step: 1, value: now.boards, 'aria-label': 'Boards', onchange: () => {
    const n = Math.round(Number(boards.value));
    if (n >= 1 && n <= 1e9) now.boards = n;
    update();
  } });
  const configs = configurations();
  const currencies = now.report?.currencies || [];
  return h('div', { class: 'dialog-head' },
    h('strong', {}, 'Cost of the parts'),
    h('label', { class: 'cost-pick' }, h('span', {}, 'Boards'), boards),
    configs.length ? pick('Configuration', now.config, configs.map((c) => [c.id, c.name]), (id) => { now.config = id; update(); }) : null,
    currencies.length > 1 ? pick('Prefer', now.currency || now.report.currency, currencies.map((c) => [c, c]), (c) => { now.currency = c; update(); }) : null,
    h('span', { class: 'spacer' }), h('button', { onclick: () => dialog.close() }, 'Close'), helpButton('dialog/cost'));
}

function sourceRow(s) {
  const at = now.sources.get(s.id);
  const key = (text) => h('button', { class: 'outline small', onclick: () => openDialog('supplier-key', s.id, draw) }, text);
  const said = {
    asking: () => (at.of ? `Asking, ${at.done} of ${at.of}` : 'Asking…'), nokey: () => 'No key yet.', stopped: () => 'Stopped.',
    done: () => `${count(at.n, 'offer')}.`,
  }[at?.state]?.() ?? at?.message ?? '';
  return h('div', { class: 'cost-source' },
    h('label', { class: 'inline' }, h('input', { type: 'checkbox', checked: suppliers.isOn(s.id), onchange: (e) => { suppliers.setOn(s.id, e.target.checked); draw(); } }), s.name),
    s.key.length ? key(at?.state === 'nokey' ? 'How to get one…' : 'Key…') : null,
    said ? h('span', { class: ['key', 'limit', 'failed'].includes(at.state) ? 'problem' : 'muted' }, said) : null);
}

function side() {
  const list = now.sources.get('list');
  const any = suppliers.sources().some((s) => suppliers.isOn(s.id));
  return h('div', { class: 'cost-side' },
    h('section', {}, h('h3', {}, 'Ask for prices'), suppliers.sources().map(sourceRow),
      now.asking ? h('button', { class: 'outline', onclick: () => now.asking?.abort(new Error('Stopped.')) }, 'Stop')
        : h('button', { class: 'primary', disabled: !any, onclick: act(askPrices) }, 'Ask for prices'),
      h('p', { class: 'muted' }, 'Only the part numbers of the design go to the suppliers you tick, and to Digi-Key the country and currency set there.')),
    h('section', {}, h('h3', {}, 'Your own prices'),
      h('p', { class: 'muted' }, 'A CSV file with the columns mpn, quantity and price. It can also have currency, supplier, number, minimum, multiple and stock.'),
      list ? h('p', {}, `${list.message}: ${count(list.n, 'offer')}.`) : null,
      h('div', { class: 'actions' }, h('button', { class: 'outline', onclick: act(readList) }, 'Read a price list…'),
        list ? h('button', { onclick: () => { now.offers.delete('list'); now.sources.delete('list'); update(); } }, 'Leave it out') : null)));
}

const STATES = { short: ['warning', 'Not enough in stock'], noPrice: ['error', 'No price'], notFound: ['error', 'Not found'], noNumber: ['error', 'No part number'] };

function row(line) {
  const { buy } = line;
  const [dot, text] = STATES[line.state] || ['ok', ''];
  const refs = line.refs.join(', ');
  const label = (o) => `${o.seller || suppliers.sourceName(o.source)} ${o.number || o.mpn}${o.packaging ? `, ${o.packaging}` : ''}${o.total ? `: ${suppliers.money(o.total, o.currency)}` : ''}`;
  const offer = line.offers.length > 1
    ? h('select', { 'aria-label': `Offer for ${refs}`, onchange: (e) => { now.choose[line.key] = e.target.value; update(); } }, line.offers.map((o) => h('option', { value: o.id, selected: o.id === buy?.id }, label(o))))
    : buy ? `${buy.seller || suppliers.sourceName(buy.source)} ${buy.number}` : '';
  const why = { pack: 'smallest quantity or multiple', cheaper: 'the larger quantity costs less' }[buy?.more];
  const asked = now.sources.size > 0;
  const notes = [...(buy?.notes || []), ...(why && buy.buy > line.needed ? [`Buys ${buy.buy.toLocaleString()}: ${why}.`] : [])];
  return h('tr', {},
    h('td', { class: 'refs', title: refs }, refs),
    h('td', {}, h('div', {}, line.value), h('div', { class: 'muted' }, line.mpn || Object.values(line.numbers || {})[0] || '')),
    h('td', { class: 'n' }, line.needed.toLocaleString()),
    h('td', { class: 'n' }, buy ? buy.buy.toLocaleString() : ''),
    h('td', { class: 'offer' }, offer, notes.map((t) => h('div', { class: 'muted' }, t)), buy?.page && !isDesktop ? h('a', { href: buy.page, target: '_blank', rel: 'noopener noreferrer' }, `Page at ${buy.seller || suppliers.sourceName(buy.source)}`) : null),
    h('td', { class: 'n' }, buy?.price ? suppliers.money(buy.price, buy.currency) : ''),
    h('td', { class: 'n' }, buy?.total ? suppliers.money(buy.total, buy.currency) : ''),
    h('td', {}, line.state === 'priced' ? h('span', { class: 'muted' }, buy.stock == null ? 'stock not stated' : `${buy.stock.toLocaleString()} in stock`)
      : asked || line.state === 'noNumber' ? h('span', { class: 'cost-state' }, h('span', { class: 'dot ' + dot }), text) : null,
    ['noNumber', 'notFound', 'noPrice'].includes(line.state) && (asked || line.state === 'noNumber') ? h('button', { class: 'outline small', onclick: () => choosePart(line) }, 'Choose a part…') : null));
}

/** Look for the part of a line; the dialog comes back with it. */
function choosePart(line) {
  const size = /_(\d{4})_/.exec(line.footprint)?.[1] || '';
  // Shops write 10n as 10nF.
  const unit = /[pnuµm]$/.test(line.value) ? { C: 'F', L: 'H' }[line.refs[0].replace(/\d+$/, '')] || '' : '';
  openPicker('parts', { target: line.refs, query: line.mpn || (/^\d/.test(line.value) ? `${line.value}${unit} ${size}`.trim() : ''), done: update });
}

function totals(r) {
  const without = [r.unpriced ? `${count(r.unpriced, 'line')} without a price ${r.unpriced === 1 ? 'is' : 'are'} not in the total` : '', r.short ? `${count(r.short, 'line')} not in stock in that number` : ''].filter(Boolean);
  return h('div', { class: 'cost-totals' },
    r.totals.length ? r.totals.map((t) => h('div', { class: 'cost-total' },
      h('strong', {}, suppliers.money(t.total, t.currency)),
      h('span', { class: 'muted' }, `${suppliers.money(t.perBoard, t.currency)} per board, ${count(t.lines, 'line')}`)))
      : h('div', { class: 'cost-total' }, h('strong', {}, 'No prices yet'), h('span', { class: 'muted' }, 'Ask the suppliers, or read a price list.')),
    h('div', { class: 'cost-without' }, r.totals.length > 1 ? h('div', { class: 'muted' }, 'Different currencies are not added up.') : null,
      r.totals.length || r.short ? without.map((t) => h('div', {}, h('span', { class: 'dot warning' }), t)) : null));
}

function draw() {
  if (!dialog?.open) return;
  const r = now.report;
  const scroll = [...dialog.querySelectorAll('.cost-lines, .cost-side')].map((el) => [el.className, el.scrollTop]);
  const from = r ? [...new Map(r.lines.filter((l) => l.buy).map((l) => [`${l.buy.source}|${suppliers.day(l.buy.date)}`, `${suppliers.sourceName(l.buy.source)}, ${suppliers.day(l.buy.date)}`])).values()] : [];
  const held = r?.lines.some((l) => l.buy && suppliers.sourceById(l.buy.source)?.keep === false);
  dialog.replaceChildren(head(),
    h('div', { class: 'cost-body' }, side(),
      r?.lines.length ? h('div', { class: 'cost-main' }, totals(r), h('div', { class: 'cost-lines' }, h('table', {},
        h('thead', {}, h('tr', {}, ['Parts', 'Value', 'Needed', 'Buy', 'Offer', 'Each', 'Total', ''].map((t, i) => h('th', { class: [2, 3, 5, 6].includes(i) ? 'n' : '' }, t)))),
        h('tbody', {}, r.lines.map(row)))))
        : h('div', { class: 'empty' }, now.error || 'There are no parts to buy.')),
    h('div', { class: 'dialog-foot' },
      h('span', { class: 'muted cost-from' }, from.length ? `Prices from ${from.join('; ')}. Without tax and shipping.${held ? ' Mouser’s prices are left out of the file, as its terms seem not to allow storing them.' : ''}` : 'Prices are not stored in the project.'),
      h('span', { class: 'spacer' }), h('button', { class: 'primary', disabled: !r?.lines.length, onclick: act(save) }, 'Save as CSV…')));
  for (const [name, top] of scroll) { const el = dialog.querySelector('.' + name.split(' ')[0]); if (el) el.scrollTop = top; }
}

function open() {
  now.config = configurations().some((c) => c.id === state.config) ? state.config : configurations()[0]?.id ?? null;
  now.choose = {};
  openDialog('cost');
  update();
}

register({
  id: 'parts',
  menu: [{ menu: 'tools', group: 'Parts', label: 'Cost of the parts…', action: open }],
  dialogs: [
    { id: 'cost', className: 'sheet-dialog cost-dialog', mount: (el) => { dialog = el; el.addEventListener('close', () => now.asking?.abort(new Error('Stopped.'))); } },
    { id: 'supplier-key', className: 'sheet-dialog', mount() {}, open: (el, id, done) => void openSetup(el, id, done) },
  ],
});

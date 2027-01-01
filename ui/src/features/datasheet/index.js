// A part from a datasheet: open a PDF, get its pins and the size of its package next to the page they
// were read from, correct them, and go on to the footprint and symbol editors, which save.
//
// The PDF is read here, in the page. A model is asked only when the user presses the button that says
// which pages go where. What it answers is checked against the text (answer.js) and put into the same
// draft (draft.js).

import { register, style, openDialog, helpButton } from '../../shell.js';
import { h, icon, toast, fail } from '../../ui.js';
import { call } from '../../core.js';
import { setTool, setMode } from '../../store.js';
import { nextFrame } from '../../frame.js';
import { confirm } from '../../platform.js';
import * as lib from '../../library.js';
import { renderPreview } from '../../render.js';
import { renderFootprintPreview } from '../../board/render.js';
import { catalog, footprintByName } from '../../board/board.js';
import { PIN_TYPES, openSymbolEditor } from '../../libedit/symbol.js';
import { openFootprintEditor } from '../../libedit/footprint.js';
import { currentService, isLocal, originOf } from '../assistant/services.js';
import { ask } from '../assistant/transport.js';
import { FIELDS, OPTIONAL, hasOrder, makeDraft, merge, newPin, open, settle, doubts, problems, wizardSpec, sides, values } from './draft.js';
import { standards } from './standard.js';
import { MAX_PAGES, question, check } from './answer.js';
import { read } from './read.js';

style(new URL('./datasheet.css', import.meta.url));

const KINDS = [['dual', 'Pads on two sides'], ['quad', 'Pads on four sides'], ['dip', 'Two rows of holes (DIP)'], ['grid', 'Balls (BGA)'], ['chip', 'Two pads']];
const LABEL = {
  pins: ['Pins', '', 'Without a pad in the middle'], sidePins: ['Left and right', '', 'Pins on the left and on the right, when they differ from top and bottom'],
  columns: ['Columns', ''], rows: ['Rows', ''], emptyMiddle: ['Empty middle', '', 'Columns and rows without balls in the middle'],
  pitch: ['Pitch', 'mm', 'Between the centres of neighbouring pins'], distance: ['Row distance', 'mm', 'From the centre of a pad to the centre of the one across'], distanceY: ['Top to bottom', 'mm', 'The same distance from top to bottom, when it differs'],
  padLength: ['Pad length', 'mm', 'Away from the body'], padWidth: ['Pad width', 'mm', 'Along the row'], drill: ['Hole', 'mm'],
  bodyW: ['Body width', 'mm', 'Across, from left to right, without the leads'], bodyL: ['Body length', 'mm', 'From top to bottom'],
  epW: ['Middle pad width', 'mm', 'Pad under the part; empty for none'], epL: ['Middle pad length', 'mm'], height: ['Height', 'mm', 'The largest height above the board; the 3D view uses it'],
};
const NAMES = { text: 'Read from the text', model: 'From the model', both: 'Text and model agree', user: 'Entered or confirmed by you' };
const ZOOMS = [1, 1.35, 1.8, 2.5, 3.5];

let dialog = null;
/** What the dialog shows; null until a file was opened. */
let now = null;
let els = {};
/** Counts files, so that the reading of an earlier one stops mattering. */
let turn = 0;

const plural = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;
const slug = (name) => name.trim().replace(/[^\w.+-]+/g, '_');
const show = (n) => String(Math.round(n * 1000) / 1000);
const listPages = (pages) => { const s = [...pages].sort((a, b) => a - b); return s.length < 2 ? s.join('') : `${s.slice(0, -1).join(', ')} and ${s.at(-1)}`; };

// ---- opening a file -----------------------------------------------------------------------------------------------

function chooseFile() {
  const input = h('input', { type: 'file', accept: '.pdf,application/pdf' });
  input.addEventListener('change', () => { if (input.files[0]) void openFile(input.files[0]); });
  input.click();
}

const changed = () => !!now?.draft && (now.edited || values(now.draft).some(([, v]) => v.changed));

/** Read a PDF; `file` is a File or anything with a name and arrayBuffer(). */
export async function openFile(file) {
  if (changed() && !await confirm('Open another datasheet? What you have corrected for this one is lost.')) return;
  const mine = ++turn;
  now?.stop?.abort();
  void now?.sheet?.close();
  const stop = new AbortController();
  now = { name: file.name, stop, sheet: null, reading: null, draft: null, page: 1, zoom: 0, active: null, at: 0, error: '', model: fresh() };
  draw();
  try {
    const { openPdf } = await import('./pdf.js');
    const sheet = await openPdf(new Uint8Array(await file.arrayBuffer()));
    if (mine !== turn) return void sheet.close();
    now.sheet = sheet;
    draw();
    const reading = await read(sheet, { name: file.name, signal: stop.signal, onPage: (n) => { now.at = n; if (els.progress) els.progress.textContent = `Reading page ${n} of ${sheet.count} …`; } });
    if (mine !== turn) return;
    now.reading = reading;
    now.packs = packList(reading);
    pickPackage(now.packs[0] || null);
  } catch (err) {
    if (mine !== turn) return;
    now.error = String(err.message || err);
  }
  draw();
}

/** The packages to choose from: those with sizes first, then those that are only named with the pins. */
function packList({ packages, sets }) {
  const out = packages.map((p) => ({ ...p }));
  for (const s of sets) for (const p of s.packs) {
    const pins = p.pins || s.pins.filter((q) => !q.pad).length;
    if (out.some((o) => o.name === p.name || (o.family === p.family && (!o.pins || !p.pins || o.pins === p.pins) && (p.pins || o.pins === pins)))) continue;
    out.push({ name: p.name, family: p.family, kind: p.kind, pins, page: s.page, pages: [], fields: {} });
  }
  const pinned = (p) => (setFor(p, sets) ? 0 : 1);
  return out.sort((a, b) => pinned(a) - pinned(b) || (a.pages.length ? 0 : 1) - (b.pages.length ? 0 : 1));
}

/** The pins that go with a package: by its name, else by the number of them. */
export function setFor(pack, sets) {
  if (!pack) return sets[0] || null;
  const count = (s) => s.pins.filter((p) => !p.pad).length;
  return sets.find((s) => s.packs.some((p) => p.name === pack.name))
    || sets.find((s) => s.packs.some((p) => p.family === pack.family) && (!pack.pins || count(s) === pack.pins))
    || sets.find((s) => !s.packs.length && pack.pins && count(s) === pack.pins)
    || sets.find((s) => pack.pins && count(s) === pack.pins)
    // A middle pad that the table counts as one more pin.
    || sets.find((s) => pack.pins && count(s) === pack.pins + 1 && /^(V?GND|VSS|EP|PAD|.*PAD)$/i.test(s.pins.find((p) => p.number === String(pack.pins + 1))?.name || '')) || null;
}

function pickPackage(pack, set = setFor(pack, now.reading.sets)) {
  const before = now.draft;
  now.pack = pack;
  now.set = set;
  now.draft = makeDraft({ part: now.reading.part, set, pack, clockwise: now.reading.clockwise });
  if (before) now.draft.part = before.part;
  now.edited = false;
  now.model = { ...fresh(), said: null };
  now.found = standards(catalog(), pack).slice(0, 8);
  chooseFootprint();
  const place = set?.places[0] || (pack?.pages[0] && { page: pack.pages[0] });
  now.page = place?.page || 1;
  now.active = null;
  now.model.pages = wantedPages().join(', ');
}

/** The first choice of footprint: the pads of the datasheet when it shows them, else one of the same size. */
function chooseFootprint() {
  const { land } = now.draft;
  const shown = land.kind && ['distance', 'padLength', 'padWidth'].every((k) => !land.fields[k] || (land.fields[k].value && !land.fields[k].doubt));
  const best = now.found[0];
  if (!shown && best && (best.sure || !land.kind || !wizardSpec(now.draft))) useStandard(best.id);
}
function useStandard(id) {
  const { land } = now.draft;
  const f = now.found.find((x) => x.id === id);
  land.standard = id;
  land.fit = id ? { value: id, by: 'text', place: null, doubt: f?.sure ? '' : f?.note || 'Compare the size with the datasheet.' } : null;
}

// ---- asking a model ------------------------------------------------------------------------------------------------

const fresh = () => ({ pages: '', pictures: true, busy: null, error: '', notes: '', from: '' });

/** The pages that matter for this package: its pins, its sizes, and pages that have them as a picture. */
function wantedPages() {
  const { reading, set, pack } = now;
  const pins = set ? [...new Set(set.places.map((p) => p.page))] : [];
  const size = pack?.pages || [];
  const guess = [...(pins.length ? [] : reading.pictured), ...(size.length ? [] : [...reading.pictured, ...reading.empty])];
  const all = [...new Set([...pins, ...size, ...guess])].slice(0, MAX_PAGES);
  return (all.length ? all : [1]).sort((a, b) => a - b);
}

/** "3, 5-7" as numbers, or an Error that says what is wrong. */
export function parsePages(text, count) {
  const out = new Set();
  for (const part of text.split(/[,;\s]+/).filter(Boolean)) {
    const m = /^(\d+)(?:[-–](\d+))?$/.exec(part);
    if (!m) throw new Error(`"${part}" is not a page.`);
    const [from, to] = [+m[1], +(m[2] || m[1])];
    if (from < 1 || to > count || to < from) throw new Error(`There is no page ${m[0]}; the file has ${count}.`);
    if (to - from >= MAX_PAGES) throw new Error(`Choose at most ${MAX_PAGES} pages.`);
    for (let i = from; i <= to; i++) out.add(i);
  }
  if (!out.size) throw new Error('Choose the pages to send.');
  if (out.size > MAX_PAGES) throw new Error(`Choose at most ${MAX_PAGES} pages.`);
  return [...out].sort((a, b) => a - b);
}

/** Send what the dialog said it would send: `said` is { service, pages, list, pictures } as it was shown. */
async function askModel(said) {
  const service = currentService();
  const { model, sheet } = now, mine = turn, draft = now.draft;
  const { list } = said;
  if (!service || model.busy) return;
  if (said.pages !== model.pages || said.pictures !== model.pictures || said.service !== `${service.url} ${service.model}`) return drawSide();
  const stop = new AbortController();
  Object.assign(model, { busy: stop, error: '', notes: '' });
  drawSide();
  try {
    const pages = new Map();
    for (const n of list) pages.set(n, await sheet.page(n));
    const pictures = [];
    if (model.pictures) for (const n of list) { stop.signal.throwIfAborted(); pictures.push({ n, data: await sheet.picture(n) }); }
    const q = question({ pages: [...pages.values()], pictures, package: now.pack?.name || '', part: draft.part.name.value });
    const reply = await ask(service, q, { signal: stop.signal });
    const answer = check(reply, pages);
    if (mine !== turn || now.draft !== draft) return;
    merge(draft, answer);
    now.edited = true;
    model.notes = answer.notes;
    model.from = `${service.model} at ${new URL(service.url).host}, ${pages.size === 1 ? 'page' : 'pages'} ${listPages(list)}`;
    const place = answer.pins[0]?.place;
    if (place) now.page = place.page;
  } catch (err) {
    if (mine !== turn) return;
    model.error = stop.signal.aborted ? '' : String(err.message || err);
  }
  model.busy = null;
  if (mine === turn && dialog.open) draw();
}

// ---- going on to the editors -----------------------------------------------------------------------------------------

/** The box symbol of the draft, or null when it cannot be made yet. */
function symbolOf(footprint) {
  const { part, pins, height } = now.draft;
  const name = part.name.value.trim() || 'Component';
  const props = { value: name, ...(footprint ? { footprint } : {}), ...(height.value ? { height: String(height.value) } : {}) };
  try {
    return call('symbol.box', { spec: { id: 'user:' + slug(name), name, prefix: part.prefix.value.trim() || 'U', description: part.description.value.trim(), keywords: name.toLowerCase(), category: lib.LIB_MINE, pins: sides(pins.filter((p) => p.number.value.trim())), props } });
  } catch { return null; }
}

/** The footprint of the draft: { footprint } or { error }. */
function footprintOf() {
  const { land } = now.draft;
  if (land.standard) { const f = footprintByName(land.standard); return f ? { footprint: f } : { error: 'This footprint could not be found.' }; }
  const spec = wizardSpec(now.draft);
  if (!spec) return { error: land.kind ? 'Fill in the missing values to see the footprint.' : '' };
  try { return { footprint: call('footprint.wizard', { spec }) }; } catch (err) { return { error: err.message }; }
}

function goOn() {
  if (problems(now.draft).length || allDoubts().length) return;
  const { draft } = now;
  // An editor that is closed without saving leads back to the review.
  const comesBack = (editor) => [...document.querySelectorAll('dialog[open]')].at(-1)?.addEventListener('close', () => { if (!editor.saved && now?.draft === draft) openDialog('datasheet'); }, { once: true });
  const symbol = (footprint) => {
    const sym = symbolOf(footprint);
    if (!sym) return toast('The symbol could not be made from these pins.', 'error');
    const editor = {};
    openSymbolEditor({ symbol: { ...sym, _draft: true }, onSave: (made) => { editor.saved = true; now.edited = false; setMode('schematic'); setTool('place', { symbol: made }); } });
    comesBack(editor);
  };
  dialog.close();
  const spec = wizardSpec(draft);
  if (!spec) return symbol(draft.land.standard);
  const editor = {};
  openFootprintEditor({ spec, pins: draft.pins.map((p) => p.number.value.trim()), onSave: (fp) => { editor.saved = true; symbol(fp.id); } });
  comesBack(editor);
}

/** Everything still to look at, the choice of footprint included: [name, value, key of its row]. */
function allDoubts() {
  const list = doubts(now.draft);
  if (open(now.draft.land.fit) && now.draft.land.standard) list.push(['Footprint', now.draft.land.fit]);
  return list;
}

// ---- the page on the left ----------------------------------------------------------------------------------------------

let drawing = null;
let watched = 0;

/** Show a page, and where on it `place` is. */
function goTo(page, place = null) {
  now.active = place;
  if (page !== now.page) { now.page = page; drawPage(); } else drawMarks();
}

function drawPage() {
  const { sheet } = now;
  els.pageBar.replaceChildren(
    h('button', { title: 'Page before', disabled: now.page <= 1, onclick: () => goTo(now.page - 1) }, '‹'),
    h('input', { type: 'text', inputMode: 'numeric', value: String(now.page), 'aria-label': 'Page', onchange: (e) => { const n = Math.round(+e.target.value); if (n >= 1 && n <= sheet.count) goTo(n); else e.target.value = now.page; } }),
    h('span', { class: 'muted' }, `of ${sheet.count}`),
    h('button', { title: 'Next page', disabled: now.page >= sheet.count, onclick: () => goTo(now.page + 1) }, '›'),
    h('span', { class: 'grow' }),
    h('button', { title: 'Smaller', disabled: !now.zoom, onclick: () => { now.zoom--; drawPage(); } }, '−'),
    h('button', { title: 'Larger', disabled: now.zoom >= ZOOMS.length - 1, onclick: () => { now.zoom++; drawPage(); } }, '+'),
  );
  const mine = ++watched;
  void (async () => {
    try {
      const page = await sheet.page(now.page);
      if (mine !== watched) return;
      const width = Math.max(200, els.view.clientWidth - 24) * ZOOMS[now.zoom];
      els.paper.style.width = `${width}px`;
      els.paper.style.height = `${(width * page.height) / page.width}px`;
      now.shown = page;
      drawMarks();
      drawing?.cancel();
      const canvas = h('canvas', {});
      drawing = await sheet.render(page.n, canvas, (width / page.width) * (window.devicePixelRatio || 1));
      await drawing.done;
      if (mine !== watched) return;
      els.paper.querySelector('canvas')?.remove();
      els.paper.prepend(canvas);
    } catch (err) {
      if (mine === watched && err?.name !== 'RenderingCancelledException') { console.error(err); els.marks.replaceChildren(h('p', { class: 'error' }, 'This page cannot be drawn.')); }
    }
  })();
}

/** Boxes over the page: every value that was read here, and the one in question. */
function drawMarks() {
  const page = now.shown;
  if (!page || page.n !== now.page) return;
  const box = ([x, y, w, hh], className, more = {}) => h('div', { class: className, style: `left:${((x - 2) / page.width) * 100}%;top:${((y - 2) / page.height) * 100}%;width:${((w + 4) / page.width) * 100}%;height:${((hh + 4) / page.height) * 100}%`, ...more });
  const list = [];
  const seen = new Set();
  for (const [key, v] of rows()) {
    if (v.place?.page !== page.n || !v.place.box) continue;
    const id = v.place.box.map(Math.round).join();
    if (seen.has(id)) continue;
    seen.add(id);
    list.push(box(v.place.box, `mark${open(v) ? ' doubt' : ''}`, { onclick: () => { now.active = v.place; drawMarks(); reveal(key); } }));
  }
  const active = now.active?.page === page.n && now.active.box;
  const at = active ? box(active, 'mark active') : null;
  els.marks.replaceChildren(...list, ...(at ? [at] : []));
  if (at) at.scrollIntoView({ block: 'nearest', inline: 'nearest' });
}

/** Every value of the draft with the key of its row. */
function rows() {
  const { draft } = now;
  if (!draft) return [];
  return [
    ['name', draft.part.name], ['description', draft.part.description],
    ...(draft.land.standard ? [['fit', draft.land.fit]] : Object.entries(draft.land.fields)), ['height', draft.height], ['order', hasOrder(draft) && draft.order],
    ...draft.pins.flatMap((p) => [[`${p.key}-number`, p.number], [`${p.key}-name`, p.name], [`${p.key}-type`, p.type]]),
  ].filter(([, v]) => v);
}

function reveal(key) {
  const row = els.side.querySelector(`[data-row="${key}"]`);
  if (!row) return;
  row.scrollIntoView({ block: 'center' });
  row.querySelector('input, select')?.focus();
}

// ---- the values on the right --------------------------------------------------------------------------------------------------

/** Redraw the values and keep the place and the field the user is in. */
function drawSide() {
  const top = els.side.scrollTop;
  const key = document.activeElement?.closest?.('[data-row]')?.dataset.row;
  els.side.replaceChildren(...sideParts());
  els.side.scrollTop = top;
  if (key) els.side.querySelector(`[data-row="${key}"]`)?.querySelector('input, select')?.focus({ preventScroll: true });
  drawFoot();
  drawPreviews();
  drawMarks();
}

/** After a change: let the field that is left lose its focus first. */
const later = () => nextFrame(() => { if (now?.draft && dialog.open) drawSide(); });

/** A button that says where a value is from; a click shows the place. */
function source(v) {
  const name = v.by === 'user' ? NAMES.user : `${NAMES[v.by]}${v.place ? `, page ${v.place.page}` : ''}${v.place?.text ? `: "${v.place.text}"` : ''}`;
  if (!v.place) return h('span', { class: 'from muted', title: name }, v.by === 'model' ? 'model' : v.by === 'user' ? 'you' : '');
  return h('button', { class: `from${v.by === 'model' ? ' model' : ''}`, title: name, onclick: () => goTo(v.place.page, v.place) }, `p. ${v.place.page}`);
}

/** The doubt about a value with a button to say that it is right. */
const doubtLine = (v, what) => (open(v) ? h('div', { class: 'doubt-line' }, h('span', {}, v.doubt), h('button', { class: 'small', 'aria-label': `${what} is right`, onclick: () => { settle(v); drawSide(); } }, 'Looks right')) : null);
const ring = (v) => (open(v) ? ' doubt' : '');

function textRow(key, label, v, { placeholder = '' } = {}) {
  return h('div', { class: `row${ring(v)}`, dataset: { row: key } }, h('label', {}, label),
    h('input', { type: 'text', value: v.value, placeholder, 'aria-label': label, onfocus: () => v.place && goTo(v.place.page, v.place), onchange: (e) => { settle(v, e.target.value.trim()); later(); } }), source(v), doubtLine(v, label));
}

function numberRow(key, v) {
  const [label, unit, title] = LABEL[key];
  const optional = OPTIONAL.has(key) || key === 'height';
  return h('div', { class: `row${ring(v)}`, dataset: { row: key }, title: title || '' }, h('label', {}, label),
    h('span', { class: 'number' }, h('input', {
      type: 'text', inputMode: 'decimal', value: v.value ? show(v.value) : '', placeholder: optional ? 'none' : '?', 'aria-label': label,
      onfocus: () => v.place && goTo(v.place.page, v.place),
      onchange: (e) => {
        const n = Number(e.target.value.trim().replace(',', '.'));
        if (!Number.isFinite(n) || n < 0 || n > 1000) { e.target.value = v.value ? show(v.value) : ''; return toast('This is not a number that can be used here.', 'error'); }
        settle(v, n || null);
        later();
      },
    }), h('span', { class: 'muted' }, unit)), source(v), v.value || optional ? doubtLine(v, label) : h('div', { class: 'doubt-line' }, h('span', {}, v.doubt || 'Not filled in.')));
}

function choices() {
  const { reading, packs, pack, set } = now;
  const other = async (fn) => { if (!changed() || await confirm('Choose another one? What you have corrected in the pins and sizes is lost.')) { fn(); } draw(); };
  const packName = (p) => `${p.name}${p.pages.length ? `, ${p.pages.length > 1 ? 'pages' : 'page'} ${listPages(p.pages)}` : ', no size in the text'}`;
  const setName = (s) => `${plural(s.pins.length, 'pin')}${s.label ? `, ${s.label.slice(0, 50)}` : ''}, page ${s.page}`;
  return h('section', {},
    packs.length ? h('div', { class: 'row' }, h('label', {}, 'Package'), h('select', { 'aria-label': 'Package', onchange: (e) => other(() => pickPackage(packs[+e.target.value])) }, packs.map((p, i) => h('option', { value: String(i), selected: p === pack }, packName(p))))) : h('p', { class: 'muted' }, 'No package was found in the text of this datasheet.'),
    reading.sets.length > 1 || (reading.sets.length && !set) ? h('div', { class: 'row' }, h('label', {}, 'Pins'), h('select', { 'aria-label': 'Pins', onchange: (e) => other(() => pickPackage(pack, reading.sets[+e.target.value])) }, set ? null : h('option', { value: '', selected: true, disabled: true }, 'None fits this package'), reading.sets.map((s, i) => h('option', { value: String(i), selected: s === set }, setName(s))))) : null,
    reading.sets.length ? null : h('p', { class: 'muted' }, 'No pins were found in the text. A model may read them from a drawing, or you can type them below.'));
}

function modelPart() {
  const { model, sheet } = now;
  const service = currentService();
  const setUp = (label) => h('button', { onclick: () => openDialog('assistant-setup') }, label);
  const text = 'The values here were read without a model. A model can read drawings and pictures as well, and its answer is checked against the text.';
  if (!service) return h('section', { class: 'model' }, h('h3', {}, 'Ask a model'), h('p', { class: 'muted' }, text), h('div', { class: 'buttons' }, setUp('Choose a service…')));
  let list = null, wrong = '';
  try { list = parsePages(model.pages, sheet.count); } catch (err) { wrong = err.message; }
  const said = { service: `${service.url} ${service.model}`, pages: model.pages, pictures: model.pictures, list };
  const host = new URL(service.url).host;
  const goes = isLocal(service.url) ? `${originOf(service.url)}, a program on this computer` : originOf(service.url);
  return h('section', { class: 'model' }, h('h3', {}, 'Ask a model'), h('p', { class: 'muted' }, text),
    h('div', { class: 'row', dataset: { row: 'pages' } }, h('label', {}, 'Pages'), h('input', { type: 'text', value: model.pages, disabled: !!model.busy, 'aria-label': 'Pages to send', placeholder: '3, 28-29', onchange: (e) => { model.pages = e.target.value; model.error = ''; later(); } })),
    h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked: model.pictures, disabled: !!model.busy, onchange: (e) => { model.pictures = e.target.checked; later(); } }), 'Send the pages as pictures, too. Needed for drawings; the model has to be one that sees pictures.'),
    h('p', { class: 'goes' }, wrong || [`${list.length === 1 ? 'Page' : 'Pages'} ${listPages(list)} of ${now.name}, ${model.pictures ? 'as text and as pictures' : 'as text'}, and the names of part and package go to `, h('strong', {}, goes), `, model ${service.model}. Nothing of your project goes with them.${isLocal(service.url) ? '' : ' The service charges your account.'}`]),
    h('div', { class: 'buttons' },
      model.busy ? [h('span', { class: 'busy' }, 'The model is reading …'), h('button', { onclick: () => model.busy.abort() }, 'Stop')]
        : [h('button', { disabled: !list, onclick: () => askModel(said) }, list ? `Send ${plural(list.length, 'page')} to ${host}` : 'Send'), setUp('Another service…')]),
    model.error ? h('p', { class: 'error' }, model.error) : null,
    model.from ? h('p', { class: 'muted' }, `Read by ${model.from}.`) : null,
    model.notes ? h('p', { class: 'notes' }, h('strong', {}, 'Note of the model: '), model.notes) : null);
}

function footprintPart() {
  const { draft, found } = now;
  const { land } = draft;
  const fields = land.kind && !land.standard ? FIELDS[land.kind].filter((f) => f !== '|') : [];
  const pick = (v) => { now.edited = true; if (v === 'own') useStandard(''); else useStandard(v); drawSide(); };
  const known = land.standard && !found.some((f) => f.id === land.standard);
  const arrange = (kind) => {
    now.edited = true;
    const old = land.fields;
    land.kind = kind;
    land.fields = Object.fromEntries(FIELDS[kind].filter((f) => f !== '|').map((f) => [f, old[f] || { value: f === 'pins' ? draft.pins.filter((p) => !p.pad).length || null : null, doubt: OPTIONAL.has(f) || f === 'pins' ? '' : 'Not found in the text of the datasheet.', place: null, by: 'text' }]));
    drawSide();
  };
  return h('section', {}, h('h3', {}, 'Footprint'),
    h('div', { class: `row${ring(land.standard ? land.fit : null)}`, dataset: { row: 'fit' } }, h('label', {}, 'Use'), h('select', { 'aria-label': 'Footprint', onchange: (e) => pick(e.target.value) },
      h('option', { value: 'own', selected: !land.standard }, 'Pads from the numbers below'),
      found.map((f) => h('option', { value: f.id, selected: f.id === land.standard }, `${f.id.split(':').pop()}${f.sure ? ' (same size)' : ''}`)),
      known ? h('option', { value: land.standard, selected: true }, land.standard) : null), land.standard ? doubtLine(land.fit, 'Footprint') : null),
    land.standard ? null : h('div', { class: 'row' }, h('label', {}, 'Arrangement'), h('select', { 'aria-label': 'Arrangement', onchange: (e) => arrange(e.target.value) }, land.kind ? null : h('option', { value: '', selected: true, disabled: true }, 'Choose'), KINDS.map(([v, l]) => h('option', { value: v, selected: v === land.kind }, l)))),
    h('div', { class: 'fields' }, fields.map((f) => numberRow(f, land.fields[f])), numberRow('height', draft.height)),
    hasOrder(draft) && open(draft.order) ? h('div', { class: 'row', dataset: { row: 'order' } }, h('label', {}, 'Order of the pads'), h('span', { class: 'grow' }, 'Clockwise'), source(draft.order), doubtLine(draft.order, 'Order of the pads')) : null,
    h('div', { class: 'preview' }, els.land = h('canvas', {}), els.landError = h('p', { class: 'muted' })));
}

function pinPart() {
  const { draft } = now;
  const kinds = draft.pins.filter((p) => open(p.type));
  const row = (p) => {
    const cell = (k, v, control) => h('td', { class: ring(v).trim(), dataset: { row: `${p.key}-${k}` } }, control);
    const notes = [p.name, p.number].filter(open);
    const place = p.name.place || p.number.place;
    const where = () => place && goTo(place.page, place);
    const edit = (v, label) => h('input', { type: 'text', value: v.value, 'aria-label': `${label} of pin ${p.number.value}`, onfocus: where, onchange: (e) => { settle(v, e.target.value.trim()); later(); } });
    return [
      h('tr', { class: notes.length ? 'has-note' : '' },
        cell('number', p.number, edit(p.number, 'Number')), cell('name', p.name, edit(p.name, 'Name')),
        cell('type', p.type, h('select', { 'aria-label': `Kind of pin ${p.number.value}`, title: p.type.doubt || '', onfocus: where, onchange: (e) => { settle(p.type, e.target.value); later(); } }, PIN_TYPES.map(([v, l]) => h('option', { value: v, selected: v === p.type.value }, l)))),
        h('td', {}, source(p.name)),
        h('td', {}, h('button', { class: 'icon', title: 'Take this pin out', 'aria-label': `Take pin ${p.number.value} out`, onclick: () => { draft.pins.splice(draft.pins.indexOf(p), 1); now.edited = true; drawSide(); } }, icon('trash')))),
      p.about ? h('tr', { class: 'about' }, h('td', {}), h('td', { colSpan: 4, title: p.about }, p.about)) : null,
      ...notes.map((v) => h('tr', { class: 'note' }, h('td', { colSpan: 5 }, doubtLine(v, `Pin ${p.number.value}`)))),
    ];
  };
  return h('section', {}, h('h3', {}, `Pins (${draft.pins.length})`),
    kinds.length ? h('div', { class: 'doubt-line block' }, h('span', {}, `${kinds.length === 1 ? 'The kind of one pin is a guess' : `The kinds of ${kinds.length} pins are guesses`}, marked below. The electrical check goes by them.`), h('button', { class: 'small', onclick: () => { kinds.forEach((p) => settle(p.type)); drawSide(); } }, 'They look right')) : null,
    h('table', { class: 'pins' }, h('thead', {}, h('tr', {}, ['Number', 'Name', 'Kind', 'From', ''].map((t) => h('th', {}, t)))), h('tbody', {}, draft.pins.flatMap(row).filter(Boolean))),
    h('div', { class: 'buttons' }, h('button', { onclick: () => { const p = newPin(String(draft.pins.length + 1)); draft.pins.push(p); now.edited = true; drawSide(); reveal(`${p.key}-name`); } }, 'Add a pin')),
    h('div', { class: 'preview tall' }, els.symbol = h('canvas', {})));
}

const sideParts = () => {
  const { part } = now.draft;
  return [
    choices(),
    h('section', {}, h('h3', {}, 'Part'), textRow('name', 'Name', part.name, { placeholder: 'As it is to be called' }), textRow('prefix', 'Letter', part.prefix), textRow('description', 'Description', part.description)),
    modelPart(), footprintPart(), pinPart(),
  ];
};

function drawPreviews() {
  nextFrame(() => {
    if (!dialog.open || !now?.draft) return;
    const { footprint, error } = footprintOf();
    els.land.hidden = !footprint;
    let text = error || '';
    if (footprint) {
      renderFootprintPreview(els.land, footprint);
      const have = new Set(footprint.pads.map((p) => p.number).filter(Boolean)), want = new Set(now.draft.pins.map((p) => p.number.value.trim()));
      const no = [...want].filter((n) => !have.has(n)), idle = [...have].filter((n) => !want.has(n));
      text = [want.size && no.length ? `No pad for ${no.length === 1 ? 'pin' : 'pins'} ${no.slice(0, 12).join(', ')}.` : '', want.size && idle.length ? `No pin for ${idle.length === 1 ? 'pad' : 'pads'} ${idle.slice(0, 12).join(', ')}.` : ''].filter(Boolean).join(' ');
      els.landError.className = text ? 'error' : 'muted';
    } else els.landError.className = 'muted';
    els.landError.textContent = text;
    const sym = now.draft.pins.length ? symbolOf('') : null;
    els.symbol.hidden = !sym;
    if (sym) renderPreview(els.symbol, sym);
  });
}

function drawFoot() {
  const left = allDoubts(), wrong = problems(now.draft);
  const next = () => {
    const keys = rows().filter(([, v]) => open(v));
    const at = keys.findIndex(([k]) => k === now.last);
    const [key, v] = keys[(at + 1) % keys.length];
    now.last = key;
    if (v.place) goTo(v.place.page, v.place);
    reveal(key);
  };
  els.foot.replaceChildren(...[
    h('span', { class: `grow ${left.length || wrong.length ? 'todo' : 'muted'}`, role: 'status' }, wrong[0] || (left.length ? `${plural(left.length, 'value')} marked for you to check. Correct ${left.length === 1 ? 'it' : 'them'}, or say ${left.length === 1 ? 'it is' : 'they are'} right.` : `${now.draft.land.standard || now.draft.land.kind ? '' : 'No footprint is chosen, so the part gets a symbol only. '}Nothing is saved until you save it in the editors that follow.`)),
    left.length ? h('button', { onclick: next }, 'Next to check') : null,
    h('button', { class: 'primary', disabled: !!(left.length || wrong.length), onclick: goOn }, wizardSpec(now.draft) ? 'Continue with the footprint' : 'Continue with the symbol'),
  ].filter(Boolean));
}

// ---- the dialog ----------------------------------------------------------------------------------------------------------------

function draw() {
  if (!dialog) return;
  const ready = !!now?.sheet;
  els.title.textContent = now ? now.name : 'Part from a datasheet';
  els.other.hidden = !now;
  els.foot.hidden = !now?.draft;
  els.body.className = `datasheet-body${ready ? '' : ' empty'}`;
  if (!ready) {
    els.body.replaceChildren(now && !now.error ? h('p', { class: 'muted' }, 'Opening …') : h('div', { class: 'welcome' },
      now?.error ? h('p', { class: 'error' }, now.error) : h('p', {}, 'Open the PDF of a datasheet, or drop it here. Pins and package sizes are read from its text on this computer; you compare them with the page and correct them.'),
      h('button', { class: 'primary', onclick: chooseFile }, 'Open a PDF…')));
    return;
  }
  els.body.replaceChildren(h('div', { class: 'left' }, els.pageBar, els.view), els.side);
  if (now.draft) drawSide();
  else els.side.replaceChildren(h('p', { class: now.error ? 'error' : 'muted' }, els.progress = h('span', {}, now.error || `Reading page ${now.at || 1} of ${now.sheet.count} …`)));
  nextFrame(() => { if (dialog.open && now?.sheet) drawPage(); });
}

function mount(el) {
  dialog = el;
  els = {
    title: h('strong', {}), other: h('button', { onclick: chooseFile }, 'Open another PDF…'),
    body: h('div', { class: 'datasheet-body' }), foot: h('div', { class: 'dialog-foot' }),
    pageBar: h('div', { class: 'page-bar' }), view: h('div', { class: 'view' }), side: h('div', { class: 'side' }),
  };
  els.paper = h('div', { class: 'paper' }, els.marks = h('div', { class: 'marks' }));
  els.view.append(els.paper);
  el.append(h('div', { class: 'dialog-head' }, els.title, h('span', { class: 'grow' }), els.other, h('button', { class: 'plain', onclick: () => el.close() }, 'Close'), helpButton('dialog/datasheet')), els.body, els.foot);
  el.addEventListener('dragover', (e) => e.preventDefault());
  el.addEventListener('drop', (e) => { e.preventDefault(); const f = [...(e.dataTransfer?.files || [])].find((x) => /\.pdf$/i.test(x.name) || x.type === 'application/pdf'); if (f) void openFile(f); else toast('Drop a PDF here.', 'error'); });
  el.addEventListener('close', () => now?.model?.busy?.abort());
  let width = 0;
  if (globalThis.ResizeObserver) new ResizeObserver(() => { const w = els.view.clientWidth; if (w && Math.abs(w - width) > 4 && now?.sheet) { width = w; drawPage(); if (now.draft && els.land) drawPreviews(); } }).observe(els.view);
}

/** The service may have been changed in the assistant's dialog. */
function watchSetup() {
  const setup = document.getElementById('assistant-setup');
  if (!setup || setup.dataset.datasheet) return;
  setup.dataset.datasheet = '1';
  setup.addEventListener('close', () => { if (dialog?.open && now?.draft) drawSide(); });
}

const start = () => openDialog('datasheet');
register({
  id: 'datasheet',
  menu: [{ menu: 'file', group: 'import', label: 'Part from a datasheet (PDF)…', order: 3, action: start }],
  commands: [{ id: 'datasheet', title: 'New part from a datasheet (PDF)', run: start }],
  dialogs: [{ id: 'datasheet', mount, open: () => { watchSetup(); draw(); } }],
});

// The component picker: search the library, or look for a part at all suppliers at once, preview, place.
// With `target` (references) it does not place: the part that is chosen is written into those parts.

import { register, openDialog, helpButton } from '../shell.js';
import { nextFrame } from '../frame.js';
import { h, icon, toast, fail } from '../ui.js';
import { call } from '../core.js';
import { isDesktop, confirm, fetchJson, openTextFiles } from '../platform.js';
import * as lib from '../library.js';
import * as kicad from '../kicad/index.js';
import { renderPreview } from '../render.js';
import { mutate } from '../store.js';
import { schematicComponent } from '../board/model.js';
import * as suppliers from '../suppliers.js';
import { fitFields, chosenFit, chosenSymbol } from './partfit.js';

let dialog, onPlace, onNew;
/** `asked` is what was searched for, `groups` what each source has to say to it, `hit` the part in view. */
const st = { mode: 'library', query: '', category: null, results: [], active: 0, target: null, asked: '', groups: new Map(), hit: null, loading: false, part: null, failed: '' };
const cache = new Map();
let els = {};
let searching = null;
let whenDone = null;
const NUMBERS = ['lcsc', 'mouser', 'digikey'];

export function initPicker(place, newComponent) {
  onPlace = place;
  onNew = newComponent;
  register({ id: 'picker', dialogs: [{ id: 'picker', mount }] });
}

function mount(el) {
  dialog = el;
  els.input = h('input', { placeholder: 'Search components…', spellcheck: false, oninput: onInput, onkeydown: onKey });
  els.modes = h('div', { class: 'seg' },
    h('button', { onclick: () => setMode('library') }, 'Library'),
    h('button', { onclick: () => setMode('parts'), title: 'Look for a part at LCSC, Mouser and Digi-Key' }, 'Suppliers'));
  els.cats = h('div');
  els.results = h('div');
  els.detail = h('div', { class: 'detail' });
  dialog.append(
    h('div', { class: 'dialog-head' }, els.modes, els.input, helpButton('dialog/picker')),
    h('div', { class: 'picker-body' }, els.cats, els.results, els.detail),
    els.foot = h('div', { class: 'dialog-foot' }),
  );
  dialog.addEventListener('click', (e) => { if (e.target === dialog) dialog.close(); });
  dialog.addEventListener('close', () => searching?.abort());
}

/**
 * Open it. With `target`, references of parts in the design, the part is chosen for those; `query` is
 * searched for and `done()` called after the choice.
 */
export function openPicker(mode = 'library', { target = null, query = '', done = null } = {}) {
  st.mode = target ? 'parts' : mode;
  st.target = target;
  st.query = query;
  els.input.value = query;
  st.active = 0;
  whenDone = done;
  if (target) clearSearch();
  if (!dialog.open) dialog.showModal();
  refresh();
  els.input.focus();
  if (!kicad.isReady()) void readKicad();
  if (query && st.mode === 'parts') void searchParts();
}

/** KiCad's libraries join the search once their index has been read, which is at the first use. */
async function readKicad() {
  try {
    await kicad.load();
  } catch (err) {
    st.trouble = String(err?.message || err);
  }
  if (dialog.open && st.mode === 'library') refresh();
}

function setMode(mode) {
  st.mode = mode;
  st.active = 0;
  refresh();
  els.input.focus();
}

function onInput() {
  st.query = els.input.value;
  st.active = 0;
  if (st.mode === 'library') refresh();
}

const hits = () => [...st.groups.values()].flatMap((g) => g.parts || []);

function onKey(e) {
  const online = st.mode === 'parts';
  const list = online ? hits() : st.results;
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    if (!list.length) return;
    const at = online ? list.indexOf(st.hit) : st.active;
    const next = (at + (e.key === 'ArrowDown' ? 1 : list.length - 1)) % list.length;
    if (online) choose(list[next]);
    else { st.active = next; renderResults(); renderDetail(); }
    els.results.querySelector('.active')?.scrollIntoView({ block: 'nearest' });
  } else if (e.key === 'Enter') {
    e.preventDefault();
    const q = st.query.trim();
    // Enter asks first, and takes the part once the words are the ones that were asked for.
    if (online && !(st.hit && (!q || st.asked === q))) void searchParts();
    else act();
  }
}

function refresh() {
  [...els.modes.children].forEach((b, i) => b.classList.toggle('active', (i === 0) === (st.mode === 'library')));
  els.modes.hidden = !!st.target;
  els.input.placeholder = st.mode === 'library' ? 'Search components…' : 'A part number, or words like "10k 0603", then Enter';
  els.foot.replaceChildren(...(st.target ? [h('span', { class: 'muted' }, `Choosing a part for ${st.target.join(', ')}`)] : [
    h('button', { class: 'outline', onclick: () => { dialog.close(); onNew(); } }, 'New component…'),
    h('button', { class: 'outline', onclick: importKicad }, 'Import KiCad library…'),
    h('button', { class: 'outline', title: 'Search all of KiCad’s symbols and footprints here as well', onclick: () => openDialog('kicad-libraries') }, kicad.inUse() ? 'KiCad’s libraries…' : 'Use KiCad’s libraries…')]),
  h('span', { class: 'spacer' }),
  h('span', { class: 'muted' }, st.mode === 'library' ? '↑ ↓ to choose · Enter to place' : 'Enter to search · ↑ ↓ to choose'),
  h('button', { onclick: () => dialog.close() }, 'Close'));
  if (st.mode === 'library') st.results = lib.search(st.query, st.category);
  renderCats();
  renderResults();
  renderDetail();
}

function renderCats() {
  els.cats.replaceChildren();
  if (st.mode === 'parts') return renderSources();
  const row = (name, count, value, user) => h('div', {
    class: 'row' + (st.category === value ? ' active' : ''),
    onclick: () => { st.category = value; st.active = 0; refresh(); },
  }, h('span', { class: 'name', title: name }, name), user && st.category !== value ? h('span', { class: 'tag' }, 'mine') : null, h('span', { class: 'count' }, count),
  user && st.category === value ? h('button', { class: 'icon small', title: `Delete the library ${name}`, 'aria-label': `Delete the library ${name}`, onclick: (e) => { e.stopPropagation(); removeLibrary(name, count); } }, icon('trash')) : null);
  els.cats.append(row('All', lib.libraryCount(), null));
  let theirs = false, ours = false;
  for (const c of lib.categories()) {
    if (c.team && !ours) els.cats.append(h('div', { class: 'cat-head' }, c.team));
    if (!c.team && ours) els.cats.append(h('div', { class: 'cat-head' }, 'Other parts'));
    ours = !!c.team;
    if (c.kicad && !theirs) els.cats.append(h('div', { class: 'cat-head' }, 'KiCad’s libraries'));
    theirs ||= !!c.kicad;
    els.cats.append(row(c.name, c.count, c.id, c.user));
  }
  if (st.trouble) els.cats.append(h('p', { class: 'warn source-note' }, st.trouble));
}

function renderResults() {
  els.results.replaceChildren();
  if (st.mode === 'library') {
    if (!st.results.length) {
      els.results.append(h('div', { class: 'empty' }, 'Nothing in the library matches. ',
        h('button', { class: 'outline', onclick: () => { setMode('parts'); if (st.query.trim()) void searchParts(); } }, 'Ask the suppliers instead')));
      return;
    }
    st.results.forEach((s, i) => {
      els.results.append(h('div', {
        class: 'result' + (i === st.active ? ' active' : ''),
        onclick: () => { st.active = i; renderResults(); renderDetail(); },
        ondblclick: placeCurrent,
      }, h('span', { class: 'title' }, s.name), h('span', { class: 'meta' }, s._lib), h('span', { class: 'desc' }, s.description || '')));
    });
    return;
  }
  renderFound();
}

// ---- suppliers ---------------------------------------------------------------------------------------

/** The sources, which of them are asked, and how each is doing. */
function renderSources() {
  const said = (g) => ({ searching: 'Searching…', nokey: 'No key yet', key: 'Key not accepted', limit: 'Limit reached', failed: 'Failed' }[g?.state] ?? (g?.state === 'done' ? `${g.parts.length} found` : ''));
  els.cats.append(...suppliers.sources().map((s) => {
    const g = st.groups.get(s.id);
    return h('div', { class: 'source' },
      h('label', { class: 'inline' }, h('input', { type: 'checkbox', checked: suppliers.isOn(s.id), onchange: (e) => { suppliers.setOn(s.id, e.target.checked); } }), h('span', { class: 'name' }, s.name)),
      h('span', { class: 'muted' }, said(g)),
      s.key.length ? h('button', { class: 'outline small', onclick: () => setUp(s.id) }, 'Key…') : null);
  }),
  h('p', { class: 'muted source-note' }, 'What you search for goes to the services you tick, when you press Enter.'),
  h('p', { class: 'muted source-note' }, 'LCSC parts come with symbol and footprint, from the EasyEDA / JLCEDA library (easyeda.com); its terms apply to them. For the others you choose both from the library.'));
}

function setUp(id) {
  openDialog('supplier-key', id, () => { if (st.asked && st.groups.has(id)) void searchOne(id, st.asked); });
}

function renderFound() {
  if (!st.groups.size) return void els.results.append(h('div', { class: 'empty' }, suppliers.sources().some((s) => suppliers.isOn(s.id)) ? 'Type what you need and press Enter.' : 'Tick a supplier on the left to search there.'));
  for (const [id, g] of st.groups) {
    const s = suppliers.sourceById(id);
    els.results.append(h('div', { class: 'found-head', title: s.about }, h('strong', {}, s.name), h('span', { class: 'muted' }, g.state === 'done' && g.parts.length ? `${g.parts.length} found` : '')));
    const note = (...content) => els.results.append(h('div', { class: 'found-note' }, ...content));
    if (g.state === 'searching') note('Searching…');
    else if (g.state === 'nokey') note(`${s.name} wants a key of your own, which is free. `, h('button', { class: 'outline small', onclick: () => setUp(id) }, 'How to get one…'));
    else if (g.state === 'done' && !g.parts.length) note(g.message || 'Nothing matches.');
    else if (g.state !== 'done') {
      note(g.message, ' ', g.state === 'key'
        ? h('button', { class: 'outline small', onclick: () => setUp(id) }, 'Enter it again…')
        : h('button', { class: 'outline small', onclick: () => void searchOne(id, st.asked) }, 'Try again'));
    }
    for (const hit of g.parts || []) els.results.append(resultRow(hit));
  }
}

function resultRow(hit) {
  const first = hit.prices[0];
  const facts = [hit.package, hit.stock == null ? null : hit.stock ? `${hit.stock.toLocaleString()} in stock` : 'out of stock', /active/i.test(hit.lifecycle) ? null : hit.lifecycle].filter(Boolean).join(' · ');
  return h('div', { class: 'result' + (hit === st.hit ? ' active' : ''), onclick: () => choose(hit), ondblclick: act },
    h('span', { class: 'title' }, hit.mpn || hit.number, hit.basic ? h('span', { class: 'pill', style: 'margin-left:6px', title: 'JLCPCB basic part: no extended-part fee' }, 'basic') : null),
    h('span', { class: 'meta' }, first ? suppliers.money(first.price, hit.currency) : hit.number),
    h('span', { class: 'desc' }, [hit.description, facts].filter(Boolean).join(' — ')));
}

function clearSearch() {
  searching?.abort();
  Object.assign(st, { asked: '', groups: new Map(), hit: null, part: null, failed: '', loading: false });
}

/** Ask all sources that are ticked, each on its own: one that is slow or fails holds up no other. */
async function searchParts() {
  const q = st.query.trim();
  if (!q) return;
  clearSearch();
  st.asked = q;
  searching = new AbortController();
  const ids = suppliers.sources().map((s) => s.id).filter(suppliers.isOn);
  for (const id of ids) st.groups.set(id, { state: 'searching' });
  redraw();
  await Promise.all(ids.map((id) => searchOne(id, q)));
}

async function searchOne(id, q) {
  const { signal } = searching;
  const set = (group) => {
    if (signal.aborted) return;
    if (st.hit?.source === id) st.hit = null;
    st.groups.set(id, group);
    redraw();
    if (!st.hit && group.parts?.length) choose(group.parts[0]);
  };
  set({ state: 'searching' });
  let group;
  try {
    if (/^c\d{2,}$/i.test(q)) {
      // An LCSC number needs no search there, and means nothing to the others.
      if (id !== 'lcsc') return set({ state: 'done', parts: [], message: `${q.toUpperCase()} is a number of LCSC.` });
      if (!st.target) return set({ state: 'done', parts: [{ source: 'lcsc', seller: 'LCSC', number: q.toUpperCase(), mpn: '', description: 'LCSC number', package: '', stock: null, prices: [], notes: [], lifecycle: '', props: { lcsc: q.toUpperCase() } }] });
    }
    if (suppliers.needsKey(id) && !await suppliers.hasKey(id)) return set({ state: 'nokey' });
    const found = await suppliers.search(id, q, signal);
    group = found.problem ? { state: found.problem.kind, message: found.problem.message } : { state: 'done', parts: found.parts };
  } catch (err) {
    group = { state: 'failed', message: String(err?.message || err) };
  }
  set(group);
}

function redraw() {
  if (st.mode !== 'parts') return;
  renderCats();
  renderResults();
  renderDetail();
}

/** Does this part bring its own symbol and footprint? When LCSC has none, they are chosen as for the others. */
const bringsOwn = (hit) => hit?.source === 'lcsc' && !st.target && !st.failed;

function choose(hit) {
  st.hit = hit;
  st.part = null;
  st.failed = '';
  st.loading = false;
  renderResults();
  if (bringsOwn(hit)) void loadPart(hit.number);
  else renderDetail();
}

/** What is known of a found part: stock, price steps, where it is from. */
function factsOf(hit) {
  const s = suppliers.sourceById(hit.source);
  const n = (x) => x.toLocaleString();
  const facts = [
    ['Maker', hit.manufacturer], ['Package', hit.package], ['Order number', hit.seller && hit.seller !== s.name ? `${hit.number} (${hit.seller})` : hit.number], ['Packed as', hit.packaging],
    ['Stock', hit.stock == null ? 'not stated' : n(hit.stock)], ['State', hit.lifecycle],
    ['Order', [hit.minimum > 1 ? `at least ${n(hit.minimum)}` : '', hit.multiple > 1 ? `in steps of ${n(hit.multiple)}` : ''].filter(Boolean).join(', ')],
  ].filter(([, v]) => v);
  return [
    h('dl', { class: 'facts' }, facts.flatMap(([k, v]) => [h('dt', {}, k), h('dd', {}, v)])),
    hit.prices.length ? h('table', { class: 'steps' }, h('tbody', {}, hit.prices.map((p) => h('tr', {}, h('td', {}, `${n(p.quantity)}+`), h('td', {}, suppliers.money(p.price, hit.currency)))))) : h('p', {}, 'No price stated.'),
    ...(hit.notes || []).map((t) => h('p', { class: 'warn' }, t)),
    webAddress('Datasheet', hit.datasheet), webAddress(`At ${s.name}`, hit.page),
    h('p', {}, `From ${s.name}, ${suppliers.day(hit.date)}.`),
  ].filter(Boolean);
}

/** The desktop app opens no web pages, so there the address is shown to be copied. */
function webAddress(label, url) {
  if (!url) return null;
  return h('p', { class: 'address' }, `${label}: `, isDesktop ? h('span', {}, url) : h('a', { href: url, target: '_blank', rel: 'noopener noreferrer' }, new URL(url).host));
}

function renderHit() {
  const hit = st.hit;
  if (!hit) return;
  const scroll = els.detail.scrollTop;
  const symbol = st.target ? null : chosenSymbol(hit);
  const canvas = symbol ? h('canvas', { class: 'preview' }) : null;
  const ready = st.target || chosenFit(hit);
  els.detail.replaceChildren(...[
    h('h3', {}, hit.mpn || hit.number), h('p', {}, hit.description), ...factsOf(hit),
    st.failed ? h('p', { class: 'warn' }, st.failed) : null,
    ...(st.target ? [] : fitFields(hit, renderDetail)), canvas,
    h('div', { class: 'actions' }, h('button', { class: 'primary', disabled: !ready, title: ready ? '' : 'Choose a symbol and a footprint first', onclick: act }, st.target ? `Use for ${st.target.length > 3 ? `${st.target.length} parts` : st.target.join(', ')}` : 'Place')),
  ].filter(Boolean));
  els.detail.scrollTop = scroll;
  if (canvas) nextFrame(() => renderPreview(canvas, symbol));
}

/** Write a found part into the parts with these references, as one step. */
export function usePart(refs, hit) {
  const units = refs.flatMap((r) => schematicComponent(r)?.units || []);
  if (!units.length) return fail(new Error(`${refs.join(', ')} cannot be found in the design.`));
  mutate((project) => {
    for (const u of units) {
      const part = project.sheets.find((s) => s.id === u.sheet)?.parts.find((x) => x.id === u.part);
      if (!part) continue;
      const own = (part.props ||= {});
      const symbol = project.symbols[part.symbol]?.props || {};
      const now = own.mpn ?? symbol.mpn ?? '';
      // Numbers of another part would order the wrong one.
      if (now.trim().toUpperCase() !== (hit.props.mpn || '').trim().toUpperCase()) {
        for (const k of [...NUMBERS, 'mpn', 'manufacturer', 'datasheet']) { delete own[k]; if (symbol[k]) own[k] = ''; }
      }
      Object.assign(own, hit.props);
    }
  });
  toast(`${refs.length > 3 ? `${refs.length} parts are` : `${refs.join(', ')} ${refs.length > 1 ? 'are' : 'is'}`} ${hit.mpn || hit.number} now. The footprint stays as it was.`);
}

/** Do what the button says. */
function act() {
  if (st.mode === 'library' || bringsOwn(st.hit)) return placeCurrent();
  if (!st.hit) return;
  if (st.target) {
    dialog.close();
    usePart(st.target, st.hit);
    return whenDone?.();
  }
  const fit = chosenFit(st.hit);
  if (!fit) return toast('Choose a symbol and a footprint first.');
  dialog.close();
  onPlace(fit.symbol, { props: fit.props, value: fit.value });
}

function currentSymbol() {
  return st.mode === 'library' ? st.results[st.active] : st.part?.symbol;
}

function renderDetail() {
  if (st.mode === 'parts' && !bringsOwn(st.hit)) { els.detail.replaceChildren(); return renderHit(); }
  els.detail.replaceChildren();
  if (st.mode === 'parts' && st.loading) return void els.detail.append(h('div', { class: 'empty' }, 'Loading symbol…'));
  const sym = currentSymbol();
  if (!sym) return;
  if (sym.outline) void fetchCurrent(sym);
  const canvas = h('canvas', { class: 'preview' });
  const p = sym.props || {};
  const facts = [
    sym.approved ? `Part number ${sym.approved.number}` : null,
    sym.outline && sym.approved ? null : `${sym.outline ? sym.pinCount : (sym.pins || []).length} pins`,
    (sym.units || 1) > 1 ? `${sym.units} units` : null,
    p.footprint ? `Footprint ${p.footprint.split(':').pop()}` : null,
    p.lcsc ? `LCSC ${p.lcsc}` : null,
  ].filter(Boolean).join(' · ');
  els.detail.append(
    canvas,
    h('h3', {}, sym.name),
    h('p', {}, sym.description || ''),
    h('p', {}, facts),
    ...(st.part?.warnings?.length && st.mode === 'parts' ? [h('p', { style: 'color:var(--warn)' }, st.part.warnings.join(' '))] : []),
    ...(st.mode === 'parts' && st.hit?.date ? factsOf(st.hit) : []),
    h('span', { class: 'spacer' }),
    h('div', { class: 'actions' },
      h('button', { class: 'primary', onclick: placeCurrent }, 'Place'),
      st.mode === 'library' && !sym.power && !sym.approved ? h('button', {
        title: sym.id.startsWith('user:') ? '' : 'Make your own version of this component', onclick: () => { if (sym.outline) return; dialog.close(); onNew(sym); }, disabled: !!sym.outline,
      }, sym.id.startsWith('user:') ? 'Edit…' : 'Edit a copy…') : null,
      st.mode === 'library' && isMine(sym._lib) ? h('button', { title: 'Take this component out of your library', onclick: () => removeComponent(sym) }, 'Delete…') : null),
  );
  if (!sym.outline) nextFrame(() => renderPreview(canvas, sym));
}

/** Read the drawing of the KiCad symbol in view, and show it when it is still the one in view. */
async function fetchCurrent(sym) {
  // Who holds an arrow key passes by many of them.
  await new Promise((r) => setTimeout(r, 40));
  const inView = () => dialog.open && st.mode === 'library' && st.results[st.active]?.id === sym.id;
  if (!inView()) return;
  try {
    const whole = await lib.fetchSymbol(sym.id);
    st.results = st.results.map((s) => (s.id !== sym.id ? s : s.approved ? { ...whole, ...s, outline: false, drawing: whole } : { ...whole, _lib: s._lib }));
  } catch (err) {
    if (inView()) els.detail.append(h('p', { class: 'warn' }, String(err?.message || err)));
    return;
  }
  if (inView()) renderDetail();
}

const isMine = (name) => lib.categories().some((c) => c.name === name && c.user);

/** What a design uses it has a copy of: taking it out of the library changes no design. */
async function removeComponent(sym) {
  if (!await confirm(`Delete ${sym.name} from ${sym._lib}? This cannot be undone. Designs that use it keep it.`)) return;
  await remove(() => lib.removeSymbols(sym._lib, [sym.id]), `${sym.name} is no longer in your library.`);
}

async function removeLibrary(name, count) {
  if (!await confirm(`Delete the library ${name} with ${count === 1 ? 'its one component' : `its ${count} components`}? This cannot be undone. Designs that use them keep them.`)) return;
  await remove(() => lib.removeLibrary(name), `The library ${name} is deleted.`);
}

async function remove(run, done) {
  try {
    await run();
    toast(done);
  } catch (err) {
    fail(err);
  }
  if (!lib.categories().some((c) => c.name === st.category)) st.category = null;
  st.results = lib.search(st.query, st.category);
  st.active = Math.max(0, Math.min(st.active, st.results.length - 1));
  refresh();
}

async function placeCurrent() {
  const sym = currentSymbol();
  if (!sym || (st.mode === 'parts' && st.loading)) return;
  let clean = { ...sym };
  if (sym.approved) return placeApproved(sym);
  if (st.mode === 'library' && lib.isKicad(sym)) {
    try {
      clean = { ...await lib.fetchSymbol(sym.id) };
      // It goes into the project together with the part.
      if (clean.props?.footprint) await lib.fetchFootprint(clean.props.footprint);
    } catch (err) {
      return fail(err);
    }
    if (!dialog.open) return;
  }
  delete clean._lib;
  if (st.mode === 'parts') {
    lib.addToLibrary(lib.LIB_LCSC, [clean]).catch(fail);
    if (st.part.footprint) lib.addFootprint(st.part.footprint).catch(fail);
  }
  dialog.close();
  onPlace(clean);
}

/** Place an approved part: the symbol the library names, with what it says about the part. */
async function placeApproved(sym) {
  const { number, footprint, value, props } = sym.approved;
  let symbol;
  try {
    symbol = sym.drawing || await lib.fetchSymbol(sym.id);
    if (footprint) await lib.fetchFootprint(footprint);
  } catch (err) {
    return fail(err);
  }
  if (!dialog.open) return;
  dialog.close();
  onPlace(symbol, { props: { ...props, partNumber: number, ...(footprint && { footprint }) }, value: value || sym.name });
}

async function loadPart(id) {
  st.part = cache.get(id) || null;
  st.loading = !st.part;
  renderDetail();
  if (st.part) return;
  try {
    const json = await fetchJson(call('lcsc.componentUrl', { id }));
    const part = call('import.easyeda', { json });
    cache.set(id, part);
    if (st.hit?.number !== id) return;
    st.part = part;
  } catch (err) {
    if (st.hit?.number !== id) return;
    st.part = null;
    st.failed = `LCSC gave no symbol and footprint for it: ${err.message}`;
  }
  st.loading = false;
  renderDetail();
}

async function importKicad() {
  try {
    const files = await openTextFiles('KiCad symbol library', ['kicad_sym']);
    let total = 0;
    for (const f of files) {
      const name = f.name.replace(/\.kicad_sym$/i, '');
      const symbols = call('import.kicadSymbols', { text: f.text, name });
      await lib.addToLibrary(name, symbols);
      total += symbols.length;
    }
    if (files.length) {
      toast(`Imported ${total} symbols from ${files.length} ${files.length === 1 ? 'library' : 'libraries'}.`);
      refresh();
    }
  } catch (err) {
    fail(err);
  }
}

// The component picker: search the library, or search LCSC parts online, preview, place.

import { register } from '../shell.js';
import { nextFrame } from '../frame.js';
import { h, icon, toast, fail } from '../ui.js';
import { call } from '../core.js';
import { confirm, fetchJson, openTextFiles } from '../platform.js';
import * as lib from '../library.js';
import { renderPreview } from '../render.js';

let dialog, onPlace, onNew;
const st = { mode: 'library', query: '', category: null, results: [], active: 0, hits: [], loading: false, part: null, error: '' };
const cache = new Map();
let els = {};
let searchSeq = 0;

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
    h('button', { onclick: () => setMode('lcsc'), title: 'Search LCSC / JLCPCB parts online' }, 'LCSC parts'));
  els.cats = h('div');
  els.results = h('div');
  els.detail = h('div', { class: 'detail' });
  dialog.append(
    h('div', { class: 'dialog-head' }, els.modes, els.input),
    h('div', { class: 'picker-body' }, els.cats, els.results, els.detail),
    h('div', { class: 'dialog-foot' },
      h('button', { class: 'outline', onclick: () => { dialog.close(); onNew(); } }, 'New component…'),
      h('button', { class: 'outline', onclick: importKicad }, 'Import KiCad library…'),
      h('span', { class: 'spacer' }),
      h('span', { class: 'muted' }, '↑ ↓ to choose · Enter to place'),
      h('button', { onclick: () => dialog.close() }, 'Close')),
  );
  dialog.addEventListener('click', (e) => { if (e.target === dialog) dialog.close(); });
}

export function openPicker(mode = 'library') {
  st.mode = mode;
  st.query = '';
  els.input.value = '';
  st.active = 0;
  if (!dialog.open) dialog.showModal();
  refresh();
  els.input.focus();
}

function setMode(mode) {
  st.mode = mode;
  st.active = 0;
  st.error = '';
  refresh();
  els.input.focus();
  if (mode === 'lcsc' && st.query.trim()) void searchLcsc();
}

function onInput() {
  st.query = els.input.value;
  st.active = 0;
  if (st.mode === 'library') refresh();
}

function onKey(e) {
  const n = st.mode === 'library' ? st.results.length : st.hits.length;
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    if (!n) return;
    st.active = (st.active + (e.key === 'ArrowDown' ? 1 : n - 1)) % n;
    if (st.mode === 'lcsc') void loadPart(st.hits[st.active].lcsc);
    renderResults();
    renderDetail();
    els.results.querySelector('.active')?.scrollIntoView({ block: 'nearest' });
  } else if (e.key === 'Enter') {
    e.preventDefault();
    if (st.mode === 'lcsc') {
      const q = st.query.trim();
      if (st.part && !st.loading && (!q || st.searched === q)) placeCurrent();
      else void searchLcsc();
    } else placeCurrent();
  }
}

function refresh() {
  [...els.modes.children].forEach((b, i) => b.classList.toggle('active', (i === 0) === (st.mode === 'library')));
  els.input.placeholder = st.mode === 'library' ? 'Search components…' : 'Search LCSC: "STM32F103", "10k 0603", or a part number like C25804 — then Enter';
  if (st.mode === 'library') st.results = lib.search(st.query, st.category);
  renderCats();
  renderResults();
  renderDetail();
}

function renderCats() {
  els.cats.replaceChildren();
  if (st.mode === 'lcsc') {
    els.cats.append(h('div', { class: 'muted', style: 'padding:6px;line-height:1.6' },
      'Finds parts in the LCSC catalogue and brings in their symbol and footprint. Parts you place are kept in your ', h('strong', {}, 'LCSC'), ' library.'),
      h('div', { class: 'muted', style: 'padding:6px;line-height:1.6;font-size:12px' },
        'Part search by jlcsearch. Symbols and footprints come from the EasyEDA / JLCEDA library (easyeda.com) and remain subject to its terms.'));
    return;
  }
  const row = (name, count, value, user) => h('div', {
    class: 'row' + (st.category === value ? ' active' : ''),
    onclick: () => { st.category = value; st.active = 0; refresh(); },
  }, h('span', { class: 'name', title: name }, name), user && st.category !== value ? h('span', { class: 'tag' }, 'mine') : null, h('span', { class: 'count' }, count),
  user && st.category === value ? h('button', { class: 'icon small', title: `Delete the library ${name}`, 'aria-label': `Delete the library ${name}`, onclick: (e) => { e.stopPropagation(); removeLibrary(name, count); } }, icon('trash')) : null);
  els.cats.append(row('All', lib.libraryCount(), null));
  for (const c of lib.categories()) els.cats.append(row(c.name, c.count, c.name, c.user));
}

function renderResults() {
  els.results.replaceChildren();
  if (st.mode === 'library') {
    if (!st.results.length) {
      els.results.append(h('div', { class: 'empty' }, 'Nothing in the library matches. ',
        h('button', { class: 'outline', onclick: () => setMode('lcsc') }, 'Search LCSC instead')));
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
  if (st.loadingSearch) return void els.results.append(h('div', { class: 'empty' }, 'Searching…'));
  if (st.error) return void els.results.append(h('div', { class: 'empty' }, st.error));
  if (!st.hits.length) return void els.results.append(h('div', { class: 'empty' }, 'Type what you need and press Enter.'));
  st.hits.forEach((hit, i) => {
    const meta = [hit.package, hit.stock != null ? `${hit.stock.toLocaleString()} in stock` : null].filter(Boolean).join(' · ');
    els.results.append(h('div', {
      class: 'result' + (i === st.active ? ' active' : ''),
      onclick: () => { st.active = i; renderResults(); void loadPart(hit.lcsc); },
      ondblclick: placeCurrent,
    },
    h('span', { class: 'title' }, hit.mpn || hit.lcsc, hit.basic ? h('span', { class: 'pill', style: 'margin-left:6px', title: 'JLCPCB basic part: no extended-part fee' }, 'basic') : null),
    h('span', { class: 'meta' }, hit.lcsc),
    h('span', { class: 'desc' }, [hit.description, meta].filter(Boolean).join(' — '))));
  });
}

function currentSymbol() {
  return st.mode === 'library' ? st.results[st.active] : st.part?.symbol;
}

function renderDetail() {
  els.detail.replaceChildren();
  if (st.mode === 'lcsc' && st.loading) return void els.detail.append(h('div', { class: 'empty' }, 'Loading symbol…'));
  const sym = currentSymbol();
  if (!sym) return;
  const canvas = h('canvas', { class: 'preview' });
  const p = sym.props || {};
  const facts = [
    `${(sym.pins || []).length} pins`,
    (sym.units || 1) > 1 ? `${sym.units} units` : null,
    p.footprint ? `Footprint ${p.footprint.split(':').pop()}` : null,
    p.lcsc ? `LCSC ${p.lcsc}` : null,
  ].filter(Boolean).join(' · ');
  els.detail.append(
    canvas,
    h('h3', {}, sym.name),
    h('p', {}, sym.description || ''),
    h('p', {}, facts),
    ...(st.part?.warnings?.length && st.mode === 'lcsc' ? [h('p', { style: 'color:var(--warn)' }, st.part.warnings.join(' '))] : []),
    h('span', { class: 'spacer' }),
    h('div', { class: 'actions' },
      h('button', { class: 'primary', onclick: placeCurrent }, 'Place'),
      st.mode === 'library' && !sym.power ? h('button', {
        title: sym.id.startsWith('user:') ? '' : 'Make your own version of this component', onclick: () => { dialog.close(); onNew(sym); },
      }, sym.id.startsWith('user:') ? 'Edit…' : 'Edit a copy…') : null,
      st.mode === 'library' && isMine(sym._lib) ? h('button', { title: 'Take this component out of your library', onclick: () => removeComponent(sym) }, 'Delete…') : null),
  );
  nextFrame(() => renderPreview(canvas, sym));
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

function placeCurrent() {
  const sym = currentSymbol();
  if (!sym || (st.mode === 'lcsc' && st.loading)) return;
  const clean = { ...sym };
  delete clean._lib;
  if (st.mode === 'lcsc') {
    lib.addToLibrary(lib.LIB_LCSC, [clean]).catch(fail);
    if (st.part.footprint) lib.addFootprint(st.part.footprint).catch(fail);
  }
  dialog.close();
  onPlace(clean);
}

async function searchLcsc() {
  const q = st.query.trim();
  if (!q) return;
  st.searched = q;
  st.error = '';
  if (/^c\d+$/i.test(q)) {
    st.hits = [{ lcsc: q.toUpperCase(), mpn: q.toUpperCase(), description: 'Part number', package: '', manufacturer: '', stock: null, basic: false }];
    st.active = 0;
    renderResults();
    return loadPart(q.toUpperCase());
  }
  const seq = ++searchSeq;
  st.loadingSearch = true;
  st.hits = [];
  st.part = null;
  renderResults();
  renderDetail();
  try {
    const json = await fetchJson(call('lcsc.searchUrl', { query: q, limit: 50 }));
    if (seq !== searchSeq) return;
    st.hits = call('lcsc.parseSearch', { json });
    if (!st.hits.length) st.error = 'No LCSC parts match that search.';
  } catch (err) {
    if (seq !== searchSeq) return;
    st.error = `The part search could not be reached (${err.message}).`;
  }
  st.loadingSearch = false;
  st.active = 0;
  renderResults();
  if (st.hits.length) void loadPart(st.hits[0].lcsc);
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
    if (st.hits[st.active]?.lcsc !== id) return;
    st.part = part;
  } catch (err) {
    if (st.hits[st.active]?.lcsc !== id) return;
    st.part = null;
    toast(`Could not load ${id}: ${err.message}`, 'error');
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

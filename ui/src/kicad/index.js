// KiCad's libraries on this computer, and the models the user added from a file.
//
// The desktop app reads the folder of an installed KiCad where it is (`libraries.rs`). A browser cannot,
// so there the user picks the folder once and its symbols and footprints are copied into the browser's
// own store; models are read from the folder while the page is open, and those that were used stay.
//
// Nothing of this happens when the app starts: the index is read at the first search.

import { call } from '../core.js';
import * as store from './store.js';
import { sort, readFolder, NONE_THERE } from './reader.js';

const tauri = globalThis.window?.__TAURI__;
const ask = (command, args) => tauri.core.invoke(command, args);

const waiting = new Set();
/** `fn()` runs when other libraries or models have become available. */
export const onLibraries = (fn) => { waiting.add(fn); return () => waiting.delete(fn); };
const told = () => waiting.forEach((fn) => fn());

/** The libraries in use: { path, kind, version, symbols, footprints, models, modelsOnline }, or null; undefined until asked. */
let used;
/** What `state()` says of a desktop: KiCads that were found, and what a download would get. */
let desk = { found: [], release: '', source: '' };
/** { entries, footprints, symbolCount, footprintCount, libraries } once the index has been read. */
let index = null;
let reading = null;
/** Goes up when other libraries are chosen: what was being read of the ones before is then of no use. */
let round = 0;
/** In a browser: name of a model -> its file in the folder that was picked since the page was opened. */
let models = new Map();
/** Symbols and footprints that were asked for, by id. */
const symbols = new Map(), footprints = new Map();

const byName = new Intl.Collator('en', { numeric: true }).compare;

function reset() {
  round++;
  index = null;
  reading = null;
  symbols.clear();
  footprints.clear();
}

/** Ask what there is, without reading any of it. */
export async function state() {
  if (tauri) {
    const now = await ask('libraries_state');
    used = now.used;
    desk = now;
  } else if (used === undefined) {
    used = await store.get('state', 'used') || null;
  }
  return { used, ...(tauri ? { found: desk.found, release: desk.release, source: desk.source } : {}) };
}
export const inUse = () => used || null;
export const isReady = () => !!index;

// ---- the index ----------------------------------------------------------------------------------------

/** From the rows of the core to what a search needs, in the order in which results are shown. */
export function prepare({ symbols: bySymbol, footprints: byFootprint }) {
  const entries = [];
  for (const [library, rows] of Object.entries(bySymbol)) {
    for (const [name, description, keywords, footprint, pinCount, units, power, value] of rows) {
      entries.push({
        sym: { id: `kicad:${library}:${name}`, name, description, keywords, pinCount, units, power: !!power, props: { ...(value && { value }), ...(footprint && { footprint }) }, outline: true },
        lib: library, name: name.toLowerCase(), hay: `${name} ${keywords} ${description} ${value}`.toLowerCase(), kicad: true,
      });
    }
  }
  entries.sort((a, b) => a.name.length - b.name.length || byName(a.name, b.name));
  const list = [];
  for (const [library, rows] of Object.entries(byFootprint)) {
    for (const [name, description, tags, pads] of rows) list.push({ id: `${library}:${name}`, name, description, pads, library, hay: `${library}:${name} ${description} ${tags}`.toLowerCase() });
  }
  list.sort((a, b) => byName(a.id, b.id));
  const count = (o) => Object.entries(o).map(([name, rows]) => ({ name, count: rows.length })).sort((a, b) => byName(a.name, b.name));
  return { entries, footprints: list, known: new Set(list.map((f) => f.id)), libraries: count(bySymbol), footprintLibraries: count(byFootprint) };
}

const nothing = { entries: [], footprints: [], known: new Set(), libraries: [], footprintLibraries: [] };
/** What has been read so far; empty before `load()`. */
export const contents = () => index || nothing;

/** Read the index, once. Resolves to the contents, which are empty without libraries. */
export function load() {
  const mine = round;
  reading ||= (async () => {
    if ((await state()).used === null) return contents();
    const rows = tauri ? await ask('libraries_index') : await store.unpack(await store.get('state', 'index'));
    const ready = prepare(JSON.parse(typeof rows === 'string' ? rows : new TextDecoder().decode(rows)));
    // Meanwhile others may have been chosen.
    if (mine !== round) return load();
    index = ready;
    told();
    return index;
  })().catch((err) => { if (mine === round) reading = null; throw err; });
  return reading;
}

// ---- one thing at a time --------------------------------------------------------------------------------

/** `kicad:Device:R` as its parts, or null. Names may have colons of their own. */
function parts(id) {
  const m = /^(?:kicad:)?([^:]+):(.+)$/s.exec(id || '');
  return m && { library: m[1], name: m[2] };
}

/** A whole symbol by its id, `kicad:Device:R`. */
export async function symbol(id) {
  if (symbols.has(id)) return symbols.get(id);
  const { library, name } = parts(id);
  let text;
  if (tauri) text = await ask('libraries_symbol', { library, name });
  else {
    const packed = await store.get('symbols', library);
    if (!packed) throw new Error(`The library ${library} is not there any more.`);
    text = call('index.excerpt', { text: await store.unpack(packed), name });
  }
  const found = call('import.kicadSymbols', { text, name: library }).find((s) => s.id === id);
  if (!found) throw new Error(`${name} could not be read from the library ${library}.`);
  symbols.set(id, found);
  return found;
}
/** The same when it was asked for before. */
export const symbolNow = (id) => symbols.get(id) || null;

/** Texts of the last footprint library that was unpacked in a browser. */
let unpacked = { library: null, texts: null };

/** A whole footprint by its name, `Package_SO:SO-8`, or null. Its id is that name. */
export async function footprint(name) {
  const id = name.replace(/^kicad:/, '');
  if (footprints.has(id)) return footprints.get(id);
  const p = parts(id);
  if (!p || !(await load()).known.has(id)) return null;
  let text;
  if (tauri) text = await ask('libraries_footprint', p);
  else {
    if (unpacked.library !== p.library) {
      const packed = await store.get('footprints', p.library);
      unpacked = { library: p.library, texts: packed ? JSON.parse(await store.unpack(packed)) : {} };
    }
    text = unpacked.texts[p.name];
  }
  const fp = text ? { ...call('import.kicadFootprint', { text, library: p.library }), id, name: p.name } : null;
  footprints.set(id, fp);
  return fp;
}
export const footprintNow = (name) => footprints.get((name || '').replace(/^kicad:/, '')) || null;

/** Get these footprints, those that exist, so that `footprintNow` has them. True when one is new. */
export async function fetchFootprints(names) {
  const before = footprints.size;
  for (const name of names) await footprint(name);
  return footprints.size > before && names.some((n) => footprintNow(n));
}

// ---- which libraries ------------------------------------------------------------------------------------

async function changed(next) {
  used = next;
  reset();
  if (used) await load(); else told();
  return used;
}

/** Desktop: use the KiCad at `path`, one of those found, or a folder the user picks. Null when nothing changed. */
export async function use(path = null) {
  const before = JSON.stringify(used);
  const now = await ask('libraries_use', { path });
  if (JSON.stringify(now.used) === before) return null;
  return changed(now.used);
}

/** Browser: read the folder that was picked; `list` is what the file input gives. */
export async function useFolder(list, report) {
  const files = [...list].map((file) => ({ path: file.webkitRelativePath || file.name, file }));
  const found = sort(files);
  const top = files[0]?.path.split('/')[0] || '';
  if (!found.symbols.size && !found.footprints.size && found.models.size) {
    // Only models: they go with the libraries that are there.
    models = found.models;
    told();
    return used;
  }
  const wanted = files.filter((f) => /\.kicad_(sym|mod)$/.test(f.path));
  if (!found.symbols.size && !found.footprints.size) throw new Error(NONE_THERE);
  let read;
  try {
    read = await inWorker(wanted, report);
  } catch (err) {
    // Half of them is worse than none: what is missing would not be noticed.
    await forget();
    throw err;
  }
  const { index: rows, skipped } = read;
  const text = JSON.stringify(rows);
  const first = await (wanted.find((f) => f.path.endsWith('.kicad_sym'))?.file.slice(0, 400).text() ?? '');
  const next = {
    path: top, kind: 'copied', version: /\(generator_version "([\d.]{1,12})/.exec(first)?.[1] || '', skipped,
    symbols: Object.keys(rows.symbols).length > 0, footprints: Object.keys(rows.footprints).length > 0, models: found.models.size > 0,
  };
  await store.put('state', [['index', await store.pack(text)], ['used', next]]);
  models = found.models;
  // So that the browser does not clear it away when room gets short.
  await globalThis.navigator?.storage?.persist?.().catch(() => {});
  return changed(next);
}

function inWorker(files, report) {
  return new Promise((resolve, reject) => {
    let worker;
    try { worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' }); } catch { return readFolder(files, report).then(resolve, reject); }
    const end = (fn, v) => { worker.terminate(); fn(v); };
    worker.onmessage = ({ data }) => {
      if (data.progress) report?.(data.progress.done, data.progress.all);
      else if (data.end) end(resolve, data.end);
      else end(reject, new Error(data.error));
    };
    worker.onerror = (e) => { e.preventDefault?.(); end(reject, new Error(e.message || 'The libraries could not be read.')); };
    worker.postMessage({ files });
  });
}

/** Are models of the folder at hand? In a browser only until the page is closed. */
export const hasModels = () => (tauri ? !!(used?.models || used?.modelsOnline) : models.size > 0);

/** Stop using the libraries; copies and downloads of them are deleted. */
export async function forget() {
  if (tauri) return changed((await ask('libraries_forget')).used);
  for (const s of ['symbols', 'footprints']) await store.clear(s);
  await store.drop('state', ['index', 'used']);
  await store.drop('models', (await store.keys('models')).filter((k) => !k.startsWith(OWN)));
  models = new Map();
  return changed(null);
}

/** Desktop: download them. The user has been shown the terms and said yes. */
export async function download(withModels) { return changed((await ask('libraries_download', { models: withModels })).used); }
export const stopDownload = () => ask('libraries_stop');
/** `fn({ what, done, all })` hears how far the desktop app is with an index or a download. */
export const onProgress = (fn) => tauri?.event?.listen('libraries', ({ payload }) => fn(payload));

// ---- models -------------------------------------------------------------------------------------------

/** Names of models the user added begin so in the store; the others are of KiCad's library. */
const OWN = 'own:';
const MODEL_LIMIT = 64e6;

/** The text of a model by its name in a footprint, such as `Package_SO.3dshapes/SO-8.step`, or null. */
export async function modelText(file) {
  const own = await store.get('models', OWN + file);
  if (own) return store.unpack(own);
  if (tauri) return ask('libraries_model', { file });
  const kept = await store.get('models', file);
  if (kept) return store.unpack(kept);
  const there = models.get(file);
  if (!there) return null;
  const text = await there.text();
  // The next time the page is open the folder is out of reach.
  await store.put('models', [[file, await store.pack(text)]]).catch((err) => console.warn('The model is not kept:', err));
  return text;
}

export const hasOwnModel = async (file) => !!await store.get('models', OWN + file);

/** Keep a STEP file of the user's on this computer, by its name. */
export async function addModel(file, text) {
  if (text.length > MODEL_LIMIT) throw new Error(`${file} is larger than ${MODEL_LIMIT / 1e6} MB.`);
  await store.put('models', [[OWN + file, await store.pack(text)]]);
  told();
}

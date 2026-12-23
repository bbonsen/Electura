// The component library: built-in symbols from the core plus the user's own libraries
// (imported KiCad libraries, parts fetched from LCSC, components they defined), kept in IndexedDB.

import { call } from './core.js';

let builtin = [];
/** name -> [symbols] */
const userLibs = new Map();
let index = [];
/** Footprints that came with imported parts, by id. */
const footprints = new Map();
const FOOTPRINT_RECORD = '\u0000footprints';

export const LIB_LCSC = 'LCSC';
export const LIB_MINE = 'My components';

function openDb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open('electura', 1);
    req.onupgradeneeded = () => req.result.createObjectStore('libs', { keyPath: 'name' });
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function dbAll() {
  const db = await openDb();
  return new Promise((resolve, reject) => {
    const req = db.transaction('libs').objectStore('libs').getAll();
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function dbWrite(fn) {
  const db = await openDb();
  return new Promise((resolve, reject) => {
    const tx = db.transaction('libs', 'readwrite');
    fn(tx.objectStore('libs'));
    tx.oncomplete = resolve;
    tx.onerror = () => reject(tx.error);
  });
}

function reindex() {
  index = [];
  const add = (sym, lib) => {
    const p = sym.props || {};
    index.push({
      sym, lib,
      name: sym.name.toLowerCase(),
      hay: [sym.name, sym.keywords, sym.description, p.value, p.lcsc, p.mpn, p.manufacturer].filter(Boolean).join(' ').toLowerCase(),
    });
  };
  for (const s of builtin) add(s, s.category || 'Other');
  for (const [lib, syms] of userLibs) for (const s of syms) add(s, lib);
}

export async function initLibrary() {
  builtin = call('library.builtin');
  try {
    for (const lib of await dbAll()) {
      if (lib.name === FOOTPRINT_RECORD) for (const f of lib.footprints || []) footprints.set(f.id, f);
      else userLibs.set(lib.name, lib.symbols);
    }
  } catch (err) {
    console.warn('User libraries are unavailable:', err);
  }
  reindex();
}

/** [{ name, count, user }]: built-in categories in library order, then the user's libraries. */
export function categories() {
  const out = new Map();
  for (const e of index) {
    if (!out.has(e.lib)) out.set(e.lib, { name: e.lib, count: 0, user: userLibs.has(e.lib) });
    out.get(e.lib).count++;
  }
  return [...out.values()];
}

export const libraryCount = () => index.length;

/** Symbols matching every word of the query, best match first. */
export function search(query, category = null, limit = 300) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const q = words.join(' ');
  const hits = [];
  for (const e of index) {
    if (category && e.lib !== category) continue;
    if (!words.every((w) => e.hay.includes(w))) continue;
    const rank = !q ? 5 : e.name === q ? 0 : e.name.startsWith(q) ? 1 : e.name.includes(words[0]) ? 2 : 3;
    hits.push({ e, rank });
  }
  if (q) hits.sort((a, b) => a.rank - b.rank || a.e.name.length - b.e.name.length || a.e.name.localeCompare(b.e.name, undefined, { numeric: true }));
  return hits.slice(0, limit).map((x) => ({ ...x.e.sym, _lib: x.e.lib }));
}

export const powerSymbols = () => builtin.filter((s) => s.power);
export const findSymbol = (id) => index.find((e) => e.sym.id === id)?.sym;

/** Add or replace symbols in one of the user's libraries. */
export async function addToLibrary(name, symbols) {
  const have = userLibs.get(name) || [];
  const byId = new Map(have.map((s) => [s.id, s]));
  for (const s of symbols) byId.set(s.id, s);
  const merged = [...byId.values()];
  userLibs.set(name, merged);
  reindex();
  await dbWrite((store) => store.put({ name, symbols: merged }));
}

export async function removeLibrary(name) {
  userLibs.delete(name);
  reindex();
  await dbWrite((store) => store.delete(name));
}

export const findFootprint = (id) => footprints.get(id);
/** Footprints that came with imported parts (LCSC, KiCad). */
export const allFootprints = () => [...footprints.values()];

export async function addFootprint(fp) {
  if (!fp?.id) return;
  footprints.set(fp.id, fp);
  await dbWrite((store) => store.put({ name: FOOTPRINT_RECORD, symbols: [], footprints: [...footprints.values()] }));
}

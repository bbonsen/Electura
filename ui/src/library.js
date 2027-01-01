// The component library: built-in symbols from the core plus the user's own libraries
// (imported KiCad libraries, parts fetched from LCSC, components they defined), kept in IndexedDB,
// plus KiCad's own libraries where they are in use (kicad/index.js). Of those only an index is at hand:
// `fetchSymbol` and `fetchFootprint` get the drawings.

import { call } from './core.js';
import * as kicad from './kicad/index.js';

let builtin = [];
/** name -> [symbols] */
const userLibs = new Map();
/** One's own and built-in ones in library order, and in the order of a search: short names first. */
let index = [], ranked = [];
const byName = new Intl.Collator('en', { numeric: true }).compare;
/** Footprints: those that came with imported parts, one's own, and whole libraries. By id. */
const footprints = new Map();
/** Footprint id -> the library it was imported with; '' when it came by itself. */
const shelf = new Map();
/** Record of the footprints that came by themselves; a library has one of its own, with its name behind it. */
const FOOTPRINT_RECORD = '\u0000footprints';

/**
 * The approved parts of a company or team, while such a library is in use (features/teamlib): { name,
 * entries, categories, symbol(id), footprint(id) }. Its entries are like those of KiCad's libraries, with
 * the part itself in `sym.approved`; `footprint` gives one that the library has drawn itself, or null.
 */
let team = null;
export const setTeam = (library) => { team = library; };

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
  ranked = [...index].sort((a, b) => a.name.length - b.name.length || byName(a.name, b.name));
}

export async function initLibrary() {
  builtin = call('library.builtin');
  try {
    for (const lib of await dbAll()) {
      if (lib.name.startsWith(FOOTPRINT_RECORD)) for (const f of lib.footprints || []) shelve(f, lib.name.slice(FOOTPRINT_RECORD.length + 1));
      else userLibs.set(lib.name, lib.symbols);
    }
  } catch (err) {
    console.warn('User libraries are unavailable:', err);
  }
  reindex();
}

/** What the category of a library of KiCad begins with, to tell it from one of the user's with its name. */
const KICAD = 'kicad:';
/** The same for the approved parts. */
const TEAM = 'approved:';

/** [{ id, name, count, user, kicad, team }]: the approved parts, built-in categories in library order, the user's libraries, KiCad's. */
export function categories() {
  const out = new Map();
  for (const e of index) {
    if (!out.has(e.lib)) out.set(e.lib, { id: e.lib, name: e.lib, count: 0, user: userLibs.has(e.lib) });
    out.get(e.lib).count++;
  }
  return [...(team?.categories || []).map((c) => ({ ...c, id: TEAM + c.name, team: team.name })), ...out.values(), ...kicad.contents().libraries.map((l) => ({ ...l, id: KICAD + l.name, kicad: true }))];
}

export const libraryCount = () => (team?.entries.length || 0) + index.length + kicad.contents().entries.length;

/**
 * Symbols matching every word of the query, best match first; of two that match alike, approved parts
 * come first, then those of the app and of the user, then KiCad's. Approved ones and those of KiCad have
 * `outline` set: facts, and no drawing yet. `approved: false` leaves the approved parts out.
 */
export function search(query, category = null, limit = 300, { approved = true } = {}) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const q = words.join(' ');
  const theirs = category?.startsWith(KICAD) ? category.slice(KICAD.length) : null;
  const ours = category?.startsWith(TEAM) ? category.slice(TEAM.length) : null;
  // Both lists are in their order already, so what matches alike needs no sorting.
  const found = Array.from({ length: 12 }, () => []);
  const look = (list, lib, later) => {
    for (const e of list) {
      if (lib && e.lib !== lib) continue;
      if (!words.every((w) => e.hay.includes(w))) continue;
      const rank = !q ? 0 : e.name === q ? 0 : e.name.startsWith(q) ? 1 : e.name.includes(words[0]) ? 2 : 3;
      found[rank * 3 + later].push(e);
    }
  };
  if (approved && team && (!category || ours !== null)) look(team.entries, ours, 0);
  if (theirs === null && ours === null) look(q ? ranked : index, category, 1);
  if (!category || theirs !== null) look(kicad.contents().entries, theirs, 2);
  return found.flat().slice(0, limit).map((e) => ({ ...e.sym, _lib: e.lib }));
}

export const powerSymbols = () => builtin.filter((s) => s.power);
/** The symbols in the user's own libraries. */
export const ownSymbols = () => index.filter((e) => userLibs.has(e.lib)).map((e) => e.sym);
/** Is this result of a search one of KiCad's libraries, and not of the user's or the app's? */
export const isKicad = (sym) => !!sym.outline || (!!kicad.symbolNow(sym.id) && !index.some((e) => e.sym.id === sym.id));
/** A symbol with its drawing that is at hand: of KiCad's only those that were fetched. */
export const findSymbol = (id) => index.find((e) => e.sym.id === id)?.sym || kicad.symbolNow(id) || undefined;
/** The same, also when it has to be read first. Of an approved part it is the symbol the library names for it. */
export async function fetchSymbol(id) { return findSymbol(id) || (id.startsWith(TEAM) && team ? team.symbol(id) : kicad.symbol(id)); }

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

/** Take symbols out of one of the user's libraries; an empty library goes as well. */
export async function removeSymbols(name, ids) {
  const left = (userLibs.get(name) || []).filter((s) => !ids.includes(s.id));
  if (!left.length) return removeLibrary(name);
  userLibs.set(name, left);
  reindex();
  await dbWrite((store) => store.put({ name, symbols: left }));
}

/** A footprint that is at hand. */
export const findFootprint = (id) => team?.footprint(id) || footprints.get(id) || kicad.footprintNow(id) || undefined;
/** One of the user's own: drawn, imported, or come with a part. */
export const ownFootprint = (id) => footprints.get(id);
/** The same, also when it has to be read from KiCad's libraries first; null when there is none. */
export async function fetchFootprint(id) { return team?.footprint(id) || footprints.get(id) || kicad.footprint(id); }
/** Footprints that came with imported parts (LCSC, KiCad), one's own and those of imported libraries. */
export const allFootprints = () => [...footprints.values()];
/** The library a footprint was imported with, or ''. */
export const footprintLibrary = (id) => shelf.get(id) || '';
/** Names of the components in the user's libraries that have this footprint. */
export const usersOfFootprint = (id) => index.filter((e) => userLibs.has(e.lib) && e.sym.props?.footprint === id).map((e) => e.sym.name);

function shelve(fp, library) {
  footprints.set(fp.id, fp);
  shelf.set(fp.id, library);
}

/** Write the records of these libraries as they are now. */
async function keepFootprints(libraries) {
  const records = [...new Set(libraries)].map((library) => ({
    name: library ? `${FOOTPRINT_RECORD}:${library}` : FOOTPRINT_RECORD, symbols: [], footprints: [...footprints.values()].filter((f) => shelf.get(f.id) === library),
  }));
  await dbWrite((store) => { for (const r of records) if (r.footprints.length) store.put(r); else store.delete(r.name); });
}

export async function addFootprint(fp) {
  if (!fp?.id) return;
  const before = shelf.get(fp.id) ?? '';
  shelve(fp, '');
  await keepFootprints(['', before]);
}

/** Add footprints as the library `library`, in place of what it had. */
export async function addFootprintLibrary(library, list) {
  const touched = [library];
  for (const [id, of] of [...shelf]) if (of === library) { shelf.delete(id); footprints.delete(id); }
  for (const f of list) {
    touched.push(shelf.get(f.id) ?? library);
    shelve(f, library);
  }
  await keepFootprints(touched);
}

export async function removeFootprints(ids) {
  const touched = ids.map((id) => shelf.get(id)).filter((library) => library !== undefined);
  for (const id of ids) { footprints.delete(id); shelf.delete(id); }
  await keepFootprints(touched);
}

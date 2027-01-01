// The library in use: where it is, its last copy, and what is asked of it.
//
// The last copy is in a database of the browser (also in the desktop app, whose window is one), so the
// library is there without a connection. Where it comes from the desktop app remembers and reads
// itself (teamlib.rs); in a browser the user picks the folder again for every refresh.

import { call } from '../../core.js';
import { isDesktop } from '../../platform.js';
import { database, pack, unpack } from '../../kicad/store.js';
import { onLibraries } from '../../kicad/index.js';
import { setTeam, fetchSymbol, fetchFootprint } from '../../library.js';
import { fromInput, readFiles } from './files.js';
import * as web from './web.js';

const tauri = globalThis.window?.__TAURI__?.core;
const ask = (command, args) => tauri.invoke(command, args);
const store = database('electura-team', ['state']);

/** { kind, place, name, date, notes, symbols, footprints } of the library in use, or null. */
let about = null;
let parts = [], byNumber = new Map(), byMpn = new Map();
let drawings = { symbols: {}, footprints: {} };
/** Drawings that were read: of whole symbol libraries by name, and footprints by id. */
let symbols = new Map(), footprints = new Map();
/** Why the last refresh did not work, while the last copy is used. */
let trouble = '';

const waiting = new Set();
/** `fn()` runs when the library has changed, or there is another one or none. */
export const onLibrary = (fn) => waiting.add(fn);
const told = () => waiting.forEach((fn) => fn());

export const inUse = () => about;
export const problem = () => trouble;
export const allParts = () => parts;
export const approvedParts = () => parts.filter((p) => p.approved);
export const canRefresh = () => !!about;
/** As the core compares numbers. */
const plain = (number) => String(number || '').replace(/\s+/g, '').toUpperCase();
export const partByNumber = (number) => byNumber.get(plain(number)) || null;

// ---- the last copy -----------------------------------------------------------------------------------

const ID = 'approved:';
const byName = new Intl.Collator('en', { numeric: true }).compare;
const entryOf = (p) => ({
  sym: { id: ID + p.number, name: p.name, description: p.description || [p.value, p.props.manufacturer, p.props.mpn].filter(Boolean).join(' · '), keywords: p.keywords, props: { ...p.props, value: p.value, footprint: p.footprint }, outline: true, approved: p },
  lib: p.category || 'Other', name: p.name.toLowerCase(), hay: [p.number, p.name, p.value, p.description, p.keywords, p.footprint, ...Object.values(p.props)].join(' ').toLowerCase(),
});

function put(next, library, drawn) {
  about = next;
  parts = library?.parts || [];
  drawings = drawn || { symbols: {}, footprints: {} };
  symbols = new Map();
  footprints = new Map();
  byNumber = new Map(parts.map((p) => [plain(p.number), p]));
  byMpn = new Map();
  for (const p of parts) if (p.approved && p.props.mpn) byMpn.set(plain(p.props.mpn), [...(byMpn.get(plain(p.props.mpn)) || []), p]);
  // Short names first, as for the other libraries of a search.
  const entries = approvedParts().map(entryOf).sort((a, b) => a.name.length - b.name.length || byName(a.name, b.name)), count = new Map();
  for (const e of entries) count.set(e.lib, (count.get(e.lib) || 0) + 1);
  const categories = [...count].map(([name, n]) => ({ name, count: n })).sort((a, b) => byName(a.name, b.name));
  setTeam(about && { name: about.name, entries, categories, symbol: (id) => symbolFor(partByNumber(id.slice(ID.length))), footprint: ownFootprint });
  told();
}

/** Bring back the last copy, when there is one. */
export async function start() {
  const kept = await store.get('state', 'about');
  if (!kept) return;
  const [library, drawn] = await Promise.all(['library', 'drawings'].map(async (k) => JSON.parse(await unpack(await store.get('state', k)))));
  put(kept, library, drawn);
}

/** What another copy has that the one before did not: { added, changed, removed } as lists of numbers. */
export function between(before, after) {
  const text = (list, drawn) => new Map(list.map((p) => [p.number, JSON.stringify([p, drawn.symbols[p.symbol.split(':')[0]], drawn.footprints[p.footprint]])]));
  const a = text(before.parts, before.drawings), b = text(after.parts, after.drawings);
  return { added: [...b.keys()].filter((n) => !a.has(n)), removed: [...a.keys()].filter((n) => !b.has(n)), changed: [...b.keys()].filter((n) => a.has(n) && a.get(n) !== b.get(n)) };
}

async function take(where, { library, drawings: drawn }) {
  const before = { parts, drawings };
  const same = about && about.kind === where.kind && about.place === where.place;
  const next = {
    ...where, name: library.name, date: new Date().toISOString(), notes: library.notes,
    symbols: Object.keys(drawn.symbols).length, footprints: Object.keys(drawn.footprints).length,
  };
  await store.put('state', [['about', next], ['library', await pack(JSON.stringify(library))], ['drawings', await pack(JSON.stringify(drawn))]]);
  trouble = '';
  put(next, library, drawn);
  return same ? between(before, { parts, drawings }) : null;
}

// ---- where it is from -----------------------------------------------------------------------------------

function pickFolder() {
  return new Promise((resolve, reject) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.webkitdirectory = true;
    input.onchange = () => (input.files.length ? fromInput(input.files).then(resolve, reject) : resolve(null));
    input.oncancel = () => resolve(null);
    input.click();
  });
}

/** Errors that a token may help against, by their kind. */
export const wantsToken = (err) => ['sign-in', 'not-found', 'key'].includes(err?.kind);

/**
 * Where a library is: what the user picked or agreed to, as { kind, place }; null when nothing. An
 * address is for the kinds that have one.
 */
export async function locate(kind, address = '') {
  if (kind === 'web') return web.locate(address);
  if (isDesktop) return address ? ask('team_address', { kind, address }) : ask('team_choose', { kind });
  const files = await pickFolder();
  return files && { kind, place: files.name, files };
}

/**
 * Use the library that was located, when there are parts in it. Resolves to { changes }. `watch` is for a
 * web service, which can take long: { progress(done, all), signal }.
 */
export async function use({ files, ...where }, watch) {
  const read = where.kind === 'web' ? await web.readService(where.place, { ...watch, fresh: true }) : readFiles(files || await ask('team_files', { new: true }));
  if (isDesktop) await ask('team_keep');
  return { changes: await take(where, read) };
}

/** Keep a token for the place of a library, in the key store of the system; in a browser in this page. */
export async function setToken(where, token) {
  if (where.kind === 'web') await web.setToken(where.place, token, where !== about);
  else await ask('repo_sign_in', { url: where.place, token });
}

/**
 * Get the library anew from where it is. Resolves to { changes }, or to undefined when the user picked no
 * folder. When it cannot be reached, this throws and the last copy stays in use. `watch` as for `use`.
 */
export async function refresh(watch) {
  const { kind, place } = about;
  if (!isDesktop && kind !== 'web') { const where = await locate(kind); return where ? use(where) : undefined; }
  try {
    return { changes: await take({ kind, place }, kind === 'web' ? await web.readService(place, watch) : readFiles(await ask('team_files', { new: false }))) };
  } catch (err) {
    if (err?.kind === 'stopped') throw err;
    trouble = String(err?.message || err);
    told();
    throw err;
  }
}

/** Use no library any more. The copy is deleted; what is at its place stays. */
export async function forget() {
  if (isDesktop) await ask('team_forget');
  else if (about?.kind === 'web') web.forgetToken(about.place);
  await store.drop('state', ['about', 'library', 'drawings']);
  trouble = '';
  put(null, null, null);
}

// ---- drawings ----------------------------------------------------------------------------------------------

/** A symbol from the library's own folder by `Library:Name`, or null. */
function ownSymbol(name) {
  const [library, ...rest] = name.split(':');
  if (!Object.hasOwn(drawings.symbols, library)) return null;
  if (!symbols.has(library)) {
    const list = call('import.kicadSymbols', { text: drawings.symbols[library], name: library });
    symbols.set(library, new Map(list.map((s) => [s.name, { ...s, id: `team:${library}:${s.name}` }])));
  }
  return symbols.get(library).get(rest.join(':')) || null;
}

/** A footprint from the library's own folder by its id, or null. */
export function ownFootprint(id) {
  if (!id || !Object.hasOwn(drawings.footprints, id)) return null;
  if (!footprints.has(id)) {
    const [library, ...rest] = id.split(':');
    let fp = null;
    try { fp = { ...call('import.kicadFootprint', { text: drawings.footprints[id], library }), id, name: rest.join(':') }; } catch (err) { console.warn(id, err); }
    footprints.set(id, fp);
  }
  return footprints.get(id);
}

/** The symbol the library names for a part. Nothing stands in for one that is not there. */
async function symbolFor(part) {
  if (!part) throw new Error('This part is not in the library any more.');
  const name = part.symbol;
  if (!name) throw new Error(`The library names no symbol for ${part.number}.`);
  const own = ownSymbol(name);
  if (own) return own;
  const found = await fetchSymbol(/^(builtin|kicad):/.test(name) ? name : `kicad:${name}`).catch(() => null);
  if (!found) throw new Error(`The symbol ${name} of ${part.number} is neither in the folder of the library nor in KiCad’s libraries on this computer.`);
  return found;
}

/** Names of symbols that are nowhere on this computer, so that each is looked for once. */
const nowhere = new Set();
onLibraries(() => nowhere.clear());
waiting.add(() => nowhere.clear());

/**
 * What the core needs to hold a project against the library: the parts it could be about and their
 * drawings. `numbers` are of parts that are not in the project yet.
 */
export async function needed(project, numbers = []) {
  const found = new Set(numbers.map(partByNumber));
  const look = (props) => {
    if (props?.partNumber) found.add(partByNumber(props.partNumber));
    for (const p of byMpn.get(plain(props?.mpn)) || []) found.add(p);
  };
  for (const s of project.sheets) for (const p of s.parts) look(p.props);
  for (const s of Object.values(project.symbols)) look(s.props);
  found.delete(null);
  const out = { parts: [...found], symbols: {}, footprints: {} };
  for (const p of out.parts) {
    if (p.symbol && !out.symbols[p.symbol] && !nowhere.has(p.symbol)) {
      const symbol = await symbolFor(p).catch(() => null);
      if (symbol) out.symbols[p.symbol] = symbol; else nowhere.add(p.symbol);
    }
    const own = ownFootprint(p.footprint);
    if (own) out.footprints[p.footprint] = own;
  }
  return out;
}

/** Have the footprints of these parts at hand, so that the board finds them. */
export const bringFootprints = (list) => Promise.all(list.filter((p) => p.footprint).map((p) => fetchFootprint(p.footprint).catch(() => null)));

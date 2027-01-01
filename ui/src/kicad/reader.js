// Reads a folder of KiCad libraries in a browser: texts go compressed into the store, names and
// descriptions into an index. Runs in a worker (worker.js), for it takes half a minute; where there is
// no worker, on the page.

import { call } from '../core.js';
import * as store from './store.js';

/** Largest library, footprint or model that is read. */
export const LARGEST = 64e6;
export const NONE_THERE = 'There are no KiCad libraries in this folder. It has to hold the folders symbols and footprints, or be one of them.';
/** Text given to the core in one go. */
const AT_ONCE = 4e6;

/**
 * What the files of a folder are, by their paths: { symbols, footprints, models }, the first two from
 * the name of a library to its files. `files` are { path, file }.
 */
export function sort(files) {
  const out = { symbols: new Map(), footprints: new Map(), models: new Map() };
  const add = (map, library, entry) => { if (!map.has(library)) map.set(library, []); map.get(library).push(entry); };
  for (const { path, file } of files) {
    const [folder = '', name] = path.split('/').slice(-2).length === 2 ? path.split('/').slice(-2) : ['', path];
    const stem = name.replace(/\.[^.]*$/, '');
    if (name.startsWith('.') || file.size > LARGEST) continue;
    if (name.endsWith('.kicad_sym')) add(out.symbols, folder.endsWith('.kicad_symdir') ? folder.slice(0, -13) : stem, file);
    else if (name.endsWith('.kicad_mod') && folder.endsWith('.pretty')) add(out.footprints, folder.slice(0, -7), { name: stem, file });
    else if (/\.(step|stp)$/.test(name) && folder.endsWith('.3dshapes')) out.models.set(`${folder}/${name}`, file);
  }
  return out;
}

/**
 * Read `files`, [{ path, file }], into the store. Returns the index, { symbols, footprints } by library.
 * `report(done, all)` is called as it goes. What was there before goes, also when this fails halfway.
 */
export async function readFolder(files, report = () => {}) {
  const { symbols, footprints } = sort(files);
  if (!symbols.size && !footprints.size) throw new Error(NONE_THERE);
  const index = { symbols: {}, footprints: {} }, skipped = [];
  const all = symbols.size + footprints.size;
  let done = 0;
  await store.clear('symbols');
  await store.clear('footprints');
  for (const [library, list] of symbols) {
    try {
      const texts = await Promise.all(list.map((f) => f.text()));
      const text = texts.length === 1 ? texts[0] : call('index.join', { files: Object.fromEntries(texts.map((t, i) => [String(i).padStart(6, '0'), t])) });
      index.symbols[library] = call('index.kicadSymbols', { text });
      await store.put('symbols', [[library, await store.pack(text)]]);
    } catch (err) {
      if (/no more room/.test(err.message)) throw err;
      delete index.symbols[library];
      skipped.push(library);
    }
    report(++done, all);
  }
  for (const [library, list] of footprints) {
    const rows = [], texts = {};
    for (let i = 0; i < list.length;) {
      const part = {};
      for (let size = 0; i < list.length && size < AT_ONCE; i++) { part[list[i].name] = await list[i].file.text(); size += part[list[i].name].length; }
      rows.push(...call('index.kicadFootprints', { files: part }));
      Object.assign(texts, part);
    }
    if (rows.length) {
      index.footprints[library] = rows;
      await store.put('footprints', [[library, await store.pack(JSON.stringify(texts))]]);
    } else skipped.push(library);
    report(++done, all);
  }
  return { index, skipped };
}

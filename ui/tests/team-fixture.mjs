// A small library of a company that does not exist, as the files of a folder, and computers that use it:
// each with a database of its own, as a window of the app has one.
import { mkdtempSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync, existsSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { texts } from './kicad-fixture.mjs';

export const TABLE = `Number,Name,Symbol,Footprint,Value,MPN,Manufacturer,Status,Tolerance,Category
EX-1,Resistor 10k,builtin:R,R_0603_1608Metric,10k,XR-10K,Example Passives,approved,1 %,Resistors
EX-2,Frobnicator,Zeta:ZX9000,Odd:Odd_2Pad,ZX9000,XF-9000,Example Semiconductors,approved,,Chips
EX-3,Old resistor,builtin:R,R_0603_1608Metric,1k,XR-1K,Example Passives,obsolete,5 %,Resistors
EX-4,Ghost,Nowhere:GHOST,,,,,,,Chips
`;

const inLibrary = (path) => path.replace(/^share\//, '');

/** A folder on disk with the library; `write` and `remove` change it, as a colleague does. */
export function sharedFolder(table = TABLE) {
  const dir = mkdtempSync(join(tmpdir(), 'electura-team-'));
  const write = (path, text) => { mkdirSync(dirname(join(dir, path)), { recursive: true }); writeFileSync(join(dir, path), text); };
  write('library.json', '{"name": "Example Works"}');
  write('parts.csv', table);
  for (const [path, text] of Object.entries(texts)) if (/Zeta|Odd_2Pad/.test(path)) write(inLibrary(path), text);
  return { dir, write, remove: () => rmSync(dir, { recursive: true, force: true }) };
}

/** What the desktop app gives for a folder (crates/electura-app/src/teamlib.rs). */
export function filesOf(dir) {
  if (!existsSync(dir)) throw new Error(`The folder ${dir} cannot be reached.`);
  const name = basename(dir), out = { name, texts: {}, data: {} };
  for (const inside of readdirSync(dir, { recursive: true })) {
    const path = join(dir, inside);
    if (!statSync(path).isFile()) continue;
    const at = `${name}/${inside.replaceAll('\\', '/')}`;
    if (/\.sqlite(-wal)?$/.test(inside)) out.data[at] = readFileSync(path, 'base64'); else out.texts[at] = readFileSync(path, 'utf8');
  }
  return out;
}

/** The same as the file input of a browser gives it. */
export function inputOf(dir) {
  const { texts: t, data } = filesOf(dir);
  const all = [...Object.entries(t), ...Object.entries(data).map(([path, d]) => [path, Buffer.from(d, 'base64')])];
  return all.map(([path, content]) => Object.assign(new File([content], path.split('/').pop()), { webkitRelativePath: path }));
}

/** As much of IndexedDB as the app uses, kept in `data`: a Map for each profile. */
export function databaseIn(data) {
  const later = (r, result) => { setTimeout(() => { r.result = result; r.onsuccess?.(); }); return r; };
  return {
    open(name) {
      const first = !data.has(name);
      if (first) data.set(name, new Map());
      const stores = data.get(name), r = {};
      r.result = {
        createObjectStore: (s) => { stores.set(s, new Map()); },
        transaction: () => {
          const tx = { objectStore: (s) => { const m = stores.get(s); return {
            get: (k) => later({}, structuredClone(m.get(k))), getAll: () => later({}, [...m.values()]), getAllKeys: () => later({}, [...m.keys()]),
            put: (v, k) => later({}, void m.set(k ?? v.name, structuredClone(v))), delete: (k) => later({}, void m.delete(k)), clear: () => later({}, void m.clear()),
          }; } };
          setTimeout(() => tx.oncomplete?.(), 2);
          return tx;
        },
      };
      setTimeout(() => { if (first) r.onupgradeneeded?.(); r.onsuccess?.(); });
      return r;
    },
  };
}

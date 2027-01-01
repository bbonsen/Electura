// Files of libraries on this computer: a database of the browser with the texts compressed. Symbols and
// footprints of KiCad are here only in a browser; the desktop app reads KiCad's own folder. Models the
// user chose from a file are here in both.

const NAME = 'electura-kicad';
export const STORES = ['symbols', 'footprints', 'models', 'state'];
/** Takes the place of the database where there is none, such as in a private window. */
const memory = new Map(STORES.map((s) => [s, new Map()]));

let opening = null;
function open() {
  opening ||= new Promise((resolve) => {
    if (!globalThis.indexedDB) return resolve(null);
    const req = indexedDB.open(NAME, 1);
    req.onupgradeneeded = () => STORES.forEach((s) => req.result.createObjectStore(s));
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => { console.warn('Libraries are kept for this session only:', req.error); resolve(null); };
  });
  return opening;
}

const settled = (req) => new Promise((resolve, reject) => { req.onsuccess = () => resolve(req.result); req.onerror = () => reject(req.error); });

export async function get(store, key) {
  const db = await open();
  return db ? settled(db.transaction(store).objectStore(store).get(key)) : memory.get(store).get(key);
}

/** Write `entries`, [[key, value]], all or none of them. */
export async function put(store, entries) {
  const db = await open();
  if (!db) return void entries.forEach(([k, v]) => memory.get(store).set(k, v));
  await new Promise((resolve, reject) => {
    const tx = db.transaction(store, 'readwrite');
    for (const [k, v] of entries) tx.objectStore(store).put(v, k);
    tx.oncomplete = resolve;
    tx.onerror = tx.onabort = () => reject(tx.error?.name === 'QuotaExceededError' ? new Error('The browser gives no more room to keep the libraries in.') : tx.error);
  });
}

export async function keys(store) {
  const db = await open();
  return db ? settled(db.transaction(store).objectStore(store).getAllKeys()) : [...memory.get(store).keys()];
}

export async function drop(store, list) {
  const db = await open();
  for (const k of list) { if (db) await settled(db.transaction(store, 'readwrite').objectStore(store).delete(k)); else memory.get(store).delete(k); }
}

export async function clear(store) {
  const db = await open();
  if (!db) return memory.get(store).clear();
  await settled(db.transaction(store, 'readwrite').objectStore(store).clear());
}

const through = (data, stream) => new Response(new Blob([data]).stream().pipeThrough(stream)).arrayBuffer();
/** A text as compressed bytes, and back. */
export const pack = (text) => through(text, new CompressionStream('gzip'));
export const unpack = async (bytes) => new TextDecoder().decode(await through(bytes, new DecompressionStream('gzip')));

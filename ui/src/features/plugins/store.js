// The plugins that are installed: where they are kept, and how one is taken in.
//
// The desktop app keeps them itself (crates/electura-app/src/plugins.rs). It reads the file, asks the
// user, and remembers what was agreed to; the page is told, and cannot give a permission. In a browser
// the page is the host, and keeps them in the browser's store.

import { call } from '../../core.js';
import { confirm, isDesktop, openDataFiles } from '../../platform.js';
import { toBase64 } from './host.js';

const invoke = (command, args) => window.__TAURI__.core.invoke(command, args);

/** [{ plugin: its description, may, enabled, source, address, size }], by name. */
let list = [];
export const installed = () => list;
export const installedAs = (id) => list.find((p) => p.plugin.id === id) || null;

/** The examples that come with Electura: ui/core/plugins/<name>.wasm. */
export const EXAMPLES = ['parts-check', 'parts-list', 'ring'];

// ---- the browser's store ------------------------------------------------------------------------------

const openDb = () => new Promise((resolve, reject) => {
  const req = indexedDB.open('electura-plugins', 1);
  req.onupgradeneeded = () => req.result.createObjectStore('plugins', { keyPath: 'id' });
  req.onsuccess = () => resolve(req.result);
  req.onerror = () => reject(req.error);
});
async function db(mode, fn) {
  const base = await openDb();
  return new Promise((resolve, reject) => {
    const tx = base.transaction('plugins', mode);
    const req = fn(tx.objectStore('plugins'));
    tx.oncomplete = () => { base.close(); resolve(req.result); };
    tx.onerror = tx.onabort = () => { base.close(); reject(tx.error); };
  });
}
const shown = ({ plugin, may, enabled, source, size }) => ({ plugin, may, enabled, source, size, address: null });

/** Ask about a plugin and keep it. `source` says where it is from, in words for the question. */
async function take(data, source) {
  let had = null, opened;
  try {
    const id = call('plugin.open', { data }).plugin.id;
    const old = installedAs(id);
    had = old && { version: old.plugin.version, source: old.source, may: old.may };
    opened = call('plugin.open', { data, source, had });
  } catch (err) {
    throw new Error(`${source[0].toUpperCase()}${source.slice(1)} is not a plugin that can be installed: ${err.message}.`);
  }
  if (!await confirm(opened.question)) return null;
  const { plugin, size } = opened;
  await db('readwrite', (s) => s.put({ id: plugin.id, plugin, may: plugin.may, enabled: true, source, size, data }));
  return plugin.id;
}

// ---- for both ---------------------------------------------------------------------------------------------

/** Read which plugins there are. */
export async function load() {
  const all = isDesktop ? await invoke('plugins_list') : (await db('readonly', (s) => s.getAll())).map(shown);
  list = (all || []).sort((a, b) => a.plugin.name.localeCompare(b.plugin.name));
  return list;
}

/** The file of a plugin, in base64. */
export async function codeOf(id) {
  const data = isDesktop ? toBase64(new Uint8Array(await invoke('plugin_code', { id }))) : (await db('readonly', (s) => s.get(id)))?.data;
  if (!data) throw new Error('The file of this plugin is not there any more. Install it again.');
  return data;
}

// Each of these resolves to the id of the plugin, or to null when the user said no.

export async function installFile() {
  if (isDesktop) return after(await invoke('plugin_install_file'));
  const [file] = await openDataFiles('Electura plugin', ['wasm']);
  return file ? after(await take(toBase64(file.data), `the file ${file.name}`)) : null;
}

export async function installExample(name) {
  if (isDesktop) return after(await invoke('plugin_install_example', { name }));
  return after(await take(await exampleCode(name), 'the examples of Electura'));
}

/** From a repository. Only the desktop app can: it has git for it. */
export async function installAddress(address) {
  return after(await invoke('plugin_install_address', { address }));
}

async function after(id) {
  if (id) await load();
  return id;
}

export async function setEnabled(id, enabled) {
  if (isDesktop) await invoke('plugin_enable', { id, enabled });
  else {
    const record = await db('readonly', (s) => s.get(id));
    await db('readwrite', (s) => s.put({ ...record, enabled }));
  }
  await load();
}

export async function remove(id) {
  if (isDesktop) await invoke('plugin_remove', { id });
  else await db('readwrite', (s) => s.delete(id));
  await load();
}

async function exampleCode(name) {
  const res = await fetch(new URL(`../../../core/plugins/${name}.wasm`, import.meta.url));
  if (!res.ok) throw new Error('The examples are not in this build. Run "npm run wasm".');
  return toBase64(new Uint8Array(await res.arrayBuffer()));
}

/** What the examples say about themselves: [{ name, plugin }]. */
export async function examples() {
  return Promise.all(EXAMPLES.map(async (name) => ({ name, plugin: call('plugin.open', { data: await exampleCode(name) }).plugin })));
}

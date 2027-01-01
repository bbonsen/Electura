// What differs between the desktop app (Tauri) and a browser: questions, files and cross-origin HTTP.

const tauri = window.__TAURI__?.core;
export const isDesktop = !!tauri;

/**
 * Ask a yes-or-no question; await the answer. Use this and never window.confirm: in the desktop app
 * that returns a promise, which counts as yes before the user has said anything.
 * There is one question at a time: a second one is answered no, and until the first has its answer the
 * page takes no input, so that what was asked about does not change.
 */
export async function confirm(message) {
  if (asking) return false;
  asking = true;
  try {
    return tauri ? await tauri.invoke('confirm', { message }) : window.confirm(message);
  } finally {
    asking = false;
  }
}
let asking = false;
/** How many of the system's file dialogs are open. The page is still alive behind them. */
let picking = 0;
const pick = async (command, args) => {
  picking++;
  try { return await tauri.invoke(command, args); } finally { picking--; }
};
const hold = (e) => { if (asking || picking) { e.preventDefault(); e.stopImmediatePropagation(); } };
if (tauri) for (const type of ['keydown', 'pointerdown', 'mousedown', 'click', 'dblclick', 'pointermove', 'wheel', 'contextmenu']) window.addEventListener(type, hold, { capture: true, passive: false });

/**
 * `fn()` runs when the user closes the desktop app: save what can be saved, and return a question when
 * something would still be lost. A browser has beforeunload for this.
 */
export function onLeave(fn) { leaving.push(fn); }
const leaving = [];
window.__TAURI__?.event?.listen('leave', async () => {
  document.activeElement?.blur?.(); // a field that is being typed in counts too
  const questions = leaving.map((fn) => { try { return fn(); } catch { return 'Something could not be saved. Quit anyway?'; } });
  await tauri.invoke('ready_to_leave', { question: questions.find(Boolean) || null });
});

/**
 * The menu bar of the system, where there is one for the app. `menus`: [{ label, items }], with items
 * { id, label, key? }, { heading }, { divider: true } or a menu again.
 */
export function setSystemMenus(menus) { if (tauri) tauri.invoke('set_menus', { menus }).catch((err) => console.error('Menu bar:', err)); }
/** `fn(id)` runs when the user picks an entry of it. */
export const onSystemMenu = (fn) => window.__TAURI__?.event?.listen('menu', ({ payload }) => { if (!asking && !picking) fn(payload); });

/** Ask for a file and return { name, path, text } or null. `ext` is a list like ['electura']. */
export async function openTextFile(description, ext) {
  if (tauri) return await pick('open_text_file', { description, extensions: ext });
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = ext.map((e) => '.' + e).join(',');
    input.onchange = async () => {
      const f = input.files[0];
      resolve(f ? { name: f.name, path: null, text: await f.text() } : null);
    };
    input.oncancel = () => resolve(null);
    input.click();
  });
}

/** Several files at once (KiCad projects span files). Returns [{ name, text }]. */
export async function openTextFiles(description, ext) {
  if (tauri) return await pick('open_text_files', { description, extensions: ext });
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.multiple = true;
    input.accept = ext.map((e) => '.' + e).join(',');
    input.onchange = async () => resolve(await Promise.all([...input.files].map(async (f) => ({ name: f.name, text: await f.text() }))));
    input.oncancel = () => resolve([]);
    input.click();
  });
}

/** Several files that are not text. Returns [{ name, data }] with the bytes as a Uint8Array. */
export async function openDataFiles(description, ext) {
  if (tauri) return (await pick('open_data_files', { description, extensions: ext })).map((f) => ({ name: f.name, data: Uint8Array.from(f.data) }));
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.multiple = true;
    input.accept = ext.map((e) => '.' + e).join(',');
    input.onchange = async () => resolve(await Promise.all([...input.files].map(async (f) => ({ name: f.name, data: new Uint8Array(await f.arrayBuffer()) }))));
    input.oncancel = () => resolve([]);
    input.click();
  });
}

/** What a folder may hold for the page to read it: more than any KiCad library or project of one's own. */
const FOLDER_LIMIT = 64e6;

/**
 * The text files in a folder and those below it whose names end in one of `ext`. Returns
 * [{ name: 'folder/inside/file.ext', text }], or null when no folder was chosen.
 */
export async function openTextFolder(description, ext) {
  if (tauri) return await pick('open_text_folder', { description, extensions: ext });
  return new Promise((resolve, reject) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.webkitdirectory = true;
    input.onchange = async () => {
      try {
        const files = [...input.files].filter((f) => ext.some((e) => f.name.endsWith('.' + e)));
        if (files.reduce((sum, f) => sum + f.size, 0) > FOLDER_LIMIT) throw new Error('This folder holds too much to read at once. Choose a single library or project.');
        resolve(await Promise.all(files.map(async (f) => ({ name: f.webkitRelativePath || f.name, text: await f.text() }))));
      } catch (err) { reject(err); }
    };
    input.oncancel = () => resolve(null);
    input.click();
  });
}

/**
 * Save text. With `path` (desktop) the file is overwritten in place; otherwise the user picks a
 * location (desktop) or the browser downloads it. Returns the path or name written, or null.
 */
export async function saveTextFile(name, text, { path = null, description = 'File', ext = [] } = {}) {
  if (tauri) {
    if (path) { await tauri.invoke('write_text_file', { path, text }); return path; }
    return await pick('save_text_file', { name, description, extensions: ext, text });
  }
  return download(name, text, 'text/plain');
}

/** Save bytes (a Uint8Array), such as an archive. Returns the path or name written, or null. */
export async function saveDataFile(name, bytes, { description = 'File', ext = [] } = {}) {
  if (tauri) return await pick('save_data_file', { name, description, extensions: ext, data: Array.from(bytes) });
  return download(name, bytes, 'application/octet-stream');
}

function download(name, content, type) {
  const url = URL.createObjectURL(new Blob([content], { type }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 2000);
  return name;
}

/** Save several files into one folder (desktop) or download them one by one (browser). */
export async function saveTextFiles(files) {
  if (tauri) return await pick('save_text_files', { files });
  for (const f of files) await saveTextFile(f.name, f.text);
  return files.length;
}

/** The same for files that are not text: [{ name, data }] with the bytes as a Uint8Array. */
export async function saveDataFiles(files) {
  if (tauri) return await pick('save_data_files', { files: files.map((f) => ({ name: f.name, data: Array.from(f.data) })) });
  for (const f of files) await saveDataFile(f.name, f.data);
  return files.length;
}

/**
 * GET a URL on one of the component-data hosts and return the parsed JSON. The desktop app
 * fetches natively; the dev server proxies; a statically hosted page falls back to a direct
 * request, which works only where the host allows cross-origin requests.
 */
export async function fetchJson(url) {
  if (tauri) return JSON.parse(await tauri.invoke('http_get', { url }));
  let res = null;
  try {
    res = await fetch('/proxy?url=' + encodeURIComponent(url));
    if (res.status === 404) res = null;
  } catch { res = null; }
  if (!res) res = await fetch(url);
  if (!res.ok) throw new Error(`Request failed (${res.status}).`);
  return await res.json();
}

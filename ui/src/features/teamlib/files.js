// The files of a library: which there are in a folder, their text, and the drawings among them.

import { call } from '../../core.js';
import { sort } from '../../kicad/reader.js';

const LIMIT = 64e6;
export const NOT_A_FOLDER_OF_PARTS = 'This folder holds too much to read at once. Choose the folder of the library itself.';

const ending = (path) => path.split('/').pop().split('.').slice(1).pop()?.toLowerCase() || '';
const isHidden = (path) => path.split('/').slice(1).some((n) => n.startsWith('.'));
const isDrawing = (path) => /\.kicad_(sym|mod)$/.test(path);
/** Files that hold text for the core, or a drawing. The desktop app keeps to the same (teamlib.rs). */
const DATABASE = /\.(sqlite3?|db3?)(-wal)?$/i;
const isText = (path) => ['csv', 'kicad_sym', 'kicad_mod', 'kicad_dbl'].includes(ending(path)) || /\/library\.json$/.test(path);

/** Text as the program that wrote it meant it: UTF-8, or what older ones on Windows write. */
export function textOf(bytes) {
  try { return new TextDecoder('utf-8', { fatal: true }).decode(bytes); } catch { return new TextDecoder('windows-1252').decode(bytes); }
}
function base64Of(bytes) {
  let s = '';
  for (let i = 0; i < bytes.length; i += 32768) s += String.fromCharCode(...bytes.subarray(i, i + 32768));
  return btoa(s);
}
const bytesOf = (base64) => Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));

/** What a file input of a browser gives for a folder, as the desktop app gives it: { name, texts, data }. */
export async function fromInput(list) {
  const files = [...list].map((file) => ({ path: file.webkitRelativePath || file.name, file })).filter((f) => !isHidden(f.path) && (isText(f.path) || DATABASE.test(f.path)));
  if (files.reduce((sum, f) => sum + f.file.size, 0) > LIMIT) throw new Error(NOT_A_FOLDER_OF_PARTS);
  const out = { name: (list[0]?.webkitRelativePath || '').split('/')[0], texts: {}, data: {} };
  for (const { path, file } of files) {
    const bytes = new Uint8Array(await file.arrayBuffer());
    if (DATABASE.test(path)) out.data[path] = base64Of(bytes); else out.texts[path] = textOf(bytes);
  }
  return out;
}

/**
 * Read a library from its files: { library, drawings }. Drawings are kept as text: { symbols: { Library:
 * text }, footprints: { 'Library:Name': text } }. Throws when there are no parts in it.
 */
export function readFiles({ texts, data = {} }) {
  const all = { ...texts }, databases = {};
  for (const [path, base64] of Object.entries(data)) { if (DATABASE.test(path)) databases[path] = base64; else all[path] = textOf(bytesOf(base64)); }
  const paths = Object.keys(all);
  const library = call('team.read', { files: Object.fromEntries(paths.filter((p) => !isDrawing(p)).map((p) => [p, all[p]])), data: databases });
  const found = sort(paths.filter(isDrawing).map((path) => ({ path, file: { size: all[path].length, text: all[path] } })));
  const drawings = { symbols: {}, footprints: {} };
  for (const [name, list] of found.symbols) {
    try {
      drawings.symbols[name] = list.length === 1 ? list[0].text : call('index.join', { files: Object.fromEntries(list.map((f, i) => [String(i).padStart(6, '0'), f.text])) });
    } catch (err) { library.notes.push(`The symbols ${name} cannot be read: ${err.message}`); }
  }
  for (const [name, list] of found.footprints) for (const f of list) drawings.footprints[`${name}:${f.name}`] = f.file.text;
  return { library, drawings };
}

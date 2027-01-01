// Altium Designer. Its files are not text: they go to the commands, and come back, as base64. The work
// is done by crates/electura-altium.

import { call } from '../../core.js';
import * as platform from '../../platform.js';

function encode(bytes) {
  let s = '';
  for (let i = 0; i < bytes.length; i += 32768) s += String.fromCharCode(...bytes.subarray(i, i + 32768));
  return btoa(s);
}
const decode = (text) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));

/** The endings as people and Altium write them: a dialog may tell capitals from small letters. */
const endings = (...list) => list.flatMap((e) => [...new Set([e, e.toLowerCase(), e.toUpperCase(), e.slice(0, 3) + e.slice(3).toUpperCase()])]);

export default {
  name: 'Altium',
  design: { ext: endings('PrjPcb', 'SchDoc', 'PcbDoc', 'Harness'), pick: 'Altium project with its sheets and boards (choose them all)', command: 'import.altiumProject' },
  library: { ext: endings('SchLib', 'PcbLib'), command: 'import.altiumLibrary' },
  as: 'data',
  read: async (question, ext) => (await platform.openDataFiles(question, ext)).map((f) => ({ name: f.name, text: encode(f.data) })),
  save: (files) => platform.saveDataFiles(files.map((f) => ({ name: f.name, data: decode(f.data) }))),
  exports: [{ label: 'Altium project (.PrjPcb, .SchDoc, .PcbDoc)', run: (project) => call('export.altiumProject', { project }) }],
};

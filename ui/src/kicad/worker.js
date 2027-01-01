// The web worker that reads a folder of KiCad libraries. In: { files }. Out: { progress }, { end } or { error }.

import { initCore } from '../core.js';
import { readFolder } from './reader.js';

self.onmessage = async ({ data }) => {
  try {
    await initCore();
    self.postMessage({ end: await readFolder(data.files, (done, all) => self.postMessage({ progress: { done, all } })) });
  } catch (err) {
    self.postMessage({ error: String(err?.message || err) });
  }
};

// The web worker of one job, with its own copy of the core.
// In: { cmd, args } once, { stop: { keep } } any time. Out: { ready }, { progress }, { end }, { error }.

import { initCore, call } from './core.js';
import { driveJob, nextTurn } from './job-loop.js';

let stop = null;

self.onmessage = async ({ data }) => {
  if (data.stop) { stop = data.stop; return; }
  try {
    await initCore();
    self.postMessage({ ready: true });
    const end = await driveJob(call, data.cmd, data.args, {
      report: (progress) => self.postMessage({ progress }), stopped: () => stop, pause: nextTurn,
    });
    self.postMessage({ end });
  } catch (err) {
    self.postMessage({ error: String(err?.message || err) });
  }
};

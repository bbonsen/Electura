// The web worker of one plugin. In: { start } once, then { event, ... } one at a time.
// Out: { ready }, { reply }, { error } when the plugin says no, { broken } when it cannot go on.

import { loadPlugin, Broken } from './host.js';

let tell = null;

self.onmessage = async ({ data }) => {
  try {
    if (data.start) {
      tell = await loadPlugin(data.start);
      self.postMessage({ ready: true });
    } else self.postMessage({ reply: tell(data.event, data) });
  } catch (err) {
    const message = String(err?.message || err);
    self.postMessage(err instanceof Broken || !tell ? { broken: message } : { error: message });
  }
};

// Runs a plugin from the page: starts its worker when it is needed, keeps to the time it may take, and
// ends it when it does not behave. The page only waits for messages, so it stays usable whatever the
// plugin does.

/** Milliseconds: to start, to answer when the design has changed, and when the user asked for something. */
export const TIME = { start: 30_000, change: 5_000, user: 120_000 };
/** A worker that had nothing to do for so long is ended, which gives its memory back. */
const IDLE = 120_000;

/** The plugin was ended: it crashed, took too long, or gave back what cannot be used. */
export class Stopped extends Error {}

const worker = () => new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });

/**
 * `code()` gives the file of the plugin in base64, `may` is what it may do. ask() resolves to the
 * plugin's answer; it rejects with Stopped, after which the next ask() starts the plugin anew, or with
 * the error the plugin itself gives.
 */
export function createRunner({ code, may, time = TIME, makeWorker = worker, core = null }) {
  /** The worker, and who waits for its next message: { resolve, reject, timer }. */
  let running = null, waiting = null, idle = 0;
  let last = Promise.resolve();
  /** Goes up with every stop(), so that what was asked before is not begun after it. */
  let round = 0, why = null;

  function end(err = null) {
    clearTimeout(idle);
    running?.terminate();
    running = null;
    const w = waiting;
    waiting = null;
    if (!w) return;
    clearTimeout(w.timer);
    w.reject(err || new Stopped('it was stopped'));
  }

  /** Send a message and wait for the answer, at most so long. */
  function send(message, ms) {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => end(new Stopped(`it took longer than the ${ms / 1000} seconds it may`)), ms);
      waiting = { resolve, reject, timer };
      running.postMessage(message);
    });
  }

  function got(data) {
    if (data.broken !== undefined) return end(new Stopped(data.broken));
    const w = waiting;
    waiting = null;
    if (!w) return;
    clearTimeout(w.timer);
    if (data.error !== undefined) w.reject(new Error(data.error)); else w.resolve(data.reply);
  }

  async function start(mine) {
    const data = await code();
    if (mine !== round) throw new Stopped(why);
    return begin(data);
  }
  async function begin(data) {
    const mine = running = makeWorker();
    mine.onmessage = (e) => { if (mine === running) got(e.data); };
    mine.onerror = (e) => { e.preventDefault?.(); if (mine === running) end(new Stopped(e.message || 'it crashed')); };
    await send({ start: { data, may, core } }, time.start);
  }

  async function turn(event, { project, config, cause = 'user' }, mine) {
    if (mine !== round) throw new Stopped(why);
    clearTimeout(idle);
    if (!running) await start(mine);
    try {
      // Without permission to read, the design does not even get into the worker.
      return await send({ event, project: may.read ? project : null, config, cause }, time[cause]);
    } finally {
      idle = setTimeout(() => { if (!waiting) end(); }, IDLE);
      idle.unref?.();
    }
  }

  return {
    /** One after the other: a plugin does one thing at a time. */
    ask(event, context = {}) {
      const mine = round;
      const answer = last.then(() => turn(event, context, mine));
      last = answer.catch(() => {});
      return answer;
    },
    /** End it, with everything that was asked of it. */
    stop(reason = 'it was stopped') {
      round++;
      why = reason;
      end(new Stopped(reason));
    },
    get alive() { return !!running; },
  };
}

// The side of Electura that a plugin talks to. Runs in the plugin's web worker, with a copy of the core
// of its own, so that nothing a plugin does can hold up or spoil the one the window works with.
//
// The plugin is a WebAssembly module. It has its own memory, and one way out: `electura.host`, which ends
// in answer() below. There it gets commands of the core, which reach neither files nor the net. What it
// gives back goes through `plugin.reply` of the core, which holds it against what the user agreed to.

import { initCore, call, coreMemory } from '../../core.js';

/** What the copy of the core may take for the plugin's sake, and the longest text that is passed. */
const CORE_MEMORY = 1024 * 1024 * 1024, LONGEST = 64 * 1024 * 1024;

/** After this the plugin cannot go on: its memory may be in any state. */
export class Broken extends Error {}

/**
 * Get a plugin ready. `data`: its file in base64; `may`: what the user agreed to; `core`: the module of
 * the core, when it cannot be fetched (tests).
 */
export async function loadPlugin({ data, may, core = null }) {
  await initCore(core);
  const { module } = call('plugin.open', { data });
  // name -> { project: works on one, job }. What runs or takes in plugins is not for plugins.
  const commands = new Map(call('commands').filter((c) => !/^(plugin|job)\./.test(c.name))
    .map((c) => [c.name, { project: /^[^{]*\{project\b/.test(c.about), job: !!c.job }]));
  let plugin = null, now = null;

  const put = (text) => {
    const bytes = new TextEncoder().encode(text);
    const at = plugin.el_alloc(bytes.length + 4) >>> 0;
    new DataView(plugin.memory.buffer).setUint32(at, bytes.length, true);
    new Uint8Array(plugin.memory.buffer, at + 4, bytes.length).set(bytes);
    return at;
  };
  const read = (at, length) => {
    if (length > LONGEST) throw new Broken('it passed on a text that is too long');
    return new TextDecoder('utf-8', { fatal: true }).decode(new Uint8Array(plugin.memory.buffer, at >>> 0, length));
  };

  function run(request) {
    const { cmd, args = {} } = JSON.parse(request);
    if (cmd === 'design') {
      if (!may.read) throw new Error('This plugin may not read the design.');
      if (!now.project) throw new Error('No design is open.');
      return now.project;
    }
    const known = commands.get(cmd);
    if (!known) throw new Error(`There is no command '${cmd}' for plugins.`);
    const given = known.project && args.project === undefined && may.read ? { project: now.project, config: now.config, ...args } : args;
    if (!known.job) return call(cmd, given);
    const { job } = call('job.start', { cmd, args: given });
    for (;;) {
      const step = call('job.step', { job, budgetMs: 200 });
      if (step.done) return step.result;
    }
  }

  /** What `electura.host` does. A command that fails is an answer; a core that breaks is the end. */
  function host(at, length) {
    let reply;
    const request = read(at, length >>> 0);
    try {
      reply = { ok: run(request) ?? null };
    } catch (err) {
      if (err instanceof WebAssembly.RuntimeError) throw new Broken('a command it used did not survive what it was given');
      reply = { error: String(err.message || err) };
    }
    if (coreMemory() > CORE_MEMORY) throw new Broken('it used too much memory');
    return put(JSON.stringify(reply));
  }

  try {
    const { instance } = await WebAssembly.instantiate(fromBase64(module), { electura: { host } });
    plugin = instance.exports;
  } catch (err) {
    throw new Broken(`it cannot be started (${err.message})`);
  }

  /**
   * Tell the plugin about an event and return its answer, checked. `cause` is 'user' when a person asked
   * for it and 'change' when not. Throws Broken when the plugin cannot be used any more.
   */
  return function tell(event, { project = null, config = null, cause = 'user' } = {}) {
    now = { project: may.read ? project : null, config };
    let said;
    try {
      const text = new TextEncoder().encode(JSON.stringify(event));
      const at = plugin.el_alloc(text.length) >>> 0;
      new Uint8Array(plugin.memory.buffer, at, text.length).set(text);
      const out = plugin.el_call(at, text.length) >>> 0;
      const length = new DataView(plugin.memory.buffer).getUint32(out, true);
      said = read(out + 4, length);
    } catch (err) {
      if (err instanceof Broken) throw err;
      const full = plugin.memory.buffer.byteLength >= 200 * 1024 * 1024;
      const why = full ? 'it ran out of memory' : /stack|recursion/i.test(err.message) ? 'it called itself without end' : err instanceof WebAssembly.RuntimeError ? 'it crashed' : 'what it gave back cannot be read';
      throw new Broken(`${why} (${err.message})`);
    } finally {
      now = null;
    }
    let reply;
    try { reply = JSON.parse(said); } catch { throw new Broken('what it gave back is not JSON'); }
    if (typeof reply?.error === 'string') throw new Error(reply.error.slice(0, 1000));
    const checked = call('plugin.reply', { reply: reply?.ok ?? null, may, cause });
    if (checked.propose) checked.propose = tried(checked.propose, project, config);
    return checked;
  };
}

/**
 * Make the proposal and do with it, here, what the window will do once it is accepted. A design that the
 * core cannot digest takes this copy with it and not the one of the window.
 */
function tried({ title, summary, project: after }, project, config) {
  try {
    const proposal = call('plugin.proposal', { title, summary, before: project, after });
    const { project: next } = call('proposal.apply', { project, proposal, base: project });
    call('erc', { project: next, config });
    call('board.sync', { project: next });
    if (next.board) call('board.drc', { project: next, copper: true });
    return proposal;
  } catch (err) {
    if (err instanceof WebAssembly.RuntimeError) throw new Broken('it gave back a design that Electura cannot work with');
    throw err;
  }
}

export const fromBase64 = (text) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
export function toBase64(bytes) {
  let out = '';
  for (let i = 0; i < bytes.length; i += 32768) out += String.fromCharCode(...bytes.subarray(i, i + 32768));
  return btoa(out);
}

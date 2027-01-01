// A library in a web service, in the format of KiCad's HTTP libraries. The core says what to ask and reads
// the replies; this sends the requests, a few at a time.
//
// In the desktop app they go through its own process, which adds the token (teamlib.rs). In a browser they
// go straight to the service, if it takes any from web pages, and the token is in the memory of this page.

import { call } from '../../core.js';
import { isDesktop, confirm } from '../../platform.js';

const AT_ONCE = 4;
/** Parts that cannot be read are left out and named, up to this many; with more, something else is wrong. */
const MOST_FAILED = 20;
const LARGEST = 32e6;

const tauri = globalThis.window?.__TAURI__?.core;
const tokens = new Map();
const error = (kind, message) => Object.assign(new Error(message), { kind });
const pause = (ms) => new Promise((r) => setTimeout(r, ms));

/** The service at an address, as { kind, place }, when the user agrees to it; else null. */
export async function locate(address) {
  if (isDesktop) return tauri.invoke('team_address', { kind: 'web', address });
  const place = call('team.service', { address }).address, { protocol, hostname, origin } = new URL(place);
  if (protocol !== 'https:' && !['localhost', '127.0.0.1', '[::1]'].includes(hostname)) throw new Error('The address has to begin with https://. Only a service on this computer can do without.');
  return await confirm(`Fetch the library of your company or team from the web service\n\n${place}\n\nElectura does not know ${origin}. Allow it only if you trust it. A token you enter for it goes there and nowhere else.`) ? { kind: 'web', place } : null;
}

/** Keep a token for a service; `fresh` when it is not in use yet. */
export async function setToken(place, token, fresh) {
  if (isDesktop) return tauri.invoke('team_token', { new: fresh, token });
  if (!/^[\x21-\x7e]+$/.test(token.trim())) throw new Error('This is not a token: it is empty or has spaces or special characters in it.');
  tokens.set(new URL(place).origin, token.trim());
}
export const forgetToken = (place) => tokens.delete(new URL(place).origin);

async function send(place, path, fresh, signal) {
  if (isDesktop) return tauri.invoke('team_request', { new: fresh, path });
  const { origin } = new URL(place), token = tokens.get(origin);
  let response, body;
  try {
    response = await fetch(`${place}/${path}`, {
      headers: { accept: 'application/json', ...(token && { authorization: `Token ${token}` }) },
      redirect: 'error', credentials: 'omit', referrerPolicy: 'no-referrer', cache: 'no-store', signal,
    });
    body = await response.text();
  } catch {
    throw error('offline', `${origin} cannot be reached, or takes no requests from web pages. The desktop app can use it in that case.`);
  }
  if (body.length > LARGEST) throw error('failed', `A reply of ${origin} is too large to be read.`);
  return { status: response.status, body };
}

/**
 * Read the whole library: { library, drawings }. `fresh` when it is not in use yet; `progress(done, all)`
 * tells how far it is, and `signal` stops it. Throws when a list cannot be had, as what is missing would
 * look like parts that are not approved any more.
 */
export async function readService(place, { fresh = false, progress = () => {}, signal } = {}) {
  const parts = [], notes = [], stop = new AbortController();
  const queue = call('team.service', { address: place }).next.map((n) => ({ ...n, at: [] }));
  let asked = 0, done = 0, failed = 0;
  signal?.addEventListener('abort', () => stop.abort());

  async function one(ask) {
    for (let wait = 1000; ; wait *= 2) {
      const reply = await send(place, ask.path, fresh, stop.signal);
      const answer = call('team.readReply', { ask, ...reply });
      if (!answer.problem) {
        // One after the other and not by spreading: a list can hold very many.
        for (const part of answer.parts) parts.push({ at: ask.at, part });
        answer.next.forEach((n, i) => queue.push({ ...n, at: [...ask.at, i] }));
        notes.push(...answer.notes);
        return;
      }
      const { kind, message } = answer.problem;
      if (kind === 'limit' && wait <= 8000 && !stop.signal.aborted) { await pause(wait); continue; }
      if (kind !== 'failed' || ask.what !== 'part' || ++failed > MOST_FAILED) throw error(kind, message);
      notes.push(`The part at ${decodeURIComponent(ask.path)} is left out. ${message}`);
      return;
    }
  }
  const working = new Set();
  try {
    while (queue.length || working.size) {
      while (queue.length && working.size < AT_ONCE) {
        const ask = queue.shift();
        asked++;
        const job = one(ask).finally(() => { working.delete(job); progress(++done, asked + queue.length); });
        working.add(job);
      }
      await Promise.race(working);
      if (signal?.aborted) break;
    }
  } catch (err) {
    stop.abort();
    await Promise.allSettled(working);
    if (!signal?.aborted) throw err instanceof Error ? err : error(err?.kind, err?.message || String(err));
  }
  if (signal?.aborted) { await Promise.allSettled(working); throw error('stopped', 'Stopped. Nothing has changed.'); }
  // In the order of the lists, however the replies came in, so that the first of two with a number stays the first.
  const before = (a, b) => { const i = a.findIndex((n, k) => n !== b[k]); return i < 0 ? 0 : a[i] - (b[i] ?? -1); };
  parts.sort((a, b) => before(a.at, b.at));
  const library = call('team.join', { name: new URL(place).hostname, parts: parts.map((p) => p.part), notes });
  return { library, drawings: { symbols: {}, footprints: {} } };
}

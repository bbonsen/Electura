// Part suppliers: which there are, the user's keys for them, and the requests.
//
// What to ask and how to read the reply is in the core (`parts.*`). In the desktop app the key is in
// the key store of the system, and its own process adds it to the request (crates/electura-app/src/
// suppliers.rs); this page can set a key and delete it, but not read it back. In a browser there is no
// key store: the key stays in the memory of this page and is gone with it, and requests go through the
// development server, as the suppliers take none from web pages.
//
// Nothing is asked until the user asks for it. Prices are in memory only.

import { call } from './core.js';
import { isDesktop } from './platform.js';

const tauri = globalThis.window?.__TAURI__?.core;

let list = null;
/** The sources that may be used, in the order they are shown; see `Info` in electura-parts. */
export const sources = () => (list ||= call('parts.sources').filter((s) => !s.closed));
export const sourceById = (id) => sources().find((s) => s.id === id);
export const sourceName = (id) => (id === 'list' ? 'Price list' : sourceById(id)?.name || id);

// ---- what the user has set -------------------------------------------------------------------------

const SETTINGS = 'electura.suppliers';
/** { country, currency, off: [id] }: nothing secret. */
export function settings() {
  let s = {};
  try { s = JSON.parse(localStorage.getItem(SETTINGS)) || {}; } catch { /* as if there were none */ }
  return { country: s.country ?? homeCountry(), currency: s.currency || '', off: Array.isArray(s.off) ? s.off : [] };
}
export function change(more) {
  try { localStorage.setItem(SETTINGS, JSON.stringify({ ...settings(), ...more })); } catch { /* not kept, then */ }
}
function homeCountry() {
  return /-([A-Z]{2})\b/.exec(globalThis.navigator?.language || '')?.[1] || '';
}
export const isOn = (id) => !settings().off.includes(id);
export const setOn = (id, on) => change({ off: [...settings().off.filter((x) => x !== id), ...(on ? [] : [id])] });
const place = () => { const { country, currency } = settings(); return { ...(country ? { country } : {}), ...(currency ? { currency } : {}) }; };

// ---- keys --------------------------------------------------------------------------------------------

const memory = new Map();
const tokens = new Map();

export const keyKept = isDesktop ? 'in the key store of your system' : 'in the memory of this page, until you reload or close it';
export const needsKey = (id) => sourceById(id).key.length > 0;

export async function hasKey(id) {
  return isDesktop ? tauri.invoke('supplier_key_present', { source: id }) : memory.has(id);
}
export async function setKey(id, fields) {
  if (isDesktop) return tauri.invoke('supplier_key_set', { source: id, id: fields.id || null, secret: fields.secret || '' });
  const key = Object.fromEntries(sourceById(id).key.map((f) => [f.name, (fields[f.name] || '').trim()]));
  if (!Object.values(key).every((v) => /^[\x21-\x7e]+$/.test(v))) throw new Error('This is not a key: a field is empty or has spaces or special characters in it.');
  tokens.delete(id);
  memory.set(id, key);
}
export async function deleteKey(id) {
  if (isDesktop) return tauri.invoke('supplier_key_delete', { source: id });
  tokens.delete(id);
  memory.delete(id);
}

// ---- requests ------------------------------------------------------------------------------------------

/** Pass a request on through the development server: { status, body, retryAfter }. */
async function pass(name, request, signal) {
  let res = null;
  try {
    res = await fetch('/proxy', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(request), signal });
  } catch (err) { if (signal?.aborted) throw err; }
  if (res?.headers.get('x-passed-on')) return { status: res.status, body: await res.text(), retryAfter: res.headers.get('retry-after') };
  if (res?.status === 502) throw new Error(`${name} cannot be reached.`);
  return null;
}

async function send(id, request, signal) {
  if (isDesktop) return tauri.invoke('supplier_request', { source: id, request });
  const { name, access: { auth } } = sourceById(id);
  const headers = { accept: 'application/json', ...Object.fromEntries(request.headers) };
  const only = 'This works in the desktop app, or with the development server.';
  if (auth.kind === 'none') {
    const reply = await pass(name, { ...request, headers }, signal);
    if (reply) return reply;
    // A page that is only served: some let any page ask.
    const res = await fetch(request.url, { signal }).catch((err) => { throw signal?.aborted ? err : new Error(`${name} cannot be reached. ${only}`); });
    return { status: res.status, body: await res.text(), retryAfter: res.headers.get('retry-after') };
  }
  const key = memory.get(id);
  if (!key) throw new Error(`There is no key for ${name} yet.`);
  const go = async (r) => { const reply = await pass(name, r, signal); if (!reply) throw new Error(`${name} cannot be reached. ${only}`); return reply; };
  if (auth.kind === 'query') {
    const url = new URL(request.url);
    url.searchParams.append(auth.name, key.secret);
    return go({ ...request, url: String(url), headers });
  }
  for (;;) {
    const old = tokens.get(id);
    let token = old && Date.now() < old.end ? old.token : null;
    const fresh = !token;
    if (fresh) {
      const form = new URLSearchParams({ client_id: key.id, client_secret: key.secret, grant_type: 'client_credentials', ...(auth.scope ? { scope: auth.scope } : {}) });
      const reply = await go({ method: 'POST', url: auth.url, headers: { accept: 'application/json', 'content-type': 'application/x-www-form-urlencoded' }, body: String(form) });
      if (reply.status !== 200) return { ...reply, status: reply.status >= 400 && reply.status < 404 ? 401 : reply.status, body: '' };
      let said = null;
      try { said = JSON.parse(reply.body); } catch { /* said below */ }
      if (!said?.access_token) throw new Error(`${name} did not give access.`);
      token = said.access_token;
      tokens.set(id, { token, end: Date.now() + ((said.expires_in || 0) - 30) * 1000 });
    }
    const reply = await go({ ...request, headers: { ...headers, authorization: `Bearer ${token}`, ...(auth.idHeader ? { [auth.idHeader]: key.id } : {}) } });
    if (reply.status !== 401) return reply;
    tokens.delete(id);
    if (fresh) return reply; // else it may have ended early: once more with a new one
  }
}

/** When each source was asked in the last minute. */
const asked = new Map();
/** Wait until a source may be asked again: no more than its limit for a minute. */
async function turn(id, signal) {
  const { perMinute } = sourceById(id);
  for (;;) {
    const now = Date.now();
    const recent = (asked.get(id) || []).filter((t) => now - t < 60000);
    asked.set(id, recent);
    if (recent.length < perMinute) return void recent.push(now);
    await new Promise((resolve, reject) => {
      const stop = () => { clearTimeout(timer); reject(signal.reason); };
      const timer = setTimeout(() => { signal?.removeEventListener('abort', stop); resolve(); }, 60050 - (now - recent[0]));
      signal?.addEventListener('abort', stop, { once: true });
    });
  }
}

/** Sources that asked to be left alone: until when, and what they said. */
const resting = new Map();

/** Send one request: { parts } or { problem: { kind: 'key' | 'limit' | 'failed', message } }. */
async function ask(id, request, { all = false, signal = null } = {}) {
  const rest = resting.get(id);
  if (rest && Date.now() < rest.until) return { problem: { ...rest.problem, message: `${sourceName(id)} takes no more requests until ${new Date(rest.until).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}.` } };
  await turn(id, signal);
  signal?.throwIfAborted();
  let reply;
  try {
    reply = await send(id, request, signal);
  } catch (err) {
    if (signal?.aborted) throw signal.reason;
    return { problem: { kind: 'failed', message: String(err?.message || err) } };
  }
  signal?.throwIfAborted();
  const read = call('parts.read', { source: id, ...reply, date: new Date().toISOString(), all });
  if (read.problem?.kind === 'limit' && read.problem.retryAfter) resting.set(id, { until: Date.now() + read.problem.retryAfter * 1000, problem: read.problem });
  return read;
}

/** Look for parts at one source. */
export async function search(id, query, signal = null) {
  return ask(id, call('parts.search', { source: id, query, ...place() }), { signal });
}

/**
 * The offers of a source for what a design needs. `onStep(done, of)` is called after each request. A
 * problem ends it; what came before it counts.
 */
export async function lookup(id, { project, config = null }, { signal = null, onStep = () => {} } = {}) {
  const { requests } = call('parts.lookup', { project, ...(config ? { config } : {}), source: id, ...place() });
  const parts = [];
  onStep(0, requests.length);
  for (const [i, request] of requests.entries()) {
    const reply = await ask(id, request, { all: true, signal });
    if (reply.problem) return { parts, problem: reply.problem };
    parts.push(...reply.parts);
    onStep(i + 1, requests.length);
  }
  return { parts };
}

// ---- for showing it ----------------------------------------------------------------------------------------

/** An amount with its currency; small prices with the digits that count. */
export function money(amount, currency) {
  const digits = amount > 0 && amount < 1 ? 4 : 2;
  try {
    return new Intl.NumberFormat(undefined, { style: 'currency', currency, minimumFractionDigits: 2, maximumFractionDigits: digits }).format(amount);
  } catch {
    return `${currency} ${amount.toFixed(digits)}`;
  }
}
export const day = (date) => { const d = new Date(date); return Number.isNaN(+d) ? date || '' : d.toLocaleDateString(undefined, { dateStyle: 'medium' }); };

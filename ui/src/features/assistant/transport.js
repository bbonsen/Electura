// Requests to model services, and the user's keys for them.
//
// In the desktop app both are in its own process (crates/electura-app/src/keys.rs): the key is in the
// key store of the system, this page can set it and delete it but not read it back.
// In a browser there is no key store. The key stays in the memory of this page and is gone with it: it
// is not written to any storage. Requests go straight to the service, if it takes any from web pages.

import { isDesktop, confirm } from '../../platform.js';
import { ADAPTERS, eventReader, errorText } from './adapters/index.js';
import { PRESETS, originOf, isLocal } from './services.js';

const tauri = globalThis.window?.__TAURI__?.core;
const memory = new Map();

/** May this service be used? The user is asked about one that is not in hosts.json. */
export async function allowService(url) {
  if (isDesktop) return tauri.invoke('service_allow', { url });
  const known = PRESETS.some((p) => p.url && !p.local && originOf(p.url) === originOf(url));
  return known || confirm(`Let the assistant send your messages and parts of your design to\n\n${originOf(url)}\n\nElectura does not know this service. Allow it only if you trust it.`);
}

export const keyKept = isDesktop ? 'in the key store of your system' : 'in the memory of this page, until you reload or close it';

export async function setKey(url, key) {
  if (isDesktop) return tauri.invoke('key_set', { url, key });
  if (!/^[\x21-\x7e]+$/.test(key.trim())) throw new Error('This is not a key: it is empty or has spaces or special characters in it.');
  memory.set(originOf(url), key.trim());
}
export async function hasKey(url) {
  return isDesktop ? tauri.invoke('key_present', { url }) : memory.has(originOf(url));
}
export async function deleteKey(url) {
  if (isDesktop) return tauri.invoke('key_delete', { url });
  memory.delete(originOf(url));
}
/** Take back the permission for a service, and its key. */
export async function forgetService(url) {
  if (isDesktop) return tauri.invoke('service_forget', { url });
  memory.delete(originOf(url));
}

export class ServiceError extends Error {
  constructor(message, status = 0) { super(message); this.status = status; }
}

function explain(status, body, url) {
  const host = new URL(url).host;
  const said = errorText(body);
  const what = {
    401: `${host} does not accept the key.`,
    402: `Your account at ${host} has no credit left.`,
    403: `${host} refuses this request.`,
    404: `${host} does not know this address or model.`,
    413: 'The conversation has become too long. Start a new one.',
    429: `${host} asks to wait: too many requests, or the credit is used up.`,
    529: `${host} is overloaded. Try again in a moment.`,
  }[status] || (status >= 500 ? `${host} has a problem (${status}).` : `${host} refuses this request (${status}).`);
  return new ServiceError(said ? `${what} It says: ${said}` : what, status);
}

/** Send a request; `onLine` gets each line of a streamed reply. Resolves to { status, body }. */
async function send(service, { path, headers, body }, { onLine = null, signal = null } = {}) {
  const url = service.url + path;
  const { auth } = ADAPTERS[service.adapter];
  const text = body === undefined ? undefined : JSON.stringify(body);
  const all = { ...headers, ...(text === undefined ? {} : { 'content-type': 'application/json' }) };
  signal?.throwIfAborted();
  if (isDesktop) {
    const id = crypto.randomUUID();
    const lines = new tauri.Channel();
    const request = { id, url, auth, headers: Object.entries(all), body: text, stream: !!onLine };
    return new Promise((resolve, reject) => {
      let seen = 0;
      let reply = null;
      const stop = (reason) => { void tauri.invoke('model_stop', { id }); reject(reason); };
      // The answer to invoke() may overtake the last lines.
      const finish = () => { if (reply && seen >= reply.lines) resolve(reply); };
      lines.onmessage = (line) => {
        seen++;
        try { if (!signal?.aborted) onLine?.(line); } catch (err) { return stop(err); }
        finish();
      };
      signal?.addEventListener('abort', () => stop(signal.reason), { once: true });
      tauri.invoke('model_request', { request, lines }).then((r) => { reply = r; finish(); }, (err) => reject(new ServiceError(String(err))));
    });
  }
  const key = memory.get(originOf(url));
  if (key) Object.assign(all, auth === 'api-key' ? { 'x-api-key': key } : { authorization: `Bearer ${key}` });
  // Anthropic wants to hear that the key is the user's own and not part of the page.
  if (auth === 'api-key') all['anthropic-dangerous-direct-browser-access'] = 'true';
  let res;
  try {
    res = await fetch(url, { method: text === undefined ? 'GET' : 'POST', headers: all, body: text, signal, redirect: 'error', credentials: 'omit', referrerPolicy: 'no-referrer' });
  } catch (err) {
    if (signal?.aborted) throw signal.reason;
    const host = new URL(url).host;
    throw new ServiceError(isLocal(url)
      ? `${host} does not answer. Is the program running, and does it take requests from web pages?`
      : `${host} cannot be reached. You may be offline, or it takes no requests from web pages; then use the desktop app.`);
  }
  if (!onLine || !res.ok) return { status: res.status, body: await res.text() };
  const read = res.body.pipeThrough(new TextDecoderStream()).getReader();
  let rest = '';
  try {
    for (;;) {
      const { done, value } = await read.read();
      rest += value || '';
      const lines = rest.split('\n');
      rest = done ? '' : lines.pop();
      for (const line of lines) onLine(line.replace(/\r$/, ''));
      if (done) return { status: res.status, body: '' };
    }
  } catch (err) {
    void read.cancel().catch(() => {});
    if (signal?.aborted) throw signal.reason;
    throw err instanceof TypeError ? new ServiceError(`The reply of ${new URL(url).host} broke off.`) : err;
  }
}

const good = (status) => status >= 200 && status < 300;

/** The models a service offers, those that cannot use tools left out. */
export async function listModels(service) {
  const adapter = ADAPTERS[service.adapter];
  const { status, body } = await send(service, { path: adapter.models, headers: adapter.headers });
  if (!good(status)) throw explain(status, body, service.url);
  let list;
  try { list = adapter.readModels(JSON.parse(body)); } catch { throw new ServiceError('The list of models cannot be read. Is this the right address?'); }
  return list.filter((m) => m.id && m.tools !== false).sort((a, b) => String(a.name).localeCompare(b.name, 'en', { numeric: true }));
}

/** Things a service turned out not to know, by address and model. */
const relaxed = new Map();

/** One question to the model. Resolves to a reply as described in adapters/index.js. */
export async function ask(service, { system, turns, tools }, { onText = () => {}, signal = null } = {}) {
  const adapter = ADAPTERS[service.adapter];
  const from = fromOf(service);
  const relax = relaxed.get(from) || new Set();
  relaxed.set(from, relax);
  for (;;) {
    const reader = adapter.reader({ onText });
    const events = eventReader((data) => reader.event(data));
    const request = adapter.request({ model: service.model, output: service.output, system, turns, tools, from, relax });
    const { status, body } = await send(service, request, { onLine: (l) => events.line(l), signal });
    if (good(status)) {
      events.end();
      return { ...reader.result(), from };
    }
    const without = adapter.relax(status, errorText(body));
    if (!without || relax.has(without)) throw explain(status, body, service.url);
    relax.add(without);
  }
}

/** Names the model a reply came from. */
export const fromOf = (service) => `${service.adapter}|${service.url}|${service.model}`;

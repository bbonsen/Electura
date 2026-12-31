// The model services the user can choose from, and what they have chosen. No service comes first:
// until one is chosen and agreed to, nothing is sent anywhere.
//
// What is kept here is not secret: addresses, the model, the services agreed to. Keys are not among
// it; see transport.js.

/** In the order of the alphabet. The hosts of those on the internet are in hosts.json. */
export const PRESETS = [
  { id: 'anthropic', name: 'Anthropic', url: 'https://api.anthropic.com/v1', adapter: 'anthropic' },
  { id: 'lmstudio', name: 'LM Studio', url: 'http://localhost:1234/v1', adapter: 'chat', local: true },
  { id: 'ollama', name: 'Ollama', url: 'http://localhost:11434/v1', adapter: 'chat', local: true,
    hint: 'Give the model room for a design: start Ollama with OLLAMA_CONTEXT_LENGTH=32768. Its usual 4096 tokens are too few.' },
  { id: 'openai', name: 'OpenAI', url: 'https://api.openai.com/v1', adapter: 'responses',
    hint: 'OpenAI takes no requests from web pages. Use the desktop app for it.' },
  { id: 'openrouter', name: 'OpenRouter', url: 'https://openrouter.ai/api/v1', adapter: 'chat' },
  { id: 'other', name: 'Another service or program', url: '', adapter: 'chat', other: true },
];

const KEY = 'electura.assistant';

const read = () => {
  try { return JSON.parse(localStorage.getItem(KEY)) || {}; } catch { return {}; }
};
const write = (s) => {
  try { localStorage.setItem(KEY, JSON.stringify(s)); } catch { /* not kept, then */ }
};

export const presetOf = (id) => PRESETS.find((p) => p.id === id);
export const isLocal = (url) => { try { return ['localhost', '127.0.0.1', '[::1]'].includes(new URL(url).hostname); } catch { return false; } };
export const originOf = (url) => new URL(url).origin;

/** Check the address of a service and give it back without a slash at the end. Throws what is wrong. */
export function checkUrl(text) {
  let url;
  try { url = new URL(text.trim()); } catch { throw new Error('This is not a web address.'); }
  if (url.protocol !== 'https:' && !(url.protocol === 'http:' && isLocal(url))) throw new Error('The address has to start with https://. Only a program on this computer may be reached with http://.');
  if (url.username || url.password || url.search || url.hash) throw new Error('Give the address without a name, a password or anything after a question mark.');
  return url.href.replace(/\/+$/, '');
}

/** The service in use: { preset, name, url, adapter, model, output? }, or null. */
export function currentService() {
  const s = read();
  return s.current?.model && agreed(s.current.url) ? s.current : null;
}
export function useService(service) {
  const { preset, name, url, adapter, model, output } = service;
  const s = read();
  write({ ...s, current: { preset, name, url, adapter, model, output }, last: { ...s.last, [preset]: { url, adapter, model } } });
}
/** What was last used with a preset: { url, adapter, model }. */
export const lastUsed = (preset) => read().last?.[preset] || null;

/** The user has read what is sent to this service. */
export const agreed = (url) => { try { return !!read().agreed?.includes(originOf(url)); } catch { return false; } };
export function agree(url) {
  const s = read();
  write({ ...s, agreed: [...new Set([...(s.agreed || []), originOf(url)])] });
}
export function disagree(url) {
  const s = read();
  const origin = originOf(url);
  const current = s.current && originOf(s.current.url) === origin ? null : s.current;
  write({ ...s, current, agreed: (s.agreed || []).filter((o) => o !== origin) });
}

/** What the user reads before the first request to a service, as [heading, text]. */
export function disclosure(url) {
  const local = isLocal(url);
  const origin = originOf(url);
  return [
    ['Sent', 'What you write to the assistant, and what it reads of the open project to answer: names of sheets and nets, parts with their values and properties, their places, and results of the checks. Every message goes with the whole conversation before it.'],
    ['Where to', local
      ? `${origin}, a program on this computer. Some of these programs also offer models that run on the internet; with one of those, the program sends everything on.`
      : `${origin}, directly from this computer. There is no Electura server in between. What the service keeps, and what it does with it, is in its own terms.`],
    ['Part search', 'When the assistant looks for parts on sale, its search words go to jlcsearch.tscircuit.com and part numbers to easyeda.com, as in the component picker.'],
    ['Not sent', 'Anything while you do not use the assistant; the location of your files; your keys to anyone but the service they belong to.'],
    ...(local ? [] : [['Cost', 'The service charges your account for every message. The panel shows how much text went back and forth.']]),
  ];
}

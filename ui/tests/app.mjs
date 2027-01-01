// The whole app in Node, with every feature: for tests about everything that is registered.
import { readFileSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { installPage, El } from './dom.mjs';
import { help } from '../../scripts/help.mjs';
import { features } from '../../scripts/features.mjs';

const WITHOUT_END = new Set(['link', 'meta', 'input', 'path', 'br', 'hr']);

/** The elements of index.html, so that main.js finds the page it expects. */
function fillFrom(html, body) {
  const inside = /<body([^>]*)>([\s\S]*)<\/body>/.exec(html);
  const at = [body];
  const give = (el, text) => {
    for (const [, name, value = ''] of text.matchAll(/([\w-]+)(?:="([^"]*)")?/g)) {
      if (name === 'class') el.className = value;
      else if (name.startsWith('data-')) el.dataset[name.slice(5)] = value;
      else if (name === 'hidden') el.hidden = true;
      else { el.setAttribute(name, value); if (name === 'title') el.title = value; }
    }
  };
  give(body, inside[1]);
  for (const [, end, tag, attrs, closed, text] of inside[2].matchAll(/<(\/?)([a-z]\w*)([^>]*?)(\/?)>|([^<]+)/g)) {
    if (text !== undefined) { if (text.trim()) at.at(-1).append(text.trim()); continue; }
    if (tag === 'script') continue;
    if (end) { at.pop(); continue; }
    const el = new El(tag);
    give(el, attrs);
    at.at(-1).append(el);
    if (!closed && !WITHOUT_END.has(tag)) at.push(el);
  }
}

/** What has to be there when the modules are loaded; nothing of it reaches the disk or the net. */
function installBrowser({ desktop }) {
  const store = new Map();
  const set = (name, value) => Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
  set('localStorage', { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, String(v)), removeItem: (k) => store.delete(k) });
  set('location', { search: '', href: 'http://localhost/', hostname: 'localhost' });
  set('ResizeObserver', class { observe() {} disconnect() {} });
  set('Path2D', class { addPath() {} });
  set('getComputedStyle', () => ({ getPropertyValue: () => '#888888' }));
  set('indexedDB', { open: () => { const r = {}; setTimeout(() => { r.error = new Error('There is no database here.'); r.onerror?.(); }); return r; } });
  if (desktop) globalThis.window.__TAURI__ = { core: { invoke: async () => null }, event: { listen: async () => () => {} } };
  set('fetch', async (url) => {
    const path = fileURLToPath(new URL(url));
    const made = /core\/help\.json$/.test(path) ? help() : /core\/features\.json$/.test(path) ? features() : null;
    const ok = !!made || existsSync(path);
    const bytes = () => (made ? Buffer.from(JSON.stringify(made)) : readFileSync(path));
    return { ok, status: ok ? 200 : 404, json: async () => JSON.parse(bytes()), text: async () => bytes().toString(), arrayBuffer: async () => { const b = bytes(); return b.buffer.slice(b.byteOffset, b.byteOffset + b.length); } };
  });
}

/** Start it and wait until every feature is there. `desktop`: with what only the desktop app has. */
export async function startApp({ desktop = true } = {}) {
  const page = installPage();
  page.body.replaceChildren();
  fillFrom(readFileSync(new URL('../index.html', import.meta.url), 'utf8'), page.body);
  installBrowser({ desktop });
  const errors = [];
  const usual = console.error;
  console.error = (...a) => { errors.push(a.map((x) => x?.stack || String(x)).join(' ')); };
  await import('../src/main.js');
  for (let i = 0; i < 400 && !window.electura; i++) await new Promise((r) => setTimeout(r, 10));
  console.error = usual;
  if (!window.electura) throw new Error('The app did not start: ' + errors.join('\n'));
  return { page, errors };
}

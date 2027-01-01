// Serves the web UI for development and proxies the component-data hosts, which do not allow
// cross-origin requests from a browser. The desktop app does this natively and needs no server.
//
//   node scripts/dev-server.mjs [port]

import { createServer } from 'node:http';
import { readFileSync, realpathSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { features } from './features.mjs';
import { help } from './help.mjs';

const root = resolve(fileURLToPath(new URL('../ui', import.meta.url)));

/** The hosts the app may reach, shared with the desktop shell (crates/electura-app/src/net.rs). */
const HOSTS = new Set(JSON.parse(readFileSync(new URL('../hosts.json', import.meta.url), 'utf8')).map((h) => h.host));

/** The URL when the app may fetch it: https, on one of the hosts in hosts.json; else null. */
export function allowed(target) {
  let url;
  try { url = new URL(target); } catch { return null; }
  return url.protocol === 'https:' && !url.port && HOSTS.has(url.hostname) ? url : null;
}

const TYPES = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8', '.json': 'application/json', '.wasm': 'application/wasm', '.svg': 'image/svg+xml',
  '.png': 'image/png', '.ico': 'image/x-icon',
};

async function proxy(target, res) {
  const url = allowed(target);
  if (!url) {
    res.writeHead(403, { 'content-type': 'text/plain' }).end('Host not allowed');
    return;
  }
  try {
    const upstream = await fetch(url, { headers: { accept: 'application/json', 'user-agent': 'Electura' }, redirect: 'error' });
    const body = Buffer.from(await upstream.arrayBuffer());
    res.writeHead(upstream.status, { 'content-type': upstream.headers.get('content-type') || 'application/json', 'cache-control': 'no-store' }).end(body);
  } catch (err) {
    res.writeHead(502, { 'content-type': 'text/plain' }).end(`Upstream request failed: ${err.message}`);
  }
}

/** Headers a request to a service may have; the rest is refused. */
const HEADERS = new Set(['accept', 'content-type', 'authorization', 'x-digikey-client-id', 'x-digikey-locale-site', 'x-digikey-locale-language', 'x-digikey-locale-currency']);

/**
 * Pass on a request with the user's key in it, given as JSON { url, method, headers, body }. The key is
 * in the body and not in this server's address, and nothing here writes it down: not even an error
 * message repeats what was asked. Only a page of this server can send application/json here; a browser
 * asks for permission before it does so for another one, and does not get it.
 */
async function pass(req, res) {
  const refuse = (status, text) => res.writeHead(status, { 'content-type': 'text/plain' }).end(text);
  if (!/^application\/json\b/.test(req.headers['content-type'] || '')) return refuse(415, 'Send JSON');
  let text = '';
  for await (const chunk of req) {
    text += chunk;
    if (text.length > 1e6) return refuse(413, 'Too much');
  }
  let asked;
  try { asked = JSON.parse(text); } catch { return refuse(400, 'Not JSON'); }
  const url = allowed(asked?.url);
  if (!url) return refuse(403, 'Host not allowed');
  const headers = Object.entries(asked.headers || {});
  if (!['GET', 'POST'].includes(asked.method) || headers.some(([name]) => !HEADERS.has(name.toLowerCase()))) return refuse(403, 'Request not allowed');
  try {
    const upstream = await fetch(url, { method: asked.method, headers: { ...Object.fromEntries(headers), 'user-agent': 'Electura' }, body: asked.body ?? undefined, redirect: 'error', signal: AbortSignal.timeout(30000) });
    const body = Buffer.from(await upstream.arrayBuffer());
    const wait = upstream.headers.get('retry-after');
    res.writeHead(upstream.status, { 'content-type': 'application/json', 'cache-control': 'no-store', 'x-passed-on': '1', ...(wait ? { 'retry-after': wait } : {}) }).end(body);
  } catch {
    refuse(502, `${url.hostname} cannot be reached`);
  }
}

export const server = createServer(async (req, res) => {
  const url = new URL(req.url, 'http://localhost');
  if (url.pathname === '/proxy' && req.method === 'POST') return pass(req, res);
  if (url.pathname === '/proxy') return proxy(url.searchParams.get('url') || '', res);
  // The folders and the help pages as they are now, so that a new one shows up on the next reload.
  const made = { '/core/features.json': features, '/core/help.json': help }[url.pathname];
  if (made) return res.writeHead(200, { 'content-type': TYPES['.json'], 'cache-control': 'no-store' }).end(JSON.stringify(made()));
  const rel = normalize(decodeURIComponent(url.pathname)).replace(/^([/\\])+/, '');
  const file = join(root, rel || 'index.html');
  if (!file.startsWith(root)) return res.writeHead(403).end();
  try {
    const data = await readFile(file.endsWith('/') ? join(file, 'index.html') : file);
    res.writeHead(200, { 'content-type': TYPES[extname(file)] || 'application/octet-stream', 'cache-control': 'no-store' }).end(data);
  } catch {
    res.writeHead(404, { 'content-type': 'text/plain' }).end('Not found');
  }
});

if (process.argv[1] && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url))) {
  const port = Number(process.argv[2] || process.env.PORT || 5173);
  server.listen(port, '127.0.0.1', () => console.log(`Electura web UI: http://localhost:${port}`));
}

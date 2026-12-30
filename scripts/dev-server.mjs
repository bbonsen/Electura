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

export const server = createServer(async (req, res) => {
  const url = new URL(req.url, 'http://localhost');
  if (url.pathname === '/proxy') return proxy(url.searchParams.get('url') || '', res);
  // The folders as they are now, so that a new feature shows up on the next reload.
  if (url.pathname === '/core/features.json') {
    return res.writeHead(200, { 'content-type': TYPES['.json'], 'cache-control': 'no-store' }).end(JSON.stringify(features()));
  }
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

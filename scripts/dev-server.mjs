// Serves the web UI for development and proxies the component-data hosts, which do not allow
// cross-origin requests from a browser. The desktop app does this natively and needs no server.
//
//   node scripts/dev-server.mjs [port]

import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(fileURLToPath(new URL('../ui', import.meta.url)));
const port = Number(process.argv[2] || process.env.PORT || 5173);

// Keep in step with ALLOWED_HOSTS in crates/electura-app/src/main.rs.
const ALLOWED_HOSTS = new Set(['easyeda.com', 'jlcsearch.tscircuit.com']);

const TYPES = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8', '.json': 'application/json', '.wasm': 'application/wasm', '.svg': 'image/svg+xml',
  '.png': 'image/png', '.ico': 'image/x-icon',
};

async function proxy(target, res) {
  let url;
  try { url = new URL(target); } catch { url = null; }
  if (!url || url.protocol !== 'https:' || !ALLOWED_HOSTS.has(url.hostname)) {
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

createServer(async (req, res) => {
  const url = new URL(req.url, 'http://localhost');
  if (url.pathname === '/proxy') return proxy(url.searchParams.get('url') || '', res);
  const rel = normalize(decodeURIComponent(url.pathname)).replace(/^([/\\])+/, '');
  const file = join(root, rel || 'index.html');
  if (!file.startsWith(root)) return res.writeHead(403).end();
  try {
    const data = await readFile(file.endsWith('/') ? join(file, 'index.html') : file);
    res.writeHead(200, { 'content-type': TYPES[extname(file)] || 'application/octet-stream', 'cache-control': 'no-store' }).end(data);
  } catch {
    res.writeHead(404, { 'content-type': 'text/plain' }).end('Not found');
  }
}).listen(port, '127.0.0.1', () => console.log(`Electura web UI: http://localhost:${port}`));

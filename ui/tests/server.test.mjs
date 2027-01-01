// The development server: which hosts it passes on to, and the list of features.
import test from 'node:test';
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { existsSync, readdirSync } from 'node:fs';
import { allowed, server } from '../../scripts/dev-server.mjs';
import { features } from '../../scripts/features.mjs';
import { help } from '../../scripts/help.mjs';

test('only https and only the hosts in hosts.json', () => {
  assert.ok(allowed('https://easyeda.com/api/products/C1?version=6'));
  assert.ok(allowed('https://jlcsearch.tscircuit.com/'));
  for (const url of ['http://easyeda.com/', 'https://easyeda.com:8443/', 'https://easyeda.com.example.org/', 'https://example.org/?easyeda.com', 'https://easyeda.com@example.org/', 'file:///etc/passwd', 'easyeda.com', '']) {
    assert.equal(allowed(url), null, url);
  }
});

test('the server serves the interface and nothing outside it, and lists the features', async () => {
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  const at = (path, init) => fetch(`http://127.0.0.1:${server.address().port}${path}`, init);
  try {
    assert.match(await (await at('/')).text(), /<title>Electura/);
    assert.deepEqual(await (await at('/core/features.json')).json(), features());
    assert.deepEqual(await (await at('/core/help.json')).json(), help());
    assert.equal((await at('/%2e%2e/package.json')).status === 200, false);
    assert.equal((await at('/proxy?url=' + encodeURIComponent('https://example.org/'))).status, 403);
    const post = async (body, type = 'application/json') => {
      const res = await at('/proxy', { method: 'POST', headers: { 'content-type': type }, body: JSON.stringify(body) });
      return [res.status, await res.text()];
    };
    const mouser = 'https://api.mouser.com/api/v1/search/keyword?apiKey=made-up';
    assert.deepEqual(await post({ url: 'https://example.org/', method: 'GET' }), [403, 'Host not allowed']);
    assert.deepEqual(await post({ url: mouser, method: 'DELETE' }), [403, 'Request not allowed']);
    assert.deepEqual(await post({ url: mouser, method: 'POST', headers: { cookie: 'x' } }), [403, 'Request not allowed']);
    assert.equal((await post({ url: mouser, method: 'POST' }, 'text/plain'))[0], 415, 'what a page elsewhere could send without asking');
  } finally {
    server.close();
  }
});

test('every feature folder is found, except the ones that start with _', () => {
  const dir = new URL('../src/features/', import.meta.url);
  const folders = readdirSync(dir, { withFileTypes: true }).filter((d) => d.isDirectory() && existsSync(new URL(`${d.name}/index.js`, dir))).map((d) => d.name);
  assert.ok(folders.includes('_sample'));
  assert.deepEqual(features(), folders.filter((n) => !n.startsWith('_')).sort());
});

// The help on the internet (scripts/help-pages.mjs): every page of docs/help as plain HTML, with its own
// address and title, and with the same places as in the app.
import test, { after } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { startApp } from './app.mjs';
import { help } from '../../scripts/help.mjs';
import { BASE, contents, helpPages, siteKey } from '../../scripts/help-pages.mjs';
import { readPage } from '../src/features/help/text.js';
import { search } from '../src/features/help/search.js';

await startApp();
const { nameOf, placesOf } = await import('../src/features/help/places.js');
after(() => setTimeout(() => process.exit(), 50)); // timers of the app keep Node running

const made = help();
const files = helpPages(made, { places: (t) => placesOf(t, siteKey), named: nameOf, iconPath: () => 'M0 0' });
const pages = [...files].filter(([f]) => f.endsWith('.html') && f !== '404.html');
const idsOf = (html) => new Set([...html.matchAll(/\bid="([^"]+)"/g)].map((m) => m[1]));

test('every page of the help is a page of its own, and is in the contents', () => {
  assert.equal(pages.length, Object.keys(made.pages).length);
  const listed = contents(readPage('README', made.pages.README)).flatMap((g) => g.pages);
  assert.deepEqual([...listed, 'README'].sort(), Object.keys(made.pages).sort(), 'README.md lists every page once');
});

test('a page has one heading, a title of its own, a description and an address', () => {
  assert.equal(new Set(pages.map(([, h]) => /<title>(.*?)<\/title>/.exec(h)[1])).size, pages.length);
  for (const [f, h] of pages) {
    assert.equal(h.match(/<h1>/g).length, 1, f);
    assert.match(h, /<meta name="description" content="[^"]{20,160}">/, f);
    assert.ok(h.includes(`<link rel="canonical" href="${BASE}${f === 'index.html' ? '' : f}">`), f);
    assert.ok(!/undefined|\[object/.test(h), f);
  }
});

test('every link leads to a page and a place on it, and nothing is fetched from elsewhere', () => {
  const own = new Set(['site.css', 'site.js', 'help.css', 'favicon.png', 'electura-light.jpg', 'electura-dark.jpg']);
  for (const [f, h] of pages) {
    for (const [, tag, to] of h.matchAll(/<(\w+)\b[^>]*?\s(?:href|src|srcset)="([^"]*)"/g)) {
      if (/^https?:/.test(to)) { assert.ok(tag === 'a' || to.startsWith(BASE), `${f} fetches ${to}`); continue; }
      if (own.has(to)) continue;
      const [file, id] = to.split('#');
      const there = files.get(file || f);
      assert.ok(there, `${f} links to ${to}`);
      if (id) assert.ok(idsOf(there).has(id), `${f} links to ${to}, and there is no such heading`);
    }
  }
});

test('the buttons, menu entries and keys are on the pages as in the app', () => {
  assert.match(files.get('board.html'), /<svg [^>]*><path d="M0 0"\/><\/svg>Route a track <kbd>/);
  assert.match(files.get('import-export.html'), /<span>File ▸ Import ▸ /);
  assert.match(files.get('files.html'), /<kbd>Ctrl\/⌘\+S<\/kbd>/);
  assert.match(files.get('keys.html'), /<h3>Everywhere /);
  assert.deepEqual(['Ctrl+Shift+Z', 'Ctrl+Tab', 'Ctrl', 'R'].map(siteKey), ['Ctrl/⌘+Shift+Z', 'Ctrl+Tab', 'Ctrl', 'R']);
});

test('the search finds a page from the file it loads', () => {
  const index = JSON.parse(files.get('search.json'));
  const [first] = search(index, 'teardrops');
  assert.equal(first.page, 'board.html');
  assert.ok(idsOf(files.get(first.page)).has(first.section));
});

test('the version is that of the app, or after it when the pages are ahead of a release', () => {
  assert.ok(files.get('about.html').includes(`This help is of version ${made.version}.`));
  assert.ok(helpPages(made, { next: true }).get('about.html').includes(`This help is of the version after ${made.version}.`));
});

test('the sitemap lists every page; the page for a wrong address does not want to be found', () => {
  assert.equal(files.get('sitemap.xml').match(/<loc>/g).length, pages.length);
  assert.match(files.get('404.html'), /noindex[\s\S]*<base href="\/Electura\/">/);
});

test('the workflow publishes what the script makes', () => {
  const flow = readFileSync(new URL('../../.github/workflows/pages.yml', import.meta.url), 'utf8');
  assert.match(flow, /node scripts\/help-site\.mjs site/);
});

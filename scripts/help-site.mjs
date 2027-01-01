// Builds the help for the internet: every page of docs/help as a plain HTML page, readable without
// JavaScript, so that search engines find them.
//
//   npm run wasm && node scripts/help-site.mjs [folder] [--next]     (default: target/help-site)
//
// `--next` says on the pages that they are of the version after the last release. The app is started in
// Node to say where each button, menu entry and key is, as the help in the app does; that needs the core.
// The result is plain files: serve the folder anywhere. .github/workflows/pages.yml publishes it.

import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { help } from './help.mjs';
import { helpPages, siteKey } from './help-pages.mjs';
import { startApp } from '../ui/tests/app.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const args = process.argv.slice(2);
const out = resolve(args.find((a) => !a.startsWith('--')) || join(root, 'target', 'help-site'));

console.warn = () => {}; // the app says that Node has no database
await startApp();
const { nameOf, placesOf } = await import('../ui/src/features/help/places.js');
const { icon } = await import('../ui/src/ui.js');
const files = helpPages(help(), {
  places: (topics) => placesOf(topics, siteKey),
  named: nameOf,
  iconPath: (name) => icon(name).children[0].getAttribute('d'),
  next: args.includes('--next'),
});

// The colours of the app, for a light and a dark system.
const style = readFileSync(join(root, 'ui', 'style.css'), 'utf8');
const [dark, light] = [/^:root \{([\s\S]*?)^\}/m, /^\[data-theme="light"\] \{([\s\S]*?)^\}/m].map((re) => {
  const found = re.exec(style);
  if (!found) throw new Error(`ui/style.css no longer has ${re}`);
  return found[1].replace(/^\s*--sch-.*\n/gm, '').trimEnd();
});
files.set('site.css', `:root {${dark}\n}\n@media (prefers-color-scheme: light) { :root {${light}\n} }\n${readFileSync(join(root, 'docs', 'site', 'site.css'), 'utf8')}`);

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
for (const [name, text] of files) writeFileSync(join(out, name), text);
for (const [from, to] of [
  ['docs/site/site.js', 'site.js'], ['docs/site/electura-light.jpg', 'electura-light.jpg'], ['docs/site/electura-dark.jpg', 'electura-dark.jpg'],
  ['ui/src/features/help/help.css', 'help.css'], ['ui/src/features/help/search.js', 'search.js'], ['ui/src/features/help/text.js', 'text.js'],
  ['crates/electura-app/icons/64x64.png', 'favicon.png'],
]) copyFileSync(join(root, from), join(out, to));
writeFileSync(join(out, '.nojekyll'), ''); // GitHub Pages: serve the files as they are
console.log(`${[...files.keys()].filter((f) => f.endsWith('.html')).length} pages in ${out}`);
process.exit(); // timers of the app keep Node running

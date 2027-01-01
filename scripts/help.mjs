// The help pages for the interface: every text in docs/help in one file, ui/core/help.json, with the
// version of the app. A web page cannot list a folder, and the desktop app ships only what is in ui/.
// The development server answers with the pages as they are now.

import { readdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const dir = new URL('../docs/help/', import.meta.url);

/** { version, pages: { 'schematic': text } } */
export function help() {
  const files = readdirSync(dir).filter((f) => f.endsWith('.md')).sort();
  return {
    version: JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8')).version,
    pages: Object.fromEntries(files.map((f) => [f.slice(0, -3), readFileSync(new URL(f, dir), 'utf8').replaceAll('\r\n', '\n')])),
  };
}

if (process.argv[1] && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url))) {
  const made = help();
  writeFileSync(new URL('../ui/core/help.json', import.meta.url), JSON.stringify(made) + '\n');
  console.log(`ui/core/help.json: ${Object.keys(made.pages).length} pages`);
}

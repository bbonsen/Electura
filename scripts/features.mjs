// The features of the interface: every folder in ui/src/features with an index.js, except those
// whose name starts with '_'. A web page cannot list a folder, so the names are written to
// ui/core/features.json; the development server answers with the current ones.

import { existsSync, readdirSync, realpathSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const dir = new URL('../ui/src/features/', import.meta.url);

export function features() {
  return readdirSync(dir, { withFileTypes: true })
    .filter((d) => d.isDirectory() && /^[a-z]\w*$/i.test(d.name) && existsSync(new URL(`${d.name}/index.js`, dir)))
    .map((d) => d.name)
    .sort();
}

if (process.argv[1] && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url))) {
  writeFileSync(new URL('../ui/core/features.json', import.meta.url), JSON.stringify(features()) + '\n');
  console.log(`ui/core/features.json: ${features().join(', ') || 'no features'}`);
}

// What goes into an installer, put together in target/ship:
//   ui/                       the interface without its tests
//   THIRD-PARTY-NOTICES.txt   the licences of everything that is built in
// Run scripts/build-wasm.sh first. tauri.release.conf.json points to the result.

import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const ship = join(root, 'target', 'ship');

// ---- the interface -------------------------------------------------------------------------------

for (const made of ['electura.wasm', 'features.json', 'help.json']) {
  if (!existsSync(join(root, 'ui', 'core', made))) throw new Error(`ui/core/${made} is missing: run npm run wasm first.`);
}
const ui = join(root, 'ui');
rmSync(join(ship, 'ui'), { recursive: true, force: true });
mkdirSync(ship, { recursive: true });
cpSync(ui, join(ship, 'ui'), { recursive: true, filter: (from) => relative(ui, from).split(sep)[0] !== 'tests' && !from.endsWith('.DS_Store') });

// ---- the licences --------------------------------------------------------------------------------

const PROGRAMS = ['electura-app', 'electura-cli', 'electura-mcp', 'electura-wasm'];

const host = execFileSync('rustc', ['-vV'], { encoding: 'utf8' }).match(/^host: (.*)$/m)[1];
const targets = [host, 'wasm32-unknown-unknown', ...(host.endsWith('apple-darwin') ? ['x86_64-apple-darwin', 'aarch64-apple-darwin'] : [])];
const meta = JSON.parse(execFileSync('cargo', ['metadata', '--locked', '--format-version', '1', ...[...new Set(targets)].flatMap((t) => ['--filter-platform', t])], { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28 }));
const packages = new Map(meta.packages.map((p) => [p.id, p]));
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));

// Everything the programs are made of; not what only tests or build scripts use.
const used = new Set(meta.packages.filter((p) => PROGRAMS.includes(p.name)).map((p) => p.id));
for (const id of used) {
  for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) used.add(d.pkg);
}
const others = [...used].map((id) => packages.get(id)).filter((p) => p.source).sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));

const texts = new Map(); // text -> the packages it came with
const without = [];
for (const p of others) {
  if (!p.license && !p.license_file) throw new Error(`${p.name} ${p.version} names no licence.`);
  const dir = dirname(p.manifest_path);
  const files = readdirSync(dir, { withFileTypes: true }).filter((f) => f.isFile() && /^(licen[cs]e|copying|notice|copyright|unlicense)/i.test(f.name)).map((f) => f.name);
  if (!files.length) without.push(p);
  for (const f of files) {
    const text = readFileSync(join(dir, f), 'utf8').replace(/\r\n/g, '\n').trim();
    texts.set(text, [...(texts.get(text) || []), `${p.name} ${p.version}`]);
  }
}
const pdfjs = readFileSync(join(ui, 'src/features/datasheet/pdfjs/LICENSE'), 'utf8').trim();
texts.set(pdfjs, [...(texts.get(pdfjs) || []), 'pdf.js']);

const line = '='.repeat(100);
writeFileSync(join(ship, 'THIRD-PARTY-NOTICES.txt'), [
  'Electura is licensed under MIT or Apache-2.0, at your option.',
  'It contains the following software of others, unchanged. The source of each is at the address given and at https://crates.io.',
  '',
  'pdf.js (Apache-2.0) https://github.com/mozilla/pdf.js',
  'The Rust standard library (MIT OR Apache-2.0) https://github.com/rust-lang/rust',
  ...others.map((p) => `${p.name} ${p.version} (${p.license || 'see its text below'}) ${p.repository || `https://crates.io/crates/${p.name}`}`),
  '',
  ...(without.length ? [`These come without a text of their own; the licence named above applies: ${without.map((p) => `${p.name} ${p.version}`).join(', ')}.`, ''] : []),
  ...[...texts].flatMap(([text, from]) => [line, [...new Set(from)].join(', '), line, '', text, '']),
].join('\n'));
console.log(`target/ship: the interface, and the licences of ${others.length + 2} components (${without.length} without a text of their own)`);

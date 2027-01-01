// How long the search over all of KiCad's libraries takes, with the real core. Needs an installed KiCad
// and `npm run wasm`; reads its folder and changes nothing.
//
//   node scripts/measure-libraries.mjs [folder with symbols and footprints]

import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';

const share = process.argv[2] || '/Applications/KiCad/KiCad.app/Contents/SharedSupport';
globalThis.window = { addEventListener() {} };
console.warn = () => {};
const { initCore } = await import('../ui/src/core.js');
await initCore(readFileSync(new URL('../ui/core/electura.wasm', import.meta.url)));
const lib = await import('../ui/src/library.js');
const kicad = await import('../ui/src/kicad/index.js');

const time = async (what, fn) => { const t = performance.now(); const r = await fn(); console.log(`${what}: ${(performance.now() - t).toFixed(1)} ms`); return r; };
await time('start, without KiCad', () => lib.initLibrary());

const files = [];
for (const part of ['symbols', 'footprints']) {
  for (const path of readdirSync(join(share, part), { recursive: true }).map((p) => join(share, part, p))) {
    if (/\.kicad_(sym|mod)$/.test(path)) files.push({ name: path.split('/').pop(), webkitRelativePath: `share/${relative(share, path)}`, size: statSync(path).size, text: async () => readFileSync(path, 'utf8'), slice: (a, b) => new Blob([readFileSync(path).subarray(a, b)]) });
  }
}
await time(`reading the folder, ${files.length} files`, () => kicad.useFolder(files));
const c = kicad.contents();
console.log(`${c.entries.length} symbols, ${c.footprints.length} footprints`);

const queries = ['', 'a', '1', 'resistor', 'lm358', 'opamp dual', 'stm32f4', 'usb c receptacle', 'mosfet n channel 60v', 'nothing like this', 'e t a i n'];
let worst = 0;
for (const q of queries) {
  const times = Array.from({ length: 20 }, () => { const t = performance.now(); lib.search(q); return performance.now() - t; });
  worst = Math.max(worst, ...times);
  console.log(`search "${q}": ${lib.search(q, null, 1e6).length} found, median ${times.sort((x, y) => x - y)[10].toFixed(1)} ms, worst ${times[19].toFixed(1)} ms`);
}
console.log(`the slowest search took ${worst.toFixed(1)} ms`);
for (const id of ['kicad:Device:R', 'kicad:Amplifier_Operational:LM358', 'kicad:MCU_ST_STM32F4:STM32F407VGTx']) await time(`reading ${id}`, () => lib.fetchSymbol(id));
await time('reading a footprint', () => lib.fetchFootprint('Package_QFP:LQFP-100_14x14mm_P0.5mm'));

// KiCad's libraries in the desktop app: found, used where they are, or downloaded after the terms.
import test from 'node:test';
import assert from 'node:assert/strict';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';
import { texts } from './kicad-fixture.mjs';

const asked = [], heard = {};
const none = { found: [{ path: '/Apps/KiCad', version: '9.9' }], used: null, release: '9.9.0', source: 'https://gitlab.com/kicad/libraries' };
let desk = none, hold = null;
const used = (kind, more) => ({ ...none, used: { path: '/Apps/KiCad', kind, version: '9.9', symbols: true, footprints: true, models: true, modelsOnline: false, ...more } });
const answers = {
  libraries_state: () => desk,
  libraries_use: ({ path }) => { if (path) desk = used('installed'); return desk; },
  libraries_forget: () => (desk = none),
  libraries_index: () => new TextEncoder().encode(JSON.stringify({
    symbols: { Zeta: call('index.kicadSymbols', { text: texts['share/symbols/Zeta.kicad_sym'] }) },
    footprints: { Odd: call('index.kicadFootprints', { files: { Odd_2Pad: texts['share/footprints/Odd.pretty/Odd_2Pad.kicad_mod'] } }) },
  })).buffer,
  libraries_symbol: ({ library, name }) => call('index.excerpt', { text: texts[`share/symbols/${library}.kicad_sym`], name }),
  libraries_footprint: ({ library, name }) => texts[`share/footprints/${library}.pretty/${name}.kicad_mod`] ?? null,
  libraries_model: ({ file }) => `ISO ${file}`,
  libraries_download: ({ models }) => new Promise((resolve, reject) => { hold = { end: () => resolve(desk = used('downloaded', { models: false, modelsOnline: models })), stop: () => reject(new Error('The symbols did not arrive: Stopped.')) }; }),
  libraries_stop: () => hold.stop(),
  confirm: () => true,
  set_menus() {},
};
globalThis.window = {
  addEventListener() {}, devicePixelRatio: 1,
  __TAURI__: { core: { invoke: async (command, args) => { asked.push(command); return answers[command](args); } }, event: { listen: (type, fn) => { heard[type] = fn; } } },
};
installPage();

const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
if (!skip) await loadCore();
const lib = await import('../src/library.js');
const kicad = await import('../src/kicad/index.js');
await import('../src/features/libraries/index.js');
await shell.stylesLoaded();
shell.start();
if (!skip) await lib.initLibrary();

const dialog = document.getElementById('kicad-libraries');
const until = async (ready) => { for (let i = 0; i < 300 && !ready(); i++) await new Promise((r) => setTimeout(r, 5)); assert.ok(ready(), `it never came: ${dialog.textContent}`); };
const button = (text) => dialog.querySelectorAll('button').find((b) => b.textContent.startsWith(text));
const open = async () => { shell.openDialog('kicad-libraries'); await until(() => !/Looking for/.test(dialog.textContent)); };

test('nothing is asked of KiCad when the app starts', { skip }, () => assert.deepEqual(asked.filter((c) => c.startsWith('libraries')), []));

test('an installed KiCad is offered and used with one click', { skip }, async () => {
  const own = lib.libraryCount();
  await open();
  assert.match(dialog.textContent, /KiCad 9\.9 is on this computer/);
  button('Use its libraries').click();
  await until(() => /3 symbols in 1 libraries, 1 footprints in 1/.test(dialog.textContent));
  assert.equal(lib.libraryCount(), own + 3);
  const symbol = await lib.fetchSymbol('kicad:Zeta:ZX9001');
  assert.equal(symbol.props.footprint, 'Odd:Odd_2Pad');
  assert.equal((await lib.fetchFootprint(symbol.props.footprint)).pads.length, 2);
  assert.equal(await kicad.modelText('Odd.3dshapes/A.step'), 'ISO Odd.3dshapes/A.step');
  await assert.rejects(lib.fetchSymbol('kicad:Zeta:None'), /not in the library/);
  const reads = asked.length;
  await lib.fetchSymbol('kicad:Zeta:ZX9001');
  assert.equal(asked.length, reads, 'the second time it is at hand');
  button('Stop using them').click();
  await until(() => /is on this computer/.test(dialog.textContent));
  assert.equal(lib.libraryCount(), own);
});

test('libraries that were chosen while others were being read are not replaced by those', { skip }, async () => {
  const index = answers.libraries_index, use = answers.libraries_use, state = desk;
  let old = null;
  desk = used('installed');
  answers.libraries_index = () => new Promise((resolve) => { old = () => resolve(new TextEncoder().encode('{"symbols":{"Old":[["X","","","",1,1,0,""]]},"footprints":{}}').buffer); });
  const first = kicad.load();
  await until(() => old);
  answers.libraries_index = index;
  answers.libraries_use = () => (desk = used('chosen', { path: '/Other' }));
  await kicad.use('/Other');
  old();
  await first;
  assert.deepEqual(kicad.contents().libraries.map((l) => l.name), ['Zeta']);
  answers.libraries_use = use;
  await kicad.forget();
  assert.equal(kicad.contents().libraries.length, 0);
  desk = state;
});

test('a download begins only after the terms, can be stopped, and says how far it is', { skip }, async () => {
  await open();
  button('Download them').click();
  assert.ok(!asked.includes('libraries_download'));
  assert.match(dialog.textContent, /gitlab\.com\/kicad\/libraries/);
  assert.match(dialog.textContent, /Attribution-ShareAlike 4\.0/);
  button('Accept and download').click();
  assert.ok(asked.includes('libraries_download'));
  heard.libraries({ payload: { what: 'symbols', done: 12_340_000, all: 0 } });
  assert.match(dialog.textContent, /Downloading the symbols: 12\.3 MB/);
  button('Stop').click();
  await until(() => button('Accept and download'));
  dialog.querySelector('input').dispatch('change', { target: { checked: false } });
  button('Accept and download').click();
  hold.end();
  await until(() => /downloaded from KiCad/.test(dialog.textContent));
  assert.equal(kicad.inUse().modelsOnline, false);
});

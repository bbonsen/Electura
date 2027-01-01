// Two computers with the desktop app use the same library: each sees a change after a refresh, and has
// the last copy when the library cannot be reached.
import test from 'node:test';
import assert from 'node:assert/strict';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';
import { readFileSync } from 'node:fs';
import { basename } from 'node:path';
import { fromInput, readFiles } from '../src/features/teamlib/files.js';
import { databaseIn, inputOf, filesOf, sharedFolder, TABLE } from './team-fixture.mjs';

installPage();
globalThis.window.__TAURI__ = { core: { invoke: async () => null }, event: { listen() {} } };
if (!skip) await loadCore();
await import('../src/library.js');

/** A computer with the desktop app: what its shell remembers, and the database of its window. */
function computer(pick) {
  const data = new Map(), shell = { kept: null, next: null };
  let starts = 0;
  const answers = {
    team_choose: () => { const dir = pick(); return dir && (shell.next = { kind: 'folder', place: dir }); },
    team_files: ({ new: n }) => filesOf((n ? shell.next : shell.kept).place),
    team_keep: () => { shell.kept = shell.next; },
    team_forget: () => { shell.kept = null; },
  };
  return {
    shell,
    /** Start the app: a fresh window over what was kept. */
    async start() {
      globalThis.indexedDB = databaseIn(data);
      globalThis.window.__TAURI__ = { core: { invoke: async (c, a) => answers[c](a) }, event: { listen() {} } };
      const model = await import(`../src/features/teamlib/model.js?${Math.random()}-${starts++}`);
      await model.start();
      return model;
    },
  };
}
const use = async (m, kind = 'folder', address = '') => { const where = await m.locate(kind, address); return where ? m.use(where) : undefined; };
const values = (m) => Object.fromEntries(m.allParts().map((p) => [p.number, p.value]));

test('two computers see a change after a refresh, and keep the last copy without a connection', { skip }, async (t) => {
  const shared = sharedFolder();
  t.after(shared.remove);
  const [a, b] = [computer(() => shared.dir), computer(() => shared.dir)];
  const one = await a.start();
  assert.equal(one.inUse(), null);
  assert.equal((await use(one)).changes, null, 'the first time there is nothing to compare with');
  const two = await b.start();
  await use(two);
  assert.deepEqual(values(one), values(two));
  assert.equal(one.inUse().name, 'Example Works');

  shared.write('parts.csv', TABLE.replace('0603_1608Metric,10k', '0603_1608Metric,12k').replace(/EX-3.*\n/, '') + 'EX-5,New one,builtin:C,,1u,,,,,\n');
  assert.equal(values(two)['EX-1'], '10k', 'not before the refresh');
  assert.deepEqual((await one.refresh()).changes, { added: ['EX-5'], removed: ['EX-3'], changed: ['EX-1'] });
  assert.deepEqual((await two.refresh()).changes.changed, ['EX-1']);
  assert.equal(values(two)['EX-1'], '12k');
  // A drawing counts as a change of the parts that use it.
  shared.write('footprints/Odd.pretty/Odd_2Pad.kicad_mod', filesOf(shared.dir).texts[`${basename(shared.dir)}/footprints/Odd.pretty/Odd_2Pad.kicad_mod`].replace('(size 1 1.5)', '(size 1 1.6)'));
  assert.deepEqual((await two.refresh()).changes, { added: [], removed: [], changed: ['EX-2'] });

  // The server is gone: a refresh says so, and after a restart the last copy is there, drawings and all.
  shared.remove();
  await assert.rejects(two.refresh(), /cannot be reached/);
  assert.match(two.problem(), /cannot be reached/);
  assert.equal(values(two)['EX-5'], '1u');
  const later = await b.start();
  assert.deepEqual(values(later), values(two));
  const needed = await later.needed({ sheets: [], symbols: {} }, ['ex-2']);
  assert.equal(needed.symbols['Zeta:ZX9000'].id, 'team:Zeta:ZX9000');
  assert.equal(needed.footprints['Odd:Odd_2Pad'].pads.length, 2);
  await later.forget();
  assert.deepEqual([b.shell.kept, (await b.start()).inUse()], [null, null]);
  assert.equal((await a.start()).inUse().name, 'Example Works', 'the other computer keeps it');
});

test('a folder that is no library does not take the place of the one in use', { skip }, async (t) => {
  const good = sharedFolder(), bad = sharedFolder('a,b\n1,2\n');
  t.after(() => { good.remove(); bad.remove(); });
  let pick = good.dir;
  const c = computer(() => pick), m = await c.start();
  await use(m);
  pick = bad.dir;
  await assert.rejects(use(m), /no column for the part number/);
  assert.equal(c.shell.kept.place, good.dir);
  assert.equal(m.allParts().length, 4);
  pick = null;
  assert.equal(await use(m), undefined);
});

test('a database in the folder is read, and text as older programs write it', { skip }, async (t) => {
  const shared = sharedFolder('Number,Value\n'), made = (name) => readFileSync(new URL(`../../crates/electura-parts/tests/team/${name}`, import.meta.url));
  t.after(shared.remove);
  shared.write('open.sqlite', made('open.sqlite'));
  shared.write('open.sqlite-wal', made('open.sqlite-wal'));
  const read = readFiles(await fromInput(inputOf(shared.dir)));
  assert.deepEqual(read.library.parts.map((p) => [p.number, p.value]), [['A', 'new'], ['B', 'later']]);
  assert.deepEqual(Object.keys(read.drawings.footprints), ['Odd:Odd_2Pad']);
  const old = Object.assign(new File([Buffer.from('Number;Value\n1;4,7 \xb5F\n', 'latin1')], 'parts.csv'), { webkitRelativePath: 'x/parts.csv' });
  assert.equal(readFiles(await fromInput([old])).library.parts[0].value, '4,7 µF');
});

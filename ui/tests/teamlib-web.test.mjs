// A library in the format of KiCad's web service, read from a stand-in on this computer as a browser does.
import test from 'node:test';
import assert from 'node:assert/strict';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';
import { databaseIn } from './team-fixture.mjs';
import { serve, stock } from './team-service.mjs';

installPage();
let agrees = true, asked = [];
globalThis.window.confirm = (text) => { asked.push(text); return agrees; };
globalThis.indexedDB = databaseIn(new Map());
if (!skip) await loadCore();
const model = await import('../src/features/teamlib/model.js');
const web = await import('../src/features/teamlib/web.js');

test('a library is read from the service, refreshed, and kept without a connection', { skip }, async (t) => {
  const s = await serve(stock());
  t.after(s.close);
  agrees = false;
  assert.equal(await model.locate('web', s.address), null);
  assert.deepEqual([asked.length, s.seen.length], [1, 0], 'nothing is sent before the user agrees');
  agrees = true;
  const where = await model.locate('web', s.address);
  assert.equal(where.place, `${s.address}/v1`);
  const steps = [];
  await model.use(where, { progress: (done, all) => steps.push([done, all]) });
  assert.deepEqual(steps.at(-1), [7, 7]);
  assert.deepEqual(model.allParts().map((p) => [p.number, p.name, p.category, p.approved]), [['EX-1', 'Resistor 10k', 'Resistors', true], ['EX-3', 'Resistor 1k', 'Resistors', false], ['a b', 'Capacitor 1u', 'Chips', true]]);
  assert.equal(model.partByNumber('ex-1').props.Tolerance, '1 %');

  s.data.parts[101][1].fields.value.value = '12k';
  delete s.data.parts['a b'];
  assert.deepEqual((await model.refresh()).changes, { added: [], removed: ['a b'], changed: ['EX-1'] });

  // A list that cannot be had must not make its parts look withdrawn.
  s.options.broken = ['parts/category/1'];
  await assert.rejects(model.refresh(), /answered with 500/);
  assert.equal(model.allParts().length, 2);
  // One part that cannot be read is named.
  s.options.broken = ['parts/102'];
  await model.refresh();
  assert.match(model.inUse().notes[0], /part at parts\/102.json is left out/);
  await s.close();
  await assert.rejects(model.refresh(), /cannot be reached/);
  assert.match(model.problem(), /cannot be reached/);
  assert.equal(model.partByNumber('EX-1').value, '12k');
  await model.forget();
});

test('a token is sent to its service only, and wrong ones are told apart from no connection', { skip }, async (t) => {
  const s = await serve(stock(), { token: 'made-up-token' }), other = await serve(stock(), { token: 'made-up-token' });
  t.after(() => Promise.all([s.close(), other.close()]));
  const where = await model.locate('web', s.address);
  await assert.rejects(model.use(where), (err) => model.wantsToken(err) && /wants a token/.test(err.message));
  await assert.rejects(model.setToken(where, 'two words'), /not a token/);
  await model.setToken(where, ' made-up-token ');
  await model.use(where);
  assert.equal(model.allParts().length, 3);
  await assert.rejects(model.use(await model.locate('web', other.address)), model.wantsToken);
  assert.equal(model.inUse().place, where.place);
  await model.forget();
  await assert.rejects(model.use(where), model.wantsToken, 'the token went with the library');
});

test('reading can be stopped, and a service that asks to wait is waited for', { skip }, async (t) => {
  const s = await serve(stock(), { slow: 20 });
  t.after(s.close);
  const stop = new AbortController(), place = `${s.address}/v1`;
  const reading = web.readService(place, { signal: stop.signal, progress: (done) => { if (done === 2) stop.abort(); } });
  await assert.rejects(reading, { kind: 'stopped' });
  const asked = s.seen.length;
  await new Promise((r) => setTimeout(r, 60));
  assert.equal(s.seen.length, asked, 'nothing more is asked');
  Object.assign(s.options, { broken: ['categories'], status: 429 });
  setTimeout(() => { s.options.broken = null; }, 300);
  assert.equal((await web.readService(place)).library.parts.length, 3);
});

test('an address where others could read along is not taken', { skip }, async () => {
  await assert.rejects(model.locate('web', 'http://parts.example.com/v1'), /has to begin with https/);
  await assert.rejects(model.locate('web', 'parts'), /Give the address/);
});

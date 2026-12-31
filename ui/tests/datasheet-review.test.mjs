// The dialog for a part from a datasheet: what it shows, what it says before anything is sent, and that
// it goes on only after the user has looked at every doubtful value.

import test, { after } from 'node:test';
import assert from 'node:assert/strict';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';
import { startStandIn } from './model-stand-in.mjs';
import { drawing, makePdf, page, table } from './pdf-maker.mjs';

installPage();
window.requestAnimationFrame = () => 0;
const kept = new Map();
globalThis.localStorage = { getItem: (k) => kept.get(k) ?? null, setItem: (k, v) => kept.set(k, String(v)), removeItem: (k) => kept.delete(k) };
const { warn, log, error } = console;
// pdf.js cannot draw here, and says so.
console.warn = console.log = console.error = () => {};
after(() => Object.assign(console, { warn, log, error }));

const shell = await import('../src/shell.js');
const { blankProject, setProject } = await import('../src/store.js');
const services = await import('../src/features/assistant/services.js');
const transport = await import('../src/features/assistant/transport.js');
if (!skip) await loadCore();
const { openFile, parsePages, setFor } = await import('../src/features/datasheet/index.js');
await shell.stylesLoaded();
shell.start();
setProject(blankProject('Test'));
const standIn = await startStandIn();
after(() => standIn.close());

const el = () => document.getElementById('datasheet');
const button = (text) => el().querySelectorAll('button').find((b) => b.textContent.startsWith(text));
const stopped = () => button('Continue').getAttribute('disabled') !== null;
const row = (key) => el().querySelector(`[data-row="${key}"]`);
const wait = async (done) => { for (let i = 0; i < 200 && !done(); i++) await new Promise((r) => setTimeout(r, 10)); assert.ok(done(), 'in time'); };

const NAMES = ['VIN', 'EN', 'SS', 'GND', 'FB', 'PG', 'BOOT', 'SW'];
const file = () => {
  const rows = NAMES.map((n, i) => [String(i + 1), i === 2 ? '' : n, ['P', 'I', 'I', '-', 'I', 'O', 'O', 'O'][i], `Pin for ${n}`]);
  const bytes = makePdf([
    page({ text: [[50, 80, 'EX100', 22], [50, 110, 'Small converter for examples', 14], [50, 140, 'This part does not exist. It is here to be read by a test and by nobody else.']] }),
    page({ text: [[50, 60, 'Pin configuration', 12], [160, 235, '8-pin SOIC package (top view)']] }, drawing(200, 100, NAMES), table(50, 300, [0, 40, 110, 150, 400], [['NO.', 'NAME', 'I/O', 'DESCRIPTION'], ...rows])),
    page({ text: [[50, 60, 'EX100 pins in short', 12], ...NAMES.map((n, i) => [50, 100 + i * 20, `${i + 1} ${n} ${['Power', 'Input', 'Input', 'Ground', 'Input', 'Output', 'Output', 'Output'][i]}`]), [50, 300, 'Pitch 1.27']] }),
  ]);
  return { name: 'ex100.pdf', arrayBuffer: async () => bytes.buffer.slice(0) };
};

test('pages are given as numbers and ranges', () => {
  assert.deepEqual(parsePages('3, 28-30 3', 41), [3, 28, 29, 30]);
  assert.throws(() => parsePages('0', 41), /no page 0/);
  assert.throws(() => parsePages('42', 41), /has 41/);
  assert.throws(() => parsePages('all', 41), /not a page/);
  assert.throws(() => parsePages('', 41), /Choose the pages/);
  assert.throws(() => parsePages('1-40', 41), /at most 12/);
  assert.throws(() => parsePages('1-9, 11-19', 41), /at most 12/);
});

test('pins go with a package by name, else by number, also when the middle pad counts as a pin', () => {
  const set = (n, last = 'X', packs = []) => ({ packs, pins: Array.from({ length: n }, (_, i) => ({ number: String(i + 1), name: i === n - 1 ? last : `P${i}` })) });
  const qfn = set(57, 'GND'), other = set(57), named = set(8, 'X', [{ name: 'SOIC-8', family: 'SOIC' }]);
  assert.equal(setFor({ name: 'QFN-56', family: 'QFN', pins: 56 }, [other, qfn, named]), qfn);
  assert.equal(setFor({ name: 'QFN-56', family: 'QFN', pins: 56 }, [other]), null);
  assert.equal(setFor({ name: 'SOIC-8', family: 'SOIC', pins: 8 }, [set(8), named]), named);
});

test('the review, from opening the file to the last doubt', { skip }, async () => {
  assert.ok(shell.menuItems('file').some((x) => x.label === 'Part from a datasheet (PDF)…'));
  shell.openDialog('datasheet');
  await openFile(file());
  assert.equal(row('name').querySelector('input').value, 'EX100');
  const pins = el().querySelector('.pins').querySelectorAll('input').map((i) => i.value);
  assert.deepEqual(pins.filter((_, i) => i % 2), NAMES);
  // One name is missing in the table and comes from the drawing: it is marked and holds things up.
  const lines = () => el().querySelectorAll('.doubt-line').map((d) => d.textContent);
  assert.ok(lines().some((t) => t.includes('No name in the table on page 2')));
  assert.ok(stopped());
  for (let i = 0; i < 20 && button('Looks right'); i++) button('Looks right').click();
  assert.ok(!lines().some((t) => t.includes('No name')));
  assert.equal(standIn.requests.length, 0, 'nothing was sent anywhere');
});

test('before a request the dialog says which pages go to which service, and nothing goes before that', { skip }, async () => {
  assert.ok(button('Choose a service'), 'no service was chosen yet');
  assert.ok(!button('Send'));
  const url = `${standIn.url}/local/v1`;
  services.agree(url);
  services.useService({ preset: 'other', name: 'Stand-in', url, adapter: 'chat', model: 'stand-in:7b' });
  await transport.setKey(url, 'test-key');
  await openFile(file());
  const pages = row('pages').querySelector('input');
  pages.value = '3';
  pages.dispatch('change', { target: pages });
  const tick = el().querySelector('.tick').querySelector('input');
  tick.checked = false;
  tick.dispatch('change', { target: tick });
  assert.match(el().querySelector('.goes').textContent, /^Page 2 of/);
  button('Send 1 page').click();
  assert.equal(standIn.requests.length, 0, 'a change that was not shown yet is shown first');
  await wait(() => /^Page 3 of/.test(el().querySelector('.goes').textContent));
  const says = el().querySelector('.goes').textContent;
  assert.match(says, /^Page 3 of ex100\.pdf, as text, and the names of part and package go to http:\/\/127\.0\.0\.1:\d+, a program on this computer, model stand-in:7b\. Nothing of your project goes with them\.$/);
  assert.equal(standIn.requests.length, 0);
  button('Send 1 page').click();
  await wait(() => /Read by stand-in:7b/.test(el().textContent));
  assert.equal(standIn.requests.length, 1);
  const sent = JSON.stringify(standIn.requests[0].body);
  assert.ok(sent.includes('EX100 pins in short') && !sent.includes('Pin configuration') && !sent.includes('Small converter'));
  assert.match(el().textContent, /Note of the model: I had the text only\./);
  // Text and model agree on the name that was in doubt.
  assert.ok(!el().querySelectorAll('.doubt-line').some((d) => d.textContent.includes('No name in the table')));
});

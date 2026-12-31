// Suppliers in the picker, their keys, and what the parts cost: the real core, stand-ins for the services.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';
import { reply } from './parts-stand-in.mjs';

installPage();
globalThis.getComputedStyle = () => ({ getPropertyValue: () => '#888' });
const kept = new Map();
globalThis.localStorage = { getItem: (k) => kept.get(k) ?? null, setItem: (k, v) => kept.set(k, String(v)), removeItem: (k) => kept.delete(k) };
/** What left the page, and services that wait for `gate`. */
const sent = [];
let gate = null;
globalThis.fetch = async (at, init = {}) => {
  if (at.startsWith('/proxy?url=')) return new Response('no symbols here', { status: 404 }); // EasyEDA
  if (at.startsWith('https://easyeda.com/')) return new Response('', { status: 404 });
  assert.equal(at, '/proxy', 'nothing goes anywhere but through the server');
  const asked = JSON.parse(init.body);
  sent.push(asked);
  if (gate && asked.url.includes(gate.host)) await gate.open;
  const r = await reply(asked);
  return new Response(r.body, { status: r.status, headers: { 'x-passed-on': '1', ...r.headers } });
};
let saved = null;
URL.createObjectURL = (blob) => { saved = blob; return 'blob:x'; };
URL.revokeObjectURL = () => {};

const shell = await import('../src/shell.js');
const { state, setProject, undo, blankProject } = await import('../src/store.js');
const { call } = await import('../src/core.js');
if (!skip) await loadCore();
const lib = await import('../src/library.js');
if (!skip) await lib.initLibrary();
const suppliers = await import('../src/suppliers.js');
const { initPicker, openPicker } = await import('../src/panels/picker.js');
let placed = null;
initPicker((symbol, more) => { placed = { symbol, ...more }; }, () => {});
await import('../src/features/parts/index.js');
await shell.stylesLoaded();
shell.start();

const $ = (id) => document.getElementById(id);
const picker = $('picker');
const cost = $('cost');
const wait = (ms = 15) => new Promise((r) => setTimeout(r, ms));
const button = (el, text) => el.querySelectorAll('button').find((b) => b.textContent.startsWith(text));
const choose = async (el, label, value) => {
  const s = el.querySelectorAll('select').find((x) => x.getAttribute('aria-label') === label);
  assert.ok(s.children.some((o) => o.value === value), `${label} offers ${value}: ${s.children.map((o) => o.value)}`);
  s.value = value;
  s.dispatch('change');
  await wait();
};
async function look(words) {
  const input = picker.querySelector('input');
  input.value = words;
  input.dispatch('input');
  input.dispatch('keydown', { key: 'Enter' });
  await wait();
}
const keys = async () => {
  await suppliers.setKey('mouser', { secret: 'test-key' });
  await suppliers.setKey('digikey', { id: 'test-id', secret: 'test-secret' });
};

/** The example with part numbers on U1 and the two resistors R3 and R4. */
function design() {
  const p = JSON.parse(readFileSync(new URL('../examples/configurations.electura', import.meta.url)));
  for (const part of p.sheets.flatMap((s) => s.parts)) {
    if (part.value === 'NE555') part.props.mpn = 'NE555P-X';
    if (part.value === '330') part.props.mpn = 'XR0603-330R';
  }
  setProject(p);
  state.analysis = { netlist: call('erc', { project: state.project }).netlist, issues: [] };
  shell.menuItems('tools').find((x) => x.label === 'Cost of the parts…').action();
}

test('one search, results by source; a source without a key says how to get one', { skip }, async () => {
  setProject(blankProject());
  openPicker('parts');
  assert.equal(sent.length, 0, 'nothing is asked before the user asks');
  await look('10k 0603');
  assert.match(picker.textContent, /LCSC1 found/);
  assert.match(picker.textContent, /Mouser wants a key of your own/);
  assert.equal(sent.length, 1, 'only LCSC is asked');
  await wait();
  assert.doesNotMatch(picker.textContent, /null|undefined|NaN/);
  button(picker, 'How to get one').click();
  await wait();
  const dialog = $('supplier-key');
  assert.match(dialog.textContent, /Mouser sends the key by e-mail/);
  assert.match(dialog.textContent, /There is no key for Mouser yet/);
  dialog.querySelector('#supplier-secret').value = ' test-key ';
  button(dialog, 'Save the key').click();
  await wait();
  assert.match(picker.textContent, /Mouser1 found/, 'the search goes on with the key');
  assert.ok(![...kept.values()].some((v) => v.includes('test-key')), 'and the key is in no storage');
});

test('a source that is slow, fails or has had enough holds up no other', { skip }, async () => {
  await keys();
  openPicker('parts');
  let go;
  gate = { host: 'mouser', open: new Promise((r) => { go = r; }) };
  await look('NE555DR-X');
  assert.match(picker.textContent, /MouserSearching…/);
  assert.match(picker.textContent, /Digi-Key1 found/);
  go();
  gate = null;
  await wait();
  assert.match(picker.textContent, /Mouser1 found/);
  await look('down');
  assert.match(picker.textContent, /Mouser has a problem of its own/);
  await look('limit');
  assert.match(picker.textContent, /takes no more requests today/);
  assert.match(picker.textContent, /Digi-Key takes no more requests for now\. Try again in 40 seconds/);
  const before = sent.length;
  await look('NE555');
  assert.ok(!sent.slice(before).some((a) => a.url.includes('digikey')), 'it is left alone for that long');
  await suppliers.setKey('mouser', { secret: 'wrong' });
  await look('NE555P-X');
  assert.match(picker.textContent, /does not accept the key/);
  await keys();
});

test('symbol and footprint of a part are chosen by the user', { skip }, async () => {
  suppliers.setOn('lcsc', false);
  suppliers.setOn('digikey', false);
  openPicker('parts');
  await look('XR0603-10K');
  suppliers.setOn('lcsc', true);
  suppliers.setOn('digikey', true);
  assert.notEqual(button(picker, 'Place').getAttribute('disabled'), null);
  placed = null;
  picker.querySelector('input').dispatch('keydown', { key: 'Enter' });
  assert.equal(placed, null, 'nothing is guessed');
  await choose(picker, 'Symbol', 'builtin:R');
  const footprints = picker.querySelectorAll('select').find((s) => s.getAttribute('aria-label') === 'Footprint');
  await choose(picker, 'Footprint', footprints.children.map((o) => o.value).find((v) => v.includes('R_0603_1608Metric')));
  button(picker, 'Place').click();
  assert.equal(placed.symbol.id, 'builtin:R');
  assert.equal(placed.value, '10k');
  assert.equal(placed.props.mouser, '999-XR0603-10K');
  assert.equal(placed.props.mpn, 'XR0603-10K');
  assert.equal(placed.props.datasheet, 'https://example.com/XR0603-10K.pdf');
  assert.match(placed.props.footprint, /R_0603/);
});

test('the cost of a design, by configuration and number of boards', { skip }, async () => {
  suppliers.setOn('lcsc', false);
  suppliers.setOn('digikey', false);
  design();
  assert.match(cost.textContent, /No prices yet/);
  const before = sent.length;
  button(cost, 'Ask for prices').click();
  await wait(40);
  const asked = sent.slice(before);
  assert.equal(asked.length, 1, 'ten numbers fit in one request');
  assert.deepEqual(JSON.parse(asked[0].body).SearchByPartRequest.mouserPartNumber.split('|').sort(), ['NE555P-X', 'XR0603-330R']);
  // One board: NE555P-X 1 x 0.52, XR0603-330R at least 10 x 0.09.
  assert.match(cost.textContent, /1[.,]42/);
  const boards = cost.querySelectorAll('input').find((i) => i.getAttribute('aria-label') === 'Boards');
  boards.value = '30';
  boards.dispatch('change');
  // Thirty: 30 x 0.52 = 15.60; of 60 resistors 100 x 0.036 = 3.60 is less than 60 x 0.09 = 5.40.
  assert.match(cost.textContent, /19[.,]20/);
  assert.match(cost.textContent, /Buys 100: the larger quantity costs less/);
  assert.match(cost.textContent, /Not enough in stock/, 'twelve timers for thirty boards');
  await choose(cost, 'Configuration', 'c3');
  assert.match(cost.textContent, /15[.,]60/, 'without the lights');
  assert.doesNotMatch(cost.textContent, /XR0603-330R/);
  button(cost, 'Save as CSV').click();
  await wait();
  const file = await saved.text();
  assert.match(file, /NE555P-X/);
  assert.doesNotMatch(file, /15[.,]60|0[.,]52/, "Mouser's prices are not stored");
  assert.doesNotMatch(JSON.stringify(state.project), /currency|"price/, 'nor are they in the project');
});

test('a part for a line without a number, as one step', { skip }, async () => {
  design();
  const row = cost.querySelectorAll('tr').find((r) => r.textContent.startsWith('R2'));
  assert.match(row.textContent, /No part number/);
  button(row, 'Choose a part').click();
  await wait(40);
  assert.ok(picker.open);
  assert.match(picker.textContent, /Choosing a part for R2/);
  assert.match(picker.textContent, /XR0603-47K/, 'it looked for 47k 0603');
  button(picker, 'Use for R2').click();
  const r2 = () => state.project.sheets[0].parts.find((p) => p.value === '47k');
  assert.equal(r2().props.mouser, '999-XR0603-47K');
  assert.match(cost.querySelectorAll('tr').find((r) => r.textContent.startsWith('R2')).textContent, /XR0603-47K/);
  undo();
  assert.equal(r2().props.mouser, undefined);
  suppliers.setOn('lcsc', true);
  suppliers.setOn('digikey', true);
});

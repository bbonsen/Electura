// The assistant: the same conversation through every protocol, from the request to a proposal that is
// accepted and undone, against a stand-in for the service.

import test, { before, after, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';
import { startStandIn } from './model-stand-in.mjs';

installPage();
const kept = new Map();
globalThis.localStorage = { getItem: (k) => kept.get(k) ?? null, setItem: (k, v) => kept.set(k, String(v)), removeItem: (k) => kept.delete(k) };

const { call } = await import('../src/core.js');
const store = await import('../src/store.js');
const { initLibrary } = await import('../src/library.js');
const services = await import('../src/features/assistant/services.js');
const transport = await import('../src/features/assistant/transport.js');
const { loadTools, Workbench, toolList } = await import('../src/features/assistant/tools.js');
const { Conversation } = await import('../src/features/assistant/conversation.js');
const { ADAPTERS, eventReader } = await import('../src/features/assistant/adapters/index.js');

const read = (path) => JSON.parse(readFileSync(new URL(path, import.meta.url), 'utf8'));
const EXAMPLE = '../examples/blinky.electura';
let standIn;
const service = (name) => ({
  anthropic: { url: `${standIn.url}/anthropic/v1`, adapter: 'anthropic', model: 'stand-in-1' },
  openai: { url: `${standIn.url}/openai/v1`, adapter: 'responses', model: 'stand-in-reasoning' },
  local: { url: `${standIn.url}/local/v1`, adapter: 'chat', model: 'stand-in:7b' },
})[name];

before(async () => {
  standIn = await startStandIn();
  await loadTools(read('../src/features/assistant/tools.json'));
  if (skip) return;
  await loadCore();
  const warn = console.warn;
  console.warn = () => {}; // there is no IndexedDB here
  await initLibrary();
  console.warn = warn;
});
after(() => standIn.close());
beforeEach(async () => {
  standIn.requests.length = 0;
  await transport.setKey(standIn.url, 'test-key');
  if (!skip) store.setProject(read(EXAMPLE));
});

const start = () => { const bench = new Workbench(() => store.state.project); return { bench, talk: new Conversation(bench) }; };
const withoutTimes = (x) => JSON.parse(JSON.stringify(x));

test('the hosts of the services on offer are in hosts.json, and no service comes first', () => {
  const hosts = read('../../hosts.json').map((h) => h.host);
  for (const p of services.PRESETS.filter((x) => !x.local && !x.other)) assert.ok(hosts.includes(new URL(p.url).host), p.name);
  const names = services.PRESETS.filter((p) => !p.other).map((p) => p.name.toLowerCase());
  assert.deepEqual(names, [...names].sort());
  assert.equal(services.currentService(), null);
});

test('a service is used only after the user has agreed, and what is kept is no secret', async () => {
  const s = { preset: 'other', name: 'x', ...service('anthropic') };
  services.useService(s);
  assert.equal(services.currentService(), null);
  services.agree(s.url);
  assert.equal(services.currentService().model, 'stand-in-1');
  assert.ok(![...kept.values()].join().includes('test-key'));
  services.disagree(s.url);
  assert.equal(services.currentService(), null);
  kept.clear();
});

test('addresses are encrypted or on this computer', () => {
  for (const bad of ['http://192.168.1.2/v1', 'words', 'https://a:b@example.com/', 'https://example.com/v1?key=x', 'javascript:alert(1)']) assert.throws(() => services.checkUrl(bad), undefined, bad);
  assert.equal(services.checkUrl(' http://localhost:11434/v1/ '), 'http://localhost:11434/v1');
  assert.match(services.disclosure('http://localhost:11434/v1').flat().join(' '), /this computer/);
  assert.match(services.disclosure('https://api.example.com/v1').flat().join(' '), /https:\/\/api\.example\.com/);
});

test('events are put together from lines', () => {
  const got = [];
  const r = eventReader((d) => got.push(d));
  for (const l of [': comment', 'event: x', 'data: a', 'data:b', '', '', 'data: c']) r.line(l);
  r.end();
  assert.deepEqual(got, ['a\nb', 'c']);
});

test('the tools: names every service takes, commands that exist', { skip }, () => {
  const commands = new Set(call('commands').map((c) => c.name));
  for (const t of toolList()) {
    assert.match(t.name, /^[a-z_]{1,64}$/);
    assert.equal(t.schema.type, 'object');
    assert.ok(t.host ? typeof Workbench.prototype[t.host] === 'function' : commands.has(t.command), t.name);
  }
});

for (const name of ['anthropic', 'openai', 'local']) {
  test(`${name}: "add a power LED" ends in a proposal that can be accepted and undone`, { skip }, async () => {
    const { bench, talk } = start();
    const project = withoutTimes(store.state.project);
    const heard = [];
    talk.say('Add a power LED to the 5 V net.');
    const end = await talk.answer(service(name), { on: { text: (t) => heard.push(t) } });
    assert.equal(end.stop, 'end');
    assert.match(talk.turns.at(-1).text, /green LED/);
    assert.ok(heard.length > 10 && heard.includes('I look '), 'the text comes in as it is written');
    assert.ok(talk.turns.filter((t) => t.role === 'tools').every((t) => t.results.every((r) => !r.error)), JSON.stringify(talk.turns));
    assert.deepEqual(talk.tokens, { input: 4960, output: 200 });
    assert.deepEqual(withoutTimes(store.state.project), project, 'the open project is not touched');

    // Every request continues the one before it: nothing said earlier is changed.
    const said = standIn.requests.map((r) => r.body.messages || r.body.input);
    assert.equal(said.length, 4);
    for (let i = 1; i < said.length; i++) assert.deepEqual(said[i].slice(0, said[i - 1].length), said[i - 1]);
    assert.ok(standIn.requests.every((r) => JSON.stringify(r.body.tools) === JSON.stringify(standIn.requests[0].body.tools)));

    const proposal = bench.draft.proposal('');
    assert.equal(proposal.title, 'Add a power LED on +5V');
    assert.equal(proposal.changes.length, 1, 'resistor and LED belong together');
    assert.match(proposal.changes[0].text, /^Add R5 1k on sheet .+, add D3 green on sheet /);
    const { project: next } = call('proposal.apply', { project: store.state.project, proposal, base: bench.draft.base, accept: ['g1'] });
    store.replaceProject(next);
    const pins = call('design.nets', { project: store.state.project, names: ['+5V', 'PWR_LED', 'GND'] }).nets.flatMap((n) => n.pins.map((p) => `${n.net} ${p}`));
    for (const p of ['+5V R5.1', 'PWR_LED R5.2', 'PWR_LED D3.2 (A)', 'GND D3.1 (K)']) assert.ok(pins.includes(p), `${p} in ${pins}`);
    store.undo();
    assert.deepEqual(withoutTimes(store.state.project), project);
  });

  test(`${name}: refusals, cut and broken replies are told apart`, async () => {
    const { talk } = start();
    talk.say('Please refuse.');
    assert.deepEqual(await talk.answer(service(name)), { stop: 'refused', note: 'I do not do that.' });
    talk.say('A long one.');
    assert.equal((await talk.answer(service(name))).stop, 'length');
    const turns = talk.turns.length;
    talk.say('Now break off.');
    await assert.rejects(talk.answer(service(name)), /broke off|cannot be reached|does not answer/);
    assert.equal(talk.turns.length, turns + 1, 'nothing of it is kept');
    assert.ok(talk.waiting);
  });

  test(`${name}: mistakes go back to the model as errors`, { skip }, async () => {
    const { bench, talk } = start();
    talk.say('Do something wrong.');
    await talk.answer(service(name));
    assert.match(talk.turns.at(-1).text, /no pin 'U99\.1'.*no tool 'no_such_tool'/);
    assert.equal(bench.draft, null);
  });
}

test('a conversation goes on with another model', { skip }, async () => {
  const { talk } = start();
  for (const [name, text] of [['anthropic', 'Add a power LED.'], ['local', 'Make it red.'], ['openai', 'What is this?'], ['anthropic', 'And this?']]) {
    talk.say(text);
    assert.equal((await talk.answer(service(name))).stop, 'end', name);
  }
  const last = JSON.stringify(standIn.requests.at(-1).body.messages);
  assert.ok(last.includes('sig-25'), 'its own reasoning goes back to a model');
  assert.ok(!last.includes('encrypted_content'), 'but not that of another');
});

test('the user goes on before deciding, and works on the project meanwhile', { skip }, async () => {
  const { bench, talk } = start();
  talk.say('Add a power LED.');
  await talk.answer(service('local'));
  const mine = structuredClone(store.state.project);
  mine.sheets[0].parts.find((p) => p.ref === 'R1').value = '47k';
  store.replaceProject(mine);
  assert.deepEqual(bench.rebase(), []);
  talk.say('Make it red.');
  await talk.answer(service('local'));
  const p = bench.draft.proposal('');
  assert.equal(p.changes.length, 1, 'the LED was touched by both calls');
  assert.match(p.changes[0].text, /D3 red/);
  assert.ok(!JSON.stringify(p.changes).includes('R1 '), 'what the user did is not proposed');
  assert.equal(p.project.sheets[0].parts.find((x) => x.ref === 'R1').value, '47k');
});

test('news goes with the next message', async () => {
  const { talk } = start();
  talk.news.push('The user rejected the proposal.');
  talk.say('What about the proposal?');
  await talk.answer(service('local'));
  assert.match(talk.turns.at(-1).text, /The user rejected/);
  assert.equal(talk.turns[0].shown, 'What about the proposal?');
  assert.equal(talk.news.length, 0);
});

test('stopping ends the request, and the conversation can go on', async () => {
  const { talk } = start();
  const abort = new AbortController();
  talk.say('Something slow.');
  await assert.rejects(talk.answer(service('anthropic'), { signal: abort.signal, on: { text: (t) => { if (t.length > 20) abort.abort(new DOMException('Stopped.', 'AbortError')); } } }), /Stopped/);
  assert.equal(talk.turns.length, 1);
  talk.say('Long.');
  assert.equal((await talk.answer(service('anthropic'))).stop, 'length');
});

test('one that runs in circles is stopped', { skip }, async () => {
  const { talk } = start();
  talk.say('Go in circles.');
  assert.equal((await talk.answer(service('local'))).stop, 'rounds');
});

test('what a service does not know is left out from then on', async () => {
  const { talk } = start();
  const s = { ...service('openai'), model: 'stand-in-small' };
  talk.say('Long.');
  assert.equal((await talk.answer(s)).stop, 'length');
  talk.say('Long.');
  await talk.answer(s);
  assert.deepEqual(standIn.requests.map((r) => !!r.body.include), [true, false, false]);
});

test('models, and errors in plain words', async () => {
  assert.deepEqual((await transport.listModels(service('anthropic'))).map((m) => [m.id, m.name, m.output]), [['stand-in-1', 'Stand-in 1', 64000]]);
  assert.equal((await transport.listModels(service('openai'))).length, 2);
  await transport.deleteKey(standIn.url);
  assert.equal(await transport.hasKey(standIn.url), false);
  await assert.rejects(transport.listModels(service('openai')), /does not accept the key\. It says: invalid key: none/);
  await assert.rejects(transport.listModels({ url: 'http://localhost:9/v1', adapter: 'chat' }), /does not answer/);
  await assert.rejects(transport.setKey(standIn.url, 'two words'), /not a key/);
  assert.deepEqual(ADAPTERS.chat.readModels({ data: [{ id: 'a', supported_parameters: ['tools'] }, { id: 'b', supported_parameters: [] }] }).map((m) => m.tools), [true, false]);
});

test('the key goes to the service it was entered for and to no other', async () => {
  const other = await startStandIn();
  try {
    await assert.rejects(transport.listModels({ ...service('openai'), url: `${other.url}/openai/v1` }), /invalid key: none/);
  } finally {
    other.close();
  }
});

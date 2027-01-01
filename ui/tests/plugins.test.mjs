// Plugins as they run: each in a worker of its own, with what it may do and how long. The bad ones here do
// what a plugin could try, and the test is that the page goes on and the design is what it was.
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, statSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { execFileSync, spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { loadCore, skip } from './wasm.mjs';
import { call } from '../src/core.js';
import { createRunner, Stopped } from '../src/features/plugins/runner.js';
import { DOES, makePlugin, example, coreBytes, nodeWorker } from './plugin-maker.mjs';

if (!skip) await loadCore();
const blinky = () => JSON.parse(readFileSync(new URL('../examples/blinky.electura', import.meta.url), 'utf8'));
const withBoard = () => JSON.parse(readFileSync(new URL('../examples/configurations.electura', import.meta.url), 'utf8'));
const ALL = { read: true, propose: true, files: true, network: ['example.com'] };
const TIME = { start: 60_000, change: 1000, user: 1000 };
const core = skip ? null : coreBytes();
const runner = (data, may = {}, time = TIME) => createRunner({ code: async () => data, may: { read: false, propose: false, files: false, network: [], ...may }, time, makeWorker: nodeWorker, core });
/** Ask once and end it. */
async function once(data, may, event = { event: 'command', id: 'go' }, context = {}, time = { ...TIME, user: 30_000 }) {
  const r = runner(data, may, time);
  try { return await r.ask(event, context); } finally { r.stop(); }
}
const stopped = (why) => (err) => { assert.ok(err instanceof Stopped, `${err}`); assert.match(err.message, why); return true; };

test('a plugin that never ends is ended, and the page lives on meanwhile', { skip }, async () => {
  const r = runner(makePlugin({ body: DOES.endless }));
  let ticks = 0;
  const clock = setInterval(() => ticks++, 20);
  const before = Date.now();
  await assert.rejects(r.ask({ event: 'command', id: 'go' }), stopped(/longer than the 1 seconds/));
  clearInterval(clock);
  assert.ok(ticks > 10, `the page had ${ticks} turns`);
  assert.ok(Date.now() - before < 30_000);
  assert.equal(r.alive, false, 'its worker is gone');
});

test('so is one that keeps asking for commands', { skip }, async () => {
  const request = JSON.stringify({ cmd: 'version' });
  await assert.rejects(once(makePlugin({ body: DOES.askForEver(request), request }), {}, undefined, {}, TIME), stopped(/longer than|memory|cannot be read|crashed/));
});

test('a plugin that fills its memory meets the limit', { skip }, async () => {
  await assert.rejects(once(makePlugin({ body: DOES.memory })), stopped(/ran out of memory/));
});

test('a crash and endless recursion end the plugin only', { skip }, async () => {
  const r = runner(makePlugin({ body: DOES.crash }));
  await assert.rejects(r.ask({ event: 'command', id: 'go' }), stopped(/it crashed/));
  await assert.rejects(r.ask({ event: 'command', id: 'go' }), stopped(/it crashed/), 'and it is started anew when asked again');
  r.stop();
  await assert.rejects(once(makePlugin({ body: DOES.recursion })), stopped(/called itself without end/));
  assert.equal(call('version'), JSON.parse(readFileSync(new URL('../../package.json', import.meta.url))).version, 'the core of the page is untouched');
});

test('rubbish instead of an answer is refused', { skip }, async () => {
  for (const [what, plugin] of Object.entries({
    'no JSON': { answer: 'not json' }, 'another length': { length: 0x7FFFFFFF }, 'a negative length': { length: 0xFFFFFFFF }, nowhere: { body: DOES.nowhere }, empty: { answer: '' },
  })) await assert.rejects(once(makePlugin(plugin)), stopped(/./), what);
  for (const answer of [{ html: '<img src=x onerror=alert(1)>' }, { view: [{ kind: 'html', text: 'x' }] }, { view: 7 }, { findings: [{ severity: 'error' }] }]) {
    await assert.rejects(once(makePlugin({ answer })), /cannot be read/, JSON.stringify(answer));
  }
  await assert.rejects(once(makePlugin({ answer: '['.repeat(200_000) })), stopped(/./), 'nested without end');
  assert.deepEqual(await once(makePlugin({ answer: 'null' })), {});
});

test('without permission to read, the design is out of reach', { skip }, async () => {
  const project = blinky();
  for (const cmd of ['design', 'netlist', 'design.overview', 'export.kicadSchematic']) {
    const request = JSON.stringify({ cmd, args: {} });
    const plugin = makePlugin({ body: DOES.ask(request), request });
    await assert.rejects(once(plugin, {}, undefined, { project }), /may not read|missing argument 'project'|argument 'project'/, cmd);
  }
  // The worker is not even sent it, whatever the plugin does there.
  const seen = [];
  const r = createRunner({ code: async () => makePlugin(), may: { read: false, propose: false, files: false, network: [] }, core, makeWorker: () => { const w = nodeWorker(), post = w.postMessage; w.postMessage = (m) => { seen.push(m); post(m); }; return w; } });
  await r.ask({ event: 'command', id: 'go' }, { project });
  r.stop();
  assert.equal(seen.length, 2);
  assert.ok(seen.every((m) => !JSON.stringify(m.event ? m : {}).includes('NE555')), 'nothing of the design');
  // With it, the same plugin gets it.
  const request = JSON.stringify({ cmd: 'design' });
  await assert.rejects(once(makePlugin({ body: DOES.ask(request), request }), { read: true }, undefined, { project }), /unknown field/, 'a design is no answer, but it came');
});

test('what was not agreed to is refused, whatever the description of the plugin says', { skip }, async () => {
  const project = blinky();
  const wants = {
    propose: { propose: { title: 'x', project } }, files: { next: { save: { name: 'a.csv', text: '1' } } }, network: { next: { fetch: { url: 'https://example.com/' } } },
  };
  for (const [what, answer] of Object.entries(wants)) {
    const plugin = makePlugin({ answer, may: ALL });
    await assert.rejects(once(plugin, { ...ALL, [what]: what === 'network' ? [] : false }, undefined, { project }), /did not ask you for/, what);
    assert.ok(await once(plugin, ALL, undefined, { project }), what);
    await assert.rejects(once(plugin, ALL, { event: 'check', id: 'x' }, { project, cause: 'change' }, { ...TIME, change: 30_000 }), /nobody asked it to/, `${what} on its own`);
  }
});

test('a plugin cannot reach what runs plugins, nor what is not there', { skip }, async () => {
  for (const cmd of ['plugin.open', 'plugin.reply', 'job.start', 'job.step', 'keys.get', 'files.read', '__proto__', 'constructor']) {
    const request = JSON.stringify({ cmd, args: {} });
    await assert.rejects(once(makePlugin({ body: DOES.ask(request), request }), ALL), /There is no command/, cmd);
  }
});

test('a design that is rubbish never gets as far as the window', { skip }, async () => {
  const project = withBoard();
  const bad = {
    'no design': [{}, /cannot be read/], 'no sheets': [{ ...project, sheets: [] }, /no top sheet/],
    'a part without its symbol': [{ ...project, symbols: {} }, /symbol .* is not there/],
    'parts out of reach': [{ ...project, board: { ...project.board, components: project.board.components.map((c) => ({ ...c, x: 1e300 })) } }, /out of all reach/],
    'copper on no layer': [{ ...project, board: { ...project.board, tracks: [{ id: 't900', layer: 77, points: [[0, 0], [1, 1]], width: 0.2, net: 'GND' }] } }, /layer|cannot be read/],
    'the same id twice': [{ ...project, sheets: [{ ...project.sheets[0], parts: [project.sheets[0].parts[0], project.sheets[0].parts[0]] }, ...project.sheets.slice(1)] }, /twice/],
  };
  const given = JSON.stringify(project);
  for (const [what, [after, why]] of Object.entries(bad)) {
    await assert.rejects(once(makePlugin({ answer: { propose: { title: 'x', project: after } }, may: ALL }), ALL, undefined, { project }), (err) => { assert.match(err.message, why, what); return true; });
  }
  assert.equal(JSON.stringify(project), given);
});

test('sheets that contain each other a billion times take the plugin down and nothing else', { skip }, async () => {
  const project = blinky();
  const sheets = Array.from({ length: 34 }, (_, i) => ({
    id: `deep${i}`, name: `Deep ${i}`, parts: [], wires: [], labels: [], flags: [], texts: [],
    blocks: i === 33 ? [] : [0, 1].map((n) => ({ id: `b${i}-${n}`, name: `B${n}`, sheet: `deep${i + 1}`, x: n * 20, y: 0, w: 10, h: 10, pins: [] })),
  }));
  const after = { ...project, root: 'deep0', sheets: [...project.sheets, ...sheets] };
  await assert.rejects(once(makePlugin({ answer: { propose: { title: 'x', project: after } }, may: ALL }), ALL, undefined, { project }, { ...TIME, user: 4000 }), /longer than|cannot work with|memory|crash|hold together/);
});

test('one thing at a time, in the order asked', { skip }, async () => {
  const r = runner(makePlugin({ answer: { message: 'hi' } }), {}, { ...TIME, user: 30_000 });
  const all = await Promise.all([r.ask({ event: 'a' }), r.ask({ event: 'b' }), r.ask({ event: 'c' })]);
  assert.deepEqual(all, [{ message: 'hi' }, { message: 'hi' }, { message: 'hi' }]);
  r.stop();
  // Before it has started, while it works, and what waits behind it.
  const busy = runner(makePlugin({ body: DOES.endless }), {}, { ...TIME, user: 30_000 });
  for (const wait of [0, 300]) {
    const both = [busy.ask({ event: 'd' }), busy.ask({ event: 'e' })].map((x) => assert.rejects(x, stopped(/you stopped it/)));
    await new Promise((ok) => setTimeout(ok, wait));
    busy.stop('you stopped it');
    await Promise.all(both);
    assert.equal(busy.alive, false);
  }
});

// ---- the examples ------------------------------------------------------------------------------------------

test('example: a check finds the parts that cannot be ordered', { skip }, async () => {
  const project = blinky();
  project.sheets[0].parts.find((p) => p.ref === 'R1').props.mpn = 'RC0603FR-071KL';
  delete project.sheets[0].parts.find((p) => p.ref === 'R2').props.footprint;
  const { findings } = await once(example('parts-check'), { read: true }, { event: 'check', id: 'order' }, { project, cause: 'change' }, { ...TIME, change: 30_000 });
  const about = Object.fromEntries(findings.map((f) => [f.part, f.severity]));
  const fitted = call('bom', { project }).flatMap((l) => l.refs);
  assert.deepEqual(Object.keys(about).sort(), fitted.filter((r) => r !== 'R1').sort());
  assert.equal(about.R2, 'error');
  assert.equal(about.C1, 'warning');
});

test('example: the parts list as a Markdown table', { skip }, async () => {
  const project = blinky();
  project.sheets[0].parts.find((p) => p.ref === 'R1').value = '1k | 1 %';
  const r = await once(example('parts-list'), { read: true, files: true }, { event: 'command', id: 'export' }, { project });
  assert.equal(r.next.save.name, 'Blinky parts.md');
  const lines = r.next.save.text.trim().split('\n');
  assert.equal(lines.length, 4 + call('bom', { project }).length);
  assert.ok(lines.includes('| 1 | R1 | 1k \\| 1 % | Resistor_SMD:R_0603_1608Metric |  |'), lines.join('\n'));
  assert.match((await once(example('parts-list'), { read: true, files: true }, { event: 'saved', name: 'x.md' })).message, /x\.md/);
});

test('example: the ring places components and says what it moves', { skip }, async () => {
  const project = withBoard();
  const may = { read: true, propose: true };
  const { view } = await once(example('ring'), may, { event: 'panel', id: 'ring', values: {} }, { project, cause: 'change' }, { ...TIME, change: 30_000 });
  assert.deepEqual(view.filter((c) => c.kind === 'number').map((c) => c.id), ['x', 'y', 'radius', 'start']);
  const locked = new Set(project.board.components.filter((c) => c.locked).map((c) => c.ref));
  const parts = project.board.components.map((c) => c.ref).filter((r) => !locked.has(r)).slice(0, 4);
  const values = { parts: parts.join(', '), x: 20, y: 30, radius: 8, start: 0, turn: true };
  const { propose } = await once(example('ring'), may, { event: 'press', id: 'ring', button: 'place', values }, { project });
  const at = (ref) => { const c = propose.project.board.components.find((x) => x.ref === ref); return [c.x, c.y, c.rot]; };
  assert.deepEqual(parts.map(at), [[20, 22, 0], [28, 30, 90], [20, 38, 180], [12, 30, 270]]);
  assert.deepEqual(propose.changes.flatMap((c) => c.items).sort(), parts.map((r) => `c:${r}`).sort(), 'only those');
  await assert.rejects(once(example('ring'), may, { event: 'press', id: 'ring', button: 'place', values: { ...values, parts: 'X99' } }, { project }), /X99 is not on the board/);
});

// The scripts in Python are tested in crates/electura-cli/tests/python.rs. Here they are held against the
// plugins, where there is a Python and the program was built. An older program could be from before a change.
const electura = fileURLToPath(new URL(`../../target/debug/electura${process.platform === 'win32' ? '.exe' : ''}`, import.meta.url));
const python = ['python3', 'python'].find((name) => spawnSync(name, ['-c', 'import sys; sys.exit(sys.version_info < (3, 8))']).status === 0);
const built = existsSync(electura) && !skip && statSync(electura).mtimeMs >= statSync(new URL('../core/electura.wasm', import.meta.url)).mtimeMs;
test('a script without the app gives what the plugin gives', { skip: skip || ((!python || !built) && 'needs Python and "cargo build -p electura-cli" after "npm run wasm"') }, async () => {
  const dir = mkdtempSync(join(tmpdir(), 'electura-script-'));
  try {
    const project = withBoard(), file = join(dir, 'p.electura');
    writeFileSync(file, JSON.stringify(project));
    const run = (name, ...args) => execFileSync(python, [fileURLToPath(new URL(`../../crates/electura-plugin/python/examples/${name}.py`, import.meta.url)), ...args], { env: { ...process.env, ELECTURA: electura, PYTHONDONTWRITEBYTECODE: '1', PYTHONIOENCODING: 'utf-8' }, encoding: 'utf8' });
    const { findings } = await once(example('parts-check'), { read: true }, { event: 'check', id: 'order' }, { project });
    assert.deepEqual(run('parts_check', file).trim().split(/\r?\n/), findings.map((f) => `${f.severity.padEnd(8)} ${f.message}`));
    run('parts_list', file, join(dir, 'p.md'));
    const list = await once(example('parts-list'), { read: true, files: true }, { event: 'command', id: 'export' }, { project });
    assert.equal(readFileSync(join(dir, 'p.md'), 'utf8'), list.next.save.text);
    const parts = project.board.components.filter((c) => !c.locked).slice(0, 5).map((c) => c.ref);
    const values = { parts: parts.join(' '), x: 33, y: 21, radius: 7.5, start: 10, turn: true };
    const { propose } = await once(example('ring'), { read: true, propose: true }, { event: 'press', id: 'ring', button: 'place', values }, { project });
    run('ring', file, '--middle', '33', '21', '--radius', '7.5', '--start', '10', '--parts', ...parts);
    assert.deepEqual(JSON.parse(readFileSync(file, 'utf8')).board.components, propose.project.board.components);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

// Plugins for tests, put together byte by byte: good ones that say something fixed, and bad ones that do
// what a plugin must not be able to do. And a web worker as Node has it.
import { Worker } from 'node:worker_threads';
import { readFileSync } from 'node:fs';
import { toBase64 } from '../src/features/plugins/host.js';

const num = (n) => { const out = []; do { out.push((n & 0x7F) | (n > 0x7F ? 0x80 : 0)); n >>>= 7; } while (n); return out; };
const signed = (n) => { const out = []; for (;;) { const b = n & 0x7F; n >>= 7; const last = (n === 0 && !(b & 0x40)) || (n === -1 && (b & 0x40)); out.push(last ? b : b | 0x80); if (last) return out; } };
const utf = (s) => [...new TextEncoder().encode(s)];
const name = (s) => [...num(utf(s).length), ...utf(s)];
const section = (id, body) => [id, ...num(body.length), ...body];
const constant = (n) => [0x41, ...signed(n)];
const AT = 2048, REQUEST = 1024;

/** Bodies of el_call(ptr, len). Function 0 is electura.host, 1 el_alloc, 2 el_call. */
export const DOES = {
  /** Gives `answer` back, put in the memory with its length before it. */
  answer: constant(AT),
  endless: [0x03, 0x40, 0x0C, 0, 0x0B, ...constant(0)],
  crash: [0x00],
  recursion: [0x20, 0, 0x20, 1, 0x10, 2],
  /** Takes 1 MB at a time until there is no more, then crashes, as an allocator does. */
  memory: [0x03, 0x40, ...constant(16), 0x40, 0, ...constant(-1), 0x46, 0x04, 0x40, 0x00, 0x0B, 0x0C, 0, 0x0B, ...constant(0)],
  nowhere: constant(-16),
  /** Runs `request` and gives back what it gets. */
  ask: (request) => [...constant(REQUEST), ...constant(utf(request).length), 0x10, 0],
  /** Asks for the same over and over. */
  askForEver: (request) => [0x03, 0x40, ...constant(REQUEST), ...constant(utf(request).length), 0x10, 0, 0x1A, 0x0C, 0, 0x0B, ...constant(0)],
};

const little = (n) => [n & 255, (n >>> 8) & 255, (n >>> 16) & 255, (n >>> 24) & 255];

/**
 * A plugin in base64. `body`: what el_call does; `answer`: the text it gives back (an object becomes
 * { ok: … }); `length`: what it says about the length of that, when it lies.
 */
export function makePlugin({ body = DOES.answer, answer = {}, length = null, request = '', may = {}, more = {}, id = 'test', version = '1.0.0' } = {}) {
  const text = typeof answer === 'string' ? answer : JSON.stringify({ ok: answer });
  const plugin = { protocol: 1, id, name: 'Test', version, about: 'For tests.', may, commands: [{ id: 'go', title: 'Go' }], ...more };
  const data = (at, bytes) => [0, ...constant(at), 0x0B, ...num(bytes.length), ...bytes];
  const func = (code) => { const b = [0, ...code, 0x0B]; return [...num(b.length), ...b]; };
  const pages = 64 + Math.ceil(text.length / 65536);
  const bytes = [
    0, 0x61, 0x73, 0x6D, 1, 0, 0, 0,
    ...section(1, [2, 0x60, 2, 0x7F, 0x7F, 1, 0x7F, 0x60, 1, 0x7F, 1, 0x7F]),
    ...section(2, [1, ...name('electura'), ...name('host'), 0, 0]),
    ...section(3, [2, 1, 0]),
    ...section(5, [1, 0, ...num(pages)]),
    // Where the next room is: after the texts. Two megabytes are enough for a test.
    ...section(6, [1, 0x7F, 1, ...constant(AT + 65536 + text.length), 0x0B]),
    ...section(7, [3, ...name('memory'), 2, 0, ...name('el_alloc'), 0, 1, ...name('el_call'), 0, 2]),
    ...section(10, [2, ...func([0x23, 0, 0x23, 0, 0x20, 0, 0x6A, 0x24, 0]), ...func(body)]),
    ...section(11, [2, ...data(REQUEST, utf(request)), ...data(AT, [...little(length ?? utf(text).length), ...utf(text)])]),
    ...section(0, [...name('electura-plugin'), ...utf(JSON.stringify(plugin))]),
  ];
  return toBase64(Uint8Array.from(bytes));
}

export const exampleFile = (which) => readFileSync(new URL(`../core/plugins/${which}.wasm`, import.meta.url));
export const example = (which) => toBase64(new Uint8Array(exampleFile(which)));
export const coreBytes = () => readFileSync(new URL('../core/electura.wasm', import.meta.url));

/** The plugin's worker in a thread of Node, with the face of a web worker. */
export function nodeWorker() {
  const w = new Worker(new URL('./plugin-worker.mjs', import.meta.url));
  const face = { onmessage: null, onerror: null, postMessage: (m) => w.postMessage(m), terminate: () => void w.terminate() };
  w.on('message', (data) => face.onmessage?.({ data }));
  w.on('error', (err) => face.onerror?.({ message: err.message }));
  w.unref();
  return face;
}

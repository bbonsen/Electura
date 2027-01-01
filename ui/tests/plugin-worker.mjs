// The worker of a plugin in a thread of Node: the same file as in the browser, with what it expects there.
import { parentPort } from 'node:worker_threads';

globalThis.self = { postMessage: (message) => parentPort.postMessage(message) };
await import('../src/features/plugins/worker.js');
parentPort.on('message', (data) => globalThis.self.onmessage({ data }));

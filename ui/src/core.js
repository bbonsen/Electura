// Bridge to the Rust core, compiled to WebAssembly (crates/electura-wasm).
// One entry point: call(cmd, args) -> result, JSON in and out. The same command names are served
// by the CLI and are the tool surface of the assistant.

let wasm = null;

async function fetchCore() {
  const res = await fetch(new URL('../core/electura.wasm', import.meta.url));
  if (!res.ok) throw new Error(`Could not load the Electura core (${res.status}). Run "npm run wasm".`);
  return res.arrayBuffer();
}

/** Load the core; `bytes` when the caller has the module already (tests). */
export async function initCore(bytes = null) {
  // Jobs measure their steps with this clock.
  const env = { el_now: () => performance.now() };
  const { instance } = await WebAssembly.instantiate(bytes || await fetchCore(), { env });
  wasm = instance.exports;
}

export function call(cmd, args = {}) {
  if (!wasm) throw new Error('The Electura core is not loaded yet.');
  const input = new TextEncoder().encode(JSON.stringify({ cmd, args }));
  const ptr = wasm.el_alloc(input.length);
  new Uint8Array(wasm.memory.buffer, ptr, input.length).set(input);
  const out = wasm.el_call(ptr, input.length); // the core frees the input
  const len = new DataView(wasm.memory.buffer).getUint32(out, true);
  const text = new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, out + 4, len));
  wasm.el_free(out, len + 4);
  const reply = JSON.parse(text);
  if (reply.error !== undefined) throw new Error(reply.error);
  return reply.ok;
}

/** How much memory the core holds, in bytes. It can grow and never gets smaller. */
export const coreMemory = () => wasm.memory.buffer.byteLength;

// Bridge to the Rust core, compiled to WebAssembly (crates/electura-wasm).
// One entry point: call(cmd, args) -> result, JSON in and out. The same command names are served
// by the CLI and are the tool surface of the assistant.

let wasm = null;

export async function initCore() {
  const res = await fetch(new URL('../core/electura.wasm', import.meta.url));
  if (!res.ok) throw new Error(`Could not load the Electura core (${res.status}). Run "npm run wasm".`);
  const { instance } = await WebAssembly.instantiate(await res.arrayBuffer(), {});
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

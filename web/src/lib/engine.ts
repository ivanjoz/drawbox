import init, { Engine } from './wasm/drawbox_engine.js';

let ready: Promise<WebAssembly.Memory> | null = null;
let mem: WebAssembly.Memory | null = null;

/**
 * Instantiates the Wasm engine module once per page. Every editor and
 * renderer shares the module (and its linear memory); each creates its own
 * `Engine` instance and frees it on unmount.
 */
export function loadEngine(): Promise<WebAssembly.Memory> {
  ready ??= init().then((out) => (mem = out.memory));
  return ready;
}

/** The engine's linear memory (valid after `loadEngine()` resolved). */
export function wasmMemory(): WebAssembly.Memory {
  if (!mem) throw new Error('DrawBox engine not loaded; await loadEngine() first');
  return mem;
}

export { Engine };

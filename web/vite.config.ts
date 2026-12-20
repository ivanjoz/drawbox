import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// The engine is built with `wasm-pack --target web`, whose glue fetches the
// .wasm via `new URL(..., import.meta.url)` — Vite resolves and emits that asset
// natively, so no wasm/top-level-await plugin is needed.
export default defineConfig({
  plugins: [svelte()],
  build: { target: 'es2022' },
  server: { fs: { allow: ['..'] } },
});

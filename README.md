# DrawBox

A flowcharting studio and embeddable viewer, inspired by Excalidraw: a Rust/Wasm engine, a dual-layer Canvas 2D renderer, and a Svelte 5 UI. Diagrams are saved with [colbin](https://github.com/ivanjoz/colbin). See `drawbox_engine_app_plan.md` for the design.

## Quick start

```sh
cd web
bun install            # or npm install
bun run wasm           # wasm-pack build ../engine --target web → src/lib/wasm
bun run dev            # http://localhost:5173
```

You need `wasm-pack` and the `wasm32-unknown-unknown` target. The generated `src/lib/wasm/` folder is git-ignored, so rerun `bun run wasm` after you change the engine.

Other commands:

```sh
cd engine && cargo test     # engine unit tests (anchors, history, recognizer, codec, interaction)
cd web && bun run check     # svelte-check
cd web && bun run build     # production build
```

## Layout

```text
engine/src/
  lib.rs           wasm-bindgen Engine API (editor + viewer modes)
  state.rs         Node/Edge records, ANCHORS_8, anchor projection, edge routing
  camera.rs        pan, zoom-to-cursor, fit
  spatial.rs       rstar R-Tree (culling, hit-testing, snapping)
  interaction.rs   pointer state machine
  draw.rs          scene → render lists
  render_list.rs   zero-copy Float32 command encoder (opcodes)
  recognizer.rs    RDP + draw-to-shape classifier
  history.rs       delta-based undo/redo
  codec.rs         colbin document, Base64URL, JSON
web/src/lib/
  DrawBoxEditor.svelte, DrawBoxRenderer.svelte, index.ts
  canvas/          CanvasViewport, renderer.ts, protocol.ts, TextOverlay, export.ts (PNG/SVG), images.ts (picture cache, paste/drop helpers)
  ui/              LeftSidebar, ToolPalette, StyleInspector, BottomControls
```

## Embedding

```svelte
<script>
  import { DrawBoxRenderer } from './lib'; // web/src/lib/index.ts
</script>

<div style="height: 400px">
  <DrawBoxRenderer data={base64OrBytes} interactive pannable zoomable showControls
    background="dots" onNodeClick={({ id, label }) => console.log(id, label)} />
</div>
```

To get a ready-made snippet, open **File menu → Copy `<DrawBoxRenderer />` snippet** in the editor.

## Keyboard

| Key | Action |
| --- | --- |
| `V` `H` `R` `D` `O` `A` `L` `P` `T` `E` | tools |
| `Ctrl+Z` / `Ctrl+Y`, `Ctrl+Shift+Z` | undo / redo |
| `Delete` / `Backspace` | delete selection |
| `Ctrl+D` / `Ctrl+A` | duplicate / select all |
| Arrows (`Shift` = ×10) | nudge |
| `Ctrl` + wheel or pinch / wheel | zoom to cursor / pan |
| `Space`+drag, middle-drag | pan |
| `Ctrl+=` `Ctrl+-` `Ctrl+0` `Shift+1` | zoom in / out / 100% / fit |
| Double-click inside a shape | edit its label (or add text on empty canvas) |
| Click near the selected shape's outline | toggle the global mode between resize handles (□) and connector anchors (○), shown only on the selected shape (hover just shows a translucent blue-violet halo along the outline); dragging still moves / resizes / connects. The Arrow/Line tools show anchors on hover. |
| `Esc` | cancel the gesture, close text editing, clear selection |
| `Ctrl+V` with an image on the clipboard | add the picture at the pointer (PNG, JPEG, WebP, GIF; also drag & drop, or File menu → Insert image). Pictures keep their aspect ratio when resized; `Shift` frees it |

## Notes and deviations from the plan

- The engine is built with `wasm-pack --target web` and loaded with `init()`. That setup needs neither `vite-plugin-wasm` nor `vite-plugin-top-level-await`.
- The records have a few extra fields: `font_size` on nodes and edges; `sloppiness`, `opacity` and `z_index` on edges; and `points` (normalized `u16`) on nodes, for `Freedraw` nodes created when auto-shape is off.
- The R-Tree is bulk-reloaded lazily after each change rather than updated one item at a time. Queries stay O(log n), but each drag step pays one O(n log n) rebuild.
- Touch pinch-zoom and copy/paste of shapes are not implemented yet (pasting images is).
- Images are `Image` nodes (kind 5) that point to an `ImageFile` by content hash. The document's `files` list stores each picture's bytes once, and only pictures still in use are saved. Pictures larger than 2048 px or 1 MB are scaled down and re-encoded as WebP before they are stored. Pasting an image's *address* only works if the site allows cross-origin reads (CORS); use "Copy image" instead.
- Sloppiness 1 and 2 are drawn with [roughjs](https://github.com/rough-stuff/rough) 4.6.4 (MIT). Excalidraw's renderer produces the same output as that version, and `web/src/lib/canvas/sketch.ts` reuses Excalidraw's per-shape options: roughness, small-shape damping, single pass for dashed strokes, and arrowheads capped at roughness 1. One deliberate difference: roughjs's solid fill is a separately jittered path that can spill past the stroke, so the fill instead covers the union of the stroke's own two passes, the same trick Excalidraw uses for arrowheads. Rounded rectangles use Excalidraw's adaptive radius: 25% of the short side, capped at 32. Sketches are generated at the origin and cached (LRU) by geometry, style and seed, so panning, zooming and moving reuse them. Sloppiness 0 is drawn with plain Canvas paths.

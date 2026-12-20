<!--
  Lightweight embeddable viewer for a saved DrawBox diagram.

  <DrawBoxRenderer data={savedColbinData} fitView interactive onNodeClick={(n) => …} />

  Runs the same Rust/Wasm engine in viewer mode (no tools, no history, no
  creation handles) and the same render-list painter as the editor.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import { Engine, loadEngine } from './engine';
  import CanvasViewport from './canvas/CanvasViewport.svelte';
  import { DIRTY_CLICK } from './canvas/protocol';

  interface Props {
    /** colbin payload: Base64URL string or raw bytes. */
    data: string | Uint8Array;
    fitView?: boolean;
    padding?: number;
    interactive?: boolean;
    pannable?: boolean;
    zoomable?: boolean;
    minZoom?: number;
    maxZoom?: number;
    showControls?: boolean;
    /** CSS color, 'transparent', 'grid' or 'dots'. */
    background?: string;
    class?: string;
    style?: string;
    onNodeClick?: (event: { id: number; label: string }) => void;
  }

  let {
    data,
    fitView = true,
    padding = 24,
    interactive = false,
    pannable = false,
    zoomable = false,
    minZoom = 0.1,
    maxZoom = 4.0,
    showControls = false,
    background = 'transparent',
    class: className = '',
    style = '',
    onNodeClick,
  }: Props = $props();

  let engine = $state<Engine>();
  let memory = $state<WebAssembly.Memory>();
  let viewport = $state<CanvasViewport>();
  let error = $state('');

  onMount(() => {
    let e: Engine | undefined;
    let disposed = false;
    loadEngine().then((mem) => {
      if (disposed) return;
      e = Engine.new_viewer(interactive, pannable, zoomable);
      memory = mem;
      engine = e;
    });
    return () => {
      disposed = true;
      engine = undefined;
      // CanvasViewport cancels its frame synchronously during teardown.
      queueMicrotask(() => e?.free());
    };
  });

  const gridKind = $derived(background === 'grid' ? 1 : background === 'dots' ? 2 : 0);
  const bgColor = $derived(gridKind ? '#ffffff' : background);

  // Reload the scene whenever `data` changes.
  $effect(() => {
    const e = engine;
    const d = data;
    if (!e) return;
    try {
      if (typeof d === 'string') e.import_colbin_base64(d);
      else e.import_colbin(d);
      error = '';
      if (fitView) e.fit_view(padding);
    } catch (err) {
      error = String(err);
      e.clear();
    }
    viewport?.invalidate();
  });

  $effect(() => {
    engine?.set_viewer_options(interactive, pannable, zoomable);
  });
  $effect(() => {
    engine?.set_zoom_limits(minZoom, maxZoom);
    viewport?.invalidate();
  });
  $effect(() => {
    engine?.set_grid(gridKind);
    viewport?.invalidate();
  });

  function onresize() {
    if (fitView) engine?.fit_view(padding);
  }

  function onframe(flags: number) {
    if (flags & DIRTY_CLICK && engine && onNodeClick) {
      const id = engine.clicked_node();
      if (id) onNodeClick({ id, label: engine.node_label(id) });
    }
  }

  function control(fn: (e: Engine) => void) {
    if (!engine) return;
    fn(engine);
    viewport?.requestRender();
  }
</script>

<div class="drawbox-renderer {className}" style:background={bgColor} {style}>
  {#if engine && memory}
    <CanvasViewport
      bind:this={viewport}
      {engine}
      {memory}
      interactiveLayer={interactive}
      captureInput={interactive || pannable || zoomable}
      ownTouch={pannable || zoomable}
      {onframe}
      {onresize}
    />
  {/if}
  {#if error}
    <div class="error">DrawBox: {error}</div>
  {/if}
  {#if showControls && engine}
    <div class="controls">
      <button aria-label="Zoom out" onclick={() => control((e) => e.zoom_out())}>−</button>
      <button aria-label="Zoom in" onclick={() => control((e) => e.zoom_in())}>+</button>
      <button aria-label="Fit view" onclick={() => control((e) => e.fit_view(padding))}>⤢</button>
    </div>
  {/if}
</div>

<style>
  .drawbox-renderer {
    position: relative;
    width: 100%;
    height: 100%;
    min-height: 120px;
    overflow: hidden;
  }
  .error {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    padding: 12px;
    color: #c92a2a;
    font-size: 13px;
    text-align: center;
  }
  .controls {
    position: absolute;
    right: 8px;
    bottom: 8px;
    display: flex;
    gap: 2px;
    padding: 3px;
    background: rgba(255, 255, 255, 0.92);
    border: 1px solid #e4e4ef;
    border-radius: 8px;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.08);
  }
  .controls button {
    width: 28px;
    height: 26px;
    border: none;
    border-radius: 6px;
    background: none;
    cursor: pointer;
    font-size: 15px;
  }
  .controls button:hover {
    background: #f1f0ff;
  }
</style>

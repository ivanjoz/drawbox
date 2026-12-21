<!--
  Table size picker, shown in the sidebar while the Table tool is active.
  Hover (or press and drag) over the grid to choose columns × rows like a
  word processor; releasing adds the table at the centre of the canvas.
  Larger tables: type the size below. Dragging on the canvas with the tool
  draws a table of the last chosen size.
-->
<script lang="ts">
  import type { EditorController } from '../editor.svelte';
  import { tr } from '../i18n.svelte';
  import T from './T.svelte';

  let { ctl }: { ctl: EditorController } = $props();

  const N = 10;
  /** Hovered size, 1-based `[rows, cols]`; null when the pointer is outside. */
  let hover = $state<[number, number] | null>(null);
  let gridEl: HTMLDivElement;

  function cellAt(e: PointerEvent): [number, number] {
    const r = gridEl.getBoundingClientRect();
    const clamp = (v: number) => Math.min(N, Math.max(1, Math.floor(v) + 1));
    return [clamp(((e.clientY - r.top) / r.height) * N), clamp(((e.clientX - r.left) / r.width) * N)];
  }

  function onpointerdown(e: PointerEvent) {
    gridEl.setPointerCapture(e.pointerId);
    hover = cellAt(e);
  }

  function onpointerup(e: PointerEvent) {
    if (!gridEl.hasPointerCapture(e.pointerId)) return;
    gridEl.releasePointerCapture(e.pointerId);
    const [rows, cols] = cellAt(e);
    hover = null;
    ctl.insertTable(rows, cols);
  }

  // svelte-ignore state_referenced_locally
  let rows = $state(ctl.tableDims[0]);
  // svelte-ignore state_referenced_locally
  let cols = $state(ctl.tableDims[1]);
  const clampDim = (v: number) => Math.min(50, Math.max(1, Math.round(v) || 1));
</script>

<section class="picker">
  <h3><T es="Insertar tabla" en="Insert table" /></h3>
  <div
    class="grid"
    bind:this={gridEl}
    role="grid"
    aria-label={tr({
      es: 'Tamaño de la tabla: arrastra para elegir columnas y filas',
      en: 'Table size: drag to choose columns and rows',
    })}
    tabindex="-1"
    onpointermove={(e) => (hover = cellAt(e))}
    onpointerleave={() => (hover = null)}
    {onpointerdown}
    {onpointerup}
    onpointercancel={() => (hover = null)}
  >
    {#each { length: N } as _, r (r)}
      {#each { length: N } as _, c (c)}
        <div class={['cell', { on: hover && r < hover[0] && c < hover[1] }]}></div>
      {/each}
    {/each}
  </div>
  <div class="size">
    {#if hover}
      <T es="{hover[1]} columnas × {hover[0]} filas" en="{hover[1]} columns × {hover[0]} rows" />
    {:else}
      <T es="Pasa el cursor o arrastra para elegir el tamaño" en="Hover or drag to choose the size" />
    {/if}
  </div>

  <h3><T es="Tamaño personalizado" en="Custom size" /></h3>
  <div class="custom">
    <label
      ><T es="Cols" en="Cols" />
      <input type="number" min="1" max="50" bind:value={cols} onchange={() => ctl.setTableDims(clampDim(rows), clampDim(cols))} /></label
    >
    <label
      ><T es="Filas" en="Rows" />
      <input type="number" min="1" max="50" bind:value={rows} onchange={() => ctl.setTableDims(clampDim(rows), clampDim(cols))} /></label
    >
    <button onclick={() => ctl.insertTable(clampDim(rows), clampDim(cols))}><T es="Insertar" en="Insert" /></button>
  </div>
  <p class="note">
    <T
      es="O arrastra en el lienzo para dibujar una tabla de {ctl.tableDims[1]} × {ctl.tableDims[0]}. Doble clic en una celda para escribir; Tab pasa a la siguiente."
      en="Or drag on the canvas to draw a {ctl.tableDims[1]} × {ctl.tableDims[0]} table. Double-click a cell to type; Tab moves to the next one."
    />
  </p>
</section>

<style>
  .picker {
    padding: 10px var(--sidebar-pad-right, 12px) 16px 12px;
  }
  h3 {
    margin: 4px 0 8px;
    font-size: 13px;
    font-weight: 600;
    color: var(--db-text-strong);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(10, 1fr);
    gap: 3px;
    cursor: pointer;
    touch-action: none;
    user-select: none;
  }
  .cell {
    aspect-ratio: 1;
    border: 1px solid var(--db-border-strong);
    border-radius: 3px;
    background: var(--db-surface);
  }
  .cell.on {
    background: var(--db-active-bg);
    border-color: var(--db-active-border);
  }
  .size {
    margin: 8px 0 14px;
    font-size: 12px;
    color: var(--db-text-secondary);
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  .custom {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .custom label {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--db-text-secondary);
  }
  .custom input {
    width: 40px;
    height: 26px;
    padding: 0 4px;
    border: 1px solid var(--db-border);
    border-radius: 6px;
    font: inherit;
    font-size: 12px;
  }
  .custom button {
    margin-left: auto;
    height: 26px;
    padding: 0 10px;
    border: 1px solid var(--db-active-border);
    border-radius: 6px;
    background: var(--db-active-bg);
    color: var(--db-accent-text);
    font-size: 12px;
    cursor: pointer;
  }
  .custom button:hover {
    background: var(--db-active-bg-strong);
  }
  .note {
    margin: 12px 0 0;
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--db-text-muted);
  }
</style>

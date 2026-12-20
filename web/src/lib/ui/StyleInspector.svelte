<script lang="ts">
  import type { EditorController } from '../editor.svelte';
  import {
    K_DIAMOND,
    K_EDGE,
    K_EDGE_LABEL,
    K_ELLIPSE,
    K_FREEDRAW,
    K_IMAGE,
    K_RECT,
    K_SHAPE,
    K_TEXT,
    Tool,
    hexToU32,
    u32ToHex,
  } from '../canvas/protocol';
  import Icon from './Icon.svelte';

  let { ctl }: { ctl: EditorController } = $props();

  const STROKES = ['#1e1e1e', '#e03131', '#2f9e44', '#1971c2', '#f08c00', '#6741d9', '#868e96'];
  const FILLS = ['#ffc9c9', '#b2f2bb', '#a5d8ff', '#ffec99', '#d0bfff', '#e9ecef'];
  const ALIGNS = [
    { v: 1, icon: 'alignLeft', label: 'Align left' },
    { v: 2, icon: 'alignCenter', label: 'Align center' },
    { v: 3, icon: 'alignRight', label: 'Align right' },
  ];
  const WIDTHS = [
    { v: 1, icon: 'thin', label: 'Thin' },
    { v: 2, icon: 'medium', label: 'Medium' },
    { v: 4, icon: 'bold', label: 'Bold' },
  ];
  const DASHES = [
    { v: 0, icon: 'solid', label: 'Solid' },
    { v: 1, icon: 'dashed', label: 'Dashed' },
    { v: 2, icon: 'dotted', label: 'Dotted' },
  ];
  const SLOPPY = [
    { v: 0, icon: 'clean', label: 'Clean (architectural)' },
    { v: 1, icon: 'sketchy', label: 'Sketchy' },
    { v: 2, icon: 'rough', label: 'Rough' },
  ];
  const ROUTING = [
    { v: 0, icon: 'straight', label: 'Straight' },
    { v: 1, icon: 'curved', label: 'Curved (Bézier)' },
    { v: 2, icon: 'elbow', label: 'Orthogonal (elbow)' },
  ];
  // `v` = engine EdgeKind (engine/src/state.rs).
  const HEADS = [
    { v: 0, icon: 'arrowhead', label: 'Arrow' },
    { v: 2, icon: 'triangleHead', label: 'Filled triangle' },
    { v: 1, icon: 'nohead', label: 'No arrowhead' },
  ];
  const FONT_SIZES = [
    { v: 16, label: 'S' },
    { v: 20, label: 'M' },
    { v: 28, label: 'L' },
    { v: 36, label: 'XL' },
  ];

  /** Kinds whose defaults a drawing tool edits; other tools edit every default. */
  const TOOL_KINDS: Partial<Record<number, number>> = {
    [Tool.Rect]: K_RECT,
    [Tool.Diamond]: K_DIAMOND,
    [Tool.Ellipse]: K_ELLIPSE,
    [Tool.Arrow]: K_EDGE,
    [Tool.Line]: K_EDGE,
    [Tool.Freehand]: K_FREEDRAW,
    [Tool.Text]: K_TEXT,
  };
  const ALL_KINDS = K_SHAPE | K_TEXT | K_FREEDRAW | K_EDGE | K_EDGE_LABEL;

  const s = $derived(ctl.sel);
  const none = $derived(s.count === 0);
  /** What the inspector is styling: the selection, or the active tool's defaults. */
  const kinds = $derived(none ? (TOOL_KINDS[ctl.tool] ?? ALL_KINDS) : s.kinds);
  const has = (mask: number) => (kinds & mask) !== 0;

  // Mirrors what the engine actually draws per kind (engine/src/draw.rs):
  // pictures only take corners and opacity, freehand strokes ignore
  // sloppiness, ellipses have no corners, and edges have no fill and only
  // show text once they carry a label.
  const showStroke = $derived(has(K_SHAPE | K_TEXT | K_FREEDRAW | K_EDGE));
  const showSloppy = $derived(has(K_SHAPE | K_TEXT | K_EDGE));
  const showFill = $derived(has(K_SHAPE | K_TEXT));
  const showCorners = $derived(has(K_RECT | K_DIAMOND | K_TEXT | K_IMAGE));
  const showEdgeStyle = $derived(has(K_EDGE));
  const showText = $derived(has(K_SHAPE | K_TEXT | K_EDGE_LABEL));
  // Text alignment applies to shapes and text nodes, not edge labels.
  const showTextAlign = $derived(has(K_SHAPE | K_TEXT));

  /** A row with a "transparent" swatch shows it active for alpha 0. */
  const isClear = (color: number, transparent: boolean) => transparent && (color & 0xff) === 0;

  function set(fn: (e: typeof ctl.engine) => void) {
    ctl.act(fn);
    ctl.refreshSelection();
  }
</script>

<!--
  Layout: each section has a subtitle, an optional row of color swatches, and a
  two-column property grid (label | segmented options) to keep the panel compact.
-->

<!-- A row of swatches: optional "transparent", the palette, then a custom picker. -->
{#snippet swatches(name: string, palette: string[], color: number, apply: (c: number) => void, transparent: boolean)}
  <div class="swatches">
    {#if transparent}
      <button
        class={['swatch transparent', { active: isClear(color, transparent) }]}
        title="Transparent"
        aria-label="Transparent {name}"
        onclick={() => set(() => apply(0))}
      ></button>
    {/if}
    {#each palette as c (c)}
      <button
        class={['swatch', { active: !isClear(color, transparent) && u32ToHex(color) === c }]}
        style:background={c}
        title={c}
        aria-label="{name} {c}"
        onclick={() => set(() => apply(hexToU32(c)))}
      ></button>
    {/each}
    <input
      type="color"
      class="picker"
      value={isClear(color, transparent) ? '#ffffff' : u32ToHex(color)}
      title="Custom {name} color"
      oninput={(ev) => set(() => apply(hexToU32(ev.currentTarget.value)))}
    />
  </div>
{/snippet}

<section class="inspector">
  {#if !none}<div class="title">{s.count} selected</div>{/if}

  {#if showStroke}
    <div class="section">
      <h3>Stroke</h3>
      {@render swatches('stroke', STROKES, s.strokeColor, (c) => ctl.engine.set_stroke_color(c), true)}
      <div class="props">
        <span class="prop">Width</span>
        <div class="seg">
          {#each WIDTHS as o (o.v)}
            <button class={{ active: s.strokeWidth === o.v }} title={o.label} aria-label={o.label} onclick={() => set((e) => e.set_stroke_width(o.v))}>
              <Icon name={o.icon} />
            </button>
          {/each}
        </div>

        <span class="prop">Style</span>
        <div class="seg">
          {#each DASHES as o (o.v)}
            <button class={{ active: s.strokeStyle === o.v }} title={o.label} aria-label={o.label} onclick={() => set((e) => e.set_stroke_style(o.v))}>
              <Icon name={o.icon} />
            </button>
          {/each}
        </div>

        {#if showSloppy}
          <span class="prop">Sloppy</span>
          <div class="seg">
            {#each SLOPPY as o (o.v)}
              <button class={{ active: s.sloppiness === o.v }} title={o.label} aria-label={o.label} onclick={() => set((e) => e.set_sloppiness(o.v))}>
                <Icon name={o.icon} />
              </button>
            {/each}
          </div>
        {/if}
      </div>
    </div>
  {/if}

  {#if showFill || showCorners}
    <div class="section">
      <h3>{showFill ? 'Background' : 'Shape'}</h3>
      {#if showFill}
        {@render swatches('fill', FILLS, s.fillColor, (c) => ctl.engine.set_fill_color(c), true)}
      {/if}
      {#if showCorners}
        <div class="props">
          <span class="prop">Edges</span>
          <div class="seg">
            <button class={{ active: !s.rounded }} title="Sharp" aria-label="Sharp" onclick={() => set((e) => e.set_rounded(false))}>
              <Icon name="sharp" />
            </button>
            <button class={{ active: s.rounded }} title="Rounded" aria-label="Rounded" onclick={() => set((e) => e.set_rounded(true))}>
              <Icon name="rounded" />
            </button>
          </div>
        </div>
      {/if}
    </div>
  {/if}

  {#if showEdgeStyle}
    <div class="section">
      <h3>Arrow</h3>
      <div class="props">
        <span class="prop">Routing</span>
        <div class="seg">
          {#each ROUTING as o (o.v)}
            <button class={{ active: s.routing === o.v }} title={o.label} aria-label={o.label} onclick={() => set((e) => e.set_routing(o.v))}>
              <Icon name={o.icon} />
            </button>
          {/each}
        </div>

        {#if s.edges > 0}
          <span class="prop">Head</span>
          <div class="seg">
            {#each HEADS as o (o.v)}
              <button class={{ active: s.edgeKind === o.v }} title={o.label} aria-label={o.label} onclick={() => set((e) => e.set_edge_kind(o.v))}>
                <Icon name={o.icon} />
              </button>
            {/each}
          </div>
        {/if}
      </div>
    </div>
  {/if}

  {#if showText}
    <div class="section">
      <h3>Text</h3>
      {@render swatches('text', STROKES, s.textColor, (c) => ctl.engine.set_text_color(c), false)}
      <div class="props">
        {#if showTextAlign}
          <span class="prop">Align</span>
          <div class="seg">
            {#each ALIGNS as o (o.v)}
              <button class={{ active: s.textAlign === o.v }} title={o.label} aria-label={o.label} onclick={() => set((e) => e.set_text_align(o.v))}>
                <Icon name={o.icon} />
              </button>
            {/each}
          </div>
        {/if}

        <span class="prop">Size</span>
        <div class="seg">
          {#each FONT_SIZES as o (o.v)}
            <button class={{ active: Math.round(s.fontSize) === o.v }} title="{o.v}px" onclick={() => set((e) => e.set_font_size(o.v))}>
              {o.label}
            </button>
          {/each}
        </div>
      </div>
    </div>
  {/if}

  <div class="section">
    <h3>Appearance</h3>
    <div class="props">
      <span class="prop">Opacity</span>
      <div class="range">
        <input
          type="range"
          min="0"
          max="100"
          step="5"
          value={Math.round(s.opacity * 100)}
          oninput={(ev) => set((e) => e.set_opacity(+ev.currentTarget.value / 100))}
        />
        <span class="value">{Math.round(s.opacity * 100)}%</span>
      </div>

      {#if !none}
        <span class="prop">Layer</span>
        <div class="seg">
          <button title="Send to back" aria-label="Send to back" onclick={() => set((e) => e.reorder(0))}><Icon name="toBack" /></button>
          <button title="Send backward" aria-label="Send backward" onclick={() => set((e) => e.reorder(1))}><Icon name="backward" /></button>
          <button title="Bring forward" aria-label="Bring forward" onclick={() => set((e) => e.reorder(2))}><Icon name="forward" /></button>
          <button title="Bring to front" aria-label="Bring to front" onclick={() => set((e) => e.reorder(3))}><Icon name="toFront" /></button>
        </div>

        <span class="prop">Actions</span>
        <div class="seg">
          <button title="Duplicate (Ctrl+D)" aria-label="Duplicate" onclick={() => set((e) => e.duplicate_selected())}>
            <Icon name="copy" />
          </button>
          <button class="danger" title="Delete (Del)" aria-label="Delete" onclick={() => set((e) => e.delete_selected())}>
            <Icon name="trash" />
          </button>
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  .inspector {
    padding: 10px 12px 16px;
  }
  .title {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: #8a8aa0;
    margin-bottom: 6px;
  }
  .section {
    padding: 8px 0 10px;
  }
  .section + .section {
    border-top: 1px solid #efeff5;
  }
  h3 {
    margin: 0 0 6px;
    font-size: 13px;
    font-weight: 600;
    color: #2b2b3a;
  }
  /* Every row shares a 9-column grid (transparent + 7 colours + picker at most),
     so swatches line up across Stroke / Background / Text. */
  .swatches {
    display: grid;
    grid-template-columns: repeat(9, minmax(0, 22px));
    justify-content: space-between;
    gap: 3px;
    align-items: center;
    margin-bottom: 8px;
  }
  .swatch,
  .picker {
    width: 100%;
    height: auto;
    aspect-ratio: 1;
  }
  .swatch {
    border-radius: 6px;
    border: 1px solid rgba(0, 0, 0, 0.12);
    cursor: pointer;
    padding: 0;
  }
  .swatch.active {
    outline: 2px solid #6965db;
    outline-offset: 1px;
  }
  .swatch.transparent {
    background:
      linear-gradient(45deg, #ddd 25%, transparent 25%, transparent 75%, #ddd 75%),
      linear-gradient(45deg, #ddd 25%, #fff 25%, #fff 75%, #ddd 75%);
    background-size: 8px 8px;
    background-position:
      0 0,
      4px 4px;
  }
  .picker {
    padding: 0;
    border: none;
    border-radius: 6px;
    background: conic-gradient(red, yellow, lime, aqua, blue, magenta, red);
    cursor: pointer;
    overflow: hidden;
  }
  .picker::-webkit-color-swatch-wrapper {
    padding: 0;
  }
  /* Show the rainbow "custom" affordance rather than the current color. */
  .picker::-webkit-color-swatch {
    border: none;
    opacity: 0;
  }
  .picker::-moz-color-swatch {
    border: none;
    opacity: 0;
  }
  /* Two-column property grid: label | options. */
  .props {
    display: grid;
    /* minmax(0, …) lets the options column shrink below the range input's intrinsic width. */
    grid-template-columns: 54px minmax(0, 1fr);
    column-gap: 6px;
    row-gap: 5px;
    align-items: center;
  }
  .prop {
    font-size: 12px;
    color: #666;
  }
  .seg {
    display: flex;
    gap: 3px;
  }
  .seg button {
    flex: 1;
    min-width: 0;
    height: 26px;
    display: grid;
    place-items: center;
    border: 1px solid #e4e4ef;
    border-radius: 6px;
    background: #fff;
    color: #333;
    font-size: 11px;
    cursor: pointer;
    padding: 0;
  }
  .seg button:hover {
    background: #f5f5ff;
  }
  .seg button.active {
    background: #e0dfff;
    border-color: #c5c3ff;
    color: #4a47b1;
  }
  .seg button.danger:hover {
    background: #fff0f0;
    color: #e03131;
  }
  .range {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .range input[type='range'] {
    flex: 1;
    min-width: 0;
    accent-color: #6965db;
  }
  .value {
    font-size: 11px;
    color: #888;
    width: 30px;
    text-align: right;
  }
</style>

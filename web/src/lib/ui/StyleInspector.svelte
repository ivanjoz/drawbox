<script lang="ts" module>
  import type { EditorController } from '../editor.svelte';
  import {
    K_DIAMOND,
    K_EDGE,
    K_EDGE_LABEL,
    K_ELLIPSE,
    K_FREEDRAW,
    K_ICON,
    K_IMAGE,
    K_POLYGON,
    K_RECT,
    K_SHAPE,
    K_TABLE,
    K_TEXT,
    Tool,
  } from '../canvas/protocol';

  /** Groups of sections, one per tab of the mobile toolbar ('other' = table, arrow, appearance). */
  export type InspectorTab = 'stroke' | 'fill' | 'text' | 'other';

  /** Kinds whose defaults a drawing tool edits; other tools edit every default. */
  const TOOL_KINDS: Partial<Record<number, number>> = {
    [Tool.Rect]: K_RECT,
    [Tool.Diamond]: K_DIAMOND,
    [Tool.Ellipse]: K_ELLIPSE,
    [Tool.Polygon]: K_POLYGON,
    [Tool.Arrow]: K_EDGE,
    [Tool.Line]: K_EDGE,
    [Tool.Freehand]: K_FREEDRAW,
    [Tool.Shape]: K_SHAPE | K_EDGE,
    [Tool.Text]: K_TEXT,
  };
  const ALL_KINDS = K_SHAPE | K_TEXT | K_FREEDRAW | K_EDGE | K_EDGE_LABEL;
  const LINES = K_SHAPE | K_TEXT | K_FREEDRAW | K_EDGE | K_TABLE;

  /**
   * Which inspector sections apply to the selection, or with nothing selected
   * to the active tool's defaults. Reactive when read inside `$derived`.
   *
   * Mirrors what the engine actually draws per kind (engine/src/draw.rs):
   * pictures only take corners and opacity, icons only a colour (the
   * stroke's) and a caption, freehand strokes ignore sloppiness, ellipses and
   * tables have no corners, and edges have no fill and only show text once
   * they carry a label.
   */
  export function inspectorView(ctl: EditorController) {
    const none = ctl.sel.count === 0;
    const kinds = none ? (TOOL_KINDS[ctl.tool] ?? ALL_KINDS) : ctl.sel.kinds;
    const has = (mask: number) => (kinds & mask) !== 0;
    return {
      none,
      stroke: has(LINES | K_ICON),
      strokeLine: has(LINES),
      sloppy: has(K_SHAPE | K_TEXT | K_EDGE | K_TABLE),
      fill: has(K_SHAPE | K_TEXT | K_TABLE),
      corners: has(K_RECT | K_DIAMOND | K_TEXT | K_IMAGE),
      edgeStyle: has(K_EDGE),
      text: has(K_SHAPE | K_TEXT | K_EDGE_LABEL | K_TABLE | K_ICON),
      // Text alignment applies to shapes, tables and text nodes, not edge labels or captions.
      textAlign: has(K_SHAPE | K_TEXT | K_TABLE),
      table: !none && has(K_TABLE),
    };
  }
</script>

<script lang="ts">
  import { hexToU32, u32ToHex } from '../canvas/protocol';
  import { tr } from '../i18n.svelte';
  import { theme } from '../theme.svelte';
  import { displayHex, paletteFor } from '../canvas/themeColors';
  import ColorPicker,{ COLOR_NAMES, type ColorName } from './ColorPicker.svelte';
  import Icon from './Icon.svelte';
  import T from './T.svelte';

  /** `tab`: show only that group of sections (mobile toolbar); every section by default. */
  let { ctl, tab }: { ctl: EditorController; tab?: InspectorTab } = $props();
  const shows = (t: InspectorTab) => !tab || tab === t;

  const STROKES = ['#1e1e1e', '#e03131', '#2f9e44', '#1971c2', '#f08c00', '#6741d9', '#868e96'];
  const FILLS = ['#ffc9c9', '#b2f2bb', '#a5d8ff', '#ffec99', '#ffd8a8', '#d0bfff', '#e9ecef'];
  const ALIGNS = [
    { v: 1, icon: 'alignLeft', label: { es: 'Alinear a la izquierda', en: 'Align left' } },
    { v: 2, icon: 'alignCenter', label: { es: 'Centrar', en: 'Align center' } },
    { v: 3, icon: 'alignRight', label: { es: 'Alinear a la derecha', en: 'Align right' } },
  ];
  const WIDTHS = [
    { v: 1, icon: 'thin', label: { es: 'Delgado', en: 'Thin' } },
    { v: 2, icon: 'medium', label: { es: 'Medio', en: 'Medium' } },
    { v: 4, icon: 'bold', label: { es: 'Grueso', en: 'Bold' } },
  ];
  const DASHES = [
    { v: 0, icon: 'solid', label: { es: 'Continuo', en: 'Solid' } },
    { v: 1, icon: 'dashed', label: { es: 'Discontinuo', en: 'Dashed' } },
    { v: 2, icon: 'dotted', label: { es: 'Punteado', en: 'Dotted' } },
  ];
  const SLOPPY = [
    { v: 0, icon: 'clean', label: { es: 'Limpio (arquitectónico)', en: 'Clean (architectural)' } },
    { v: 1, icon: 'sketchy', label: { es: 'Boceto', en: 'Sketchy' } },
    { v: 2, icon: 'rough', label: { es: 'Áspero', en: 'Rough' } },
  ];
  const ROUTING = [
    { v: 0, icon: 'straight', label: { es: 'Recta', en: 'Straight' } },
    { v: 1, icon: 'curved', label: { es: 'Curva (Bézier)', en: 'Curved (Bézier)' } },
    { v: 2, icon: 'elbow', label: { es: 'Ortogonal (codo)', en: 'Orthogonal (elbow)' } },
  ];
  // `v` = engine EdgeKind (engine/src/state.rs).
  const HEADS = [
    { v: 0, icon: 'arrowhead', label: { es: 'Flecha', en: 'Arrow' } },
    { v: 2, icon: 'triangleHead', label: { es: 'Triángulo relleno', en: 'Filled triangle' } },
    { v: 1, icon: 'nohead', label: { es: 'Sin punta', en: 'No arrowhead' } },
  ];
  const FONT_SIZES = [
    { v: 16, label: 'S' },
    { v: 20, label: 'M' },
    { v: 28, label: 'L' },
    { v: 36, label: 'XL' },
  ];

  const s = $derived(ctl.sel);
  /** What the inspector is styling: the selection, or the active tool's defaults. */
  const view = $derived(inspectorView(ctl));
  const none = $derived(view.none);
  const showStroke = $derived(view.stroke && shows('stroke'));
  const showStrokeLine = $derived(view.strokeLine);
  const showSloppy = $derived(view.sloppy);
  const showFill = $derived(view.fill && shows('fill'));
  const showCorners = $derived(view.corners && shows('fill'));
  const showEdgeStyle = $derived(view.edgeStyle && shows('other'));
  const showText = $derived(view.text && shows('text'));
  const showTextAlign = $derived(view.textAlign);
  const showTable = $derived(view.table && shows('other'));
  const showAppearance = $derived(shows('other'));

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
{#snippet swatches(name: ColorName, palette: string[], color: number, apply: (c: number) => void, transparent: boolean)}
  <div class="swatches">
    {#if transparent}
      <button
        class={['swatch transparent', { active: isClear(color, transparent) }]}
        title={tr({ es: 'Transparente', en: 'Transparent' })}
        aria-label="{tr({ es: 'Transparente', en: 'Transparent' })} {tr(COLOR_NAMES[name])}"
        onclick={() => set(() => apply(0))}
      ></button>
    {/if}
    {#each palette as c (c)}
      <button
        class={['swatch', { active: !isClear(color, transparent) && u32ToHex(color) === c }]}
        style:background={displayHex(paletteFor(theme.mode), c)}
        title={c}
        aria-label="{tr(COLOR_NAMES[name])} {c}"
        onclick={() => set(() => apply(hexToU32(c)))}
      ></button>
    {/each}
    <ColorPicker
      {name}
      {color}
      {transparent}
      active={!isClear(color, transparent) && !palette.includes(u32ToHex(color))}
      defaultShade={name === 'fill' ? 1 : 4}
      pick={(c) => set(() => apply(c))}
    />
  </div>
{/snippet}

<section class="inspector">
  {#if showStroke}
    <div class="section">
      <h3>{#if showStrokeLine}<T es="Trazo" en="Stroke" />{:else}<T es="Color" en="Color" />{/if}</h3>
      {@render swatches('stroke', STROKES, s.strokeColor, (c) => ctl.engine.set_stroke_color(c), showStrokeLine)}
      {#if showStrokeLine}
      <div class="props">
        <span class="prop"><T es="Grosor" en="Width" /></span>
        <div class="seg">
          {#each WIDTHS as o (o.v)}
            <button class={{ active: s.strokeWidth === o.v }} title={tr(o.label)} aria-label={tr(o.label)} onclick={() => set((e) => e.set_stroke_width(o.v))}>
              <Icon name={o.icon} />
            </button>
          {/each}
        </div>

        <span class="prop"><T es="Estilo" en="Style" /></span>
        <div class="seg">
          {#each DASHES as o (o.v)}
            <button class={{ active: s.strokeStyle === o.v }} title={tr(o.label)} aria-label={tr(o.label)} onclick={() => set((e) => e.set_stroke_style(o.v))}>
              <Icon name={o.icon} />
            </button>
          {/each}
        </div>

        {#if showSloppy}
          <span class="prop"><T es="Trazo" en="Sloppy" /></span>
          <div class="seg">
            {#each SLOPPY as o (o.v)}
              <button class={{ active: s.sloppiness === o.v }} title={tr(o.label)} aria-label={tr(o.label)} onclick={() => set((e) => e.set_sloppiness(o.v))}>
                <Icon name={o.icon} />
              </button>
            {/each}
          </div>
        {/if}
      </div>
      {/if}
    </div>
  {/if}

  {#if showTable}
    <div class="section">
      <h3><T es="Tabla" en="Table" />{#if s.tableCols}<span class="dims">{s.tableCols} × {s.tableRows}</span>{/if}</h3>
      <div class="props">
        <span class="prop"><T es="Columnas" en="Columns" /></span>
        <div class="seg">
          <button title={tr({ es: 'Quitar última columna', en: 'Remove last column' })} aria-label={tr({ es: 'Quitar columna', en: 'Remove column' })} disabled={s.tableCols === 1} onclick={() => set((e) => e.table_remove_column())}>
            <Icon name="minus" />
          </button>
          <button title={tr({ es: 'Agregar columna', en: 'Add column' })} aria-label={tr({ es: 'Agregar columna', en: 'Add column' })} onclick={() => set((e) => e.table_add_column())}><Icon name="plus" /></button>
        </div>
        <span class="prop"><T es="Filas" en="Rows" /></span>
        <div class="seg">
          <button title={tr({ es: 'Quitar última fila', en: 'Remove last row' })} aria-label={tr({ es: 'Quitar fila', en: 'Remove row' })} disabled={s.tableRows === 1} onclick={() => set((e) => e.table_remove_row())}>
            <Icon name="minus" />
          </button>
          <button title={tr({ es: 'Agregar fila', en: 'Add row' })} aria-label={tr({ es: 'Agregar fila', en: 'Add row' })} onclick={() => set((e) => e.table_add_row())}><Icon name="plus" /></button>
        </div>
      </div>
    </div>
  {/if}

  {#if showFill || showCorners}
    <div class="section">
      <h3>{#if showFill}<T es="Fondo" en="Background" />{:else}<T es="Forma" en="Shape" />{/if}</h3>
      {#if showFill}
        {@render swatches('fill', FILLS, s.fillColor, (c) => ctl.engine.set_fill_color(c), true)}
      {/if}
      {#if showCorners}
        <div class="props">
          <span class="prop"><T es="Bordes" en="Edges" /></span>
          <div class="seg">
            <button class={{ active: !s.rounded }} title={tr({ es: 'Rectos', en: 'Sharp' })} aria-label={tr({ es: 'Rectos', en: 'Sharp' })} onclick={() => set((e) => e.set_rounded(false))}>
              <Icon name="sharp" />
            </button>
            <button class={{ active: s.rounded }} title={tr({ es: 'Redondeados', en: 'Rounded' })} aria-label={tr({ es: 'Redondeados', en: 'Rounded' })} onclick={() => set((e) => e.set_rounded(true))}>
              <Icon name="rounded" />
            </button>
          </div>
        </div>
      {/if}
    </div>
  {/if}

  {#if showEdgeStyle}
    <div class="section">
      <h3><T es="Flecha" en="Arrow" /></h3>
      <div class="props">
        <span class="prop"><T es="Ruta" en="Routing" /></span>
        <div class="seg">
          {#each ROUTING as o (o.v)}
            <button class={{ active: s.routing === o.v }} title={tr(o.label)} aria-label={tr(o.label)} onclick={() => set((e) => e.set_routing(o.v))}>
              <Icon name={o.icon} />
            </button>
          {/each}
        </div>

        {#if s.edges > 0}
          <span class="prop"><T es="Punta" en="Head" /></span>
          <div class="seg">
            {#each HEADS as o (o.v)}
              <button class={{ active: s.edgeKind === o.v }} title={tr(o.label)} aria-label={tr(o.label)} onclick={() => set((e) => e.set_edge_kind(o.v))}>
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
      <h3><T es="Texto" en="Text" /></h3>
      {@render swatches('text', STROKES, s.textColor, (c) => ctl.engine.set_text_color(c), false)}
      <div class="props">
        {#if showTextAlign}
          <span class="prop"><T es="Alinear" en="Align" /></span>
          <div class="seg">
            {#each ALIGNS as o (o.v)}
              <button class={{ active: s.textAlign === o.v }} title={tr(o.label)} aria-label={tr(o.label)} onclick={() => set((e) => e.set_text_align(o.v))}>
                <Icon name={o.icon} />
              </button>
            {/each}
          </div>
        {/if}

        <span class="prop"><T es="Tamaño" en="Size" /></span>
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

  {#if showAppearance}
  <div class="section">
    <h3><T es="Apariencia" en="Appearance" /></h3>
    <div class="props">
      <span class="prop"><T es="Opacidad" en="Opacity" /></span>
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
        <span class="prop"><T es="Capa" en="Layer" /></span>
        <div class="seg">
          <button title={tr({ es: 'Enviar al fondo', en: 'Send to back' })} aria-label={tr({ es: 'Enviar al fondo', en: 'Send to back' })} onclick={() => set((e) => e.reorder(0))}><Icon name="toBack" /></button>
          <button title={tr({ es: 'Enviar atrás', en: 'Send backward' })} aria-label={tr({ es: 'Enviar atrás', en: 'Send backward' })} onclick={() => set((e) => e.reorder(1))}><Icon name="backward" /></button>
          <button title={tr({ es: 'Traer adelante', en: 'Bring forward' })} aria-label={tr({ es: 'Traer adelante', en: 'Bring forward' })} onclick={() => set((e) => e.reorder(2))}><Icon name="forward" /></button>
          <button title={tr({ es: 'Traer al frente', en: 'Bring to front' })} aria-label={tr({ es: 'Traer al frente', en: 'Bring to front' })} onclick={() => set((e) => e.reorder(3))}><Icon name="toFront" /></button>
        </div>

        <span class="prop"><T es="Acciones" en="Actions" /></span>
        <div class="seg">
          <button title={tr({ es: 'Duplicar (Ctrl+D)', en: 'Duplicate (Ctrl+D)' })} aria-label={tr({ es: 'Duplicar', en: 'Duplicate' })} onclick={() => set((e) => e.duplicate_selected())}>
            <Icon name="copy" />
          </button>
          <button class="danger" title={tr({ es: 'Eliminar (Supr)', en: 'Delete (Del)' })} aria-label={tr({ es: 'Eliminar', en: 'Delete' })} onclick={() => set((e) => e.delete_selected())}>
            <Icon name="trash" />
          </button>
        </div>
      {/if}
    </div>
  </div>
  {/if}
</section>

<style>
  .inspector {
    padding: 10px var(--sidebar-pad-right, 12px) 16px 12px;
  }
  .section {
    padding: 8px 0 10px;
  }
  .section + .section {
    border-top: 1px solid var(--db-divider);
  }
  h3 {
    margin: 0 0 6px;
    font-size: 13px;
    font-weight: 600;
    color: var(--db-text-strong);
  }
  /* Every row shares a 9-column grid (transparent + 7 colours + picker at most),
     so swatches line up across Stroke / Background / Text. */
  .swatches {
    display: grid;
    grid-template-columns: repeat(9, minmax(0, var(--swatch-size, 22px)));
    justify-content: space-between;
    gap: 3px;
    align-items: center;
    margin-bottom: 8px;
  }
  .swatch {
    width: 100%;
    height: auto;
    aspect-ratio: 1;
  }
  .swatch {
    border-radius: 6px;
    border: 1px solid var(--db-swatch-ring);
    cursor: pointer;
    padding: 0;
  }
  .swatch.active {
    outline: 2px solid var(--db-accent);
    outline-offset: 1px;
  }
  .swatch.transparent {
    background:
      linear-gradient(45deg, var(--db-checker) 25%, transparent 25%, transparent 75%, var(--db-checker) 75%),
      linear-gradient(45deg, var(--db-checker) 25%, var(--db-checker-light) 25%, var(--db-checker-light) 75%, var(--db-checker) 75%);
    background-size: 8px 8px;
    background-position:
      0 0,
      4px 4px;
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
    color: var(--db-text-secondary);
  }
  .seg {
    display: flex;
    gap: 3px;
  }
  .seg button {
    flex: 1;
    min-width: 0;
    height: var(--seg-height, 26px);
    display: grid;
    place-items: center;
    border: 1px solid var(--db-border);
    border-radius: 6px;
    background: var(--db-surface);
    color: var(--db-text);
    font-size: 11px;
    cursor: pointer;
    padding: 0;
  }
  .seg button:hover {
    background: var(--db-hover-soft);
  }
  .seg button.active {
    background: var(--db-active-bg);
    border-color: var(--db-active-border);
    color: var(--db-accent-text);
  }
  .seg button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .dims {
    margin-left: 6px;
    font-weight: 400;
    font-size: 12px;
    color: var(--db-text-muted);
  }
  .seg button.danger:hover {
    background: var(--db-danger-bg);
    color: var(--db-danger);
  }
  .range {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .range input[type='range'] {
    flex: 1;
    min-width: 0;
    accent-color: var(--db-accent);
  }
  .value {
    font-size: 11px;
    color: var(--db-text-muted);
    width: 30px;
    text-align: right;
  }
</style>

<!--
  Palette popover in the style of Excalidraw: a 5×3 grid of colour families
  (plus transparent / white / black) and a row with the five shades of the
  active family. The grid shows every family at the active shade, so picking
  a lighter shade then another family keeps the same lightness.

  Keyboard while open: q…b pick a grid cell, Shift+1…5 pick a shade, Escape closes.
-->
<script module lang="ts">
  import type { Text } from '../i18n.svelte';

  /** What a picker colours, as shown in its labels. */
  export const COLOR_NAMES = {
    stroke: { es: 'trazo', en: 'stroke' },
    fill: { es: 'fondo', en: 'fill' },
    text: { es: 'texto', en: 'text' },
  } satisfies Record<string, Text>;
  export type ColorName = keyof typeof COLOR_NAMES;

  type Cell =
    | { kind: 'transparent'; key: string; label: Text }
    | { kind: 'single'; key: string; label: Text; hex: string }
    | { kind: 'family'; key: string; label: Text; shades: string[] };

  // Open Color, shades 0/2/4/6/8 (bronze is Excalidraw's own ramp).
  const GRID: Cell[] = [
    { kind: 'transparent', key: 'q', label: { es: 'Transparente', en: 'Transparent' } },
    { kind: 'single', key: 'w', label: { es: 'Blanco', en: 'White' }, hex: '#ffffff' },
    { kind: 'family', key: 'e', label: { es: 'Gris', en: 'Gray' }, shades: ['#f8f9fa', '#e9ecef', '#ced4da', '#868e96', '#343a40'] },
    { kind: 'single', key: 'r', label: { es: 'Negro', en: 'Black' }, hex: '#1e1e1e' },
    { kind: 'family', key: 't', label: { es: 'Bronce', en: 'Bronze' }, shades: ['#f8f1ee', '#eaddd7', '#d2bab0', '#a18072', '#846358'] },
    { kind: 'family', key: 'a', label: { es: 'Cian', en: 'Cyan' }, shades: ['#e3fafc', '#99e9f2', '#3bc9db', '#15aabf', '#0c8599'] },
    { kind: 'family', key: 's', label: { es: 'Azul', en: 'Blue' }, shades: ['#e7f5ff', '#a5d8ff', '#4dabf7', '#228be6', '#1971c2'] },
    { kind: 'family', key: 'd', label: { es: 'Violeta', en: 'Violet' }, shades: ['#f3f0ff', '#d0bfff', '#9775fa', '#7950f2', '#6741d9'] },
    { kind: 'family', key: 'f', label: { es: 'Uva', en: 'Grape' }, shades: ['#f8f0fc', '#eebefa', '#da77f2', '#be4bdb', '#9c36b5'] },
    { kind: 'family', key: 'g', label: { es: 'Rosa', en: 'Pink' }, shades: ['#fff0f6', '#fcc2d7', '#f783ac', '#e64980', '#c2255c'] },
    { kind: 'family', key: 'z', label: { es: 'Verde', en: 'Green' }, shades: ['#ebfbee', '#b2f2bb', '#69db7c', '#40c057', '#2f9e44'] },
    { kind: 'family', key: 'x', label: { es: 'Verde azulado', en: 'Teal' }, shades: ['#e6fcf5', '#96f2d7', '#38d9a9', '#12b886', '#099268'] },
    { kind: 'family', key: 'c', label: { es: 'Amarillo', en: 'Yellow' }, shades: ['#fff9db', '#ffec99', '#ffd43b', '#fab005', '#f08c00'] },
    { kind: 'family', key: 'v', label: { es: 'Naranja', en: 'Orange' }, shades: ['#fff4e6', '#ffd8a8', '#ffa94d', '#fd7e14', '#e8590c'] },
    { kind: 'family', key: 'b', label: { es: 'Rojo', en: 'Red' }, shades: ['#fff5f5', '#ffc9c9', '#ff8787', '#fa5252', '#e03131'] },
  ];

  /** Family and shade index of a palette colour, if it is one. */
  function locate(hex: string | null) {
    if (!hex) return null;
    for (const cell of GRID) {
      if (cell.kind !== 'family') continue;
      const index = cell.shades.indexOf(hex);
      if (index >= 0) return { cell, index };
    }
    return null;
  }

  /** Dark text on light swatches, light text on dark ones. Same luma cut-off
      the engine uses to flip a shape's text to white (`readable_text`, lib.rs). */
  function labelColor(hex: string) {
    const n = parseInt(hex.slice(1), 16);
    const lum = 0.299 * ((n >> 16) & 255) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255);
    return lum >= 160 ? 'rgba(0,0,0,0.55)' : 'rgba(255,255,255,0.85)';
  }
</script>

<script lang="ts">
  import { tick } from 'svelte';
  import { hexToU32, u32ToHex } from '../canvas/protocol';
  import { tr } from '../i18n.svelte';
  import { theme } from '../theme.svelte';
  import { displayHex, paletteFor } from '../canvas/themeColors';
  import T from './T.svelte';

  let {
    name,
    color,
    transparent,
    active,
    defaultShade,
    pick,
  }: {
    name: ColorName;
    /** Current colour, 0xRRGGBBAA. */
    color: number;
    /** Whether "transparent" (alpha 0) is a valid choice. */
    transparent: boolean;
    /** Highlight the trigger (the colour is not one of the quick swatches). */
    active: boolean;
    /** Shade the grid shows when the colour is not a palette shade (0..4). */
    defaultShade: number;
    pick: (c: number) => void;
  } = $props();

  let open = $state(false);
  let trigger = $state<HTMLButtonElement>();
  let pop = $state<HTMLDivElement>();
  let pos = $state({ left: 0, top: 0, arrow: 16 });

  const moreLabel = $derived(
    tr({ es: `Más colores de ${tr(COLOR_NAMES[name])}`, en: `More ${tr(COLOR_NAMES[name])} colors` }),
  );
  const clear = $derived(transparent && (color & 0xff) === 0);
  const hex = $derived(clear ? null : u32ToHex(color));
  const found = $derived(locate(hex));
  const shade = $derived(found ? found.index : defaultShade);

  /** A stored colour as the canvas shows it in the current theme. */
  const show = (c: string) => displayHex(paletteFor(theme.mode), c);

  const cellHex = (cell: Cell) =>
    cell.kind === 'family' ? cell.shades[shade] : cell.kind === 'single' ? cell.hex : null;

  function isActive(cell: Cell) {
    if (cell.kind === 'transparent') return clear;
    if (cell.kind === 'single') return hex === cell.hex;
    return found?.cell === cell;
  }

  function choose(cell: Cell) {
    if (cell.kind === 'transparent') {
      if (transparent) pick(0);
    } else {
      pick(hexToU32(cellHex(cell)!));
    }
  }

  function chooseShade(i: number) {
    if (found) pick(hexToU32(found.cell.shades[i]));
  }

  /** Place the popover to the right of the trigger, kept inside the viewport. */
  function place() {
    if (!trigger || !pop) return;
    const r = trigger.getBoundingClientRect();
    const h = pop.offsetHeight;
    const top = Math.max(8, Math.min(r.top - 18, window.innerHeight - h - 8));
    const left = Math.min(r.right + 12, window.innerWidth - pop.offsetWidth - 8);
    pos = { left, top, arrow: r.top + r.height / 2 - top };
  }

  async function toggle() {
    open = !open;
    if (open) {
      await tick();
      place();
    }
  }

  $effect(() => {
    if (!open) return;
    const onDown = (e: PointerEvent) => {
      const t = e.target as Node;
      if (!pop?.contains(t) && !trigger?.contains(t)) open = false;
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      let handled = true;
      if (e.key === 'Escape') {
        open = false;
        trigger?.focus();
      } else if (e.shiftKey && /^Digit[1-5]$/.test(e.code)) {
        chooseShade(+e.code.slice(5) - 1);
      } else {
        const cell = !e.shiftKey && GRID.find((c) => c.key === e.key.toLowerCase());
        if (cell) choose(cell);
        else handled = false;
      }
      // Keep the editor's tool shortcuts (r, d, …) from also firing.
      if (handled) {
        e.preventDefault();
        e.stopPropagation();
      }
    };
    window.addEventListener('pointerdown', onDown, true);
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('resize', place);
    window.addEventListener('scroll', place, true);
    return () => {
      window.removeEventListener('pointerdown', onDown, true);
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('resize', place);
      window.removeEventListener('scroll', place, true);
    };
  });
</script>

<span class="wrap">
  <button
    bind:this={trigger}
    class={['trigger', { active, open }]}
    title={moreLabel}
    aria-label={moreLabel}
    aria-haspopup="dialog"
    aria-expanded={open}
    onclick={toggle}
  >
    {#if active && hex}<span class="current" style:background={show(hex)}></span>{/if}
  </button>

  {#if open}
    <div
      bind:this={pop}
      class="popover"
      role="dialog"
      aria-label={tr({ es: `Colores de ${tr(COLOR_NAMES[name])}`, en: `${tr(COLOR_NAMES[name])} colors` })}
      style:left="{pos.left}px"
      style:top="{pos.top}px"
      style:--arrow="{pos.arrow}px"
    >
      <h4><T es="Colores" en="Colors" /></h4>
      <div class="grid">
        {#each GRID as cell (cell.key)}
          {#if cell.kind === 'transparent' && !transparent}
            <span class="cell placeholder"></span>
          {:else}
            <button
              class={['cell', { transparent: cell.kind === 'transparent', light: cellHex(cell) === '#ffffff', active: isActive(cell) }]}
              style:background={cellHex(cell) && show(cellHex(cell)!)}
              title="{tr(cell.label)} ({cell.key.toUpperCase()})"
              aria-label="{tr(COLOR_NAMES[name])} {tr(cell.label)}"
              onclick={() => choose(cell)}
            >
              <span class="key" style:color={labelColor(show(cellHex(cell) ?? '#ffffff'))}>{cell.key}</span>
            </button>
          {/if}
        {/each}
      </div>

      <h4><T es="Tonos" en="Shades" /></h4>
      {#if found}
        <div class="grid">
          {#each found.cell.shades as c, i (c)}
            <button
              class={['cell', { active: i === found.index }]}
              style:background={show(c)}
              title="{tr({ es: 'Tono', en: 'Shade' })} {i + 1} (Shift+{i + 1})"
              aria-label="{tr(COLOR_NAMES[name])} {tr(found.cell.label)} {tr({ es: 'tono', en: 'shade' })} {i + 1}"
              onclick={() => chooseShade(i)}
            >
              <span class="key" style:color={labelColor(show(c))}>⇧{i + 1}</span>
            </button>
          {/each}
        </div>
      {:else}
        <p class="note"><T es="No hay tonos disponibles para este color" en="No shades available for this color" /></p>
      {/if}
    </div>
  {/if}
</span>

<style>
  .wrap {
    display: block;
    width: 100%;
    aspect-ratio: 1;
  }
  .trigger {
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    padding: 0;
    border: none;
    border-radius: 6px;
    background: conic-gradient(red, yellow, lime, aqua, blue, magenta, red);
    cursor: pointer;
  }
  .trigger.active,
  .trigger.open {
    outline: 2px solid var(--db-accent);
    outline-offset: 1px;
  }
  .current {
    width: 55%;
    height: 55%;
    border-radius: 4px;
    border: 2px solid var(--db-surface);
    box-shadow: 0 0 0 1px var(--db-swatch-ring);
  }

  .popover {
    position: fixed;
    z-index: 50;
    width: 186px;
    padding: 12px 14px 14px;
    background: var(--db-surface);
    border: 1px solid var(--db-border);
    border-radius: 10px;
    box-shadow:
      0 8px 24px rgba(30, 30, 60, 0.12),
      0 1px 3px rgba(30, 30, 60, 0.08);
  }
  /* Notch pointing back at the trigger. */
  .popover::before {
    content: '';
    position: absolute;
    left: -6px;
    top: calc(var(--arrow) - 6px);
    width: 10px;
    height: 10px;
    background: var(--db-surface);
    border-left: 1px solid var(--db-border);
    border-bottom: 1px solid var(--db-border);
    transform: rotate(45deg);
  }
  h4 {
    margin: 0 0 6px;
    font-size: 12px;
    font-weight: 500;
    color: var(--db-text);
  }
  .grid + h4 {
    margin-top: 12px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 5px;
  }
  .cell {
    position: relative;
    aspect-ratio: 1;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 6px;
    cursor: pointer;
  }
  .cell:hover {
    box-shadow: 0 0 0 1px var(--db-swatch-ring-strong);
  }
  .cell.light {
    border-color: var(--db-border-strong);
  }
  .cell.active {
    outline: 2px solid var(--db-accent);
    outline-offset: 1px;
  }
  .cell.transparent {
    border-color: var(--db-border-strong);
    background:
      linear-gradient(45deg, var(--db-checker) 25%, transparent 25%, transparent 75%, var(--db-checker) 75%),
      linear-gradient(45deg, var(--db-checker) 25%, var(--db-checker-light) 25%, var(--db-checker-light) 75%, var(--db-checker) 75%);
    background-size: 8px 8px;
    background-position:
      0 0,
      4px 4px;
  }
  .key {
    position: absolute;
    right: 3px;
    bottom: 1px;
    font-size: 9px;
    line-height: 1;
    pointer-events: none;
  }
  .note {
    margin: 0;
    font-size: 11.5px;
    color: var(--db-text-muted);
  }
</style>

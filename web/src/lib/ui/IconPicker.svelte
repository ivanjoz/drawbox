<!--
  Icon library, shown in the sidebar while the Icons tool is active: a search
  box over the built-in catalog (offline) and, for queries of 2+ letters,
  matching icons from the Iconify API. Click an icon to add it at the centre
  of the canvas, or drag it onto the canvas to drop it there.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import type { EditorController } from '../editor.svelte';
  import { CATALOG } from '../icons/catalog';
  import { ICON_DRAG_TYPE, matches, normalize, searchIconify, type IconDef } from '../iconify';
  import { tr } from '../i18n.svelte';
  import Icon from './Icon.svelte';
  import T from './T.svelte';

  /** `autofocus`: focus the search box on open (off on touch, where it would raise the keyboard). */
  let { ctl, autofocus = true }: { ctl: EditorController; autofocus?: boolean } = $props();

  /** Spanish names of the catalog's categories (catalog.ts is generated, in English). */
  const CATEGORY_ES: Record<string, string> = {
    People: 'Personas',
    Devices: 'Dispositivos',
    'Servers & data': 'Servidores y datos',
    'Cloud & network': 'Nube y red',
    Security: 'Seguridad',
    Communication: 'Comunicación',
    Business: 'Negocio',
    Software: 'Software',
    Brands: 'Marcas',
  };
  const categoryTitle = (title: string) => tr({ es: CATEGORY_ES[title] ?? title, en: title });

  let input: HTMLInputElement;
  const ALL = CATALOG.flatMap((c) => c.icons);

  const query = $derived(normalize(ctl.iconQuery));
  const local = $derived(query ? ALL.filter((i) => matches(i, query)) : []);
  let online = $state<IconDef[]>([]);
  let status = $state<'idle' | 'loading' | 'error'>('idle');

  // Debounced online search; a newer query aborts the previous request.
  $effect(() => {
    const q = query;
    online = [];
    if (q.length < 2) {
      status = 'idle';
      return;
    }
    status = 'loading';
    const ctrl = new AbortController();
    const timer = setTimeout(() => {
      searchIconify(q, ctrl.signal)
        .then((found) => {
          const builtIn = new Set(ALL.filter((i) => matches(i, q)).map((i) => i.id));
          online = found.filter((i) => !builtIn.has(i.id));
          status = 'idle';
        })
        .catch(() => {
          if (!ctrl.signal.aborted) status = 'error';
        });
    }, 300);
    return () => {
      clearTimeout(timer);
      ctrl.abort();
    };
  });

  function ondragstart(e: DragEvent, icon: IconDef) {
    if (!e.dataTransfer) return;
    e.dataTransfer.setData(ICON_DRAG_TYPE, JSON.stringify(icon));
    e.dataTransfer.effectAllowed = 'copy';
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      if (ctl.iconQuery) ctl.iconQuery = '';
      else input.blur();
    } else if (e.key === 'Enter') {
      const first = local[0] ?? online[0];
      if (first) ctl.insertIcon(first);
    }
  }

  onMount(() => {
    if (autofocus) input.focus();
  });
</script>

{#snippet grid(icons: IconDef[])}
  <div class="grid">
    {#each icons as icon (icon.id)}
      <button
        class="icon"
        title="{icon.label} ({icon.id})"
        aria-label={tr({ es: `Agregar icono ${icon.label}`, en: `Add ${icon.label} icon` })}
        draggable="true"
        ondragstart={(e) => ondragstart(e, icon)}
        onclick={() => ctl.insertIcon(icon)}
      >
        <svg viewBox="0 0 {icon.width} {icon.height}" width="26" height="26" aria-hidden="true">{@html icon.body}</svg>
      </button>
    {/each}
  </div>
{/snippet}

<section class="picker">
  <label class="search">
    <Icon name="search" size={15} />
    <input
      bind:this={input}
      bind:value={ctl.iconQuery}
      type="search"
      placeholder={tr({ es: 'Buscar iconos (usuario, base de datos…)', en: 'Search icons (user, database…)' })}
      aria-label={tr({ es: 'Buscar iconos', en: 'Search icons' })}
      spellcheck="false"
      {onkeydown}
    />
  </label>

  <div class="results">
    {#if !query}
      {#each CATALOG as cat (cat.title)}
        <h3>{categoryTitle(cat.title)}</h3>
        {@render grid(cat.icons)}
      {/each}
    {:else}
      {#if local.length}
        <h3><T es="Integrados" en="Built-in" /></h3>
        {@render grid(local)}
      {/if}
      {#if online.length}
        <h3><T es="De Iconify" en="From Iconify" /></h3>
        {@render grid(online)}
      {/if}
      {#if status === 'loading'}
        <p class="note"><T es="Buscando en Iconify…" en="Searching Iconify…" /></p>
      {:else if status === 'error'}
        <p class="note">
          <T
            es="No se puede acceder a Iconify; solo se muestran los iconos integrados."
            en="Iconify is unreachable; only built-in icons are shown."
          />
        </p>
      {:else if !local.length && !online.length}
        <p class="note">
          <T es="Ningún icono coincide con “{ctl.iconQuery}”." en="No icons match “{ctl.iconQuery}”." />
        </p>
      {/if}
    {/if}
  </div>

  <p class="footer">
    <T es="Clic para agregar · arrastra al lienzo." en="Click to add · drag onto the canvas." /><br />
    <T es="Set integrado: Tabler Icons (MIT). Búsqueda con" en="Built-in set: Tabler Icons (MIT). Search by" />
    <a href="https://iconify.design" target="_blank" rel="noreferrer">Iconify</a>;
    <T es="cada set tiene su propia licencia." en="each set has its own license." />
  </p>
</section>

<style>
  .picker {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 10px var(--sidebar-pad-right, 12px) 8px 12px;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    height: 30px;
    border: 1px solid var(--db-border);
    border-radius: 7px;
    background: var(--db-surface);
    color: var(--db-text-muted);
  }
  .search:focus-within {
    border-color: var(--db-active-border);
    box-shadow: 0 0 0 2px rgba(105, 101, 219, 0.15);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    font: inherit;
    font-size: 12.5px;
    color: var(--db-text-strong);
  }
  .results {
    flex: 1;
    min-height: 120px;
    overflow-y: auto;
    margin: 8px -4px 0 0;
    padding-right: 4px;
  }
  h3 {
    margin: 10px 0 4px;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--db-text-muted);
  }
  h3:first-child {
    margin-top: 2px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(var(--picker-cols, 6), 1fr);
    gap: 2px;
  }
  .icon {
    aspect-ratio: 1;
    display: grid;
    place-items: center;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--db-text-strong);
    cursor: grab;
  }
  .icon:hover {
    background: var(--db-hover);
    border-color: var(--db-active-border);
    color: var(--db-accent-text);
  }
  .note {
    margin: 10px 0;
    font-size: 12px;
    color: var(--db-text-muted);
  }
  .footer {
    margin: 8px 0 0;
    font-size: 10.5px;
    line-height: 1.4;
    color: var(--db-text-muted);
  }
  .footer a {
    color: inherit;
  }
</style>

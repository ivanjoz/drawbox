<!--
  The main menu: a large dialog over the canvas with a section nav on the left
  ("Settings & actions", "My Diagrams") and the selected section on the right.
  New sections are added to `sections` below; new actions/settings are added
  as groups by the editor.
-->
<script lang="ts" module>
  export interface ActionItem {
    label: string;
    hint?: string;
    icon: string;
    action: () => void;
  }
  export interface ActionGroup {
    title: string;
    items: ActionItem[];
  }
  export type MenuSection = 'actions' | 'diagrams';
  export interface CurrentDiagram {
    id: string;
    name: string;
  }
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { DiagramMeta, DiagramStore } from '../storage';
  import { i18n, locale, setLang, tr, type Lang } from '../i18n.svelte';
  import Icon from './Icon.svelte';
  import T from './T.svelte';

  const LANGS: { id: Lang; label: string; name: string }[] = [
    { id: 'es', label: 'ES', name: 'Español' },
    { id: 'en', label: 'EN', name: 'English' },
  ];

  interface Props {
    groups: ActionGroup[];
    store?: DiagramStore;
    current: CurrentDiagram | null;
    /** The canvas differs from the saved copy (or is unsaved and non-empty). */
    dirty: boolean;
    section: MenuSection;
    onopen: (id: string) => Promise<void>;
    onsave: (name: string, asNew: boolean) => Promise<void>;
    onnew: () => void;
    onclose: () => void;
  }
  let {
    groups,
    store,
    current = $bindable(),
    dirty,
    section = $bindable(),
    onopen,
    onsave,
    onnew,
    onclose,
  }: Props = $props();

  const sections: { id: MenuSection; label: string; icon: string }[] = $derived([
    { id: 'actions', label: tr({ es: 'Ajustes y acciones', en: 'Settings & actions' }), icon: 'settings' },
    ...(store ? [{ id: 'diagrams' as const, label: tr({ es: 'Mis diagramas', en: 'My Diagrams' }), icon: 'folder' }] : []),
  ]);

  // ----- My Diagrams -----

  let diagrams = $state<DiagramMeta[] | null>(null);
  let thumbs = $state<Record<string, string>>({});
  let name = $state('');
  let busy = $state(false);
  let error = $state('');
  let renaming = $state<string | null>(null);
  let renameValue = $state('');

  $effect(() => {
    // untrack: switching language must not reset a name being typed.
    name = current?.name ?? untrack(() => tr({ es: 'Sin título', en: 'Untitled' }));
  });

  $effect(() => {
    if (section === 'diagrams' && store && diagrams === null) refresh();
  });

  function revokeThumbs() {
    for (const url of Object.values(thumbs)) URL.revokeObjectURL(url);
  }
  onDestroy(revokeThumbs);

  async function refresh() {
    if (!store) return;
    try {
      const list = await store.list();
      revokeThumbs();
      thumbs = Object.fromEntries(list.filter((d) => d.thumbnail).map((d) => [d.id, URL.createObjectURL(d.thumbnail!)]));
      diagrams = list;
    } catch (err) {
      error = `${tr({ es: 'No se pudieron cargar los diagramas', en: 'Could not load diagrams' })}: ${err}`;
      diagrams = [];
    }
  }

  async function run(fn: () => Promise<void>) {
    if (busy) return;
    busy = true;
    error = '';
    try {
      await fn();
    } catch (err) {
      error = String(err instanceof Error ? err.message : err);
    } finally {
      busy = false;
    }
  }

  const save = (asNew: boolean) => run(async () => {
    await onsave(name, asNew);
    await refresh();
  });

  const open = (id: string) => run(async () => {
    if (id !== current?.id) await onopen(id);
    onclose();
  });

  const commitRename = (id: string) => run(async () => {
    const value = renameValue.trim();
    renaming = null;
    if (!store || !value) return;
    await store.rename(id, value);
    if (current?.id === id) current = { id, name: value };
    await refresh();
  });

  const remove = (d: DiagramMeta) => run(async () => {
    const ask = tr({
      es: `¿Eliminar “${d.name}”? Esta acción no se puede deshacer.`,
      en: `Delete “${d.name}”? This cannot be undone.`,
    });
    if (!store || !confirm(ask)) return;
    await store.remove(d.id);
    if (current?.id === d.id) current = null;
    await refresh();
  });

  const when = (t: number) => new Date(t).toLocaleString(locale(), { dateStyle: 'medium', timeStyle: 'short' });
  const size = (b: number) => (b < 1024 ? `${b} B` : b < 1024 * 1024 ? `${(b / 1024).toFixed(1)} KB` : `${(b / 1024 / 1024).toFixed(1)} MB`);
</script>

<div class="overlay" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={tr({ es: 'Menú principal', en: 'Main menu' })}>
    <nav class="nav">
      <div class="nav-title">DrawBox</div>
      {#each sections as s (s.id)}
        <button class={['nav-item', { active: section === s.id }]} onclick={() => (section = s.id)}>
          <Icon name={s.icon} />
          <span>{s.label}</span>
        </button>
      {/each}

      <div class="lang">
        <span class="lang-label"><T es="Idioma" en="Language" /></span>
        <div class="lang-toggle" role="radiogroup" aria-label={tr({ es: 'Idioma', en: 'Language' })}>
          {#each LANGS as l (l.id)}
            <button
              role="radio"
              aria-checked={i18n.lang === l.id}
              class={{ active: i18n.lang === l.id }}
              title={l.name}
              onclick={() => setLang(l.id)}>{l.label}</button
            >
          {/each}
        </div>
      </div>
    </nav>

    <section class="content">
      <header class="content-head">
        <h2>{sections.find((s) => s.id === section)?.label}</h2>
        <button
          class="icon-btn"
          aria-label={tr({ es: 'Cerrar menú', en: 'Close menu' })}
          title={tr({ es: 'Cerrar (Esc)', en: 'Close (Esc)' })}
          onclick={onclose}><Icon name="close" /></button
        >
      </header>

      <div class="body">
        {#if section === 'actions'}
          {#each groups as g (g.title)}
            <h3>{g.title}</h3>
            <div class="tiles">
              {#each g.items as item (item.label)}
                <button
                  class="tile"
                  onclick={() => {
                    onclose();
                    item.action();
                  }}
                >
                  <span class="tile-icon"><Icon name={item.icon} size={20} /></span>
                  <span class="tile-text">
                    <span class="tile-label">{item.label}</span>
                    {#if item.hint}<span class="tile-hint">{item.hint}</span>{/if}
                  </span>
                </button>
              {/each}
            </div>
          {/each}
        {:else if section === 'diagrams'}
          <div class="current">
            <label class="name-field">
              <span><T es="Diagrama actual" en="Current diagram" /></span>
              <input
                bind:value={name}
                placeholder={tr({ es: 'Sin título', en: 'Untitled' })}
                onkeydown={(e) => e.key === 'Enter' && save(false)}
              />
            </label>
            <span class={['badge', { warn: dirty }]}>
              {#if !current}<T es="Aún no guardado" en="Not saved yet" />{:else if dirty}<T
                  es="Cambios sin guardar"
                  en="Unsaved changes"
                />{:else}<T es="Guardado" en="Saved" />{/if}
            </span>
            <div class="current-actions">
              <button class="btn primary" disabled={busy} onclick={() => save(false)}>
                <Icon name="save" size={16} />{#if current}<T es="Guardar" en="Save" />{:else}<T
                    es="Guardar diagrama"
                    en="Save diagram"
                  />{/if}
              </button>
              {#if current}
                <button class="btn" disabled={busy} onclick={() => save(true)}>
                  <Icon name="copy" size={16} /><T es="Guardar como nuevo" en="Save as new" />
                </button>
              {/if}
              <button
                class="btn"
                disabled={busy}
                onclick={() => {
                  onnew();
                  onclose();
                }}
              >
                <Icon name="filePlus" size={16} /><T es="Nuevo diagrama" en="New diagram" />
              </button>
            </div>
          </div>
          {#if error}<p class="error">{error}</p>{/if}

          <h3><T es="Diagramas guardados" en="Saved diagrams" />{diagrams?.length ? ` (${diagrams.length})` : ''}</h3>
          {#if diagrams === null}
            <p class="empty"><T es="Cargando…" en="Loading…" /></p>
          {:else if diagrams.length === 0}
            <p class="empty">
              <T
                es="Aún no hay diagramas guardados. Guarda el actual para verlo aquí."
                en="No saved diagrams yet. Save the current one to see it here."
              />
            </p>
          {:else}
            <div class="cards">
              {#each diagrams as d (d.id)}
                <div class={['card', { active: d.id === current?.id }]}>
                  <button
                    class="thumb"
                    title={tr({ es: `Abrir “${d.name}”`, en: `Open “${d.name}”` })}
                    disabled={busy}
                    onclick={() => open(d.id)}
                  >
                    {#if thumbs[d.id]}
                      <img src={thumbs[d.id]} alt="" />
                    {:else}
                      <span class="no-thumb"><T es="Vacío" en="Empty" /></span>
                    {/if}
                  </button>
                  <div class="card-info">
                    {#if renaming === d.id}
                      <!-- svelte-ignore a11y_autofocus -->
                      <input
                        class="rename"
                        bind:value={renameValue}
                        autofocus
                        onkeydown={(e) => {
                          if (e.key === 'Enter') commitRename(d.id);
                          else if (e.key === 'Escape') {
                            e.stopPropagation();
                            renaming = null;
                          }
                        }}
                        onblur={() => renaming === d.id && commitRename(d.id)}
                      />
                    {:else}
                      <span class="card-name" title={d.name}>{d.name}</span>
                    {/if}
                    <span class="card-meta">{when(d.updatedAt)} · {size(d.bytes)}</span>
                  </div>
                  <div class="card-actions">
                    {#if d.id === current?.id}<span class="open-tag"><T es="Abierto" en="Open" /></span>{/if}
                    <button
                      class="icon-btn sm"
                      aria-label={tr({ es: 'Renombrar', en: 'Rename' })}
                      title={tr({ es: 'Renombrar', en: 'Rename' })}
                      onclick={() => {
                        renaming = d.id;
                        renameValue = d.name;
                      }}><Icon name="pencil" size={15} /></button
                    >
                    <button
                      class="icon-btn sm danger"
                      aria-label={tr({ es: 'Eliminar', en: 'Delete' })}
                      title={tr({ es: 'Eliminar', en: 'Delete' })}
                      onclick={() => remove(d)}
                    >
                      <Icon name="trash" size={15} />
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        {/if}
      </div>
    </section>
  </div>
</div>

<style>
  .overlay {
    position: absolute;
    inset: 0;
    z-index: 50;
    background: var(--db-backdrop);
    font-size: 13px;
  }
  .dialog {
    position: absolute;
    inset: clamp(12px, 4vh, 40px) clamp(12px, 4vw, 56px);
    display: flex;
    background: var(--db-surface);
    border: 1px solid var(--db-border);
    border-radius: 14px;
    box-shadow: 0 20px 60px rgba(30, 30, 60, 0.22);
    overflow: hidden;
  }

  /* ----- left nav ----- */
  .nav {
    flex: 0 0 220px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 14px 10px;
    background: var(--db-panel);
    border-right: 1px solid var(--db-divider);
  }
  .nav-title {
    padding: 4px 10px 12px;
    font-size: 15px;
    font-weight: 700;
    color: var(--db-accent-text);
  }
  .nav-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 10px;
    border: none;
    border-radius: 8px;
    background: none;
    color: var(--db-text);
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }
  .nav-item:hover {
    background: var(--db-hover);
  }
  .nav-item.active {
    background: var(--db-hover);
    color: var(--db-accent-text);
    font-weight: 600;
  }
  .lang {
    margin-top: auto;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 10px 10px 2px;
    border-top: 1px solid var(--db-divider);
  }
  .lang-label {
    font-size: 12px;
    color: var(--db-text-muted);
  }
  .lang-toggle {
    display: flex;
    padding: 2px;
    border: 1px solid var(--db-border);
    border-radius: 8px;
    background: var(--db-surface);
  }
  .lang-toggle button {
    min-width: 36px;
    padding: 4px 8px;
    border: none;
    border-radius: 6px;
    background: none;
    color: var(--db-text-secondary);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
  .lang-toggle button:hover:not(.active) {
    background: var(--db-hover-soft);
  }
  .lang-toggle button.active {
    background: var(--db-accent);
    color: var(--db-on-accent);
  }

  /* ----- content ----- */
  .content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .content-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 20px;
    border-bottom: 1px solid var(--db-divider);
  }
  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
  }
  h3 {
    margin: 20px 0 10px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--db-text-muted);
  }
  h3:first-child {
    margin-top: 0;
  }
  .body {
    flex: 1;
    overflow-y: auto;
    padding: 20px;
  }
  .icon-btn {
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border: 1px solid transparent;
    border-radius: 8px;
    background: none;
    color: var(--db-text-secondary);
    cursor: pointer;
  }
  .icon-btn:hover {
    background: var(--db-hover);
    color: var(--db-accent-text);
  }
  .icon-btn.sm {
    width: 28px;
    height: 28px;
  }
  .icon-btn.danger:hover {
    background: var(--db-danger-bg);
    color: var(--db-danger);
  }

  /* ----- action tiles ----- */
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: 10px;
  }
  .tile {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px;
    border: 1px solid var(--db-border);
    border-radius: 10px;
    background: var(--db-surface);
    text-align: left;
    cursor: pointer;
  }
  .tile:hover {
    border-color: var(--db-active-border);
    background: var(--db-hover-soft);
  }
  .tile-icon {
    flex: 0 0 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border-radius: 8px;
    background: var(--db-hover);
    color: var(--db-accent-text);
  }
  .tile-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .tile-label {
    font-weight: 500;
    color: var(--db-text-strong);
  }
  .tile-hint {
    font-size: 12px;
    color: var(--db-text-muted);
  }

  /* ----- current diagram ----- */
  .current {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 12px;
    padding: 14px;
    border: 1px solid var(--db-border);
    border-radius: 10px;
    background: var(--db-panel);
  }
  .name-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1 1 240px;
    font-size: 12px;
    color: var(--db-text-muted);
  }
  input {
    padding: 8px 10px;
    border: 1px solid var(--db-border-strong);
    border-radius: 8px;
    font: inherit;
    font-size: 14px;
    color: var(--db-text-strong);
    background: var(--db-surface);
  }
  input:focus {
    outline: 2px solid var(--db-active-border);
    border-color: var(--db-accent);
  }
  .badge {
    align-self: center;
    padding: 3px 8px;
    border-radius: 999px;
    background: var(--db-success-bg);
    color: var(--db-success);
    font-size: 12px;
    white-space: nowrap;
  }
  .badge.warn {
    background: var(--db-warning-bg);
    color: var(--db-warning);
  }
  .current-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 8px 12px;
    border: 1px solid var(--db-border-strong);
    border-radius: 8px;
    background: var(--db-surface);
    font-size: 13px;
    cursor: pointer;
  }
  .btn:hover:not(:disabled) {
    background: var(--db-hover);
  }
  .btn.primary {
    background: var(--db-accent);
    border-color: var(--db-accent);
    color: var(--db-on-accent);
  }
  .btn.primary:hover:not(:disabled) {
    background: var(--db-accent-hover);
  }
  .btn:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .error {
    margin: 10px 0 0;
    color: var(--db-danger);
  }
  .empty {
    color: var(--db-text-muted);
  }

  /* ----- saved diagrams ----- */
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 14px;
  }
  .card {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--db-border);
    border-radius: 10px;
    background: var(--db-surface);
    overflow: hidden;
  }
  .card:hover {
    border-color: var(--db-active-border);
  }
  .card.active {
    border-color: var(--db-accent);
    box-shadow: 0 0 0 1px var(--db-accent);
  }
  .thumb {
    flex: 0 0 130px;
    height: 130px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    padding: 8px;
    border: none;
    border-bottom: 1px solid var(--db-divider);
    background: var(--db-panel);
    cursor: pointer;
  }
  .thumb img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  .no-thumb {
    color: var(--db-text-faint);
    font-size: 12px;
  }
  .card-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 10px 0;
    min-width: 0;
  }
  .card-name {
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rename {
    padding: 3px 6px;
    font-size: 13px;
  }
  .card-meta {
    font-size: 11px;
    color: var(--db-text-muted);
  }
  .card-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 2px;
    padding: 4px 6px 6px;
  }
  .open-tag {
    margin-right: auto;
    padding-left: 4px;
    font-size: 11px;
    font-weight: 600;
    color: var(--db-accent);
  }

  /* ----- narrow screens: the nav becomes a scrolling row above the content ----- */
  @media (max-width: 640px) {
    /* Full screen over the canvas (the toolbar stays below it). */
    .dialog {
      inset: 0;
      flex-direction: column;
      border: none;
      border-radius: 0;
      box-shadow: none;
    }
    /* In a column, let the content shrink to the dialog so .body scrolls. */
    .content {
      min-height: 0;
    }
    .nav {
      flex: 0 0 auto;
      flex-direction: row;
      align-items: center;
      gap: 4px;
      padding: 8px;
      overflow-x: auto;
      border-right: none;
      border-bottom: 1px solid var(--db-divider);
    }
    .nav-title {
      display: none;
    }
    .nav-item {
      flex: 0 0 auto;
      gap: 6px;
      padding: 8px;
      -webkit-tap-highlight-color: transparent;
    }
    /* Icons only on the active section, so the row fits a small phone. */
    .nav-item:not(.active) :global(svg) {
      display: none;
    }
    .lang {
      margin: 0 0 0 auto;
      padding: 0 0 0 4px;
      border-top: none;
    }
    .lang-toggle button {
      min-width: 30px;
      padding: 4px 6px;
    }
    .lang-label {
      display: none;
    }
    .content-head {
      padding: 10px 14px;
    }
    .body {
      padding: 14px;
    }
    .tiles,
    .cards {
      grid-template-columns: repeat(auto-fill, minmax(min(100%, 200px), 1fr));
    }
    .icon-btn.sm {
      width: 36px;
      height: 36px;
    }
  }
</style>

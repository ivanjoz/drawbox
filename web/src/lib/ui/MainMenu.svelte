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
  import { onDestroy } from 'svelte';
  import type { DiagramMeta, DiagramStore } from '../storage';
  import Icon from './Icon.svelte';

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
    { id: 'actions', label: 'Settings & actions', icon: 'settings' },
    ...(store ? [{ id: 'diagrams' as const, label: 'My Diagrams', icon: 'folder' }] : []),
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
    name = current?.name ?? 'Untitled';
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
      error = `Could not load diagrams: ${err}`;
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
    if (!store || !confirm(`Delete “${d.name}”? This cannot be undone.`)) return;
    await store.remove(d.id);
    if (current?.id === d.id) current = null;
    await refresh();
  });

  const when = (t: number) => new Date(t).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
  const size = (b: number) => (b < 1024 ? `${b} B` : b < 1024 * 1024 ? `${(b / 1024).toFixed(1)} KB` : `${(b / 1024 / 1024).toFixed(1)} MB`);
</script>

<div class="overlay" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="Main menu">
    <nav class="nav">
      <div class="nav-title">DrawBox</div>
      {#each sections as s (s.id)}
        <button class={['nav-item', { active: section === s.id }]} onclick={() => (section = s.id)}>
          <Icon name={s.icon} />
          <span>{s.label}</span>
        </button>
      {/each}
    </nav>

    <section class="content">
      <header class="content-head">
        <h2>{sections.find((s) => s.id === section)?.label}</h2>
        <button class="icon-btn" aria-label="Close menu" title="Close (Esc)" onclick={onclose}><Icon name="close" /></button>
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
              <span>Current diagram</span>
              <input
                bind:value={name}
                placeholder="Untitled"
                onkeydown={(e) => e.key === 'Enter' && save(false)}
              />
            </label>
            <span class={['badge', { warn: dirty }]}>
              {#if !current}Not saved yet{:else if dirty}Unsaved changes{:else}Saved{/if}
            </span>
            <div class="current-actions">
              <button class="btn primary" disabled={busy} onclick={() => save(false)}>
                <Icon name="save" size={16} />{current ? 'Save' : 'Save diagram'}
              </button>
              {#if current}
                <button class="btn" disabled={busy} onclick={() => save(true)}>
                  <Icon name="copy" size={16} />Save as new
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
                <Icon name="filePlus" size={16} />New diagram
              </button>
            </div>
          </div>
          {#if error}<p class="error">{error}</p>{/if}

          <h3>Saved diagrams{diagrams?.length ? ` (${diagrams.length})` : ''}</h3>
          {#if diagrams === null}
            <p class="empty">Loading…</p>
          {:else if diagrams.length === 0}
            <p class="empty">No saved diagrams yet. Save the current one to see it here.</p>
          {:else}
            <div class="cards">
              {#each diagrams as d (d.id)}
                <div class={['card', { active: d.id === current?.id }]}>
                  <button class="thumb" title="Open “{d.name}”" disabled={busy} onclick={() => open(d.id)}>
                    {#if thumbs[d.id]}
                      <img src={thumbs[d.id]} alt="" />
                    {:else}
                      <span class="no-thumb">Empty</span>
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
                    {#if d.id === current?.id}<span class="open-tag">Open</span>{/if}
                    <button
                      class="icon-btn sm"
                      aria-label="Rename"
                      title="Rename"
                      onclick={() => {
                        renaming = d.id;
                        renameValue = d.name;
                      }}><Icon name="pencil" size={15} /></button
                    >
                    <button class="icon-btn sm danger" aria-label="Delete" title="Delete" onclick={() => remove(d)}>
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
    background: rgba(30, 30, 60, 0.18);
    font-size: 13px;
  }
  .dialog {
    position: absolute;
    inset: clamp(12px, 4vh, 40px) clamp(12px, 4vw, 56px);
    display: flex;
    background: #fff;
    border: 1px solid #e4e4ef;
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
    background: #fafafd;
    border-right: 1px solid #ececf4;
  }
  .nav-title {
    padding: 4px 10px 12px;
    font-size: 15px;
    font-weight: 700;
    color: #4a47b1;
  }
  .nav-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 10px;
    border: none;
    border-radius: 8px;
    background: none;
    color: #3a3a4a;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }
  .nav-item:hover {
    background: #f1f0ff;
  }
  .nav-item.active {
    background: #e9e8ff;
    color: #4a47b1;
    font-weight: 600;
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
    border-bottom: 1px solid #ececf4;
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
    color: #8a8aa0;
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
    color: #555;
    cursor: pointer;
  }
  .icon-btn:hover {
    background: #f1f0ff;
    color: #4a47b1;
  }
  .icon-btn.sm {
    width: 28px;
    height: 28px;
  }
  .icon-btn.danger:hover {
    background: #fdecec;
    color: #d13b3b;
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
    border: 1px solid #e8e8f2;
    border-radius: 10px;
    background: #fff;
    text-align: left;
    cursor: pointer;
  }
  .tile:hover {
    border-color: #c9c7f5;
    background: #f8f7ff;
  }
  .tile-icon {
    flex: 0 0 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border-radius: 8px;
    background: #f1f0ff;
    color: #4a47b1;
  }
  .tile-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .tile-label {
    font-weight: 500;
    color: #1e1e1e;
  }
  .tile-hint {
    font-size: 12px;
    color: #8a8aa0;
  }

  /* ----- current diagram ----- */
  .current {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 12px;
    padding: 14px;
    border: 1px solid #e8e8f2;
    border-radius: 10px;
    background: #fafafd;
  }
  .name-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1 1 240px;
    font-size: 12px;
    color: #8a8aa0;
  }
  input {
    padding: 8px 10px;
    border: 1px solid #dcdcea;
    border-radius: 8px;
    font: inherit;
    font-size: 14px;
    color: #1e1e1e;
    background: #fff;
  }
  input:focus {
    outline: 2px solid #c9c7f5;
    border-color: #6965db;
  }
  .badge {
    align-self: center;
    padding: 3px 8px;
    border-radius: 999px;
    background: #e8f6ec;
    color: #2b8a3e;
    font-size: 12px;
    white-space: nowrap;
  }
  .badge.warn {
    background: #fff4e0;
    color: #b86e00;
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
    border: 1px solid #dcdcea;
    border-radius: 8px;
    background: #fff;
    font-size: 13px;
    cursor: pointer;
  }
  .btn:hover:not(:disabled) {
    background: #f1f0ff;
  }
  .btn.primary {
    background: #6965db;
    border-color: #6965db;
    color: #fff;
  }
  .btn.primary:hover:not(:disabled) {
    background: #5753c9;
  }
  .btn:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .error {
    margin: 10px 0 0;
    color: #d13b3b;
  }
  .empty {
    color: #8a8aa0;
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
    border: 1px solid #e8e8f2;
    border-radius: 10px;
    background: #fff;
    overflow: hidden;
  }
  .card:hover {
    border-color: #c9c7f5;
  }
  .card.active {
    border-color: #6965db;
    box-shadow: 0 0 0 1px #6965db;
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
    border-bottom: 1px solid #f0f0f6;
    background: #fbfbfe;
    cursor: pointer;
  }
  .thumb img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  .no-thumb {
    color: #b0b0c0;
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
    color: #8a8aa0;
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
    color: #6965db;
  }
</style>

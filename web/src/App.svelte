<!-- Demo app: the full editor, plus a live <DrawBoxRenderer /> preview. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { DrawBoxEditor, DrawBoxRenderer, createIndexedDBStore, theme, type CurrentDiagram } from './lib';
  import { sampleDocument } from './sample';
  import { tr } from './lib/i18n.svelte';
  import T from './lib/ui/T.svelte';

  const STORAGE_KEY = 'drawbox:document';
  const CURRENT_KEY = 'drawbox:current';

  const store = createIndexedDBStore();

  let initial = $state<string | null>(null);
  let preview = $state<string | null>(null);
  let clicked = $state('');
  let current = $state<CurrentDiagram | null>(readCurrent());

  function readCurrent(): CurrentDiagram | null {
    try {
      return JSON.parse(localStorage.getItem(CURRENT_KEY) ?? 'null');
    } catch {
      return null;
    }
  }

  // Remember which saved diagram the working canvas belongs to across reloads.
  $effect(() => {
    if (current) localStorage.setItem(CURRENT_KEY, JSON.stringify(current));
    else localStorage.removeItem(CURRENT_KEY);
  });

  onMount(async () => {
    initial = localStorage.getItem(STORAGE_KEY) || (await sampleDocument());
  });

  function onchange({ base64 }: { base64: string }) {
    localStorage.setItem(STORAGE_KEY, base64);
    if (preview !== null) preview = base64;
  }
</script>

{#if initial !== null}
  <DrawBoxEditor data={initial} {onchange} {store} bind:current onpreview={(b) => (preview = b)} />
{/if}

{#if preview !== null}
  <div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && (preview = null)}>
    <div class="dialog" data-theme={theme.mode} role="dialog" aria-label={tr({ es: 'Vista previa del visor', en: 'Renderer preview' })}>
      <header>
        <div>
          <strong>&lt;DrawBoxRenderer /&gt;</strong>
          <span class="meta"
            >{Math.floor((preview.length * 3) / 4)} bytes colbin · {preview.length} <T es="caracteres" en="chars" /> Base64URL</span
          >
        </div>
        <button onclick={() => (preview = null)} aria-label={tr({ es: 'Cerrar', en: 'Close' })}>✕</button>
      </header>
      <div class="panes">
        <div class="pane main">
          <DrawBoxRenderer
            data={preview}
            interactive
            pannable
            zoomable
            showControls
            background="dots"
            theme={theme.mode}
            onNodeClick={(n) => (clicked = `#${n.id} “${n.label}”`)}
          />
        </div>
        <div class="side">
          <div class="pane thumb">
            <DrawBoxRenderer data={preview} padding={12} theme={theme.mode} />
          </div>
          <p class="hint"><T es="Miniatura estática (props por defecto)" en="Static thumbnail (default props)" /></p>
          <p class="hint">
            <T
              es="Visor interactivo: arrastra para desplazar, rueda para hacer zoom, clic en un nodo."
              en="Interactive viewer: drag to pan, wheel to zoom, click a node."
            />
          </p>
          <p class="clicked">
            {#if clicked}<T es="Clic en: {clicked}" en="Clicked: {clicked}" />{:else}<T
                es="Aún no se hizo clic en ningún nodo"
                en="No node clicked yet"
              />{/if}
          </p>
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(20, 20, 40, 0.35);
    display: grid;
    place-items: center;
    z-index: 100;
  }
  /* Follows the editor's theme (the dialog lives outside its root, so it
     carries its own few colours). */
  .dialog {
    --bg: #fff;
    --text: #1e1e1e;
    --line: #eee;
    --muted: #888;
    --hint: #777;
    --accent-text: #4a47b1;
    color-scheme: light;
    width: min(1100px, 92vw);
    height: min(720px, 86vh);
    display: flex;
    flex-direction: column;
    background: var(--bg);
    color: var(--text);
    border-radius: 14px;
    box-shadow: 0 20px 60px rgba(0, 0, 0, 0.25);
    overflow: hidden;
  }
  .dialog[data-theme='dark'] {
    --bg: #1b1b21;
    --text: #ececf2;
    --line: #2a2a33;
    --muted: #8a8a9c;
    --hint: #9a9aab;
    --accent-text: #b3b0ff;
    color-scheme: dark;
    box-shadow: 0 20px 60px rgba(0, 0, 0, 0.6);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
  }
  header button {
    border: none;
    background: none;
    color: inherit;
    font-size: 16px;
    cursor: pointer;
  }
  .meta {
    margin-left: 10px;
    font-size: 12px;
    color: var(--muted);
  }
  .panes {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .pane.main {
    flex: 1;
    border-right: 1px solid var(--line);
  }
  .side {
    width: 260px;
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .pane.thumb {
    height: 180px;
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .hint {
    margin: 0;
    font-size: 12px;
    color: var(--hint);
  }
  .clicked {
    margin-top: 8px;
    font-size: 13px;
    color: var(--accent-text);
  }
</style>

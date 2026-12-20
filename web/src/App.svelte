<!-- Demo app: the full editor, plus a live <DrawBoxRenderer /> preview. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { DrawBoxEditor, DrawBoxRenderer, createIndexedDBStore, type CurrentDiagram } from './lib';
  import { sampleDocument } from './sample';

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
    <div class="dialog" role="dialog" aria-label="Renderer preview">
      <header>
        <div>
          <strong>&lt;DrawBoxRenderer /&gt;</strong>
          <span class="meta">{Math.floor((preview.length * 3) / 4)} bytes colbin · {preview.length} chars Base64URL</span>
        </div>
        <button onclick={() => (preview = null)} aria-label="Close">✕</button>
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
            onNodeClick={(n) => (clicked = `#${n.id} “${n.label}”`)}
          />
        </div>
        <div class="side">
          <div class="pane thumb">
            <DrawBoxRenderer data={preview} padding={12} />
          </div>
          <p class="hint">Static thumbnail (default props)</p>
          <p class="hint">Interactive viewer: drag to pan, wheel to zoom, click a node.</p>
          <p class="clicked">{clicked ? `Clicked: ${clicked}` : 'No node clicked yet'}</p>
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
  .dialog {
    width: min(1100px, 92vw);
    height: min(720px, 86vh);
    display: flex;
    flex-direction: column;
    background: #fff;
    border-radius: 14px;
    box-shadow: 0 20px 60px rgba(0, 0, 0, 0.25);
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 16px;
    border-bottom: 1px solid #eee;
  }
  header button {
    border: none;
    background: none;
    font-size: 16px;
    cursor: pointer;
  }
  .meta {
    margin-left: 10px;
    font-size: 12px;
    color: #888;
  }
  .panes {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .pane.main {
    flex: 1;
    border-right: 1px solid #eee;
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
    border: 1px solid #eee;
    border-radius: 8px;
  }
  .hint {
    margin: 0;
    font-size: 12px;
    color: #777;
  }
  .clicked {
    margin-top: 8px;
    font-size: 13px;
    color: #4a47b1;
  }
</style>

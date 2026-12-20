<script lang="ts">
  import type { EditorController } from '../editor.svelte';
  import Icon from './Icon.svelte';

  let { ctl }: { ctl: EditorController } = $props();
</script>

<footer class="bottom">
  <div class="zoom">
    <button title="Zoom out (Ctrl+-)" aria-label="Zoom out" onclick={() => ctl.act((e) => e.zoom_out())}><Icon name="minus" /></button>
    <button class="pct" title="Reset zoom (Ctrl+0)" onclick={() => ctl.act((e) => e.set_zoom(1))}>{Math.round(ctl.zoom * 100)}%</button>
    <button title="Zoom in (Ctrl++)" aria-label="Zoom in" onclick={() => ctl.act((e) => e.zoom_in())}><Icon name="plus" /></button>
    <button title="Fit view (Shift+1)" aria-label="Fit view" onclick={() => ctl.act((e) => e.fit_view(48))}><Icon name="fit" /></button>
  </div>
</footer>

<style>
  .bottom {
    position: sticky;
    bottom: 0;
    padding: 10px 12px;
    background: #fafafd;
    border-top: 1px solid #ececf4;
  }
  .zoom {
    display: flex;
    gap: 4px;
  }
  button {
    flex: 1;
    height: 30px;
    display: grid;
    place-items: center;
    border: 1px solid #e4e4ef;
    border-radius: 7px;
    background: #fff;
    color: #333;
    cursor: pointer;
    font-size: 12px;
  }
  button:hover:not(:disabled) {
    background: #f1f0ff;
  }
  button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .pct {
    flex: 1.6;
    font-variant-numeric: tabular-nums;
  }
</style>

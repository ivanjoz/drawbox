<script lang="ts" module>
  import { Tool, type ToolId } from '../canvas/protocol';

  export const TOOLS: { id: ToolId; icon: string; label: string; key: string }[] = [
    { id: Tool.Select, icon: 'select', label: 'Select / Move', key: 'V' },
    { id: Tool.Hand, icon: 'hand', label: 'Hand / Pan', key: 'H' },
    { id: Tool.Rect, icon: 'rect', label: 'Rectangle (Process)', key: 'R' },
    { id: Tool.Diamond, icon: 'diamond', label: 'Diamond (Decision)', key: 'D' },
    { id: Tool.Ellipse, icon: 'ellipse', label: 'Ellipse (Start/End)', key: 'O' },
    { id: Tool.Arrow, icon: 'arrow', label: 'Arrow / Connector', key: 'A' },
    { id: Tool.Line, icon: 'line', label: 'Line', key: 'L' },
    { id: Tool.Freehand, icon: 'pen', label: 'Freehand / Draw-to-Shape', key: 'P' },
    { id: Tool.Text, icon: 'text', label: 'Text', key: 'T' },
    { id: Tool.Eraser, icon: 'eraser', label: 'Eraser', key: 'E' },
  ];
</script>

<script lang="ts">
  import type { EditorController } from '../editor.svelte';
  import Icon from './Icon.svelte';

  let { ctl }: { ctl: EditorController } = $props();
</script>

<section class="tools">
  <div class="grid">
    {#each TOOLS as t (t.id)}
      <button
        class={["tool", { active: ctl.tool === t.id }]}
        title="{t.label} — {t.key}"
        aria-label={t.label}
        aria-pressed={ctl.tool === t.id}
        onclick={() => ctl.setTool(t.id)}
      >
        <Icon name={t.icon} />
        <span class="key">{t.key}</span>
      </button>
    {/each}
  </div>
  {#if ctl.tool === Tool.Freehand}
    <label class="toggle">
      <input type="checkbox" checked={ctl.autoShape} onchange={(e) => ctl.setAutoShape(e.currentTarget.checked)} />
      Auto-shape snap
    </label>
  {/if}
</section>

<style>
  .tools {
    padding: 10px 12px;
    border-bottom: 1px solid #ececf4;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 4px;
  }
  .tool {
    position: relative;
    aspect-ratio: 1;
    display: grid;
    place-items: center;
    border: none;
    border-radius: 8px;
    background: transparent;
    color: #1e1e1e;
    cursor: pointer;
  }
  .tool:hover {
    background: #f1f0ff;
  }
  .tool.active {
    background: #e0dfff;
    color: #4a47b1;
  }
  .key {
    position: absolute;
    right: 3px;
    bottom: 1px;
    font-size: 9px;
    color: #9a9ab0;
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 8px;
    font-size: 12px;
    color: #444;
  }
</style>

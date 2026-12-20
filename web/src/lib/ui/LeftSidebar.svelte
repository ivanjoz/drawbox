<!--
  The single left-docked container: header with the main-menu button, tool
  palette, style inspector, and a sticky footer with zoom and history controls.
-->
<script lang="ts">
  import type { EditorController } from '../editor.svelte';
  import BottomControls from './BottomControls.svelte';
  import Icon from './Icon.svelte';
  import StyleInspector from './StyleInspector.svelte';
  import ToolPalette from './ToolPalette.svelte';

  interface Props {
    ctl: EditorController;
    /** Opens the main menu dialog. */
    onmenu: () => void;
    menuOpen?: boolean;
    /** Name of the open saved diagram, if any. */
    docName?: string;
    dirty?: boolean;
  }
  let { ctl, onmenu, menuOpen = false, docName = '', dirty = false }: Props = $props();
</script>

<aside class="sidebar">
  <header class="header">
    <strong class="title" title={docName || 'DrawBox'}>
      {docName || 'DrawBox'}{#if dirty}<span class="dot" title="Unsaved changes">•</span>{/if}
    </strong>
    <div class="actions">
      <button title="Undo (Ctrl+Z)" aria-label="Undo" disabled={!ctl.canUndo} onclick={() => ctl.act((e) => e.undo())}>
        <Icon name="undo" />
      </button>
      <button title="Redo (Ctrl+Y / Ctrl+Shift+Z)" aria-label="Redo" disabled={!ctl.canRedo} onclick={() => ctl.act((e) => e.redo())}>
        <Icon name="redo" />
      </button>
      <button
        class={['menu-btn', { active: menuOpen }]}
        title="Menu"
        aria-label="Main menu"
        aria-expanded={menuOpen}
        onclick={onmenu}
      >
        <Icon name="menu" />
      </button>
    </div>
  </header>

  <div class="scroll">
    <ToolPalette {ctl} />
    <StyleInspector {ctl} />
  </div>

  <BottomControls {ctl} />
</aside>

<style>
  .sidebar {
    width: 240px;
    height: 100%;
    flex: 0 0 240px;
    display: flex;
    flex-direction: column;
    background: #fafafd;
    border-right: 1px solid #e6e6f0;
    overflow-y: auto;
    overflow-x: hidden;
    font-size: 13px;
    z-index: 2;
  }
  .scroll {
    flex: 1;
  }
  .header {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 12px;
    border-bottom: 1px solid #ececf4;
    position: sticky;
    top: 0;
    background: #fafafd;
    z-index: 3;
  }
  .title {
    font-size: 14px;
    line-height: 1.3;
    color: #4a47b1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dot {
    margin-left: 4px;
    color: #e8890c;
  }
  .actions {
    display: flex;
    gap: 4px;
  }
  .actions button {
    width: 30px;
    height: 28px;
    display: grid;
    place-items: center;
    border: 1px solid #e4e4ef;
    border-radius: 7px;
    background: #fff;
    color: #333;
    cursor: pointer;
  }
  .actions button:hover:not(:disabled) {
    background: #f1f0ff;
  }
  .actions button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .menu-btn {
    margin-left: auto;
  }
  .actions .menu-btn.active {
    background: #f1f0ff;
    border-color: #c9c7f5;
    color: #4a47b1;
  }
</style>

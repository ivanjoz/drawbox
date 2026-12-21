<!--
  The single left-docked container: header with the main-menu button, tool
  palette, style inspector, and a sticky footer with zoom and history controls.
-->
<script lang="ts">
  import { Tool } from '../canvas/protocol';
  import type { EditorController } from '../editor.svelte';
  import { tr } from '../i18n.svelte';
  import BottomControls from './BottomControls.svelte';
  import Icon from './Icon.svelte';
  import IconPicker from './IconPicker.svelte';
  import ShapePicker from './ShapePicker.svelte';
  import StyleInspector from './StyleInspector.svelte';
  import TablePicker from './TablePicker.svelte';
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
      {docName || 'DrawBox'}{#if dirty}<span class="dot" title={tr({ es: 'Cambios sin guardar', en: 'Unsaved changes' })}>•</span>{/if}
    </strong>
    <div class="actions">
      <button
        title={tr({ es: 'Deshacer (Ctrl+Z)', en: 'Undo (Ctrl+Z)' })}
        aria-label={tr({ es: 'Deshacer', en: 'Undo' })}
        disabled={!ctl.canUndo}
        onclick={() => ctl.act((e) => e.undo())}
      >
        <Icon name="undo" />
      </button>
      <button
        title={tr({ es: 'Rehacer (Ctrl+Y / Ctrl+Shift+Z)', en: 'Redo (Ctrl+Y / Ctrl+Shift+Z)' })}
        aria-label={tr({ es: 'Rehacer', en: 'Redo' })}
        disabled={!ctl.canRedo}
        onclick={() => ctl.act((e) => e.redo())}
      >
        <Icon name="redo" />
      </button>
      <button
        class={['menu-btn', { active: menuOpen }]}
        title={tr({ es: 'Menú', en: 'Menu' })}
        aria-label={tr({ es: 'Menú principal', en: 'Main menu' })}
        aria-expanded={menuOpen}
        onclick={onmenu}
      >
        <Icon name="menu" />
      </button>
    </div>
  </header>

  <!-- The icon library fills the sidebar and scrolls inside, so its search box stays put. -->
  <div class={['scroll', { fill: ctl.tool === Tool.Icon }]}>
    <ToolPalette {ctl} />
    {#if ctl.tool === Tool.Icon}
      <IconPicker {ctl} />
    {:else if ctl.tool === Tool.Table}
      <TablePicker {ctl} />
    {:else if ctl.tool === Tool.Polygon}
      <ShapePicker {ctl} />
    {:else}
      <StyleInspector {ctl} />
    {/if}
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
    background: var(--db-panel);
    border-right: 1px solid var(--db-border);
    overflow-y: auto;
    overflow-x: hidden;
    /* Always reserve the scrollbar's width so the content doesn't shift
       sideways when a selection makes the panel tall enough to scroll. The
       scrollbar is kept thin and the sections take its width back out of their
       right padding (--sidebar-pad-right), so both sides still look even. */
    scrollbar-gutter: stable;
    --sidebar-gutter: 8px;
    --sidebar-pad-right: calc(12px - var(--sidebar-gutter));
    font-size: 13px;
    z-index: 2;
  }
  .sidebar::-webkit-scrollbar {
    width: var(--sidebar-gutter);
  }
  .sidebar::-webkit-scrollbar-thumb {
    background: var(--db-scrollbar);
    border-radius: 4px;
  }
  .sidebar::-webkit-scrollbar-thumb:hover {
    background: var(--db-scrollbar-hover);
  }
  .sidebar::-webkit-scrollbar-track {
    background: transparent;
  }
  /* Firefox has no ::-webkit-scrollbar; its thin scrollbar is about 8px too.
     (Chrome ignores ::-webkit-scrollbar once scrollbar-width is set, hence the guard.) */
  @supports not selector(::-webkit-scrollbar) {
    .sidebar {
      scrollbar-width: thin;
      scrollbar-color: var(--db-scrollbar) transparent;
    }
  }
  .scroll {
    flex: 1 0 auto;
  }
  .scroll.fill {
    flex: 1 1 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .header {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px var(--sidebar-pad-right) 8px 12px;
    border-bottom: 1px solid var(--db-divider);
    position: sticky;
    top: 0;
    background: var(--db-panel);
    z-index: 3;
  }
  .title {
    font-size: 14px;
    line-height: 1.3;
    color: var(--db-accent-text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dot {
    margin-left: 4px;
    color: var(--db-dirty);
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
    border: 1px solid var(--db-border);
    border-radius: 7px;
    background: var(--db-surface);
    color: var(--db-text);
    cursor: pointer;
  }
  .actions button:hover:not(:disabled) {
    background: var(--db-hover);
  }
  .actions button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .menu-btn {
    margin-left: auto;
  }
  .actions .menu-btn.active {
    background: var(--db-hover);
    border-color: var(--db-active-border);
    color: var(--db-accent-text);
  }
</style>

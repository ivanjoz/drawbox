<!--
  Phone layout: a toolbar fixed to the bottom of the editor, in three rows.

    [ Trazo ][ Fondo ][ Texto ][ Otros ]     ← style tabs for the selection / tool
    [  ] [2] [3] [4] [6] [1]
    [T ] [7] [8] [9] [5] [M]                 ← 9 main tools + main menu

  The tabs only list the groups that apply (an arrow has no background, say);
  tapping one opens a sheet above the toolbar with its options, tapping it
  again (or the canvas) closes it. The tall "T" button swaps the ten slots
  for a second set: the remaining tools, undo / redo and view actions; the
  toolbar stays on that set until "T" is pressed again.
-->
<script lang="ts" module>
  import { Tool, type ToolId } from '../canvas/protocol';
  import type { Text } from '../i18n.svelte';

  type Slot =
    | { tool: ToolId; icon: string; label: Text }
    | { icon: string; label: Text; run: () => void; disabled?: boolean };

  /** Main set, by row, left to right (the "1"…"9" of the design: 1 Select … 9 Eraser). */
  const MAIN_TOOLS: ToolId[][] = [
    [Tool.Rect, Tool.Diamond, Tool.Ellipse, Tool.Text, Tool.Select],
    [Tool.Freehand, Tool.Line, Tool.Eraser, Tool.Arrow],
  ];
  const EXTRA_TOOLS: ToolId[] = [Tool.Hand, Tool.Polygon, Tool.Shape, Tool.Icon, Tool.Table];
  /** Tools whose options are a picker (shown instead of the style tabs). */
  const PICKERS: Partial<Record<number, Text>> = {
    [Tool.Icon]: { es: 'Iconos', en: 'Icons' },
    [Tool.Table]: { es: 'Tabla', en: 'Table' },
    [Tool.Polygon]: { es: 'Figuras', en: 'Shapes' },
  };
</script>

<script lang="ts">
  import type { EditorController } from '../editor.svelte';
  import { tr } from '../i18n.svelte';
  import { theme, toggleTheme } from '../theme.svelte';
  import Icon from './Icon.svelte';
  import IconPicker from './IconPicker.svelte';
  import ShapePicker from './ShapePicker.svelte';
  import StyleInspector, { inspectorView, type InspectorTab } from './StyleInspector.svelte';
  import TablePicker from './TablePicker.svelte';
  import { TOOLS } from './ToolPalette.svelte';

  interface Props {
    ctl: EditorController;
    /** Opens / closes the main menu dialog. */
    onmenu: () => void;
    menuOpen?: boolean;
    /** Opens the file chooser to insert a picture. */
    onimage: () => void;
    /** Hidden (kept mounted) while the on-screen keyboard edits text. */
    hidden?: boolean;
  }
  let { ctl, onmenu, menuOpen = false, onimage, hidden = false }: Props = $props();

  type Tab = InspectorTab | 'picker';

  /** Showing the second set of tools. */
  let extra = $state(false);
  /** Tab whose sheet is open. */
  let open = $state<Tab | null>(null);

  /** Closes the options sheet (the editor calls it when the canvas is touched). */
  export function close() {
    open = null;
  }

  const view = $derived(inspectorView(ctl));
  const picker = $derived(PICKERS[ctl.tool]);
  const tabs: { id: Tab; label: string }[] = $derived.by(() => {
    if (picker) return [{ id: 'picker', label: tr(picker) }];
    const out: { id: Tab; label: string }[] = [];
    if (view.stroke) out.push({ id: 'stroke', label: view.strokeLine ? tr({ es: 'Trazo', en: 'Stroke' }) : tr({ es: 'Color', en: 'Color' }) });
    if (view.fill || view.corners) out.push({ id: 'fill', label: view.fill ? tr({ es: 'Fondo', en: 'Background' }) : tr({ es: 'Forma', en: 'Shape' }) });
    if (view.text) out.push({ id: 'text', label: tr({ es: 'Texto', en: 'Text' }) });
    out.push({ id: 'other', label: tr({ es: 'Otros', en: 'More' }) });
    return out;
  });

  // A tab that stops applying (the selection or tool changed) closes its sheet.
  $effect(() => {
    if (open && !tabs.some((t) => t.id === open)) open = null;
  });

  function toggle(tab: Tab) {
    open = open === tab ? null : tab;
  }

  function pickTool(id: ToolId) {
    if (PICKERS[id]) {
      // A picker tool opens its picker; tapping it again closes it.
      open = ctl.tool === id && open === 'picker' ? null : 'picker';
    } else if (open === 'picker') {
      open = null;
    }
    ctl.setTool(id);
  }

  function toolSlot(id: ToolId): Slot {
    const def = TOOLS.find((t) => t.id === id)!;
    return { tool: id, icon: def.icon, label: def.label };
  }

  const run = (fn:(e: EditorController['engine']) => void) => () => {
    ctl.act(fn);
    ctl.refreshSelection();
  };

  const slots: Slot[] = $derived(
    extra
      ? [
          ...EXTRA_TOOLS.map(toolSlot),
          { icon: 'undo', label: { es: 'Deshacer', en: 'Undo' }, run: run((e) => e.undo()), disabled: !ctl.canUndo },
          { icon: 'redo', label: { es: 'Rehacer', en: 'Redo' }, run: run((e) => e.redo()), disabled: !ctl.canRedo },
          { icon: 'fit', label: { es: 'Ajustar a la vista', en: 'Fit view' }, run: run((e) => e.fit_view(32)) },
          { icon: 'image', label: { es: 'Insertar imagen', en: 'Insert image' }, run: onimage },
          {
            icon: theme.mode === 'dark' ? 'sun' : 'moon',
            label: theme.mode === 'dark' ? { es: 'Tema claro', en: 'Light theme' } : { es: 'Tema oscuro', en: 'Dark theme' },
            run: toggleTheme,
          },
        ]
      : [
          ...MAIN_TOOLS.flat().map(toolSlot),
          { icon: 'menu', label: { es: 'Menú', en: 'Menu' }, run: onmenu },
        ],
  );

  /** The active tool lives in the set that isn't shown: flag it on the "T" button. */
  const toolElsewhere = $derived(extra ? MAIN_TOOLS.flat().includes(ctl.tool) : EXTRA_TOOLS.includes(ctl.tool));
</script>

<div class={['mobile-bar', { hidden }]}>
  {#if open}
    <div class={['sheet', { picker: open === 'picker' }]} role="dialog" aria-label={tabs.find((t) => t.id === open)?.label}>
      {#if open === 'picker'}
        {#if ctl.tool === Tool.Icon}
          <IconPicker {ctl} autofocus={false} />
        {:else if ctl.tool === Tool.Table}
          <TablePicker {ctl} />
        {:else if ctl.tool === Tool.Polygon}
          <ShapePicker {ctl} />
        {/if}
      {:else}
        <StyleInspector {ctl} tab={open} />
      {/if}
    </div>
  {/if}

  <div class="tabs" role="tablist">
    {#each tabs as t (t.id)}
      <button
        role="tab"
        class={['tab', { active: open === t.id }]}
        aria-selected={open === t.id}
        onclick={() => toggle(t.id)}>{t.label}</button
      >
    {/each}
  </div>

  <div class="grid">
    <button
      class={['slot', 'more', { active: extra }]}
      aria-pressed={extra}
      aria-label={extra ? tr({ es: 'Herramientas principales', en: 'Main tools' }) : tr({ es: 'Más herramientas', en: 'More tools' })}
      title={extra ? tr({ es: 'Herramientas principales', en: 'Main tools' }) : tr({ es: 'Más herramientas', en: 'More tools' })}
      onclick={() => (extra = !extra)}
    >
      <Icon name={extra ? 'back' : 'moreTools'} size={22} />
      {#if toolElsewhere}<span class="dot" aria-hidden="true"></span>{/if}
    </button>
    {#each slots as s, i (i)}
      {#if 'tool' in s}
        <button
          class={['slot', { active: ctl.tool === s.tool }]}
          aria-label={tr(s.label)}
          aria-pressed={ctl.tool === s.tool}
          title={tr(s.label)}
          onclick={() => pickTool(s.tool)}
        >
          <Icon name={s.icon} size={22} />
        </button>
      {:else}
        <button
          class={['slot', { active: s.icon === 'menu' && menuOpen }]}
          aria-label={tr(s.label)}
          title={tr(s.label)}
          disabled={s.disabled}
          onclick={s.run}
        >
          <Icon name={s.icon} size={22} />
        </button>
      {/if}
    {/each}
  </div>
</div>

<style>
  .mobile-bar {
    position: relative;
    z-index: 55;
    flex: 0 0 auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px 8px max(8px, env(safe-area-inset-bottom));
    background: var(--db-panel);
    border-top: 1px solid var(--db-border);
    font-size: 13px;
    user-select: none;
    -webkit-user-select: none;
  }
  .mobile-bar.hidden {
    display: none;
  }

  /* ----- options sheet, over the bottom of the canvas ----- */
  .sheet {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 100%;
    max-height: 45dvh;
    overflow-y: auto;
    overscroll-behavior: contain;
    background: var(--db-panel);
    border-top: 1px solid var(--db-border);
    border-radius: 14px 14px 0 0;
    box-shadow: 0 -8px 24px rgba(30, 30, 60, 0.12);
    /* Larger touch targets for the inspector and pickers. */
    --swatch-size: 32px;
    --seg-height: 36px;
    --picker-cols: 8;
    --sidebar-pad-right: 14px;
  }
  .sheet :global(.inspector) {
    padding-left: 14px;
  }
  /* The icon library scrolls inside, so its search box stays put. */
  .sheet.picker {
    height: 45dvh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .sheet.picker > :global(*) {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }

  /* ----- tabs ----- */
  .tabs {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: minmax(0, 1fr);
    gap: 6px;
  }
  .tab {
    height: 34px;
    border: 1px solid var(--db-border);
    border-radius: 8px;
    background: var(--db-surface);
    color: var(--db-text);
    font: inherit;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: pointer;
  }
  .tab.active {
    background: var(--db-active-bg);
    border-color: var(--db-active-border);
    color: var(--db-accent-text);
  }

  /* ----- tools: "T" spans both rows, then 5 slots per row ----- */
  .grid {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    grid-template-rows: repeat(2, 46px);
    gap: 6px;
  }
  .slot {
    position: relative;
    display: grid;
    place-items: center;
    padding: 0;
    border: 1px solid var(--db-border);
    border-radius: 10px;
    background: var(--db-surface);
    color: var(--db-text-strong);
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
  }
  .slot.active {
    background: var(--db-active-bg);
    border-color: var(--db-active-border);
    color: var(--db-accent-text);
  }
  .slot:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .more {
    grid-row: span 2;
  }
  .dot {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--db-accent);
  }
</style>

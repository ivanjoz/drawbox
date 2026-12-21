<script lang="ts" module>
  import { Tool, type ToolId } from '../canvas/protocol';
  import type { Text } from '../i18n.svelte';

  type ToolDef = { id: ToolId; icon: string; label: Text; key: string };

  /** Tools by palette row. */
  export const TOOL_ROWS: ToolDef[][] = [
    [
      { id: Tool.Select, icon: 'select', label: { es: 'Seleccionar / Mover', en: 'Select / Move' }, key: 'V' },
      { id: Tool.Hand, icon: 'hand', label: { es: 'Mano / Desplazar', en: 'Hand / Pan' }, key: 'H' },
      { id: Tool.Rect, icon: 'rect', label: { es: 'Rectángulo (Proceso)', en: 'Rectangle (Process)' }, key: 'R' },
      { id: Tool.Diamond, icon: 'diamond', label: { es: 'Rombo (Decisión)', en: 'Diamond (Decision)' }, key: 'D' },
      { id: Tool.Ellipse, icon: 'ellipse', label: { es: 'Elipse (Inicio/Fin)', en: 'Ellipse (Start/End)' }, key: 'O' },
    ],
    [
      { id: Tool.Arrow, icon: 'arrow', label: { es: 'Flecha / Conector', en: 'Arrow / Connector' }, key: 'A' },
      { id: Tool.Line, icon: 'line', label: { es: 'Línea', en: 'Line' }, key: 'L' },
      { id: Tool.Text, icon: 'text', label: { es: 'Texto', en: 'Text' }, key: 'T' },
      { id: Tool.Eraser, icon: 'eraser', label: { es: 'Borrador', en: 'Eraser' }, key: 'E' },
      {
        id: Tool.Polygon,
        icon: 'shapes',
        label: { es: 'Figuras (triángulos, estrellas, flechas…)', en: 'Shapes (triangles, stars, arrows…)' },
        key: 'F',
      },
    ],
    [
      { id: Tool.Freehand, icon: 'pencil', label: { es: 'Mano alzada', en: 'Freehand' }, key: 'P' },
      {
        id: Tool.Shape,
        icon: 'drawShape',
        label: {
          es: 'Dibujar a forma (bosqueja un rectángulo, rombo, elipse o flecha)',
          en: 'Draw-to-Shape (sketch a box, diamond, ellipse or arrow)',
        },
        key: 'S',
      },
      { id: Tool.Icon, icon: 'iconLibrary', label: { es: 'Iconos', en: 'Icons' }, key: 'I' },
      { id: Tool.Table, icon: 'table', label: { es: 'Tabla', en: 'Table' }, key: 'G' },
    ],
  ];

  /** Every tool, for keyboard shortcuts. */
  export const TOOLS: ToolDef[] = TOOL_ROWS.flat();
</script>

<script lang="ts">
  import type { EditorController } from '../editor.svelte';
  import { tr } from '../i18n.svelte';
  import Icon from './Icon.svelte';

  let { ctl }: { ctl: EditorController } = $props();
</script>

<section class="tools">
  {#each TOOL_ROWS as row, r (r)}
    <div class="grid">
      {#each row as t (t.id)}
        <button
          class={['tool', { active: ctl.tool === t.id }]}
          title="{tr(t.label)} — {t.key}"
          aria-label={tr(t.label)}
          aria-pressed={ctl.tool === t.id}
          onclick={() => ctl.setTool(t.id)}
        >
          <Icon name={t.icon} />
          <span class="key">{t.key}</span>
        </button>
      {/each}
    </div>
  {/each}
</section>

<style>
  .tools {
    display: flex;
    flex-direction: column;
    gap: 0;
    padding: 10px var(--sidebar-pad-right, 12px) 10px 12px;
    border-bottom: 1px solid var(--db-divider);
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
    color: var(--db-text-strong);
    cursor: pointer;
  }
  .tool:hover {
    background: var(--db-hover);
  }
  .tool.active {
    background: var(--db-active-bg);
    color: var(--db-accent-text);
  }
  .key {
    position: absolute;
    right: 3px;
    bottom: 1px;
    font-size: 9px;
    color: var(--db-text-muted);
  }
</style>

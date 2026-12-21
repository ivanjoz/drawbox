<!--
  Shape library, shown in the sidebar while the Shapes tool is active:
  triangles, polygons, a star, flowchart symbols and block arrows. Click one
  to add it at the centre of the canvas, or drag it onto the canvas to drop it
  there; dragging on the canvas draws the highlighted (last used) one. Every
  shape takes a fill and a label, and connectors attach to its outline.
-->
<script lang="ts">
  import { Engine } from '../engine';
  import { SHAPE_DRAG_TYPE } from '../canvas/protocol';
  import type { EditorController } from '../editor.svelte';
  import { tr, type Text } from '../i18n.svelte';
  import T from './T.svelte';

  let { ctl }: { ctl: EditorController } = $props();

  /** Preset numbers match `engine/src/shapes.rs`. */
  const GROUPS: { title: Text; shapes: { id: number; label: Text }[] }[] = [
    {
      title: { es: 'Básicas', en: 'Basic' },
      shapes: [
        { id: 0, label: { es: 'Triángulo', en: 'Triangle' } },
        { id: 1, label: { es: 'Triángulo rectángulo', en: 'Right triangle' } },
        { id: 2, label: { es: 'Pentágono', en: 'Pentagon' } },
        { id: 3, label: { es: 'Hexágono', en: 'Hexagon' } },
        { id: 4, label: { es: 'Octágono', en: 'Octagon' } },
        { id: 5, label: { es: 'Estrella', en: 'Star' } },
        { id: 6, label: { es: 'Cruz', en: 'Cross' } },
      ],
    },
    {
      title: { es: 'Diagrama de flujo', en: 'Flowchart' },
      shapes: [
        { id: 7, label: { es: 'Paralelogramo (entrada/salida)', en: 'Parallelogram (input/output)' } },
        { id: 8, label: { es: 'Trapecio (operación manual)', en: 'Trapezoid (manual operation)' } },
        { id: 9, label: { es: 'Cilindro (base de datos)', en: 'Cylinder (database)' } },
        { id: 10, label: { es: 'Documento', en: 'Document' } },
        { id: 11, label: { es: 'Globo de diálogo', en: 'Callout' } },
        { id: 12, label: { es: 'Chevrón', en: 'Chevron' } },
        { id: 13, label: { es: 'Paso (pentágono flecha)', en: 'Step (arrow pentagon)' } },
      ],
    },
    {
      title: { es: 'Flechas', en: 'Arrows' },
      shapes: [
        { id: 14, label: { es: 'Flecha derecha', en: 'Right arrow' } },
        { id: 15, label: { es: 'Flecha izquierda', en: 'Left arrow' } },
        { id: 16, label: { es: 'Flecha arriba', en: 'Up arrow' } },
        { id: 17, label: { es: 'Flecha abajo', en: 'Down arrow' } },
        { id: 18, label: { es: 'Flecha doble', en: 'Double arrow' } },
      ],
    },
  ];

  const PREVIEW = 22;
  /** Preview path per preset, from the engine's own outlines. */
  const paths = new Map(GROUPS.flatMap((g) => g.shapes).map((s) => [s.id, Engine.shape_svg_path(s.id, PREVIEW, PREVIEW)]));

  function ondragstart(e: DragEvent, id: number) {
    if (!e.dataTransfer) return;
    e.dataTransfer.setData(SHAPE_DRAG_TYPE, String(id));
    e.dataTransfer.effectAllowed = 'copy';
  }
</script>

<section class="picker">
  {#each GROUPS as group (group.title.en)}
    <h3>{tr(group.title)}</h3>
    <div class="grid">
      {#each group.shapes as shape (shape.id)}
        <button
          class={['shape', { current: ctl.polygonShape === shape.id }]}
          title={tr(shape.label)}
          aria-label={tr({ es: `Agregar ${shape.label.es.toLowerCase()}`, en: `Add ${shape.label.en.toLowerCase()}` })}
          draggable="true"
          ondragstart={(e) => ondragstart(e, shape.id)}
          onclick={() => ctl.insertPolygon(shape.id)}
        >
          <svg viewBox="-2 -2 {PREVIEW + 4} {PREVIEW + 4}" width="26" height="26" aria-hidden="true">
            <path d={paths.get(shape.id)} />
          </svg>
        </button>
      {/each}
    </div>
  {/each}

  <p class="footer">
    <T es="Clic para agregar · arrastra al lienzo." en="Click to add · drag onto the canvas." />
    <T
      es="También puedes arrastrar en el lienzo para dibujar la figura resaltada. Doble clic dentro de una figura para escribir."
      en="You can also drag on the canvas to draw the highlighted shape. Double-click inside a shape to type."
    />
  </p>
</section>

<style>
  .picker {
    padding: 10px var(--sidebar-pad-right, 12px) 12px 12px;
  }
  h3 {
    margin: 10px 0 4px;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--db-text-muted);
  }
  h3:first-child {
    margin-top: 2px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(var(--picker-cols, 6), 1fr);
    gap: 2px;
  }
  .shape {
    aspect-ratio: 1;
    display: grid;
    place-items: center;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--db-text-strong);
    cursor: grab;
  }
  .shape:hover {
    background: var(--db-hover);
    border-color: var(--db-active-border);
    color: var(--db-accent-text);
  }
  .shape.current {
    border-color: var(--db-active-border);
    color: var(--db-accent-text);
  }
  .shape svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .footer {
    margin: 12px 0 0;
    font-size: 10.5px;
    line-height: 1.4;
    color: var(--db-text-muted);
  }
</style>

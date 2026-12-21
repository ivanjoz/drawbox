<!--
  Inline HTML <textarea> mounted over the canvas while a label or text node is
  being edited. Geometry comes from the engine in screen pixels; on blur,
  Escape or Ctrl/Cmd+Enter the text is committed back to Rust.

  Text nodes get two handles: the right one fixes the box width (the text then
  word-wraps), the bottom one sets a minimum height (the box still grows as
  the text does). Double-clicking a handle resets it to "fit content".
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import type { TextEditState } from '../editor.svelte';
  import { tr } from '../i18n.svelte';
  import { FONT_FAMILY, LABEL_PADDING, LINE_HEIGHT, TEXT_BG_PAD } from './protocol';
  import { measureText, wrapLines, wrapRanges } from './renderer';
  import { LIGHT, rgbToHex, type Palette } from './themeColors';

  interface Props {
    edit: TextEditState;
    zoom: number;
    /** Display colours of the current theme, so the text matches the canvas. */
    palette?: Palette;
    /** `w`/`h`/`minH` in world units. */
    oncommit: (text: string, w: number, h: number, wrap: boolean, minH: number) => void;
    /** Table cells only: Tab / Shift+Tab on cell `cell` of table `nodeId`, after it was committed. */
    ontab?: (nodeId: number, cell: number, back: boolean) => void;
  }
  let { edit, zoom, palette = LIGHT, oncommit, ontab }: Props = $props();

  const isTextNode = $derived(edit.mode === 0);
  const TEXT_ALIGNS = ['left', 'center', 'right'] as const;

  // svelte-ignore state_referenced_locally
  let value = $state(edit.text);
  // Text node box in world units, so it survives zooming mid-edit.
  // svelte-ignore state_referenced_locally
  let wrapW = $state<number | null>(edit.wrap ? edit.w / zoom : null);
  // svelte-ignore state_referenced_locally
  let minH = $state(edit.minH / zoom);
  let el: HTMLTextAreaElement;
  let done = false;

  let measureCtx: CanvasRenderingContext2D | null = null;
  function ctxAt(fs: number): CanvasRenderingContext2D {
    measureCtx ??= document.createElement('canvas').getContext('2d')!;
    measureCtx.font = `${fs}px ${FONT_FAMILY}`;
    return measureCtx;
  }
  function wrappedLineCount(text: string, fs: number, width: number): number {
    return wrapLines(ctxAt(fs), text || ' ', width).length;
  }

  /** Text index of the caret position closest to screen point (px, py). */
  function caretAt(px: number, py: number): number {
    const fs = edit.fontSize;
    const ctx = ctxAt(fs);
    const wrapWidth = isTextNode ? (wrapW !== null ? box.width : 0) : box.width;
    const lines = wrapRanges(ctx, value, wrapWidth);
    const k = Math.min(Math.max(Math.floor((py - box.top) / (fs * LINE_HEIGHT)), 0), lines.length - 1);
    const [start, end] = lines[k];
    const line = value.slice(start, end);
    const lineLeft = box.left + ((box.width - ctx.measureText(line).width) * edit.halign) / 2;
    const dx = px - lineLeft;
    // First caret slot whose x passes the click, rounded to the nearer side.
    let prev = 0;
    for (let i = 1; i <= line.length; i++) {
      const x = ctx.measureText(line.slice(0, i)).width;
      if (x >= dx) return start + (dx - prev < x - dx ? i - 1 : i);
      prev = x;
    }
    return end;
  }

  const box = $derived.by(() => {
    const fs = edit.fontSize;
    const lh = fs * LINE_HEIGHT;
    if (isTextNode) {
      let width: number;
      let contentH: number;
      if (wrapW !== null) {
        width = wrapW * zoom;
        contentH = wrappedLineCount(value, fs, width) * lh;
      } else {
        const m = measureText(value || ' ', fs);
        // Left-aligned: room for the caret at the end of the longest line.
        // Centred/right: exact, so the lines sit where they will be drawn.
        width = m.w + (edit.halign === 0 ? fs : 0);
        contentH = m.h;
      }
      return { left: edit.x, top: edit.y, width, height: Math.max(contentH, lh, minH * zoom) };
    }
    if (edit.mode === 2) {
      // Icon caption: wrapped at the box width, growing down from its top.
      const height = wrappedLineCount(value, fs, edit.w) * lh;
      return { left: edit.x, top: edit.y, width: edit.w, height };
    }
    const width = Math.max(edit.w - LABEL_PADDING * 2 * zoom, fs * 2);
    const height = wrappedLineCount(value, fs, width) * lh;
    return { left: edit.x + (edit.w - width) / 2, top: edit.y + (edit.h - height) / 2, width, height };
  });

  /** CSS colour of a document colour, as the canvas displays it. */
  const rgba = (rgb: number, a: number) => {
    const c = palette.map(rgb);
    return `rgba(${(c >> 16) & 255}, ${(c >> 8) & 255}, ${c & 255}, ${a})`;
  };

  // Text node background + border, mirroring `Node::text_background` in state.rs.
  const bg = $derived.by(() => {
    if (!isTextNode || (edit.bgAlpha <= 0 && edit.borderWidth <= 0)) return null;
    const p = edit.fontSize * TEXT_BG_PAD;
    const w = box.width + 2 * p;
    const h = box.height + 2 * p;
    const r = edit.rounded ? Math.min(Math.min(w, h) * 0.25, 32 * zoom) : 0;
    // The canvas strokes centred on the outline: grow by half the border.
    const b = edit.borderWidth / 2;
    return {
      left: box.left - p - b,
      top: box.top - p - b,
      width: w + 2 * b,
      height: h + 2 * b,
      radius: r + b,
      color: edit.bgAlpha > 0 ? rgba(edit.bgRgb, edit.bgAlpha) : 'transparent',
      border: edit.borderWidth > 0 ? `${edit.borderWidth}px solid ${rgba(edit.borderRgb, edit.borderAlpha)}` : 'none',
    };
  });

  function commit() {
    if (done) return;
    done = true;
    const worldFs = edit.fontSize / zoom;
    if (isTextNode && wrapW !== null) {
      oncommit(value, wrapW, box.height / zoom, true, minH);
      return;
    }
    const m = measureText(value, worldFs);
    oncommit(value, m.w, isTextNode ? Math.max(m.h, minH) : m.h, false, isTextNode ? minH : 0);
  }

  function onkeydown(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape' || (e.key === 'Enter' && (e.ctrlKey || e.metaKey))) {
      e.preventDefault();
      commit();
    } else if (e.key === 'Tab' && edit.cell >= 0 && ontab) {
      e.preventDefault();
      commit();
      ontab(edit.nodeId, edit.cell, e.shiftKey);
    }
  }

  // ----- box handles -----
  let drag: { axis: 'x' | 'y'; startX: number; startY: number; startW: number; startH: number } | null = null;

  function handleDown(ev: PointerEvent, axis: 'x' | 'y') {
    ev.preventDefault();
    ev.stopPropagation();
    (ev.currentTarget as HTMLElement).setPointerCapture(ev.pointerId);
    drag = { axis, startX: ev.clientX, startY: ev.clientY, startW: box.width / zoom, startH: box.height / zoom };
  }

  function handleMove(ev: PointerEvent) {
    ev.stopPropagation();
    if (!drag) return;
    const worldFs = edit.fontSize / zoom;
    if (drag.axis === 'x') {
      wrapW = Math.max(worldFs * 2, drag.startW + (ev.clientX - drag.startX) / zoom);
    } else {
      minH = Math.max(0, drag.startH + (ev.clientY - drag.startY) / zoom);
    }
  }

  function handleUp(ev: PointerEvent) {
    ev.stopPropagation();
    drag = null;
    el.focus();
  }

  function handleReset(ev: MouseEvent, axis: 'x' | 'y') {
    ev.stopPropagation();
    if (axis === 'x') wrapW = null;
    else minH = 0;
    el.focus();
  }

  onMount(() => {
    el.focus();
    // Opened by clicking an existing label: caret where the user clicked.
    if (Number.isFinite(edit.clickX) && Number.isFinite(edit.clickY)) {
      const i = caretAt(edit.clickX, edit.clickY);
      el.setSelectionRange(i, i);
    } else {
      el.select();
    }
  });
</script>

{#if bg}
  <div
    class="text-bg"
    style:left="{bg.left}px"
    style:top="{bg.top}px"
    style:width="{bg.width}px"
    style:height="{bg.height}px"
    style:border-radius="{bg.radius}px"
    style:background={bg.color}
    style:border={bg.border}
  ></div>
{/if}

<textarea
  bind:this={el}
  bind:value
  class="text-overlay"
  spellcheck="false"
  style:left="{box.left}px"
  style:top="{box.top}px"
  style:width="{box.width}px"
  style:height="{box.height}px"
  style:font-size="{edit.fontSize}px"
  style:line-height={LINE_HEIGHT}
  style:font-family={FONT_FAMILY}
  style:text-align={TEXT_ALIGNS[edit.halign] ?? 'left'}
  style:color={rgbToHex(palette.map(edit.color))}
  onblur={commit}
  {onkeydown}
  onpointerdown={(e) => e.stopPropagation()}
  onpointermove={(e) => e.stopPropagation()}
  onpointerup={(e) => e.stopPropagation()}
  ondblclick={(e) => e.stopPropagation()}
></textarea>

{#if isTextNode}
  {#each ['x', 'y'] as const as axis (axis)}
    <!-- mousedown preventDefault keeps focus in the textarea (no blur = no commit).
         Pointer-only affordance: the keyboard user keeps typing in the textarea. -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="handle {axis}"
      title={axis === 'x'
        ? tr({ es: 'Arrastra: ancho del cuadro · Doble clic: ajustar al texto', en: 'Drag: box width · Double-click: fit text' })
        : tr({ es: 'Arrastra: altura mínima · Doble clic: ajustar al texto', en: 'Drag: minimum height · Double-click: fit text' })}
      style:left="{axis === 'x' ? box.left + box.width + 3 : box.left + box.width / 2}px"
      style:top="{axis === 'x' ? box.top + box.height / 2 : box.top + box.height + 3}px"
      onmousedown={(e) => e.preventDefault()}
      onpointerdown={(e) => handleDown(e, axis)}
      onpointermove={handleMove}
      onpointerup={handleUp}
      onpointercancel={handleUp}
      ondblclick={(e) => handleReset(e, axis)}
    ></div>
  {/each}
{/if}

<style>
  .text-overlay {
    position: absolute;
    margin: 0;
    padding: 0;
    border: none;
    outline: 1px dashed rgba(105, 101, 219, 0.6);
    outline-offset: 2px;
    background: transparent;
    resize: none;
    overflow: hidden;
    white-space: pre-wrap;
    word-break: normal;
    z-index: 5;
  }
  .text-bg {
    position: absolute;
    box-sizing: border-box;
    z-index: 4;
    pointer-events: none;
  }
  .handle {
    position: absolute;
    z-index: 6;
    background: var(--db-surface, #fff);
    border: 1.5px solid var(--db-accent, #6965db);
    border-radius: 3px;
    transform: translate(-50%, -50%);
    touch-action: none;
  }
  .handle.x {
    width: 8px;
    height: 18px;
    cursor: ew-resize;
  }
  .handle.y {
    width: 18px;
    height: 8px;
    cursor: ns-resize;
  }
  .handle:hover {
    background: var(--db-active-bg, #e0dfff);
  }
</style>

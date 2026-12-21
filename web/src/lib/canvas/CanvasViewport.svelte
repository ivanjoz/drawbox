<!--
  Dual-layer canvas host + pointer bridge.

  Bottom `static` canvas: grid, committed shapes, edges, labels — redrawn only
  when the engine reports DIRTY_STATIC (scene edits, pan, zoom).
  Top `interactive` canvas: hover, anchors, selection, previews — redrawn on
  DIRTY_INTERACTIVE. Pointer/wheel events are forwarded to Rust untouched; JS
  never holds scene state.
-->
<script lang="ts">
  import { flushSync, onMount, untrack, type Snippet } from 'svelte';
  import type { Engine } from '../engine';
  import { tr } from '../i18n.svelte';
  import { drawRenderList } from './renderer';
  import { imageResolver } from './images';
  import { LIGHT, type Palette } from './themeColors';
  import { CURSORS, DIRTY_CURSOR, DIRTY_INTERACTIVE, DIRTY_STATIC, Tool } from './protocol';

  interface Props {
    engine: Engine;
    memory: WebAssembly.Memory;
    /** Mount the interactive overlay layer (false for a static viewer). */
    interactiveLayer?: boolean;
    /** Forward pointer/wheel input to the engine. */
    captureInput?: boolean;
    /** Lets the canvas own touch gestures (disable browser scrolling on it). */
    ownTouch?: boolean;
    /** Space-bar held: pointer drags pan regardless of tool. */
    spacePan?: boolean;
    /** Called after each frame with the engine's dirty flags. */
    onframe?: (flags: number) => void;
    /** Called when the container is resized (CSS pixels). */
    onresize?: (width: number, height: number) => void;
    /** Right-click on the canvas, in viewport CSS pixels. */
    oncontextmenu?: (x: number, y: number) => void;
    /** Display colours of the current theme (LIGHT by default). */
    palette?: Palette;
    children?: Snippet;
  }

  let {
    engine,
    memory,
    interactiveLayer = true,
    captureInput = true,
    ownTouch = true,
    spacePan = false,
    onframe,
    onresize,
    oncontextmenu,
    palette = LIGHT,
    children,
  }: Props = $props();

  let container: HTMLDivElement;
  let staticCanvas: HTMLCanvasElement;
  let interactiveCanvas = $state<HTMLCanvasElement>();
  let cursor = $state('default');

  let width = 0;
  let height = 0;
  let dpr = 1;
  let raf = 0;
  let alive = true;

  /** Schedules a frame; call after any engine mutation made outside this component. */
  export function requestRender(): void {
    if (!raf && alive) raf = requestAnimationFrame(frame);
  }

  /** Forces both layers to redraw on the next frame. */
  export function invalidate(): void {
    forceAll = true;
    requestRender();
  }
  let forceAll = true;

  /** Last pointer position over the canvas (CSS px), null once it leaves. */
  let pointer: [number, number] | null = null;

  /** Viewport size and the pointer position, both in CSS pixels. */
  export function viewportInfo(): { width: number; height: number; pointer: [number, number] | null } {
    return { width, height, pointer };
  }

  /** Converts client (page) coordinates to viewport CSS pixels. */
  export function toLocal(clientX: number, clientY: number): [number, number] {
    const r = container.getBoundingClientRect();
    return [clientX - r.left, clientY - r.top];
  }

  // Pictures decode asynchronously; repaint the static layer when one lands.
  const images = $derived(imageResolver(engine, () => invalidate()));

  function paint(canvas: HTMLCanvasElement | undefined, ptr: number, len: number, strings: () => string[]) {
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    // Zero-copy view straight into Wasm linear memory. Created fresh each
    // frame because the buffer is detached whenever memory grows.
    const buf = new Float32Array(memory.buffer, ptr, len);
    drawRenderList(ctx, buf, strings(), { dpr, width, height, images, palette });
  }

  function frame() {
    raf = 0;
    if (!alive) return;
    let flags = engine.take_dirty();
    if (forceAll) {
      flags |= DIRTY_STATIC | DIRTY_INTERACTIVE;
      forceAll = false;
    }
    if (flags & DIRTY_STATIC) {
      engine.build_static();
      paint(staticCanvas, engine.static_ptr(), engine.static_len(), () => engine.static_strings());
    }
    if (flags & DIRTY_INTERACTIVE && interactiveLayer) {
      engine.build_interactive();
      paint(interactiveCanvas, engine.interactive_ptr(), engine.interactive_len(), () => engine.interactive_strings());
    }
    if (flags & DIRTY_CURSOR) cursor = CURSORS[engine.cursor()] ?? 'default';
    onframe?.(flags);
  }

  function resize() {
    const rect = container.getBoundingClientRect();
    width = Math.max(1, rect.width);
    height = Math.max(1, rect.height);
    dpr = window.devicePixelRatio || 1;
    for (const c of [staticCanvas, interactiveCanvas]) {
      if (!c) continue;
      c.width = Math.round(width * dpr);
      c.height = Math.round(height * dpr);
    }
    engine.set_viewport(width, height);
    onresize?.(width, height);
    invalidate();
  }

  function local(e: PointerEvent | MouseEvent | WheelEvent): [number, number] {
    const r = container.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  }

  // ----- touch: two-finger pan / pinch zoom, long press, double tap -----

  const LONG_PRESS_MS = 500;
  /** A touch that moves farther than this (CSS px) is a drag, not a press or tap. */
  const TAP_SLOP = 10;
  const DOUBLE_TAP_MS = 350;

  /** Fingers on the canvas: where each went down and where it is now. */
  const touches = new Map<number, { start: [number, number]; at: [number, number] }>();
  /** Two-finger gesture in progress: the fingers' last midpoint and spread. */
  let pinch: { mid: [number, number]; dist: number } | null = null;
  /** Pointers whose input no longer reaches the engine (a pinch or long press took them over). */
  const ignored = new Set<number>();
  let pressTimer = 0;
  let lastTap: { t: number; x: number; y: number } | null = null;
  /** Type of the last pointer pressed, to tell a touch's emulated mouse events apart. */
  let lastPointerType = 'mouse';

  function pinchState(): { mid: [number, number]; dist: number } {
    const [a, b] = [...touches.values()].map((t) => t.at);
    return { mid: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], dist: Math.max(1, Math.hypot(a[0] - b[0], a[1] - b[1])) };
  }

  function clearPress() {
    clearTimeout(pressTimer);
    pressTimer = 0;
  }

  /**
   * Runs the frame now instead of on the next animation frame, and flushes the
   * UI, so a text editor opened by a tap is focused inside the touch event:
   * mobile browsers only raise the keyboard for focus given during a gesture.
   */
  function renderNow() {
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
    frame();
    flushSync();
  }

  function ontouchdown(e: PointerEvent, x: number, y: number): boolean {
    touches.set(e.pointerId, { start: [x, y], at: [x, y] });
    if (touches.size === 1) {
      // A long press with the Select tool opens the context menu.
      if (oncontextmenu && engine.tool() === Tool.Select) {
        const id = e.pointerId;
        pressTimer = window.setTimeout(() => {
          pressTimer = 0;
          const t = touches.get(id);
          if (!t || touches.size !== 1) return;
          engine.cancel_gesture();
          ignored.add(id);
          oncontextmenu?.(t.at[0], t.at[1]);
          requestRender();
        }, LONG_PRESS_MS);
      }
      return false;
    }
    // A second finger turns the gesture into a pan / zoom: drop whatever the
    // first finger started, and stop feeding any finger to the engine.
    clearPress();
    lastTap = null;
    if (!pinch) {
      engine.cancel_gesture();
      if (touches.size === 2) pinch = pinchState();
    }
    for (const id of touches.keys()) ignored.add(id);
    requestRender();
    return true;
  }

  function onpointerdown(e: PointerEvent) {
    if (!captureInput) return;
    lastPointerType = e.pointerType;
    // Commit an open inline text edit (its blur handler) before the engine
    // sees the press, so a new edit can't replace it unsaved.
    const active = document.activeElement;
    if (active instanceof HTMLTextAreaElement && container.contains(active)) active.blur();
    container.setPointerCapture(e.pointerId);
    const [x, y] = local(e);
    if (e.pointerType === 'touch' && ontouchdown(e, x, y)) return;
    engine.pointer_down(x, y, e.button, e.shiftKey, spacePan);
    requestRender();
  }

  function onpointermove(e: PointerEvent) {
    pointer = local(e);
    if (!captureInput) return;
    const [x, y] = pointer;
    const t = touches.get(e.pointerId);
    if (t) {
      t.at = [x, y];
      if (pressTimer && Math.hypot(x - t.start[0], y - t.start[1]) > TAP_SLOP) clearPress();
      if (pinch && touches.size >= 2) {
        const next = pinchState();
        engine.pinch(next.mid[0], next.mid[1], next.mid[0] - pinch.mid[0], next.mid[1] - pinch.mid[1], next.dist / pinch.dist);
        pinch = next;
        requestRender();
        return;
      }
    }
    if (ignored.has(e.pointerId)) return;
    engine.pointer_move(x, y, e.shiftKey, e.ctrlKey || e.metaKey);
    requestRender();
  }

  function onpointerup(e: PointerEvent) {
    if (!captureInput) return;
    if (container.hasPointerCapture(e.pointerId)) container.releasePointerCapture(e.pointerId);
    const [x, y] = local(e);
    const t = touches.get(e.pointerId);
    if (t) {
      touches.delete(e.pointerId);
      clearPress();
      // With a third finger down, carry on with the two that are left.
      if (touches.size < 2) pinch = null;
      else if (pinch) pinch = pinchState();
    }
    if (ignored.delete(e.pointerId)) {
      requestRender();
      return;
    }
    engine.pointer_up(x, y);
    if (!t) {
      requestRender();
      return;
    }
    // Touch: a second quick tap at the same spot is a double-click (browsers
    // don't reliably send dblclick for touch).
    const now = performance.now();
    const tap = Math.hypot(x - t.start[0], y - t.start[1]) <= TAP_SLOP;
    if (tap && lastTap && now - lastTap.t < DOUBLE_TAP_MS && Math.hypot(x - lastTap.x, y - lastTap.y) < TAP_SLOP * 2.5) {
      engine.double_click(x, y);
      lastTap = null;
    } else {
      lastTap = tap ? { t: now, x, y } : null;
    }
    renderNow();
  }

  function onpointerleave() {
    pointer = null;
    if (!captureInput) return;
    engine.pointer_leave();
    requestRender();
  }

  function ondblclick(e: MouseEvent) {
    // Touch double taps are detected in onpointerup.
    if (!captureInput || lastPointerType === 'touch') return;
    const [x, y] = local(e);
    engine.double_click(x, y);
    requestRender();
  }

  function oncontext(e: MouseEvent) {
    if (!captureInput) return;
    // Keep the browser's own menu (copy / paste…) inside the inline text editor.
    if (e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLInputElement) return;
    e.preventDefault();
    // A touch long press is handled by our own timer (iOS sends no contextmenu).
    if (!oncontextmenu || lastPointerType === 'touch') return;
    const [x, y] = local(e);
    oncontextmenu(x, y);
    requestRender();
  }

  function onwheel(e: WheelEvent) {
    if (!captureInput) return;
    const [x, y] = local(e);
    const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? height : 1;
    // Shift+wheel scrolls horizontally on mice that only have a vertical wheel.
    let dx = e.deltaX * unit;
    let dy = e.deltaY * unit;
    if (e.shiftKey && dx === 0) [dx, dy] = [dy, 0];
    if (engine.wheel(x, y, dx, dy, e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      requestRender();
    }
  }

  // Repaint both layers in the new colours when the theme changes.
  $effect(() => {
    void palette;
    untrack(invalidate);
  });

  // (Re)size when the overlay layer is mounted after a prop change.
  $effect(() => {
    if (interactiveCanvas && container) resize();
  });

  onMount(() => {
    const ro = new ResizeObserver(resize);
    ro.observe(container);
    container.addEventListener('wheel', onwheel, { passive: false });
    resize();
    return () => {
      alive = false;
      clearPress();
      ro.disconnect();
      container.removeEventListener('wheel', onwheel);
      if (raf) cancelAnimationFrame(raf);
      raf = 0;
    };
  });
</script>

<div
  class="viewport"
  bind:this={container}
  style:cursor
  style:touch-action={ownTouch ? 'none' : 'auto'}
  {onpointerdown}
  {onpointermove}
  {onpointerup}
  onpointercancel={onpointerup}
  {onpointerleave}
  {ondblclick}
  oncontextmenu={oncontext}
  role="application"
  aria-label={tr({ es: 'Lienzo de DrawBox', en: 'DrawBox canvas' })}
>
  <canvas class="layer" bind:this={staticCanvas}></canvas>
  {#if interactiveLayer}
    <canvas class="layer" bind:this={interactiveCanvas}></canvas>
  {/if}
  {@render children?.()}
</div>

<style>
  .viewport {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    user-select: none;
    -webkit-user-select: none;
    -webkit-touch-callout: none;
  }
  .layer {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
    pointer-events: none;
  }
</style>

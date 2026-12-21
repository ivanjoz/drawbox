<!--
  Compact right-click menu over the canvas: sections of icon buttons laid
  out in a grid (e.g. 2 columns of icon + short word, or a row of icon-only
  buttons). Positioned at `(x, y)` in the coordinates of its offset parent
  and nudged back inside it when it would overflow. Closes on any press
  outside it, a wheel, a window blur or resize.
-->
<script lang="ts" module>
  export interface MenuItem {
    icon: string;
    /** Short visible text; omit for an icon-only button. */
    label?: string;
    /** Tooltip / accessible name (defaults to `label`). */
    title?: string;
    danger?: boolean;
    disabled?: boolean;
    action: () => void;
  }
  export interface MenuSection {
    /** Titles shown above the grid: one spans every column, several sit one per column. */
    headings?: string[];
    /** Grid columns; items fill it row by row. */
    cols: number;
    items: MenuItem[];
  }
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';

  interface Props {
    x: number;
    y: number;
    sections: MenuSection[];
    onclose: () => void;
  }
  let { x, y, sections, onclose }: Props = $props();

  let menu: HTMLDivElement;
  let pos = $state<[number, number]>([0, 0]);

  /** Keeps the menu inside its offset parent. */
  function place() {
    const box = menu.getBoundingClientRect();
    const parent = (menu.offsetParent ?? document.body).getBoundingClientRect();
    const maxX = parent.width - box.width - 4;
    const maxY = parent.height - box.height - 4;
    pos = [Math.max(4, Math.min(x, maxX)), Math.max(4, Math.min(y, maxY))];
  }

  function run(item: MenuItem) {
    if (item.disabled) return;
    onclose();
    item.action();
  }

  onMount(() => {
    place();
    const outside = (e: Event) => {
      if (!(e.target instanceof Node && menu.contains(e.target))) onclose();
    };
    const close = () => onclose();
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('wheel', close, { passive: true });
    window.addEventListener('resize', close);
    window.addEventListener('blur', close);
    return () => {
      window.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('wheel', close);
      window.removeEventListener('resize', close);
      window.removeEventListener('blur', close);
    };
  });
</script>

<div
  bind:this={menu}
  class="ctx-menu"
  style:left="{pos[0]}px"
  style:top="{pos[1]}px"
  role="menu"
  tabindex="-1"
  oncontextmenu={(e) => e.preventDefault()}
>
  {#each sections as section, s (s)}
    <div class="grid" style:grid-template-columns="repeat({section.cols}, minmax(0, 1fr))">
      {#each section.headings ?? [] as heading, h (h)}
        <div class="heading" style:grid-column={section.headings?.length === 1 ? '1 / -1' : undefined}>{heading}</div>
      {/each}
      {#each section.items as item, i (i)}
        <button
          type="button"
          role="menuitem"
          class={['item', { danger: item.danger, 'icon-only': !item.label }]}
          disabled={item.disabled}
          title={item.title ?? item.label}
          aria-label={item.title ?? item.label}
          onclick={() => run(item)}
        >
          <Icon name={item.icon} size={16} />
          {#if item.label}<span class="label">{item.label}</span>{/if}
        </button>
      {/each}
    </div>
  {/each}
</div>

<style>
  .ctx-menu {
    position: absolute;
    z-index: 70;
    width: 196px;
    padding: 4px 5px 5px;
    border-radius: 10px;
    background: var(--db-surface);
    box-shadow:
      0 0 0 1px rgba(30, 30, 60, 0.08),
      0 10px 30px rgba(30, 30, 60, 0.18);
    font-size: 12.5px;
    color: var(--db-text-strong);
    user-select: none;
  }
  .grid {
    display: grid;
    gap: 2px;
  }
  .grid + .grid {
    margin-top: 4px;
    padding-top: 4px;
    border-top: 1px solid var(--db-divider);
  }
  .heading {
    padding: 3px 6px 2px;
    color: var(--db-text-muted);
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 5px 6px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .item.icon-only {
    justify-content: center;
    padding: 6px 0;
  }
  .item:hover:not(:disabled),
  .item:focus-visible {
    background: var(--db-hover);
    outline: none;
  }
  .item:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .item.danger {
    color: var(--db-danger);
  }
  .item.danger:hover:not(:disabled) {
    background: var(--db-danger-bg);
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>

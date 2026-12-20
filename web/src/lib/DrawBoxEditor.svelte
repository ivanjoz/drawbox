<!--
  Full editor: the left-docked sidebar plus the dual-layer canvas viewport.

  <DrawBoxEditor data={savedBase64} onchange={({ base64 }) => save(base64)} />
-->
<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { Engine, loadEngine } from './engine';
  import { EditorController } from './editor.svelte';
  import CanvasViewport from './canvas/CanvasViewport.svelte';
  import TextOverlay from './canvas/TextOverlay.svelte';
  import LeftSidebar from './ui/LeftSidebar.svelte';
  import MainMenu, { type ActionGroup, type CurrentDiagram, type MenuSection } from './ui/MainMenu.svelte';
  import { TOOLS } from './ui/ToolPalette.svelte';
  import { exportPng, exportSvg } from './canvas/export';
  import { IMAGE_TYPES, fetchImage, imageUrlFromHtml, imageUrlFromText, prepareImage } from './canvas/images';
  import { makeThumbnail, type DiagramStore } from './storage';

  interface Props {
    /** Initial document: colbin bytes or a Base64URL string. */
    data?: string | Uint8Array;
    /** Fired (debounced) after every committed change. */
    onchange?: (doc: { base64: string; bytes: number }) => void;
    /** Adds a "Preview in <DrawBoxRenderer />" menu entry. */
    onpreview?: (base64: string) => void;
    /** Enables the "My Diagrams" section of the main menu. */
    store?: DiagramStore;
    /** The saved diagram the canvas belongs to (bindable; persist it to reopen it). */
    current?: CurrentDiagram | null;
    class?: string;
    style?: string;
  }
  let {
    data,
    onchange,
    onpreview,
    store,
    current = $bindable(null),
    class: className = '',
    style = '',
  }: Props = $props();

  let memory = $state<WebAssembly.Memory>();
  let ctl = $state<EditorController>();
  let viewport = $state<CanvasViewport>();
  let spacePan = $state(false);
  /** Transient message shown as a toast over the canvas. */
  let toast = $state('');
  let fileInput: HTMLInputElement;
  let imageInput: HTMLInputElement;
  let dropping = $state(false);
  let fitted = false;
  let flashTimer = 0;
  let changeTimer = 0;
  let menuOpen = $state(false);
  let menuSection = $state<MenuSection>('actions');
  /** Base64 of `current` as last saved/opened; null when not linked to a saved diagram. */
  let savedB64: string | null = null;
  let dirty = $state(false);

  function isDirty(base64: string) {
    if (!store || !ctl) return false;
    return current && savedB64 !== null ? base64 !== savedB64 : ctl.engine.item_count() > 0;
  }

  /** True when there is nothing to lose, or the user agrees to lose it. */
  function confirmDiscard() {
    if (!ctl) return false;
    const lose = store ? isDirty(ctl.engine.export_colbin_base64()) : ctl.engine.item_count() > 0;
    return !lose || confirm(store ? 'Discard unsaved changes to the current diagram?' : 'Discard the current diagram?');
  }

  function flash(msg: string) {
    toast = msg;
    clearTimeout(flashTimer);
    flashTimer = window.setTimeout(() => (toast = ''), 2500);
  }

  function load(e: Engine, d: string | Uint8Array) {
    if (typeof d === 'string') e.import_colbin_base64(d);
    else e.import_colbin(d);
  }

  onMount(() => {
    let engine: Engine | null = null;
    let disposed = false;
    loadEngine().then((mem) => {
      if (disposed) return;
      engine = new Engine();
      if (data) {
        try {
          load(engine, data);
        } catch (err) {
          console.error(err);
          flash(`Could not load document: ${err}`);
        }
      }
      engine.take_dirty();
      const c = new EditorController(engine);
      c.itemCount = engine.item_count();
      memory = mem;
      ctl = c;
      linkCurrent();
    });
    return () => {
      disposed = true;
      clearTimeout(flashTimer);
      clearTimeout(changeTimer);
      // Child teardown (rAF cancel) has already run synchronously.
      queueMicrotask(() => engine?.free());
    };
  });

  $effect(() => {
    if (ctl && viewport) ctl.requestRender = () => viewport!.requestRender();
  });

  function onframe(flags: number) {
    if (!ctl) return;
    const before = ctl.revision;
    ctl.sync(flags);
    if (ctl.revision !== before) {
      clearTimeout(changeTimer);
      if (onchange || store) {
        changeTimer = window.setTimeout(() => {
          if (!ctl) return;
          const base64 = ctl.engine.export_colbin_base64();
          dirty = isDirty(base64);
          onchange?.({ base64, bytes: Math.floor((base64.length * 3) / 4) });
        }, 400);
      }
    }
  }

  // ----- saved diagrams -----

  /** On startup, resolves `current` against the store to know whether the canvas has unsaved edits. */
  async function linkCurrent() {
    if (!store || !current) return;
    try {
      const rec = await store.get(current.id);
      if (!rec) {
        current = null;
      } else {
        savedB64 = rec.data;
        current = { id: rec.id, name: rec.name };
      }
    } catch (err) {
      console.error(err);
    }
    if (ctl) dirty = isDirty(ctl.engine.export_colbin_base64());
  }

  async function openDiagram(id: string) {
    if (!ctl || !store) return;
    const rec = await store.get(id);
    if (!rec) throw new Error('That diagram no longer exists');
    if (!confirmDiscard()) return;
    ctl.engine.import_colbin_base64(rec.data);
    ctl.act((e) => e.fit_view(64));
    ctl.refreshSelection();
    current = { id: rec.id, name: rec.name };
    savedB64 = ctl.engine.export_colbin_base64();
    dirty = false;
    flash(`Opened “${rec.name}”`);
  }

  async function saveDiagram(name: string, asNew: boolean) {
    if (!ctl || !store) return;
    const data = ctl.engine.export_colbin_base64();
    const thumbnail = await makeThumbnail(ctl.engine.export_colbin());
    const saved = await store.save({ id: asNew ? undefined : current?.id, name, data, thumbnail });
    current = { id: saved.id, name: saved.name };
    savedB64 = data;
    dirty = false;
    flash(`Saved “${saved.name}”`);
  }

  function newDiagram() {
    if (!ctl || !confirmDiscard()) return;
    ctl.act((e) => e.clear());
    current = null;
    savedB64 = null;
    dirty = false;
  }

  // `current` can also change from the menu (deleting the open diagram) or the host.
  $effect(() => {
    if (!current) savedB64 = null;
    if (ctl) dirty = isDirty(untrack(() => ctl!.engine.export_colbin_base64()));
  });

  function openMenu(section?: MenuSection) {
    if (section) menuSection = section;
    menuOpen = true;
  }

  function onresize() {
    if (!ctl || fitted) return;
    fitted = true;
    if (ctl.engine.item_count() > 0) ctl.engine.fit_view(64);
    else ctl.engine.set_zoom(1);
  }

  // ----- keyboard shortcuts -----

  function isTyping(t: EventTarget | null) {
    const el = t as HTMLElement | null;
    return !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable);
  }

  function onkeydown(e: KeyboardEvent) {
    if (menuOpen) {
      // The dialog owns the keyboard; Escape closes it.
      if (e.key === 'Escape') {
        e.preventDefault();
        menuOpen = false;
      }
      return;
    }
    if (!ctl || ctl.textEdit || isTyping(e.target)) return;
    const mod = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    if (mod && key === 's' && store) {
      e.preventDefault();
      if (current) saveDiagram(current.name, false).catch((err) => flash(`Save failed: ${err}`));
      else openMenu('diagrams');
      return;
    }
    const run = (fn: (en: Engine) => void) => {
      e.preventDefault();
      ctl!.act(fn);
      ctl!.refreshSelection();
    };
    if (mod) {
      if (key === 'z') run((en) => (e.shiftKey ? en.redo() : en.undo()));
      else if (key === 'y') run((en) => en.redo());
      else if (key === 'd') run((en) => en.duplicate_selected());
      else if (key === 'a') run((en) => en.select_all());
      else if (key === '=' || key === '+') run((en) => en.zoom_in());
      else if (key === '-') run((en) => en.zoom_out());
      else if (key === '0') run((en) => en.set_zoom(1));
      return;
    }
    if (e.key === ' ') {
      e.preventDefault();
      spacePan = true;
      return;
    }
    if (e.key === 'Delete' || e.key === 'Backspace') return run((en) => en.delete_selected());
    if (e.key === 'Escape') return run((en) => en.cancel());
    if (e.shiftKey && e.code === 'Digit1') return run((en) => en.fit_view(48));
    const step = e.shiftKey ? 10 : 1;
    const arrows: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, -step],
      ArrowDown: [0, step],
    };
    if (arrows[e.key] && ctl.sel.count > 0) return run((en) => en.nudge(...arrows[e.key]));
    if (e.altKey || e.shiftKey) return;
    const tool = TOOLS.find((t) => t.key.toLowerCase() === key);
    if (tool) {
      e.preventDefault();
      ctl.setTool(tool.id);
    }
  }

  function onkeyup(e: KeyboardEvent) {
    if (e.key === ' ') spacePan = false;
  }

  // ----- images: paste, drop, insert -----

  /**
   * Adds a picture centred at `at` (viewport CSS px; default: the pointer, or
   * the viewport centre), at its natural size but no larger than 60% of the
   * visible area.
   */
  async function insertImage(source: Blob | Promise<Blob>, at?: [number, number]) {
    if (!ctl || !viewport) return;
    flash('Adding image…');
    try {
      const img = await prepareImage(await source);
      if (!ctl || !viewport) return;
      const { width, height, pointer } = viewport.viewportInfo();
      const zoom = ctl.engine.zoom();
      const fit = Math.min(1, (width * 0.6) / zoom / img.width, (height * 0.6) / zoom / img.height);
      const [sx, sy] = at ?? pointer ?? [width / 2, height / 2];
      ctl.act((e) => e.add_image(img.bytes, img.mime, img.width * fit, img.height * fit, sx, sy));
      ctl.refreshSelection();
    } catch (err) {
      flash(`Could not add image: ${err instanceof Error ? err.message : err}`);
    }
  }

  /**
   * Finds a picture in a clipboard or drag payload: an image file first
   * ("Copy image" in a browser, a screenshot, a file from disk), else an
   * `<img src>` in the HTML or a picture URL in the text, which is downloaded.
   */
  function imageFrom(dt: DataTransfer): Blob | Promise<Blob> | null {
    const file = [...dt.files].find((f) => IMAGE_TYPES.includes(f.type));
    if (file) return file;
    for (const item of dt.items) {
      if (item.kind === 'file' && IMAGE_TYPES.includes(item.type)) {
        const f = item.getAsFile();
        if (f) return f;
      }
    }
    const url =
      imageUrlFromHtml(dt.getData('text/html')) ??
      imageUrlFromText(dt.getData('text/uri-list').split('\n').find((l) => !l.startsWith('#')) ?? '') ??
      imageUrlFromText(dt.getData('text/plain'));
    return url ? fetchImage(url) : null;
  }

  function onpaste(e: ClipboardEvent) {
    if (!ctl || menuOpen || ctl.textEdit || isTyping(e.target) || !e.clipboardData) return;
    const image = imageFrom(e.clipboardData);
    if (!image) return;
    e.preventDefault();
    insertImage(image);
  }

  function hasDroppable(e: DragEvent) {
    const types = e.dataTransfer?.types ?? [];
    return types.includes('Files') || types.includes('text/uri-list') || types.includes('text/html');
  }

  function ondragover(e: DragEvent) {
    if (!hasDroppable(e)) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = menuOpen ? 'none' : 'copy';
    dropping = !menuOpen;
  }

  function ondrop(e: DragEvent) {
    dropping = false;
    if (!e.dataTransfer || !viewport || !hasDroppable(e)) return;
    // Never let the browser navigate away to a dropped file.
    e.preventDefault();
    if (menuOpen) return;
    const image = imageFrom(e.dataTransfer);
    if (image) insertImage(image, viewport.toLocal(e.clientX, e.clientY));
    else flash('Only PNG, JPEG, WebP or GIF images can be dropped here');
  }

  // ----- file menu -----

  function download(name: string, blob: Blob) {
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  async function importFile(file: File) {
    if (!ctl) return;
    const en = ctl.engine;
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      const text = new TextDecoder().decode(bytes.subarray(0, 64)).trimStart();
      if (file.name.endsWith('.json') || text.startsWith('{')) en.import_json(new TextDecoder().decode(bytes));
      else if (/^[A-Za-z0-9_\-+/=\s]+$/.test(new TextDecoder().decode(bytes)) && !file.name.endsWith('.colbin'))
        en.import_colbin_base64(new TextDecoder().decode(bytes));
      else en.import_colbin(bytes);
      ctl.act((x) => x.fit_view(64));
      // An imported file is a new, unsaved diagram.
      current = null;
      savedB64 = null;
      flash(`Imported ${file.name}`);
    } catch (err) {
      flash(`Import failed: ${err}`);
    }
  }

  /** Download name: the saved diagram's name, made filesystem-safe. */
  const fileBase = () => (current?.name ?? '').replace(/[\\/:*?"<>|]+/g, '-').trim() || 'diagram';

  const groups: ActionGroup[] = $derived.by(() => {
    const out: ActionGroup[] = [
      {
        title: 'Diagram',
        items: [
          { label: 'New diagram', hint: 'Start from an empty canvas', icon: 'filePlus', action: newDiagram },
          {
            label: 'Import file…',
            hint: '.colbin or .json',
            icon: 'upload',
            action: () => confirmDiscard() && fileInput.click(),
          },
          { label: 'Insert image…', hint: 'Or paste / drop one on the canvas', icon: 'image', action: () => imageInput.click() },
        ],
      },
      {
        title: 'Export',
        items: [
          {
            label: 'Export PNG',
            hint: 'Raster image, 2× scale',
            icon: 'download',
            action: async () => download(`${fileBase()}.png`, await exportPng(ctl!.engine.export_colbin())),
          },
          {
            label: 'Export SVG',
            hint: 'Vector image',
            icon: 'download',
            action: async () =>
              download(
                `${fileBase()}.svg`,
                new Blob([await exportSvg(ctl!.engine.export_colbin(), { background: '#ffffff' })], { type: 'image/svg+xml' }),
              ),
          },
          {
            label: 'Export .colbin',
            hint: 'Compact binary document',
            icon: 'download',
            action: () => {
              const bytes = ctl!.engine.export_colbin();
              download(`${fileBase()}.colbin`, new Blob([bytes as BlobPart], { type: 'application/octet-stream' }));
              flash(`Exported ${bytes.length} bytes`);
            },
          },
          {
            label: 'Export .json',
            hint: 'Readable document',
            icon: 'download',
            action: () =>
              download(`${fileBase()}.json`, new Blob([ctl!.engine.export_json()], { type: 'application/json' })),
          },
        ],
      },
    ];
    const dev: ActionGroup = {
      title: 'Developer',
      items: [
        {
          label: 'Copy <DrawBoxRenderer /> snippet',
          hint: 'Embed this diagram',
          icon: 'code',
          action: async () => {
            const b64 = ctl!.engine.export_colbin_base64();
            try {
              await navigator.clipboard.writeText(`<DrawBoxRenderer data="${b64}" />`);
              flash(`Copied snippet (${b64.length} chars)`);
            } catch {
              prompt('Copy the snippet:', `<DrawBoxRenderer data="${b64}" />`);
            }
          },
        },
      ],
    };
    if (onpreview) {
      dev.items.push({
        label: 'Preview in <DrawBoxRenderer />',
        hint: 'Open the read-only renderer',
        icon: 'eye',
        action: () => onpreview(ctl!.engine.export_colbin_base64()),
      });
    }
    out.push(dev);
    return out;
  });

  function commitText(text: string, w: number, h: number, wrap: boolean, minH: number) {
    ctl?.act((e) => e.commit_text(text, w, h, wrap, minH));
  }
</script>

<svelte:window {onkeydown} {onkeyup} {onpaste} onblur={() => (spacePan = false)} />

<div class="drawbox-editor {className}" {style}>
  {#if ctl && memory}
    <LeftSidebar
      {ctl}
      {menuOpen}
      {dirty}
      docName={current?.name}
      onmenu={() => (menuOpen ? (menuOpen = false) : openMenu())}
    />
    <main
      class={['canvas-area', { dropping }]}
      {ondragover}
      ondragleave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) dropping = false;
      }}
      {ondrop}
    >
      <CanvasViewport bind:this={viewport} engine={ctl.engine} {memory} {spacePan} {onframe} {onresize}>
        {#if ctl.textEdit}
          {#key ctl.textEdit.nodeId}
            <TextOverlay edit={ctl.textEdit} zoom={ctl.zoom} oncommit={commitText} />
          {/key}
        {/if}
      </CanvasViewport>
      {#if toast}<div class="toast" role="status">{toast}</div>{/if}
      {#if menuOpen}
        <MainMenu
          {groups}
          {store}
          {dirty}
          bind:current
          bind:section={menuSection}
          onopen={openDiagram}
          onsave={saveDiagram}
          onnew={newDiagram}
          onclose={() => (menuOpen = false)}
        />
      {/if}
    </main>
  {:else}
    <div class="loading">Loading engine…</div>
  {/if}
  <input
    bind:this={fileInput}
    type="file"
    accept=".colbin,.json,.txt,application/json,application/octet-stream"
    hidden
    onchange={(e) => {
      const f = e.currentTarget.files?.[0];
      if (f) importFile(f);
      e.currentTarget.value = '';
    }}
  />
  <input
    bind:this={imageInput}
    type="file"
    accept={IMAGE_TYPES.join(',')}
    hidden
    onchange={(e) => {
      const f = e.currentTarget.files?.[0];
      if (f) insertImage(f);
      e.currentTarget.value = '';
    }}
  />
</div>

<style>
  .drawbox-editor {
    display: flex;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #fff;
  }
  .canvas-area {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 100%;
  }
  .canvas-area.dropping::after {
    content: '';
    position: absolute;
    inset: 6px;
    border: 2px dashed #6965db;
    border-radius: 10px;
    background: rgba(105, 101, 219, 0.06);
    pointer-events: none;
  }
  .toast {
    position: absolute;
    left: 50%;
    bottom: 16px;
    transform: translateX(-50%);
    max-width: min(480px, 90%);
    padding: 7px 14px;
    border-radius: 8px;
    background: rgba(30, 30, 50, 0.88);
    color: #fff;
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
    z-index: 60;
  }
  .loading {
    margin: auto;
    color: #888;
    font-size: 14px;
  }
</style>

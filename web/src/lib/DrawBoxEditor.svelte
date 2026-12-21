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
  import MobileToolbar from './ui/MobileToolbar.svelte';
  import MainMenu, { type ActionGroup, type CurrentDiagram, type MenuSection } from './ui/MainMenu.svelte';
  import ContextMenu, { type MenuSection as CtxSection } from './ui/ContextMenu.svelte';
  import { TOOLS } from './ui/ToolPalette.svelte';
  import { exportPng, exportSvg } from './canvas/export';
  import { IMAGE_TYPES, fetchImage, imageUrlFromHtml, imageUrlFromText, prepareImage } from './canvas/images';
  import { ICON_DRAG_TYPE, type IconDef } from './iconify';
  import { DIRTY_SELECTION, DIRTY_TEXT_EDIT, SHAPE_DRAG_TYPE, Tool } from './canvas/protocol';
  import { makeThumbnail, type DiagramStore } from './storage';
  import { tr } from './i18n.svelte';
  import { theme, toggleTheme } from './theme.svelte';
  import { paletteFor } from './canvas/themeColors';
  import T from './ui/T.svelte';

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
    /**
     * `desktop`: left sidebar. `mobile`: bottom toolbar for phones. `auto`
     * (default): mobile on narrow screens and on touch screens in landscape.
     */
    layout?: 'auto' | 'desktop' | 'mobile';
    class?: string;
    style?: string;
  }
  let {
    data,
    onchange,
    onpreview,
    store,
    current = $bindable(null),
    layout = 'auto',
    class: className = '',
    style = '',
  }: Props = $props();

  const MOBILE_QUERY = '(max-width: 640px), (pointer: coarse) and (max-height: 500px)';
  let phone = $state(false);
  onMount(() => {
    const mq = window.matchMedia(MOBILE_QUERY);
    const update = () => (phone = mq.matches);
    update();
    mq.addEventListener('change', update);
    return () => mq.removeEventListener('change', update);
  });
  const mobile = $derived(layout === 'mobile' || (layout === 'auto' && phone));
  let mobileBar = $state<MobileToolbar>();

  let memory = $state<WebAssembly.Memory>();
  let ctl = $state<EditorController>();
  let viewport = $state<CanvasViewport>();
  let spacePan = $state(false);
  /** Display colours of the canvas for the current theme. */
  const palette = $derived(paletteFor(theme.mode));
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
  /** Open right-click menu, in viewport CSS px. */
  let ctxMenu = $state<{ x: number; y: number; sections: CtxSection[]; cell?: number[] } | null>(null);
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
    return !lose || confirm(
        store
          ? tr({ es: '¿Descartar los cambios sin guardar del diagrama actual?', en: 'Discard unsaved changes to the current diagram?' })
          : tr({ es: '¿Descartar el diagrama actual?', en: 'Discard the current diagram?' }),
      );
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
          flash(`${tr({ es: 'No se pudo cargar el documento', en: 'Could not load document' })}: ${err}`);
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
    if (ctl && viewport) {
      ctl.requestRender = () => viewport!.requestRender();
      ctl.viewportCenter = () => {
        const { width, height } = viewport!.viewportInfo();
        return [width / 2, height / 2];
      };
    }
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
    if (!rec) throw new Error(tr({ es: 'Ese diagrama ya no existe', en: 'That diagram no longer exists' }));
    if (!confirmDiscard()) return;
    ctl.engine.import_colbin_base64(rec.data);
    ctl.act((e) => e.fit_view(64));
    ctl.refreshSelection();
    current = { id: rec.id, name: rec.name };
    savedB64 = ctl.engine.export_colbin_base64();
    dirty = false;
    flash(tr({ es: `Abierto “${rec.name}”`, en: `Opened “${rec.name}”` }));
  }

  async function saveDiagram(name: string, asNew: boolean) {
    if (!ctl || !store) return;
    const data = ctl.engine.export_colbin_base64();
    const thumbnail = await makeThumbnail(ctl.engine.export_colbin());
    const saved = await store.save({ id: asNew ? undefined : current?.id, name, data, thumbnail });
    current = { id: saved.id, name: saved.name };
    savedB64 = data;
    dirty = false;
    flash(tr({ es: `Guardado “${saved.name}”`, en: `Saved “${saved.name}”` }));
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
    if (ctxMenu) {
      // Any key closes the right-click menu; Escape does nothing else.
      ctxMenu = null;
      if (e.key === 'Escape') {
        e.preventDefault();
        return;
      }
    }
    if (!ctl || ctl.textEdit || isTyping(e.target)) return;
    const mod = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    if (mod && key === 's' && store) {
      e.preventDefault();
      if (current) saveDiagram(current.name, false).catch((err) => flash(`${tr({ es: 'Error al guardar', en: 'Save failed' })}: ${err}`));
      else openMenu('diagrams');
      return;
    }
    const run = (fn: (en: Engine) => void) => {
      e.preventDefault();
      ctl!.act(fn);
      ctl!.refreshSelection();
    };
    if (mod) {
      // Layer order: Ctrl+] / Ctrl+[ one step, with Shift all the way.
      // Matched on the physical key so it works with any keyboard layout.
      if (e.code === 'BracketRight') run((en) => en.reorder(e.shiftKey ? 3 : 2));
      else if (e.code === 'BracketLeft') run((en) => en.reorder(e.shiftKey ? 0 : 1));
      else if (key === 'z') run((en) => (e.shiftKey ? en.redo() : en.undo()));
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
    if (e.key === 'Escape') {
      // Cancels the in-progress gesture (or clears the selection), and
      // always drops back to the Select tool.
      run((en) => en.cancel());
      if (ctl.tool !== Tool.Select) ctl.setTool(Tool.Select);
      return;
    }
    if (e.shiftKey && e.code === 'Digit1') return run((en) => en.fit_view(48));
    const step = e.shiftKey ? 10 : 1;
    const arrows: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, -step],
      ArrowDown: [0, step],
    };
    if (arrows[e.key] && ctl.sel.count > 0) return run((en) => en.nudge(...arrows[e.key]));
    // Alt+Shift+D: light / dark theme (matched on the physical key: Alt changes e.key on macOS).
    if (e.altKey && e.shiftKey && e.code === 'KeyD') {
      e.preventDefault();
      toggleTheme();
      return;
    }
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
    flash(tr({ es: 'Agregando imagen…', en: 'Adding image…' }));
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
      flash(`${tr({ es: 'No se pudo agregar la imagen', en: 'Could not add image' })}: ${err instanceof Error ? err.message : err}`);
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
    return (
      types.includes(ICON_DRAG_TYPE) ||
      types.includes(SHAPE_DRAG_TYPE) ||
      types.includes('Files') ||
      types.includes('text/uri-list') ||
      types.includes('text/html')
    );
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
    const icon = e.dataTransfer.getData(ICON_DRAG_TYPE);
    if (icon && ctl) {
      ctl.insertIcon(JSON.parse(icon) as IconDef, viewport.toLocal(e.clientX, e.clientY));
      return;
    }
    const shape = e.dataTransfer.getData(SHAPE_DRAG_TYPE);
    if (shape && ctl) {
      ctl.insertPolygon(Number(shape), viewport.toLocal(e.clientX, e.clientY));
      return;
    }
    const image = imageFrom(e.dataTransfer);
    if (image) insertImage(image, viewport.toLocal(e.clientX, e.clientY));
    else flash(tr({ es: 'Solo se pueden soltar imágenes PNG, JPEG, WebP o GIF', en: 'Only PNG, JPEG, WebP or GIF images can be dropped here' }));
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
      else if (/^[A-Za-z0-9_\-+/=\s]+$/.test(new TextDecoder().decode(bytes)) && !/\.(cb|colbin)$/.test(file.name))
        en.import_colbin_base64(new TextDecoder().decode(bytes));
      else en.import_colbin(bytes);
      ctl.act((x) => x.fit_view(64));
      // An imported file is a new, unsaved diagram.
      current = null;
      savedB64 = null;
      flash(tr({ es: `Importado ${file.name}`, en: `Imported ${file.name}` }));
    } catch (err) {
      flash(`${tr({ es: 'Error al importar', en: 'Import failed' })}: ${err}`);
    }
  }

  /** Download name: the saved diagram's name, made filesystem-safe. */
  const fileBase = () => (current?.name ?? '').replace(/[\\/:*?"<>|]+/g, '-').trim() || tr({ es: 'diagrama', en: 'diagram' });

  const groups: ActionGroup[] = $derived.by(() => {
    const out: ActionGroup[] = [
      {
        title: tr({ es: 'Diagrama', en: 'Diagram' }),
        items: [
          {
            label: tr({ es: 'Nuevo diagrama', en: 'New diagram' }),
            hint: tr({ es: 'Empezar con un lienzo vacío', en: 'Start from an empty canvas' }),
            icon: 'filePlus',
            action: newDiagram,
          },
          {
            label: tr({ es: 'Importar archivo…', en: 'Import file…' }),
            hint: tr({ es: '.cb o .json', en: '.cb or .json' }),
            icon: 'upload',
            action: () => confirmDiscard() && fileInput.click(),
          },
          {
            label: tr({ es: 'Insertar imagen…', en: 'Insert image…' }),
            hint: tr({ es: 'O pégala / suéltala en el lienzo', en: 'Or paste / drop one on the canvas' }),
            icon: 'image',
            action: () => imageInput.click(),
          },
        ],
      },
      {
        title: tr({ es: 'Exportar', en: 'Export' }),
        items: [
          {
            label: tr({ es: 'Exportar PNG', en: 'Export PNG' }),
            hint: tr({ es: 'Imagen rasterizada, escala 2×', en: 'Raster image, 2× scale' }),
            icon: 'download',
            action: async () => download(`${fileBase()}.png`, await exportPng(ctl!.engine.export_colbin())),
          },
          {
            label: tr({ es: 'Exportar SVG', en: 'Export SVG' }),
            hint: tr({ es: 'Imagen vectorial', en: 'Vector image' }),
            icon: 'download',
            action: async () =>
              download(
                `${fileBase()}.svg`,
                new Blob([await exportSvg(ctl!.engine.export_colbin(), { background: '#ffffff' })], { type: 'image/svg+xml' }),
              ),
          },
          // Exports are light (the stored colours); in the dark theme, also offer it as seen.
          ...(theme.mode === 'dark'
            ? [
                {
                  label: tr({ es: 'Exportar PNG oscuro', en: 'Export dark PNG' }),
                  hint: tr({ es: 'Como se ve en modo oscuro', en: 'As shown in dark mode' }),
                  icon: 'download',
                  action: async () =>
                    download(`${fileBase()}-dark.png`, await exportPng(ctl!.engine.export_colbin(), { palette })),
                },
                {
                  label: tr({ es: 'Exportar SVG oscuro', en: 'Export dark SVG' }),
                  hint: tr({ es: 'Como se ve en modo oscuro', en: 'As shown in dark mode' }),
                  icon: 'download',
                  action: async () =>
                    download(
                      `${fileBase()}-dark.svg`,
                      new Blob([await exportSvg(ctl!.engine.export_colbin(), { palette })], { type: 'image/svg+xml' }),
                    ),
                },
              ]
            : []),
          {
            label: tr({ es: 'Exportar .cb', en: 'Export .cb' }),
            hint: tr({ es: 'Documento binario compacto', en: 'Compact binary document' }),
            icon: 'download',
            action: () => {
              const bytes = ctl!.engine.export_colbin();
              download(`${fileBase()}.cb`, new Blob([bytes as BlobPart], { type: 'application/octet-stream' }));
              flash(tr({ es: `Exportados ${bytes.length} bytes`, en: `Exported ${bytes.length} bytes` }));
            },
          },
          {
            label: tr({ es: 'Exportar .json', en: 'Export .json' }),
            hint: tr({ es: 'Documento legible', en: 'Readable document' }),
            icon: 'download',
            action: () =>
              download(`${fileBase()}.json`, new Blob([ctl!.engine.export_json()], { type: 'application/json' })),
          },
        ],
      },
    ];
    const dev: ActionGroup = {
      title: tr({ es: 'Desarrollador', en: 'Developer' }),
      items: [
        {
          label: tr({ es: 'Copiar fragmento <DrawBoxRenderer />', en: 'Copy <DrawBoxRenderer /> snippet' }),
          hint: tr({ es: 'Incrustar este diagrama', en: 'Embed this diagram' }),
          icon: 'code',
          action: async () => {
            const b64 = ctl!.engine.export_colbin_base64();
            try {
              await navigator.clipboard.writeText(`<DrawBoxRenderer data="${b64}" />`);
              flash(tr({ es: `Fragmento copiado (${b64.length} caracteres)`, en: `Copied snippet (${b64.length} chars)` }));
            } catch {
              prompt(tr({ es: 'Copia el fragmento:', en: 'Copy the snippet:' }), `<DrawBoxRenderer data="${b64}" />`);
            }
          },
        },
      ],
    };
    if (onpreview) {
      dev.items.push({
        label: tr({ es: 'Vista previa en <DrawBoxRenderer />', en: 'Preview in <DrawBoxRenderer />' }),
        hint: tr({ es: 'Abrir el visor de solo lectura', en: 'Open the read-only renderer' }),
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

  /** Tab / Shift+Tab in a table cell: edit the next / previous cell (wrapping around). */
  function tabToCell(tableId: number, cell: number, back: boolean) {
    if (!ctl) return;
    const { tableRows, tableCols } = ctl.sel;
    const count = tableRows * tableCols;
    if (!count) return;
    const next = (cell + (back ? count - 1 : 1)) % count;
    ctl.act((e) => e.edit_cell(tableId, next));
    // Open the next cell's editor now, not on the next frame, so keys typed
    // right after Tab land in it instead of the closing one.
    ctl.sync(DIRTY_TEXT_EDIT | DIRTY_SELECTION);
  }

  // ----- right-click menu -----

  const MOD = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘' : 'Ctrl+';
  const SHIFT = MOD === '⌘' ? '⇧' : 'Shift+';

  /** Right-click at viewport `(x, y)`: selects what is under it and opens its menu. */
  function openContextMenu(x: number, y: number) {
    if (!ctl || menuOpen) return;
    const c = ctl;
    const [id, row, col, rows, cols] = c.act((e) => e.context_target(x, y));
    c.refreshSelection();
    if (!id) {
      ctxMenu = null;
      return;
    }
    const run = (fn: (en: Engine) => void) => () => {
      c.act(fn);
      c.refreshSelection();
    };
    const sections: CtxSection[] = [
      {
        cols: 2,
        items: [
          { icon: 'copy', label: tr({ es: 'Duplicar', en: 'Duplicate' }), title: `${tr({ es: 'Duplicar', en: 'Duplicate' })} (${MOD}D)`, action: run((e) => e.duplicate_selected()) },
          { icon: 'trash', label: tr({ es: 'Eliminar', en: 'Delete' }), title: tr({ es: 'Eliminar (Supr)', en: 'Delete (Del)' }), danger: true, action: run((e) => e.delete_selected()) },
        ],
      },
      {
        headings: [tr({ es: 'Orden', en: 'Order' })],
        cols: 4,
        items: [
          { icon: 'toBack', title: `${tr({ es: 'Enviar al fondo', en: 'Send to back' })} (${MOD}${SHIFT}[)`, action: run((e) => e.reorder(0)) },
          { icon: 'backward', title: `${tr({ es: 'Enviar atrás', en: 'Send backward' })} (${MOD}[)`, action: run((e) => e.reorder(1)) },
          { icon: 'forward', title: `${tr({ es: 'Traer adelante', en: 'Bring forward' })} (${MOD}])`, action: run((e) => e.reorder(2)) },
          { icon: 'toFront', title: `${tr({ es: 'Traer al frente', en: 'Bring to front' })} (${MOD}${SHIFT}])`, action: run((e) => e.reorder(3)) },
        ],
      },
    ];
    if (row >= 0) {
      const insert = (isCol: boolean, at: number) => run((e) => e.table_insert_line_at(id, isCol, at));
      const remove = (isCol: boolean, at: number) => run((e) => e.table_remove_line_at(id, isCol, at));
      // Left column acts on the clicked row, right column on the clicked column.
      sections.push(
        {
          headings: [`${tr({ es: 'Fila', en: 'Row' })} ${row + 1}`, `${tr({ es: 'Columna', en: 'Column' })} ${col + 1}`],
          cols: 2,
          items: [
            { icon: 'rowAbove', label: tr({ es: 'Arriba', en: 'Above' }), title: tr({ es: 'Insertar fila arriba', en: 'Insert row above' }), action: insert(false, row) },
            { icon: 'colLeft', label: tr({ es: 'Izquierda', en: 'Left' }), title: tr({ es: 'Insertar columna a la izquierda', en: 'Insert column left' }), action: insert(true, col) },
            { icon: 'rowBelow', label: tr({ es: 'Abajo', en: 'Below' }), title: tr({ es: 'Insertar fila abajo', en: 'Insert row below' }), action: insert(false, row + 1) },
            { icon: 'colRight', label: tr({ es: 'Derecha', en: 'Right' }), title: tr({ es: 'Insertar columna a la derecha', en: 'Insert column right' }), action: insert(true, col + 1) },
            { icon: 'rowDelete', label: tr({ es: 'Eliminar', en: 'Delete' }), title: tr({ es: 'Eliminar fila', en: 'Delete row' }), danger: true, disabled: rows <= 1, action: remove(false, row) },
            { icon: 'colDelete', label: tr({ es: 'Eliminar', en: 'Delete' }), title: tr({ es: 'Eliminar columna', en: 'Delete column' }), danger: true, disabled: cols <= 1, action: remove(true, col) },
          ],
        },
        {
          cols: 1,
          items: [
            {
              icon: 'pencil',
              label: tr({ es: 'Editar celda', en: 'Edit cell' }),
              action: () => {
                c.act((e) => e.edit_cell(id, row * cols + col));
                c.sync(DIRTY_TEXT_EDIT | DIRTY_SELECTION);
              },
            },
          ],
        },
      );
    }
    // Screen box of the right-clicked cell, outlined while the menu is open.
    const cell = row >= 0 ? Array.from(c.engine.table_cell_screen_rect(id, row, col)) : [];
    ctxMenu = { x, y, sections, cell: cell.length === 4 ? cell : undefined };
  }
</script>

<svelte:window {onkeydown} {onkeyup} {onpaste} onblur={() => (spacePan = false)} />

<div class={['drawbox-editor', className, { mobile }]} data-theme={theme.mode} {style}>
  {#if ctl && memory}
    {#if !mobile}
      <LeftSidebar
        {ctl}
        {menuOpen}
        {dirty}
        docName={current?.name}
        onmenu={() => (menuOpen ? (menuOpen = false) : openMenu())}
      />
    {/if}
    <main
      class={['canvas-area', { dropping }]}
      onpointerdown={() => mobileBar?.close()}
      {ondragover}
      ondragleave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) dropping = false;
      }}
      {ondrop}
    >
      <CanvasViewport
        bind:this={viewport}
        engine={ctl.engine}
        {memory}
        {spacePan}
        {onframe}
        {onresize}
        oncontextmenu={openContextMenu}
        {palette}
      >
        {#if ctl.textEdit}
          {#key `${ctl.textEdit.nodeId}:${ctl.textEdit.cell}`}
            <TextOverlay edit={ctl.textEdit} zoom={ctl.zoom} {palette} oncommit={commitText} ontab={tabToCell} />
          {/key}
        {/if}
      </CanvasViewport>
      {#if ctxMenu}
        {#if ctxMenu.cell}
          <div
            class="cell-target"
            style:left="{ctxMenu.cell[0]}px"
            style:top="{ctxMenu.cell[1]}px"
            style:width="{ctxMenu.cell[2]}px"
            style:height="{ctxMenu.cell[3]}px"
          ></div>
        {/if}
        {#key ctxMenu}
          <ContextMenu x={ctxMenu.x} y={ctxMenu.y} sections={ctxMenu.sections} onclose={() => (ctxMenu = null)} />
        {/key}
      {/if}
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
    {#if mobile}
      <MobileToolbar
        bind:this={mobileBar}
        {ctl}
        {menuOpen}
        hidden={!!ctl.textEdit}
        onmenu={() => (menuOpen ? (menuOpen = false) : openMenu())}
        onimage={() => imageInput.click()}
      />
    {/if}
  {:else}
    <div class="loading"><T es="Cargando motor…" en="Loading engine…" /></div>
  {/if}
  <input
    bind:this={fileInput}
    type="file"
    accept=".cb,.colbin,.json,.txt,application/json,application/octet-stream"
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
  /* Theme tokens: every UI colour reads one of these, and `data-theme` on the
     root switches them (theme.svelte.ts). The canvas colours themselves come
     from canvas/themeColors.ts. */
  .drawbox-editor {
    --db-bg: #ffffff;
    --db-panel: #fafafd;
    --db-surface: #ffffff;
    --db-border: #e4e4ef;
    --db-border-strong: #dcdcea;
    --db-divider: #ececf4;
    --db-text: #333333;
    --db-text-strong: #1e1e1e;
    --db-text-secondary: #555555;
    --db-text-muted: #8a8aa0;
    --db-text-faint: #b0b0c0;
    --db-hover: #f1f0ff;
    --db-hover-soft: #f5f5ff;
    --db-active-bg: #e0dfff;
    --db-active-bg-strong: #d4d2ff;
    --db-active-border: #c5c3ff;
    --db-accent: #6965db;
    --db-accent-hover: #5753c9;
    --db-accent-text: #4a47b1;
    --db-on-accent: #ffffff;
    --db-danger: #d13b3b;
    --db-danger-bg: #fff0f0;
    --db-success: #2b8a3e;
    --db-success-bg: #e8f6ec;
    --db-warning: #b86e00;
    --db-warning-bg: #fff4e0;
    --db-dirty: #e8890c;
    --db-scrollbar: #c9c9d6;
    --db-scrollbar-hover: #a9a9bb;
    --db-checker: #dddddd;
    --db-checker-light: #ffffff;
    --db-swatch-ring: rgba(0, 0, 0, 0.12);
    --db-swatch-ring-strong: rgba(0, 0, 0, 0.25);
    --db-backdrop: rgba(30, 30, 60, 0.18);
    --db-toast-bg: rgba(30, 30, 50, 0.88);
    color-scheme: light;

    display: flex;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: var(--db-bg);
    color: var(--db-text-strong);
  }
  .drawbox-editor[data-theme='dark'] {
    --db-bg: #121214;
    --db-panel: #1b1b21;
    --db-surface: #24242c;
    --db-border: #33333e;
    --db-border-strong: #3d3d4a;
    --db-divider: #2a2a33;
    --db-text: #d4d4de;
    --db-text-strong: #ececf2;
    --db-text-secondary: #b0b0bc;
    --db-text-muted: #8a8a9c;
    --db-text-faint: #5e5e6e;
    --db-hover: #2c2a45;
    --db-hover-soft: #26253a;
    --db-active-bg: #393673;
    --db-active-bg-strong: #45418a;
    --db-active-border: #5b56c4;
    --db-accent: #7d79e8;
    --db-accent-hover: #918df0;
    --db-accent-text: #b3b0ff;
    --db-on-accent: #ffffff;
    --db-danger: #ff6b6b;
    --db-danger-bg: #3b1d22;
    --db-success: #69db7c;
    --db-success-bg: #1d3524;
    --db-warning: #ffa94d;
    --db-warning-bg: #3a2a14;
    --db-dirty: #f59f00;
    --db-scrollbar: #3d3d4a;
    --db-scrollbar-hover: #55556a;
    --db-checker: #3a3a44;
    --db-checker-light: #26262e;
    --db-swatch-ring: rgba(255, 255, 255, 0.16);
    --db-swatch-ring-strong: rgba(255, 255, 255, 0.3);
    --db-backdrop: rgba(0, 0, 0, 0.5);
    --db-toast-bg: rgba(52, 52, 66, 0.95);
    color-scheme: dark;
  }
  .canvas-area {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 100%;
  }
  /* Phone layout: canvas on top, toolbar fixed below it. */
  .drawbox-editor.mobile {
    flex-direction: column;
  }
  .drawbox-editor.mobile .canvas-area {
    height: auto;
    min-height: 0;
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
  /* The table cell a right-click menu acts on. */
  .cell-target {
    position: absolute;
    z-index: 65;
    box-sizing: border-box;
    border: 2px solid #6965db;
    border-radius: 2px;
    background: rgba(105, 101, 219, 0.12);
    box-shadow: 0 0 0 3px rgba(105, 101, 219, 0.18);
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
    background: var(--db-toast-bg);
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
    color: var(--db-text-muted);
    font-size: 14px;
  }
</style>

// UI-facing mirror of engine state for the sidebar. Only small, coarse values
// live here (tool, inspector style, undo availability, zoom) — they are pulled
// from the engine after frames that flag a change, never per pointer move.

import type { Engine } from './engine';
import { iconSize, iconSvg, type IconDef } from './iconify';
import {
  DIRTY_CAMERA,
  DIRTY_HISTORY,
  DIRTY_SELECTION,
  DIRTY_TEXT_EDIT,
  DIRTY_TOOL,
  type ToolId,
} from './canvas/protocol';

export interface SelectionInfo {
  count: number;
  nodes: number;
  edges: number;
  strokeColor: number;
  fillColor: number;
  strokeWidth: number;
  strokeStyle: number;
  sloppiness: number;
  rounded: boolean;
  opacity: number;
  routing: number;
  fontSize: number;
  edgeKind: number;
  /** 0xRRGGBBAA of the label / text. */
  textColor: number;
  /** 1 left, 2 centre, 3 right (0 = each kind's default, only with no selection). */
  textAlign: number;
  /** Bitmask of selected item kinds: `1 << NodeKind` per node kind, plus `SEL_EDGE` / `SEL_EDGE_LABEL`. */
  kinds: number;
  /** Size of the first selected item when it is a table (0 otherwise). */
  tableRows: number;
  tableCols: number;
}

export interface TextEditState {
  x: number;
  y: number;
  w: number;
  h: number;
  fontSize: number;
  /** 0 free-standing text node, 1 label centred in the box, 2 caption hanging from the box top (icons). */
  mode: number;
  /** Table cell being edited (row-major), -1 for anything else. */
  cell: number;
  /** Text colour, 0xRRGGBB. */
  color: number;
  /** 0 left, 1 centre, 2 right. */
  halign: number;
  nodeId: number;
  text: string;
  /** Text node box: width fixed by the user (word-wraps at `w`). */
  wrap: boolean;
  /** Text node box: user-set minimum height in screen px (0 = fit content). */
  minH: number;
  /** Screen point of the click that opened the edit (NaN for new text). */
  clickX: number;
  clickY: number;
  /** Text node background: rgb (0xRRGGBB), alpha 0..1 (0 = none), rounded corners. */
  bgRgb: number;
  bgAlpha: number;
  rounded: boolean;
  /** Text node border: rgb, alpha 0..1, width in screen px (0 = none). */
  borderRgb: number;
  borderAlpha: number;
  borderWidth: number;
}

export class EditorController {
  readonly engine: Engine;
  /** Set by the canvas once mounted. */
  requestRender: () => void = () => {};
  /** Centre of the visible canvas in viewport CSS px (set by the editor). */
  viewportCenter: () => [number, number] = () => [0, 0];

  tool = $state<ToolId>(0);
  /** Icon library search text (kept while the tool is switched away). */
  iconQuery = $state('');
  /** `[rows, cols]` of tables the Table tool draws on the canvas. */
  tableDims = $state<[number, number]>([3, 3]);
  /** Shape library preset the Polygon tool draws on the canvas (engine `shapes::*`). */
  polygonShape = $state(0);
  sel = $state<SelectionInfo>() as SelectionInfo;
  canUndo = $state(false);
  canRedo = $state(false);
  zoom = $state(1);
  itemCount = $state(0);
  textEdit = $state<TextEditState | null>(null);
  /** Bumped on every history change, for autosave/preview consumers. */
  revision = $state(0);

  constructor(engine: Engine) {
    this.engine = engine;
    this.refreshSelection();
    this.tool = engine.tool() as ToolId;
  }

  /** Runs an engine command and schedules a frame. */
  act<T>(fn: (e: Engine) => T): T {
    const r = fn(this.engine);
    this.requestRender();
    return r;
  }

  setTool(t: ToolId): void {
    this.act((e) => e.set_tool(t));
    this.tool = t;
  }

  /** Adds `icon` centred at `at` (viewport CSS px; default: the visible centre) and selects it. */
  insertIcon(icon: IconDef, at?: [number, number]): void {
    const [w, h] = iconSize(icon);
    const [sx, sy] = at ?? this.viewportCenter();
    this.act((e) => e.add_icon(iconSvg(icon), w, h, sx, sy));
    this.refreshSelection();
  }

  /** Adds a `rows × cols` table at the visible centre and selects it. */
  insertTable(rows: number, cols: number): void {
    this.setTableDims(rows, cols);
    const [sx, sy] = this.viewportCenter();
    this.act((e) => e.add_table(rows, cols, sx, sy));
    this.refreshSelection();
  }

  /**
   * Adds library shape `shape` centred at `at` (viewport CSS px; default: the
   * visible centre) and selects it; it also becomes the Polygon tool's shape.
   */
  insertPolygon(shape: number, at?: [number, number]): void {
    const [sx, sy] = at ?? this.viewportCenter();
    this.act((e) => e.add_polygon(shape, sx, sy));
    this.polygonShape = this.engine.polygon_shape();
    this.refreshSelection();
  }

  setTableDims(rows: number, cols: number): void {
    this.engine.set_table_dims(rows, cols);
    this.tableDims = [rows, cols];
  }

  refreshSelection(): void {
    this.sel = JSON.parse(this.engine.selection_info_json());
  }

  /** Pulls coarse state after a frame. */
  sync(flags: number): void {
    const e = this.engine;
    if (flags & DIRTY_TOOL) this.tool = e.tool() as ToolId;
    if (flags & (DIRTY_SELECTION | DIRTY_HISTORY)) this.refreshSelection();
    if (flags & DIRTY_HISTORY) {
      this.canUndo = e.can_undo();
      this.canRedo = e.can_redo();
      this.itemCount = e.item_count();
      this.revision++;
    }
    if (flags & DIRTY_CAMERA) this.zoom = e.zoom();
    if (flags & DIRTY_TEXT_EDIT) {
      this.textEdit = e.text_edit_active() ? this.readTextEdit(e.text_edit_text()) : null;
    } else if (flags & DIRTY_CAMERA && this.textEdit) {
      this.textEdit = this.readTextEdit(this.textEdit.text);
    }
  }

  private readTextEdit(text: string): TextEditState {
    const g = this.engine.text_edit_geometry();
    return {
      x: g[0], y: g[1], w: g[2], h: g[3], fontSize: g[4], mode: g[5], color: g[6], nodeId: g[7], text,
      wrap: g[8] === 1, minH: g[9], clickX: g[10], clickY: g[11],
      bgRgb: g[12], bgAlpha: g[13], rounded: g[14] === 1,
      halign: g[15], borderRgb: g[16], borderAlpha: g[17], borderWidth: g[18], cell: g[19],
    };
  }
}

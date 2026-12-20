// Render-list protocol and engine flags. Keep in sync with
// engine/src/render_list.rs, engine/src/lib.rs and engine/src/interaction.rs.

export const OP_TRANSFORM = 1; // zoom, camX, camY
export const OP_GRID = 2; // spacing, kind(1 lines, 2 dots), rgb, alpha
export const OP_STYLE = 3; // strokeRgb, strokeA, fillRgb, fillA, width, dashOn, dashOff, opacity, rough, seed
export const OP_RECT = 4; // x, y, w, h, radius
export const OP_DIAMOND = 5; // x, y, w, h, radius
export const OP_ELLIPSE = 6; // x, y, w, h
export const OP_POLY = 7; // n, flags, x0, y0, ...
export const OP_CUBIC = 8; // x0, y0, c1x, c1y, c2x, c2y, x1, y1
export const OP_ARROWHEAD = 9; // tipX, tipY, angle, size, filled (0 open wings, 1 solid triangle)
export const OP_TEXT = 10; // stringIdx, x, y, w, h, fontSize, mode (0 text, 1 shape label, 2 edge label, 3 text wrapped), halign (0 left, 1 centre, 2 right)
export const OP_CIRCLE = 11; // cx, cy, r
export const OP_IMAGE = 12; // stringIdx (image file id), x, y, w, h, radius

export const POLY_CLOSED = 1;
export const POLY_SMOOTH = 2;

export const DIRTY_STATIC = 1;
export const DIRTY_INTERACTIVE = 2;
export const DIRTY_SELECTION = 4;
export const DIRTY_TEXT_EDIT = 8;
export const DIRTY_HISTORY = 16;
export const DIRTY_TOOL = 32;
export const DIRTY_CAMERA = 64;
export const DIRTY_CLICK = 128;
export const DIRTY_CURSOR = 256;

/** `SelectionInfo.kinds` bits: `1 << NodeKind` (engine/src/state.rs), then edges (engine/src/lib.rs). */
export const K_RECT = 1 << 0;
export const K_DIAMOND = 1 << 1;
export const K_ELLIPSE = 1 << 2;
export const K_TEXT = 1 << 3;
export const K_FREEDRAW = 1 << 4;
export const K_IMAGE = 1 << 5;
export const K_EDGE = 1 << 8;
export const K_EDGE_LABEL = 1 << 9;
export const K_SHAPE = K_RECT | K_DIAMOND | K_ELLIPSE;

export const Tool = {
  Select: 0,
  Hand: 1,
  Rect: 2,
  Diamond: 3,
  Ellipse: 4,
  Arrow: 5,
  Line: 6,
  Freehand: 7,
  Text: 8,
  Eraser: 9,
} as const;
export type ToolId = (typeof Tool)[keyof typeof Tool];

/** Indexed by `engine.cursor()`. */
export const CURSORS = [
  'default',
  'pointer',
  'grab',
  'grabbing',
  'crosshair',
  'move',
  'nwse-resize',
  'nesw-resize',
  'ns-resize',
  'ew-resize',
  'text',
  'cell',
];

export const FONT_FAMILY = `'Segoe UI', system-ui, -apple-system, Roboto, sans-serif`;
export const LINE_HEIGHT = 1.25;
/** Horizontal padding (world units) inside shapes for wrapped labels. */
export const LABEL_PADDING = 10;
/** Text node background padding, × font size (`TEXT_BG_PAD` in state.rs). */
export const TEXT_BG_PAD = 0.3;

/** `0xRRGGBBAA` -> `#rrggbb` */
export function u32ToHex(c: number): string {
  return '#' + ((c >>> 8) & 0xffffff).toString(16).padStart(6, '0');
}

/** `#rrggbb` + alpha (0..255) -> `0xRRGGBBAA` */
export function hexToU32(hex: string, alpha = 255): number {
  const rgb = parseInt(hex.replace('#', '').slice(0, 6), 16) || 0;
  return ((rgb << 8) | (alpha & 0xff)) >>> 0;
}

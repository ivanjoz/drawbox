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
export const OP_ICON = 13; // stringIdx (SVG file id), x, y, w, h — tinted with the current stroke colour
export const OP_ROTATE = 14; // cx, cy, angle — rotates the following ops about (cx, cy); angle 0 resets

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
export const K_ICON = 1 << 6;
export const K_TABLE = 1 << 7;
/** A shape from the shape library (triangle, star, block arrow…). */
export const K_POLYGON = 1 << 8;
export const K_EDGE = 1 << 16;
export const K_EDGE_LABEL = 1 << 17;
/** Outlined shapes that take a fill and a label inside. */
export const K_SHAPE = K_RECT | K_DIAMOND | K_ELLIPSE | K_POLYGON;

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
  /** Draw-to-shape: a rough stroke snaps to a rectangle, diamond, ellipse or arrow. */
  Shape: 10,
  /** Shows the icon library in the sidebar. */
  Icon: 11,
  /** Shows the table size picker; dragging on the canvas draws a table. */
  Table: 12,
  /** Shows the shape library; dragging on the canvas draws the picked shape. */
  Polygon: 13,
} as const;

/** Drag-and-drop type of a shape library item (the data is its preset number). */
export const SHAPE_DRAG_TYPE = 'application/x-drawbox-shape';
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
  // 12: rotation handle (a circular arrow).
  `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'%3E%3Cg fill='none' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M19 12a7 7 0 1 1-2.05-4.95M19 4v4h-4' stroke='%23fff' stroke-width='4'/%3E%3Cpath d='M19 12a7 7 0 1 1-2.05-4.95M19 4v4h-4' stroke='%23000' stroke-width='2'/%3E%3C/g%3E%3C/svg%3E") 12 12, crosshair`,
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

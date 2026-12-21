// Tight Canvas 2D consumer of the engine's render lists. The same function
// paints the editor, <DrawBoxRenderer />, PNG export (offscreen canvas) and
// SVG export (via SvgContext, which implements the subset of the 2D API used
// here).

import {
  FONT_FAMILY,
  LABEL_PADDING,
  LINE_HEIGHT,
  OP_ARROWHEAD,
  OP_CIRCLE,
  OP_CUBIC,
  OP_DIAMOND,
  OP_ELLIPSE,
  OP_GRID,
  OP_ICON,
  OP_IMAGE,
  OP_POLY,
  OP_RECT,
  OP_ROTATE,
  OP_STYLE,
  OP_TEXT,
  OP_TRANSFORM,
  POLY_CLOSED,
  POLY_SMOOTH,
} from './protocol';
import * as sketch from './sketch';
import { LIGHT, type Palette } from './themeColors';

/** The subset of CanvasRenderingContext2D the renderer relies on. */
export type Ctx = Pick<
  CanvasRenderingContext2D,
  | 'setTransform'
  | 'beginPath'
  | 'moveTo'
  | 'lineTo'
  | 'quadraticCurveTo'
  | 'bezierCurveTo'
  | 'arcTo'
  | 'ellipse'
  | 'closePath'
  | 'stroke'
  | 'fillRect'
  | 'fillText'
  | 'strokeText'
  | 'setLineDash'
  | 'measureText'
  | 'strokeStyle'
  | 'fillStyle'
  | 'lineWidth'
  | 'globalAlpha'
  | 'lineCap'
  | 'lineJoin'
  | 'font'
  | 'textAlign'
  | 'textBaseline'
  | 'save'
  | 'restore'
> & {
  /** Only the current-path form is used (no Path2D overload). */
  fill(fillRule?: CanvasFillRule): void;
  /** Only the current-path form is used. */
  clip(): void;
  /** Only the 5-argument form, always with a decoded <img>. */
  drawImage(img: HTMLImageElement, x: number, y: number, w: number, h: number): void;
};

export interface RenderOptions {
  /** Device pixel ratio the target is scaled by. */
  dpr: number;
  /** Viewport size in CSS pixels (used to clip the grid). */
  width: number;
  height: number;
  /**
   * Decoded picture for an image file id, or null while it loads (see
   * images.ts). `tint` (0xRRGGBB) asks for an SVG icon with its
   * `currentColor` replaced by that colour.
   */
  images?: (id: string, tint?: number) => HTMLImageElement | null;
  /** Display colours (themeColors.ts); LIGHT (as stored) when omitted, e.g. for export. */
  palette?: Palette;
}

function rgba(rgb: number, a: number): string {
  return `rgba(${(rgb >> 16) & 255},${(rgb >> 8) & 255},${rgb & 255},${a})`;
}

/** Canvas `textAlign` by render-list `halign` (0 left, 1 centre, 2 right). */
const TEXT_ALIGNS: CanvasTextAlign[] = ['left', 'center', 'right'];

/**
 * Word-wraps `text` (honouring explicit newlines) to `maxWidth` (<= 0: no
 * wrapping) and returns each visual line as a `[start, end)` range into `text`
 * (the space a line breaks at belongs to neither line).
 */
export function wrapRanges(ctx: Pick<Ctx, 'measureText'>, text: string, maxWidth: number): [number, number][] {
  const out: [number, number][] = [];
  let offset = 0;
  for (const para of text.split('\n')) {
    const paraEnd = offset + para.length;
    let lineStart = offset;
    if (maxWidth > 0) {
      let pos = offset;
      for (const word of para.split(' ')) {
        const wordEnd = pos + word.length;
        if (pos > lineStart && ctx.measureText(text.slice(lineStart, wordEnd)).width > maxWidth) {
          out.push([lineStart, pos - 1]);
          lineStart = pos;
        }
        pos = wordEnd + 1;
      }
    }
    out.push([lineStart, paraEnd]);
    offset = paraEnd + 1;
  }
  return out;
}

/** Word-wraps `text` (honouring explicit newlines) to `maxWidth`. */
export function wrapLines(ctx: Pick<Ctx, 'measureText'>, text: string, maxWidth: number): string[] {
  return wrapRanges(ctx, text, maxWidth).map(([s, e]) => text.slice(s, e));
}

/**
 * Offset from the top of a `LINE_HEIGHT` line box to its alphabetic baseline,
 * placed the way CSS does it (half-leading around the font's ascent + descent).
 * Drawing with this instead of `textBaseline = 'middle'` keeps canvas text on
 * exactly the same pixels as the `<textarea>` editor overlay — otherwise the
 * text visibly jumps when editing starts, by an amount that depends on the
 * font's metrics. `ctx.font` must already be set.
 */
function baselineOffset(ctx: Pick<Ctx, 'measureText'>, fs: number): number {
  const m = ctx.measureText('');
  const ascent = m.fontBoundingBoxAscent ?? fs * 0.8;
  const descent = m.fontBoundingBoxDescent ?? fs * 0.2;
  return (fs * LINE_HEIGHT - ascent - descent) / 2 + ascent;
}

let measureCtx: CanvasRenderingContext2D | null = null;
/** Measures multi-line text at `fontSize` (no wrapping): `{ w, h }`. */
export function measureText(text: string, fontSize: number): { w: number; h: number } {
  measureCtx ??= document.createElement('canvas').getContext('2d')!;
  measureCtx.font = `${fontSize}px ${FONT_FAMILY}`;
  const lines = text.split('\n');
  const w = Math.max(...lines.map((l) => measureCtx!.measureText(l).width), fontSize * 0.5);
  return { w: Math.ceil(w) + 2, h: lines.length * fontSize * LINE_HEIGHT };
}

export function drawRenderList(ctx: Ctx, buf: Float32Array, strings: string[], opts: RenderOptions): void {
  const { dpr } = opts;
  const palette = opts.palette ?? LIGHT;
  let zoom = 1;
  let camX = 0;
  let camY = 0;

  // Current style.
  let strokeRgb = 0;
  let strokeA = 1;
  let fillA = 0;
  let lw = 1;
  let dash: number[] = [];
  let rough = 0;
  let seed = 1;

  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';

  /** Current style as roughjs input (only used when `rough > 0`). */
  const sk = (): sketch.SketchStyle => ({ roughness: rough, seed, width: lw, dashed: dash.length > 0, fill: fillA > 0 });

  /** Strokes a closed/open polygon either cleanly or hand-drawn. */
  const strokePolygon = (pts: number[], closed: boolean) => {
    const n = pts.length / 2;
    if (n < 2) return;
    if (rough > 0) {
      // A closed polygon carries its own sketchy fill when the style has one.
      sketch.paint(ctx, sketch.polyline(pts, closed, { ...sk(), fill: closed && fillA > 0 }), pts[0], pts[1], true);
      return;
    }
    ctx.beginPath();
    ctx.moveTo(pts[0], pts[1]);
    for (let i = 1; i < n; i++) ctx.lineTo(pts[i * 2], pts[i * 2 + 1]);
    if (closed) ctx.closePath();
    ctx.stroke();
  };

  const fillPath = (build: () => void) => {
    if (fillA <= 0) return;
    ctx.beginPath();
    build();
    ctx.fill();
  };

  const roundedRectPath = (x: number, y: number, w: number, h: number, r: number) => {
    r = Math.min(r, w / 2, h / 2);
    if (r <= 0) {
      ctx.moveTo(x, y);
      ctx.lineTo(x + w, y);
      ctx.lineTo(x + w, y + h);
      ctx.lineTo(x, y + h);
      ctx.closePath();
      return;
    }
    ctx.moveTo(x + r, y);
    ctx.arcTo(x + w, y, x + w, y + h, r);
    ctx.arcTo(x + w, y + h, x, y + h, r);
    ctx.arcTo(x, y + h, x, y, r);
    ctx.arcTo(x, y, x + w, y, r);
    ctx.closePath();
  };

  const diamondPath = (x: number, y: number, w: number, h: number, r: number) => {
    const t = [x + w / 2, y];
    const ri = [x + w, y + h / 2];
    const b = [x + w / 2, y + h];
    const l = [x, y + h / 2];
    if (r <= 0) {
      ctx.moveTo(t[0], t[1]);
      ctx.lineTo(ri[0], ri[1]);
      ctx.lineTo(b[0], b[1]);
      ctx.lineTo(l[0], l[1]);
      ctx.closePath();
      return;
    }
    ctx.moveTo((t[0] + l[0]) / 2, (t[1] + l[1]) / 2);
    ctx.arcTo(t[0], t[1], ri[0], ri[1], r);
    ctx.arcTo(ri[0], ri[1], b[0], b[1], r);
    ctx.arcTo(b[0], b[1], l[0], l[1], r);
    ctx.arcTo(l[0], l[1], t[0], t[1], r);
    ctx.closePath();
  };

  const setFont = (size: number) => {
    ctx.font = `${size}px ${FONT_FAMILY}`;
  };

  const len = buf.length;
  let i = 0;
  while (i < len) {
    const op = buf[i];
    switch (op) {
      case OP_TRANSFORM: {
        zoom = buf[i + 1];
        camX = buf[i + 2];
        camY = buf[i + 3];
        ctx.setTransform(dpr * zoom, 0, 0, dpr * zoom, dpr * camX, dpr * camY);
        i += 4;
        break;
      }
      case OP_GRID: {
        const spacing = buf[i + 1];
        const kind = buf[i + 2];
        const color = rgba(palette.map(buf[i + 3]), buf[i + 4]);
        const x0 = Math.floor(-camX / zoom / spacing) * spacing;
        const y0 = Math.floor(-camY / zoom / spacing) * spacing;
        const x1 = (opts.width - camX) / zoom;
        const y1 = (opts.height - camY) / zoom;
        ctx.globalAlpha = 1;
        ctx.setLineDash([]);
        if (kind === 1) {
          ctx.strokeStyle = color;
          ctx.lineWidth = 1 / zoom;
          ctx.beginPath();
          for (let x = x0; x <= x1; x += spacing) {
            ctx.moveTo(x, y0);
            ctx.lineTo(x, y1);
          }
          for (let y = y0; y <= y1; y += spacing) {
            ctx.moveTo(x0, y);
            ctx.lineTo(x1, y);
          }
          ctx.stroke();
        } else {
          ctx.fillStyle = color;
          const s = 1.6 / zoom;
          for (let x = x0; x <= x1; x += spacing) {
            for (let y = y0; y <= y1; y += spacing) ctx.fillRect(x - s / 2, y - s / 2, s, s);
          }
        }
        i += 5;
        break;
      }
      case OP_STYLE: {
        // Display colours: the theme may remap the stored ones (themeColors.ts).
        strokeRgb = palette.map(buf[i + 1]);
        strokeA = buf[i + 2];
        fillA = buf[i + 4];
        ctx.strokeStyle = rgba(strokeRgb, strokeA);
        ctx.fillStyle = rgba(palette.map(buf[i + 3]), fillA);
        lw = buf[i + 5];
        ctx.lineWidth = lw;
        const on = buf[i + 6];
        const off = buf[i + 7];
        dash = on > 0 || off > 0 ? [on, off] : [];
        ctx.setLineDash(dash);
        ctx.globalAlpha = buf[i + 8];
        rough = buf[i + 9];
        seed = buf[i + 10];
        i += 11;
        break;
      }
      case OP_RECT: {
        const [x, y, w, h, r] = [buf[i + 1], buf[i + 2], buf[i + 3], buf[i + 4], buf[i + 5]];
        if (rough > 0) {
          sketch.paint(ctx, sketch.rectangle(w, h, r, sk()), x, y, true);
        } else {
          fillPath(() => roundedRectPath(x, y, w, h, r));
          ctx.beginPath();
          roundedRectPath(x, y, w, h, r);
          ctx.stroke();
        }
        i += 6;
        break;
      }
      case OP_DIAMOND: {
        const [x, y, w, h, r] = [buf[i + 1], buf[i + 2], buf[i + 3], buf[i + 4], buf[i + 5]];
        if (rough > 0) {
          sketch.paint(ctx, sketch.diamond(w, h, r, sk()), x, y, true);
        } else {
          fillPath(() => diamondPath(x, y, w, h, r));
          ctx.beginPath();
          diamondPath(x, y, w, h, r);
          ctx.stroke();
        }
        i += 6;
        break;
      }
      case OP_ELLIPSE: {
        const [x, y, w, h] = [buf[i + 1], buf[i + 2], buf[i + 3], buf[i + 4]];
        const cx = x + w / 2;
        const cy = y + h / 2;
        const rx = Math.max(w / 2, 0.5);
        const ry = Math.max(h / 2, 0.5);
        if (rough > 0) {
          sketch.paint(ctx, sketch.ellipse(rx * 2, ry * 2, sk()), cx - rx, cy - ry, true);
        } else {
          fillPath(() => ctx.ellipse(cx, cy, rx, ry, 0, 0, Math.PI * 2));
          ctx.beginPath();
          ctx.ellipse(cx, cy, rx, ry, 0, 0, Math.PI * 2);
          ctx.stroke();
        }
        i += 5;
        break;
      }
      case OP_POLY: {
        const n = buf[i + 1];
        const flags = buf[i + 2];
        const pts = Array.from(buf.subarray(i + 3, i + 3 + n * 2));
        if (flags & POLY_SMOOTH && n > 2) {
          // Freehand: quadratic curves through segment midpoints.
          ctx.beginPath();
          ctx.moveTo(pts[0], pts[1]);
          for (let k = 1; k < n - 1; k++) {
            ctx.quadraticCurveTo(pts[k * 2], pts[k * 2 + 1], (pts[k * 2] + pts[k * 2 + 2]) / 2, (pts[k * 2 + 1] + pts[k * 2 + 3]) / 2);
          }
          ctx.lineTo(pts[n * 2 - 2], pts[n * 2 - 1]);
          ctx.stroke();
        } else if (n === 1) {
          ctx.beginPath();
          ctx.ellipse(pts[0], pts[1], lw / 2, lw / 2, 0, 0, Math.PI * 2);
          ctx.fillStyle = ctx.strokeStyle;
          ctx.fill();
        } else {
          if (flags & POLY_CLOSED && rough <= 0) {
            fillPath(() => {
              ctx.moveTo(pts[0], pts[1]);
              for (let k = 1; k < n; k++) ctx.lineTo(pts[k * 2], pts[k * 2 + 1]);
              ctx.closePath();
            });
          }
          strokePolygon(pts, (flags & POLY_CLOSED) !== 0);
        }
        i += 3 + n * 2;
        break;
      }
      case OP_CUBIC: {
        const c = buf.subarray(i + 1, i + 9);
        if (rough > 0) {
          sketch.paint(ctx, sketch.cubic(c, { ...sk(), fill: false }), c[0], c[1], false);
        } else {
          ctx.beginPath();
          ctx.moveTo(c[0], c[1]);
          ctx.bezierCurveTo(c[2], c[3], c[4], c[5], c[6], c[7]);
          ctx.stroke();
        }
        i += 9;
        break;
      }
      case OP_ARROWHEAD: {
        const [tx, ty, angle, size, solid] = [buf[i + 1], buf[i + 2], buf[i + 3], buf[i + 4], buf[i + 5]];
        const spread = 0.45;
        const w1x = -size * Math.cos(angle - spread);
        const w1y = -size * Math.sin(angle - spread);
        const w2x = -size * Math.cos(angle + spread);
        const w2y = -size * Math.sin(angle + spread);
        ctx.setLineDash([]);
        if (solid) {
          // Filled triangle in the stroke colour; the outline (same colour)
          // rounds its corners like the line's joins.
          const fillStyle = ctx.fillStyle;
          ctx.fillStyle = ctx.strokeStyle;
          if (rough > 0) {
            sketch.paint(ctx, sketch.triangleHead([w1x, w1y, w2x, w2y], sk()), tx, ty, true);
          } else {
            ctx.beginPath();
            ctx.moveTo(tx, ty);
            ctx.lineTo(tx + w1x, ty + w1y);
            ctx.lineTo(tx + w2x, ty + w2y);
            ctx.closePath();
            ctx.fill();
            ctx.stroke();
          }
          ctx.fillStyle = fillStyle;
        } else if (rough > 0) {
          sketch.paint(ctx, sketch.arrowhead([w1x, w1y, w2x, w2y], sk()), tx, ty, false);
        } else {
          ctx.beginPath();
          ctx.moveTo(tx + w1x, ty + w1y);
          ctx.lineTo(tx, ty);
          ctx.lineTo(tx + w2x, ty + w2y);
          ctx.stroke();
        }
        ctx.setLineDash(dash);
        i += 6;
        break;
      }
      case OP_TEXT: {
        const text = strings[buf[i + 1]] ?? '';
        const [x, y, w, h, fs, mode, halign] = [
          buf[i + 2], buf[i + 3], buf[i + 4], buf[i + 5], buf[i + 6], buf[i + 7], buf[i + 8],
        ];
        if (text) {
          setFont(fs);
          ctx.fillStyle = ctx.strokeStyle;
          const lh = fs * LINE_HEIGHT;
          ctx.textBaseline = 'alphabetic';
          const base = baselineOffset(ctx, fs);
          if (mode === 0 || mode === 3) {
            // Text node: 0 = lines as typed, 3 = word-wrapped at the box width.
            ctx.textAlign = TEXT_ALIGNS[halign] ?? 'left';
            const lines = mode === 3 ? wrapLines(ctx, text, w) : text.split('\n');
            const lx = x + (w * halign) / 2;
            lines.forEach((line, k) => ctx.fillText(line, lx, y + lh * k + base));
          } else if (mode === 1) {
            // Shape label: wrapped inside the padded box, vertically centred.
            ctx.textAlign = TEXT_ALIGNS[halign] ?? 'center';
            const inner = Math.max(w - LABEL_PADDING * 2, fs);
            const lines = wrapLines(ctx, text, inner);
            const top = y + h / 2 - (lines.length * lh) / 2;
            const lx = x + w / 2 + (inner / 2) * (halign - 1);
            lines.forEach((line, k) => ctx.fillText(line, lx, top + lh * k + base));
          } else {
            // Edge label: centred on (x, y) with a halo so it reads over the line.
            ctx.textAlign = 'center';
            const lines = text.split('\n');
            const top = y - (lines.length * lh) / 2;
            ctx.setLineDash([]);
            const prevWidth = ctx.lineWidth;
            const prevStroke = ctx.strokeStyle;
            ctx.lineWidth = fs * 0.35;
            ctx.strokeStyle = palette.labelHalo;
            lines.forEach((line, k) => ctx.strokeText(line, x, top + lh * k + base));
            ctx.lineWidth = prevWidth;
            ctx.strokeStyle = prevStroke;
            ctx.setLineDash(dash);
            lines.forEach((line, k) => ctx.fillText(line, x, top + lh * k + base));
          }
        }
        i += 9;
        break;
      }
      case OP_IMAGE: {
        const id = strings[buf[i + 1]] ?? '';
        const [x, y, w, h, r] = [buf[i + 2], buf[i + 3], buf[i + 4], buf[i + 5], buf[i + 6]];
        const img = opts.images?.(id) ?? null;
        ctx.save();
        ctx.setLineDash([]);
        ctx.beginPath();
        roundedRectPath(x, y, w, h, r);
        if (img) {
          if (r > 0) ctx.clip();
          ctx.drawImage(img, x, y, w, h);
        } else {
          // Placeholder while the picture decodes (or if it can't be).
          ctx.fillStyle = palette.placeholderFill;
          ctx.fill();
          ctx.strokeStyle = palette.placeholderStroke;
          ctx.lineWidth = 1 / zoom;
          ctx.stroke();
        }
        ctx.restore();
        i += 7;
        break;
      }
      case OP_ICON: {
        const id = strings[buf[i + 1]] ?? '';
        const [x, y, w, h] = [buf[i + 2], buf[i + 3], buf[i + 4], buf[i + 5]];
        // Nothing is drawn until the tinted icon has decoded (it repaints then).
        const img = opts.images?.(id, strokeRgb) ?? null;
        if (img) {
          const alpha = ctx.globalAlpha;
          ctx.globalAlpha = alpha * strokeA;
          ctx.drawImage(img, x, y, w, h);
          ctx.globalAlpha = alpha;
        }
        i += 6;
        break;
      }
      case OP_ROTATE: {
        // Camera transform composed with a rotation about (cx, cy).
        const [cx, cy, angle] = [buf[i + 1], buf[i + 2], buf[i + 3]];
        const s = dpr * zoom;
        const cos = Math.cos(angle);
        const sin = Math.sin(angle);
        const e = cx - cos * cx + sin * cy;
        const f = cy - sin * cx - cos * cy;
        ctx.setTransform(s * cos, s * sin, -s * sin, s * cos, s * e + dpr * camX, s * f + dpr * camY);
        i += 4;
        break;
      }
      case OP_CIRCLE: {
        const [cx, cy, r] = [buf[i + 1], buf[i + 2], buf[i + 3]];
        ctx.beginPath();
        ctx.ellipse(cx, cy, r, r, 0, 0, Math.PI * 2);
        if (fillA > 0) ctx.fill();
        if (strokeA > 0) ctx.stroke();
        i += 4;
        break;
      }
      default:
        // Unknown opcode: the buffer is out of sync with this renderer.
        console.error(`DrawBox renderer: unknown opcode ${op} at ${i}`);
        return;
    }
  }
  ctx.globalAlpha = 1;
}

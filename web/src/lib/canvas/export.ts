// PNG / SVG export. Both spin up a throw-away viewer engine from the document
// bytes, fit it to the scene bounds, and replay the same render list through
// either an offscreen canvas or SvgContext.

import { Engine, loadEngine, wasmMemory } from '../engine';
import { drawRenderList, type Ctx } from './renderer';
import { FONT_FAMILY } from './protocol';
import { loadImage } from './images';
import { LIGHT, type Palette } from './themeColors';

/**
 * `palette`: display colours to export in (default LIGHT, the stored ones).
 * `background`: CSS colour or 'transparent'; defaults to the palette's canvas.
 */
interface ExportOptions {
  padding?: number;
  background?: string;
  palette?: Palette;
}

interface Prepared {
  buf: Float32Array;
  strings: string[];
  width: number;
  height: number;
  images: (id: string, tint?: number) => HTMLImageElement | null;
}

async function prepare(doc: Uint8Array, padding: number, palette: Palette, render: (p: Prepared) => void): Promise<void> {
  await loadEngine();
  const engine = Engine.new_viewer(false, false, false);
  try {
    engine.import_colbin(doc);
    const b = engine.scene_bounds();
    const width = b.length ? Math.ceil(b[2] - b[0] + padding * 2) : 320;
    const height = b.length ? Math.ceil(b[3] - b[1] + padding * 2) : 200;
    engine.set_viewport(width, height);
    engine.fit_view(padding);
    // Decode every picture first: the export is drawn in one pass.
    // Icons, once per colour they are drawn in ("<id>|<rgb>"), as the
    // renderer will ask for them: in the palette's display colour.
    const refs: [string, number | undefined][] = [
      ...engine.image_ids().map((id): [string, undefined] => [id, undefined]),
      ...engine.icon_refs().map((r): [string, number] => {
        const [id, rgb] = r.split('|');
        return [id, palette.map(Number(rgb))];
      }),
    ];
    const decoded = await Promise.all(refs.map(([id, tint]) => loadImage(id, engine, tint)));
    const key = (id: string, tint?: number) => (tint === undefined ? id : `${id}|${tint}`);
    const pictures = new Map(refs.map(([id, tint], k) => [key(id, tint), decoded[k]]));
    engine.build_static();
    // Copy out: the view into wasm memory is only valid until the next allocation.
    const buf = new Float32Array(wasmMemory().buffer, engine.static_ptr(), engine.static_len()).slice();
    const images = (id: string, tint?: number) => pictures.get(key(id, tint)) ?? null;
    render({ buf, strings: engine.static_strings(), width, height, images });
  } finally {
    engine.free();
  }
}

export async function exportPng(doc: Uint8Array, opts: ExportOptions & { scale?: number } = {}): Promise<Blob> {
  const scale = opts.scale ?? 2;
  const palette = opts.palette ?? LIGHT;
  let canvas!: HTMLCanvasElement;
  await prepare(doc, opts.padding ?? 32, palette, ({ buf, strings, width, height, images }) => {
    canvas = document.createElement('canvas');
    canvas.width = width * scale;
    canvas.height = height * scale;
    const ctx = canvas.getContext('2d')!;
    if (opts.background !== 'transparent') {
      ctx.fillStyle = opts.background ?? palette.canvasBg;
      ctx.fillRect(0, 0, canvas.width, canvas.height);
    }
    drawRenderList(ctx, buf, strings, { dpr: scale, width, height, images, palette });
  });
  return new Promise((resolve, reject) =>
    canvas.toBlob((b) => (b ? resolve(b) : reject(new Error('PNG encoding failed'))), 'image/png'),
  );
}

/** SVG markup. Transparent unless `background` (or a non-LIGHT `palette`) gives it one. */
export async function exportSvg(doc: Uint8Array, opts: ExportOptions = {}): Promise<string> {
  const palette = opts.palette ?? LIGHT;
  // Kept transparent by default in the light theme, as before; a dark export
  // needs its background or the light ink would vanish on a white page.
  const background = opts.background ?? (opts.palette && opts.palette !== LIGHT ? palette.canvasBg : undefined);
  let svg = '';
  await prepare(doc, opts.padding ?? 32, palette, ({ buf, strings, width, height, images }) => {
    const ctx = new SvgContext();
    drawRenderList(ctx, buf, strings, { dpr: 1, width, height, images, palette });
    const bg = background && background !== 'transparent' ? `<rect width="100%" height="100%" fill="${esc(background)}"/>` : '';
    svg =
      `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">` +
      bg +
      ctx.body() +
      `</svg>`;
  });
  return svg;
}

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const n = (v: number) => +v.toFixed(2);

/**
 * Records 2D-context calls as SVG elements. Supports exactly what
 * `drawRenderList` uses; `ellipse` is only ever called for full ellipses.
 */
class SvgContext implements Ctx {
  strokeStyle: string | CanvasGradient | CanvasPattern = '#000';
  fillStyle: string | CanvasGradient | CanvasPattern = '#000';
  lineWidth = 1;
  globalAlpha = 1;
  lineCap: CanvasLineCap = 'round';
  lineJoin: CanvasLineJoin = 'round';
  font = `16px ${FONT_FAMILY}`;
  textAlign: CanvasTextAlign = 'left';
  textBaseline: CanvasTextBaseline = 'alphabetic';

  private out: string[] = [];
  private d: string[] = [];
  private dash: number[] = [];
  private matrix = 'matrix(1 0 0 1 0 0)';
  /** Id of the active <clipPath> (set by `clip`, scoped by save/restore). */
  private clipId = '';
  private clips = 0;
  private stack: Array<Pick<SvgContext, 'strokeStyle' | 'fillStyle' | 'lineWidth' | 'globalAlpha'> & { dash: number[]; matrix: string; clipId: string }> = [];
  private measure = document.createElement('canvas').getContext('2d')!;

  body(): string {
    return this.out.join('');
  }

  save(): void {
    const { strokeStyle, fillStyle, lineWidth, globalAlpha, dash, matrix, clipId } = this;
    this.stack.push({ strokeStyle, fillStyle, lineWidth, globalAlpha, dash, matrix, clipId });
  }
  restore(): void {
    const s = this.stack.pop();
    if (s) Object.assign(this, s);
  }
  clip(): void {
    if (!this.d.length) return;
    // Coordinates are in the user space of the clipped element, which carries
    // the same transform, so the path needs none of its own.
    const id = `df-clip-${++this.clips}`;
    this.out.push(`<clipPath id="${id}"><path d="${this.d.join('')}"/></clipPath>`);
    this.clipId = id;
  }
  drawImage(img: HTMLImageElement, x: number, y: number, w: number, h: number): void {
    this.out.push(
      `<image href="${esc(img.src)}" x="${n(x)}" y="${n(y)}" width="${n(w)}" height="${n(h)}" preserveAspectRatio="none" ${this.common()}/>`,
    );
  }

  setTransform(a?: unknown, b?: number, c?: number, d?: number, e?: number, f?: number): void {
    this.matrix = `matrix(${[a as number, b, c, d, e, f].map((v) => n(v ?? 0)).join(' ')})`;
  }
  beginPath(): void {
    this.d = [];
  }
  moveTo(x: number, y: number): void {
    this.d.push(`M${n(x)} ${n(y)}`);
  }
  lineTo(x: number, y: number): void {
    this.d.push(`L${n(x)} ${n(y)}`);
  }
  quadraticCurveTo(cx: number, cy: number, x: number, y: number): void {
    this.d.push(`Q${n(cx)} ${n(cy)} ${n(x)} ${n(y)}`);
  }
  bezierCurveTo(a: number, b: number, c: number, d: number, x: number, y: number): void {
    this.d.push(`C${n(a)} ${n(b)} ${n(c)} ${n(d)} ${n(x)} ${n(y)}`);
  }
  arcTo(x1: number, y1: number, x2: number, y2: number, r: number): void {
    // Rounded corner: approximate with a quadratic through the corner, ending
    // `r` along the next edge.
    const len = Math.hypot(x2 - x1, y2 - y1) || 1;
    const ex = x1 + ((x2 - x1) / len) * r;
    const ey = y1 + ((y2 - y1) / len) * r;
    const last = this.d[this.d.length - 1] ?? '';
    const m = /(-?[\d.]+) (-?[\d.]+)$/.exec(last);
    if (m) {
      const px = +m[1];
      const py = +m[2];
      const l0 = Math.hypot(x1 - px, y1 - py) || 1;
      const sx = x1 - ((x1 - px) / l0) * r;
      const sy = y1 - ((y1 - py) / l0) * r;
      this.d.push(`L${n(sx)} ${n(sy)}`);
    }
    this.d.push(`Q${n(x1)} ${n(y1)} ${n(ex)} ${n(ey)}`);
  }
  ellipse(cx: number, cy: number, rx: number, ry: number): void {
    this.d.push(
      `M${n(cx + rx)} ${n(cy)}A${n(rx)} ${n(ry)} 0 1 0 ${n(cx - rx)} ${n(cy)}A${n(rx)} ${n(ry)} 0 1 0 ${n(cx + rx)} ${n(cy)}Z`,
    );
  }
  closePath(): void {
    this.d.push('Z');
  }
  setLineDash(segments: number[]): void {
    this.dash = segments;
  }
  private common(): string {
    return (
      `transform="${this.matrix}"` +
      (this.globalAlpha < 1 ? ` opacity="${n(this.globalAlpha)}"` : '') +
      (this.clipId ? ` clip-path="url(#${this.clipId})"` : '')
    );
  }
  fill(rule?: CanvasFillRule): void {
    if (!this.d.length) return;
    const fr = rule === 'evenodd' ? ' fill-rule="evenodd"' : '';
    this.out.push(`<path d="${this.d.join('')}" fill="${this.fillStyle}"${fr} ${this.common()}/>`);
  }
  stroke(): void {
    if (!this.d.length) return;
    const dash = this.dash.length ? ` stroke-dasharray="${this.dash.map(n).join(' ')}"` : '';
    this.out.push(
      `<path d="${this.d.join('')}" fill="none" stroke="${this.strokeStyle}" stroke-width="${n(this.lineWidth)}" stroke-linecap="${this.lineCap}" stroke-linejoin="${this.lineJoin}"${dash} ${this.common()}/>`,
    );
  }
  fillRect(x: number, y: number, w: number, h: number): void {
    this.out.push(`<rect x="${n(x)}" y="${n(y)}" width="${n(w)}" height="${n(h)}" fill="${this.fillStyle}" ${this.common()}/>`);
  }
  private textAttrs(): string {
    const size = parseFloat(this.font) || 16;
    const anchor = this.textAlign === 'center' ? 'middle' : this.textAlign === 'right' || this.textAlign === 'end' ? 'end' : 'start';
    const baseline = this.textBaseline === 'middle' ? 'central' : this.textBaseline === 'top' ? 'hanging' : 'auto';
    return `font-family="${esc(FONT_FAMILY)}" font-size="${n(size)}" text-anchor="${anchor}" dominant-baseline="${baseline}"`;
  }
  fillText(text: string, x: number, y: number): void {
    this.out.push(`<text x="${n(x)}" y="${n(y)}" ${this.textAttrs()} fill="${this.fillStyle}" ${this.common()}>${esc(text)}</text>`);
  }
  strokeText(text: string, x: number, y: number): void {
    this.out.push(
      `<text x="${n(x)}" y="${n(y)}" ${this.textAttrs()} fill="none" stroke="${this.strokeStyle}" stroke-width="${n(this.lineWidth)}" stroke-linejoin="round" ${this.common()}>${esc(text)}</text>`,
    );
  }
  measureText(text: string): TextMetrics {
    this.measure.font = this.font;
    return this.measure.measureText(text);
  }
}

// Hand-drawn ("sloppy") strokes via roughjs 4.6.4 — the same library and
// version Excalidraw's renderer is output-identical to — configured with
// Excalidraw's per-shape options (see packages/element/src/shape.ts there).
//
// Shapes are generated at the origin and cached by geometry + style + seed,
// so panning, zooming and moving a shape reuse the same sketch (no
// shimmer, no regeneration). Drawing goes through our `Ctx` subset, so the
// SVG exporter gets the same strokes.

import { RoughGenerator } from 'roughjs/bin/generator';
import type { Drawable, Options } from 'roughjs/bin/core';
import type { Ctx } from './renderer';

const generator = new RoughGenerator();
// LRU (Map keeps insertion order; a hit is re-inserted at the end).
const cache = new Map<string, Drawable[]>();
const CACHE_LIMIT = 8000;

export interface SketchStyle {
  /** 1 = artist, 2 = cartoonist (0 never reaches here: it is drawn crisp). */
  roughness: number;
  seed: number;
  width: number;
  dashed: boolean;
  fill: boolean;
}

/** Excalidraw's `adjustRoughness`: tame small shapes so they stay legible. */
function adjustRoughness(r: number, w: number, h: number, linear: boolean, rounded: boolean): number {
  const max = Math.max(w, h);
  const min = Math.min(w, h);
  if ((min >= 20 && max >= 50) || (min >= 15 && rounded) || (linear && max >= 50)) return r;
  return Math.min(r / (max < 10 ? 3 : 2), 2.5);
}

/** Excalidraw's `generateRoughOptions`. Colours are placeholders: the
 *  renderer strokes/fills with the context's current style. */
function options(s: SketchStyle, roughness: number, continuousPath: boolean): Options {
  return {
    seed: Math.max(1, Math.round(s.seed)),
    roughness,
    // Non-solid strokes: a single pass (dashes would overlap) and a touch wider.
    disableMultiStroke: s.dashed,
    strokeWidth: s.dashed ? s.width + 0.5 : s.width,
    fillWeight: s.width / 2,
    hachureGap: s.width * 4,
    preserveVertices: continuousPath || s.roughness < 2,
    stroke: '#000',
    // No roughjs fill: its solid fill is a separately jittered path (with
    // extra roughness) that spills past the stroke. `withOutlineFill` derives
    // the fill from the stroke itself instead.
    fill: undefined,
  };
}

/**
 * Prepends a fill that follows the sketch's own outline: each stroke pass
 * chained into a closed loop (Excalidraw does the same for arrowheads, see
 * `fillArrowheadOutline`). The fill edge then always sits under the stroke,
 * so it can neither spill out nor leave gaps.
 */
function withOutlineFill(d: Drawable, multiStroke: boolean): Drawable {
  const groups: Drawable['sets'][number]['ops'][] = [];
  for (const set of d.sets) {
    if (set.type !== 'path') continue;
    for (const op of set.ops) {
      if (op.op === 'move' || !groups.length) groups.push([]);
      groups[groups.length - 1].push(op);
    }
  }
  // A lone `move` (svg path's initial M) carries no geometry. Multi-stroke
  // then emits each segment twice in a row: split into the two passes.
  const segs = groups.filter((g) => g.length > 1);
  const passes = multiStroke && segs.length > 1 ? [0, 1].map((p) => segs.filter((_, k) => k % 2 === p)) : [segs];
  // One closed loop per pass, each filled on its own: the union covers the
  // band between the two strokes where they drift apart (e.g. at corners).
  // They must not share one path: where a pass twists at a corner it forms a
  // small reverse-wound lobe, and summed with the other loop's winding that
  // cancels to zero and punches a hole.
  const fills = passes.map((pass) => ({
    type: 'fillPath' as const,
    ops: pass.flat().map((op, k) => (k > 0 && op.op === 'move' ? { op: 'lineTo' as const, data: op.data } : op)),
  }));
  return { ...d, sets: [...fills, ...d.sets] };
}

/** Shape drawables get the outline fill when the style has a fill. */
const filled = (d: Drawable, s: SketchStyle): Drawable[] => [s.fill ? withOutlineFill(d, !s.dashed) : d];

function cached(key: string, make: () => Drawable[]): Drawable[] {
  let d = cache.get(key);
  if (d) {
    cache.delete(key);
  } else {
    if (cache.size >= CACHE_LIMIT) {
      // Drop the least recently used eighth in one go.
      let n = CACHE_LIMIT >> 3;
      for (const k of cache.keys()) {
        cache.delete(k);
        if (--n === 0) break;
      }
    }
    d = make();
  }
  cache.set(key, d);
  return d;
}

const styleKey = (s: SketchStyle) => `${s.roughness}|${s.seed}|${s.width}|${+s.dashed}|${+s.fill}`;

export function rectangle(w: number, h: number, r: number, s: SketchStyle): Drawable[] {
  return cached(`R|${w}|${h}|${r}|${styleKey(s)}`, () => {
    const rough = adjustRoughness(s.roughness, w, h, false, r > 0);
    if (r <= 0) return filled(generator.rectangle(0, 0, w, h, options(s, rough, false)), s);
    r = Math.min(r, w / 2, h / 2);
    const d =
      `M ${r} 0 L ${w - r} 0 Q ${w} 0, ${w} ${r} L ${w} ${h - r} Q ${w} ${h}, ${w - r} ${h} ` +
      `L ${r} ${h} Q 0 ${h}, 0 ${h - r} L 0 ${r} Q 0 0, ${r} 0`;
    return filled(generator.path(d, options(s, rough, true)), s);
  });
}

export function diamond(w: number, h: number, r: number, s: SketchStyle): Drawable[] {
  return cached(`D|${w}|${h}|${r}|${styleKey(s)}`, () => {
    const rough = adjustRoughness(s.roughness, w, h, false, r > 0);
    const v: [number, number][] = [[w / 2, 0], [w, h / 2], [w / 2, h], [0, h / 2]];
    if (r <= 0) return filled(generator.polygon(v, options(s, rough, false)), s);
    // Cut each vertex `r` along both of its edges and bridge with a curve
    // through the vertex (Excalidraw's rounded-diamond construction).
    const side = Math.hypot(w / 2, h / 2);
    const t = Math.min(r / side, 0.5);
    const lerp = (a: number[], b: number[], k: number) => [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
    let d = '';
    for (let i = 0; i < 4; i++) {
      const prev = v[(i + 3) % 4];
      const cur = v[i];
      const next = v[(i + 1) % 4];
      const a = lerp(cur, prev, t);
      const b = lerp(cur, next, t);
      d += `${i === 0 ? 'M' : 'L'} ${a[0]} ${a[1]} C ${cur[0]} ${cur[1]}, ${cur[0]} ${cur[1]}, ${b[0]} ${b[1]} `;
    }
    return filled(generator.path(d + 'Z', options(s, rough, true)), s);
  });
}

export function ellipse(w: number, h: number, s: SketchStyle): Drawable[] {
  return cached(`E|${w}|${h}|${styleKey(s)}`, () => {
    const o = options(s, adjustRoughness(s.roughness, w, h, false, false), false);
    o.curveFitting = 1;
    return filled(generator.ellipse(w / 2, h / 2, w, h, o), s);
  });
}

/** Open or closed polyline, relative to its first point. */
export function polyline(pts: number[], closed: boolean, s: SketchStyle): Drawable[] {
  const x0 = pts[0];
  const y0 = pts[1];
  const rel: [number, number][] = [];
  let minX = 0, minY = 0, maxX = 0, maxY = 0;
  for (let k = 0; k < pts.length; k += 2) {
    const p: [number, number] = [pts[k] - x0, pts[k + 1] - y0];
    rel.push(p);
    minX = Math.min(minX, p[0]); maxX = Math.max(maxX, p[0]);
    minY = Math.min(minY, p[1]); maxY = Math.max(maxY, p[1]);
  }
  return cached(`P|${+closed}|${rel.join(';')}|${styleKey(s)}`, () => {
    const rough = adjustRoughness(s.roughness, maxX - minX, maxY - minY, !closed, false);
    const o = options(s, rough, false);
    return closed ? filled(generator.polygon(rel, o), s) : [generator.linearPath(rel, o)];
  });
}

/** Cubic Bézier (curved edges), relative to its start point. */
export function cubic(c: ArrayLike<number>, s: SketchStyle): Drawable[] {
  const r = [0, 0, c[2] - c[0], c[3] - c[1], c[4] - c[0], c[5] - c[1], c[6] - c[0], c[7] - c[1]];
  return cached(`C|${r.join(',')}|${styleKey(s)}`, () => {
    const span = Math.hypot(r[6], r[7]);
    const o = options(s, adjustRoughness(s.roughness, span, span, true, false), true);
    return [generator.path(`M 0 0 C ${r[2]} ${r[3]}, ${r[4]} ${r[5]}, ${r[6]} ${r[7]}`, o)];
  });
}

/** Arrowhead: two strokes into the tip, roughness capped at 1 and always
 *  solid (Excalidraw's `generateArrowheadLinesToTip`). Relative to the tip. */
export function arrowhead(wings: [number, number, number, number], s: SketchStyle): Drawable[] {
  return cached(`A|${wings.join(',')}|${styleKey(s)}`, () => {
    const o = options({ ...s, dashed: false, fill: false }, Math.min(1, s.roughness), false);
    return [generator.line(wings[0], wings[1], 0, 0, o), generator.line(wings[2], wings[3], 0, 0, o)];
  });
}

/** Solid triangular arrowhead (tip at the origin, then both wings), filled
 *  along its own sketchy outline; roughness capped at 1 like `arrowhead`. */
export function triangleHead(wings: [number, number, number, number], s: SketchStyle): Drawable[] {
  return cached(`T|${wings.join(',')}|${styleKey(s)}`, () => {
    const st = { ...s, dashed: false, fill: true };
    const o = options(st, Math.min(1, s.roughness), false);
    return filled(generator.polygon([[0, 0], [wings[0], wings[1]], [wings[2], wings[3]]], o), st);
  });
}

/** Paints drawables translated by (dx, dy): outline sets with the context's
 *  stroke style, fill sets with its fill style. */
export function paint(ctx: Ctx, drawables: Drawable[], dx: number, dy: number, doFill: boolean): void {
  for (const d of drawables) {
    for (const set of d.sets) {
      if (set.type === 'fillSketch') continue; // only produced by hachure fills
      if (set.type === 'fillPath' && !doFill) continue;
      ctx.beginPath();
      for (const { op, data } of set.ops) {
        if (op === 'move') ctx.moveTo(data[0] + dx, data[1] + dy);
        else if (op === 'lineTo') ctx.lineTo(data[0] + dx, data[1] + dy);
        else ctx.bezierCurveTo(data[0] + dx, data[1] + dy, data[2] + dx, data[3] + dy, data[4] + dx, data[5] + dy);
      }
      // Nonzero: the outline fill is one simple loop; evenodd would punch
      // holes where the hand-drawn corners overlap.
      if (set.type === 'fillPath') ctx.fill('nonzero');
      else ctx.stroke();
    }
  }
}

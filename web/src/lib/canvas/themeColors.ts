/**
 * Display colours per theme. Documents always store light-theme colours; in
 * the dark theme the canvas (and anything previewing document colours, like
 * the inspector swatches) shows them through `DARK.map`, which flips HSL
 * lightness and keeps the hue — dark ink turns light, pastel fills turn deep,
 * and text keeps its contrast against its fill. Pictures are never mapped.
 */
import type { Theme } from '../theme.svelte';

export interface Palette {
  /** Display colour (0xRRGGBB) for a document colour (0xRRGGBB). */
  map(rgb: number): number;
  /** Canvas background. */
  canvasBg: string;
  /** Halo drawn behind edge labels so they read over the line. */
  labelHalo: string;
  /** Image placeholder while a picture decodes. */
  placeholderFill: string;
  placeholderStroke: string;
}

export const LIGHT: Palette = {
  map: (rgb) => rgb,
  canvasBg: '#ffffff',
  labelHalo: 'rgba(255,255,255,0.92)',
  placeholderFill: '#f1f3f5',
  placeholderStroke: '#ced4da',
};

/**
 * UI accents drawn on the canvas (selection, hover halo, anchors). They are
 * already chosen to read on both backgrounds, so they are not flipped.
 */
const KEEP = new Set([0x6965db, 0x7b6cf6]);

/** Lightness range the dark theme maps onto (white → MIN, black → MAX). */
const MIN_L = 0.07;
const MAX_L = 0.92;
/**
 * < 1 lifts mid-tones, so saturated ink (red, blue…) gets a bit brighter on
 * the dark canvas instead of darker, while pastel fills still turn deep.
 */
const GAMMA = 0.7;

function invertLightness(rgb: number): number {
  const r = ((rgb >> 16) & 255) / 255;
  const g = ((rgb >> 8) & 255) / 255;
  const b = (rgb & 255) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min; // chroma
  let h = 0;
  if (d > 0) {
    if (max === r) h = ((g - b) / d + 6) % 6;
    else if (max === g) h = (b - r) / d + 2;
    else h = (r - g) / d + 4;
    h /= 6;
  }
  const l2 = MIN_L + (MAX_L - MIN_L) * Math.pow(1 - l, GAMMA);
  // Keep the chroma rather than the HSL saturation: a pastel (S = 1 near
  // white) would otherwise turn into a fully saturated near-black.
  const c = Math.min(d, 1 - Math.abs(2 * l2 - 1));
  // HSL → RGB (in chroma form).
  const ch = (n: number) => {
    const k = (n + h * 12) % 12;
    return Math.round(255 * (l2 - (c / 2) * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  };
  return (ch(0) << 16) | (ch(8) << 8) | ch(4);
}

const darkCache = new Map<number, number>();

export const DARK: Palette = {
  map(rgb) {
    rgb &= 0xffffff;
    if (KEEP.has(rgb)) return rgb;
    let out = darkCache.get(rgb);
    if (out === undefined) {
      out = invertLightness(rgb);
      darkCache.set(rgb, out);
    }
    return out;
  },
  canvasBg: '#121214',
  labelHalo: 'rgba(18,18,20,0.92)',
  placeholderFill: '#26262e',
  placeholderStroke: '#3a3a46',
};

export const paletteFor = (theme: Theme): Palette => (theme === 'dark' ? DARK : LIGHT);

/** `#rrggbb` for a 0xRRGGBB colour. */
export const rgbToHex = (rgb: number) => '#' + (rgb & 0xffffff).toString(16).padStart(6, '0');

/** Display colour of a `#rrggbb` document colour, as `#rrggbb`. */
export function displayHex(palette: Palette, hex: string): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  return m ? rgbToHex(palette.map(parseInt(m[1], 16))) : hex;
}

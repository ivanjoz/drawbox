import { tr } from '../i18n.svelte';
// Picture cache shared by every editor, renderer and export on the page.
//
// The engine stores pictures as encoded bytes keyed by a content hash, so an
// id always means the same pixels and one decoded <img> per id can serve every
// engine. Images use data: URLs so SVG export can embed them as they are.

import type { Engine } from '../engine';

/** MIME types accepted for pasting, dropping and inserting. */
export const IMAGE_TYPES = ['image/png', 'image/jpeg', 'image/webp', 'image/gif'];

type Entry = { img: HTMLImageElement | null; ready: Promise<HTMLImageElement | null> };
const cache = new Map<string, Entry>();

function bytesToDataUrl(bytes: Uint8Array, mime: string): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(r.result as string);
    r.onerror = () => reject(r.error);
    r.readAsDataURL(new Blob([bytes as BlobPart], { type: mime }));
  });
}

/** An SVG icon with `currentColor` replaced by `tint` (0xRRGGBB), as a data: URL. */
function tintedSvgUrl(bytes: Uint8Array, tint: number): string {
  const hex = '#' + (tint & 0xffffff).toString(16).padStart(6, '0');
  const svg = new TextDecoder().decode(bytes).replace(/currentColor/g, hex);
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

const cacheKey = (id: string, tint?: number) => (tint === undefined ? id : `${id}#${tint}`);

/**
 * Decodes picture `id` from `engine` (once per page and tint); null if it
 * can't be decoded. `tint` recolours an SVG icon (see `OP_ICON`).
 */
export function loadImage(id: string, engine: Engine, tint?: number): Promise<HTMLImageElement | null> {
  const key = cacheKey(id, tint);
  let entry = cache.get(key);
  if (!entry) {
    const bytes = engine.image_data(id);
    const mime = engine.image_mime(id) || 'image/png';
    const e: Entry = { img: null, ready: Promise.resolve(null) };
    const url =
      tint !== undefined && mime === 'image/svg+xml'
        ? Promise.resolve(tintedSvgUrl(bytes, tint))
        : bytesToDataUrl(bytes, mime);
    e.ready = bytes.length
      ? url
          .then(async (url) => {
            const img = new Image();
            img.src = url;
            await img.decode();
            e.img = img;
            return img;
          })
          .catch((err) => {
            console.error(`DrawBox: could not decode image ${id}`, err);
            return null;
          })
      : Promise.resolve(null);
    // An unknown id is not cached: the bytes may arrive with a later import.
    if (!bytes.length) return e.ready;
    cache.set(key, e);
    entry = e;
  }
  return entry.ready;
}

/**
 * Resolver for `drawRenderList`: the decoded picture, or null while it is
 * still loading (it then calls `onload` once, to schedule a repaint).
 */
export function imageResolver(engine: Engine, onload: () => void): (id: string, tint?: number) => HTMLImageElement | null {
  return (id, tint) => {
    const hit = cache.get(cacheKey(id, tint));
    if (hit?.img) return hit.img;
    loadImage(id, engine, tint).then((img) => img && onload());
    return null;
  };
}

/** Sniffs the real type from the magic bytes (servers and clipboards mislabel). */
export function sniffImageType(b: Uint8Array): string | null {
  const at = (i: number, s: string) => [...s].every((c, k) => b[i + k] === c.charCodeAt(0));
  if (b[0] === 0x89 && at(1, 'PNG')) return 'image/png';
  if (b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) return 'image/jpeg';
  if (at(0, 'RIFF') && at(8, 'WEBP')) return 'image/webp';
  if (at(0, 'GIF8')) return 'image/gif';
  return null;
}

/** Longest side (px) a stored picture keeps; larger ones are scaled down. */
const MAX_SIDE = 2048;
/** Pictures bigger than this are re-encoded (as WebP) when that saves bytes. */
const MAX_BYTES = 1024 * 1024;

export interface PreparedImage {
  bytes: Uint8Array;
  mime: string;
  width: number;
  height: number;
}

/**
 * Validates a picture and keeps the document small: anything over
 * `MAX_SIDE` px or `MAX_BYTES` is scaled down and re-encoded as WebP (only if
 * that is actually smaller). GIFs keep their bytes so they stay animated in
 * the SVG export, unless they are too large.
 */
export async function prepareImage(blob: Blob): Promise<PreparedImage> {
  let bytes = new Uint8Array(await blob.arrayBuffer());
  let mime = sniffImageType(bytes);
  if (!mime) throw new Error(tr({ es: 'formato de imagen no soportado (usa PNG, JPEG, WebP o GIF)', en: 'unsupported image format (use PNG, JPEG, WebP or GIF)' }));
  const bitmap = await createImageBitmap(new Blob([bytes as BlobPart], { type: mime }));
  let { width, height } = bitmap;
  try {
    const scale = Math.min(1, MAX_SIDE / Math.max(width, height));
    if (scale < 1 || bytes.length > MAX_BYTES) {
      const w = Math.max(1, Math.round(width * scale));
      const h = Math.max(1, Math.round(height * scale));
      const canvas = document.createElement('canvas');
      canvas.width = w;
      canvas.height = h;
      canvas.getContext('2d')!.drawImage(bitmap, 0, 0, w, h);
      const out = await new Promise<Blob | null>((r) => canvas.toBlob(r, 'image/webp', 0.9));
      // Browsers without a WebP encoder fall back to PNG; keep whichever is smaller.
      if (out && (scale < 1 || out.size < bytes.length)) {
        bytes = new Uint8Array(await out.arrayBuffer());
        mime = sniffImageType(bytes) ?? out.type;
        [width, height] = [w, h];
      }
    }
  } finally {
    bitmap.close();
  }
  return { bytes, mime, width, height };
}

/** First `<img src>` in a clipboard/drag HTML fragment. */
export function imageUrlFromHtml(html: string): string | null {
  if (!html) return null;
  const img = new DOMParser().parseFromString(html, 'text/html').querySelector('img[src]');
  return img?.getAttribute('src') || null;
}

/** A pasted/dropped string that is a picture URL (http(s) or data:). */
export function imageUrlFromText(text: string): string | null {
  const t = text.trim();
  if (/^data:image\/(png|jpe?g|webp|gif);base64,/i.test(t)) return t;
  if (/^https?:\/\/\S+$/i.test(t) && /\.(png|jpe?g|webp|gif)(\?\S*)?$/i.test(t.split('#')[0])) return t;
  return null;
}

/** Downloads a picture URL; fails when the site blocks cross-origin reads (CORS). */
export async function fetchImage(url: string): Promise<Blob> {
  let res: Response;
  try {
    res = await fetch(url, { mode: 'cors', credentials: 'omit' });
  } catch {
    throw new Error(
      tr({
        es: 'el sitio no permite leer esta imagen (CORS); usa "Copiar imagen" en lugar de copiar su dirección',
        en: 'the site does not allow reading this image (CORS); use "Copy image" instead of copying its address',
      }),
    );
  }
  if (!res.ok) throw new Error(`${tr({ es: 'falló la descarga', en: 'download failed' })} (HTTP ${res.status})`);
  return res.blob();
}

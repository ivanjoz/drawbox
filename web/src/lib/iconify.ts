// Icons for the Icons tool: the built-in catalog (icons/catalog.ts, works
// offline) plus a live search of the public Iconify API
// (https://iconify.design). An inserted icon is stored in the document as a
// standalone SVG, so diagrams never depend on the API afterwards.

export interface IconDef {
  /** Iconify name, `prefix:name`. */
  id: string;
  label: string;
  /** Extra search words (built-in icons carry Spanish synonyms). */
  keywords?: string;
  width: number;
  height: number;
  /** SVG content without the outer `<svg>`; draws with `currentColor`. */
  body: string;
}

export interface IconCategory {
  title: string;
  icons: IconDef[];
}

const API = 'https://api.iconify.design';
/**
 * Sets the online search looks in: single-colour sets (they follow the
 * icon colour) plus `logos` for full-colour brand and cloud-service logos.
 */
const SEARCH_PREFIXES = ['tabler', 'mdi', 'carbon', 'material-symbols', 'simple-icons', 'logos'];
/** Smallest `limit` the search endpoint accepts. */
const SEARCH_LIMIT = 64;

/** `DataTransfer` type carrying an `IconDef` (JSON) dragged from the library to the canvas. */
export const ICON_DRAG_TYPE = 'application/x-drawbox-icon';

/** Longest side of an inserted icon, in world units. */
export const ICON_SIZE = 64;

/** A standalone SVG document for `icon` (what the engine stores). */
export function iconSvg(icon: IconDef): string {
  // A large intrinsic size keeps the browser's rasterisation sharp when zoomed in.
  const scale = 256 / Math.max(icon.width, icon.height);
  const w = Math.round(icon.width * scale);
  const h = Math.round(icon.height * scale);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${icon.width} ${icon.height}">${icon.body}</svg>`;
}

/** World size of an inserted icon: `ICON_SIZE` on its longest side. */
export function iconSize(icon: IconDef): [number, number] {
  const k = ICON_SIZE / Math.max(icon.width, icon.height);
  return [icon.width * k, icon.height * k];
}

/** Lower-case, accent-free text for matching ("Ñandú" -> "nandu"). */
export function normalize(s: string): string {
  return s.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase().trim();
}

/** Whether every word of `query` (normalized) appears in the icon's name, label or keywords. */
export function matches(icon: IconDef, query: string): boolean {
  const hay = normalize(`${icon.label} ${icon.keywords ?? ''} ${icon.id.replace(/[:-]/g, ' ')}`);
  return query.split(/\s+/).every((w) => hay.includes(w));
}

/** Spanish words people type for diagram icons -> the English the API indexes. */
const SPANISH: Record<string, string> = {
  persona: 'person', personas: 'people', usuario: 'user', usuarios: 'users', cliente: 'customer',
  celular: 'phone', movil: 'mobile', telefono: 'phone', computadora: 'computer', portatil: 'laptop',
  servidor: 'server', 'base de datos': 'database', bd: 'database', nube: 'cloud', red: 'network',
  archivo: 'file', carpeta: 'folder', correo: 'mail', mensaje: 'message', candado: 'lock',
  llave: 'key', seguridad: 'security', escudo: 'shield', empresa: 'building', edificio: 'building',
  tienda: 'store', almacen: 'warehouse', camion: 'truck', carrito: 'cart', pago: 'payment',
  dinero: 'money', factura: 'invoice', reloj: 'clock', calendario: 'calendar', grafico: 'chart',
  reporte: 'report', configuracion: 'settings', buscar: 'search', impresora: 'printer',
  robot: 'robot', 'inteligencia artificial': 'artificial intelligence', ia: 'ai', mundo: 'world',
  casa: 'home', fabrica: 'factory', banco: 'bank', tarjeta: 'card', campana: 'bell', alerta: 'alert',
  planta: 'plant', fruta: 'fruit', arandano: 'blueberry', agricultura: 'agriculture',
};

function toEnglish(query: string): string {
  const q = normalize(query);
  return SPANISH[q] ?? q.split(/\s+/).map((w) => SPANISH[w] ?? w).join(' ');
}

interface IconifyJson {
  prefix: string;
  width?: number;
  height?: number;
  icons: Record<string, { body: string; width?: number; height?: number }>;
  aliases?: Record<string, { parent: string }>;
}

/** Bodies fetched so far, by `prefix:name`. */
const fetched = new Map<string, IconDef>();

const titleCase = (name: string) => name.replace(/-/g, ' ').replace(/^\w/, (c) => c.toUpperCase());

/** Downloads the SVG bodies of `ids` (`prefix:name`), one request per icon set. */
async function fetchIcons(ids: string[], signal?: AbortSignal): Promise<void> {
  const bySet = new Map<string, string[]>();
  for (const id of ids) {
    if (fetched.has(id)) continue;
    const [prefix, name] = id.split(':');
    bySet.set(prefix, [...(bySet.get(prefix) ?? []), name]);
  }
  await Promise.all(
    [...bySet].map(async ([prefix, names]) => {
      const res = await fetch(`${API}/${prefix}.json?icons=${names.join(',')}`, { signal });
      if (!res.ok) throw new Error(`Iconify: HTTP ${res.status}`);
      const data: IconifyJson = await res.json();
      for (const name of names) {
        const icon = data.icons[name] ?? data.icons[data.aliases?.[name]?.parent ?? ''];
        if (!icon) continue;
        fetched.set(`${prefix}:${name}`, {
          id: `${prefix}:${name}`,
          label: titleCase(name),
          width: icon.width ?? data.width ?? 16,
          height: icon.height ?? data.height ?? 16,
          body: icon.body,
        });
      }
    }),
  );
}

/** Searches Iconify (Spanish queries are translated for common words). */
export async function searchIconify(query: string, signal?: AbortSignal): Promise<IconDef[]> {
  const q = toEnglish(query);
  if (!q) return [];
  const url = `${API}/search?query=${encodeURIComponent(q)}&limit=${SEARCH_LIMIT}&prefixes=${SEARCH_PREFIXES.join(',')}`;
  const res = await fetch(url, { signal });
  if (!res.ok) throw new Error(`Iconify: HTTP ${res.status}`);
  const ids: string[] = (await res.json()).icons ?? [];
  await fetchIcons(ids, signal);
  return ids.map((id) => fetched.get(id)).filter((i): i is IconDef => !!i);
}

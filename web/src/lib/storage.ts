/**
 * Saved-diagram storage for the "My Diagrams" panel.
 *
 * The editor only talks to the `DiagramStore` interface, so a host app can
 * back it with anything (a REST API, a database); `createIndexedDBStore` is
 * the built-in browser-local implementation.
 */
import { exportPng } from './canvas/export';

export interface DiagramMeta {
  id: string;
  name: string;
  createdAt: number;
  updatedAt: number;
  /** Size of the colbin document, in bytes. */
  bytes: number;
  thumbnail?: Blob;
}

export interface DiagramRecord extends DiagramMeta {
  /** The document as a Base64URL colbin string. */
  data: string;
}

export interface DiagramStore {
  /** All diagrams, most recently updated first (without `data`). */
  list(): Promise<DiagramMeta[]>;
  get(id: string): Promise<DiagramRecord | null>;
  /** Creates a diagram when `id` is omitted, otherwise overwrites it. */
  save(d: { id?: string; name: string; data: string; thumbnail?: Blob }): Promise<DiagramMeta>;
  rename(id: string, name: string): Promise<void>;
  remove(id: string): Promise<void>;
}

const STORE = 'diagrams';

function req<T>(r: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
  });
}

function meta({ data: _data, ...m }: DiagramRecord): DiagramMeta {
  return m;
}

export function createIndexedDBStore(dbName = 'drawbox'): DiagramStore {
  let dbp: Promise<IDBDatabase> | null = null;
  const db = () =>
    (dbp ??= new Promise((resolve, reject) => {
      const open = indexedDB.open(dbName, 1);
      open.onupgradeneeded = () => open.result.createObjectStore(STORE, { keyPath: 'id' });
      open.onsuccess = () => resolve(open.result);
      open.onerror = () => reject(open.error);
    }));
  const tx = async (mode: IDBTransactionMode) => (await db()).transaction(STORE, mode).objectStore(STORE);

  const get = async (id: string) => ((await req((await tx('readonly')).get(id))) as DiagramRecord | undefined) ?? null;

  return {
    async list() {
      const all = (await req((await tx('readonly')).getAll())) as DiagramRecord[];
      return all.map(meta).sort((a, b) => b.updatedAt - a.updatedAt);
    },
    get,
    async save({ id, name, data, thumbnail }) {
      const now = Date.now();
      const prev = id ? await get(id) : null;
      const rec: DiagramRecord = {
        id: prev?.id ?? id ?? crypto.randomUUID(),
        name: name.trim() || 'Untitled',
        createdAt: prev?.createdAt ?? now,
        updatedAt: now,
        bytes: Math.floor((data.length * 3) / 4),
        thumbnail,
        data,
      };
      await req((await tx('readwrite')).put(rec));
      return meta(rec);
    },
    async rename(id, name) {
      const rec = await get(id);
      if (!rec) return;
      rec.name = name.trim() || 'Untitled';
      rec.updatedAt = Date.now();
      await req((await tx('readwrite')).put(rec));
    },
    async remove(id) {
      await req((await tx('readwrite')).delete(id));
    },
  };
}

/** Renders a small PNG preview (fits `w`×`h`) of a colbin document. */
export async function makeThumbnail(doc: Uint8Array, w = 320, h = 200): Promise<Blob | undefined> {
  try {
    const full = await createImageBitmap(await exportPng(doc, { scale: 1, padding: 16 }));
    const k = Math.min(1, w / full.width, h / full.height);
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(full.width * k));
    canvas.height = Math.max(1, Math.round(full.height * k));
    const ctx = canvas.getContext('2d')!;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(full, 0, 0, canvas.width, canvas.height);
    full.close();
    return await new Promise((resolve) => canvas.toBlob((b) => resolve(b ?? undefined), 'image/png'));
  } catch {
    // Empty documents (nothing to frame) have no preview.
    return undefined;
  }
}

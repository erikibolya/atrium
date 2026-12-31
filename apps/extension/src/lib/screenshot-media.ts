import { assertValidDraft, type CaptureDraft } from "@atrium/annotations";
import { parsePngDataUrl, PNG_DATA_URL_PREFIX } from "./png.ts";
import { base64ToBytes, bytesToBase64 } from "./recording-drafts.ts";

export const INLINE_SCREENSHOT_BYTES = 256 * 1024;
const MAX_BYTES = 25 * 1024 * 1024;
const DB = "atrium-screenshot-media";
const STORE = "png";

export interface ScreenshotMediaStore {
  get(key: string): Promise<Blob | undefined>;
  add(key: string, value: Blob): Promise<void>;
  prune(keep: ReadonlySet<string>, retired: ReadonlySet<string>): Promise<void>;
}

// Separate from the recording database: its version, keys and cleanup belong
// to the recording pipeline. Resolve only on transaction commit, not request success.
async function transaction<T>(
  mode: IDBTransactionMode, action: (store: IDBObjectStore) => IDBRequest<T> | void,
): Promise<T | undefined> {
  const db = await new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open(DB, 1);
    request.onupgradeneeded = () => request.result.createObjectStore(STORE);
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
  try {
    return await new Promise<T | undefined>((resolve, reject) => {
      const tx = db.transaction(STORE, mode, { durability: "strict" });
      tx.onabort = () => reject(tx.error ?? new Error("Screenshot transaction aborted."));
      const request = action(tx.objectStore(STORE));
      tx.oncomplete = () => resolve(request ? request.result : undefined);
    });
  } finally {
    db.close();
  }
}

export const screenshotMedia: ScreenshotMediaStore = {
  get: key => transaction<Blob>("readonly", store => store.get(key)),
  async add(key, blob) {
    await transaction("readwrite", store => {
      store.add(blob, key);
      store.put(true, ["staged", key]);
    });
  },
  async prune(keep, retired) {
    if (!globalThis.indexedDB) return;
    await transaction("readwrite", store => {
      for (const key of retired) if (!keep.has(key)) store.delete(key);
      // Reclaim interrupted staging only. Other string keys may be recoverable.
      const keys = store.openKeyCursor(IDBKeyRange.bound(["staged"], ["staged", []]));
      keys.onsuccess = () => {
        const cursor = keys.result;
        if (!cursor) return;
        const key = cursor.key;
        if (Array.isArray(key) && key.length === 2 && key[0] === "staged" &&
            typeof key[1] === "string" && /^[a-f0-9]{64}$/.test(key[1])) {
          if (!keep.has(key[1])) store.delete(key[1]);
          store.delete(key);
        }
        cursor.continue();
      };
    });
  },
};

// Web Locks span service workers, extension pages and panels. The promise
// chain is for non-browser tests with injected media stores only.
let pending = Promise.resolve();
export async function withScreenshotLock<T>(task: () => Promise<T>): Promise<T> {
  if (globalThis.navigator?.locks) return await navigator.locks.request(DB, task);
  if (globalThis.indexedDB) throw new Error("Screenshot storage lock unavailable.");
  const result = pending.then(task);
  pending = result.then(() => {}, () => {});
  return result;
}

type ExternalDraft = Omit<CaptureDraft, "image_data_url"> & { image_sha256: string };
export type IndexedDraft = CaptureDraft | ExternalDraft;

function checkPng(draft: CaptureDraft): void {
  const info = parsePngDataUrl(draft.image_data_url);
  if (info.size_bytes > MAX_BYTES || info.size_bytes !== draft.media.size_bytes ||
      info.width !== draft.media.width || info.height !== draft.media.height) {
    throw new Error("Screenshot exceeds 25 MiB or does not match the draft.");
  }
}

async function digest(bytes: ArrayBuffer): Promise<string> {
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return Array.from(hash, byte => byte.toString(16).padStart(2, "0")).join("");
}

async function verifiedBytes(blob: Blob | undefined, key: string, size: number): Promise<ArrayBuffer> {
  if (!(blob instanceof Blob) || blob.type !== "image/png" || blob.size !== size || blob.size > MAX_BYTES) {
    throw new Error("Missing or invalid screenshot.");
  }
  const bytes = await blob.arrayBuffer();
  if (await digest(bytes) !== key) throw new Error("Screenshot integrity check failed.");
  return bytes;
}

export async function stageScreenshot(draft: CaptureDraft, media: ScreenshotMediaStore): Promise<IndexedDraft> {
  checkPng(draft);
  if (draft.media.size_bytes <= INLINE_SCREENSHOT_BYTES) return draft;
  const { image_data_url, ...metadata } = draft;
  const bytes = base64ToBytes(image_data_url.slice(PNG_DATA_URL_PREFIX.length)).buffer as ArrayBuffer;
  const key = await digest(bytes);
  const existing = await media.get(key);
  if (existing === undefined) {
    await media.add(key, new Blob([bytes], { type: "image/png" }));
  }
  await verifiedBytes(existing ?? await media.get(key), key, draft.media.size_bytes);
  return { ...metadata, image_sha256: key };
}

export async function restoreScreenshot(raw: unknown, media: ScreenshotMediaStore): Promise<CaptureDraft> {
  let value = raw;
  if (raw && typeof raw === "object" && "image_sha256" in raw) {
    const { image_sha256: key, ...metadata } = raw as ExternalDraft;
    if (typeof key !== "string" || !/^[a-f0-9]{64}$/.test(key) || "image_data_url" in metadata) {
      throw new Error("Invalid screenshot reference.");
    }
    const bytes = await verifiedBytes(await media.get(key), key, metadata.media.size_bytes);
    value = { ...metadata, image_data_url: PNG_DATA_URL_PREFIX + bytesToBase64(new Uint8Array(bytes)) };
  }
  const draft = assertValidDraft(value);
  checkPng(draft);
  return draft;
}

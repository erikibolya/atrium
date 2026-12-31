/**
 * Offline draft storage shape + chrome.storage.local adapter.
 *
 * The v1 local index accepts legacy inline PNGs and content-addressed references.
 * Only hydrated CaptureDraft objects leave this adapter.
 */
import {
  assertValidDraft,
  validateDraft,
  type CaptureDraft,
} from "@atrium/annotations";
import { defaultLocalStorage, type StorageAreaLike } from "./storage.ts";
import {
  restoreScreenshot, screenshotMedia, stageScreenshot, withScreenshotLock,
  type IndexedDraft, type ScreenshotMediaStore,
} from "./screenshot-media.ts";

export const DRAFTS_STORAGE_KEY = "atrium.drafts.v1";
export const DRAFTS_SCHEMA_VERSION = 1 as const;
export const MAX_LOCAL_DRAFTS = 3;

export interface DraftStore {
  schema_version: typeof DRAFTS_SCHEMA_VERSION;
  active_draft_id: string | null;
  drafts: CaptureDraft[];
  /** Runtime only. Block export and mutations of partial snapshots; explicit clear is safe. */
  unavailable_count?: number;
}

export interface UpsertDraftOptions {
  /** Make the saved draft the active draft (default true). */
  activate?: boolean;
  maxDrafts?: number;
}

export function emptyDraftStore(): DraftStore {
  return { schema_version: DRAFTS_SCHEMA_VERSION, active_draft_id: null, drafts: [] };
}

/** Sanitize stored/corrupt data: keep only valid drafts, cap count, repair active id. */
export function normalizeDraftStore(raw: unknown): DraftStore {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return emptyDraftStore();
  const record = raw as Record<string, unknown>;
  const inputDrafts = Array.isArray(record.drafts) ? record.drafts : [];
  const drafts: CaptureDraft[] = [];
  for (const item of inputDrafts) {
    const result = validateDraft(item);
    if (result.ok) drafts.push(result.value);
    if (drafts.length >= MAX_LOCAL_DRAFTS) break;
  }
  const requestedActive =
    typeof record.active_draft_id === "string" ? record.active_draft_id : null;
  const active =
    requestedActive && drafts.some((draft) => draft.draft_id === requestedActive)
      ? requestedActive
      : (drafts[0]?.draft_id ?? null);
  return { schema_version: DRAFTS_SCHEMA_VERSION, active_draft_id: active, drafts };
}

/** Insert/replace a draft at the front (newest edit first), cap the list, update active id. */
export function upsertDraft(
  store: DraftStore,
  draft: CaptureDraft,
  options: UpsertDraftOptions = {},
): DraftStore {
  const validDraft = assertValidDraft(draft);
  const maxDrafts = options.maxDrafts ?? MAX_LOCAL_DRAFTS;
  if (!Number.isInteger(maxDrafts) || maxDrafts < 1) {
    throw new RangeError("maxDrafts must be a positive integer.");
  }
  const rest = store.drafts.filter((item) => item.draft_id !== validDraft.draft_id);
  const drafts = [validDraft, ...rest].slice(0, maxDrafts);
  const activate = options.activate ?? true;
  let active: string | null;
  if (activate) {
    active = validDraft.draft_id;
  } else if (
    store.active_draft_id &&
    drafts.some((item) => item.draft_id === store.active_draft_id)
  ) {
    active = store.active_draft_id;
  } else {
    active = drafts[0]?.draft_id ?? null;
  }
  return { ...store, schema_version: DRAFTS_SCHEMA_VERSION, active_draft_id: active, drafts };
}

/** Remove a draft; if it was active, fall back to the next remaining draft. */
export function removeDraft(store: DraftStore, draftId: string): DraftStore {
  const drafts = store.drafts.filter((item) => item.draft_id !== draftId);
  let active = store.active_draft_id;
  if (active === draftId || !drafts.some((item) => item.draft_id === active)) {
    active = drafts[0]?.draft_id ?? null;
  }
  return { ...store, schema_version: DRAFTS_SCHEMA_VERSION, active_draft_id: active, drafts };
}

export function getDraft(store: DraftStore, draftId: string): CaptureDraft | null {
  return store.drafts.find((item) => item.draft_id === draftId) ?? null;
}

export function activeDraft(store: DraftStore): CaptureDraft | null {
  if (!store.active_draft_id) return null;
  return getDraft(store, store.active_draft_id) ?? store.drafts[0] ?? null;
}

// All readers, writers and sweeps use the same lock. A crash can leave staged
// or retired blobs; a subsequent successful read retries cleanup. Never infer
// ownership from only the subset of entries we managed to hydrate.
function references(rows: readonly unknown[]): Set<string> {
  const keep = new Set<string>();
  for (const row of rows) {
    if (row && typeof row === "object" && "image_sha256" in row && typeof row.image_sha256 === "string" &&
        /^[a-f0-9]{64}$/.test(row.image_sha256)) {
      keep.add(row.image_sha256);
    }
  }
  return keep;
}

function retiredKeys(raw: object): Set<string> {
  return new Set("retired" in raw && Array.isArray(raw.retired)
    ? raw.retired.filter(key => typeof key === "string" && /^[a-f0-9]{64}$/.test(key)) : []);
}

async function sweep(storage: StorageAreaLike, media: ScreenshotMediaStore,
  index: { drafts: unknown[]; retired?: unknown }) {
  const retired = retiredKeys(index);
  await media.prune(references(index.drafts), retired);
  if (retired.size) {
    const { retired: _done, ...clean } = index;
    await storage.set({ [DRAFTS_STORAGE_KEY]: clean });
  }
}

async function readIndex(storage: StorageAreaLike, media: ScreenshotMediaStore): Promise<DraftStore> {
  const raw = (await storage.get(DRAFTS_STORAGE_KEY))[DRAFTS_STORAGE_KEY];
  if (raw === undefined) {
    // The very first save can crash before publishing an index. Only explicit
    // staging markers are eligible; ordinary PNG keys are never swept.
    await media.prune(new Set(), new Set()).catch(() => {});
    return emptyDraftStore();
  }
  if (!raw || typeof raw !== "object" || !("drafts" in raw) || !Array.isArray(raw.drafts) ||
      ("schema_version" in raw && raw.schema_version !== DRAFTS_SCHEMA_VERSION)) {
    return { ...emptyDraftStore(), unavailable_count: 1 };
  }
  const drafts: CaptureDraft[] = [];
  for (const row of raw.drafts.slice(0, MAX_LOCAL_DRAFTS)) {
    try {
      const draft = await restoreScreenshot(row, media);
      if (!drafts.some(other => other.draft_id === draft.draft_id)) drafts.push(draft);
    } catch {
      // Bad or temporarily inaccessible media must not prevent panel startup.
    }
  }
  const result = normalizeDraftStore({ ...raw, drafts });
  const missing = raw.drafts.length - result.drafts.length;
  if (missing) result.unavailable_count = missing;
  else await sweep(storage, media, { ...raw, drafts: raw.drafts }).catch(() => {});
  return result;
}

export async function loadDraftStore(
  storage: StorageAreaLike = defaultLocalStorage(),
  media: ScreenshotMediaStore = screenshotMedia,
): Promise<DraftStore> {
  return withScreenshotLock(() => readIndex(storage, media));
}

function requireComplete(store: DraftStore): void {
  if (store.unavailable_count) throw new Error("Screenshot drafts unavailable. Retry or clear local drafts.");
}

async function commitIndex(
  store: DraftStore, storage: StorageAreaLike, additionalValues: Record<string, unknown>, media: ScreenshotMediaStore,
  explicit?: boolean,
): Promise<DraftStore> {
  requireComplete(store);
  const normalized = normalizeDraftStore(store);
  if (normalized.drafts.length !== store.drafts.length ||
      new Set(normalized.drafts.map(draft => draft.draft_id)).size !== store.drafts.length) {
    throw new Error("Invalid or oversized screenshot draft list.");
  }
  const drafts: IndexedDraft[] = [];
  const previous = (await storage.get(DRAFTS_STORAGE_KEY))[DRAFTS_STORAGE_KEY];
  const prior = previous && typeof previous === "object" && "drafts" in previous &&
    Array.isArray(previous.drafts) && (!("schema_version" in previous) || previous.schema_version === 1)
    ? { ...previous, drafts: previous.drafts } : { drafts: [] };
  const retired = retiredKeys(prior);
  const index: { drafts: IndexedDraft[]; retired?: string[] } = { ...normalized, drafts };
  try {
    for (const draft of normalized.drafts) drafts.push(await stageScreenshot(draft, media));
    const keep = references(drafts);
    for (const key of references(prior.drafts)) if (!keep.has(key)) retired.add(key);
    if (retired.size) index.retired = [...retired];
    if (new TextEncoder().encode(JSON.stringify(index)).length > 4 * 1024 * 1024) {
      throw new Error("Screenshot draft index exceeds 4 MiB.");
    }
    await storage.set({ ...additionalValues, [DRAFTS_STORAGE_KEY]: index });
  } catch (error) {
    // Re-read the authoritative index, including on an ambiguous set failure.
    // An unreadable index means defer cleanup; never delete possibly live data.
    try {
      await readIndex(storage, media);
    } catch {
      // Keep the original persistence error.
    }
    throw error;
  }
  try {
    await sweep(storage, media, index);
  } catch (error) {
    // A confirmed upload must never be reported as a failed transport.
    if (explicit ?? drafts.length < prior.drafts.length) throw error;
  }
  return normalized;
}

export async function persistDraftStore(
  store: DraftStore,
  storage: StorageAreaLike = defaultLocalStorage(),
  additionalValues: Record<string, unknown> = {},
  media: ScreenshotMediaStore = screenshotMedia,
  explicit?: boolean,
): Promise<DraftStore> {
  return withScreenshotLock(() => commitIndex(store, storage, additionalValues, media, explicit));
}

export async function loadDraft(
  draftId: string,
  storage: StorageAreaLike = defaultLocalStorage(),
  media: ScreenshotMediaStore = screenshotMedia,
): Promise<CaptureDraft | null> {
  return getDraft(await loadDraftStore(storage, media), draftId);
}

function mutate(
  storage: StorageAreaLike, media: ScreenshotMediaStore, update: (store: DraftStore) => DraftStore,
): Promise<DraftStore> {
  return withScreenshotLock(async () => {
    const store = await readIndex(storage, media);
    requireComplete(store);
    return commitIndex(update(store), storage, {}, media);
  });
}

export async function saveDraft(
  draft: CaptureDraft,
  options: UpsertDraftOptions = {},
  storage: StorageAreaLike = defaultLocalStorage(),
  media: ScreenshotMediaStore = screenshotMedia,
): Promise<DraftStore> {
  return mutate(storage, media, store => {
    const limit = Math.min(MAX_LOCAL_DRAFTS, options.maxDrafts ?? MAX_LOCAL_DRAFTS);
    if (store.drafts.length + (getDraft(store, draft.draft_id) ? 0 : 1) > limit) {
      throw new Error("Screenshot draft limit reached. Delete a draft before capturing another.");
    }
    return upsertDraft(store, draft, options);
  });
}

export async function deleteDraft(
  draftId: string,
  storage: StorageAreaLike = defaultLocalStorage(),
  media: ScreenshotMediaStore = screenshotMedia,
): Promise<DraftStore> {
  return mutate(storage, media, store => removeDraft(store, draftId));
}

export async function setActiveDraft(
  draftId: string | null,
  storage: StorageAreaLike = defaultLocalStorage(),
  media: ScreenshotMediaStore = screenshotMedia,
): Promise<DraftStore> {
  return mutate(storage, media, store => {
    if (draftId !== null && !getDraft(store, draftId)) throw new Error("Draft not found.");
    return { ...store, active_draft_id: draftId ?? (store.drafts[0]?.draft_id ?? null) };
  });
}

/** Remove every local draft (used by Settings "clear local drafts" after confirmation). */
export async function clearAllDrafts(
  storage: StorageAreaLike = defaultLocalStorage(),
  media: ScreenshotMediaStore = screenshotMedia,
): Promise<DraftStore> {
  return persistDraftStore(emptyDraftStore(), storage, {}, media, true);
}

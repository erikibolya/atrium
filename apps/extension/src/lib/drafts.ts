/**
 * Offline draft storage shape + chrome.storage.local adapter.
 *
 * Stored under `atrium.drafts.v1`:
 *   { schema_version: 1, active_draft_id: UUIDv7 | null, drafts: CaptureDraft[] }
 * Screenshot PNG data URLs live in chrome.storage.local for the P0 skeleton (capped to
 * MAX_LOCAL_DRAFTS). P5-03 will move large media blobs to IndexedDB / OPFS; the draft JSON
 * shape (packages/annotations CaptureDraft) stays the same.
 */
import {
  assertValidDraft,
  validateDraft,
  type CaptureDraft,
} from "@atrium/annotations";
import { defaultLocalStorage, type StorageAreaLike } from "./storage.ts";

export const DRAFTS_STORAGE_KEY = "atrium.drafts.v1";
export const DRAFTS_SCHEMA_VERSION = 1 as const;
export const MAX_LOCAL_DRAFTS = 3;

export interface DraftStore {
  schema_version: typeof DRAFTS_SCHEMA_VERSION;
  active_draft_id: string | null;
  drafts: CaptureDraft[];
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
  return { schema_version: DRAFTS_SCHEMA_VERSION, active_draft_id: active, drafts };
}

/** Remove a draft; if it was active, fall back to the next remaining draft. */
export function removeDraft(store: DraftStore, draftId: string): DraftStore {
  const drafts = store.drafts.filter((item) => item.draft_id !== draftId);
  let active = store.active_draft_id;
  if (active === draftId || !drafts.some((item) => item.draft_id === active)) {
    active = drafts[0]?.draft_id ?? null;
  }
  return { schema_version: DRAFTS_SCHEMA_VERSION, active_draft_id: active, drafts };
}

export function getDraft(store: DraftStore, draftId: string): CaptureDraft | null {
  return store.drafts.find((item) => item.draft_id === draftId) ?? null;
}

export function activeDraft(store: DraftStore): CaptureDraft | null {
  if (!store.active_draft_id) return null;
  return getDraft(store, store.active_draft_id) ?? store.drafts[0] ?? null;
}

export async function loadDraftStore(
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<DraftStore> {
  const stored = await storage.get(DRAFTS_STORAGE_KEY);
  return normalizeDraftStore(stored[DRAFTS_STORAGE_KEY]);
}

export async function persistDraftStore(
  store: DraftStore,
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<DraftStore> {
  const normalized = normalizeDraftStore(store);
  await storage.set({ [DRAFTS_STORAGE_KEY]: normalized });
  return normalized;
}

export async function loadDraft(
  draftId: string,
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<CaptureDraft | null> {
  return getDraft(await loadDraftStore(storage), draftId);
}

export async function saveDraft(
  draft: CaptureDraft,
  options: UpsertDraftOptions = {},
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<DraftStore> {
  const store = await loadDraftStore(storage);
  return persistDraftStore(upsertDraft(store, draft, options), storage);
}

export async function deleteDraft(
  draftId: string,
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<DraftStore> {
  const store = await loadDraftStore(storage);
  return persistDraftStore(removeDraft(store, draftId), storage);
}

export async function setActiveDraft(
  draftId: string | null,
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<DraftStore> {
  const store = await loadDraftStore(storage);
  if (draftId !== null && !getDraft(store, draftId)) {
    throw new Error("Draft not found.");
  }
  return persistDraftStore(
    {
      ...store,
      active_draft_id: draftId ?? (store.drafts[0]?.draft_id ?? null),
    },
    storage,
  );
}

/** Remove every local draft (used by Settings "clear local drafts" after confirmation). */
export async function clearAllDrafts(
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<DraftStore> {
  return persistDraftStore(emptyDraftStore(), storage);
}

import { isUuidV7 } from "@atrium/annotations";
import { loadDraftStore } from "./drafts.ts";
import {
  RECORDINGS_STORAGE_KEY, RECORDING_STATE_STORAGE_KEY, RECORDING_SESSION_STORAGE_KEY,
  normalizeRecordingStore, type RecordingMediaStore, type RecordingDraftLike,
} from "./recording-drafts.ts";
import type { StorageAreaLike } from "./storage.ts";
import { serializedStorageWrite } from "./storage-writer.ts";

const KEY = "atrium.media.cleanup.v1";
export type RetiredVideo = { id: string; revision: string | null };

function record(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === "object" && !Array.isArray(value);
}

async function pending(storage: StorageAreaLike): Promise<RetiredVideo[]> {
  const raw = (await storage.get(KEY))[KEY];
  if (raw === undefined) return [];
  if (!Array.isArray(raw) || !raw.every(row => record(row) && isUuidV7(row.id) &&
      (row.revision === null || isUuidV7(row.revision)))) throw new Error("Invalid media cleanup list.");
  return raw;
}

export async function videoRetirements(items: RecordingDraftLike[], media?: RecordingMediaStore) {
  const result: RetiredVideo[] = [];
  for (const item of items) {
    // Imported recordings have no ownership of any local blob under their ID.
    if (item.kind !== "video" || item.media_data_url !== undefined || item.media_omitted) continue;
    if (!media) throw new Error("Recording storage unavailable.");
    // Never adopt a replacement as ours. Legacy drafts predate saved revisions.
    const revision = item.media_revision ?? await media.revision(item.draft_id);
    if (revision !== null && !isUuidV7(revision)) throw new Error("Invalid recording revision.");
    result.push({ id: item.draft_id, revision });
  }
  return result;
}

// Include in the same chrome.storage.local.set as the recording index and receipt.
export async function cleanupPatch(storage: StorageAreaLike, additions: RetiredVideo[]) {
  if (!additions.length) return {};
  const previous = await pending(storage);
  return { [KEY]: [...previous.filter(old => !additions.some(row => row.id === old.id)), ...additions] };
}

// Caller holds serializedStorageWrite. Never enumerate recordings in IndexedDB:
// the store also contains unfinished streams and potentially recoverable data.
export async function cleanVideos(
  storage: StorageAreaLike, media?: RecordingMediaStore, session?: StorageAreaLike, onlyId?: string,
) {
  const rows = await pending(storage);
  if (!rows.length) return;
  const local = await storage.get([RECORDINGS_STORAGE_KEY, RECORDING_STATE_STORAGE_KEY]);
  const index = local[RECORDINGS_STORAGE_KEY];
  const store = normalizeRecordingStore(index);
  if (!record(index) || index.schema_version !== 1 || !Array.isArray(index.recordings) ||
      !Array.isArray(index.traces) || store.recordings.length !== index.recordings.length ||
      store.traces.length !== index.traces.length || !media) throw new Error("Recording index unavailable.");
  const status = local[RECORDING_STATE_STORAGE_KEY];
  const active = (await session?.get(RECORDING_SESSION_STORAGE_KEY))?.[RECORDING_SESSION_STORAGE_KEY];
  const retry: RetiredVideo[] = [];
  let incomplete = false;
  for (const row of rows) {
    if (onlyId && row.id !== onlyId) {
      retry.push(row);
      continue;
    }
    if (store.recordings.some(item => item.draft_id === row.id) ||
        store.traces.some(item => item.draft_id === row.id) ||
        (record(active) && (active.recording_id === row.id || active.media_key === row.id)) ||
        (record(status) && status.recording_id === row.id && status.state !== "ready" && status.state !== "idle")) {
      retry.push(row);
      incomplete = true;
      continue;
    }
    try {
      await media.delete(row.id, row.revision);
    } catch {
      retry.push(row);
      incomplete = true;
    }
  }
  if (retry.length !== rows.length) await storage.set({ [KEY]: retry });
  if (incomplete) throw new Error("Local video cleanup incomplete.");
}

export function recoverMedia(storage: StorageAreaLike, media: RecordingMediaStore, session: StorageAreaLike) {
  return serializedStorageWrite(storage, async () => {
    await Promise.allSettled([cleanVideos(storage, media, session), loadDraftStore(storage)]);
  });
}

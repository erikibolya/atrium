/**
 * User-scoped injectable desktop draft storage.
 *
 * Production uses Rust commands (`capture_draft_*`) backed by the per-user app data directory
 * with bounded files, redaction and path containment; tests inject the in-memory implementation.
 * Browser web storage is never used.
 */
import type { DesktopCaptureDraft, CaptureDraftStorage, CaptureDraftSummary, SavedCaptureDraft, StudyRequest } from "./types";
import type { AccountScope } from "../../lib/runtime/types";
import { CaptureApiError, toCaptureApiError } from "./errors";

export type CaptureInvoke = (
  command: string,
  args?: Record<string, unknown>,
) => Promise<unknown>;

function cloneDraft(draft: DesktopCaptureDraft): DesktopCaptureDraft {
  return JSON.parse(JSON.stringify(draft)) as DesktopCaptureDraft;
}

export interface MemoryDraftStorage extends CaptureDraftStorage {
  snapshot(): DesktopCaptureDraft[];
  seed(drafts: readonly DesktopCaptureDraft[]): void;
}

function summary({ draft, revision, upload_active }: SavedCaptureDraft): CaptureDraftSummary {
  const { draft_id, project_id, upload_state } = draft;
  return { draft_id, project_id, upload_state, revision, upload_active };
}

function storageFailure(code = "storage_error"): CaptureApiError {
  return new CaptureApiError({ code, message: "Local draft storage failed." });
}

/** Deterministic in-memory storage used by tests and non-Tauri previews. */
export function createMemoryDraftStorage(
  initial: readonly DesktopCaptureDraft[] = [],
): MemoryDraftStorage {
  const records = new Map<string, SavedCaptureDraft>();
  const pendingStudies = new Map<string, { started: number; request_id: string }>();
  let sequence = 0;
  function write(draft: DesktopCaptureDraft, active: boolean) {
    pendingStudies.delete(draft.draft_id);
    const saved = { draft: cloneDraft(draft), revision: String(++sequence), upload_active: active };
    records.set(draft.draft_id, saved);
    return summary(saved);
  }
  function seed(drafts: readonly DesktopCaptureDraft[]) {
    for (const draft of drafts) write(draft, false);
  }
  seed(initial);
  return {
    async list() {
      return [...records.values()].map(summary);
    },
    async load(draftId) {
      const found = records.get(draftId);
      return found ? { ...found, draft: cloneDraft(found.draft) } : null;
    },
    async save(draft, expectedRevision) {
      const current = records.get(draft.draft_id);
      if ((current?.revision ?? null) !== expectedRevision || current?.draft.upload_state === "uploaded") {
        throw storageFailure("draft_changed");
      }
      const media = draft.media_data_url ?? current?.draft.media_data_url;
      if (!media || (current && current.draft.media_data_url !== media)) {
        throw storageFailure("draft_media_changed");
      }
      return write({ ...draft, media_data_url: media }, draft.upload_state === "uploading");
    },
    async studyRequest(draftId, captureId, expectedRevision, operation) {
      const current = records.get(draftId);
      if (!current || current.revision !== expectedRevision || current.draft.upload_state !== "uploaded" ||
          current.draft.receipt?.capture_id !== captureId) throw storageFailure("draft_changed");
      const old = pendingStudies.get(draftId);
      const now = Date.now();
      const fresh = old && old.started <= now && now - old.started < (24 * 60 - 5) * 60_000;
      let request_id: string;
      if (operation.kind === "confirm") {
        if (!old || old.request_id !== operation.request_id) throw storageFailure("draft_changed");
        request_id = old.request_id;
        pendingStudies.delete(draftId);
      } else {
        if (operation.kind === "begin" && old) {
          if (!fresh) throw storageFailure("study_replay_expired");
          return { revision: current.revision, request_id: old.request_id };
        }
        if (operation.kind === "replace_expired" && (!old || fresh)) throw storageFailure("draft_changed");
        request_id = crypto.randomUUID();
        pendingStudies.set(draftId, { started: now, request_id });
      }
      const revision = String(++sequence);
      records.set(draftId, { ...current, revision });
      return { revision, request_id };
    },
    async delete(draftId, expectedRevision) {
      const current = records.get(draftId);
      if (current && current.revision !== expectedRevision) throw storageFailure("draft_changed");
      records.delete(draftId);
      pendingStudies.delete(draftId);
    },
    snapshot() {
      return [...records.values()].map(({ draft }) => cloneDraft(draft));
    },
    seed,
  };
}

function validRevision(value: { revision?: unknown; upload_active?: unknown } | null) {
  return value && typeof value.revision === "string" && value.revision.length > 0 &&
    typeof value.upload_active === "boolean";
}

function validSummary(value: CaptureDraftSummary) {
  return validRevision(value) && typeof value.draft_id === "string" &&
    (value.project_id === null || typeof value.project_id === "string") &&
    ["local", "queued", "uploading", "uploaded", "failed"].includes(value.upload_state) &&
    (!value.upload_active || value.upload_state === "uploading");
}

async function invokeTyped<T>(
  invoke: CaptureInvoke,
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  try {
    return (await invoke(command, args)) as T;
  } catch (error) {
    throw toCaptureApiError(error);
  }
}

/** Tauri-backed draft storage using the P5-05 Rust capture draft store. */
export function createTauriDraftStorage(invoke: CaptureInvoke, scope: AccountScope): CaptureDraftStorage {
  const owner = Object.freeze({ ...scope });
  return {
    async list() {
      const items = await invokeTyped<CaptureDraftSummary[]>(invoke, "capture_draft_list", { owner });
      if (!Array.isArray(items) || !items.every(validSummary)) throw storageFailure();
      return items;
    },
    async load(draftId) {
      const loaded = await invokeTyped<SavedCaptureDraft | null>(
        invoke,
        "capture_draft_load",
        { owner, draftId },
      );
      if (loaded === null) return null;
      if (!validRevision(loaded) || loaded.draft?.draft_id !== draftId ||
        (loaded.upload_active && loaded.draft.upload_state !== "uploading")) throw storageFailure();
      return loaded;
    },
    async save(draft, expectedRevision) {
      const saved = await invokeTyped<CaptureDraftSummary>(invoke, "capture_draft_save", { owner, draft, expectedRevision });
      if (!validSummary(saved) || saved.draft_id !== draft.draft_id || saved.revision === expectedRevision ||
        saved.upload_state !== draft.upload_state || saved.project_id !== draft.project_id ||
        saved.upload_active !== (draft.upload_state === "uploading")) throw storageFailure();
      return saved;
    },
    async studyRequest(draftId, captureId, expectedRevision, operation) {
      const result = await invokeTyped<StudyRequest>(invoke, "capture_draft_study", {
        owner, draftId, captureId, expectedRevision, operation,
      });
      if (!result || typeof result.revision !== "string" || !result.revision ||
          (operation.kind !== "begin" && result.revision === expectedRevision) ||
          typeof result.request_id !== "string" ||
          !/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(result.request_id) ||
          (operation.kind === "confirm" && result.request_id !== operation.request_id)) throw storageFailure();
      return result;
    },
    async delete(draftId, expectedRevision) {
      await invokeTyped<unknown>(invoke, "capture_draft_delete", { owner, draftId, expectedRevision });
    },
  };
}

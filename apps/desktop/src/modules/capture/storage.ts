/**
 * User-scoped injectable desktop draft storage.
 *
 * Production uses Rust commands (`capture_draft_*`) backed by the per-user app data directory
 * with bounded files, redaction and path containment; tests inject the in-memory implementation.
 * Browser web storage is never used.
 */
import type { DesktopCaptureDraft, CaptureDraftStorage } from "./types";
import type { AccountScope } from "../../lib/runtime/types";
import { toCaptureApiError } from "./errors";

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

/** Deterministic in-memory storage used by tests and non-Tauri previews. */
export function createMemoryDraftStorage(
  initial: readonly DesktopCaptureDraft[] = [],
): MemoryDraftStorage {
  const records = new Map<string, DesktopCaptureDraft>();
  for (const draft of initial) records.set(draft.draft_id, cloneDraft(draft));
  return {
    async list() {
      return [...records.values()].map(cloneDraft);
    },
    async load(draftId) {
      const found = records.get(draftId);
      return found ? cloneDraft(found) : null;
    },
    async save(draft) {
      records.set(draft.draft_id, cloneDraft(draft));
    },
    async delete(draftId) {
      records.delete(draftId);
    },
    snapshot() {
      return [...records.values()].map(cloneDraft);
    },
    seed(drafts) {
      for (const draft of drafts) records.set(draft.draft_id, cloneDraft(draft));
    },
  };
}

interface DraftSummaryWire {
  draft_id?: unknown;
}

function isDraftSummaryList(value: unknown): value is DraftSummaryWire[] {
  return Array.isArray(value);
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
      const summaries = await invokeTyped<unknown>(invoke, "capture_draft_list", { owner });
      if (!isDraftSummaryList(summaries)) return [];
      const drafts: DesktopCaptureDraft[] = [];
      for (const summary of summaries) {
        const id = summary && typeof summary.draft_id === "string" ? summary.draft_id : null;
        if (!id) continue;
        const loaded = await invokeTyped<DesktopCaptureDraft | null>(
          invoke,
          "capture_draft_load",
          { owner, draftId: id },
        );
        if (loaded) drafts.push(loaded);
      }
      return drafts;
    },
    async load(draftId) {
      const loaded = await invokeTyped<DesktopCaptureDraft | null>(
        invoke,
        "capture_draft_load",
        { owner, draftId },
      );
      return loaded ?? null;
    },
    async save(draft) {
      await invokeTyped<unknown>(invoke, "capture_draft_save", { owner, draft });
    },
    async delete(draftId) {
      await invokeTyped<unknown>(invoke, "capture_draft_delete", { owner, draftId });
    },
  };
}

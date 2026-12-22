import { newUuidV7 } from "@atrium/annotations";
import { applyDraftEdits, type DraftEditPatch } from "./draft";
import type { CaptureDraftStorage, CaptureRuntimeContext, DesktopCaptureDraft } from "./types";

// Native v1 metadata has a closed schema. Reserve a local-only key namespace;
// copies never enter queue records, exports, or requests.
export const RECOVERY_PREFIX = "capture-recovery:v1:";

export function recoveryScope(runtime: CaptureRuntimeContext, accountId?: string | null) {
  if (!accountId || !runtime.profileId || runtime.authStatus !== "authenticated") return null;
  return JSON.stringify([
    runtime.profileId, accountId, runtime.serverUrl ?? null,
  ]);
}

// Keep identifiers and the server URL out of the bounded native key field.
export async function recoveryKey(scope: string): Promise<string> {
  const hash = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(scope));
  return RECOVERY_PREFIX + Array.from(new Uint8Array(hash), byte => byte.toString(16).padStart(2, "0")).join("");
}

// Order writes, deletes and the next mount's list across rapid close/reopen.
let pending: Promise<void> | undefined;
export function afterRecoveryWrites() {
  return pending;
}

export function writeRecovery(operation: () => Promise<void>, failed: () => void) {
  const work = (pending ? pending.then(operation) : operation()).catch(failed);
  pending = work;
  void work.then(() => {
    if (pending === work) pending = undefined;
  });
}

export function createRecoveryWriter(storage: CaptureDraftStorage, failed: () => void) {
  let id: string | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let save: ((copyId: string) => Promise<void>) | undefined;

  function flush() {
    clearTimeout(timer);
    if (save) {
      const copyId = id ??= newUuidV7();
      const persist = save;
      writeRecovery(() => persist(copyId), failed);
    }
    save = undefined;
  }

  function discard() {
    clearTimeout(timer);
    save = undefined;
    const previous = id;
    id = null;
    if (previous) writeRecovery(() => storage.delete(previous), failed);
  }

  return {
    flush,
    discard,
    resume(savedId: string) {
      discard();
      id = savedId;
    },
    schedule(key: Promise<string | null>, project: string | null, draft: DesktopCaptureDraft, patch: DraftEditPatch, now: Date) {
      clearTimeout(timer);
      save = async (copyId) => {
        const marker = await key;
        if (!marker) throw new Error("Invalid recovery scope");
        const edited = applyDraftEdits(draft, patch, now).draft;
        await storage.save({
          ...edited, draft_id: copyId, idempotency_key: `${marker}:${project ?? ""}`, receipt: null, upload_state: "local",
        });
      };
      timer = setTimeout(flush, 350);
    },
  };
}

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
  type Copy = { id: string; revision: string | null };
  let current: Copy | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let save: ((copy: Copy) => Promise<void>) | undefined;

  function flush() {
    clearTimeout(timer);
    if (save) {
      const copy = current ??= { id: newUuidV7(), revision: null };
      const persist = save;
      writeRecovery(() => persist(copy), failed);
    }
    save = undefined;
  }

  function discard() {
    clearTimeout(timer);
    save = undefined;
    const previous = current;
    current = null;
    if (previous) writeRecovery(async () => {
      if (previous.revision) await storage.delete(previous.id, previous.revision);
    }, failed);
  }

  return {
    flush,
    discard,
    resume(savedId: string, revision: string) {
      discard();
      current = { id: savedId, revision };
    },
    schedule(key: Promise<string | null>, project: string | null, draft: DesktopCaptureDraft, patch: DraftEditPatch, now: Date) {
      clearTimeout(timer);
      save = async (copy) => {
        const marker = await key;
        if (!marker) throw new Error("Invalid recovery scope");
        const { media_data_url, ...edited } = applyDraftEdits(draft, patch, now).draft;
        const result = await storage.save({
          ...edited, draft_id: copy.id, idempotency_key: `${marker}:${project ?? ""}`, receipt: null, upload_state: "local",
          ...(copy.revision ? {} : { media_data_url }),
        }, copy.revision);
        copy.revision = result.revision;
      };
      timer = setTimeout(flush, 350);
    },
  };
}

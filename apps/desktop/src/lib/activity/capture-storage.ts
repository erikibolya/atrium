/**
 * Observes local capture draft storage writes/deletes so the shell activity rail can reconcile
 * queued/failed draft counts without reaching into CaptureModule internals.
 */

import type { CaptureDraftStorage, DesktopCaptureDraft } from "../../modules/capture/types";

export interface WatchedCaptureStorage {
  /** Storage adapter passed to CaptureModule and read by the shell projection. */
  storage: CaptureDraftStorage;
  subscribe(listener: () => void): () => void;
}

export function createWatchedCaptureStorage(storage: CaptureDraftStorage): WatchedCaptureStorage {
  const listeners = new Set<() => void>();
  const notify = () => {
    for (const listener of [...listeners]) {
      try {
        listener();
      } catch {
        // A failed listener must not break persistence for other consumers.
      }
    }
  };
  return {
    storage: {
      list(): Promise<DesktopCaptureDraft[]> {
        return storage.list();
      },
      load(draftId: string): Promise<DesktopCaptureDraft | null> {
        return storage.load(draftId);
      },
      async save(draft: DesktopCaptureDraft): Promise<void> {
        await storage.save(draft);
        notify();
      },
      async delete(draftId: string): Promise<void> {
        await storage.delete(draftId);
        notify();
      },
    },
    subscribe(listener: () => void): () => void {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}

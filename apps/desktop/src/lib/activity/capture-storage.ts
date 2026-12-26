/**
 * Observes local capture draft storage writes/deletes so the shell activity rail can reconcile
 * queued/failed draft counts without reaching into CaptureModule internals.
 */

import type { CaptureDraftStorage } from "../../modules/capture/types";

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
      list: () => storage.list(),
      load: id => storage.load(id),
      // These private revisions never change the rail's queued/failed counts.
      studyRequest: (...args) => storage.studyRequest(...args),
      async save(draft, expectedRevision) {
        const result = await storage.save(draft, expectedRevision);
        notify();
        return result;
      },
      async delete(draftId, expectedRevision) {
        await storage.delete(draftId, expectedRevision);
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

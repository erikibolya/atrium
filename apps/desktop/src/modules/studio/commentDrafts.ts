import { useSyncExternalStore } from "react";
import type { StudioPermissions } from "./permissions";
import type { DesignCommentView } from "./types";

interface Draft {
  text: string;
  pending?: DesignCommentView;
  failure?: { error: unknown; text?: string };
  validation?: "studio.comments.required" | "studio.comments.tooLong";
}

function createDrafts() {
  let entries = new Map<string, Draft>();
  const listeners = new Set<() => void>();
  return {
    snapshot: () => entries,
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => { listeners.delete(listener); };
    },
    update(key: string, change: (previous: Draft) => Draft) {
      const next = change(entries.get(key) ?? { text: "" });
      entries = new Map(entries);
      if (next.text || next.pending || next.failure || next.validation) entries.set(key, next);
      else entries.delete(key);
      listeners.forEach(listener => listener());
    },
  };
}

// StudioShell memoizes a fresh permissions object per session and project.
// Tabs and study details remount within that scope, including during a POST.
const scopes = new WeakMap<StudioPermissions, ReturnType<typeof createDrafts>>();

export function useCommentDrafts(permissions: StudioPermissions, key: string) {
  let store = scopes.get(permissions);
  if (!store) {
    store = createDrafts();
    scopes.set(permissions, store);
  }
  const entries = useSyncExternalStore(store.subscribe, store.snapshot, store.snapshot);
  return {
    current: entries.get(key),
    drafts: Array.from(entries.values()),
    update: store.update.bind(store, key),
  };
}

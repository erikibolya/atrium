import * as React from "react";
import { Button } from "@atrium/ui";
import type { BriefContentView, BriefLocale, BriefSpecNode, BriefWorkspaceView } from "./types";

const labels = {
  en: {
    reference: "This reference document is read-only.",
    recover: "Recover edits",
    discard: "Discard local edits",
    found: "There are unsaved local edits for this revision. Recover them to continue editing.",
    stale: (from: number, to: number) =>
      `Local edits are based on revision ${from}. The server has revision ${to}. Copy the changes before discarding them.`,
    changes: "Local edits",
    unavailable: "Local recovery is unavailable. Save before closing or signing out.",
  },
  cs: {
    reference: "Tento referenční dokument je jen pro čtení.",
    recover: "Obnovit úpravy",
    discard: "Zahodit místní úpravy",
    found: "Pro tuto revizi existují neuložené místní úpravy. Obnovte je a pokračujte v úpravách.",
    stale: (from: number, to: number) =>
      `Místní úpravy vycházejí z revize ${from}. Na serveru je revize ${to}. Před zahozením si změny zkopírujte.`,
    changes: "Místní úpravy",
    unavailable: "Místní obnova není dostupná. Před zavřením nebo odhlášením změny uložte.",
  },
};

// Keep space for other documents. Never truncate a snapshot or evict another account's data.
const MAX_CHARS = 2_000_000;
type Draft = {
  scope: string;
  revision: number;
  changes: Partial<BriefContentView>;
  removed: (keyof BriefWorkspaceView)[];
  nodes?: BriefSpecNode[];
};

// Workspace mutations clone the entire document. Store only changed sections so a title
// or flow edit doesn't duplicate unrelated multi-megabyte journey previews and images.
function snapshot(scope: string, revision: number, base: BriefContentView, content: BriefContentView) {
  const changes: Draft["changes"] = {};
  const removed: Draft["removed"] = [];
  let nodes: BriefSpecNode[] | undefined;
  if (content.title !== base.title) changes.title = content.title;
  if (content.description !== base.description) changes.description = content.description;
  if (JSON.stringify(content.graph) !== JSON.stringify(base.graph)) changes.graph = content.graph;
  if (JSON.stringify(content.sketches) !== JSON.stringify(base.sketches)) changes.sketches = content.sketches;
  const keys = new Set([...Object.keys(base.workspace ?? {}), ...Object.keys(content.workspace ?? {})]);
  for (const key of keys as Set<keyof BriefWorkspaceView>) {
    // A single note in a large portfolio must not duplicate every other screen.
    const oldNodes = base.workspace?.spec_nodes;
    const newNodes = content.workspace?.spec_nodes;
    if (key === "spec_nodes" && oldNodes && newNodes && oldNodes.length === newNodes.length &&
        newNodes.every((n,i) => n.id === oldNodes[i]?.id)) {
      nodes = newNodes.filter((n,i) => JSON.stringify(n) !== JSON.stringify(oldNodes[i]));
      continue;
    }
    const before = base.workspace?.[key];
    const after = content.workspace?.[key];
    if (before === after || JSON.stringify(before) === JSON.stringify(after)) continue;
    if (after === undefined) removed.push(key);
    else changes.workspace = { ...changes.workspace, [key]: after };
  }
  return JSON.stringify({ scope, revision, changes, removed, nodes } satisfies Draft);
}

function read(scope: string | null): { draft: Draft; raw: string } | false | null {
  if (!scope) return null;
  try {
    const raw = localStorage.getItem(scope);
    if (!raw) return null;
    if (raw.length > MAX_CHARS) return false;
    const draft: Draft = JSON.parse(raw);
    const { changes, revision, removed } = draft;
    if (draft.scope !== scope || !Number.isSafeInteger(revision) || revision < 1 ||
        !changes || typeof changes !== "object" || Array.isArray(changes) ||
        !Array.isArray(removed) || !removed.every(key => typeof key === "string") ||
        (draft.nodes !== undefined && (!Array.isArray(draft.nodes) ||
          draft.nodes.some(n => typeof n?.id !== "string" || typeof n.title !== "string" || typeof n.kind !== "string"))) ||
        ("title" in changes && typeof changes.title !== "string") ||
        ("description" in changes && typeof changes.description !== "string") ||
        ("graph" in changes && (!Array.isArray(changes.graph?.nodes) || !Array.isArray(changes.graph?.edges))) ||
        ("sketches" in changes && !Array.isArray(changes.sketches)) ||
        ("workspace" in changes && (!changes.workspace || typeof changes.workspace !== "object"))) return false;
    return { draft, raw };
  } catch {
    return false;
  }
}

export function useBriefRecovery(scope: string | null, revision: number, base: BriefContentView,
  content: BriefContentView, dirty: boolean, locale: BriefLocale) {
  const text = labels[locale];
  const [initial] = React.useState(() => read(scope));
  const [draft, setDraft] = React.useState(initial ? initial.draft : null);
  const [failed, setFailed] = React.useState(initial === false);
  const stored = React.useRef(initial ? initial.raw : null);
  const pending = React.useRef<(() => void) | null>(null);

  const clear = React.useCallback(() => {
    pending.current = null;
    if (!scope) return;
    try {
      // Another window may have written a newer draft during the save.
      if (stored.current !== null && localStorage.getItem(scope) === stored.current) {
        localStorage.removeItem(scope);
      }
      stored.current = null;
      setDraft(null);
      setFailed(false);
    } catch {
      setFailed(true);
    }
  }, [scope]);

  React.useLayoutEffect(() => {
    if (!scope || !dirty || draft) return;
    pending.current = () => {
      pending.current = null;
      try {
        const raw = snapshot(scope, revision, base, content);
        if (raw.length > MAX_CHARS || localStorage.getItem(scope) !== stored.current) {
          setFailed(true);
          return;
        }
        localStorage.setItem(scope, raw);
        stored.current = raw;
        setFailed(false);
      } catch {
        setFailed(true);
      }
    };
    const timer = window.setTimeout(() => pending.current?.(), 350);
    return () => window.clearTimeout(timer);
  }, [scope, dirty, draft, revision, base, content]);

  React.useLayoutEffect(() => {
    const flush = () => pending.current?.();
    window.addEventListener("pagehide", flush);
    window.addEventListener("beforeunload", flush);
    return () => {
      window.removeEventListener("pagehide", flush);
      window.removeEventListener("beforeunload", flush);
      flush();
    };
  }, []);

  function prompt(onRecover: (next: BriefContentView) => void, onBack: () => void, back: string) {
    if (!draft) return null;
    const stale = draft.revision !== revision;
    const recover = () => {
      if (stale) return;
      const { title, description, graph, sketches, workspace } = draft.changes;
      const next = { ...content, title: title ?? content.title, description: description ?? content.description,
        graph: graph ?? content.graph, sketches: sketches ?? content.sketches };
      if (workspace || draft.removed.length || draft.nodes?.length) {
        const merged = { ...content.workspace, ...workspace };
        if (draft.nodes?.length && merged.spec_nodes) {
          const replacements = new Map(draft.nodes.map(node => [node.id, node]));
          merged.spec_nodes = merged.spec_nodes.map(node => replacements.get(node.id) ?? node);
        }
        for (const key of draft.removed) delete merged[key];
        next.workspace = merged;
      }
      setDraft(null);
      onRecover(next);
    };
    return (
      <section className="min-h-0 flex-1 space-y-3 overflow-auto p-4 text-sm text-primary">
        <h2 className="font-semibold">{content.title}</h2>
        <p role={stale ? "alert" : "status"}>{stale ? text.stale(draft.revision, revision) : text.found}</p>
        {stale && <textarea readOnly aria-label={text.changes} rows={10} className="w-full bg-window"
          value={JSON.stringify({ changes: draft.changes, removed: draft.removed, nodes: draft.nodes }, null, 2)} />}
        <div className="flex flex-wrap gap-2">
          {!stale && <Button onClick={recover}>{text.recover}</Button>}
          <Button variant="secondary" onClick={clear}>{text.discard}</Button>
          <Button variant="ghost" onClick={onBack}>{back}</Button>
        </div>
        {failed && <p role="alert">{text.unavailable}</p>}
      </section>
    );
  }
  const warning = failed ? <p role="alert" className="p-2 text-sm text-warning">{text.unavailable}</p> : null;
  return { clear, prompt, warning, reference: text.reference };
}

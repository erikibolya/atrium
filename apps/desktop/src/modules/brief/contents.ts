import { BriefApiError } from "./api";
import type { BriefApi, BriefDocumentView, BriefIndexEntry } from "./types";

export type DocumentItem = BriefIndexEntry & { legacy?: BriefDocumentView };

export function legacyItem(brief: BriefDocumentView): DocumentItem {
  const { id, title, revision, status, updated_at, workspace } = brief;
  const nodes = workspace?.spec_nodes ?? [];
  return {
    id, title, revision, status, updated_at, app_scope: workspace?.app_scope,
    is_primary: !!brief.is_primary, is_reference: !!brief.is_reference, legacy: brief,
    has_journeys: !brief.archived_at && nodes.some(n => n.kind === "portfolio") && nodes.some(n => n.kind === "journey"),
  };
}

export function startDocument(items: DocumentItem[], next?: string) {
  const explicit = items.find(item => item.is_primary);
  if (explicit) return explicit;
  const maps = items.filter(item => item.has_journeys && !item.is_reference);
  return !next && maps.length === 1 ? maps[0] : undefined;
}

export async function fetchContents(api: BriefApi, project: string, cursor?: string, legacy = false) {
  if (api.listBriefIndex && !legacy) {
    let first = !cursor;
    try {
      const entries = new Map<string, DocumentItem>();
      let next = cursor;
      for (let i = 0; i < 10; i++) {
        const page = await api.listBriefIndex(project, next);
        first = false;
        for (const item of page.items) entries.set(item.id, item);
        next = page.next_cursor ?? undefined;
        if (!next) break;
      }
      return { items: [...entries.values()], next };
    } catch (error) {
      // Older servers interpret `/index` as a document ID. Never downgrade on a
      // permissions, network or later-page error.
      if (!first || !(error instanceof BriefApiError) || ![400,404,405,422].includes(error.status ?? 0)) throw error;
    }
  }
  const entries = new Map<string, DocumentItem>();
  let next = cursor;
  for (let i = 0; i < 3; i++) {
    const page = await api.listBriefs(project, {limit: 2, cursor: next});
    for (const brief of page.items) entries.set(brief.id, legacyItem(brief));
    next = page.next_cursor ?? undefined;
    if (!next) break;
  }
  return { items: [...entries.values()], next };
}

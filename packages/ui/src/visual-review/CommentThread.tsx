import { useId, type ReactNode } from "react";
import { Button } from "../components/button";

export interface ThreadComment {
  id: string;
  project_id: string;
  target_kind: string;
  target_id: string;
  parent_id?: string | null;
  author_display_name: string;
  created_at: string;
  edited_at?: string | null;
  deleted: boolean;
  body?: string | null;
}

export interface CommentThreadProps<T extends ThreadComment> {
  projectId: string;
  targetKind: string;
  targetId: string;
  comments: readonly T[];
  locale?: "en" | "cs";
  state?: "loading" | "error" | "ready";
  formatDate?: (timestamp: string) => string;
  onReply?: (comment: T, trigger: HTMLButtonElement) => void;
  replyDisabled?: boolean;
  renderEditor?: (comment: T) => ReactNode;
  renderActions?: (comment: T) => ReactNode;
}

const labels = {
  en: {
    loading: "Loading comments…", error: "Could not load comments.", empty: "No comments yet.",
    deleted: "Comment deleted", edited: "(edited)", reply: "Reply", parent: "Reply to",
    missing: "Parent comment unavailable", removed: "Reply to a deleted comment",
  },
  cs: {
    loading: "Načítání komentářů…", error: "Komentáře se nepodařilo načíst.", empty: "Zatím žádné komentáře.",
    deleted: "Komentář byl smazán", edited: "(upraveno)", reply: "Odpovědět", parent: "Odpověď na komentář:",
    missing: "Nadřazený komentář není k dispozici", removed: "Odpověď na smazaný komentář",
  },
};

/** Preserve server order and link directly to the parent even for deeply nested replies. */
export function CommentThread<T extends ThreadComment>({
  projectId, targetKind, targetId, comments, locale = "en", state = "ready", formatDate,
  onReply, replyDisabled, renderEditor, renderActions,
}: CommentThreadProps<T>) {
  const prefix = useId();
  const t = labels[locale];
  if (state === "loading") return <p lang={locale} role="status" className="text-xs text-secondary">{t.loading}</p>;
  if (state === "error") return <p lang={locale} role="alert" className="text-xs text-danger">{t.error}</p>;
  const rows = comments.filter(row => row.project_id === projectId && row.target_kind === targetKind &&
    row.target_id === targetId && row.id.trim());
  if (!rows.length) return <p lang={locale} className="text-xs text-muted">{t.empty}</p>;
  const byId = new Map(rows.map(row => [row.id, row]));
  const date = formatDate ?? ((timestamp: string) => new Date(timestamp).toLocaleString(locale));
  return (
    <ul lang={locale} className="grid min-w-0 grid-cols-1 gap-2" role="list" data-comment-list="">
      {rows.map(row => {
        const parent = row.parent_id && row.parent_id !== row.id ? byId.get(row.parent_id) : undefined;
        const live = row.deleted === false;
        const editor = live ? renderEditor?.(row) : null;
        const actions = live && !editor ? renderActions?.(row) : null;
        const id = `${prefix}-${row.id}`;
        return (
          <li key={row.id} id={id} tabIndex={-1} data-comment-id={row.id} data-comment-deleted={!live}
            className={`min-w-0 rounded-sm border border-subtle bg-panel-raised p-2 text-xs [overflow-wrap:anywhere] focus-visible:ring-2 focus-visible:ring-focus-ring ${row.parent_id ? "ms-4" : ""}`}>
            {row.parent_id && (
              !parent || parent.deleted !== false
                ? <p className="text-muted">{parent ? t.removed : t.missing}</p>
                : <Button size="xs" variant="link" className="h-auto max-w-full whitespace-normal text-start"
                    aria-controls={`${prefix}-${parent.id}`}
                    onClick={() => document.getElementById(`${prefix}-${parent.id}`)?.focus()}>
                    {t.parent} {parent.author_display_name}
                  </Button>
            )}
            <div className="flex flex-wrap items-center gap-1.5" id={`${id}-meta`}>
              <span className="font-medium text-primary">{row.author_display_name}</span>
              <time className="text-muted" dateTime={row.created_at}>{date(row.created_at)}</time>
              {live && row.edited_at && <span className="text-muted">{t.edited}</span>}
            </div>
            {!live ? <p className="mt-1 italic text-muted">{t.deleted}</p> : editor ?? (
              <p className="mt-1 whitespace-pre-wrap break-words text-primary">{boundedText(row.body ?? "")}</p>
            )}
            {live && !editor && (onReply || actions) && (
              <div className="mt-1.5 flex flex-wrap gap-1">
                {onReply && <Button variant="ghost" size="xs" disabled={replyDisabled}
                  aria-describedby={`${id}-meta`} onClick={event => onReply(row, event.currentTarget)}>
                  {t.reply}
                </Button>}
                {actions}
              </div>
            )}
          </li>
        );
      })}
    </ul>
  );
}

function boundedText(value: string) {
  const chars = Array.from(value);
  return chars.length <= 4000 ? value : `${chars.slice(0, 4000).join("")}…`;
}

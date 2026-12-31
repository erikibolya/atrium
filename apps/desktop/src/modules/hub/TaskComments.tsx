import * as React from "react";
import { Loader2, MessageSquare, Pencil, Send, Trash2 } from "lucide-react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, CommentThread, ConfirmDialog, Textarea } from "@atrium/ui";

import { queryKeys } from "../../lib/events/reconcile";
import type { HubMessageKey } from "./catalog";
import { blocksResubmission, isActionDenied, isRevokedError, localizedError, requireResponseMatch } from "./errors";
import { useHubI18n } from "./i18n";
import { checkComment } from "./taskData";
import type { CommentView, HubApi } from "./types";

const MAX_COMMENT_CHARS = 4000;

export interface TaskCommentsProps {
  api: HubApi;
  projectId: string;
  taskId: string;
  canComment: boolean;
  canModerate: boolean;
  currentAccountId?: string;
}

interface CommentNotice {
  key: HubMessageKey;
}

const replyLabels = {
  en: {
    to: "Reply to", draft: "Reply draft", post: "Post reply", discard: "Discard reply",
    unavailable: "The parent comment changed or is unavailable. Copy your reply before discarding it.",
  },
  cs: {
    to: "Odpověď na komentář:", draft: "Rozepsaná odpověď", post: "Odeslat odpověď", discard: "Zahodit odpověď",
    unavailable: "Nadřazený komentář se změnil nebo není dostupný. Před zahozením si odpověď zkopírujte.",
  },
};

interface ReplyDraft {
  id: string;
  revision: number;
  text: string;
}

/** Task comment thread backed by `GET/POST /api/v1/tasks/{id}/comments` and PATCH/DELETE. */
export function TaskComments(props: TaskCommentsProps) {
  const scope = JSON.stringify([props.projectId, props.taskId, props.currentAccountId]);
  return <TaskThread key={scope} {...props} />;
}

function TaskThread({
  api,
  projectId,
  taskId,
  canComment,
  canModerate,
  currentAccountId,
}: TaskCommentsProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const labels = replyLabels[i18n.locale];
  const queryClient = useQueryClient();
  const queryKey = queryKeys.taskComments(taskId);
  const commentsQuery = useQuery({
    queryKey,
    meta: { projectId },
    queryFn: async ({ signal }) => {
      const rows = await api.listTaskComments(taskId);
      signal.throwIfAborted();
      requireResponseMatch(new Set(rows.map(row => row.id)).size === rows.length);
      return rows.map(row => checkComment(row, projectId, taskId));
    },
    refetchOnMount: "always",
    retry: false,
  });
  // The shared query key only contains the task ID. Wait for this scope's read.
  const ready = commentsQuery.isSuccess && commentsQuery.isFetchedAfterMount;
  const comments = ready ? commentsQuery.data : [];
  const thread = queryClient.getQueryCache().find({ queryKey, exact: true });
  const [draft, setDraft] = React.useState("");
  const [reply, setReply] = React.useState<ReplyDraft | null>(null);
  const composer = React.useRef<HTMLTextAreaElement>(null);
  const replyTrigger = React.useRef<HTMLButtonElement | null>(null);
  const composerId = React.useId();
  const sending = React.useRef(false);
  const [posting, setPosting] = React.useState(false);
  const [validationError, setValidationError] = React.useState<string | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<CommentNotice | null>(null);
  const [editingId, setEditingId] = React.useState<string | null>(null);
  const [editDraft, setEditDraft] = React.useState("");
  const [savingEdit, setSavingEdit] = React.useState(false);
  const [deleteTarget, setDeleteTarget] = React.useState<CommentView | null>(null);
  const [deleting, setDeleting] = React.useState(false);
  const denied = blocksResubmission(actionError);
  const writable = canComment && ready && !denied;
  const editorOpen = comments.some(row => row.id === editingId && !row.deleted);
  const busy = posting || savingEdit || deleting;
  const findParent = (rows?: CommentView[]) => reply && rows?.find(row =>
    row.project_id === projectId && row.target_kind === "task" && row.target_id === taskId &&
    row.id === reply.id && row.revision === reply.revision && row.deleted === false);
  const parent = findParent(comments);
  const replyBlocked = !!reply && !parent;
  const mayReply = writable && !busy && !editorOpen && !reply && !deleteTarget;
  const canDelete = (comment: CommentView) => writable && !comment.deleted &&
    (canModerate || Boolean(currentAccountId && comment.author_account_id === currentAccountId));
  const deleteCurrent = deleteTarget && comments.some(row => row.id === deleteTarget.id &&
    row.revision === deleteTarget.revision && canDelete(row));

  const mounted = React.useRef(false);
  React.useLayoutEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  React.useLayoutEffect(() => {
    if (reply?.id) composer.current?.focus();
    else if (replyTrigger.current) {
      const trigger = replyTrigger.current;
      replyTrigger.current = null;
      if (trigger.isConnected && !trigger.disabled) trigger.focus();
      else composer.current?.focus();
    }
  }, [reply?.id]);

  React.useEffect(() => {
    if (!commentsQuery.isError) return;
    setDeleteTarget(null);
    if (isActionDenied(commentsQuery.error)) {
      setDraft("");
      setReply(null);
      setEditingId(null);
      setEditDraft("");
    }
  }, [commentsQuery.isError, commentsQuery.error]);

  const setCommentsCache = (updater: (previous: CommentView[]) => CommentView[]) => {
    // A reply from a removed thread must not create data or write to a
    // subsequent session's query, even for the same task.
    if (!mounted.current || !thread || thread.state.status !== "success" ||
        queryClient.getQueryCache().find({ queryKey, exact: true }) !== thread) return;
    queryClient.setQueryData<CommentView[]>(queryKey, previous => previous && updater(previous));
    void queryClient.invalidateQueries({ queryKey });
  };

  const validateBody = (raw: string): string | null => {
    const trimmed = raw.trim();
    if (trimmed.length === 0) return t("comments.required");
    if (Array.from(trimmed).length > MAX_COMMENT_CHARS) return t("comments.tooLong");
    return null;
  };

  const submitComment = async () => {
    if (!writable || busy || sending.current || replyBlocked) return;
    // Query notifications may be batched. Check the latest cache before sending.
    if (reply && (thread?.state.status !== "success" ||
        queryClient.getQueryCache().find({ queryKey, exact: true }) !== thread ||
        !findParent(queryClient.getQueryData<CommentView[]>(queryKey)))) return;
    setActionError(null);
    setNotice(null);
    const text = reply?.text ?? draft;
    const invalid = validateBody(text);
    if (invalid) {
      setValidationError(invalid);
      return;
    }
    const body = text.trim();
    setValidationError(null);
    sending.current = true;
    setPosting(true);
    try {
      const created = checkComment(await api.createTaskComment(taskId, {
        body, ...(reply && { parent_id: reply.id }),
      }), projectId, taskId);
      requireResponseMatch(created.deleted === false && (created.parent_id ?? undefined) === reply?.id &&
        !comments.some(row => row.id === created.id) &&
        (!currentAccountId || created.author_account_id === currentAccountId));
      // Realtime refresh may have delivered the new row (or its tombstone)
      // before the POST completed. A create receipt never supersedes it.
      setCommentsCache(previous => previous.some(row => row.id === created.id)
        ? previous : [created, ...previous]);
      if (reply) setReply(null);
      else setDraft("");
      setNotice({ key: "comments.createdDone" });
    } catch (caught) {
      setActionError(caught);
    } finally {
      sending.current = false;
      setPosting(false);
    }
  };

  const startEdit = (comment: CommentView) => {
    if (!writable || busy || editorOpen || reply) return;
    setEditingId(comment.id);
    setEditDraft(comment.body ?? "");
    setValidationError(null);
    setActionError(null);
    setNotice(null);
  };

  const cancelEdit = () => {
    setEditingId(null);
    setEditDraft("");
    setValidationError(null);
  };

  const saveEdit = async (comment: CommentView) => {
    if (!writable || busy || !currentAccountId || comment.id !== editingId ||
        comment.deleted || comment.author_account_id !== currentAccountId) return;
    setActionError(null);
    setNotice(null);
    const invalid = validateBody(editDraft);
    if (invalid) {
      setValidationError(invalid);
      return;
    }
    const body = editDraft.trim();
    setValidationError(null);
    setSavingEdit(true);
    try {
      const updated = checkComment(await api.updateComment(comment.id, { body }), projectId, taskId, comment.id);
      requireResponseMatch(updated.deleted === false && updated.author_account_id === currentAccountId &&
        updated.parent_id === comment.parent_id);
      setCommentsCache((previous) =>
        previous.map(comment => comment.id === updated.id && !comment.deleted &&
          comment.revision < updated.revision ? updated : comment),
      );
      setEditingId(null);
      setEditDraft("");
      setNotice({ key: "comments.updatedDone" });
    } catch (caught) {
      setActionError(caught);
    } finally {
      setSavingEdit(false);
    }
  };

  const confirmDelete = async () => {
    if (!deleteTarget || !deleteCurrent || busy) return;
    const target = deleteTarget;
    setDeleting(true);
    setActionError(null);
    setNotice(null);
    try {
      const deleted = checkComment(await api.deleteComment(target.id), projectId, taskId, target.id);
      requireResponseMatch(deleted.deleted === true);
      setCommentsCache((previous) =>
        previous.map((comment) => (comment.id === deleted.id ? deleted : comment)),
      );
      setDeleteTarget(null);
      setNotice({ key: "comments.deletedDone" });
    } catch (caught) {
      setActionError(caught);
    } finally {
      setDeleting(false);
    }
  };

  return (
    <section
      data-hub-comments="true"
      data-update-pending={Boolean(draft || reply?.text || editingId || busy)}
      aria-label={t("task.section.comments")}
      className="rounded-md border border-subtle bg-panel p-3"
    >
      <h3 className="mb-2 flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wide text-secondary">
        <MessageSquare className="size-3.5" aria-hidden="true" />
        {t("task.section.comments")}
      </h3>

      {notice ? (
        <p
          role="status"
          data-comment-notice={notice.key}
          className="mb-2 rounded-sm border border-success-border bg-success-bg px-2 py-1 text-xs text-success"
        >
          {t(notice.key)}
        </p>
      ) : null}
      {actionError && !deleteTarget ? (
        <p
          role="alert"
          data-hub-state={isRevokedError(actionError) ? "revoked" : "error"}
          className="mb-2 rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
        >
          {localizedError(i18n, actionError)}
        </p>
      ) : null}

      {canComment ? (
        <div className="mb-3 grid gap-1.5">
          <label
            htmlFor={composerId}
            className="block text-xs font-medium text-secondary"
          >
            {parent ? `${labels.to} ${parent.author_display_name}` : reply ? labels.draft : t("comments.addLabel")}
          </label>
          {reply && (
            <p id={`${composerId}-parent`} role={parent ? undefined : "alert"}
              className={`text-xs [overflow-wrap:anywhere] ${parent ? "text-secondary" : "text-danger"}`}>
              {parent ? `${i18n.formatDate(parent.created_at)} · ${parent.id}` : labels.unavailable}
            </p>
          )}
          <Textarea
            ref={composer}
            id={composerId}
            aria-describedby={reply ? `${composerId}-parent` : undefined}
            rows={3}
            readOnly={posting}
            value={reply?.text ?? draft}
            onChange={(event) => {
              if (reply) setReply({ ...reply, text: event.target.value });
              else setDraft(event.target.value);
              if (validationError) setValidationError(null);
            }}
            placeholder={t("comments.placeholder")}
          />
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="text-xs leading-relaxed text-muted">{t("comments.plainText")}</p>
            {reply && (
              <Button disabled={busy} onClick={() => {
                setReply(null);
                setValidationError(null);
              }}>
                {labels.discard}
              </Button>
            )}
            <Button
              type="button"
              variant="primary"
              size="sm"
              onClick={() => void submitComment()}
              disabled={busy || !writable || replyBlocked}
              className="motion-reduce:transition-none"
            >
              {posting ? (
                <Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
              ) : (
                <Send className="size-3.5" aria-hidden="true" />
              )}
              {posting ? t("comments.posting") : reply ? labels.post : t("comments.post")}
            </Button>
          </div>
          {validationError ? (
            <p role="alert" className="text-xs text-danger">
              {validationError}
            </p>
          ) : null}
        </div>
      ) : (
        <p className="mb-3 text-xs leading-relaxed text-muted">{t("comments.readOnly")}</p>
      )}

      {commentsQuery.error ? (
        <div
          role="alert"
          data-hub-state={isRevokedError(commentsQuery.error) ? "revoked" : "error"}
          className="flex items-center justify-between gap-2 rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
        >
          <span>
            {t("comments.error")} {localizedError(i18n, commentsQuery.error)}
          </span>
          <Button
            type="button"
            variant="secondary"
            size="xs"
            onClick={() => void commentsQuery.refetch()}
          >
            {t("common.retry")}
          </Button>
        </div>
      ) : (
        <CommentThread
          projectId={projectId}
          targetKind="task"
          targetId={taskId}
          locale={i18n.locale}
          formatDate={i18n.formatDate}
          state={ready ? "ready" : "loading"}
          comments={comments}
          replyDisabled={!mayReply}
          onReply={canComment && currentAccountId ? (comment, trigger) => {
            if (!mayReply) return;
            replyTrigger.current = trigger;
            setReply({ id: comment.id, revision: comment.revision, text: "" });
            setValidationError(null);
            setActionError(null);
            setNotice(null);
          } : undefined}
          renderEditor={comment => {
            if (editingId !== comment.id || !canComment || !currentAccountId ||
                comment.author_account_id !== currentAccountId) return null;
            return (
              <div className="mt-1.5 grid gap-1.5">
                <Textarea
                  aria-label={t("comments.editLabel")}
                  rows={3}
                  readOnly={savingEdit}
                  value={editDraft}
                  onChange={(event) => {
                    setEditDraft(event.target.value);
                    if (validationError) setValidationError(null);
                  }}
                />
                {validationError && <p role="alert" className="text-xs text-danger">{validationError}</p>}
                <div className="flex flex-wrap gap-2">
                  <Button variant="primary" size="xs" onClick={() => void saveEdit(comment)}
                    disabled={busy || !writable}>
                    {savingEdit ? t("common.working") : t("common.save")}
                  </Button>
                  <Button variant="secondary" size="xs" onClick={cancelEdit} disabled={busy}>
                    {t("common.cancel")}
                  </Button>
                </div>
              </div>
            );
          }}
          renderActions={comment => {
            const own = !!currentAccountId && comment.author_account_id === currentAccountId;
            if (!canComment || (!own && !canModerate)) return null;
            return (
              <>
                {own && (
                  <Button variant="ghost" size="xs" onClick={() => startEdit(comment)}
                    disabled={busy || !writable || editorOpen || !!reply}
                    className="motion-reduce:transition-none">
                    <Pencil className="size-3" aria-hidden="true" />
                    {t("comments.edit")}
                  </Button>
                )}
                <Button variant="ghost" size="xs" onClick={() => {
                  setActionError(null);
                  setDeleteTarget(comment);
                }} disabled={busy || !canDelete(comment) || !!reply}
                  className="text-danger motion-reduce:transition-none">
                  <Trash2 className="size-3" aria-hidden="true" />
                  {t("comments.delete")}
                </Button>
              </>
            );
          }}
        />
      )}

      <ConfirmDialog
        open={deleteTarget !== null}
        onOpenChange={(next) => {
          if (!next && !deleting) setDeleteTarget(null);
        }}
        title={t("comments.deleteTitle")}
        description={deleteTarget ? (
          <>
            {deleteTarget.author_display_name}: {t("comments.deleteDesc")}
            {actionError || !deleteCurrent ? (
              <span role="alert" className="block text-danger">
                {actionError ? localizedError(i18n, actionError) : t("common.error.conflict")}
              </span>
            ) : null}
          </>
        ) : undefined}
        confirmDisabled={!deleteCurrent}
        confirmLabel={deleting ? t("common.working") : t("comments.deleteConfirm")}
        cancelLabel={t("common.cancel")}
        tone="destructive"
        loading={deleting}
        onConfirm={() => void confirmDelete()}
        onCancel={() => setDeleteTarget(null)}
      />
    </section>
  );
}

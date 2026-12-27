import * as React from "react";
import { Loader2, MessageSquare, Pencil, Send, Trash2 } from "lucide-react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, ConfirmDialog, Textarea, cn } from "@atrium/ui";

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

function boundedCommentText(value: string): string {
  const chars = Array.from(value);
  if (chars.length <= MAX_COMMENT_CHARS) return value;
  return `${chars.slice(0, MAX_COMMENT_CHARS).join("")}…`;
}

/** Task comment thread backed by `GET/POST /api/v1/tasks/{id}/comments` and PATCH/DELETE. */
export function TaskComments({
  api,
  projectId,
  taskId,
  canComment,
  canModerate,
  currentAccountId,
}: TaskCommentsProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const queryClient = useQueryClient();
  const queryKey = queryKeys.taskComments(taskId);
  const commentsQuery = useQuery({
    queryKey,
    meta: { projectId },
    queryFn: async () => {
      const rows = await api.listTaskComments(taskId);
      return rows.map(row => checkComment(row, projectId, taskId));
    },
    retry: false,
  });
  const comments = commentsQuery.isSuccess ? commentsQuery.data : [];
  const thread = queryClient.getQueryCache().find({ queryKey, exact: true });
  const [draft, setDraft] = React.useState("");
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
  const writable = canComment && commentsQuery.isSuccess && !denied;
  const busy = posting || savingEdit || deleting;
  const canDelete = (comment: CommentView) => writable && !comment.deleted &&
    (canModerate || Boolean(currentAccountId && comment.author_account_id === currentAccountId));
  const deleteCurrent = deleteTarget && comments.some(row => row.id === deleteTarget.id &&
    row.revision === deleteTarget.revision && canDelete(row));

  React.useEffect(() => {
    setDraft("");
    setEditingId(null);
    setEditDraft("");
    setValidationError(null);
    setActionError(null);
    setNotice(null);
    setDeleteTarget(null);
  }, [projectId, taskId, currentAccountId]);

  React.useEffect(() => {
    if (!commentsQuery.isError) return;
    setDeleteTarget(null);
    if (isActionDenied(commentsQuery.error)) {
      setDraft("");
      setEditingId(null);
      setEditDraft("");
    }
  }, [commentsQuery.isError, commentsQuery.error]);

  const setCommentsCache = (updater: (previous: CommentView[]) => CommentView[]) => {
    // A reply from a removed thread must not create data or write to a
    // subsequent session's query, even for the same task.
    if (!thread || thread.state.status !== "success" ||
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
    if (!writable || busy) return;
    setActionError(null);
    setNotice(null);
    const invalid = validateBody(draft);
    if (invalid) {
      setValidationError(invalid);
      return;
    }
    const body = draft.trim();
    setValidationError(null);
    setPosting(true);
    try {
      const created = checkComment(await api.createTaskComment(taskId, { body }), projectId, taskId);
      requireResponseMatch(!created.deleted && (!currentAccountId || created.author_account_id === currentAccountId));
      setCommentsCache((previous) => [
        created,
        ...previous.filter((comment) => comment.id !== created.id),
      ]);
      setDraft("");
      setNotice({ key: "comments.createdDone" });
    } catch (caught) {
      setActionError(caught);
    } finally {
      setPosting(false);
    }
  };

  const startEdit = (comment: CommentView) => {
    if (!writable || busy) return;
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

  const saveEdit = async (commentId: string) => {
    if (!writable || busy || !currentAccountId || !comments.some(row => row.id === commentId &&
        !row.deleted && row.author_account_id === currentAccountId)) return;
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
      const updated = checkComment(await api.updateComment(commentId, { body }), projectId, taskId, commentId);
      requireResponseMatch(!updated.deleted && updated.author_account_id === currentAccountId);
      setCommentsCache((previous) =>
        previous.map((comment) => (comment.id === updated.id ? updated : comment)),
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
      data-update-pending={Boolean(draft || editingId || busy)}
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
            htmlFor="hub-task-comment"
            className="block text-xs font-medium text-secondary"
          >
            {t("comments.addLabel")}
          </label>
          <Textarea
            id="hub-task-comment"
            rows={3}
            readOnly={posting}
            value={draft}
            onChange={(event) => {
              setDraft(event.target.value);
              if (validationError) setValidationError(null);
            }}
            placeholder={t("comments.placeholder")}
          />
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="text-xs leading-relaxed text-muted">{t("comments.plainText")}</p>
            <Button
              type="button"
              variant="primary"
              size="sm"
              onClick={() => void submitComment()}
              disabled={busy || !writable}
              className="motion-reduce:transition-none"
            >
              {posting ? (
                <Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
              ) : (
                <Send className="size-3.5" aria-hidden="true" />
              )}
              {posting ? t("comments.posting") : t("comments.post")}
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

      {commentsQuery.isPending ? (
        <p role="status" className="text-xs text-secondary">
          {t("comments.loading")}
        </p>
      ) : commentsQuery.error ? (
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
      ) : comments.length === 0 ? (
        <p className="text-xs text-muted">{t("comments.empty")}</p>
      ) : (
        <ul className="grid gap-2" role="list" data-comment-list="">
          {comments.map((comment) => {
            const isOwn =
              Boolean(currentAccountId) && comment.author_account_id === currentAccountId;
            const canEdit = canComment && isOwn && !comment.deleted;
            const showDelete = canComment && (isOwn || canModerate) && !comment.deleted;
            const isEditing = editingId === comment.id;
            return (
              <li
                key={comment.id}
                data-comment-id={comment.id}
                data-comment-deleted={comment.deleted ? "true" : "false"}
                className="rounded-sm border border-subtle bg-panel-raised p-2 text-xs"
              >
                <div className="flex flex-wrap items-center gap-1.5">
                  <span className="font-medium text-primary">
                    {comment.author_display_name}
                  </span>
                  <span className="text-muted">{i18n.formatDate(comment.created_at)}</span>
                  {comment.edited_at && !comment.deleted ? (
                    <span className="text-xs text-muted">{t("comments.edited")}</span>
                  ) : null}
                  {comment.deleted ? (
                    <span className="rounded-sm border border-default px-1 text-xs text-muted">
                      {t("comments.deleted")}
                    </span>
                  ) : null}
                </div>
                {comment.deleted ? (
                  <p className="mt-1 italic text-muted">{t("comments.deleted")}</p>
                ) : isEditing ? (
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
                    {validationError ? (
                      <p role="alert" className="text-xs text-danger">
                        {validationError}
                      </p>
                    ) : null}
                    <div className="flex flex-wrap gap-2">
                      <Button
                        type="button"
                        variant="primary"
                        size="xs"
                        onClick={() => void saveEdit(comment.id)}
                        disabled={busy || !writable || !canEdit}
                      >
                        {savingEdit ? t("common.working") : t("common.save")}
                      </Button>
                      <Button
                        type="button"
                        variant="secondary"
                        size="xs"
                        onClick={cancelEdit}
                        disabled={busy}
                      >
                        {t("common.cancel")}
                      </Button>
                    </div>
                  </div>
                ) : (
                  <p className="mt-1 whitespace-pre-wrap break-words text-primary">
                    {boundedCommentText(comment.body ?? "")}
                  </p>
                )}
                {(canEdit || showDelete) && !isEditing ? (
                  <div className="mt-1.5 flex flex-wrap gap-1">
                    {canEdit ? (
                      <Button
                        type="button"
                        variant="ghost"
                        size="xs"
                        onClick={() => startEdit(comment)}
                        disabled={busy || !writable}
                        className="motion-reduce:transition-none"
                      >
                        <Pencil className="size-3" aria-hidden="true" />
                        {t("comments.edit")}
                      </Button>
                    ) : null}
                    {showDelete ? (
                      <Button
                        type="button"
                        variant="ghost"
                        size="xs"
                        onClick={() => {
                          setActionError(null);
                          setDeleteTarget(comment);
                        }}
                        disabled={busy || !canDelete(comment)}
                        className={cn("text-danger motion-reduce:transition-none")}
                      >
                        <Trash2 className="size-3" aria-hidden="true" />
                        {t("comments.delete")}
                      </Button>
                    ) : null}
                  </div>
                ) : null}
              </li>
            );
          })}
        </ul>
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

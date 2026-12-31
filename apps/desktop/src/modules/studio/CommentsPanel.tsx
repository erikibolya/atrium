import * as React from "react";
import { History, MessageSquare, Send } from "lucide-react";
import { Badge, Button, Textarea, cn } from "@atrium/ui";
import { useCommentDrafts } from "./commentDrafts";
import { localizedError } from "./errors";
import { shortId } from "./helpers";
import { useStudioI18n } from "./i18n";
import type { StudioPermissions } from "./permissions";
import type {
  CreateDesignCommentRequest,
  DesignCommentView,
  DesignDecisionDetailView,
  DesignRoundView,
  DesignVariantDetailView,
  DesignStudyDetailView,
} from "./types";

export interface CommentsPanelProps {
  study: DesignStudyDetailView;
  selectedRound?: DesignRoundView;
  selectedVariant?: DesignVariantDetailView;
  comments: DesignCommentView[];
  decisions: DesignDecisionDetailView[];
  variants: DesignVariantDetailView[];
  rounds: DesignRoundView[];
  permissions: StudioPermissions;
  onCreateComment: (input: CreateDesignCommentRequest) => Promise<DesignCommentView>;
}

let optimisticCounter = 0;

export function CommentsPanel({
  study,
  selectedRound,
  selectedVariant,
  comments,
  decisions,
  variants,
  rounds,
  permissions,
  onCreateComment,
}: CommentsPanelProps) {
  const i18n = useStudioI18n();
  const { t } = i18n;
  const target = JSON.stringify([study.project_id, study.id, selectedRound?.id, selectedVariant?.id]);
  const { current, drafts, update } = useCommentDrafts(permissions, target);
  const draft = current?.text ?? "";
  const posting = Boolean(current?.pending);
  const pending = drafts.flatMap(entry =>
    entry.pending?.study_id === study.id ? [entry.pending] : [],
  );
  const [confirmedExtra, setConfirmedExtra] = React.useState<DesignCommentView[]>([]);

  const variantNames = React.useMemo(
    () => new Map(variants.map((variant) => [variant.id, variant.name])),
    [variants],
  );
  const roundNumbers = React.useMemo(
    () => new Map(rounds.map((round) => [round.id, round.round_number])),
    [rounds],
  );

  const propIds = React.useMemo(() => new Set(comments.map((comment) => comment.id)), [comments]);
  const extra = confirmedExtra.filter(comment => comment.study_id === study.id && !propIds.has(comment.id));
  const merged = [...pending, ...extra, ...comments];

  const timeline = React.useMemo(() => {
    const items = [
      ...comments.map((comment) => ({
        id: comment.id,
        kind: "comment" as const,
        at: comment.created_at,
        author: comment.author_account_id,
        text: comment.body,
        decision: undefined as DesignDecisionDetailView | undefined,
      })),
      ...decisions.map((decision) => ({
        id: decision.id,
        kind: "decision" as const,
        at: decision.created_at,
        author: decision.decided_by,
        text: decision.feedback ?? "",
        decision,
      })),
    ];
    return items.sort(
      (a, b) => new Date(b.at).getTime() - new Date(a.at).getTime() || b.id.localeCompare(a.id),
    );
  }, [comments, decisions]);

  const submit = async (retryText?: string) => {
    if (posting || !permissions.canComment) return;
    const submitted = retryText ?? draft;
    const body = submitted.trim();
    if (!body || body.length > 4000) {
      update(previous => ({
        ...previous,
        validation: !body ? "studio.comments.required" : "studio.comments.tooLong",
      }));
      return;
    }
    const input: CreateDesignCommentRequest = {
      body,
      ...(selectedRound ? { round_id: selectedRound.id } : {}),
      ...(selectedVariant ? { variant_id: selectedVariant.id } : {}),
    };
    const optimisticId = `pending-${(optimisticCounter += 1)}`;
    const optimistic: DesignCommentView = {
      id: optimisticId,
      study_id: study.id,
      ...input,
      author_account_id: "pending",
      resolved: false,
      created_at: new Date().toISOString(),
      updated_at: new Date().toISOString(),
    };
    update(() => ({ text: retryText === undefined ? "" : draft, pending: optimistic }));
    try {
      const created = await onCreateComment(input);
      update(previous => ({ text: previous.text }));
      setConfirmedExtra((items) => [created, ...items.filter((item) => item.id !== created.id)]);
    } catch (caught) {
      update(previous => ({
        text: previous.text || submitted,
        failure: previous.text ? { error: caught, text: submitted } : { error: caught },
      }));
    }
  };

  return (
    <div data-comments-panel="true" data-update-pending={drafts.some(entry => entry.text || entry.pending)} className="grid gap-3">
      <section className="grid gap-1.5">
        <h3 className="inline-flex items-center gap-1 text-sm font-semibold text-primary">
          <MessageSquare className="size-3.5" aria-hidden="true" />
          {t("studio.comments.heading")}
          <span className="font-normal normal-case text-muted">
            ({t("studio.comments.count", { count: merged.length })})
          </span>
        </h3>
        <p className="text-xs text-muted">{t("studio.comments.attachHint")}</p>
        <div id="studio-comment-target" aria-live="polite" className="flex flex-wrap gap-1">
          {selectedRound ? (
            <Badge variant="outline">
              {t("studio.comments.onRound", { number: selectedRound.round_number })}
            </Badge>
          ) : null}
          {selectedVariant ? (
            <Badge variant="outline">
              {t("studio.comments.onVariant", { name: selectedVariant.name })}
            </Badge>
          ) : null}
        </div>
        {permissions.canComment ? (
          <div className="grid gap-1">
            <label htmlFor="studio-comment-input" className="sr-only">
              {t("studio.comments.placeholder")}
            </label>
            <Textarea
              id="studio-comment-input"
              rows={3}
              value={draft}
              placeholder={t("studio.comments.placeholder")}
              aria-label={t("studio.comments.placeholder")}
              aria-describedby="studio-comment-target"
              onChange={(event) => {
                const text = event.target.value;
                update(previous => ({
                  text,
                  pending: previous.pending,
                  failure: previous.failure?.text ? previous.failure : undefined,
                }));
              }}
              onKeyDown={(event) => {
                if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
                  event.preventDefault();
                  void submit();
                }
              }}
              maxLength={4000}
            />
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs text-muted">
                {draft.length}/4000
              </span>
              <Button
                variant="primary"
                size="xs"
                onClick={() => void submit()}
                disabled={posting || !draft.trim()}
                data-comment-submit="true"
                className="motion-reduce:transition-none"
              >
                <Send className="size-3" aria-hidden="true" />
                {posting ? t("studio.comments.posting") : t("studio.comments.add")}
              </Button>
            </div>
            {current?.validation ? (
              <p role="alert" className="text-sm text-danger">
                {t(current.validation)}
              </p>
            ) : null}
            {current?.failure ? (
              <div role="alert" className="text-sm text-danger">
                {t("studio.comments.error")} {localizedError(i18n, current.failure.error)}
                {current.failure.text ? (
                  <>
                    <p className="whitespace-pre-wrap break-words">{current.failure.text}</p>
                    <Button size="xs" variant="secondary" onClick={() => void submit(current.failure?.text)}>
                      {t("common.retry")}
                    </Button>
                  </>
                ) : null}
              </div>
            ) : null}
          </div>
        ) : (
          <p
            data-comments-gated="true"
            className="rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-xs text-secondary"
          >
            {t("studio.comments.noAccess")}
          </p>
        )}
      </section>

      <section className="grid gap-1.5" aria-label={t("studio.comments.heading")}>
        {merged.length === 0 ? (
          <p className="text-xs text-muted">{t("studio.comments.empty")}</p>
        ) : (
          <ul className="grid gap-1.5">
            {merged.map((comment) => {
              const isPending = comment.id.startsWith("pending-");
              return (
                <li
                  key={comment.id}
                  data-comment-id={comment.id}
                  data-comment-pending={isPending ? "true" : "false"}
                  className={cn(
                    "grid gap-1 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5",
                    isPending ? "opacity-80" : "",
                  )}
                >
                  <div className="flex flex-wrap items-center gap-1.5 text-xs text-muted">
                    <span className="font-medium text-secondary">
                      {isPending
                        ? t("studio.comments.pending")
                        : t("studio.comments.author", {
                            id: shortId(comment.author_account_id, 8),
                          })}
                    </span>
                    <span>{i18n.formatDate(comment.created_at)}</span>
                    {comment.round_id && roundNumbers.get(comment.round_id) !== undefined ? (
                      <Badge variant="outline" className="px-1 py-0 text-[9px]">
                        {t("studio.comments.onRound", {
                          number: roundNumbers.get(comment.round_id) ?? 0,
                        })}
                      </Badge>
                    ) : null}
                    {comment.variant_id && variantNames.get(comment.variant_id) !== undefined ? (
                      <Badge variant="outline" className="px-1 py-0 text-[9px]">
                        {t("studio.comments.onVariant", {
                          name: variantNames.get(comment.variant_id) ?? "",
                        })}
                      </Badge>
                    ) : null}
                    {comment.resolved ? (
                      <Badge variant="success" className="px-1 py-0 text-[9px]">
                        {t("studio.comments.resolved")}
                      </Badge>
                    ) : null}
                  </div>
                  <p className="whitespace-pre-wrap break-words text-xs leading-relaxed text-primary">
                    {comment.body}
                  </p>
                </li>
              );
            })}
          </ul>
        )}
      </section>

      <section className="grid gap-1.5" data-history-timeline="true">
        <h3 className="inline-flex items-center gap-1 text-sm font-semibold text-primary">
          <History className="size-3.5" aria-hidden="true" />
          {t("studio.comments.timeline")}
        </h3>
        {timeline.length === 0 ? (
          <p className="text-xs text-muted">{t("studio.comments.timelineEmpty")}</p>
        ) : (
          <ol className="grid gap-1 border-l border-subtle pl-2">
            {timeline.map((item) => (
              <li
                key={`${item.kind}-${item.id}`}
                data-timeline-item={item.kind}
                data-timeline-id={item.id}
                className="grid gap-0.5 text-xs"
              >
                <span className="flex flex-wrap items-center gap-1.5 text-muted">
                  <Badge
                    variant={item.kind === "decision" ? "brand" : "neutral"}
                    className="px-1 py-0 text-[9px]"
                  >
                    {item.kind === "decision" && item.decision
                      ? t(`studio.decision.${item.decision.decision}` as const)
                      : t("studio.comments.heading")}
                  </Badge>
                  <span className="text-secondary">{shortId(item.author, 8)}</span>
                  <span>{i18n.formatDate(item.at)}</span>
                  {item.decision ? (
                    <span>
                      {item.decision.decided_via === "pat"
                        ? t("studio.via.pat")
                        : t("studio.via.session")}
                    </span>
                  ) : null}
                </span>
                {item.text ? (
                  <span className="whitespace-pre-wrap break-words text-xs text-secondary">
                    {item.text}
                  </span>
                ) : null}
              </li>
            ))}
          </ol>
        )}
      </section>
    </div>
  );
}

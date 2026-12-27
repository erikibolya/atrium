import * as React from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ExternalLink,
  Gavel,
  Send,
  ShieldAlert,
  ThumbsDown,
  ThumbsUp,
} from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Textarea,
} from "@atrium/ui";
import { hubTaskDeepLink } from "../../lib/deep-links";
import { localizedError } from "./errors";
import { decideDeniedMessage, shortId, variantStateBadge } from "./helpers";
import { useStudioI18n } from "./i18n";
import type { StudioPermissions } from "./permissions";
import type {
  CreateDesignDecisionRequest,
  CreateDesignHandoffRequest,
  CreateDesignHandoffResponse,
  DesignDecisionDetailView,
  DesignDecisionResponse,
  DesignStudyDetailView,
  DesignVariantDetailView,
} from "./types";

interface DecisionDialog {
  type: "approve_variant" | "reject_variant" | "request_revision";
  studyId: string;
  projectId: string;
  studyRevision: number;
  variant: DesignVariantDetailView;
}

export interface DecisionPanelProps {
  study: DesignStudyDetailView;
  variants: DesignVariantDetailView[];
  decisions: DesignDecisionDetailView[];
  selectedVariant?: DesignVariantDetailView;
  handoff: CreateDesignHandoffResponse | null;
  permissions: StudioPermissions;
  renderActive: boolean;
  onDecide: (input: {
    kind: CreateDesignDecisionRequest["decision"];
    revision: number;
    variantId: string;
    variantRevision?: number;
    feedback?: string;
  }) => Promise<DesignDecisionResponse>;
  onCreateHandoff: (
    input: CreateDesignHandoffRequest,
    expectedRevision?: number,
  ) => Promise<CreateDesignHandoffResponse>;
  /** Loads the handoff auto-created by a human variant approval (server authoritative). */
  onLoadHandoff?: () => Promise<CreateDesignHandoffResponse | null>;
  onOpenTask?: (taskId: string, projectId?: string) => void;
  onReload?: () => void;
}

export function DecisionPanel({
  study,
  variants,
  decisions,
  selectedVariant,
  handoff,
  permissions,
  renderActive,
  onDecide,
  onCreateHandoff,
  onLoadHandoff,
  onOpenTask,
  onReload,
}: DecisionPanelProps) {
  const i18n = useStudioI18n();
  const { t } = i18n;
  const [dialog, setDialog] = React.useState<DecisionDialog | null>(null);
  const [feedback, setFeedback] = React.useState("");
  const [busy, setBusy] = React.useState(false);
  const [dialogError, setDialogError] = React.useState<unknown>(null);
  const [validationError, setValidationError] = React.useState<string | null>(null);
  const [handoffBusy, setHandoffBusy] = React.useState(false);
  const [handoffError, setHandoffError] = React.useState<unknown>(null);
  const [approvedNotice, setApprovedNotice] = React.useState(false);

  const variantNames = React.useMemo(
    () => new Map(variants.map((variant) => [variant.id, variant.name])),
    [variants],
  );

  const approvedVariant = variants.find((variant) =>
    variant.id === study.selected_variant_id && variant.state === "approved" &&
    variant.round_id === study.active_round_id && variant.study_id === study.id);

  const humanOnlyBlocked =
    !permissions.humanPrincipal ||
    permissions.decideDeniedReason === "agent_token" ||
    !permissions.designRead;
  const decideDisabled = !permissions.canDecideDesign || renderActive;
  const canDecideVariant = selectedVariant && selectedVariant.study_id === study.id &&
    selectedVariant.round_id === study.active_round_id &&
    selectedVariant.state === "ready" && study.state === "variants_ready";
  const changed = dialog && (
    !canDecideVariant || dialog.projectId !== study.project_id || dialog.studyId !== study.id ||
    dialog.studyRevision !== study.revision || dialog.variant.id !== selectedVariant.id ||
    dialog.variant.round_id !== selectedVariant.round_id ||
    dialog.variant.revision !== selectedVariant.revision ||
    dialog.variant.preview_artifact_id !== selectedVariant.preview_artifact_id ||
    dialog.variant.screenshot_artifact_id !== selectedVariant.screenshot_artifact_id
  );

  const openDialog = (type: DecisionDialog["type"]) => {
    if (humanOnlyBlocked || decideDisabled || !canDecideVariant) return;
    setFeedback("");
    setValidationError(null);
    setDialogError(null);
    setDialog({ type, studyId: study.id, projectId: study.project_id, studyRevision: study.revision, variant: selectedVariant });
  };

  const closeDialog = () => {
    if (busy) return;
    setDialog(null);
    setDialogError(null);
    setValidationError(null);
  };

  const validateFeedback = (required: boolean): { ok: boolean; value?: string } => {
    const text = feedback.trim();
    if (required && !text) {
      setValidationError(t("studio.decision.feedbackRequired"));
      return { ok: false };
    }
    if (feedback.length > 8000) {
      setValidationError(t("studio.decision.feedbackTooLong"));
      return { ok: false };
    }
    return { ok: true, ...(text ? { value: text } : {}) };
  };

  const confirmDecision = async () => {
    if (!dialog || busy) return;
    if (humanOnlyBlocked || decideDisabled || changed) return;
    const required = dialog.type !== "approve_variant";
    setValidationError(null);
    setDialogError(null);
    const validation = validateFeedback(required);
    if (!validation.ok) return;
    const cleanFeedback = validation.value;
    setBusy(true);
    try {
      const response = await onDecide({
        kind: dialog.type,
        revision: dialog.studyRevision,
        variantId: dialog.variant.id,
        variantRevision: dialog.variant.revision,
        ...(cleanFeedback ? { feedback: cleanFeedback } : {}),
      });
      if (dialog.type === "approve_variant" && permissions.canReadHandoff) {
        // The server creates the linked task in the approval transaction. Its
        // queue status also depends on evidence and project membership rules.
        try {
          setHandoffError(null);
          const loaded = await onLoadHandoff?.();
          if (!loaded) {
            await onCreateHandoff(
              { variant_id: dialog.variant.id, decision_id: response.decision.id },
              response.study.revision,
            );
          }
          setApprovedNotice(false);
        } catch (handoffFailure) {
          setHandoffError(handoffFailure);
          setApprovedNotice(true);
        }
      } else {
        setApprovedNotice(false);
      }
      setDialog(null);
    } catch (error) {
      setDialogError(error);
    } finally {
      setBusy(false);
    }
  };

  const createStandaloneHandoff = async () => {
    if (!permissions.canReadHandoff || !approvedVariant || handoffBusy || humanOnlyBlocked || decideDisabled) {
      return;
    }
    setHandoffBusy(true);
    setHandoffError(null);
    try {
      await onCreateHandoff({ variant_id: approvedVariant.id }, study.revision);
      setApprovedNotice(false);
    } catch (error) {
      setHandoffError(error);
    } finally {
      setHandoffBusy(false);
    }
  };

  const dialogTitle = dialog
    ? dialog.type === "approve_variant"
      ? t("studio.decision.approveTitle", {
          name: dialog.variant.name,
        })
      : dialog.type === "reject_variant"
        ? t("studio.decision.rejectTitle", {
            name: dialog.variant.name,
          })
        : t("studio.decision.revisionVariantTitle", {
            name: dialog.variant.name,
          })
    : "";

  const consequences = dialog
    ? dialog.type === "approve_variant"
      ? [
          t("studio.decision.approveConsequence1"),
          t("studio.decision.approveConsequence2"),
          t("studio.decision.approveConsequence3"),
          t("studio.decision.approveConsequence4"),
        ]
      : dialog.type === "reject_variant"
        ? [
            t("studio.decision.rejectConsequence1"),
            t("studio.decision.rejectConsequence2"),
            t("studio.decision.rejectConsequence3"),
          ]
        : [
            t("studio.decision.revisionConsequence1"),
            t("studio.decision.revisionConsequence2"),
            t("studio.decision.revisionConsequence3"),
          ]
    : [];

  const taskStatusKey = (status: string): string => {
    const known = [
      "backlog",
      "ready",
      "running",
      "review",
      "done",
      "blocked",
      "cancelled",
    ] as const;
    const normalized = known.find((candidate) => candidate === status) ?? "backlog";
    return t(`studio.task.status.${normalized}` as const);
  };
  const handoffDeepLink = handoff
    ? hubTaskDeepLink({
        projectId: handoff.implementation_task.project_id,
        taskId: handoff.implementation_task.id,
      })
    : undefined;

  const sortedDecisions = React.useMemo(
    () =>
      [...decisions].sort(
        (a, b) =>
          new Date(b.created_at).getTime() - new Date(a.created_at).getTime() ||
          b.id.localeCompare(a.id),
      ),
    [decisions],
  );

  if (humanOnlyBlocked) {
    return (
      <div data-decision-panel="true" className="grid gap-2">
        <h3 className="inline-flex items-center gap-1 text-sm font-semibold text-primary">
          <Gavel className="size-3.5" aria-hidden="true" />
          {t("studio.decision.heading")}
        </h3>
        <div
          role="alert"
          data-decision-human-only="true"
          className="flex items-start gap-2 rounded-sm border border-warning-border bg-warning-bg px-2 py-2 text-sm text-warning"
        >
          <ShieldAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
          <span>{t("studio.decision.humanOnly")}</span>
        </div>
        <p className="text-xs text-muted">{t("studio.decision.noMerge")}</p>
      </div>
    );
  }

  return (
    <div data-decision-panel="true" className="grid gap-3">
      <section className="grid gap-1.5">
        <div className="flex items-center justify-between gap-1">
          <h3 className="inline-flex items-center gap-1 text-sm font-semibold text-primary">
            <Gavel className="size-3.5" aria-hidden="true" />
            {t("studio.decision.heading")}
          </h3>
          <Badge variant="brand" data-human-only-badge="true">
            {t("studio.decision.humanOnlyShort")}
          </Badge>
        </div>
        <p className="text-xs text-muted">{t("studio.decision.noMerge")}</p>
        <p data-human-approval-required="true" className="text-xs text-muted">
          {t("studio.variants.humanApproval")}
        </p>
        {decideDisabled ? (
          <p
            role="alert"
            data-decision-gated="true"
            className="rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-xs text-secondary"
          >
            {permissions.canDecideDesign ? t("studio.decision.renderActive")
              : decideDeniedMessage(i18n, permissions.decideDeniedReason)}
          </p>
        ) : null}
      </section>

      <section className="grid gap-1.5" aria-label={t("studio.decision.variantSection")}>
        <h4 className="text-xs font-semibold text-secondary">
          {t("studio.decision.variantSection")}
        </h4>
        {!selectedVariant ? (
          <p className="text-xs text-muted">{t("studio.decision.noVariant")}</p>
        ) : (
          <div className="grid gap-1.5 rounded-sm border border-subtle bg-panel-raised p-2">
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-xs font-medium text-primary">{selectedVariant.name}</span>
              <Badge variant={variantStateBadge(selectedVariant.state)}>
                {t(`studio.variant.state.${selectedVariant.state}` as const)}
              </Badge>
              {selectedVariant.state === "approved" ? (
                <span className="text-sm text-success">{t("studio.decision.approvedBadge")}</span>
              ) : null}
            </div>
            {study.selected_variant_id ? (
              <p className="text-xs text-secondary">
                {t("studio.decision.selected", {
                  name: variantNames.get(study.selected_variant_id) ?? shortId(study.selected_variant_id),
                })}
              </p>
            ) : null}
            {canDecideVariant ? (
              <div className="flex flex-wrap items-center gap-1.5">
                <Button
                  variant="primary"
                  size="xs"
                  disabled={decideDisabled}
                  onClick={() => openDialog("approve_variant")}
                  data-decision-approve="true"
                  className="motion-reduce:transition-none"
                >
                  <ThumbsUp className="size-3" aria-hidden="true" />
                  {t("studio.decision.approve")}
                </Button>
                <Button
                  variant="secondary"
                  size="xs"
                  disabled={decideDisabled}
                  onClick={() => openDialog("reject_variant")}
                  data-decision-reject="true"
                  className="motion-reduce:transition-none"
                >
                  <ThumbsDown className="size-3" aria-hidden="true" />
                  {t("studio.decision.reject")}
                </Button>
                <Button
                  variant="ghost"
                  size="xs"
                  disabled={decideDisabled}
                  onClick={() => openDialog("request_revision")}
                  data-decision-revision="true"
                  className="motion-reduce:transition-none"
                >
                  <Send className="size-3" aria-hidden="true" />
                  {t("studio.decision.requestRevision")}
                </Button>
              </div>
            ) : selectedVariant.state === "ready" ? (
              <p className="text-xs text-muted">{t("studio.decision.variantNotReady")}</p>
            ) : null}
          </div>
        )}
        {approvedNotice && !handoff ? (
          <p role="status" className="text-xs text-secondary">
            {t("studio.decision.approvedNoHandoff")}
          </p>
        ) : null}
      </section>

      <section className="grid gap-1.5" aria-label={t("studio.decision.handoffSection")}>
        <h4 className="text-xs font-semibold text-secondary">
          {t("studio.decision.handoffSection")}
        </h4>
        {!permissions.canReadHandoff ? (
          <p className="text-sm text-secondary">{t("studio.decision.handoffReadRequired")}</p>
        ) : handoff ? (
          <div
            data-handoff-result="true"
            data-handoff-pending-rebuild={handoff.handoff.pending_rebuild ? "true" : "false"}
            className="grid gap-1 rounded-sm border border-success-border bg-success-bg px-2 py-1.5 text-sm text-success"
          >
            <span className="inline-flex items-center gap-1 font-semibold">
              <CheckCircle2 className="size-3.5" aria-hidden="true" />
              {t("studio.decision.handoffExists")}
            </span>
            <span className="text-primary" data-handoff-task-title="true">
              {t("studio.decision.handoffTask", { title: handoff.implementation_task.title })}
            </span>
            <span className="font-mono text-xs text-secondary" data-handoff-task-id={handoff.implementation_task.id}>
              {handoff.implementation_task.id}
            </span>
            <span className="text-xs text-secondary" data-handoff-task-status={handoff.implementation_task.status}>
              {t("studio.decision.handoffTaskStatus", {
                status: taskStatusKey(handoff.implementation_task.status),
              })}
            </span>
            <span className="text-xs text-secondary">
              {t("studio.decision.handoffReferences", {
                count: handoff.handoff.references.length,
              })}
            </span>
            {handoff.implementation_task.pending_approver_id ? (
              <span role="status" className="text-sm text-warning">
                {t("studio.decision.handoffPendingApproval")}
              </span>
            ) : null}
            {handoff.handoff.pending_rebuild ? (
              <span
                role="alert"
                className="rounded-sm border border-warning-border bg-warning-bg px-1.5 py-0.5 text-sm text-warning"
              >
                {t("studio.decision.handoffPendingRebuild")}
              </span>
            ) : null}
            {handoff.replayed ? (
              <span className="text-xs text-secondary">{t("studio.decision.handoffReplayed")}</span>
            ) : null}
            <span className="text-xs text-muted">{t("studio.decision.noMerge")}</span>
            {onOpenTask || handoffDeepLink ? (
              <div className="flex flex-wrap items-center gap-1.5">
                {onOpenTask ? (
                  <Button
                    variant="secondary"
                    size="xs"
                    onClick={() =>
                      onOpenTask(
                        handoff.implementation_task.id,
                        handoff.implementation_task.project_id,
                      )
                    }
                    data-handoff-open-task="true"
                    data-deep-link={handoffDeepLink}
                    title={handoffDeepLink}
                    className="motion-reduce:transition-none"
                  >
                    <ExternalLink className="size-3" aria-hidden="true" />
                    {t("studio.decision.handoffOpenTask")}
                  </Button>
                ) : null}
                {handoffDeepLink ? (
                  <a
                    href={handoffDeepLink}
                    data-handoff-deep-link="true"
                    title={handoffDeepLink}
                    onClick={(event) => {
                      if (!onOpenTask) return;
                      event.preventDefault();
                      onOpenTask(
                        handoff.implementation_task.id,
                        handoff.implementation_task.project_id,
                      );
                    }}
                    className="text-xs text-link underline-offset-2 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                  >
                    {t("studio.decision.handoffDeepLink")}
                  </a>
                ) : null}
              </div>
            ) : null}
          </div>
        ) : (
          <div className="grid gap-1.5 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5">
            <p className="text-xs leading-relaxed text-secondary">
              {t(study.state === "approved" ? "studio.decision.handoffApprovalCreates" : "studio.decision.handoffDesc")}
            </p>
            {study.state === "approved" && approvedVariant ? (
              <div>
                <Button
                  variant="primary"
                  size="xs"
                  disabled={decideDisabled || handoffBusy}
                  onClick={() => void createStandaloneHandoff()}
                  data-handoff-create="true"
                  className="motion-reduce:transition-none"
                >
                  <Send className="size-3" aria-hidden="true" />
                  {handoffBusy ? t("studio.decision.handoffCreating") : t("studio.decision.handoffCreate")}
                </Button>
              </div>
            ) : null}
          </div>
        )}
        {permissions.canReadHandoff && handoffError ? (
          <div
            role="alert"
            data-handoff-error="true"
            className="grid gap-1 rounded-sm border border-danger-border bg-danger-bg px-2 py-1.5 text-sm text-danger"
          >
            <span>
              {t("studio.decision.handoffError")} {localizedError(i18n, handoffError)}
            </span>
            {study.state === "approved" && approvedVariant ? (
              <div>
                <Button
                  variant="secondary"
                  size="xs"
                  disabled={handoffBusy || decideDisabled}
                  onClick={() => void createStandaloneHandoff()}
                  className="motion-reduce:transition-none"
                >
                  {t("studio.decision.retryHandoff")}
                </Button>
              </div>
            ) : null}
          </div>
        ) : null}
      </section>

      <section className="grid gap-1.5" data-decision-history="true">
        <h4 className="text-xs font-semibold text-secondary">
          {t("studio.decision.history")}
        </h4>
        {sortedDecisions.length === 0 ? (
          <p className="text-xs text-muted">{t("studio.decision.historyEmpty")}</p>
        ) : (
          <ol className="grid gap-1.5">
            {sortedDecisions.map((decision) => (
              <li
                key={decision.id}
                data-decision-id={decision.id}
                data-decision-kind={decision.decision}
                className="grid gap-1 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-xs"
              >
                <span className="flex flex-wrap items-center gap-1.5">
                  <Badge variant="brand" className="px-1 py-0 text-[9px]">
                    {t(`studio.decision.${decision.decision}` as const)}
                  </Badge>
                  {decision.variant_id ? (
                    <span className="text-secondary">
                      {variantNames.get(decision.variant_id) ?? shortId(decision.variant_id)}
                    </span>
                  ) : null}
                  <span className="text-muted">
                    {decision.decided_via === "pat"
                      ? t("studio.via.pat")
                      : t("studio.via.session")}
                  </span>
                  <span className="text-muted">{i18n.formatDate(decision.created_at)}</span>
                  <span className="font-mono text-muted">
                    {shortId(decision.decided_by, 8)}
                  </span>
                </span>
                {decision.feedback ? (
                  <span className="whitespace-pre-wrap break-words text-xs text-secondary">
                    {decision.feedback}
                  </span>
                ) : null}
                {permissions.canReadHandoff && decision.implementation_task_id ? (
                  <span className="flex items-center gap-1 text-secondary">
                    {t("studio.proof.task", { id: shortId(decision.implementation_task_id, 8) })}
                    {onOpenTask ? (
                      <Button
                        variant="ghost"
                        size="xs"
                        onClick={() => onOpenTask(decision.implementation_task_id ?? "", study.project_id)}
                        className="h-4 px-1 motion-reduce:transition-none"
                      >
                        <ExternalLink className="size-3" aria-hidden="true" />
                        {t("studio.decision.handoffOpenTask")}
                      </Button>
                    ) : null}
                  </span>
                ) : null}
              </li>
            ))}
          </ol>
        )}
      </section>

      <Dialog open={dialog !== null} onOpenChange={(open) => (!open ? closeDialog() : undefined)}>
        <DialogContent className="max-w-md" data-decision-dialog={dialog?.type ?? ""}>
          <DialogHeader>
            <DialogTitle>{dialogTitle}</DialogTitle>
            <DialogDescription>
              {dialog?.type === "approve_variant"
                ? t("studio.decision.approveDesc")
                : dialog?.type === "reject_variant"
                  ? t("studio.decision.rejectDesc")
                  : t("studio.decision.revisionDesc")}
            </DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <ul
              data-decision-consequences="true"
              className="list-disc space-y-1 rounded-sm border border-default bg-panel px-4 py-2 text-xs text-secondary"
            >
              {consequences.map((item) => (
                <li key={item}>{item}</li>
              ))}
            </ul>
            {dialog?.type === "approve_variant" ? (
              <p
                data-handoff-approval-note="true"
                className="rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-xs leading-relaxed text-secondary"
              >
                {t("studio.decision.handoffApprovalCreates")}
              </p>
            ) : null}
            <label className="grid gap-1 text-xs text-secondary" htmlFor="studio-decision-feedback">
              {dialog?.type === "approve_variant"
                ? t("studio.decision.feedbackOptional")
                : t("studio.decision.feedback")}
              <Textarea
                id="studio-decision-feedback"
                rows={4}
                value={feedback}
                onChange={(event) => {
                  setFeedback(event.target.value);
                  setValidationError(null);
                }}
                maxLength={8000}
                required={dialog?.type !== "approve_variant"}
                aria-invalid={validationError ? true : undefined}
              />
            </label>
            {dialog?.type === "reject_variant" ? (
              <p className="inline-flex items-center gap-1 text-xs text-muted">
                <AlertTriangle className="size-3 text-warning" aria-hidden="true" />
                {t("studio.decision.requiresBullet")}
              </p>
            ) : null}
            {!busy && !permissions.canDecideDesign ? (
              <p role="alert" className="text-xs text-warning">
                {decideDeniedMessage(i18n, permissions.decideDeniedReason)}
              </p>
            ) : !busy && (renderActive || changed) ? (
              <p role="alert" className="text-xs text-warning">
                {renderActive ? t("studio.decision.renderActive") : t("studio.decision.changed")}
              </p>
            ) : null}
            {validationError ? (
              <p role="alert" className="text-xs text-danger">
                {validationError}
              </p>
            ) : null}
            {dialogError ? (
              <div role="alert" className="grid gap-1 text-xs text-danger">
                <span>
                  {t("studio.decision.error")} {localizedError(i18n, dialogError)}
                </span>
                {(dialogError as { code?: string }).code === "revision_conflict" && onReload ? (
                  <div>
                    <Button
                      variant="secondary"
                      size="xs"
                      onClick={() => {
                        closeDialog();
                        onReload();
                      }}
                      className="motion-reduce:transition-none"
                    >
                      {t("common.reload")}
                    </Button>
                  </div>
                ) : null}
              </div>
            ) : null}
          </div>
          <DialogFooter>
            <Button
              variant="secondary"
              onClick={closeDialog}
              disabled={busy}
              data-decision-cancel="true"
              className="motion-reduce:transition-none"
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant={dialog?.type === "reject_variant" ? "danger" : "primary"}
              onClick={() => void confirmDecision()}
              disabled={busy || decideDisabled || Boolean(changed)}
              data-decision-confirm="true"
              className="motion-reduce:transition-none"
            >
              {busy ? t("studio.decision.submitting") : t("studio.decision.submit")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}

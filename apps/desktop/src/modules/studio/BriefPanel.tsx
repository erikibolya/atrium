import * as React from "react";
import { Check, FileText, History, Pencil, Send, ThumbsUp } from "lucide-react";
import {
  Badge,
  Button,
  ConfirmDialog,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Textarea,
  cn,
} from "@atrium/ui";
import { localizedError } from "./errors";
import { decideDeniedMessage, roundStateBadge, shortId } from "./helpers";
import { useStudioI18n } from "./i18n";
import type { StudioPermissions } from "./permissions";
import type { DesignRoundView, DesignStudyDetailView } from "./types";
import { VIEWPORT_OPTIONS } from "./VariantStage";

export type RenderViewportId = (typeof VIEWPORT_OPTIONS)[number]["id"];

export const DEFAULT_RENDER_VIEWPORTS: RenderViewportId[] = ["desktop", "tablet", "phone"];

const CONSTRAINTS_MARKER = "Constraints:";

/**
 * Splits the persisted plain-text brief into the main brief and an optional trailing
 * "Constraints:" section so the editor can expose constraints without a schema change. The wire
 * contract only stores one `brief` string; round-tripping is lossless for plain text.
 */
export function splitBriefConstraints(brief: string | null | undefined): {
  brief: string;
  constraints: string;
} {
  if (!brief) return { brief: "", constraints: "" };
  const index = brief.lastIndexOf(`\n\n${CONSTRAINTS_MARKER}\n`);
  if (index === -1) {
    if (brief.startsWith(`${CONSTRAINTS_MARKER}\n`)) {
      return { brief: "", constraints: brief.slice(CONSTRAINTS_MARKER.length + 1).trim() };
    }
    return { brief, constraints: "" };
  }
  return {
    brief: brief.slice(0, index).replace(/\s+$/, ""),
    constraints: brief.slice(index + `\n\n${CONSTRAINTS_MARKER}\n`.length).trim(),
  };
}

export function composeBrief(brief: string, constraints: string): string | null {
  const main = brief.replace(/\s+$/, "");
  const extra = constraints.trim();
  if (!extra) return main.trim() ? main : null;
  return `${main}${main ? "\n\n" : ""}${CONSTRAINTS_MARKER}\n${extra}`;
}

export interface BriefPanelProps {
  study: DesignStudyDetailView;
  rounds: DesignRoundView[];
  selectedRoundId: string | undefined;
  onSelectRound: (roundId: string) => void;
  permissions: StudioPermissions;
  renderViewports: RenderViewportId[];
  onRenderViewportsChange: (viewports: RenderViewportId[]) => void;
  renderActive: boolean;
  onSaveBrief: (input: { title: string; brief: string | null }, revision: number) => Promise<void>;
  sourceKind?: "screen" | "document";
  onApproveBrief: (revision: number) => Promise<void>;
  onRequestBriefRevision: (feedback: string, revision: number) => Promise<void>;
}

const EDITABLE_STATES = new Set([
  "draft",
  "brief_approved",
  "generating",
  "revision_requested",
  "generation_failed",
]);
const BRIEF_REVISION_STATES = new Set([
  "draft",
  "brief_approved",
  "variants_ready",
  "rejected",
]);

export function BriefPanel({
  study,
  rounds,
  selectedRoundId,
  onSelectRound,
  permissions,
  renderActive,
  renderViewports,
  onRenderViewportsChange,
  onSaveBrief,
  sourceKind,
  onApproveBrief,
  onRequestBriefRevision,
}: BriefPanelProps) {
  const i18n = useStudioI18n();
  const { t } = i18n;
  const [dialog, setDialog] = React.useState<{
    action: "edit" | "approve" | "revision";
    base: DesignStudyDetailView;
  } | null>(null);
  const [title, setTitle] = React.useState(study.title);
  const [briefText, setBriefText] = React.useState("");
  const [constraints, setConstraints] = React.useState("");
  const [saving, setSaving] = React.useState(false);
  const [editError, setEditError] = React.useState<unknown>(null);
  const [validationError, setValidationError] = React.useState<string | null>(null);
  const [approving, setApproving] = React.useState(false);
  const [approveError, setApproveError] = React.useState<unknown>(null);
  const [revisionFeedback, setRevisionFeedback] = React.useState("");
  const [revisionError, setRevisionError] = React.useState<unknown>(null);
  const [revisionValidation, setRevisionValidation] = React.useState<string | null>(null);
  const [revisionBusy, setRevisionBusy] = React.useState(false);

  const split = React.useMemo(() => splitBriefConstraints(study.brief), [study.brief]);
  const canEdit = permissions.canWriteDesign && EDITABLE_STATES.has(study.state);
  const canApprove = permissions.canDecideDesign && study.state === "draft";
  const canRequestRevision =
    permissions.canDecideDesign && BRIEF_REVISION_STATES.has(study.state);
  const briefMissing = !study.brief || !study.brief.trim();
  const changed = dialog && (
    dialog.base.id !== study.id ||
    dialog.base.project_id !== study.project_id ||
    dialog.base.revision !== study.revision ||
    dialog.base.active_round_id !== study.active_round_id ||
    dialog.base.brief !== study.brief ||
    dialog.base.title !== study.title ||
    dialog.base.state !== study.state
  );
  const warning = renderActive ? t("studio.decision.renderActive")
    : changed ? t("studio.decision.changed") : null;
  const closeDialog = () => {
    if (!saving && !approving && !revisionBusy) setDialog(null);
  };

  const openEdit = () => {
    setTitle(study.title);
    setBriefText(split.brief);
    setConstraints(split.constraints);
    setValidationError(null);
    setEditError(null);
    setDialog({ action: "edit", base: study });
  };

  const handleSave = async () => {
    if (saving || dialog?.action !== "edit" || warning || !canEdit) return;
    if (!title.trim()) {
      setValidationError(t("studio.studies.briefRequired"));
      return;
    }
    setValidationError(null);
    setEditError(null);
    setSaving(true);
    try {
      await onSaveBrief({ title: title.trim(), brief: composeBrief(briefText, constraints) }, dialog.base.revision);
      setDialog(null);
    } catch (error) {
      setEditError(error);
    } finally {
      setSaving(false);
    }
  };

  const handleApprove = async () => {
    if (approving || dialog?.action !== "approve" || warning || !canApprove || briefMissing) return;
    setApproveError(null);
    setApproving(true);
    try {
      await onApproveBrief(dialog.base.revision);
      setDialog(null);
    } catch (error) {
      setApproveError(error);
      setDialog(null);
    } finally {
      setApproving(false);
    }
  };

  const handleRevision = async () => {
    if (revisionBusy || dialog?.action !== "revision" || warning || !canRequestRevision) return;
    if (!revisionFeedback.trim()) {
      setRevisionValidation(t("studio.decision.feedbackRequired"));
      return;
    }
    if (revisionFeedback.length > 8000) {
      setRevisionValidation(t("studio.decision.feedbackTooLong"));
      return;
    }
    setRevisionValidation(null);
    setRevisionError(null);
    setRevisionBusy(true);
    try {
      await onRequestBriefRevision(revisionFeedback.trim(), dialog.base.revision);
      setDialog(null);
      setRevisionFeedback("");
    } catch (error) {
      setRevisionError(error);
    } finally {
      setRevisionBusy(false);
    }
  };

  const toggleViewport = (id: RenderViewportId) => {
    if (renderViewports.includes(id)) {
      onRenderViewportsChange(renderViewports.filter((candidate) => candidate !== id));
    } else {
      onRenderViewportsChange([...renderViewports, id]);
    }
  };

  const sortedRounds = [...rounds].sort((a, b) => b.round_number - a.round_number);

  return (
    <div data-brief-panel="true" className="grid gap-3">
      <section className="grid gap-1.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="inline-flex items-center gap-1 text-sm font-semibold text-primary">
            <FileText className="size-3.5" aria-hidden="true" />
            {t("studio.brief.heading")}
          </h3>
          <div className="flex flex-wrap items-center gap-1">
            {canEdit ? (
              <Button
                variant="secondary"
                size="xs"
                 onClick={openEdit}
                 disabled={renderActive}
                data-brief-edit="true"
                className="motion-reduce:transition-none"
              >
                <Pencil className="size-3" aria-hidden="true" />
                {t("studio.brief.edit")}
              </Button>
            ) : null}
            {canApprove ? (
              <Button
                variant="primary"
                size="xs"
                disabled={briefMissing || renderActive}
                onClick={() => {
                  setApproveError(null);
                  setDialog({ action: "approve", base: study });
                }}
                data-brief-approve="true"
                className="motion-reduce:transition-none"
              >
                <ThumbsUp className="size-3" aria-hidden="true" />
                {t("studio.brief.approve")}
              </Button>
            ) : null}
            {canRequestRevision ? (
              <Button
                variant="ghost"
                size="xs"
                disabled={renderActive}
                onClick={() => {
                  setRevisionFeedback("");
                  setRevisionValidation(null);
                  setRevisionError(null);
                  setDialog({ action: "revision", base: study });
                }}
                data-brief-revision="true"
                className="motion-reduce:transition-none"
              >
                <Send className="size-3" aria-hidden="true" />
                {t("studio.brief.requestRevision")}
              </Button>
            ) : null}
          </div>
        </div>

        {renderActive && (canEdit || canApprove || canRequestRevision) ? (
          <p role="status" className="text-xs text-warning">{t("studio.decision.renderActive")}</p>
        ) : null}
        <p className="text-sm text-secondary">
          {sourceKind === "screen" ? t("studio.brief.fromScreen")
            : sourceKind === "document" ? t("studio.brief.fromDocument")
            : t("studio.brief.standalone")}{" "}
          {t("studio.brief.humanOnlyNote")}
        </p>
        {!permissions.canDecideDesign ? (
          <p
            data-brief-decide-gated="true"
            className="rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-xs text-secondary"
          >
            {decideDeniedMessage(i18n, permissions.decideDeniedReason)}
          </p>
        ) : null}

        {split.brief ? (
          <p
            data-brief-text="true"
            className="whitespace-pre-wrap [overflow-wrap:anywhere] rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-sm leading-relaxed text-primary"
          >
            {split.brief}
          </p>
        ) : (
          <p className="rounded-sm border border-dashed border-default bg-panel-raised px-2 py-1.5 text-xs text-muted">
            {t("studio.brief.noBrief")}
          </p>
        )}
        {split.constraints ? (
          <div data-brief-constraints="true" className="grid gap-1">
            <span className="text-xs font-semibold text-secondary">
              {t("studio.brief.constraints")}
            </span>
            <p className="whitespace-pre-wrap break-words rounded-sm border border-subtle bg-panel px-2 py-1.5 text-xs leading-relaxed text-secondary">
              {split.constraints}
            </p>
          </div>
        ) : null}

        {study.brief_approved_by ? (
          <div className="grid gap-0.5">
            <p data-brief-approved="true" className="text-xs text-success">
              <Check className="mr-1 inline size-3" aria-hidden="true" />
              {study.state === "generating" || study.state === "generation_failed"
                ? t("studio.brief.autoApproved", {
                    account: shortId(study.brief_approved_by, 8),
                    date: i18n.formatDate(study.brief_approved_at),
                  })
                : t("studio.brief.approvedBy", {
                    account: shortId(study.brief_approved_by, 8),
                    date: i18n.formatDate(study.brief_approved_at),
                  })}
            </p>
            {study.state === "generating" || study.state === "generation_failed" ? (
              <p data-brief-auto-approved="true" className="text-xs text-secondary">
                {t("studio.brief.autoApprovedNote")}
              </p>
            ) : null}
          </div>
        ) : (
          <p className="text-xs text-muted">{t("studio.brief.notApproved")}</p>
        )}
        {!canEdit && permissions.canWriteDesign ? (
          <p className="text-xs text-muted">{t("studio.brief.readOnly")}</p>
        ) : null}
      </section>

      <section className="grid gap-1.5">
        <h3 className="text-sm font-semibold text-primary">
          {t("studio.brief.viewports")}
        </h3>
        <p className="text-xs text-muted">{t("studio.brief.viewportsHint")}</p>
        <div className="flex flex-wrap gap-1.5" role="group" aria-label={t("studio.brief.viewports")}>
          {VIEWPORT_OPTIONS.map((option) => {
            const checked = renderViewports.includes(option.id);
            const name =
              option.id === "desktop"
                ? t("studio.viewport.desktop")
                : option.id === "tablet"
                  ? t("studio.viewport.tablet")
                  : t("studio.viewport.phone");
            return (
              <label
                key={option.id}
                className={cn(
                  "inline-flex cursor-pointer items-center gap-1.5 rounded-sm border px-1.5 py-1 text-xs transition-colors focus-within:ring-2 focus-within:ring-focus-ring motion-reduce:transition-none",
                  checked
                    ? "border-default bg-selected text-primary"
                    : "border-subtle bg-panel text-secondary hover:bg-hover",
                )}
              >
                <input
                  type="checkbox"
                  checked={checked}
                  onChange={() => toggleViewport(option.id)}
                  aria-label={t("studio.brief.viewportOption", {
                    name,
                    width: option.width,
                    height: option.height,
                  })}
                  data-brief-viewport={option.id}
                  className="size-3 accent-brand focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                />
                <span>{name}</span>
                <span className="font-mono text-xs text-muted">
                  {option.width}×{option.height}
                </span>
              </label>
            );
          })}
        </div>
        {renderViewports.length === 0 ? (
          <p role="alert" className="text-sm text-danger">
            {t("studio.brief.viewportsRequired")}
          </p>
        ) : null}
      </section>

      <section className="grid gap-1.5" data-round-history="true">
        <h3 className="inline-flex items-center gap-1 text-sm font-semibold text-primary">
          <History className="size-3.5" aria-hidden="true" />
          {t("studio.round.history")}
        </h3>
        {sortedRounds.length === 0 ? (
          <p className="text-xs text-muted">{t("studio.study.noRounds")}</p>
        ) : (
          <ol className="grid gap-1">
            {sortedRounds.map((round) => {
              const active = round.id === selectedRoundId;
              return (
                <li key={round.id}>
                  <button
                    type="button"
                    onClick={() => onSelectRound(round.id)}
                    aria-current={active ? "true" : undefined}
                    data-round-id={round.id}
                    data-round-selected={active ? "true" : "false"}
                    className={cn(
                      "grid w-full gap-1 rounded-sm border px-2 py-1.5 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring motion-reduce:transition-none",
                      active
                        ? "border-brand bg-selected"
                        : "border-subtle bg-panel-raised hover:bg-hover",
                    )}
                  >
                    <span className="flex flex-wrap items-center gap-1.5">
                      <span className="text-xs font-medium text-primary">
                        {t("studio.round.label", { number: round.round_number })}
                      </span>
                      <Badge variant={roundStateBadge(round.state)}>
                        {t(`studio.round.state.${round.state}` as const)}
                      </Badge>
                      <span className="text-xs text-muted">
                        {i18n.formatDate(round.created_at)}
                      </span>
                    </span>
                    <span className="flex flex-wrap gap-x-2 text-xs text-muted">
                      <span>
                        {t("studio.round.adapter")}:{" "}
                        <span className="font-mono text-secondary">{round.adapter}</span>
                      </span>
                      <span>
                        {t("studio.round.source")}:{" "}
                        <span className="font-mono text-secondary">
                          {shortId(round.source_commit ?? round.source_ref ?? undefined, 12)}
                        </span>
                      </span>
                    </span>
                    {round.brief_snapshot ? (
                      <span className="line-clamp-3 whitespace-pre-wrap break-words text-xs leading-relaxed text-secondary">
                        {round.brief_snapshot}
                      </span>
                    ) : null}
                  </button>
                </li>
              );
            })}
          </ol>
        )}
      </section>

      <Dialog open={dialog?.action === "edit"} onOpenChange={closeDialog}>
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>{t("studio.brief.editTitle")}</DialogTitle>
            <DialogDescription>{t("studio.brief.editDesc")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <label className="grid gap-1 text-xs text-secondary" htmlFor="studio-brief-title">
              {t("studio.brief.titleLabel")}
              <Input
                id="studio-brief-title"
                value={title}
                onChange={(event) => setTitle(event.target.value)}
                maxLength={200}
                required
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="studio-brief-body">
              {t("studio.brief.briefLabel")}
              <Textarea
                id="studio-brief-body"
                rows={7}
                value={briefText}
                onChange={(event) => setBriefText(event.target.value)}
                placeholder={t("studio.studies.briefPlaceholder")}
                maxLength={16000}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="studio-brief-constraints">
              {t("studio.brief.constraints")}
              <Textarea
                id="studio-brief-constraints"
                rows={3}
                value={constraints}
                onChange={(event) => setConstraints(event.target.value)}
                placeholder={t("studio.brief.constraintsPlaceholder")}
              />
            </label>
            {warning ? <p role="alert" className="text-xs text-warning">{warning}</p> : null}
            {validationError ? (
              <p role="alert" className="text-xs text-danger">
                {validationError}
              </p>
            ) : null}
            {editError ? (
              <p role="alert" className="text-xs text-danger">
                {t("studio.brief.error")} {localizedError(i18n, editError)}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button
              variant="secondary"
              onClick={closeDialog}
              disabled={saving}
              className="motion-reduce:transition-none"
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={() => void handleSave()}
              disabled={saving || !canEdit || Boolean(warning)}
              className="motion-reduce:transition-none"
            >
              {saving ? t("studio.brief.saving") : t("studio.brief.save")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={dialog?.action === "approve"}
        onOpenChange={closeDialog}
        confirmDisabled={Boolean(warning) || !canApprove || briefMissing}
        title={t("studio.decision.approveBriefTitle")}
        description={warning
          ? <span role="alert" className="text-warning">{warning}</span>
          : t("studio.decision.approveBriefDesc")}
        consequences={[
          t("studio.decision.approveBriefConsequence1"),
          t("studio.decision.approveBriefConsequence2"),
          t("studio.decision.approveBriefConsequence3"),
        ]}
        confirmLabel={approving ? t("common.working") : t("studio.decision.confirmApproveBrief")}
        cancelLabel={t("common.cancel")}
        loading={approving}
        onConfirm={() => void handleApprove()}
      />
      {approveError ? (
        <p role="alert" className="text-xs text-danger">
          {t("studio.decision.error")} {localizedError(i18n, approveError)}
        </p>
      ) : null}

      <Dialog open={dialog?.action === "revision"} onOpenChange={closeDialog}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("studio.decision.briefRevisionTitle")}</DialogTitle>
            <DialogDescription>{t("studio.decision.briefRevisionDesc")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <ul className="list-disc space-y-1 rounded-sm border border-default bg-panel px-4 py-2 text-xs text-secondary">
              <li>{t("studio.decision.briefRevisionConsequence1")}</li>
              <li>{t("studio.decision.briefRevisionConsequence2")}</li>
              <li>{t("studio.decision.briefRevisionConsequence3")}</li>
            </ul>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="studio-brief-revision-feedback">
              {t("studio.decision.feedback")}
              <Textarea
                id="studio-brief-revision-feedback"
                rows={4}
                value={revisionFeedback}
                onChange={(event) => setRevisionFeedback(event.target.value)}
                maxLength={8000}
                required
              />
            </label>
            {warning ? <p role="alert" className="text-xs text-warning">{warning}</p> : null}
            {revisionValidation ? (
              <p role="alert" className="text-xs text-danger">
                {revisionValidation}
              </p>
            ) : null}
            {revisionError ? (
              <p role="alert" className="text-xs text-danger">
                {t("studio.decision.error")} {localizedError(i18n, revisionError)}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button
              variant="secondary"
              onClick={closeDialog}
              disabled={revisionBusy}
              className="motion-reduce:transition-none"
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={() => void handleRevision()}
              disabled={revisionBusy || !canRequestRevision || Boolean(warning)}
              className="motion-reduce:transition-none"
            >
              {revisionBusy ? t("studio.decision.submitting") : t("studio.decision.submit")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}

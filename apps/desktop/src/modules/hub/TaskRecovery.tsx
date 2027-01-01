import { useState } from "react";
import {
  Button, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader,
  DialogTitle, Input, Textarea,
} from "@atrium/ui";
import { localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import {
  HubApiError, type ReviewFinding, type SplitTaskRequest, type TaskFeedbackView,
  type TaskView, type UnblockRequest, type UnblockResponse,
} from "./types";

export function UnblockNotice({ result, task, reason }: {
  result: UnblockResponse;
  task: TaskView;
  reason?: string;
}) {
  const { t } = useHubI18n();
  const snapshot = result.task;
  if (snapshot.id !== task.id || snapshot.project_id !== task.project_id ||
      snapshot.revision !== task.revision || snapshot.status !== task.status ||
      snapshot.needs_attention_reason !== task.needs_attention_reason) return null;

  // On replay the task is current, but the command ID belongs to the original event.
  const command = result.next_command_id?.trim();
  const blocked = task.status === "blocked";
  const message = blocked && reason
    ? t("task.action.unblockBlocked", { reason })
    : task.status !== "ready"
      ? t("task.action.unblockStatus", { status: t(`status.${task.status}`) })
      : command
        ? t("task.action.unblockCommand", { command })
        : t("task.action.unblockNoCommand");
  return (
    <div data-task-notice="unblock"
      className={`rounded-md border px-3 py-2 text-xs [overflow-wrap:anywhere] ${blocked
        ? "border-warning-border bg-warning-bg text-warning"
        : "border-default bg-panel text-primary"}`}>
      {message}
    </div>
  );
}

// Match the server's split keys without folding case in non-ASCII characters.
function splitKey(value: string) {
  return value.trim().replace(/\s+/g, " ").replace(/[A-Z]/g, c => c.toLowerCase());
}

export function recoveryOptions(task: TaskView, feedback: TaskFeedbackView | null, children: number) {
  const reason = task.needs_attention_reason;
  const current = feedback?.task_id === task.id && feedback.project_id === task.project_id &&
    feedback.task_revision === task.revision ? feedback : undefined;
  // Require evidence even while the latest feedback is loading.
  const guidance = reason === "external_dependency" || reason === "merge_reconciliation_required" ? "evidence" :
    reason === "scope_budget_escalation" ? "revised_scope" : current?.unblock_guidance;
  const exhausted = task.attempts_used >= task.max_attempts;
  const needsScope = guidance === "revised_scope" || (guidance === "extra_attempts" && exhausted);
  const maxGrant = Math.max(0, Math.min(25, 100 - Math.max(task.attempts_used, task.max_attempts)));
  const suggested = exhausted && !guidance &&
    ["agent_budget", "max_attempts", "attempts_exhausted"].includes(reason ?? "") ? Math.min(2, maxGrant) : 0;
  // Reset markers are administrative. An actual approval or a newer review
  // without findings supersedes all previous findings.
  const decision = current?.decisions.items.find(item => item.task_id === task.id &&
    !(item.source === "human" && item.policy_snapshot?.action === "human_unblock"));
  const review = decision?.verdict === "approve" ? undefined : decision;
  const unique = new Map<string, ReviewFinding>();
  for (const finding of review?.findings ?? []) {
    const message = finding.message.trim().replace(/\s+/g, " ");
    if (!message) continue;
    const key = JSON.stringify([finding.file.trim().replace(/[A-Z]/g, c => c.toLowerCase()),
      finding.line, finding.severity, splitKey(message)]);
    if (!unique.has(key)) unique.set(key, finding);
  }
  const summary = review?.feedback?.trim() || review?.findings[0]?.message.trim();
  return {
    taskId: task.id, revision: task.revision, decisionId: decision?.id, guidance, needsScope,
    maxGrant, exhausted, suggested, findings: Array.from(unique.values()), remaining: Math.max(0, 20 - children),
    summary: summary && summary.length > 500 ? `${summary.slice(0, 500)}…` : summary,
  };
}

export type RecoveryTarget = ReturnType<typeof recoveryOptions> & { mode: "unblock" | "split" };

type Props = {
  target: RecoveryTarget;
  stale: boolean;
  working: boolean;
  error: unknown;
  onClose: () => void;
  onUnblock: (input: UnblockRequest) => void;
  onSplit: (input: SplitTaskRequest) => void;
};

/** Snapshot both the reviewed findings and the revision when the operator opens the dialog. */
export function TaskRecoveryDialog({ target, stale, working, error, onClose, onUnblock, onSplit }: Props) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [selected, setSelected] = useState<number[]>([]);
  const [titles, setTitles] = useState("");
  const [auditNote, setAuditNote] = useState("");
  const [instructions, setInstructions] = useState("");
  const [extra, setExtra] = useState(String(target.suggested));
  const [reset, setReset] = useState(false);
  const split = target.mode === "split";
  const lines = titles.split(/\r?\n/).map(line => line.trim()).filter(Boolean);
  const duplicate = new Set(lines.map(splitKey)).size < lines.length;
  const overLimit = lines.length > target.remaining || lines.some(line => [...line].length > 200);
  const grant = Number(extra);
  const evidence = target.guidance === "evidence";
  const guided = evidence || target.needsScope || (target.guidance === "extra_attempts" && grant > 0);
  const note = guided ? instructions : auditNote;
  const missingGrant = target.exhausted && grant === 0;
  const conflict = stale || (error instanceof HubApiError &&
    (error.code === "revision_conflict" || (!split && error.status === 409)));
  const invalid = split
    ? duplicate || overLimit || (!lines.length && !selected.length) || selected.length > target.remaining
    : !Number.isInteger(grant) || grant < 0 || grant > target.maxGrant || missingGrant ||
      (guided && !note.trim());
  const submit = () => {
    if (working || conflict || invalid) return;
    const expected_revision = target.revision;
    if (split) {
      onSplit(selected.length
        ? { expected_revision, findings: target.findings.filter((_, index) => selected.includes(index)) }
        : { expected_revision, children: lines.map(title => ({ title })) });
    } else {
      const reason = note.trim();
      onUnblock({
        expected_revision, reset_signature_streak: reset, grant_extra_attempts: grant,
        ...(reason ? { reason: guided ? `Guidance: ${reason}` : reason } : {}),
      });
    }
  };
  return (
    <Dialog open onOpenChange={open => { if (!working && !open) onClose(); }}>
      <DialogContent className="max-h-[90vh] max-w-md overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{t(split ? "task.action.splitTitle" : "task.action.unblockTitle")}</DialogTitle>
          <DialogDescription>
            {split
              ? t(target.findings.length ? "task.action.splitFindingsHint" : "task.action.splitDesc")
              : t(guided ? "task.action.guidanceHint" : "task.action.unblockDesc")}
          </DialogDescription>
        </DialogHeader>
        {split ? (
          <>
            {target.findings.length > 0 && (
              <fieldset className="min-w-0 space-y-1">
                <legend className="text-xs font-medium text-secondary">{t("task.action.splitFindings")}</legend>
                <div className="max-h-52 space-y-1 overflow-y-auto">
                  {target.findings.map((finding, index) => (
                    <label className="flex items-start gap-2 rounded-sm bg-panel-raised p-2 text-xs" key={index}>
                      <input type="checkbox" className="mt-0.5 shrink-0 accent-[var(--atrium-brand)]"
                        checked={selected.includes(index)}
                        disabled={working || !!lines.length || (selected.length >= target.remaining && !selected.includes(index))}
                        onChange={event => setSelected(event.target.checked
                          ? [...selected, index] : selected.filter(item => item !== index))} />
                      <span className="min-w-0 [overflow-wrap:anywhere]">
                        <span className="block font-mono text-muted">
                          {finding.file}{finding.line != null ? `:${finding.line}` : ""}
                        </span>
                        {finding.message}
                      </span>
                    </label>
                  ))}
                </div>
              </fieldset>
            )}
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-split-titles">
              {t("task.action.splitChildren")}
              <Textarea id="hub-split-titles" rows={4} value={titles} disabled={working || !target.remaining || !!selected.length}
                onChange={event => setTitles(event.target.value)} />
            </label>
            {(!target.remaining || duplicate || overLimit || (!!titles && !lines.length)) && (
              <p className="text-xs text-danger" role="alert">
                {t(!target.remaining ? "task.action.splitFull" : duplicate ? "task.action.splitDuplicate"
                  : overLimit ? "task.action.splitLimit" : "task.action.splitRequired", { count: target.remaining })}
              </p>
            )}
          </>
        ) : (
          <>
            {(target.exhausted || (guided && target.summary)) && (
              <div data-unblock-agent-budget={target.exhausted || undefined}
                className="rounded-sm border border-warning-border bg-warning-bg px-2 py-1.5 text-xs text-warning">
                {target.exhausted && <p>{t(!target.maxGrant ? "task.action.grantLimit" :
                  target.suggested ? "task.action.continueWithAttemptsHint" : "task.action.grantNeeded")}</p>}
                {target.summary && (
                  <p className="mt-1 whitespace-pre-wrap break-words" data-unblock-reviewer-feedback="true">
                    {t("task.action.lastReviewerFeedback", { feedback: target.summary })}
                  </p>
                )}
              </div>
            )}
            <div className="grid gap-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-unblock-reason">
                {t(evidence ? "task.action.evidence" : guided ? "task.action.scope" : "task.action.unblockReason")}
                <Textarea id="hub-unblock-reason" value={note} required={guided} maxLength={guided ? 990 : 1000}
                  disabled={working} onChange={event => (guided ? setInstructions : setAuditNote)(event.target.value)} />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-unblock-extra">
                {t("task.action.unblockExtraAttempts")}
                <Input id="hub-unblock-extra" type="number" min={0} max={target.maxGrant}
                  disabled={working || !target.maxGrant} value={extra} onChange={event => setExtra(event.target.value)} />
              </label>
              {(!Number.isInteger(grant) || grant < 0 || grant > target.maxGrant) && (
                <p className="text-xs text-danger" role="alert">
                  {t("task.action.grantRange", { count: target.maxGrant })}
                </p>
              )}
              <label className="flex items-center gap-1.5 text-xs text-secondary">
                <input type="checkbox" checked={reset} disabled={working} onChange={event => setReset(event.target.checked)}
                  className="size-3.5 accent-[var(--atrium-brand)]" />
                {t("task.action.unblockResetStreak")}
              </label>
            </div>
          </>
        )}
        {conflict || error ? (
          <p role="alert" className="text-xs text-danger">
            {error ? localizedError(i18n, error) : t("common.error.conflict")}
          </p>
        ) : null}
        <DialogFooter>
          <Button variant="secondary" onClick={onClose} disabled={working}>{t("common.cancel")}</Button>
          <Button variant="primary" onClick={submit} disabled={working || invalid || conflict}>
            {working ? t("task.action.working") : split ? t("task.action.split") :
              target.suggested && grant > 0 ? t(grant === 1 ? "task.action.continueWithOneAttempt"
                : "task.action.continueWithAttempts", { count: grant }) : t("task.action.unblock")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

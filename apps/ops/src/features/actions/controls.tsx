import * as React from "react";
import {
  AlertTriangle,
  HardDrive,
  ListTree,
  Pause,
  Play,
  RefreshCw,
  ShieldCheck,
  UserX,
} from "lucide-react";
import { Button, type ButtonProps } from "@atrium/ui";
import type { OpsActionTarget } from "../action-slot";
import { statusLabel } from "../../app/components";
import type { OpsI18n } from "../../lib/catalog";
import { useOpsI18n } from "../../lib/i18n";
import type {
  OpsAccountSessionsRevokeResponse,
  OpsActionCall,
  OpsBackupVerifyResponse,
  OpsLoopActionResponse,
  OpsLoopState,
  OpsPatRevokeResponse,
  OpsRestoreDrillPlanResponse,
  OpsRunActionResponse,
  OpsSessionRevokeResponse,
  OpsWorkerRevokeResponse,
  OpsAgentTokenRevokeResponse,
} from "../../lib/types";
import { ReasonedActionDialog } from "./ReasonedActionDialog";
import {
  useActionController,
  type ActionRequest,
} from "./use-action-controller";
import type { OpsActionRuntimeValue } from "./runtime";
import { useOpsActionRuntime } from "./runtime";

type WorkerTarget = Extract<OpsActionTarget, { kind: "worker" }>;
type RunTarget = Extract<OpsActionTarget, { kind: "run" }>;
type LoopTarget = Extract<OpsActionTarget, { kind: "loop" }>;
type PatTarget = Extract<OpsActionTarget, { kind: "pat" }>;
type AgentTokenTarget = Extract<OpsActionTarget, { kind: "agent_token" }>;
type SessionTarget = Extract<OpsActionTarget, { kind: "session" }>;
type AccountTarget = Extract<OpsActionTarget, { kind: "account" }>;
type BackupTarget = Extract<OpsActionTarget, { kind: "backup" }>;

export interface ActionControlProps<T extends OpsActionTarget> {
  target: T;
  canMutate: boolean;
  refresh?: () => void;
  runtime: OpsActionRuntimeValue;
}

interface ActionGroupProps {
  canMutate: boolean;
  locked?: boolean;
  lockedReason?: string;
  lockedShort?: string;
  lockCode?: string;
  children: (disabled: boolean) => React.ReactNode;
}

/**
 * Disables mutation triggers when the credential cannot mutate (read-only PAT / PAT missing
 * ops:action) or when the target state refuses the action (active lease, already revoked,
 * archived project). Shows a tooltip (`title`), screen-reader text and a compact visible notice.
 */
function ActionGroup({
  canMutate,
  locked = false,
  lockedReason,
  lockedShort,
  lockCode,
  children,
}: ActionGroupProps) {
  const runtime = useOpsActionRuntime();
  const { t } = useOpsI18n();
  const describedBy = React.useId();
  const permissionLocked = !canMutate;
  const isLocked = permissionLocked || locked;
  if (!isLocked) return <>{children(false)}</>;
  const reason = permissionLocked
    ? runtime.readOnly
      ? t("actions.gate.readOnly")
      : t("actions.gate.scope")
    : (lockedReason ?? t("common.unknown"));
  const short = permissionLocked
    ? runtime.readOnly
      ? t("actions.gate.readOnlyShort")
      : t("actions.gate.scopeShort")
    : lockedShort;
  const code = permissionLocked
    ? runtime.readOnly
      ? "read_only"
      : "missing_scope"
    : (lockCode ?? "locked");
  return (
    <span
      data-slot="ops-action-locked"
      data-locked-reason={code}
      title={reason}
      className="inline-flex flex-col items-start gap-0.5"
    >
      <span aria-describedby={describedBy} className="inline-flex flex-wrap items-center gap-1">
        {children(true)}
      </span>
      <span id={describedBy} className="sr-only">
        {reason}
      </span>
      {short ? (
        <span data-slot="ops-action-locked-notice" className="text-[10px] text-muted">
          {short}
        </span>
      ) : null}
    </span>
  );
}

function TriggerButton({
  children,
  ...props
}: ButtonProps & { children: React.ReactNode }) {
  return (
    <Button size="xs" {...props}>
      {children}
    </Button>
  );
}

function loopStateLabel(t: OpsI18n["t"], state: OpsLoopState | string): string {
  switch (state) {
    case "active":
      return t("queue.loop.active");
    case "paused":
      return t("queue.loop.paused");
    case "draining":
      return t("queue.loop.draining");
    case "stopped":
      return t("queue.loop.stopped");
    default:
      return String(state);
  }
}

function replayLine(call: OpsActionCall<{ replayed: boolean }>): boolean {
  return call.idempotentReplay || call.data.replayed;
}

export function WorkerActionControl({
  target,
  canMutate,
  refresh,
  runtime,
}: ActionControlProps<WorkerTarget>) {
  const i18n = useOpsI18n();
  const { t, formatDateTime, formatNumber } = i18n;
  const { openAction, dialog } = useActionController(refresh);
  const locked = target.status === "revoked";
  const trigger = () => {
    if (!canMutate || locked) return;
    openAction<OpsWorkerRevokeResponse>({
      title: t("actions.worker.title"),
      targetLabel: t("actions.worker.target", {
        name: target.name ?? target.id,
        id: target.id,
      }),
      consequences: [
        t("actions.worker.consequence1"),
        t("actions.worker.consequence2"),
        t("actions.worker.consequence3"),
      ],
      confirmLabel: t("actions.worker.confirm"),
      destructive: true,
      defaultReason: "worker_compromised",
      execute: (body, options) => runtime.api.revokeWorker(target.id, body, options),
      buildReceipt: (call) => {
        const replayed = replayLine(call);
        return {
          replayed,
          title: replayed
            ? t("actions.worker.receiptReplayTitle")
            : t("actions.worker.receiptTitle"),
          lines: [
            t("actions.worker.receiptRevokedAt", {
              time: formatDateTime(call.data.revoked_at),
            }),
            t("actions.worker.receiptStatus", {
              status: statusLabel(t, call.data.status),
            }),
            t("actions.worker.receiptTokens", {
              count: formatNumber(call.data.revoked_agent_tokens),
            }),
            t("actions.worker.receiptLeases", {
              count: formatNumber(call.data.active_leases),
            }),
          ],
        };
      },
    });
  };
  return (
    <>
      <ActionGroup
        canMutate={canMutate}
        locked={locked}
        lockedReason={t("actions.worker.locked")}
        lockedShort={t("status.revoked")}
        lockCode="already_revoked"
      >
        {(disabled) => (
          <TriggerButton
            variant="danger"
            disabled={disabled}
            data-action-trigger="worker.revoke"
            onClick={trigger}
          >
            <UserX aria-hidden="true" className="size-3" />
            {t("actions.trigger.worker.revoke")}
          </TriggerButton>
        )}
      </ActionGroup>
      {dialog ? <ReasonedActionDialog {...dialog} /> : null}
    </>
  );
}

export function RunActionControl({
  target,
  canMutate,
  refresh,
  runtime,
}: ActionControlProps<RunTarget>) {
  const i18n = useOpsI18n();
  const { t, formatNumber } = i18n;
  const { openAction, dialog } = useActionController(refresh);
  const isActive = target.status === "starting" || target.status === "running";
  const activeLease =
    isActive && target.leaseId !== undefined && target.leaseExpired !== true;
  const taskLabel = target.taskTitle ?? t("runs.run");

  const openRunAction = (action: "recover" | "retry") => {
    if (!canMutate) return;
    if (action === "recover" && activeLease) return;
    const request: ActionRequest<OpsRunActionResponse> = {
      title:
        action === "recover"
          ? t("actions.run.recoverTitle")
          : t("actions.run.retryTitle"),
      targetLabel: t("actions.run.target", { task: taskLabel, id: target.id }),
      consequence:
        action === "recover"
          ? t("actions.run.recoverConsequence")
          : t("actions.run.retryConsequence"),
      confirmLabel:
        action === "recover"
          ? t("actions.run.confirmRecover")
          : t("actions.run.confirmRetry"),
      defaultReason: action === "recover" ? "stuck_lease" : "incident",
      execute: (body, options) =>
        action === "recover"
          ? runtime.api.recoverRun(target.id, body, options)
          : runtime.api.retryRun(target.id, body, options),
      buildReceipt: (call) => {
        const replayed = replayLine(call);
        const lines = [
          t("actions.run.receiptRunStatus", {
            status: statusLabel(t, call.data.run_status),
          }),
          t("actions.run.receiptTaskStatus", {
            status: statusLabel(t, call.data.task_status),
          }),
          ...(call.data.failure_reason
            ? [t("actions.run.receiptFailure", { reason: call.data.failure_reason })]
            : []),
          t("actions.run.receiptAttempts", {
            attempts: formatNumber(call.data.attempts_used),
            infra: formatNumber(call.data.infra_attempts),
          }),
          ...(call.data.new_command_id
            ? [t("actions.run.receiptCommand", { id: call.data.new_command_id })]
            : []),
        ];
        return {
          replayed,
          title: replayed
            ? t("actions.run.receiptReplayTitle")
            : action === "recover"
              ? t("actions.run.receiptRecoverTitle")
              : t("actions.run.receiptRetryTitle"),
          lines,
        };
      },
    };
    openAction(request);
  };

  if (isActive) {
    return (
      <>
        <ActionGroup
          canMutate={canMutate}
          locked={activeLease}
          lockedReason={t("actions.conflict.activeLease")}
          lockedShort={t("actions.run.activeLeaseShort")}
          lockCode="active_lease"
        >
          {(disabled) => (
            <TriggerButton
              variant="secondary"
              disabled={disabled}
              data-action-trigger="run.recover"
              onClick={() => openRunAction("recover")}
            >
              <RefreshCw aria-hidden="true" className="size-3" />
              {t("actions.trigger.run.recover")}
            </TriggerButton>
          )}
        </ActionGroup>
        {dialog ? <ReasonedActionDialog {...dialog} /> : null}
      </>
    );
  }
  if (target.status === "failed") {
    return (
      <>
        <ActionGroup canMutate={canMutate}>
          {(disabled) => (
            <TriggerButton
              variant="secondary"
              disabled={disabled}
              data-action-trigger="run.retry"
              onClick={() => openRunAction("retry")}
            >
              <RefreshCw aria-hidden="true" className="size-3" />
              {t("actions.trigger.run.retry")}
            </TriggerButton>
          )}
        </ActionGroup>
        {dialog ? <ReasonedActionDialog {...dialog} /> : null}
      </>
    );
  }
  return (
    <span data-slot="ops-action-run-none" className="text-[11px] text-muted">
      {t("actions.run.none")}
    </span>
  );
}

export function LoopActionControl({
  target,
  canMutate,
  refresh,
  runtime,
}: ActionControlProps<LoopTarget>) {
  const i18n = useOpsI18n();
  const { t, formatDateTime, formatNumber } = i18n;
  const { openAction, dialog } = useActionController(refresh);
  const archived = target.projectStatus === "archived";
  const targetLabel = t("actions.loop.target", {
    name: target.name ?? target.id,
    id: target.id,
  });

  const openLoopAction = (action: "pause" | "resume" | "drain") => {
    if (!canMutate || archived) return;
    openAction<OpsLoopActionResponse>({
      title:
        action === "pause"
          ? t("actions.loop.pauseTitle")
          : action === "resume"
            ? t("actions.loop.resumeTitle")
            : t("actions.loop.drainTitle"),
      targetLabel,
      consequence:
        action === "pause"
          ? t("actions.loop.pauseConsequence")
          : action === "resume"
            ? t("actions.loop.resumeConsequence")
            : t("actions.loop.drainConsequence"),
      confirmLabel:
        action === "pause"
          ? t("actions.loop.confirmPause")
          : action === "resume"
            ? t("actions.loop.confirmResume")
            : t("actions.loop.confirmDrain"),
      defaultReason: "maintenance",
      execute: (body, options) => {
        const payload = {
          ...body,
          ...(target.revision !== undefined ? { expected_revision: target.revision } : {}),
        };
        if (action === "pause") return runtime.api.pauseLoop(target.id, payload, options);
        if (action === "resume") return runtime.api.resumeLoop(target.id, payload, options);
        return runtime.api.drainLoop(target.id, payload, options);
      },
      buildReceipt: (call) => {
        const replayed = replayLine(call);
        const counts = call.data.counts;
        return {
          replayed,
          title: replayed
            ? t("actions.loop.receiptReplayTitle")
            : t("actions.loop.receiptTitle"),
          lines: [
            t("actions.loop.receiptState", {
              state: loopStateLabel(t, call.data.state),
            }),
            t("actions.loop.receiptRevision", {
              revision: formatNumber(call.data.revision),
            }),
            t("actions.loop.receiptCounts", {
              queued: formatNumber(counts.queued),
              ready: formatNumber(counts.ready),
              running: formatNumber(counts.running),
              blocked: formatNumber(counts.blocked),
            }),
            formatDateTime(call.data.updated_at),
          ],
        };
      },
    });
  };

  return (
    <>
      <ActionGroup
        canMutate={canMutate}
        locked={archived}
        lockedReason={t("actions.loop.lockedArchived")}
        lockCode="project_archived"
      >
        {(disabled) => (
          <>
            <TriggerButton
              variant="secondary"
              disabled={disabled}
              data-action-trigger="loop.pause"
              onClick={() => openLoopAction("pause")}
            >
              <Pause aria-hidden="true" className="size-3" />
              {t("actions.trigger.loop.pause")}
            </TriggerButton>
            <TriggerButton
              variant="secondary"
              disabled={disabled}
              data-action-trigger="loop.resume"
              onClick={() => openLoopAction("resume")}
            >
              <Play aria-hidden="true" className="size-3" />
              {t("actions.trigger.loop.resume")}
            </TriggerButton>
            <TriggerButton
              variant="secondary"
              disabled={disabled}
              data-action-trigger="loop.drain"
              onClick={() => openLoopAction("drain")}
            >
              <ListTree aria-hidden="true" className="size-3" />
              {t("actions.trigger.loop.drain")}
            </TriggerButton>
          </>
        )}
      </ActionGroup>
      {dialog ? <ReasonedActionDialog {...dialog} /> : null}
    </>
  );
}

export function PatActionControl({
  target,
  canMutate,
  refresh,
  runtime,
}: ActionControlProps<PatTarget>) {
  const i18n = useOpsI18n();
  const { t, formatDateTime } = i18n;
  const { openAction, dialog } = useActionController(refresh);
  const locked = target.state === "revoked";
  const trigger = () => {
    if (!canMutate || locked) return;
    openAction<OpsPatRevokeResponse>({
      title: t("actions.pat.title"),
      targetLabel: t("actions.pat.target", {
        name: target.name ?? target.id,
        id: target.id,
      }),
      consequence: t("actions.pat.consequence"),
      confirmLabel: t("actions.pat.confirm"),
      destructive: true,
      defaultReason: "token_leak",
      execute: (body, options) => runtime.api.revokePat(target.id, body, options),
      buildReceipt: (call) => {
        const replayed = replayLine(call);
        return {
          replayed,
          title: replayed
            ? t("actions.pat.receiptReplayTitle")
            : t("actions.pat.receiptTitle"),
          lines: [
            t("actions.pat.receiptRevokedAt", {
              time: formatDateTime(call.data.revoked_at),
            }),
          ],
        };
      },
    });
  };
  return (
    <>
      <ActionGroup
        canMutate={canMutate}
        locked={locked}
        lockedReason={t("actions.pat.locked")}
        lockedShort={t("access.tokens.state.revoked")}
        lockCode="already_revoked"
      >
        {(disabled) => (
          <TriggerButton
            variant="danger"
            disabled={disabled}
            data-action-trigger="pat.revoke"
            onClick={trigger}
          >
            {t("actions.trigger.pat.revoke")}
          </TriggerButton>
        )}
      </ActionGroup>
      {dialog ? <ReasonedActionDialog {...dialog} /> : null}
    </>
  );
}

export function AgentTokenActionControl({
  target,
  canMutate,
  refresh,
  runtime,
}: ActionControlProps<AgentTokenTarget>) {
  const i18n = useOpsI18n();
  const { t, formatDateTime } = i18n;
  const { openAction, dialog } = useActionController(refresh);
  const locked = target.state === "revoked";
  const trigger = () => {
    if (!canMutate || locked) return;
    openAction<OpsAgentTokenRevokeResponse>({
      title: t("actions.agentToken.title"),
      targetLabel: t("actions.agentToken.target", {
        name: target.name ?? target.id,
        id: target.id,
      }),
      consequence: t("actions.agentToken.consequence"),
      confirmLabel: t("actions.agentToken.confirm"),
      destructive: true,
      defaultReason: "token_leak",
      execute: (body, options) => runtime.api.revokeAgentToken(target.id, body, options),
      buildReceipt: (call) => {
        const replayed = replayLine(call);
        return {
          replayed,
          title: replayed
            ? t("actions.agentToken.receiptReplayTitle")
            : t("actions.agentToken.receiptTitle"),
          lines: [
            t("actions.agentToken.receiptRevokedAt", {
              time: formatDateTime(call.data.revoked_at),
            }),
            ...(call.data.worker_id
              ? [t("actions.agentToken.receiptWorker", { worker: call.data.worker_id })]
              : []),
          ],
        };
      },
    });
  };
  return (
    <>
      <ActionGroup
        canMutate={canMutate}
        locked={locked}
        lockedReason={t("actions.agentToken.locked")}
        lockedShort={t("access.tokens.state.revoked")}
        lockCode="already_revoked"
      >
        {(disabled) => (
          <TriggerButton
            variant="danger"
            disabled={disabled}
            data-action-trigger="agentToken.revoke"
            onClick={trigger}
          >
            {t("actions.trigger.agentToken.revoke")}
          </TriggerButton>
        )}
      </ActionGroup>
      {dialog ? <ReasonedActionDialog {...dialog} /> : null}
    </>
  );
}

export function SessionActionControl({
  target,
  canMutate,
  refresh,
  runtime,
}: ActionControlProps<SessionTarget>) {
  const i18n = useOpsI18n();
  const { t, formatDateTime } = i18n;
  const { openAction, dialog } = useActionController(refresh);
  const trigger = () => {
    if (!canMutate) return;
    openAction<OpsSessionRevokeResponse>({
      title: t("actions.session.title"),
      targetLabel: t("actions.session.target", {
        id: target.id,
        email: target.accountEmail ?? t("common.unknown"),
      }),
      consequences: [
        t("actions.session.consequence"),
        ...(target.current ? [t("actions.session.currentWarning")] : []),
      ],
      confirmLabel: t("actions.session.confirm"),
      destructive: true,
      defaultReason: "session_risk",
      execute: (body, options) => runtime.api.revokeSession(target.id, body, options),
      buildReceipt: (call) => {
        const replayed = replayLine(call);
        return {
          replayed,
          title: replayed
            ? t("actions.session.receiptReplayTitle")
            : t("actions.session.receiptTitle"),
          lines: [
            t("actions.session.receiptRevokedAt", {
              time: formatDateTime(call.data.revoked_at),
            }),
          ],
          ...(call.data.revoked_current_session
            ? {
                warning: t("actions.session.receiptCurrentWarning"),
                tone: "warning" as const,
              }
            : {}),
        };
      },
    });
  };
  return (
    <>
      <ActionGroup canMutate={canMutate}>
        {(disabled) => (
          <TriggerButton
            variant="danger"
            disabled={disabled}
            data-action-trigger="session.revoke"
            onClick={trigger}
          >
            {t("actions.trigger.session.revoke")}
          </TriggerButton>
        )}
      </ActionGroup>
      {dialog ? <ReasonedActionDialog {...dialog} /> : null}
    </>
  );
}

export function AccountSessionsActionControl({
  target,
  canMutate,
  refresh,
  runtime,
}: ActionControlProps<AccountTarget>) {
  const i18n = useOpsI18n();
  const { t, formatNumber } = i18n;
  const { openAction, dialog } = useActionController(refresh);
  const trigger = () => {
    if (!canMutate) return;
    openAction<OpsAccountSessionsRevokeResponse>({
      title: t("actions.account.title"),
      targetLabel: t("actions.account.target", {
        email: target.email ?? t("common.unknown"),
        id: target.id,
      }),
      consequences: [
        t("actions.account.consequence"),
        t("actions.account.currentWarning"),
      ],
      confirmLabel: t("actions.account.confirm"),
      destructive: true,
      defaultReason: "session_risk",
      execute: (body, options) =>
        runtime.api.revokeAccountSessions(target.id, body, options),
      buildReceipt: (call) => {
        const replayed = replayLine(call);
        return {
          replayed,
          title: replayed
            ? t("actions.account.receiptReplayTitle")
            : t("actions.account.receiptTitle"),
          lines: [
            t("actions.account.receiptCount", {
              count: formatNumber(call.data.revoked_count),
            }),
          ],
          ...(call.data.includes_current_session
            ? {
                warning: t("actions.account.receiptCurrentWarning"),
                tone: "warning" as const,
              }
            : {}),
        };
      },
    });
  };
  return (
    <>
      <ActionGroup canMutate={canMutate}>
        {(disabled) => (
          <TriggerButton
            variant="danger"
            disabled={disabled}
            data-action-trigger="account.revokeSessions"
            onClick={trigger}
          >
            {t("actions.trigger.account.revokeSessions")}
          </TriggerButton>
        )}
      </ActionGroup>
      {dialog ? <ReasonedActionDialog {...dialog} /> : null}
    </>
  );
}

export function BackupActionControl({
  target,
  canMutate,
  refresh,
  runtime,
}: ActionControlProps<BackupTarget>) {
  const i18n = useOpsI18n();
  const { t, formatDateTime, formatNumber } = i18n;
  const { openAction, dialog } = useActionController(refresh);

  const openVerify = () => {
    if (!canMutate) return;
    openAction<OpsBackupVerifyResponse>({
      title: t("actions.backup.verifyTitle"),
      targetLabel: t("actions.backup.verifyTarget"),
      consequence: t("actions.backup.verifyConsequence"),
      confirmLabel: t("actions.backup.verifyConfirm"),
      defaultReason: "backup_restore",
      execute: (body, options) => runtime.api.verifyBackup(body, options),
      buildReceipt: (call) => {
        const replayed = replayLine(call);
        const healthy = call.data.healthy;
        const report = call.data.report;
        return {
          replayed,
          tone: healthy ? "success" : "danger",
          title: healthy
            ? replayed
              ? t("actions.backup.receiptReplayTitle")
              : t("actions.backup.receiptHealthyTitle")
            : t("actions.backup.receiptUnhealthyTitle"),
          lines: [
            `${t("storage.verifiedAt")}: ${formatDateTime(call.data.verified_at)}`,
            t("actions.backup.receiptDigest", { digest: call.data.metadata_digest }),
            t("actions.backup.receiptCounts", {
              referenced: formatNumber(report.referenced_blobs),
              verified: formatNumber(report.verified_blobs),
              missing: formatNumber(report.missing_blobs),
              hash: formatNumber(report.hash_mismatches),
              size: formatNumber(report.size_mismatches),
            }),
          ],
          ...(healthy
            ? {}
            : { warning: t("actions.backup.receiptUnhealthyWarning") }),
        };
      },
    });
  };

  const openPlan = () => {
    if (!canMutate) return;
    openAction<OpsRestoreDrillPlanResponse>({
      title: t("actions.backup.planTitle"),
      targetLabel: t("actions.backup.planTarget"),
      consequence: t("actions.backup.planConsequence"),
      confirmLabel: t("actions.backup.planConfirm"),
      defaultReason: "backup_restore",
      execute: (body, options) => runtime.api.restoreDrillPlan(body, options),
      buildReceipt: (call) => {
        const replayed = replayLine(call);
        const plan = call.data.plan;
        const steps = plan.steps.map((step, index) => `${index + 1}. ${step}`).join(" ");
        return {
          replayed,
          title: replayed
            ? t("actions.backup.planReceiptReplayTitle")
            : t("actions.backup.planReceiptTitle"),
          lines: [
            ...(plan.uses_disposable_database_and_artifact_root
              ? [t("actions.backup.planDisposable")]
              : []),
            t("actions.backup.planSteps", { steps }),
            t("actions.backup.planChecks", {
              checks: plan.verification_checks.join(", "),
            }),
            t("actions.backup.planCli", { command: plan.cli_command_template }),
          ],
          ...(plan.requires_owner_approval
            ? { warning: t("actions.backup.planOwnerApproval") }
            : {}),
        };
      },
    });
  };

  return (
    <>
      <ActionGroup canMutate={canMutate}>
        {(disabled) => (
          <>
            <TriggerButton
              variant="secondary"
              disabled={disabled}
              data-action-trigger={`backup.verify.${target.id}`}
              onClick={openVerify}
            >
              <ShieldCheck aria-hidden="true" className="size-3" />
              {t("actions.trigger.backup.verify")}
            </TriggerButton>
            <TriggerButton
              variant="secondary"
              disabled={disabled}
              data-action-trigger={`backup.restoreDrillPlan.${target.id}`}
              onClick={openPlan}
            >
              <HardDrive aria-hidden="true" className="size-3" />
              {t("actions.trigger.backup.restoreDrillPlan")}
            </TriggerButton>
          </>
        )}
      </ActionGroup>
      {dialog ? <ReasonedActionDialog {...dialog} /> : null}
    </>
  );
}

export function UnknownActionNotice({ kind }: { kind: string }) {
  const { t } = useOpsI18n();
  return (
    <span
      role="note"
      data-slot="ops-action-unknown"
      className="inline-flex items-center gap-1 text-[11px] text-muted"
      title={`${t("common.unknown")}: ${kind}`}
    >
      <AlertTriangle aria-hidden="true" className="size-3" />
      {t("common.unknown")}
    </span>
  );
}

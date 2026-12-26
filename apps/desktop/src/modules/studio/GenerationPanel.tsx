import * as React from "react";
import { AlertTriangle, Boxes, Clock, RotateCw } from "lucide-react";
import { Badge, Button, Select, cn } from "@atrium/ui";
import { localizedError } from "./errors";
import { GenerationQueue } from "./GenerationQueue";
import { canGenerateFromBrief, generationStateBadge, shortId, writeDeniedMessage } from "./helpers";
import { useStudioI18n } from "./i18n";
import type { StudioPermissions } from "./permissions";
import type {
  DesignGenerationJobState,
  DesignGenerationJobView,
  DesignGenerationResponse,
  DesignStudyDetailView,
  DesignVariantDetailView,
} from "./types";

export interface GenerationPanelProps {
  study: DesignStudyDetailView;
  jobs: DesignGenerationJobView[];
  renderActive?: boolean;
  variants: DesignVariantDetailView[];
  permissions: StudioPermissions;
  onRetryGeneration: (jobId: string) => Promise<DesignGenerationResponse>;
  onRequestGeneration: (variantCount: 2 | 3) => Promise<DesignGenerationResponse>;
  onRunOnlyGeneration: (jobId: string, studyRevision: number, loopRevision: number) => Promise<void>;
  configureDesigner?: (() => void) | null;
}

function progressPercent(state: DesignGenerationJobState): number {
  switch (state) {
    case "queued":
      return 10;
    case "running":
      return 55;
    case "succeeded":
    case "failed":
    case "cancelled":
      return 100;
    default:
      return 0;
  }
}

/** Derives the authoritative generation state from the study snapshot and latest job. */
export function effectiveGenerationState(
  study: DesignStudyDetailView,
  latestJob: DesignGenerationJobView | undefined,
): DesignGenerationJobState | undefined {
  if (study.generation_state) return study.generation_state;
  if (latestJob) return latestJob.state;
  if (study.state === "generating") return "queued";
  if (study.state === "generation_failed") return "failed";
  return undefined;
}

export function GenerationPanel({
  study,
  jobs,
  renderActive = false,
  variants,
  permissions,
  onRetryGeneration,
  onRequestGeneration,
  onRunOnlyGeneration,
  configureDesigner,
}: GenerationPanelProps) {
  const i18n = useStudioI18n();
  const { t } = i18n;
  const [retrying, setRetrying] = React.useState(false);
  const [requesting, setRequesting] = React.useState(false);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [variantCount, setVariantCount] = React.useState<2 | 3>(3);

  const sortedJobs = React.useMemo(
    () =>
      [...jobs].sort(
        (a, b) =>
          new Date(b.created_at).getTime() - new Date(a.created_at).getTime() ||
          b.id.localeCompare(a.id),
      ),
    [jobs],
  );
  const latestJob = study.generation_job_id
    ? sortedJobs.find((job) => job.id === study.generation_job_id)
    : study.generation_failure_code ? undefined : sortedJobs[0];
  const canStart = !renderActive && canGenerateFromBrief(study, permissions) &&
    !jobs.some((job) => job.state === "queued" || job.state === "running");
  const state = canStart ? undefined : effectiveGenerationState(study, latestJob);
  if (!canStart && !state) return null;

  const failureClass = latestJob?.failure_class ?? study.generation_failure_class;
  const failureCode = latestJob?.failure_code ?? study.generation_failure_code;
  const failureMessage = latestJob?.failure_message ?? study.generation_failure_message;
  const needsDesignerModel = failureCode === "designer_model_required" ||
    (failureCode === "opencode_config_invalid" &&
      failureMessage?.includes("Managed sign-in requires an explicit provider/model"));
  const planHint = failureCode === "capture_unavailable"
    ? t("studio.captureUnavailable")
    : failureCode === "generation_payload_too_large"
    ? t("studio.generation.tooLarge")
    : failureCode === "generation_plan_invalid" || failureCode === "generation_plan_unreadable"
      ? t("studio.generation.checkPlan") : null;
  const failed = state === "failed";
  const retryable = failed && !renderActive && study.state === "generation_failed" &&
    study.generation_retryable !== false && latestJob?.state === "failed" && latestJob.retryable &&
    (!study.active_round_id || study.active_round_id === latestJob.round_id);
  const timeoutMs = failureCode === "timeout" || failureCode === "opencode_timeout"
    ? latestJob?.limits?.wall_timeout_ms : undefined;
  const timeLimit = timeoutMs && Number.isSafeInteger(timeoutMs) && timeoutMs > 0
    ? timeoutMs % 60_000 === 0
      ? `${i18n.formatNumber(timeoutMs / 60_000)} min`
      : `${i18n.formatNumber(timeoutMs / 1000)} s`
    : null;
  const snapshot = latestJob?.metadata?.availability;
  const availability = snapshot && typeof snapshot === "object" ? snapshot : null;
  const waitingFor = availability && "generation" in availability ? availability.generation : null;
  const active = state === "queued" || state === "running";
  const sourceRef = latestJob?.source_ref ?? undefined;
  const sourceCommit = latestJob?.source_commit ?? undefined;
  const isolatedRef = latestJob?.isolated_ref ?? undefined;
  const isolatedCommit = latestJob?.isolated_commit ?? undefined;
  const generationRound = latestJob?.round_id ?? study.active_round_id;
  const roundVariants = variants.filter((variant) => !generationRound || variant.round_id === generationRound);
  const variantTarget = latestJob?.variants.length ?? (roundVariants.length || 3);
  const readyCount = roundVariants.filter((variant) => variant.state === "ready").length;
  const canRequestAgain =
    !renderActive && permissions.canWriteDesign &&
    (study.state === "variants_ready" || study.state === "generation_failed");

  const handleRetry = async () => {
    if (retrying || requesting || !retryable || !latestJob) return;
    setActionError(null);
    setRetrying(true);
    try {
      await onRetryGeneration(latestJob.id);
    } catch (error) {
      setActionError(error);
    } finally {
      setRetrying(false);
    }
  };

  const handleRequest = async () => {
    if (requesting || retrying) return;
    setActionError(null);
    setRequesting(true);
    try {
      await onRequestGeneration(variantCount);
    } catch (error) {
      setActionError(error);
    } finally {
      setRequesting(false);
    }
  };

  return (
    <section
      data-generation-panel="true"
      data-generation-state={state ?? "idle"}
      role="region"
      aria-label={t("studio.generation.region")}
      className="max-h-[45vh] shrink-0 overflow-y-auto border-b border-subtle bg-panel px-2.5 py-1.5 [overflow-wrap:anywhere]"
    >
      <div className="flex flex-wrap items-center gap-1.5">
        <h3 className="inline-flex items-center gap-1 text-xs font-semibold uppercase tracking-wide text-secondary">
          <Boxes className="size-3.5" aria-hidden="true" />
          {t("studio.generation.heading")}
        </h3>
        {state ? <>
        <Badge variant={generationStateBadge(state)} data-generation-badge="true">
          {t(`studio.generation.state.${state}` as const)}
        </Badge>
        {latestJob ? (
          <span className="font-mono text-xs text-muted">
            {t("studio.generation.jobId", { id: shortId(latestJob.id, 8) })}
          </span>
        ) : null}
        <span className="text-xs text-secondary" data-generation-variant-target="true">
          {t("studio.generation.variantTarget", { count: variantTarget })}
        </span>
        {state === "succeeded" ? (
          <span className="text-xs text-secondary" data-generation-variants-ready="true">
            {t("studio.generation.variantsReady", { count: readyCount })}
          </span>
        ) : null}
        <span
          role="status"
          aria-live="polite"
          aria-atomic="true"
          data-generation-announcement="true"
          className="sr-only"
        >
          {t(`studio.generation.progress.${state}` as const)}
        </span>
        </> : null}
        <div className="ml-auto flex flex-wrap items-center gap-1.5">
          {canStart || canRequestAgain ? (
            <>
              <label htmlFor="studio-generation-variant-count" className="sr-only">
                {t("studio.generation.variantCount")}
              </label>
              <Select
                id="studio-generation-variant-count"
                aria-label={t("studio.generation.variantCount")}
                value={String(variantCount)}
                onChange={(event) =>
                  setVariantCount(event.target.value === "2" ? 2 : 3)
                }
                wrapperClassName="w-28"
                disabled={requesting || retrying}
                data-generation-variant-select="true"
              >
                <option value="2">
                  {t("studio.generation.variantCountOption", { count: 2 })}
                </option>
                <option value="3">
                  {t("studio.generation.variantCountOption", { count: 3 })}
                </option>
              </Select>
              <Button
                variant="secondary"
                size="xs"
                disabled={requesting || retrying}
                onClick={() => void handleRequest()}
                data-generation-request="true"
                className="motion-reduce:transition-none"
              >
                <RotateCw className="size-3" aria-hidden="true" />
                {requesting
                  ? t("studio.generation.requesting")
                  : t(canStart ? "studio.generation.start" : "studio.generation.request")}
              </Button>
            </>
          ) : null}
        </div>
      </div>

      <div className="mt-1 grid gap-1">
        {state ? <>
        <div
          role="progressbar"
          aria-label={t("studio.generation.progress")}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={failed ? undefined : progressPercent(state)}
          aria-valuetext={t(`studio.generation.progress.${state}` as const)}
          data-generation-progress={state}
          className="h-1.5 w-full overflow-hidden rounded-full bg-subtle"
        >
          <div
            className={cn(
              "h-full rounded-full motion-reduce:transition-none",
              failed
                ? "bg-danger"
                : state === "succeeded"
                  ? "bg-success"
                  : state === "cancelled"
                    ? "bg-muted"
                    : "bg-brand",
            )}
            style={{ width: `${progressPercent(state)}%` }}
          />
        </div>
        <p className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-secondary">
          <span className="inline-flex items-center gap-1">
            {t(`studio.generation.progress.${state}` as const)}
            {active ? (
              <Clock className="size-3 text-muted" aria-hidden="true" />
            ) : null}
          </span>
          {study.brief_approved_by ? (
            <span className="text-muted">{t("studio.generation.autoApproved")}</span>
          ) : null}
          {sourceRef ? (
            <span data-generation-source-ref="true">
              {t("studio.generation.sourceRef")}:{" "}
              <span className="font-mono text-secondary">{sourceRef}</span>
            </span>
          ) : null}
          {sourceCommit ? (
            <span data-generation-source-commit="true">
              {t("studio.generation.sourceCommit")}:{" "}
              <span className="font-mono text-secondary">{shortId(sourceCommit, 12)}</span>
            </span>
          ) : null}
          {isolatedRef ? (
            <span data-generation-isolated-ref="true">
              {t("studio.generation.isolatedRef")}:{" "}
              <span className="font-mono text-secondary">{isolatedRef}</span>
            </span>
          ) : null}
          {isolatedCommit ? (
            <span data-generation-isolated-commit="true">
              {t("studio.generation.isolatedCommit")}:{" "}
              <span className="font-mono text-secondary">{shortId(isolatedCommit, 12)}</span>
            </span>
          ) : null}
        </p>

        {state === "succeeded" ? (
          <p className="text-xs text-muted">{t("studio.generation.reviewHint")}</p>
        ) : null}
        {state === "queued" && latestJob ? (
          <GenerationQueue
            study={study}
            job={latestJob}
            canSelect={permissions.canRunOnlyGeneration}
            onSelect={onRunOnlyGeneration}
          />
        ) : null}
        {(state === "queued" || failed) && availability ? (
          <div role="status" className="text-xs text-warning">
            {waitingFor === "no_generation_worker" ? (
              <p>{t("studio.generation.noWorker")}</p>
            ) : waitingFor === "opencode_offline" ? (
              <p>{t("studio.generation.offline")}</p>
            ) : null}
            {"static_html_renderer" in availability && availability.static_html_renderer === false ? (
              <p>{t("studio.generation.noRenderer")}</p>
            ) : null}
          </div>
        ) : null}

        </> : null}
        {failed ? (
          <div
            data-generation-failure="true"
            role="alert"
            className="grid gap-1 rounded-sm border border-danger-border bg-danger-bg px-2 py-1.5 text-xs text-danger"
          >
            <span className="inline-flex items-center gap-1 font-semibold">
              <AlertTriangle className="size-3" aria-hidden="true" />
              {needsDesignerModel ? t("studio.generation.modelRequired") : t("studio.generation.failure")}
            </span>
            {failureMessage && !needsDesignerModel && !planHint && (
              <span className="whitespace-pre-wrap break-words text-secondary">{failureMessage}</span>
            )}
            {timeLimit && (
              <p className="text-secondary">
                <strong>{t("studio.generation.sessionLimit", { limit: timeLimit })}</strong>
                {canRequestAgain && <>
                  {retryable && ` ${t("studio.generation.retryLimit")}`}
                  {` ${t("studio.generation.newLimit", { action: t("studio.generation.request") })}`}
                </>}
              </p>
            )}
            <p className="text-secondary">
              {needsDesignerModel ? t(configureDesigner === null ? "studio.generation.askManager"
                : configureDesigner ? "studio.generation.editModel" : "studio.generation.setModel")
                : planHint ? planHint
                : failureClass === "configuration" ? t("studio.generation.failureConfig")
                : failureClass === "infrastructure" ? t("studio.generation.failureInfra")
                : t("studio.generation.failureTask")}
            </p>
            {needsDesignerModel && configureDesigner && (
              <Button variant="secondary" size="sm" className="justify-self-start" onClick={configureDesigner}>
                {t("studio.generation.configureDesigner")}
              </Button>
            )}
            <details className="break-words text-secondary">
              <summary className="cursor-pointer font-medium">{t("studio.generation.details")}</summary>
              <div className="mt-1 grid gap-1">
                <span>
                  {t("studio.generation.failureClass")}:{" "}
                  <span className="font-mono" data-generation-failure-class={failureClass ?? "unknown"}>
                    {failureClass ?? "—"}
                  </span>
                </span>
                {failureCode && (
                  <span>
                    {t("studio.generation.failureCode")}:{" "}
                    <span className="font-mono">{failureCode}</span>
                  </span>
                )}
                {failureMessage && (needsDesignerModel || planHint) && (
                  <span className="whitespace-pre-wrap">{failureMessage}</span>
                )}
              </div>
            </details>
            <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
              {retryable ? (
                permissions.canWriteDesign ? (
                  <Button
                    variant="secondary"
                    size="xs"
                    disabled={retrying || requesting}
                    onClick={() => void handleRetry()}
                    data-generation-retry="true"
                    className="motion-reduce:transition-none"
                  >
                    <RotateCw className="size-3" aria-hidden="true" />
                    {retrying
                      ? t("studio.generation.retrying")
                      : t("studio.generation.retry")}
                  </Button>
                ) : (
                  <span className="text-secondary">
                    {writeDeniedMessage(i18n, permissions.writeDeniedReason)}
                  </span>
                )
              ) : !needsDesignerModel && (
                <span className="text-secondary" data-generation-retry-unavailable="true">
                  {t("studio.generation.retryNotAvailable")}
                </span>
              )}
            </div>
            {actionError ? (
              <span role="alert" className="text-danger">
                {localizedError(i18n, actionError)}
              </span>
            ) : null}
          </div>
        ) : actionError ? (
          <p role="alert" className="text-xs text-danger">
            {t("studio.generation.requestError")} {localizedError(i18n, actionError)}
          </p>
        ) : null}
      </div>
    </section>
  );
}

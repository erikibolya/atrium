import * as React from "react";
import { AlertTriangle, Boxes, Clock, PlayCircle, RotateCw } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Select,
  cn,
} from "@atrium/ui";
import { localizedError } from "./errors";
import {
  adapterLabel,
  jobStateBadge,
  shortId,
  writeDeniedMessage,
} from "./helpers";
import { useStudioI18n } from "./i18n";
import { useJobKey } from "./useJobKey";
import type { StudioPermissions } from "./permissions";
import type {
  DesignRenderJobView,
  DesignRoundView,
  DesignStudyDetailView,
  RenderVariantRequest,
  RendererAdapter,
  RequestDesignRenderResponse,
  StudioApi,
} from "./types";
import { VIEWPORT_OPTIONS } from "./VariantStage";
import type { RenderViewportId } from "./BriefPanel";

export interface RenderPanelProps {
  api: StudioApi;
  projectId: string;
  studyId: string;
  study: DesignStudyDetailView;
  availability?: DesignStudyDetailView["render_availability"];
  rounds: DesignRoundView[];
  jobs: DesignRenderJobView[];
  permissions: StudioPermissions;
  defaultBranch?: string;
  renderViewports: RenderViewportId[];
  onRenderViewportsChange: (viewports: RenderViewportId[]) => void;
  onRenderQueued: (response: RequestDesignRenderResponse) => void;
  onRenderRetried: (response: RequestDesignRenderResponse) => void;
}

const ADAPTERS: RendererAdapter[] = ["static-html", "playwright-web", "blazor-static"];

function progressPercent(state: DesignRenderJobView["state"]): number {
  switch (state) {
    case "queued":
      return 10;
    case "running":
      return 55;
    case "succeeded":
      return 100;
    case "failed":
    case "cancelled":
      return 100;
    default:
      return 0;
  }
}

export function RenderPanel({
  api,
  projectId,
  studyId,
  study,
  availability = study.render_availability,
  rounds,
  jobs,
  permissions,
  defaultBranch,
  renderViewports,
  onRenderViewportsChange,
  onRenderQueued,
  onRenderRetried,
}: RenderPanelProps) {
  const i18n = useStudioI18n();
  const { t } = i18n;
  const [requestRevision, setRequestRevision] = React.useState<number | null>(null);
  const jobKey = useJobKey();
  const [adapter, setAdapter] = React.useState<RendererAdapter>("static-html");
  const [sourceRef, setSourceRef] = React.useState(defaultBranch ?? "dev");
  const [sourceCommit, setSourceCommit] = React.useState("");
  const [requesting, setRequesting] = React.useState(false);
  const [requestError, setRequestError] = React.useState<unknown>(null);
  const [validationError, setValidationError] = React.useState<string | null>(null);
  const [retryingId, setRetryingId] = React.useState<string | null>(null);
  const [retryError, setRetryError] = React.useState<unknown>(null);

  const sortedJobs = React.useMemo(
    () =>
      [...jobs].sort(
        (a, b) =>
          new Date(b.created_at).getTime() - new Date(a.created_at).getTime() ||
          b.id.localeCompare(a.id),
      ),
    [jobs],
  );
  const latestJob = sortedJobs[0];
  const activeJob = sortedJobs.find((job) => job.state === "queued" || job.state === "running");
  const briefApproved = Boolean(study.brief_approved_by && study.brief_approved_at && study.brief?.trim());
  const activeRound = rounds.find(round => round.id === study.active_round_id);
  const requestAllowed = briefApproved && !activeJob && Boolean(activeRound) &&
    activeRound?.state !== "ready" && activeRound?.state !== "superseded" &&
    (study.state === "brief_approved" || study.state === "generating" || study.state === "revision_requested");
  const retryAllowed = requestAllowed && study.state === "brief_approved" &&
    latestJob?.state === "failed" && latestJob.retryable && latestJob.round_id === activeRound?.id &&
    activeRound?.state === "failed" && activeRound.brief_snapshot === study.brief;
  const generating = study.state === "generating" || study.generation_state === "queued" ||
    study.generation_state === "running";
  const renderBarrier = (target: RendererAdapter) => {
    if (!availability) return null;
    if (availability.gate) return t(`studio.render.gate.${availability.gate}` as const);
    return availability.adapters.includes(target)
      ? null
      : t("studio.render.unavailable", { adapter: adapterLabel(target) });
  };
  const requestBarrier = requestRevision !== null && requestRevision !== study.revision
    ? t("studio.render.changed") : renderBarrier(adapter);
  const jobBarrier = latestJob && renderBarrier(latestJob.adapter);
  const progress = latestJob?.state === "queued" && jobBarrier
    ? jobBarrier
    : latestJob && t(`studio.render.progress.${latestJob.state}` as const);

  const openRequestDialog = () => {
    setSourceRef(defaultBranch ?? "dev");
    setSourceCommit("");
    setAdapter("static-html");
    setValidationError(null);
    setRequestError(null);
    setRequestRevision(study.revision);
  };

  const toggleViewport = (id: RenderViewportId) => {
    if (renderViewports.includes(id)) {
      onRenderViewportsChange(renderViewports.filter((candidate) => candidate !== id));
    } else {
      onRenderViewportsChange([...renderViewports, id]);
    }
  };

  const buildVariants = (): RenderVariantRequest[] =>
    VIEWPORT_OPTIONS.filter((option) => renderViewports.includes(option.id)).map((option) => {
      const name =
        option.id === "desktop"
          ? t("studio.viewport.desktop")
          : option.id === "tablet"
            ? t("studio.viewport.tablet")
            : t("studio.viewport.phone");
      return {
        id: option.id,
        name: `${name} ${option.width}`,
        viewport: { width: option.width, height: option.height, device_scale_factor: 1 },
        route: "/",
      };
    });

  const submitRequest = async () => {
    if (requesting || retryingId || requestBarrier || !requestAllowed || !permissions.canWriteDesign) return;
    const variants = buildVariants();
    if (variants.length === 0) {
      setValidationError(t("studio.brief.viewportsRequired"));
      return;
    }
    const commit = sourceCommit.trim();
    const ref = sourceRef.trim();
    if (!commit && !ref) {
      setValidationError(t("studio.render.sourceHint"));
      return;
    }
    setValidationError(null);
    setRequestError(null);
    setRequesting(true);
    try {
      const input = {
        adapter, adapter_config: {}, variants,
        ...(commit ? { source_commit: commit } : {}),
        ...(ref ? { source_ref: ref } : {}),
      };
      const response = await api.requestRender(projectId, studyId, input, study.revision,
        jobKey(projectId, studyId, study.revision, input));
      onRenderQueued(response);
      setRequestRevision(null);
    } catch (error) {
      setRequestError(error);
    } finally {
      setRequesting(false);
    }
  };

  const retryJob = async (job: DesignRenderJobView) => {
    if (retryingId || requesting || !retryAllowed || renderBarrier(job.adapter) || !permissions.canWriteDesign) return;
    setRetryError(null);
    setRetryingId(job.id);
    try {
      const response = await api.retryRender(projectId, studyId, job.id, study.revision,
        jobKey(projectId, studyId, study.revision, job.id));
      onRenderRetried(response);
    } catch (error) {
      setRetryError(error);
    } finally {
      setRetryingId(null);
    }
  };

  return (
    <div data-render-panel="true" className="grid gap-3">
      <section className="grid gap-1.5">
        <div className="flex items-center justify-between gap-2">
          <h3 className="inline-flex items-center gap-1 text-sm font-semibold text-primary">
            <Boxes className="size-3.5" aria-hidden="true" />
            {t("studio.render.heading")}
          </h3>
          {permissions.canWriteDesign ? (
            <Button
              variant="secondary"
              size="xs"
              onClick={openRequestDialog}
              disabled={!requestAllowed || Boolean(retryingId) || requesting}
              data-render-request="true"
              title={!briefApproved ? t("studio.render.noBriefApproved") : undefined}
              className="motion-reduce:transition-none"
            >
              <PlayCircle className="size-3" aria-hidden="true" />
              {t("studio.render.request")}
            </Button>
          ) : null}
        </div>
        {!briefApproved ? (
          <p className="text-xs text-muted">{t("studio.render.noBriefApproved")}</p>
        ) : !requestAllowed && !activeJob ? (
          <p className="text-xs text-muted">{t("studio.render.inactive")}</p>
        ) : null}
        {!permissions.canWriteDesign ? (
          <p className="rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-xs text-secondary">
            {writeDeniedMessage(i18n, permissions.writeDeniedReason)}
          </p>
        ) : null}
      </section>

      {latestJob ? (
        <section className="grid gap-1.5" aria-label={t("studio.render.latest")}>
          <h4 className="text-xs font-semibold text-secondary">
            {t("studio.render.latest")}
          </h4>
          <div
            data-render-job={latestJob.id}
            data-job-state={latestJob.state}
            className="grid gap-1.5 rounded-sm border border-subtle bg-panel-raised p-2"
          >
            <div className="flex flex-wrap items-center gap-1.5">
              <Badge variant={jobStateBadge(latestJob.state)} data-job-badge="true">
                {t(`studio.job.state.${latestJob.state}` as const)}
              </Badge>
              <span className="font-mono text-xs text-muted">
                {t("studio.render.jobId", { id: shortId(latestJob.id, 8) })}
              </span>
              <Badge variant="outline">{adapterLabel(latestJob.adapter)}</Badge>
              {latestJob.source_ref ? (
                <span className="font-mono text-xs text-muted">
                  {t("studio.render.sourceRefLabel", { ref: latestJob.source_ref })}
                </span>
              ) : null}
              {latestJob.source_commit ? (
                <span className="font-mono text-xs text-muted">
                  {shortId(latestJob.source_commit, 12)}
                </span>
              ) : null}
            </div>
            <div className="grid gap-1">
              <div
                role="progressbar"
                aria-label={t("studio.render.progress")}
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={latestJob.state === "failed" ? undefined : progressPercent(latestJob.state)}
                aria-valuetext={progress}
                data-render-progress={latestJob.state}
                className="h-1.5 w-full overflow-hidden rounded-full bg-subtle"
              >
                <div
                  className={cn(
                    "h-full rounded-full motion-reduce:transition-none",
                    latestJob.state === "failed"
                      ? "bg-danger"
                      : latestJob.state === "succeeded"
                        ? "bg-success"
                        : latestJob.state === "cancelled"
                          ? "bg-muted"
                          : "bg-brand",
                  )}
                  style={{ width: `${progressPercent(latestJob.state)}%` }}
                />
              </div>
              <p className="text-xs text-secondary">
                {progress}
                {latestJob.state === "running" || latestJob.state === "queued" ? (
                  <Clock className="ml-1 inline size-3 text-muted" aria-hidden="true" />
                ) : null}
              </p>
            </div>
            <dl className="grid grid-cols-[auto_1fr] gap-x-2 gap-y-0.5 text-xs">
              <dt className="text-muted">{t("studio.render.attempts")}</dt>
              <dd className="font-mono text-secondary">
                {t("studio.render.attemptsValue", {
                  attempt: latestJob.attempt,
                  infra: latestJob.infrastructure_attempts,
                  task: latestJob.task_attempts,
                })}
              </dd>
              <dt className="text-muted">{t("studio.render.created")}</dt>
              <dd className="text-secondary">{i18n.formatDate(latestJob.created_at)}</dd>
              {latestJob.started_at ? (
                <>
                  <dt className="text-muted">{t("studio.render.started")}</dt>
                  <dd className="text-secondary">{i18n.formatDate(latestJob.started_at)}</dd>
                </>
              ) : null}
              {latestJob.finished_at ? (
                <>
                  <dt className="text-muted">{t("studio.render.finished")}</dt>
                  <dd className="text-secondary">{i18n.formatDate(latestJob.finished_at)}</dd>
                </>
              ) : null}
            </dl>
            {latestJob.artifact_refs.length > 0 ? (
              <p className="text-xs text-secondary">
                {t("studio.render.artifacts", { count: latestJob.artifact_refs.length })}
              </p>
            ) : null}
            {latestJob.warnings.length > 0 ? (
              <div
                data-render-warnings="true"
                className="rounded-sm border border-warning-border bg-warning-bg px-2 py-1 text-sm text-warning"
              >
                <span className="font-semibold">{t("studio.render.warnings")}:</span>{" "}
                {latestJob.warnings.join(" · ")}
              </div>
            ) : null}
            {latestJob.state === "failed" ? (
              <div
                data-render-failure="true"
                role="alert"
                className="grid gap-1 rounded-sm border border-danger-border bg-danger-bg px-2 py-1.5 text-sm text-danger"
              >
                <span className="inline-flex items-center gap-1 font-semibold">
                  <AlertTriangle className="size-3" aria-hidden="true" />
                  {t("studio.render.failure")}
                </span>
                <span>
                  {t("studio.render.failureClass")}:{" "}
                  <span className="font-mono" data-failure-class={latestJob.failure_class ?? "unknown"}>
                    {latestJob.failure_class ?? "—"}
                  </span>
                </span>
                {latestJob.failure_code ? (
                  <span>
                    {t("studio.render.failureCode")}:{" "}
                    <span className="font-mono">{latestJob.failure_code}</span>
                  </span>
                ) : null}
                {latestJob.failure_code === "sandbox_unavailable" ? (
                  <span>{t("studio.render.sandbox")}</span>
                ) : latestJob.failure_message && latestJob.failure_code !== "capture_unavailable" ? (
                  <span className="whitespace-pre-wrap break-words text-secondary">
                    {latestJob.failure_message}
                  </span>
                ) : null}
                <span className="text-secondary">
                  {latestJob.failure_code === "capture_unavailable" ? t("studio.captureUnavailable")
                    : latestJob.failure_class === "configuration" ? t("studio.render.failureConfig")
                    : latestJob.failure_class === "infrastructure" ? t("studio.render.failureInfra")
                    : t("studio.render.failureTask")}
                </span>
                {retryAllowed && jobBarrier ? <span>{jobBarrier}</span> : null}
                <div className="flex items-center gap-1.5 pt-0.5">
                  {retryAllowed ? (
                    permissions.canWriteDesign ? (
                      <Button
                        variant="secondary"
                        size="xs"
                        disabled={requesting || retryingId === latestJob.id || Boolean(jobBarrier)}
                        onClick={() => void retryJob(latestJob)}
                        data-render-retry="true"
                        className="motion-reduce:transition-none"
                      >
                        <RotateCw className="size-3" aria-hidden="true" />
                        {retryingId === latestJob.id
                          ? t("studio.render.retrying")
                          : t("studio.render.retry")}
                      </Button>
                    ) : (
                      <span className="text-secondary">
                        {writeDeniedMessage(i18n, permissions.writeDeniedReason)}
                      </span>
                    )
                  ) : (
                    <span className="text-secondary">{t("studio.render.retryNotAvailable")}</span>
                  )}
                </div>
                {retryError ? (
                  <span role="alert" className="text-danger">
                    {t("studio.render.retryError")} {localizedError(i18n, retryError)}
                  </span>
                ) : null}
              </div>
            ) : null}
          </div>
        </section>
      ) : (
        <p className="rounded-sm border border-dashed border-default bg-panel-raised px-2 py-1.5 text-xs text-muted">
          {t("studio.render.none")}
        </p>
      )}

      {sortedJobs.length > 1 ? (
        <section className="grid gap-1" data-render-history="true">
          <h4 className="text-xs font-semibold text-secondary">
            {t("studio.render.history")}
          </h4>
          <ul className="grid gap-1">
            {sortedJobs.slice(1).map((job) => (
              <li
                key={job.id}
                data-render-job-history={job.id}
                className="flex items-center justify-between gap-1 rounded-sm border border-subtle bg-panel px-2 py-1 text-xs"
              >
                <span className="inline-flex items-center gap-1 text-secondary">
                  <Badge variant={jobStateBadge(job.state)}>
                    {t(`studio.job.state.${job.state}` as const)}
                  </Badge>
                  <span className="font-mono text-muted">{shortId(job.id, 8)}</span>
                  <span className="text-muted">{adapterLabel(job.adapter)}</span>
                </span>
                <span className="text-muted">{i18n.formatDate(job.created_at)}</span>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {rounds.length === 0 ? <p className="text-xs text-muted">{t("studio.study.noRounds")}</p> : null}

      <Dialog open={requestRevision !== null} onOpenChange={open => { if (!open && !requesting) setRequestRevision(null); }}>
        <DialogContent className="max-h-[90vh] max-w-lg overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{t("studio.render.requestTitle")}</DialogTitle>
            <DialogDescription>{t("studio.render.requestDesc")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            {generating ? (
              <p className="text-sm text-warning">{t("studio.render.replacesGeneration")}</p>
            ) : null}
            <label className="grid gap-1 text-xs text-secondary" htmlFor="studio-render-adapter">
              {t("studio.render.adapter")}
              <Select
                id="studio-render-adapter"
                value={adapter}
                onChange={(event) => setAdapter(event.target.value as RendererAdapter)}
              >
                {ADAPTERS.map((option) => (
                  <option key={option} value={option}>
                    {option}
                  </option>
                ))}
              </Select>
            </label>
            {requestBarrier ? <p role="status" className="text-sm text-warning">{requestBarrier}</p> : null}
            <div className="grid grid-cols-2 gap-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="studio-render-ref">
                {t("studio.render.sourceRef")}
                <Input
                  id="studio-render-ref"
                  value={sourceRef}
                  onChange={(event) => setSourceRef(event.target.value)}
                  placeholder={defaultBranch ?? "dev"}
                  maxLength={256}
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="studio-render-commit">
                {t("studio.render.sourceCommit")}
                <Input
                  id="studio-render-commit"
                  value={sourceCommit}
                  onChange={(event) => setSourceCommit(event.target.value)}
                  maxLength={128}
                  className="font-mono"
                />
              </label>
            </div>
            <p className="text-xs text-muted">{t("studio.render.sourceHint")}</p>
            <fieldset className="grid gap-1">
              <legend className="text-xs text-secondary">{t("studio.render.variants")}</legend>
              <p className="text-xs text-muted">{t("studio.render.variantsHint")}</p>
              <div className="flex flex-wrap gap-1.5">
                {VIEWPORT_OPTIONS.map((option) => {
                  const name =
                    option.id === "desktop"
                      ? t("studio.viewport.desktop")
                      : option.id === "tablet"
                        ? t("studio.viewport.tablet")
                        : t("studio.viewport.phone");
                  return (
                    <label
                      key={option.id}
                      className="inline-flex items-center gap-1.5 rounded-sm border border-subtle bg-panel px-1.5 py-1 text-xs text-secondary"
                    >
                      <input
                        type="checkbox"
                        checked={renderViewports.includes(option.id)}
                        onChange={() => toggleViewport(option.id)}
                        aria-label={t("studio.brief.viewportOption", {
                          name,
                          width: option.width,
                          height: option.height,
                        })}
                        data-render-viewport={option.id}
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
            </fieldset>
            {validationError ? (
              <p role="alert" className="text-xs text-danger">
                {validationError}
              </p>
            ) : null}
            {requestError ? (
              <p role="alert" className="text-xs text-danger">
                {t("studio.render.error")} {localizedError(i18n, requestError)}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button
              variant="secondary"
              onClick={() => setRequestRevision(null)}
              disabled={requesting}
              className="motion-reduce:transition-none"
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={() => void submitRequest()}
              disabled={requesting || Boolean(retryingId) || Boolean(requestBarrier) || !requestAllowed || !permissions.canWriteDesign}
              className="motion-reduce:transition-none"
            >
              {requesting ? t("studio.render.requesting") : t("studio.render.requestSubmit")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}

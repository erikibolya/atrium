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
  const [requestOpen, setRequestOpen] = React.useState(false);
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
  const briefApproved =
    Boolean(study.brief_approved_by) && Boolean(study.brief && study.brief.trim());

  const openRequestDialog = () => {
    setSourceRef(defaultBranch ?? "dev");
    setSourceCommit("");
    setAdapter("static-html");
    setValidationError(null);
    setRequestError(null);
    setRequestOpen(true);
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
    if (requesting) return;
    setValidationError(null);
    setRequestError(null);
    setRequesting(true);
    try {
      const response = await api.requestRender(
        projectId,
        studyId,
        {
          adapter,
          adapter_config: {},
          variants,
          ...(commit ? { source_commit: commit } : {}),
          ...(ref ? { source_ref: ref } : {}),
        },
        study.revision,
      );
      onRenderQueued(response);
      setRequestOpen(false);
    } catch (error) {
      setRequestError(error);
    } finally {
      setRequesting(false);
    }
  };

  const retryJob = async (job: DesignRenderJobView) => {
    if (retryingId) return;
    setRetryError(null);
    setRetryingId(job.id);
    try {
      const response = await api.retryRender(projectId, studyId, job.id, study.revision);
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
          <h3 className="inline-flex items-center gap-1 text-[11px] font-semibold uppercase tracking-wide text-secondary">
            <Boxes className="size-3.5" aria-hidden="true" />
            {t("studio.render.heading")}
          </h3>
          {permissions.canWriteDesign ? (
            <Button
              variant="secondary"
              size="xs"
              onClick={openRequestDialog}
              disabled={!briefApproved || Boolean(activeJob)}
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
          <p className="text-[10px] text-muted">{t("studio.render.noBriefApproved")}</p>
        ) : null}
        {!permissions.canWriteDesign ? (
          <p className="rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-[10px] text-secondary">
            {writeDeniedMessage(i18n, permissions.writeDeniedReason)}
          </p>
        ) : null}
      </section>

      {latestJob ? (
        <section className="grid gap-1.5" aria-label={t("studio.render.latest")}>
          <h4 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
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
              <span className="font-mono text-[10px] text-muted">
                {t("studio.render.jobId", { id: shortId(latestJob.id, 8) })}
              </span>
              <Badge variant="outline">{adapterLabel(latestJob.adapter)}</Badge>
              {latestJob.source_ref ? (
                <span className="font-mono text-[10px] text-muted">
                  {t("studio.render.sourceRefLabel", { ref: latestJob.source_ref })}
                </span>
              ) : null}
              {latestJob.source_commit ? (
                <span className="font-mono text-[10px] text-muted">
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
                aria-valuetext={t(`studio.render.progress.${latestJob.state}` as const)}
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
              <p className="text-[10px] text-secondary">
                {t(`studio.render.progress.${latestJob.state}` as const)}
                {latestJob.state === "running" || latestJob.state === "queued" ? (
                  <Clock className="ml-1 inline size-3 text-muted" aria-hidden="true" />
                ) : null}
              </p>
            </div>
            <dl className="grid grid-cols-[auto_1fr] gap-x-2 gap-y-0.5 text-[10px]">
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
              <p className="text-[10px] text-secondary">
                {t("studio.render.artifacts", { count: latestJob.artifact_refs.length })}
              </p>
            ) : null}
            {latestJob.warnings.length > 0 ? (
              <div
                data-render-warnings="true"
                className="rounded-sm border border-warning-border bg-warning-bg px-2 py-1 text-[10px] text-warning"
              >
                <span className="font-semibold">{t("studio.render.warnings")}:</span>{" "}
                {latestJob.warnings.join(" · ")}
              </div>
            ) : null}
            {latestJob.state === "failed" ? (
              <div
                data-render-failure="true"
                role="alert"
                className="grid gap-1 rounded-sm border border-danger-border bg-danger-bg px-2 py-1.5 text-[10px] text-danger"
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
                {latestJob.failure_message ? (
                  <span className="whitespace-pre-wrap break-words text-secondary">
                    {latestJob.failure_message}
                  </span>
                ) : null}
                <span className="text-secondary">
                  {latestJob.failure_class === "infrastructure"
                    ? t("studio.render.failureInfra")
                    : t("studio.render.failureTask")}
                </span>
                <div className="flex items-center gap-1.5 pt-0.5">
                  {latestJob.retryable ? (
                    permissions.canWriteDesign ? (
                      <Button
                        variant="secondary"
                        size="xs"
                        disabled={retryingId === latestJob.id}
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
          <h4 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
            {t("studio.render.history")}
          </h4>
          <ul className="grid gap-1">
            {sortedJobs.slice(1).map((job) => (
              <li
                key={job.id}
                data-render-job-history={job.id}
                className="flex items-center justify-between gap-1 rounded-sm border border-subtle bg-panel px-2 py-1 text-[10px]"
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

      {rounds.length === 0 ? <p className="text-[10px] text-muted">{t("studio.study.noRounds")}</p> : null}

      <Dialog open={requestOpen} onOpenChange={setRequestOpen}>
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>{t("studio.render.requestTitle")}</DialogTitle>
            <DialogDescription>{t("studio.render.requestDesc")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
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
            <p className="text-[10px] text-muted">{t("studio.render.sourceHint")}</p>
            <fieldset className="grid gap-1">
              <legend className="text-xs text-secondary">{t("studio.render.variants")}</legend>
              <p className="text-[10px] text-muted">{t("studio.render.variantsHint")}</p>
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
                      className="inline-flex items-center gap-1.5 rounded-sm border border-subtle bg-panel px-1.5 py-1 text-[11px] text-secondary"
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
                      <span className="font-mono text-[10px] text-muted">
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
              onClick={() => setRequestOpen(false)}
              disabled={requesting}
              className="motion-reduce:transition-none"
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={() => void submitRequest()}
              disabled={requesting}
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

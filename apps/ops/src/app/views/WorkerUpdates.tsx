import * as React from "react";
import { RefreshCw, ShieldCheck } from "lucide-react";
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
  Textarea,
} from "@atrium/ui";
import { generateIdempotencyKey, OpsApiError } from "../../lib/api";
import { useOpsI18n } from "../../lib/i18n";
import type { OpsPermissions } from "../../lib/permissions";
import type {
  AbandonUpdateRequest,
  OpsActionCall,
  RendererAdapterName,
  ScheduleUpdateResponse,
  SignedUpdateManifest,
  StaleBuildSnapshot,
  UpdateJobView,
  UpdateManifest,
  WorkerHealthView,
} from "../../lib/types";
import { useOpsQuery } from "../../lib/use-query";
import {
  containsSecretMaterial,
  normalizeSha256,
  normalizeWireTimestamp,
  ParityError,
} from "../parity";
import { EmptyState, ErrorOrLoading, KeyValue, OpsPanel, StateBadge, statusLabel } from "../components";
import type { OpsViewProps } from "../view-types";

type Api = OpsViewProps["api"];
type AuthHandler = (error: unknown) => boolean;

const RENDERER_ADAPTERS: RendererAdapterName[] = [
  "static-html",
  "playwright-web",
  "blazor-static",
];

interface RendererFormValues {
  adapterVersion: string;
  protocols: string;
  artifactUrl: string;
  sha256: string;
  size: string;
}

interface DependencyFormValues {
  name: string;
  version: string;
  artifactUrl: string;
  sha256: string;
  size: string;
}

function emptyRendererField(): RendererFormValues {
  return { adapterVersion: "", protocols: "1", artifactUrl: "", sha256: "", size: "" };
}

function emptyDependencyField(): DependencyFormValues {
  return {
    name: "runtime-deps",
    version: "",
    artifactUrl: "",
    sha256: "",
    size: "",
  };
}

function parseProtocols(raw: string): number[] {
  const parts = raw
    .split(/[\s,]+/)
    .map((part) => part.trim())
    .filter(Boolean)
    .map((part) => Number(part));
  if (parts.length === 0 || parts.some((part) => !Number.isInteger(part) || part <= 0)) {
    return [1];
  }
  return Array.from(new Set(parts));
}

function parseOptionalSize(raw: string, fallback: number): number {
  const trimmed = raw.trim();
  if (!trimmed) return fallback;
  if (!/^\d+$/.test(trimmed)) return fallback;
  const value = Number(trimmed);
  return Number.isSafeInteger(value) && value > 0 ? value : fallback;
}

function parseManifestJson(raw: string): SignedUpdateManifest {
  const parsed: unknown = JSON.parse(raw);
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    throw new Error("manifest_shape");
  }
  const record = parsed as Record<string, unknown>;
  if (
    typeof record.signing_key_id !== "string" ||
    typeof record.signature !== "string" ||
    typeof record.manifest !== "object" ||
    record.manifest === null ||
    Array.isArray(record.manifest)
  ) {
    throw new Error("manifest_shape");
  }
  return parsed as SignedUpdateManifest;
}

export function WorkerUpdatesPanel({
  api,
  refreshKey,
  onAuthError,
  permissions,
  workers,
  jobsQuery,
  staleQuery,
  staleSnapshot,
  refreshingStale,
  staleActionError,
  onRefreshStale,
  onInspectJob,
}: {
  api: Api;
  refreshKey: number;
  onAuthError: AuthHandler;
  permissions: OpsPermissions;
  workers: WorkerHealthView[];
  jobsQuery: ReturnType<typeof useOpsQuery<{ items: UpdateJobView[] }>>;
  staleQuery: ReturnType<typeof useOpsQuery<StaleBuildSnapshot>>;
  staleSnapshot?: StaleBuildSnapshot;
  refreshingStale: boolean;
  staleActionError: unknown;
  onRefreshStale: () => void;
  onInspectJob: (job: UpdateJobView) => void;
}) {
  const i18n = useOpsI18n();
  const { t, formatDateTime } = i18n;
  void api;
  void refreshKey;
  void onAuthError;
  void workers;
  const snapshot = staleSnapshot ?? staleQuery.data;
  return (
    <OpsPanel
      data-testid="worker-updates"
      title={t("workers.updates.title")}
      icon={<ShieldCheck aria-hidden="true" />}
      bodyClassName="p-2"
    >
      <div className="grid gap-3">
        <section aria-label={t("workers.updates.staleTitle")} className="grid gap-1.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="m-0 text-[11px] font-semibold uppercase tracking-wide text-secondary">
              {t("workers.updates.staleTitle")}
            </h2>
            <Button
              type="button"
              variant="secondary"
              size="xs"
              disabled={!permissions.canManageUpdates || refreshingStale}
              title={!permissions.canManageUpdates ? t("access.locked.scope") : undefined}
              onClick={onRefreshStale}
            >
              <RefreshCw
                aria-hidden="true"
                className={refreshingStale ? "size-3 animate-spin" : "size-3"}
              />
              {refreshingStale
                ? t("workers.updates.staleRefreshing")
                : t("workers.updates.staleRefresh")}
            </Button>
          </div>
          <ParityError error={staleActionError} />
          {staleQuery.loading ? (
            <div role="status" className="text-xs text-secondary">
              {t("workers.updates.staleLoading")}
            </div>
          ) : staleQuery.error ? (
            <div className="grid gap-1">
              <ParityError error={staleQuery.error} />
              <div>
                <Button type="button" variant="secondary" size="xs" onClick={staleQuery.reload}>
                  {t("app.retry")}
                </Button>
              </div>
            </div>
          ) : snapshot ? (
            <>
              <dl className="m-0 grid grid-cols-1 gap-x-4 sm:grid-cols-2">
                <KeyValue label={t("workers.updates.expectedVersion")} mono>
                  {snapshot.expected_version ?? t("common.none")}
                </KeyValue>
                <KeyValue label={t("workers.expectedCommit")} mono>
                  {snapshot.expected_commit ?? t("common.none")}
                </KeyValue>
                <KeyValue label={t("workers.updates.expectedRenderers")}>
                  {snapshot.expected_renderers.length > 0
                    ? snapshot.expected_renderers
                        .map(
                          (renderer) =>
                            `${renderer.name} ${renderer.adapter_version} (protocol ${renderer.protocol_versions.join(",")})`,
                        )
                        .join(", ")
                    : t("common.none")}
                </KeyValue>
              </dl>
              {snapshot.workers.length === 0 ? (
                <EmptyState message={t("workers.updates.staleEmpty")} />
              ) : (
                <div className="overflow-auto">
                  <table data-slot="ops-table" aria-label={t("workers.updates.staleTitle")}>
                    <thead>
                      <tr>
                        <th>{t("workers.updates.worker")}</th>
                        <th>{t("workers.updates.reported")}</th>
                        <th>{t("workers.updates.buildStatus")}</th>
                        <th>{t("workers.updates.rendererStatus")}</th>
                        <th>{t("workers.staleBuild")}</th>
                        <th>{t("workers.staleRenderer")}</th>
                        <th>{t("workers.designRenderAllowed")}</th>
                        <th>{t("workers.reasons")}</th>
                        <th>{t("workers.updates.evaluatedAt")}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {snapshot.workers.map((worker) => (
                        <tr key={worker.worker_id}>
                          <td className="text-[11px]">
                            {`${worker.name} (${worker.worker_id})`}
                          </td>
                          <td className="font-mono text-[10px]">
                            {`${worker.reported_version} / ${worker.reported_build_commit}`}
                          </td>
                          <td>
                            <StateBadge
                              state={worker.build_status === "stale" ? "warning" : "normal"}
                              label={t(`workers.updates.freshness.${worker.build_status}`)}
                            />
                          </td>
                          <td>
                            <StateBadge
                              state={worker.renderer_status === "stale" ? "warning" : "normal"}
                              label={t(`workers.updates.freshness.${worker.renderer_status}`)}
                            />
                          </td>
                          <td>{worker.stale_build ? t("common.yes") : t("common.no")}</td>
                          <td>{worker.stale_renderer ? t("common.yes") : t("common.no")}</td>
                          <td>
                            {worker.design_render_allowed ? t("common.yes") : t("common.no")}
                          </td>
                          <td className="max-w-64 text-[10px]">
                            {worker.reasons.length > 0
                              ? worker.reasons.map((reason) => reason.code).join(", ")
                              : t("common.none")}
                          </td>
                          <td className="whitespace-nowrap text-[11px]">
                            {formatDateTime(worker.evaluated_at)}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </>
          ) : null}
        </section>

        <section aria-label={t("workers.updates.jobs")} className="grid gap-1.5">
          <h2 className="m-0 text-[11px] font-semibold uppercase tracking-wide text-secondary">
            {t("workers.updates.jobs")}
          </h2>
          <ErrorOrLoading
            loading={jobsQuery.loading}
            error={jobsQuery.error}
            onRetry={jobsQuery.reload}
            loadingLabel={t("workers.updates.loading")}
          >
            {(jobsQuery.data?.items ?? []).length === 0 ? (
              <EmptyState message={t("workers.updates.empty")} />
            ) : (
              <div className="overflow-auto">
                <table data-slot="ops-table" aria-label={t("workers.updates.jobs")}>
                  <thead>
                    <tr>
                      <th>{t("workers.updates.jobId")}</th>
                      <th>{t("workers.updates.worker")}</th>
                      <th>{t("workers.updates.status")}</th>
                      <th>{t("workers.updates.target")}</th>
                      <th>{t("workers.expectedCommit")}</th>
                      <th>{t("workers.updates.signingKey")}</th>
                      <th>{t("workers.updates.attempt")}</th>
                      <th>{t("workers.updates.created")}</th>
                      <th>{t("common.actions")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {(jobsQuery.data?.items ?? []).map((job) => (
                      <tr key={job.job_id} data-job-id={job.job_id}>
                        <td className="font-mono text-[10px]">{job.job_id}</td>
                        <td className="font-mono text-[10px]">{job.worker_id}</td>
                        <td>
                          <StateBadge
                            state={job.status}
                            label={statusLabel(t, job.status)}
                          />
                        </td>
                        <td className="font-mono text-[11px]">{job.target_version}</td>
                        <td className="font-mono text-[10px]">{job.expected_commit}</td>
                        <td className="font-mono text-[10px]">{job.signing_key_id}</td>
                        <td>{job.attempt}</td>
                        <td className="whitespace-nowrap text-[11px]">
                          {formatDateTime(job.created_at)}
                        </td>
                        <td>
                          <Button
                            type="button"
                            variant="secondary"
                            size="xs"
                            aria-label={`${t("workers.updates.inspect")}: ${job.job_id}`}
                            onClick={() => onInspectJob(job)}
                          >
                            {t("common.details")}
                          </Button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </ErrorOrLoading>
        </section>
      </div>
    </OpsPanel>
  );
}

export function ScheduleUpdateDialog({
  api,
  workers,
  initialWorkerIds,
  expectedCommit,
  onClose,
  onScheduled,
  onAuthError,
}: {
  api: Api;
  workers: WorkerHealthView[];
  initialWorkerIds: string[];
  expectedCommit?: string;
  onClose: () => void;
  onScheduled: () => void;
  onAuthError: AuthHandler;
}) {
  const { t, formatDateTime } = useOpsI18n();
  const isRequest = initialWorkerIds.length === 1;
  const idempotencyKeyRef = React.useRef(generateIdempotencyKey());
  const [selected, setSelected] = React.useState<Set<string>>(() => new Set(initialWorkerIds));
  const [manifestJson, setManifestJson] = React.useState("");
  const [updateId, setUpdateId] = React.useState("");
  const [targetVersion, setTargetVersion] = React.useState("");
  const [expectedCommitValue, setExpectedCommitValue] = React.useState(expectedCommit ?? "");
  const [issuedAt, setIssuedAt] = React.useState(() => new Date().toISOString());
  const [expiresAt, setExpiresAt] = React.useState(
    () => new Date(Date.now() + 3_600_000).toISOString(),
  );
  const [signingKeyId, setSigningKeyId] = React.useState("");
  const [signature, setSignature] = React.useState("");
  const [artifactUrl, setArtifactUrl] = React.useState("");
  const [artifactSha256, setArtifactSha256] = React.useState("");
  const [artifactSize, setArtifactSize] = React.useState("");
  const [drainTimeoutMs, setDrainTimeoutMs] = React.useState("60000");
  const [rendererFields, setRendererFields] = React.useState<
    Record<RendererAdapterName, RendererFormValues>
  >(() => ({
    "static-html": emptyRendererField(),
    "playwright-web": emptyRendererField(),
    "blazor-static": emptyRendererField(),
  }));
  const [dependencyField, setDependencyField] = React.useState<DependencyFormValues>(() =>
    emptyDependencyField(),
  );
  const [formError, setFormError] = React.useState<string | undefined>(undefined);
  const [submitError, setSubmitError] = React.useState<unknown>(undefined);
  const [busy, setBusy] = React.useState(false);
  const [receipt, setReceipt] = React.useState<OpsActionCall<ScheduleUpdateResponse> | null>(null);

  const toggleWorker = (workerId: string) => {
    setSelected((previous) => {
      const next = new Set(previous);
      if (next.has(workerId)) next.delete(workerId);
      else next.add(workerId);
      return next;
    });
  };

  const updateRenderer = (
    adapter: RendererAdapterName,
    field: keyof RendererFormValues,
    value: string,
  ) => {
    setRendererFields((previous) => ({
      ...previous,
      [adapter]: { ...previous[adapter], [field]: value },
    }));
  };

  const updateDependency = (field: keyof DependencyFormValues, value: string) => {
    setDependencyField((previous) => ({ ...previous, [field]: value }));
  };

  const required = (label: string) => `${label}: ${t("access.form.required")}`;

  const buildManifest = (): UpdateManifest => {
    const target = targetVersion.trim();
    const commit = expectedCommitValue.trim();
    const url = artifactUrl.trim();
    const sha = normalizeSha256(artifactSha256);
    const sizeRaw = artifactSize.trim();
    const keyId = signingKeyId.trim();
    const sig = signature.trim();
    const issued = normalizeWireTimestamp(issuedAt);
    const expires = normalizeWireTimestamp(expiresAt);
    const drainRaw = drainTimeoutMs.trim();

    if (!target) throw new Error(required(t("workers.updates.targetVersion")));
    if (!commit) throw new Error(required(t("workers.updates.expectedCommit")));
    if (!url) throw new Error(required(t("workers.updates.artifactUrl")));
    if (!artifactSha256.trim()) throw new Error(required(t("workers.updates.artifactSha256")));
    if (!sizeRaw) throw new Error(required(t("workers.updates.artifactSize")));
    if (!/^\d+$/.test(sizeRaw) || Number(sizeRaw) <= 0) {
      throw new Error(t("access.form.invalidNumber"));
    }
    if (!keyId) throw new Error(required(t("workers.updates.signingKeyId")));
    if (!sig) throw new Error(required(t("workers.updates.signature")));
    if (issued === undefined || issued === null) throw new Error(t("access.form.invalidTimestamp"));
    if (expires === undefined || expires === null) throw new Error(t("access.form.invalidTimestamp"));
    if (!/^\d+$/.test(drainRaw) || Number(drainRaw) <= 0) {
      throw new Error(t("access.form.invalidNumber"));
    }
    const size = Number(sizeRaw);
    const drainTimeout = Number(drainRaw);
    const renderers = RENDERER_ADAPTERS.map((adapter) => {
      const field = rendererFields[adapter];
      return {
        name: adapter,
        adapter_version: field.adapterVersion.trim() || target,
        protocol_versions: parseProtocols(field.protocols),
        artifact_url: field.artifactUrl.trim() || url,
        sha256: normalizeSha256(field.sha256.trim() || artifactSha256),
        size_bytes: parseOptionalSize(field.size, size),
      };
    });
    const dependency = {
      name: dependencyField.name.trim() || "runtime-deps",
      version: dependencyField.version.trim() || target,
      artifact_url: dependencyField.artifactUrl.trim() || url,
      sha256: normalizeSha256(dependencyField.sha256.trim() || artifactSha256),
      size_bytes: parseOptionalSize(dependencyField.size, size),
    };
    return {
      manifest_version: 1,
      update_id: updateId.trim() || `update-${Date.now().toString(36)}`,
      target_version: target,
      expected_commit: commit,
      issued_at: issued,
      expires_at: expires,
      worker: {
        version: target,
        commit,
        artifact_url: url,
        sha256: sha,
        size_bytes: size,
      },
      renderers,
      dependencies: [dependency],
      restart_policy: "drain_then_restart",
      drain_timeout_ms: drainTimeout,
    };
  };

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (busy || receipt) return;
    setFormError(undefined);
    setSubmitError(undefined);
    if (selected.size === 0) {
      setFormError(required(t("workers.updates.workers")));
      return;
    }
    const secretProbe = [
      manifestJson,
      signature,
      artifactUrl,
      artifactSha256,
      signingKeyId,
      ...Object.values(rendererFields).flatMap((field) => [
        field.artifactUrl,
        field.sha256,
        field.adapterVersion,
      ]),
      dependencyField.artifactUrl,
      dependencyField.sha256,
      dependencyField.version,
    ].join("\n");
    if (containsSecretMaterial(secretProbe)) {
      setManifestJson("");
      setSignature("");
      setFormError(t("workers.updates.secretBlocked"));
      return;
    }
    let signedManifest: SignedUpdateManifest;
    if (manifestJson.trim()) {
      try {
        signedManifest = parseManifestJson(manifestJson);
      } catch {
        setFormError(t("access.form.invalidJson"));
        setManifestJson("");
        return;
      }
    } else {
      try {
        const manifest = buildManifest();
        signedManifest = {
          signing_key_id: signingKeyId.trim(),
          signature: signature.trim(),
          manifest,
        };
      } catch (caught) {
        setFormError(caught instanceof Error ? caught.message : t("access.form.required"));
        return;
      }
    }
    setBusy(true);
    try {
      const call = await api.scheduleUpdate(
        { worker_ids: Array.from(selected), signed_manifest: signedManifest },
        { idempotencyKey: idempotencyKeyRef.current },
      );
      setReceipt(call);
      onScheduled();
    } catch (caught) {
      if (onAuthError(caught)) {
        onClose();
        return;
      }
      setSubmitError(caught);
    } finally {
      setBusy(false);
    }
  };

  const maybeSecretFormError = formError;
  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!next && !busy) onClose();
      }}
    >
      <DialogContent
        data-testid="schedule-update-dialog"
        showCloseButton={false}
        closeLabel={t("common.close")}
        className="max-h-[88vh] max-w-3xl overflow-y-auto"
      >
        <DialogHeader>
          <div className="flex items-start gap-2">
            <ShieldCheck aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-brand" />
            <div className="grid gap-1">
              <DialogTitle>
                {isRequest ? t("workers.updates.requestTitle") : t("workers.updates.scheduleDialogTitle")}
              </DialogTitle>
              <DialogDescription>{t("workers.updates.requestDescription")}</DialogDescription>
            </div>
          </div>
        </DialogHeader>

        {receipt ? (
          <>
            <div
              role="status"
              data-testid="update-schedule-receipt"
              data-replay={receipt.idempotentReplay ? "true" : "false"}
              className="rounded-sm border border-success-border bg-success-bg px-2.5 py-2 text-xs"
            >
              <p className="mb-1 font-semibold text-primary">
                {receipt.idempotentReplay
                  ? t("workers.updates.createdReplayTitle")
                  : t("workers.updates.createdTitle")}
              </p>
              <p className="mb-1 text-primary">
                {t("workers.updates.jobsCreated", { count: receipt.data.jobs.length })}
              </p>
              <ul className="m-0 list-disc space-y-0.5 break-words pl-4 text-primary">
                {receipt.data.jobs.map((job) => (
                  <li key={job.job_id}>
                    {t("workers.updates.jobLine", {
                      id: job.job_id,
                      worker: job.worker_id,
                      status: statusLabel(t, job.status),
                    })}
                  </li>
                ))}
              </ul>
            </div>
            <DialogFooter>
              <Button type="button" variant="secondary" size="sm" onClick={onClose}>
                {t("common.close")}
              </Button>
            </DialogFooter>
          </>
        ) : (
          <form onSubmit={(event) => void submit(event)} noValidate className="grid gap-2.5">
            <fieldset className="grid gap-1 rounded-sm border border-subtle p-2">
              <legend className="px-1 text-[11px] font-medium text-secondary">
                {t("workers.updates.workers")}
              </legend>
              {workers.length === 0 ? (
                <div className="text-xs text-muted">{t("workers.updates.noWorkers")}</div>
              ) : (
                <div className="flex flex-wrap gap-2">
                  {workers.map((worker) => {
                    const revoked = worker.status === "revoked";
                    const checked = selected.has(worker.worker_id);
                    return (
                      <label
                        key={worker.worker_id}
                        className="flex items-center gap-1.5 rounded-sm border border-subtle px-2 py-1 text-xs text-primary"
                        title={revoked ? t("workers.updates.workerLocked") : undefined}
                      >
                        <input
                          type="checkbox"
                          aria-label={worker.name}
                          checked={checked}
                          disabled={busy || revoked}
                          onChange={() => toggleWorker(worker.worker_id)}
                        />
                        <span>{worker.name}</span>
                        <span className="font-mono text-[10px] text-muted">
                          {worker.worker_id}
                        </span>
                      </label>
                    );
                  })}
                </div>
              )}
            </fieldset>

            <label className="grid gap-1 text-[11px] text-secondary">
              <span>{t("workers.updates.manifestJson")}</span>
              <Textarea
                aria-label={t("workers.updates.manifestJson")}
                rows={4}
                spellCheck={false}
                value={manifestJson}
                onChange={(event) => setManifestJson(event.target.value)}
              />
              <span className="text-[11px] text-muted">
                {t("workers.updates.manifestJsonHint")}
              </span>
            </label>

            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-[11px] text-secondary">
                <span>{t("workers.updates.updateId")}</span>
                <Input
                  aria-label={t("workers.updates.updateId")}
                  placeholder="update-2026-12-16"
                  value={updateId}
                  onChange={(event) => setUpdateId(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-[11px] text-secondary">
                <span>{t("workers.updates.targetVersion")}</span>
                <Input
                  aria-label={t("workers.updates.targetVersion")}
                  placeholder="0.2.0"
                  value={targetVersion}
                  onChange={(event) => setTargetVersion(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-[11px] text-secondary">
                <span>{t("workers.updates.expectedCommit")}</span>
                <Input
                  aria-label={t("workers.updates.expectedCommit")}
                  placeholder="40 or 64 lowercase hex characters"
                  value={expectedCommitValue}
                  onChange={(event) => setExpectedCommitValue(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-[11px] text-secondary">
                <span>{t("workers.updates.signingKeyId")}</span>
                <Input
                  aria-label={t("workers.updates.signingKeyId")}
                  value={signingKeyId}
                  onChange={(event) => setSigningKeyId(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-[11px] text-secondary">
                <span>{t("workers.updates.issuedAt")}</span>
                <Input
                  aria-label={t("workers.updates.issuedAt")}
                  value={issuedAt}
                  onChange={(event) => setIssuedAt(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-[11px] text-secondary">
                <span>{t("workers.updates.expiresAt")}</span>
                <Input
                  aria-label={t("workers.updates.expiresAt")}
                  value={expiresAt}
                  onChange={(event) => setExpiresAt(event.target.value)}
                />
              </label>
            </div>

            <label className="grid gap-1 text-[11px] text-secondary">
              <span>{t("workers.updates.signature")}</span>
              <Input
                aria-label={t("workers.updates.signature")}
                value={signature}
                onChange={(event) => setSignature(event.target.value)}
              />
            </label>

            <div className="grid gap-2 sm:grid-cols-3">
              <label className="grid gap-1 text-[11px] text-secondary sm:col-span-2">
                <span>{t("workers.updates.artifactUrl")}</span>
                <Input
                  aria-label={t("workers.updates.artifactUrl")}
                  placeholder="https://updates.example/worker.bin"
                  value={artifactUrl}
                  onChange={(event) => setArtifactUrl(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-[11px] text-secondary">
                <span>{t("workers.updates.artifactSize")}</span>
                <Input
                  aria-label={t("workers.updates.artifactSize")}
                  inputMode="numeric"
                  value={artifactSize}
                  onChange={(event) => setArtifactSize(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-[11px] text-secondary sm:col-span-3">
                <span>{t("workers.updates.artifactSha256")}</span>
                <Input
                  aria-label={t("workers.updates.artifactSha256")}
                  placeholder="sha256:<64 hex>"
                  value={artifactSha256}
                  onChange={(event) => setArtifactSha256(event.target.value)}
                />
              </label>
            </div>

            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-[11px] text-secondary">
                <span>{t("workers.updates.drainTimeout")}</span>
                <Input
                  aria-label={t("workers.updates.drainTimeout")}
                  inputMode="numeric"
                  value={drainTimeoutMs}
                  onChange={(event) => setDrainTimeoutMs(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-[11px] text-secondary">
                <span>{t("workers.updates.restartPolicy")}</span>
                <Select
                  aria-label={t("workers.updates.restartPolicy")}
                  value="drain_then_restart"
                  disabled
                >
                  <option value="drain_then_restart">
                    {t("workers.updates.restartPolicyDrain")}
                  </option>
                </Select>
              </label>
            </div>

            <details className="rounded-sm border border-subtle p-2">
              <summary className="cursor-pointer text-[11px] font-medium text-secondary">
                {t("workers.updates.advanced")}
              </summary>
              <p className="mb-2 mt-1 text-[11px] text-muted">
                {t("workers.updates.advancedHint")}
              </p>
              <div className="grid gap-2">
                {RENDERER_ADAPTERS.map((adapter) => {
                  const field = rendererFields[adapter];
                  return (
                    <div key={adapter} className="rounded-sm border border-subtle p-1.5">
                      <div className="mb-1 font-mono text-[11px] text-primary">{adapter}</div>
                      <div className="grid gap-1.5 sm:grid-cols-3">
                        <label className="grid gap-1 text-[10px] text-secondary">
                          <span>{`${adapter} ${t("workers.updates.rendererVersion")}`}</span>
                          <Input
                            aria-label={`${adapter} ${t("workers.updates.rendererVersion")}`}
                            value={field.adapterVersion}
                            onChange={(event) =>
                              updateRenderer(adapter, "adapterVersion", event.target.value)
                            }
                          />
                        </label>
                        <label className="grid gap-1 text-[10px] text-secondary">
                          <span>{`${adapter} ${t("workers.updates.rendererProtocols")}`}</span>
                          <Input
                            aria-label={`${adapter} ${t("workers.updates.rendererProtocols")}`}
                            value={field.protocols}
                            onChange={(event) =>
                              updateRenderer(adapter, "protocols", event.target.value)
                            }
                          />
                        </label>
                        <label className="grid gap-1 text-[10px] text-secondary">
                          <span>{`${adapter} ${t("workers.updates.rendererSize")}`}</span>
                          <Input
                            aria-label={`${adapter} ${t("workers.updates.rendererSize")}`}
                            inputMode="numeric"
                            value={field.size}
                            onChange={(event) =>
                              updateRenderer(adapter, "size", event.target.value)
                            }
                          />
                        </label>
                        <label className="grid gap-1 text-[10px] text-secondary sm:col-span-2">
                          <span>{`${adapter} ${t("workers.updates.rendererUrl")}`}</span>
                          <Input
                            aria-label={`${adapter} ${t("workers.updates.rendererUrl")}`}
                            value={field.artifactUrl}
                            onChange={(event) =>
                              updateRenderer(adapter, "artifactUrl", event.target.value)
                            }
                          />
                        </label>
                        <label className="grid gap-1 text-[10px] text-secondary">
                          <span>{`${adapter} ${t("workers.updates.rendererSha256")}`}</span>
                          <Input
                            aria-label={`${adapter} ${t("workers.updates.rendererSha256")}`}
                            value={field.sha256}
                            onChange={(event) =>
                              updateRenderer(adapter, "sha256", event.target.value)
                            }
                          />
                        </label>
                      </div>
                    </div>
                  );
                })}
                <div className="rounded-sm border border-subtle p-1.5">
                  <div className="mb-1 text-[11px] text-primary">
                    {t("workers.updates.dependencies")}
                  </div>
                  <div className="grid gap-1.5 sm:grid-cols-3">
                    {(
                      [
                        ["name", "workers.updates.dependencyName"],
                        ["version", "workers.updates.dependencyVersion"],
                        ["size", "workers.updates.dependencySize"],
                        ["artifactUrl", "workers.updates.dependencyUrl"],
                        ["sha256", "workers.updates.dependencySha256"],
                      ] as const
                    ).map(([field, labelKey]) => {
                      const label = `${t("workers.updates.dependencies")} ${t(labelKey)}`;
                      return (
                        <label
                          key={field}
                          className={
                            field === "artifactUrl"
                              ? "grid gap-1 text-[10px] text-secondary sm:col-span-2"
                              : "grid gap-1 text-[10px] text-secondary"
                          }
                        >
                          <span>{label}</span>
                          <Input
                            aria-label={label}
                            {...(field === "size" ? { inputMode: "numeric" as const } : {})}
                            value={dependencyField[field]}
                            onChange={(event) => updateDependency(field, event.target.value)}
                          />
                        </label>
                      );
                    })}
                  </div>
                </div>
              </div>
            </details>

            {maybeSecretFormError ? (
              <div
                role="alert"
                data-slot="parity-error"
                className="rounded-sm border border-danger-border bg-danger-bg px-2.5 py-2 text-xs text-danger"
              >
                {maybeSecretFormError}
              </div>
            ) : null}
            <ParityError error={submitError} />

            <DialogFooter>
              <Button type="button" variant="secondary" size="sm" disabled={busy} onClick={onClose}>
                {t("actions.cancel")}
              </Button>
              <Button type="submit" variant="primary" size="sm" disabled={busy}>
                {busy
                  ? t("workers.updates.submitting")
                  : isRequest
                    ? t("workers.updates.submitRequest")
                    : t("workers.updates.submit")}
              </Button>
            </DialogFooter>
          </form>
        )}
      </DialogContent>
    </Dialog>
  );
}

function abandonRequest(job: UpdateJobView): AbandonUpdateRequest | undefined {
  const { status, attempt, sha256, worker_id } = job;
  if (
    (status !== "requested" && status !== "verified" && status !== "draining" && status !== "installed") ||
    job.finished_at != null || !Number.isSafeInteger(attempt) || attempt < 0 ||
    typeof sha256 !== "string" || !/^sha256:[0-9a-f]{64}$/.test(sha256) ||
    sha256 !== job.manifest.worker.sha256
  ) return;
  return { worker_id, expected_status: status, attempt, sha256, worker_stopped: true };
}

function isAbandoned(result: UpdateJobView, job: UpdateJobView) {
  return result?.job_id === job.job_id && result.worker_id === job.worker_id &&
    result.attempt === job.attempt && result.sha256 === job.sha256 &&
    result.status === "failed" && result.last_error_code === "operator_abandoned" &&
    result.installed_version === job.installed_version && result.drained === job.drained &&
    result.restart_scheduled === job.restart_scheduled;
}

// A remount during an outstanding POST must not authorize a second write from an earlier GET.
const pendingUpdates = new Set<string>();
const MAX_INSPECTION_AGE_MS = 60_000;

export function UpdateJobDetailDialog({
  api,
  jobId,
  workerId,
  canManage,
  onRefreshJobs,
  onClose,
  onAuthError,
}: {
  api: Api;
  jobId: string;
  workerId: string;
  canManage: boolean;
  onRefreshJobs: () => void;
  onClose: () => void;
  onAuthError: AuthHandler;
}) {
  const { t, formatDateTime, formatBytes } = useOpsI18n();
  const title = React.useRef<HTMLHeadingElement>(null);
  const mounted = React.useRef(false);
  React.useLayoutEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  const [confirmed, setConfirmed] = React.useState(false);
  const [busy, setBusy] = React.useState(false);
  const [failure, setFailure] = React.useState<"abandonConflict" | "abandonUnknown" | "abandonExpired">();
  const completed = React.useRef<UpdateJobView | undefined>(undefined);
  const query = useOpsQuery(async (signal) => {
    if (pendingUpdates.has(jobId)) return null;
    const checkedAt = Date.now();
    const job = await api.getUpdateJob(jobId, signal);
    if (
      !jobId || !workerId || job?.job_id !== jobId || job.worker_id !== workerId ||
      !job.manifest?.worker || !Array.isArray(job.manifest.renderers) ||
      !Array.isArray(job.manifest.dependencies) ||
      (completed.current && !isAbandoned(job, completed.current))
    ) return null;
    const request = canManage && !signal.aborted ? abandonRequest(job) : undefined;
    if (!request) return { job };
    const worker = await api.getWorkerDetail(workerId, signal);
    if (worker?.worker_id !== workerId) return null;
    const eligible = worker.update_recovery_available === true && worker.active_update_job_id === jobId &&
      worker.status === "offline" && worker.wire_status === "offline" &&
      worker.revoked_at == null && worker.active_leases === 0 && worker.used_slots === 0;
    return { job, checkedAt, request: eligible ? request : undefined, locked: !eligible };
  }, [api, jobId, workerId, canManage], onAuthError);
  const { job, request, locked, checkedAt } = query.data ?? {};

  const reload = () => {
    setConfirmed(false);
    setFailure(undefined);
    query.reload();
    onRefreshJobs();
  };
  const abandon = async () => {
    if (!mounted.current || !canManage || !job || !request || !confirmed || busy || failure ||
        completed.current || pendingUpdates.has(jobId)) return;
    setConfirmed(false);
    // Check at the point of use: a suspended tab may miss timers.
    const age = Date.now() - (checkedAt ?? 0);
    if (age < 0 || age >= MAX_INSPECTION_AGE_MS) {
      setFailure("abandonExpired");
      return;
    }
    pendingUpdates.add(jobId);
    setBusy(true);
    try {
      const result = await api.abandonUpdate(jobId, request);
      if (!mounted.current) return;
      if (!isAbandoned(result, job)) {
        setFailure("abandonUnknown");
        return;
      }
      completed.current = job;
      reload();
    } catch (error) {
      if (!mounted.current || onAuthError(error)) return;
      setFailure(error instanceof OpsApiError && error.status === 409 ? "abandonConflict" : "abandonUnknown");
    } finally {
      pendingUpdates.delete(jobId);
      if (mounted.current) setBusy(false);
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!next && !busy) onClose();
      }}
    >
      <DialogContent
        data-testid="update-job-detail-dialog"
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          title.current?.focus();
        }}
        showCloseButton={false}
        closeLabel={t("common.close")}
        className="max-h-[88vh] max-w-2xl grid-cols-1 overflow-y-auto wrap-anywhere"
      >
        <DialogHeader>
          <DialogTitle ref={title} tabIndex={-1}>{t("workers.updates.detailTitle")}</DialogTitle>
          <DialogDescription className="font-mono">{jobId}</DialogDescription>
        </DialogHeader>
        {failure || query.data === null ? (
          <div className="grid justify-items-start gap-2">
            <p role="alert" className="m-0 text-xs text-danger">
              {t(`workers.updates.${failure ?? "invalidDetail"}`)}
            </p>
            <Button type="button" variant="secondary" size="sm" onClick={reload}>
              {t("workers.updates.reload")}
            </Button>
          </div>
        ) : query.loading ? (
          <div role="status" className="text-xs text-secondary">
            {t("workers.updates.detailLoading")}
          </div>
        ) : query.error ? (
          <div className="grid gap-1">
            <ParityError error={query.error} />
            <div>
              <Button type="button" variant="secondary" size="xs" onClick={query.reload}>
                {t("app.retry")}
              </Button>
            </div>
          </div>
        ) : job ? (
          <div data-testid="update-job-detail" className="grid gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <StateBadge state={job.status} label={statusLabel(t, job.status)} />
              <Badge variant="neutral" className="max-w-full whitespace-normal">{job.target_version}</Badge>
            </div>
            <dl className="m-0">
              <KeyValue label={t("workers.updates.jobId")} mono>
                {job.job_id}
              </KeyValue>
              <KeyValue label={t("workers.updates.worker")} mono>
                {job.worker_id}
              </KeyValue>
              <KeyValue label={t("workers.updates.status")}>
                {statusLabel(t, job.status)}
              </KeyValue>
              <KeyValue label={t("workers.updates.targetVersion")} mono>
                {job.target_version}
              </KeyValue>
              <KeyValue label={t("workers.expectedCommit")} mono>
                {job.expected_commit}
              </KeyValue>
              <KeyValue label={t("workers.updates.signingKey")} mono>
                {job.signing_key_id}
              </KeyValue>
              <KeyValue label={t("workers.updates.artifact")}>
                <div className="grid gap-0.5">
                  <code className="break-all font-mono text-[11px]">{job.artifact_url}</code>
                  <code className="break-all font-mono text-[10px] text-muted">
                    {job.sha256}
                  </code>
                  <span className="text-[11px] text-muted">
                    {formatBytes(job.manifest.worker.size_bytes)} ({job.manifest.worker.size_bytes} B)
                  </span>
                </div>
              </KeyValue>
              <KeyValue label={t("workers.updates.attempt")}>{job.attempt}</KeyValue>
              <KeyValue label={t("workers.updates.restartPolicy")}>
                {job.restart_policy === "drain_then_restart"
                  ? t("workers.updates.restartPolicyDrain")
                  : job.restart_policy}
              </KeyValue>
              <KeyValue label={t("workers.updates.drainTimeout")}>{job.drain_timeout_ms} ms</KeyValue>
              <KeyValue label={t("workers.updates.requestedBy")} mono>
                {job.requested_by ?? t("common.none")}
              </KeyValue>
              <KeyValue label={t("workers.updates.installedVersion")} mono>
                {job.installed_version ?? t("common.none")}
              </KeyValue>
              <KeyValue label={t("workers.updates.drained")}>
                {job.drained === undefined ? t("common.none") : job.drained ? t("common.yes") : t("common.no")}
              </KeyValue>
              <KeyValue label={t("workers.updates.restartScheduled")}>
                {job.restart_scheduled === undefined
                  ? t("common.none")
                  : job.restart_scheduled
                    ? t("common.yes")
                    : t("common.no")}
              </KeyValue>
              <KeyValue label={t("workers.updates.lastError")}>
                {job.last_error_code || job.last_error_message
                  ? `${job.last_error_code ?? ""}${job.last_error_code && job.last_error_message ? ": " : ""}${job.last_error_message ?? ""}`
                  : t("common.none")}
              </KeyValue>
              <KeyValue label={t("workers.updates.drainDeadline")}>
                {job.drain_deadline_at ? formatDateTime(job.drain_deadline_at) : t("common.none")}
              </KeyValue>
              <KeyValue label={t("workers.updates.created")}>
                {formatDateTime(job.created_at)}
              </KeyValue>
              <KeyValue label={t("workers.updates.updated")}>
                {formatDateTime(job.updated_at)}
              </KeyValue>
              <KeyValue label={t("workers.updates.finished")}>
                {job.finished_at ? formatDateTime(job.finished_at) : t("common.none")}
              </KeyValue>
            </dl>
            <section aria-label={t("workers.updates.manifest")} className="rounded-sm border border-subtle p-2">
              <h3 className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-secondary">
                {t("workers.updates.manifest")}
              </h3>
              <dl className="m-0">
                <KeyValue label={t("workers.updates.manifestVersion")}>
                  {job.manifest.manifest_version}
                </KeyValue>
                <KeyValue label={t("workers.updates.updateId")} mono>
                  {job.manifest.update_id}
                </KeyValue>
                <KeyValue label={t("workers.updates.issued")}>
                  {formatDateTime(job.manifest.issued_at)}
                </KeyValue>
                <KeyValue label={t("workers.updates.expiresAt")}>
                  {formatDateTime(job.manifest.expires_at)}
                </KeyValue>
                <KeyValue label={t("workers.updates.renderers")}>
                  {job.manifest.renderers
                    .map((renderer) => `${renderer.name} ${renderer.adapter_version}`)
                    .join(", ")}
                </KeyValue>
                <KeyValue label={t("workers.updates.dependencies")}>
                  {job.manifest.dependencies
                    .map((dependency) => `${dependency.name} ${dependency.version}`)
                    .join(", ")}
                </KeyValue>
              </dl>
            </section>
            {locked && <p className="m-0 text-xs text-secondary">{t("workers.updates.abandonLocked")}</p>}
            {canManage && request && !completed.current && (
              <section className="grid min-w-0 justify-items-start gap-2 rounded-sm border border-danger-border p-2 text-xs">
                <p className="m-0">{t("workers.updates.abandonWarning")}</p>
                <label className="flex items-start gap-2">
                  <input type="checkbox" className="shrink-0" disabled={busy} checked={confirmed}
                    onFocus={event => event.currentTarget.closest("section")?.scrollIntoView?.({ block: "nearest" })}
                    onChange={event => setConfirmed(event.currentTarget.checked)} />
                  {t("workers.updates.abandonConfirm")}
                </label>
                <Button type="button" variant="danger" size="sm" disabled={busy || !confirmed}
                  onClick={() => void abandon()}>
                  {t("workers.updates.abandon")}
                </Button>
              </section>
            )}
          </div>
        ) : (
          <EmptyState message={t("workers.updates.detailEmpty")} />
        )}
        <DialogFooter>
          <Button type="button" variant="secondary" size="sm" disabled={busy} onClick={onClose}>
            {t("common.close")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

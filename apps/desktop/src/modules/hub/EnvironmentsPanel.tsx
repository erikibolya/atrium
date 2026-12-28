import * as React from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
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
  Select,
  Textarea,
  cn,
} from "@atrium/ui";
import { Plus, RefreshCw, RotateCcw, Trash2 } from "lucide-react";

import { observedTaskRevision, queryKeys, taskRemoved } from "../../lib/events/reconcile";
import { isNetworkError, isRevokedError, localizedError, requireResponseMatch } from "./errors";
import { canPromote, checkCandidates, checkEnvironments, checkEnvironmentWrite, checkFreeze, checkPromotion, verifiedCandidate } from "./candidates";
import { currentQuery, useEnvironmentActions, type RunEnvironmentAction } from "./environmentActions";
import {
  activeDeployments, approvalNumber, approvalOutstanding,
  checkCancel, checkDeployments, checkEvents, checkProduction, checkProductionTarget, checkReceipt,
  checkRollback, checkTrigger, confirmed as isConfirmed, currentDeployment, matchesProductionTarget,
  isActiveDeployment, openApproval, safeExternalLink, sameBuild, sameDeployment,
} from "./deployments";
import {
  DEPLOY_POLICIES,
  ENVIRONMENT_KINDS,
  observesPush,
  type DeployPolicy,
  type DeploymentSourceType,
  type DeploymentStatus,
  type EnvironmentCandidateView,
  type EnvironmentDeploymentEventView,
  type EnvironmentDeploymentView,
  type EnvironmentKind,
  type EnvironmentView,
  type ProductionTargetView,
} from "./environments";
import { useHubI18n } from "./i18n";
import { AcceptancePanel } from "./AcceptancePanel";
import { PushProgress } from "./PushProgress";
import type { HubPermissions } from "./permissions";
import { useCandidateTasks, type CandidateTask } from "./taskData";
import type { HubApi } from "./types";

export interface EnvironmentsPanelProps {
  api: HubApi;
  projectId: string;
  currentAccountId: string;
  permissions: HubPermissions;
}

const STATUS_TONE: Record<DeploymentStatus, "neutral" | "info" | "warning" | "success" | "danger"> = {
  queued: "neutral",
  building: "info",
  deploying: "info",
  succeeded: "success",
  failed: "danger",
  cancelled: "warning",
  rolled_back: "warning",
};

const ENV_STATUS_TONE: Record<string, "success" | "neutral"> = {
  active: "success",
  disabled: "neutral",
};

/**
 * Refresh and cancel are lane operations: non-production environments require deploy rights,
 * while production requires a manager/owner human session with approve rights (the server
 * enforces the same rule).
 */
function canOperateDeploymentLane(
  environment: EnvironmentView,
  permissions: HubPermissions,
): boolean {
  if (observesPush(environment)) return false;
  return environment.kind === "production"
    ? permissions.canApproveEnvironment
    : permissions.canDeployEnvironment;
}

function shortSha(value: string | null | undefined): string {
  if (!value) return "—";
  return value.length > 12 ? `${value.slice(0, 12)}…` : value;
}

function deploymentEventErrorCode(event: EnvironmentDeploymentEventView): string | null {
  const raw = event.payload?.error_code;
  return typeof raw === "string" && raw.trim() ? raw.trim() : null;
}

function canonicalProviderLabel(raw: unknown): string | null {
  if (typeof raw !== "string") return null;
  const normalized = raw.trim().toLowerCase();
  if (normalized === "gitea" || normalized === "gitea_actions") return "gitea_actions";
  if (normalized === "webhook" || normalized === "generic_webhook") return "generic_webhook";
  if (normalized === "fake") return "fake";
  return normalized || null;
}

function buildProviderConfig(
  fields: ProviderFields,
  kind: EnvironmentKind,
  originalConfig?: Record<string, unknown> | null,
): Record<string, unknown> {
  // Editing an existing environment must preserve provider-specific options this form does not
  // expose (for example `candidate_workflow`) and alias-based destination keys (`gitea_url`/`url`)
  // when the provider lane itself did not change. Rebuilding from scratch used to drop them.
  const sameProvider =
    originalConfig != null &&
    canonicalProviderLabel(originalConfig.provider) === fields.provider;
  const config: Record<string, unknown> = sameProvider && !fields.watch ? { ...originalConfig } : {};
  if (sameProvider && fields.watch && typeof originalConfig.candidate_workflow === "string") {
    config.candidate_workflow = originalConfig.candidate_workflow;
  }
  delete config.observe_push;
  config.provider = fields.provider;

  const setField = (key: string, value: string) => {
    const trimmed = value.trim();
    if (trimmed) config[key] = trimmed;
    else delete config[key];
  };
  const setAliasedField = (keys: string[], value: string) => {
    const trimmed = value.trim();
    if (!trimmed) {
      for (const key of keys) delete config[key];
      return;
    }
    const existingKey = keys.find(
      (key) => typeof config[key] === "string" && (config[key] as string).trim() === trimmed,
    );
    if (existingKey) {
      config[existingKey] = trimmed;
      return;
    }
    // Never leave a stale alias behind with a different destination when the user edits it.
    for (const key of keys) delete config[key];
    const canonicalKey = keys[0];
    if (canonicalKey) config[canonicalKey] = trimmed;
  };

  if (fields.provider === "gitea_actions") {
    setAliasedField(["base_url", "gitea_url"], fields.baseUrl);
    setField("repository", fields.repository);
    setField("workflow", fields.workflow);
    setField("ref", fields.ref);
    setField("image_repository", fields.imageRepository);
    if (kind === "alpha" && fields.watch) {
      config.observe_push = {
        publish_job: fields.publishJob.trim(),
        evidence_url: fields.evidenceUrl.trim(),
        readiness_url: fields.readinessUrl.trim(),
        secret_ref: fields.evidenceKey.trim(),
      };
    }
  }
  if (fields.provider === "generic_webhook") {
    setAliasedField(["webhook_url", "url"], fields.webhookUrl);
    setField("status_url", fields.statusUrl);
    setField("cancel_url", fields.cancelUrl);
    setField("image_repository", fields.imageRepository);
  }
  setField("secret_ref", fields.secretRef);
  return config;
}

interface ProviderFields {
  provider: string;
  baseUrl: string;
  repository: string;
  workflow: string;
  ref: string;
  imageRepository: string;
  webhookUrl: string;
  statusUrl: string;
  cancelUrl: string;
  secretRef: string;
  watch: boolean;
  publishJob: string;
  evidenceUrl: string;
  readinessUrl: string;
  evidenceKey: string;
}

const EMPTY_PROVIDER: ProviderFields = {
  provider: "gitea_actions",
  baseUrl: "",
  repository: "",
  workflow: "",
  ref: "",
  imageRepository: "",
  webhookUrl: "",
  statusUrl: "",
  cancelUrl: "",
  secretRef: "",
  watch: false,
  publishJob: "",
  evidenceUrl: "",
  readinessUrl: "",
  evidenceKey: "",
};

function providerFieldsFrom(view: EnvironmentView | null): ProviderFields {
  if (!view) return { ...EMPTY_PROVIDER };
  const config = view.provider_config ?? {};
  const text = (key: string) => (typeof config[key] === "string" ? (config[key] as string) : "");
  const firstText = (...keys: string[]) => {
    for (const key of keys) {
      const value = text(key);
      if (value.trim()) return value;
    }
    return "";
  };
  const canonical = canonicalProviderLabel(config.provider);
  const watch = observesPush(view);
  const source = (config.observe_push ?? {}) as Record<string, unknown>;
  const field = (key: string) => typeof source[key] === "string" ? source[key] : "";
  const provider =
    canonical === "generic_webhook" || canonical === "gitea_actions" ? canonical : "gitea_actions";
  return {
    provider,
    baseUrl: firstText("base_url", "gitea_url"),
    repository: text("repository"),
    workflow: text("workflow"),
    ref: text("ref"),
    imageRepository: text("image_repository"),
    webhookUrl: firstText("webhook_url", "url"),
    statusUrl: text("status_url"),
    cancelUrl: text("cancel_url"),
    secretRef: text("secret_ref"),
    watch,
    publishJob: field("publish_job"),
    evidenceUrl: field("evidence_url"),
    readinessUrl: field("readiness_url"),
    evidenceKey: field("secret_ref"),
  };
}

interface EnvironmentFormState {
  name: string;
  slug: string;
  kind: EnvironmentKind;
  order: string;
  url: string;
  targetBranch: string;
  targetTag: string;
  deployPolicy: DeployPolicy;
  requiredApprovals: string;
  protected: boolean;
  status: "active" | "disabled";
  provider: ProviderFields;
  beforeWatch?: {
    targetBranch: string;
    targetTag: string;
    deployPolicy: DeployPolicy;
    protected: boolean;
    ref: string;
  };
}

function waitingForAlpha(environment: EnvironmentView) {
  return environment.kind === "alpha" && environment.deploy_policy === "auto" &&
    !environment.protected && environment.pending_alpha === true;
}

function toggleWatch(form: EnvironmentFormState, watch: boolean): EnvironmentFormState {
  const { targetBranch, targetTag, deployPolicy, protected: protectedTarget, provider, beforeWatch } = form;
  if (watch) {
    return {
      ...form,
      beforeWatch: { targetBranch, targetTag, deployPolicy, protected: protectedTarget, ref: provider.ref },
      targetBranch: "dev", targetTag: "", deployPolicy: "auto", protected: false,
      provider: { ...provider, watch, ref: "dev" },
    };
  }
  // An existing observer has no previous dispatch settings in this form.
  // Keep the new policy manual until the owner explicitly chooses another.
  const { ref, ...target } = beforeWatch ?? { deployPolicy: "manual" as const, ref: provider.ref };
  const next = { ...form, ...target, provider: { ...provider, watch, ref } };
  delete next.beforeWatch;
  return next;
}

function defaultForm(kind: EnvironmentKind = "custom"): EnvironmentFormState {
  return {
    name: "",
    slug: "",
    kind,
    order: "100",
    url: "",
    targetBranch: "",
    targetTag: "",
    deployPolicy: kind === "alpha" ? "auto" : kind === "production" ? "approval" : "manual",
    requiredApprovals: "1",
    protected: kind === "production",
    status: "active",
    provider: { ...EMPTY_PROVIDER },
  };
}

function formFromView(view: EnvironmentView): EnvironmentFormState {
  return {
    name: view.name,
    slug: view.slug,
    kind: view.kind,
    order: String(view.order),
    url: view.url ?? "",
    targetBranch: view.target_branch ?? "",
    targetTag: view.target_tag ?? "",
    deployPolicy: view.deploy_policy,
    requiredApprovals: String(view.required_approvals),
    protected: view.protected,
    status: view.status,
    provider: providerFieldsFrom(view),
  };
}

export function EnvironmentsPanel({ api, projectId, currentAccountId, permissions }: EnvironmentsPanelProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const queryClient = useQueryClient();
  const [selectedEnvironmentId, setSelectedEnvironmentId] = React.useState<string | null>(null);
  const { notice, actionError, pending, check, runAction, refreshStatus } =
    useEnvironmentActions(projectId, setSelectedEnvironmentId);

  const [formOpen, setFormOpen] = React.useState(false);
  const [formMode, setFormMode] = React.useState<"create" | "edit">("create");
  const [editing, setEditing] = React.useState<EnvironmentView | null>(null);
  const [form, setForm] = React.useState<EnvironmentFormState>(() => defaultForm());
  const [formError, setFormError] = React.useState<string | null>(null);

  const [deleteTarget, setDeleteTarget] = React.useState<EnvironmentView | null>(null);
  const [confirmationError, setConfirmationError] = React.useState<string | null>(null);
  const showRejection = (error: unknown) => setConfirmationError(localizedError(i18n, error));
  const [deployTarget, setDeployTarget] = React.useState<EnvironmentView | null>(null);
  const [deploySourceType, setDeploySourceType] = React.useState<DeploymentSourceType>("commit");
  const [deployCommit, setDeployCommit] = React.useState("");
  const [deployRef, setDeployRef] = React.useState("");
  const [deployVersion, setDeployVersion] = React.useState("");
  const [deployReason, setDeployReason] = React.useState("");
  const [deployError, setDeployError] = React.useState<string | null>(null);

  const [cancelTarget, setCancelTarget] = React.useState<EnvironmentDeploymentView | null>(null);
  const [cancelReason, setCancelReason] = React.useState("");

  const [rollbackTarget, setRollbackTarget] = React.useState<{
    environment: EnvironmentView;
    deployment: EnvironmentDeploymentView;
    expected_revision: number;
  } | null>(null);
  const [rollbackReason, setRollbackReason] = React.useState("");

  const [candidateName, setCandidateName] = React.useState("");
  const [selection, setSelection] = React.useState<Pick<CandidateTask, "id" | "revision">[]>([]);
  const selectedTaskIds = selection.map(task => task.id);
  const [testsPassed, setTestsPassed] = React.useState(false);
  const [testSummary, setTestSummary] = React.useState("");
  const [candidateError, setCandidateError] = React.useState<string | null>(null);
  const [betaEnvironmentId, setBetaEnvironmentId] = React.useState<string>("");
  const betaPicker = React.useRef<HTMLSelectElement>(null);

  const environmentsKey = queryKeys.environments(projectId);
  const candidatesKey = [...environmentsKey, "candidates"] as const;
  const environmentsQuery = useQuery({
    queryKey: environmentsKey,
    queryFn: async () => checkEnvironments(projectId, await api.listEnvironments(projectId)),
    retry: false,
  });
  const environments = environmentsQuery.isSuccess ? environmentsQuery.data : [];
  const checking = environmentsQuery.fetchStatus !== "idle" || !environmentsQuery.isSuccess;
  const blocked = pending !== null || !!check || checking;
  const selectedEnvironment =
    environments.find((environment) => environment.id === selectedEnvironmentId) ?? null;

  React.useEffect(() => {
    if (check?.history && environments.some(env => env.id === check.history)) {
      setSelectedEnvironmentId(check.history);
      return;
    }
    if (selectedEnvironmentId && environments.some((env) => env.id === selectedEnvironmentId)) {
      return;
    }
    if (!environmentsQuery.isPending) {
      setSelectedEnvironmentId(environments[0]?.id ?? null);
    }
  }, [check, environments, environmentsQuery.isPending, selectedEnvironmentId]);

  React.useEffect(() => {
    const betas = environments.filter((environment) => environment.kind === "beta");
    if (betaEnvironmentId && betas.some((environment) => environment.id === betaEnvironmentId)) {
      return;
    }
    if (betas[0]) {
      setBetaEnvironmentId(betas[0].id);
    } else if (betaEnvironmentId) {
      setBetaEnvironmentId("");
    }
  }, [betaEnvironmentId, environments]);

  const deploymentsKey = [...environmentsKey, selectedEnvironmentId ?? "none", "deployments"];
  const eventsKey = [...environmentsKey, selectedEnvironmentId ?? "none", "events"];
  const deploymentsQuery = useQuery({
    queryKey: deploymentsKey,
    queryFn: async () =>
      selectedEnvironmentId
        ? checkDeployments(projectId, selectedEnvironmentId, await api.listEnvironmentDeployments(projectId, selectedEnvironmentId))
        : [],
    enabled: !!selectedEnvironment,
    retry: false,
  });
  const eventsQuery = useQuery({
    queryKey: eventsKey,
    queryFn: async () =>
      selectedEnvironmentId
        ? checkEvents(selectedEnvironmentId, await api.listEnvironmentEvents(projectId, selectedEnvironmentId))
        : [],
    enabled: !!selectedEnvironment,
    retry: false,
  });
  const candidatesQuery = useQuery({
    queryKey: candidatesKey,
    queryFn: async () => checkCandidates(projectId, await api.listEnvironmentCandidates(projectId)),
    retry: false,
  });
  const doneTasksQuery = useCandidateTasks(api, projectId, permissions.canDeployEnvironment);

  const deployments = deploymentsQuery.isSuccess ? deploymentsQuery.data : [];
  const events = eventsQuery.isSuccess ? eventsQuery.data : [];
  const selectedActive = selectedEnvironment ? activeDeployments(selectedEnvironment, deployments) : [];
  const activeFor = (env: EnvironmentView) => env.id === selectedEnvironmentId ? selectedActive : activeDeployments(env, []);
  const votes = new Set(events.filter(event => event.event_type === "approval_recorded" && event.actor_id === currentAccountId)
    .map(event => event.deployment_id));
  const voted = (env: EnvironmentView) => activeFor(env).some(row => row.requested_by === currentAccountId ||
    row.approved_by === currentAccountId || votes.has(row.id));
  const historyReady = !blocked && deploymentsQuery.isSuccess && deploymentsQuery.fetchStatus === "idle" &&
    eventsQuery.isSuccess && eventsQuery.fetchStatus === "idle";
  const currentHistory = () => historyReady && currentQuery(queryClient, environmentsKey, environments) &&
    currentQuery(queryClient, deploymentsKey, deployments) && currentQuery(queryClient, eventsKey, events);
  const canOperate = selectedEnvironment && canOperateDeploymentLane(selectedEnvironment, permissions);
  const canCancel = canOperate && cancelTarget && deployments.some(row => row.id === cancelTarget.id &&
    sameBuild(row, cancelTarget) && isActiveDeployment(row));
  const canRollback = canOperate && rollbackTarget && !selectedActive.length && !waitingForAlpha(selectedEnvironment) &&
    selectedEnvironment.status === "active" &&
    selectedEnvironment.kind === rollbackTarget.environment.kind &&
    selectedEnvironment.current_deployment_id !== rollbackTarget.deployment.id &&
    deployments.some(row => row.id === rollbackTarget.deployment.id && sameBuild(row, rollbackTarget.deployment) && isConfirmed(row));
  const canDeploy = permissions.canDeployEnvironment && deployTarget && environments.some(env =>
    env.id === deployTarget.id && env.kind === deployTarget.kind && env.status === "active" &&
    (env.kind === "alpha" || env.kind === "custom") && !observesPush(env) && !waitingForAlpha(env) && !activeFor(env).length);
  const canManage = (target: EnvironmentView | null) => permissions.canManageEnvironments &&
    (!target || environments.some(row => row.id === target.id && (!observesPush(row) || permissions.canManagePushObservation)));
  const canDelete = (row: EnvironmentView) => !row.pending_alpha && !row.unresolved_dispatch &&
    !row.last_deployment && !row.current_deployment &&
    !row.current_deployment_id && (row.id !== selectedEnvironmentId || (!deployments.length && !events.length));
  const canConfirmDelete = !!deleteTarget && canManage(deleteTarget) &&
    environments.some(row => row.id === deleteTarget.id && canDelete(row));
  React.useLayoutEffect(() => {
    if (deployTarget && !canDeploy) setDeployTarget(null);
    if (cancelTarget && (!canCancel || eventsQuery.isError)) setCancelTarget(null);
    if (rollbackTarget && (!canRollback || eventsQuery.isError)) setRollbackTarget(null);
    if (formOpen && (!environmentsQuery.isSuccess || !canManage(editing))) setFormOpen(false);
    if (deleteTarget && !canConfirmDelete) setDeleteTarget(null);
  });
  const sortedEvents = React.useMemo(
    () => [...events].sort((left, right) => left.id - right.id),
    [events],
  );
  const candidates = candidatesQuery.isSuccess ? candidatesQuery.data : [];
  const beta = environments.find(env => env.kind === "beta" && env.id === betaEnvironmentId && env.status === "active");
  const betaActive = beta ? activeFor(beta) : [];
  const betaReady = !!beta && !blocked &&
    candidatesQuery.isSuccess && candidatesQuery.fetchStatus === "idle";
  React.useLayoutEffect(() => {
    setTestsPassed(false);
    setCandidateError(null);
  }, [beta?.id, beta?.revision, candidatesQuery.isSuccess, permissions.canDeployEnvironment]);
  const doneTasks = doneTasksQuery.isSuccess && permissions.canDeployEnvironment ? doneTasksQuery.data : [];
  const versions = React.useMemo(() => new Map(doneTasks.map(task => [task.id, task.revision])), [doneTasks]);
  React.useLayoutEffect(() => {
    const remaining = selection.filter(task => versions.get(task.id) === task.revision);
    if (selection.length === remaining.length) return;
    setSelection(remaining);
    setTestsPassed(false);
  }, [selection, versions]);

  const openCreateForm = (kind: EnvironmentKind = "custom") => {
    setFormMode("create");
    setEditing(null);
    setForm(defaultForm(kind));
    setFormError(null);
    setFormOpen(true);
  };

  const openEditForm = (environment: EnvironmentView) => {
    setFormMode("edit");
    setEditing(environment);
    setForm(formFromView(environment));
    setFormError(null);
    setFormOpen(true);
  };

  const updateForm = <K extends keyof EnvironmentFormState>(
    key: K,
    value: EnvironmentFormState[K],
  ) => {
    setForm((previous) => ({ ...previous, [key]: value }));
  };

  const updateProvider = <K extends keyof ProviderFields>(key: K, value: ProviderFields[K]) => {
    setForm((previous) => ({ ...previous, provider: { ...previous.provider, [key]: value } }));
  };

  const handleSaveEnvironment = () => {
    if (blocked || !canManage(editing) || !currentQuery(queryClient, environmentsKey, environments)) return;
    if (!form.name.trim() || !form.slug.trim()) {
      setFormError(t("common.error.validation"));
      return;
    }
    if (
      form.provider.secretRef.trim() &&
      !/^(secret|env|vault|ref):\/\/\S+$/i.test(form.provider.secretRef.trim())
    ) {
      setFormError(t("environments.providerReferenceHint"));
      return;
    }
    const validProviderUrl = (value: string) =>
      /^https?:\/\/\S+$/i.test(value.trim()) && !value.includes("@");
    const provider = form.provider;
    if (provider.watch && (
      !permissions.canManagePushObservation || form.kind !== "alpha" || form.deployPolicy !== "auto" ||
      form.protected || form.targetBranch.trim() !== "dev" || form.targetTag.trim() ||
      provider.provider !== "gitea_actions" || provider.ref.trim() !== "dev" ||
      !/^[\w][\w.-]*\.ya?ml$/.test(provider.workflow.trim()) ||
      !provider.imageRepository.trim() || !provider.publishJob.trim() ||
      !validProviderUrl(form.url) || !validProviderUrl(provider.evidenceUrl) ||
      !validProviderUrl(provider.readinessUrl) ||
      !provider.readinessUrl.trim().startsWith(`${form.url.trim().replace(/\/+$/, "")}/`) ||
      !/^(secret|env|vault|ref):\/\/\S+$/i.test(provider.evidenceKey.trim()) ||
      provider.evidenceKey.trim() === provider.secretRef.trim()
    )) {
      setFormError(t("push.invalid"));
      return;
    }
    if (
      form.provider.provider === "gitea_actions" &&
      (!form.provider.baseUrl.trim() ||
        !validProviderUrl(form.provider.baseUrl) ||
        !form.provider.repository.trim() ||
        !form.provider.secretRef.trim())
    ) {
      setFormError(t("common.error.validation"));
      return;
    }
    if (form.provider.provider === "generic_webhook") {
      if (
        !form.provider.webhookUrl.trim() ||
        !validProviderUrl(form.provider.webhookUrl) ||
        !form.provider.secretRef.trim() ||
        !form.provider.statusUrl.trim() ||
        !validProviderUrl(form.provider.statusUrl) ||
        (form.provider.cancelUrl.trim() && !validProviderUrl(form.provider.cancelUrl))
      ) {
        setFormError(t("common.error.validation"));
        return;
      }
    }
    const order = Number(form.order);
    const approvals = Number(form.requiredApprovals);
    if (!/^-?\d+$/.test(form.order) || order < -2147483648 || order > 2147483647) {
      setFormError(t("environments.invalidOrder"));
      return;
    }
    if (!/^\d+$/.test(form.requiredApprovals) || !approvalNumber(approvals)) {
      setFormError(t("environments.invalidApprovals"));
      return;
    }
    const providerConfig = buildProviderConfig(
      form.provider,
      form.kind,
      formMode === "edit" ? editing?.provider_config : null,
    );
    setFormError(null);
    const key = formMode === "edit" && editing ? `save:${editing.id}` : "create";
    void runAction(
      key,
      async () => {
        if (formMode === "edit" && editing) {
          const input = {
            name: form.name.trim(),
            kind: form.kind,
            order,
            url: form.url.trim() ? form.url.trim() : null,
            target_branch: form.targetBranch.trim() ? form.targetBranch.trim() : null,
            target_tag: form.targetTag.trim() ? form.targetTag.trim() : null,
            deploy_policy: form.deployPolicy,
            provider_config: providerConfig,
            required_approvals: approvals,
            protected: form.protected,
            status: form.status,
            expected_revision: editing.revision,
          };
          checkEnvironmentWrite(projectId, input, await api.updateEnvironment(projectId, editing.id, input), editing.id);
        } else {
          const input = {
            name: form.name.trim(),
            slug: form.slug.trim(),
            kind: form.kind,
            order,
            ...(form.url.trim() ? { url: form.url.trim() } : {}),
            ...(form.targetBranch.trim() ? { target_branch: form.targetBranch.trim() } : {}),
            ...(form.targetTag.trim() ? { target_tag: form.targetTag.trim() } : {}),
            deploy_policy: form.deployPolicy,
            provider_config: providerConfig,
            required_approvals: approvals,
            protected: form.protected,
            status: form.status,
          };
          const created = checkEnvironmentWrite(projectId, input, await api.createEnvironment(projectId, input));
          setSelectedEnvironmentId(created.id);
        }
      },
      formMode === "edit" ? "environments.updated" : "environments.created",
      undefined, error => setFormError(localizedError(i18n, error)),
    ).then((result) => {
      if (result !== "rejected") setFormOpen(false);
    });
  };

  const handleDelete = () => {
    if (!canConfirmDelete || blocked || !currentQuery(queryClient, environmentsKey, environments)) return;
    const environment = deleteTarget;
    if (environment.id === selectedEnvironmentId && !currentHistory()) return;
    setConfirmationError(null);
    void runAction(
      `delete:${environment.id}`,
      () => api.deleteEnvironment(projectId, environment.id, environment.revision),
      "environments.deleted",
      undefined, showRejection,
    ).then((result) => {
      if (result !== "rejected") setDeleteTarget(null);
    });
  };

  const openDeployDialog = (environment: EnvironmentView) => {
    if (blocked || !permissions.canDeployEnvironment || environment.status !== "active" ||
        environment.kind === "production" || observesPush(environment)) return;
    if (environment.kind === "beta") {
      setBetaEnvironmentId(environment.id);
      setSelectedEnvironmentId(environment.id);
      betaPicker.current?.focus();
      return;
    }
    if (activeFor(environment).length || waitingForAlpha(environment)) return;
    setDeployTarget(environment);
    setDeploySourceType("commit");
    setDeployCommit("");
    setDeployRef(environment.target_branch ?? "");
    setDeployVersion("");
    setDeployReason("");
    setDeployError(null);
  };

  const handleTriggerDeployment = () => {
    if (!deployTarget || !canDeploy || blocked || !currentQuery(queryClient, environmentsKey, environments)) return;
    if (!/^[0-9a-fA-F]{40}$|^[0-9a-fA-F]{64}$/.test(deployCommit.trim())) {
      setDeployError(t("common.error.validation"));
      return;
    }
    if (
      (deploySourceType === "branch" || deploySourceType === "tag") &&
      !deployRef.trim()
    ) {
      setDeployError(t("common.error.validation"));
      return;
    }
    setDeployError(null);
    void runAction(
      `deploy:${deployTarget.id}`,
      async () => {
        const input = {
          expected_revision: deployTarget.revision,
          source_type: deploySourceType,
          commit_sha: deployCommit.trim().toLowerCase(),
          ...(deploySourceType === "branch" || deploySourceType === "tag"
            ? { source_ref: deployRef.trim() }
            : {}),
          ...(deployVersion.trim() ? { version_tag: deployVersion.trim() } : {}),
          ...(deployReason.trim() ? { reason: deployReason.trim() } : {}),
        };
        return checkTrigger(projectId, deployTarget.id, input, await api.triggerEnvironmentDeployment(projectId, deployTarget.id, input));
      },
      "environments.deploy.done",
      deployTarget,
      error => setDeployError(localizedError(i18n, error)),
    ).then((result) => {
      if (result !== "rejected") setDeployTarget(null);
    });
  };

  const handleRefreshDeployment = (
    environment: EnvironmentView,
    deployment: EnvironmentDeploymentView,
  ) => {
    if (!currentHistory() || !deployments.includes(deployment) || !canOperateDeploymentLane(environment, permissions)) return;
    if (!isActiveDeployment(deployment) || approvalOutstanding(environment, deployment)) return;
    void runAction(`refresh:${deployment.id}`, async () => {
      const reply = checkReceipt(projectId, environment.id,
        await api.refreshEnvironmentDeployment(projectId, environment.id, deployment.id), deployment.id);
      requireResponseMatch(sameBuild(reply, deployment));
      return reply;
    }, undefined, environment);
  };

  const handleCancelDeployment = () => {
    if (!cancelTarget || !selectedEnvironment || !canCancel || !currentHistory()) return;
    const environmentId = cancelTarget.environment_id;
    const reason = cancelReason.trim();
    setConfirmationError(null);
    void runAction(
      `cancel:${cancelTarget.id}`,
      async () => {
        const reply = checkCancel(projectId, environmentId, cancelTarget.id,
          await api.cancelEnvironmentDeployment(projectId, environmentId, cancelTarget.id, reason || undefined));
        requireResponseMatch(sameBuild(reply, cancelTarget));
        return reply;
      },
      undefined, selectedEnvironment, showRejection,
    ).then((result) => {
      if (result !== "rejected") {
        setCancelTarget(null);
        setCancelReason("");
      }
    });
  };

  const handleRollback = () => {
    if (!rollbackTarget || !canRollback || !currentHistory()) return;
    const { environment, deployment, expected_revision } = rollbackTarget;
    setConfirmationError(null);
    void runAction(
      `rollback:${deployment.id}`,
      async () =>
        checkRollback(projectId, environment.id, deployment.id, await api.rollbackEnvironmentDeployment(projectId, environment.id, {
          target_deployment_id: deployment.id,
          expected_revision,
          ...(rollbackReason.trim() ? { reason: rollbackReason.trim() } : {}),
        }), deployment),
      "environments.rollback.done",
      environment,
      showRejection,
    ).then((result) => {
      if (result !== "rejected") {
        setRollbackTarget(null);
        setRollbackReason("");
      }
    });
  };

  const toggleTask = (taskId: string) => {
    const revision = versions.get(taskId);
    if (revision === undefined || taskRemoved(queryClient, projectId, taskId)) return;
    setTestsPassed(false);
    setSelection(previous =>
      previous.some(task => task.id === taskId)
        ? previous.filter(task => task.id !== taskId)
        : [...previous, { id: taskId, revision }],
    );
  };

  const currentBeta = () => {
    if (!permissions.canDeployEnvironment || pending !== null || !betaReady) return false;
    return currentQuery(queryClient, environmentsKey, environments) && currentQuery(queryClient, candidatesKey, candidates);
  };

  const handleCreateCandidate = () => {
    if (!beta || !currentBeta()) return;
    const current = queryClient.getQueryState<CandidateTask[]>(queryKeys.candidateTasks(projectId));
    if (current?.status !== "success" || current.fetchStatus !== "idle" || current.isInvalidated || current.data !== doneTasks ||
        selection.some(task => taskRemoved(queryClient, projectId, task.id) || versions.get(task.id) !== task.revision ||
          observedTaskRevision(queryClient, projectId, task.id) > task.revision)) return;
    if (
      !candidateName.trim() ||
      selectedTaskIds.length === 0 ||
      !testsPassed ||
      !testSummary.trim()
    ) {
      setCandidateError(t("environments.beta.candidateRequired"));
      return;
    }
    setCandidateError(null);
    void runAction(
      "candidate:create",
      async () => {
        const input = {
          name: candidateName.trim(),
          task_ids: selectedTaskIds,
          expected_task_revisions: selection.map(task => task.revision),
          tests_passed: testsPassed,
          test_summary: testSummary.trim(),
          environment_id: beta.id,
          expected_revision: beta.revision,
        };
        checkFreeze(projectId, input, await api.createEnvironmentCandidate(projectId, input));
        setCandidateName("");
        setSelection([]);
        setTestsPassed(false);
        setTestSummary("");
      },
      "environments.beta.frozen",
    ).then(() => setTestsPassed(false));
  };

  const handlePromote = (candidate: EnvironmentCandidateView) => {
    if (!beta || !currentBeta() || !candidates.includes(candidate) ||
        !verifiedCandidate(candidate, beta.id) || !canPromote(candidate, betaActive)) return;
    void runAction(
      `promote:${candidate.id}`,
      async () => {
        const reply = await api.promoteEnvironmentCandidate(projectId, beta.id, candidate.id, {
          expected_revision: beta.revision,
        });
        return checkPromotion(projectId, beta.id, candidate.id, reply, candidate.manifest.head_commit);
      },
      "environments.beta.promoted",
      beta,
    ).then(() => setTestsPassed(false));
  };

  const listErrorState = isRevokedError(environmentsQuery.error)
    ? "revoked"
    : isNetworkError(environmentsQuery.error)
      ? "offline"
      : "error";

  return (
    <section
      data-hub-view="environments"
      data-update-pending={pending !== null || Boolean(formOpen || deployTarget || rollbackTarget || cancelTarget ||
        candidateName || selectedTaskIds.length || testsPassed || testSummary)}
      aria-label={t("environments.title")}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-canvas"
    >
      <div className="flex flex-wrap items-center gap-2 border-b border-subtle bg-toolbar px-2 py-1.5">
        <h2 className="text-sm font-semibold text-primary">{t("environments.title")}</h2>
        <Badge variant="outline" data-environment-count={environments.length}>
          {i18n.formatNumber(environments.length)}
        </Badge>
        <div className="ml-auto flex flex-wrap items-center gap-1.5">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => void refreshStatus()}
            aria-label={t("environments.refresh")}
            disabled={pending !== null}
            className="motion-reduce:transition-none"
          >
            <RefreshCw className="size-3.5" aria-hidden="true" />
            {t("environments.refresh")}
          </Button>
          {permissions.canManageEnvironments && environmentsQuery.isSuccess ? (
            <Button
              variant="primary"
              size="sm"
              onClick={() => openCreateForm("custom")}
              disabled={blocked}
              data-environments-add="true"
              className="motion-reduce:transition-none"
            >
              <Plus className="size-3.5" aria-hidden="true" />
              {t("environments.add")}
            </Button>
          ) : null}
        </div>
      </div>

      {notice ? (
        <div
          role="status"
          aria-live="polite"
          data-environments-notice={notice}
          className="shrink-0 border-b border-success-border bg-success-bg px-3 py-1.5 text-xs text-success"
        >
          {t(notice)}
        </div>
      ) : null}
      {actionError || check ? (
        <div
          role="alert"
          data-environments-action-error="true"
          className="shrink-0 border-b border-danger-border bg-danger-bg px-3 py-1.5 text-xs text-danger"
        >
          {actionError ? localizedError(i18n, actionError) : t("environments.deploy.checkResult")}
          {check && !check.beta && actionError ? ` ${t("environments.deploy.checkResult")}` : null}
        </div>
      ) : null}

      <div className="min-h-0 flex-1 overflow-y-auto p-3">
        <AcceptancePanel api={api} projectId={projectId} canReview={permissions.canReviewHuman} />
        {environmentsQuery.isPending ? (
          <p role="status" className="text-xs text-secondary">
            {t("environments.loading")}
          </p>
        ) : environmentsQuery.error ? (
          <div
            role="alert"
            data-hub-state={listErrorState}
            className="grid gap-2 rounded-md border border-danger-border bg-danger-bg p-3 text-xs text-danger"
          >
            <p>{localizedError(i18n, environmentsQuery.error)}</p>
            <div>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void environmentsQuery.refetch()}
              >
                {t("common.retry")}
              </Button>
            </div>
          </div>
        ) : environments.length === 0 ? (
          <div
            data-hub-state="empty"
            data-environments-empty="true"
            className="grid gap-2 rounded-md border border-dashed border-default bg-panel p-4 text-sm text-secondary"
          >
            <p>{t("environments.empty")}</p>
            {permissions.canManageEnvironments ? (
              <div>
                <Button
                  variant="primary"
                  size="sm"
                  onClick={() => openCreateForm("alpha")}
                  disabled={blocked}
                  className="motion-reduce:transition-none"
                >
                  <Plus className="size-3.5" aria-hidden="true" />
                  {t("environments.add")}
                </Button>
              </div>
            ) : null}
          </div>
        ) : (
          <div className="grid gap-3">
            <ul role="list" aria-label={t("environments.title")} className="grid gap-2">
              {environments.map((environment) => (
                <li key={environment.id}>
                  <EnvironmentCard
                    api={api}
                    projectId={projectId}
                    environments={environments}
                    environment={environment}
                    permissions={permissions}
                    selected={environment.id === selectedEnvironmentId}
                    blocked={blocked}
                    active={activeFor(environment)}
                    voted={voted(environment)}
                    lockedHistory={!!check?.history && environments.some(env => env.id === check.history)}
                    onSelect={() => setSelectedEnvironmentId(environment.id)}
                    onEdit={() => openEditForm(environment)}
                    onDelete={canDelete(environment) ? () => { setConfirmationError(null); setDeleteTarget(environment); } : undefined}
                    onDeploy={() => openDeployDialog(environment)}
                    onAction={runAction}
                  />
                </li>
              ))}
            </ul>

            {selectedEnvironment ? (
              <section
                aria-label={t("environments.timeline")}
                data-environment-detail={selectedEnvironment.id}
                className="grid gap-2 rounded-md border border-subtle bg-panel p-3"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <h3 className="text-xs font-semibold text-primary">
                    {t("environments.deployments")} — {selectedEnvironment.name}
                  </h3>
                </div>
                {deploymentsQuery.isPending ? (
                  <p className="text-xs text-secondary">{t("common.loading")}</p>
                ) : deploymentsQuery.error ? (
                  <p role="alert" className="text-xs text-danger">
                    {localizedError(i18n, deploymentsQuery.error)}
                  </p>
                ) : deployments.length === 0 ? (
                  <p data-environments-deployments-empty="true" className="text-xs text-muted">
                    {t("environments.deployments.empty")}
                  </p>
                ) : (
                  <ul role="list" className="grid gap-1.5">
                    {deployments.map((deployment) => (
                      <li
                        key={deployment.id}
                        data-deployment-id={deployment.id}
                        data-deployment-status={deployment.status}
                        className="grid gap-1 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-xs"
                      >
                        <div className="flex flex-wrap items-center gap-2">
                          <Badge variant={STATUS_TONE[deployment.status]}>
                            {t(`environments.status.${deployment.status}`)}
                          </Badge>
                          <span className="font-mono text-xs text-secondary">
                            {shortSha(deployment.commit_sha)}
                          </span>
                          {deployment.version_tag ? (
                            <span className="text-secondary">{deployment.version_tag}</span>
                          ) : null}
                          {approvalOutstanding(selectedEnvironment, deployment) ? (
                            <span data-deployment-awaiting-approval="true" className="text-warning">
                              {t("environments.awaitingApproval")}
                            </span>
                          ) : null}
                          <span className="text-muted">
                            {i18n.formatDate(deployment.updated_at)}
                          </span>
                          <div className="ml-auto flex flex-wrap items-center gap-1">
                            {canOperateDeploymentLane(selectedEnvironment, permissions) &&
                            isActiveDeployment(deployment) ? (
                              <>
                                {!approvalOutstanding(selectedEnvironment, deployment) ? (
                                  <Button
                                    variant="ghost"
                                    size="sm"
                                    onClick={() =>
                                      handleRefreshDeployment(selectedEnvironment, deployment)
                                    }
                                    disabled={!historyReady}
                                  >
                                    {t("environments.refresh")}
                                  </Button>
                                ) : null}
                                <Button
                                  variant="ghost"
                                  size="sm"
                                  onClick={() => {
                                    setConfirmationError(null);
                                    setCancelTarget(deployment);
                                    setCancelReason("");
                                  }}
                                  disabled={!historyReady}
                                >
                                  {t("environments.cancel")}
                                </Button>
                              </>
                            ) : null}
                            {isConfirmed(deployment) && selectedEnvironment.status === "active" &&
                            deployment.id !== selectedEnvironment.current_deployment_id &&
                            canOperateDeploymentLane(selectedEnvironment, permissions) ? (
                              <Button
                                variant="ghost"
                                size="sm"
                                onClick={() => {
                                  setConfirmationError(null);
                                  setRollbackTarget({
                                    environment: selectedEnvironment,
                                    deployment,
                                    expected_revision: selectedEnvironment.revision,
                                  });
                                  setRollbackReason("");
                                }}
                                disabled={!historyReady || selectedActive.length > 0 || waitingForAlpha(selectedEnvironment)}
                              >
                                <RotateCcw className="size-3.5" aria-hidden="true" />
                                {t("environments.rollback")}
                              </Button>
                            ) : null}
                          </div>
                        </div>
                        {deployment.error ? (
                          <p className="text-danger">{deployment.error}</p>
                        ) : null}
                        {deployment.external_run_url ? (
                          safeExternalLink(deployment.external_run_url) ? (
                            <a
                              href={safeExternalLink(deployment.external_run_url) ?? undefined}
                              target="_blank"
                              rel="noreferrer"
                              className="text-brand underline underline-offset-2"
                            >
                              {deployment.external_run_url}
                            </a>
                          ) : (
                            <span
                              data-unsafe-provider-url="true"
                              className="break-all text-muted"
                            >
                              {t("environments.unavailableLink")}
                            </span>
                          )
                        ) : null}
                      </li>
                    ))}
                  </ul>
                )}
                <div className="mt-1 border-t border-subtle pt-2">
                  <h4 className="mb-1 text-xs font-semibold text-secondary">
                    {t("environments.timeline")}
                  </h4>
                  {eventsQuery.isPending ? (
                    <p className="text-xs text-secondary">{t("common.loading")}</p>
                  ) : eventsQuery.error ? (
                    <div
                      role="alert"
                      data-environments-timeline-error="true"
                      className="grid gap-1 rounded-sm border border-danger-border bg-danger-bg p-2 text-xs text-danger"
                    >
                      <p>{localizedError(i18n, eventsQuery.error)}</p>
                      <div>
                        <Button
                          variant="secondary"
                          size="sm"
                          onClick={() => void eventsQuery.refetch()}
                        >
                          {t("common.retry")}
                        </Button>
                      </div>
                    </div>
                  ) : sortedEvents.length === 0 ? (
                    <p data-environments-timeline-empty="true" className="text-xs text-muted">
                      {t("environments.timeline.empty")}
                    </p>
                  ) : (
                    <ol role="list" className="grid gap-1 text-xs">
                      {sortedEvents.map((event) => {
                        const transient = event.event_type === "status_observation_failed";
                        const confirmationRejected =
                          event.event_type === "provider_confirmation_rejected";
                        const errorCode = deploymentEventErrorCode(event);
                        return (
                          <li
                            key={event.id}
                            data-environment-event={event.event_type}
                            data-environment-event-id={event.id}
                            data-environment-event-transient={transient ? "true" : undefined}
                            className={cn(
                              "flex flex-wrap items-center gap-2 rounded-sm border border-subtle bg-panel-raised px-2 py-1",
                              transient && "border-warning/50",
                            )}
                          >
                            <span className="text-muted">{i18n.formatDate(event.created_at)}</span>
                            <span className="font-mono text-xs text-secondary">
                              {event.event_type}
                            </span>
                            {transient ? (
                              <>
                                <Badge variant="warning">
                                  {t("environments.timeline.transient")}
                                </Badge>
                                <span data-event-transient-note="true">
                                  {t("environments.event.statusObservationFailed")}
                                </span>
                              </>
                            ) : null}
                            {confirmationRejected ? (
                              <span data-event-confirmation-rejected="true">
                                {t("environments.event.providerConfirmationRejected")}
                              </span>
                            ) : null}
                            {errorCode ? (
                              <span
                                data-event-error-code="true"
                                className="font-mono text-xs text-danger"
                              >
                                {errorCode}
                              </span>
                            ) : null}
                            {event.from_status && event.to_status ? (
                              <span>
                                {t(`environments.status.${event.from_status}`)} →{" "}
                                {t(`environments.status.${event.to_status}`)}
                              </span>
                            ) : null}
                            <span className="ml-auto font-mono text-xs text-muted">
                              {shortSha(event.actor_id)}
                            </span>
                          </li>
                        );
                      })}
                    </ol>
                  )}
                </div>
              </section>
            ) : null}

            <BetaCandidateSection
              environments={environments}
              betaPicker={betaPicker}
              betaEnvironmentId={betaEnvironmentId}
              betaReady={betaReady}
              betaActive={betaActive}
              checkBetaResult={check?.beta ?? false}
              onBetaEnvironmentChange={setBetaEnvironmentId}
              permissions={permissions}
              doneTasks={doneTasks}
              doneTasksLoading={doneTasksQuery.isPending}
              checkingTasks={doneTasksQuery.fetchStatus !== "idle"}
              doneTasksError={doneTasksQuery.error}
              onRetryDoneTasks={() => void doneTasksQuery.refetch()}
              candidates={candidates}
              candidatesLoading={candidatesQuery.isPending}
              candidatesError={candidatesQuery.error}
              onRetryCandidates={() => void candidatesQuery.refetch()}
              candidateName={candidateName}
              onCandidateNameChange={setCandidateName}
              selectedTaskIds={selectedTaskIds}
              onToggleTask={toggleTask}
              testsPassed={testsPassed}
              onTestsPassedChange={setTestsPassed}
              testSummary={testSummary}
              onTestSummaryChange={setTestSummary}
              candidateError={candidateError}
              pending={pending}
              onCreate={handleCreateCandidate}
              onPromote={handlePromote}
            />
          </div>
        )}
      </div>

      {/* Create / edit environment dialog */}
      <Dialog open={formOpen} onOpenChange={(open) => pending === null && setFormOpen(open)}>
        <DialogContent className="max-h-[85vh] max-w-lg overflow-y-auto">
          <DialogHeader>
            <DialogTitle>
              {formMode === "edit" ? t("environments.editTitle") : t("environments.createTitle")}
            </DialogTitle>
          </DialogHeader>
          <fieldset className="grid min-w-0 gap-2" disabled={pending !== null}>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-name">
              {t("environments.name")}
              <Input
                id="env-form-name"
                value={form.name}
                onChange={(event) => updateForm("name", event.target.value)}
                required
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-slug">
              {t("environments.slug")}
              <Input
                id="env-form-slug"
                value={form.slug}
                disabled={formMode === "edit"}
                onChange={(event) => updateForm("slug", event.target.value)}
                required
              />
            </label>
            <div className="grid grid-cols-2 gap-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-kind">
                {t("environments.kind")}
                <Select
                  id="env-form-kind"
                  disabled={form.provider.watch}
                  value={form.kind}
                  onChange={(event) => {
                    const kind = event.target.value as EnvironmentKind;
                    setForm((previous) => ({
                      ...previous,
                      kind,
                      deployPolicy:
                        kind === "production"
                          ? "approval"
                          : kind === "alpha"
                            ? "auto"
                            : "manual",
                      protected: kind === "production" ? true : previous.protected,
                    }));
                  }}
                >
                  {ENVIRONMENT_KINDS.map((kind) => (
                    <option
                      key={kind}
                      value={kind}
                      disabled={
                        formMode === "edit" &&
                        editing !== null &&
                        ((editing.kind === "production" && kind !== "production") ||
                          (editing.kind !== "production" && kind === "production"))
                      }
                    >
                      {t(`environments.kind.${kind}`)}
                    </option>
                  ))}
                </Select>
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-policy">
                {t("environments.policy")}
                <Select
                  id="env-form-policy"
                  disabled={form.provider.watch}
                  value={form.deployPolicy}
                  onChange={(event) => updateForm("deployPolicy", event.target.value as DeployPolicy)}
                >
                  {DEPLOY_POLICIES.map((policy) => (
                    <option
                      key={policy}
                      value={policy}
                      disabled={
                        (policy === "auto" && form.kind !== "alpha") ||
                        (policy === "approval" && form.kind !== "production") ||
                        (form.kind === "production" && policy !== "approval")
                      }
                    >
                      {t(`environments.policy.${policy}`)}
                    </option>
                  ))}
                </Select>
              </label>
            </div>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-url">
              {t("environments.url")}
              <Input
                id="env-form-url"
                value={form.url}
                onChange={(event) => updateForm("url", event.target.value)}
                placeholder="https://alpha.example.invalid"
              />
            </label>
            <div className="grid grid-cols-2 gap-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-branch">
                {t("environments.branch")}
                <Input
                  id="env-form-branch"
                  disabled={form.provider.watch}
                  value={form.targetBranch}
                  onChange={(event) => updateForm("targetBranch", event.target.value)}
                  placeholder="dev"
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-tag">
                {t("environments.tag")}
                <Input
                  id="env-form-tag"
                  disabled={form.provider.watch}
                  value={form.targetTag}
                  onChange={(event) => updateForm("targetTag", event.target.value)}
                />
              </label>
            </div>
            <div className="grid grid-cols-2 gap-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-order">
                {t("environments.order")}
                <Input
                  id="env-form-order"
                  type="number"
                  value={form.order}
                  onChange={(event) => updateForm("order", event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-approvals">
                {t("environments.requiredApprovals")}
                <Input
                  id="env-form-approvals"
                  type="number"
                  min={1}
                  max={10}
                  value={form.requiredApprovals}
                  onChange={(event) => updateForm("requiredApprovals", event.target.value)}
                />
              </label>
            </div>
            <label className="flex items-center gap-2 text-xs text-secondary" htmlFor="env-form-protected">
              <input
                id="env-form-protected"
                type="checkbox"
                checked={form.protected}
                disabled={form.kind === "production" || form.provider.watch}
                onChange={(event) => updateForm("protected", event.target.checked)}
              />
              {t("environments.protected")}
            </label>
            <div className="grid grid-cols-2 gap-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-status">
                {t("environments.status")}
                <Select
                  id="env-form-status"
                  value={form.status}
                  onChange={(event) =>
                    updateForm("status", event.target.value as EnvironmentFormState["status"])
                  }
                >
                  <option value="active">{t("environments.status.active")}</option>
                  <option value="disabled">{t("environments.status.disabled")}</option>
                </Select>
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-provider">
                {t("environments.provider")}
                <Select
                  id="env-form-provider"
                  disabled={form.provider.watch}
                  value={form.provider.provider}
                  onChange={(event) => updateProvider("provider", event.target.value)}
                >
                  <option value="gitea_actions">Gitea Actions</option>
                  <option value="generic_webhook">Generic webhook</option>
                </Select>
              </label>
            </div>
            {permissions.canManagePushObservation && form.kind === "alpha" && form.provider.provider === "gitea_actions" && (
              <div className="grid gap-1">
                <label className="flex items-center gap-2 text-xs font-medium text-primary">
                  <input
                    type="checkbox"
                    checked={form.provider.watch}
                    onChange={(event) => {
                      const watch = event.target.checked;
                      setForm((previous) => toggleWatch(previous, watch));
                    }}
                  />
                  {t("push.watch")}
                </label>
                {form.provider.watch && <p className="text-xs text-secondary">{t("push.hint")}</p>}
                {!form.provider.watch && editing && observesPush(editing) && (
                  <p className="text-xs text-warning" role="status">
                    {t(form.deployPolicy === "auto" ? "push.leaveAutomatic" : "push.leaveManual")}
                  </p>
                )}
              </div>
            )}
            {form.provider.provider === "gitea_actions" ? (
              <div className="grid grid-cols-2 gap-2">
                <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-base-url">
                  {t("environments.provider.baseUrl")}
                  <Input
                    id="env-form-base-url"
                    value={form.provider.baseUrl}
                    onChange={(event) => updateProvider("baseUrl", event.target.value)}
                    placeholder="https://gitea.example.invalid"
                  />
                </label>
                <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-repository">
                  {t("environments.provider.repository")}
                  <Input
                    id="env-form-repository"
                    value={form.provider.repository}
                    onChange={(event) => updateProvider("repository", event.target.value)}
                    placeholder="org/repo"
                  />
                </label>
                <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-workflow">
                  {t("environments.provider.workflow")}
                  <Input
                    id="env-form-workflow"
                    value={form.provider.workflow}
                    onChange={(event) => updateProvider("workflow", event.target.value)}
                    placeholder={form.provider.watch ? "ci.yml" : ".gitea/workflows/deploy.yml"}
                  />
                </label>
                <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-ref">
                  {t("environments.provider.ref")}
                  <Input
                    id="env-form-ref"
                    disabled={form.provider.watch}
                    value={form.provider.ref}
                    onChange={(event) => updateProvider("ref", event.target.value)}
                    placeholder="dev"
                  />
                </label>
                <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-image">
                  {t("environments.provider.imageRepository")}
                  <Input
                    id="env-form-image"
                    value={form.provider.imageRepository}
                    onChange={(event) => updateProvider("imageRepository", event.target.value)}
                    placeholder="registry.example.invalid/org/app"
                  />
                </label>
              </div>
            ) : null}
            {form.provider.watch && (
              <div className="grid gap-2">
                {(["publishJob", "evidenceUrl", "readinessUrl", "evidenceKey"] as const).map((field) => (
                  <label key={field} className="grid gap-1 text-xs text-secondary" htmlFor={`env-form-${field}`}>
                    {t(`push.${field}`)}
                    <Input
                      id={`env-form-${field}`}
                      value={form.provider[field]}
                      onChange={(event) => updateProvider(field, event.target.value)}
                      placeholder={field === "evidenceKey" ? "secret://atrium/receipts" : undefined}
                      required
                    />
                  </label>
                ))}
              </div>
            )}
            {form.provider.provider === "generic_webhook" ? (
              <div className="grid gap-2">
                <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-webhook-url">
                  {t("environments.provider.webhookUrl")}
                  <Input
                    id="env-form-webhook-url"
                    value={form.provider.webhookUrl}
                    onChange={(event) => updateProvider("webhookUrl", event.target.value)}
                    placeholder="https://ci.example.invalid/hooks/deploy"
                    required
                  />
                </label>
                <div className="grid grid-cols-2 gap-2">
                  <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-status-url">
                    {t("environments.provider.statusUrl")}
                    <Input
                      id="env-form-status-url"
                      value={form.provider.statusUrl}
                      onChange={(event) => updateProvider("statusUrl", event.target.value)}
                      placeholder="https://ci.example.invalid/status/1"
                      required
                    />
                  </label>
                  <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-cancel-url">
                    {t("environments.provider.cancelUrl")}
                    <Input
                      id="env-form-cancel-url"
                      value={form.provider.cancelUrl}
                      onChange={(event) => updateProvider("cancelUrl", event.target.value)}
                      placeholder="https://ci.example.invalid/hooks/cancel"
                    />
                  </label>
                </div>
                <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-webhook-image">
                  {t("environments.provider.imageRepository")}
                  <Input
                    id="env-form-webhook-image"
                    value={form.provider.imageRepository}
                    onChange={(event) => updateProvider("imageRepository", event.target.value)}
                    placeholder="registry.example.invalid/org/app"
                  />
                </label>
              </div>
            ) : null}
            <label className="grid gap-1 text-xs text-secondary" htmlFor="env-form-secret-ref">
              {t("environments.providerReference")}
              <Input
                id="env-form-secret-ref"
                value={form.provider.secretRef}
                onChange={(event) => updateProvider("secretRef", event.target.value)}
                placeholder="secret://atrium/gitea-token"
              />
              <span className="text-xs text-muted">
                {t("environments.providerReferenceHint")}
              </span>
            </label>
            {formError ? (
              <p role="alert" data-environments-form-error="true" className="text-xs text-danger">
                {formError}
              </p>
            ) : null}
          </fieldset>
          <DialogFooter>
            <Button variant="ghost" disabled={pending !== null} onClick={() => setFormOpen(false)}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={handleSaveEnvironment}
              disabled={!canManage(editing) || blocked}
              data-environments-save="true"
            >
              {pending ? t("environments.saving") : t("environments.save")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Only alpha and custom lanes accept a manual commit. */}
      <Dialog open={deployTarget !== null} onOpenChange={(open) => !open && pending === null && setDeployTarget(null)}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>
              {t("environments.deploy.title", { name: deployTarget?.name ?? "" })}
            </DialogTitle>
            <DialogDescription>{t("environments.deploy.desc")}</DialogDescription>
          </DialogHeader>
          {deployTarget ? (
            <fieldset className="grid min-w-0 gap-2" disabled={pending !== null}>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="env-deploy-source">
                {t("environments.deploy.sourceType")}
                <Select
                  id="env-deploy-source"
                  value={deploySourceType}
                  onChange={(event) =>
                    setDeploySourceType(event.target.value as DeploymentSourceType)
                  }
                >
                  <option value="commit">{t("environments.source.commit")}</option>
                  <option value="tag">{t("environments.source.tag")}</option>
                  <option value="branch">{t("environments.source.branch")}</option>
                </Select>
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="env-deploy-commit">
                {t("environments.deploy.commit")}
                <Input
                  id="env-deploy-commit"
                  value={deployCommit}
                  onChange={(event) => setDeployCommit(event.target.value)}
                  placeholder="40 or 64 hex commit sha"
                />
              </label>
              {deploySourceType === "branch" || deploySourceType === "tag" ? (
                <label className="grid gap-1 text-xs text-secondary" htmlFor="env-deploy-ref">
                  {t("environments.deploy.ref")}
                  <Input
                    id="env-deploy-ref"
                    value={deployRef}
                    onChange={(event) => setDeployRef(event.target.value)}
                  />
                </label>
              ) : null}
              <label className="grid gap-1 text-xs text-secondary" htmlFor="env-deploy-version">
                {t("environments.deploy.version")}
                <Input
                  id="env-deploy-version"
                  value={deployVersion}
                  onChange={(event) => setDeployVersion(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="env-deploy-reason">
                {t("environments.deploy.reason")}
                <Input
                  id="env-deploy-reason"
                  value={deployReason}
                  onChange={(event) => setDeployReason(event.target.value)}
                />
              </label>
              {deployError ? (
                <p role="alert" data-environments-deploy-error="true" className="text-xs text-danger">
                  {deployError}
                </p>
              ) : null}
            </fieldset>
          ) : null}
          <DialogFooter>
            <Button variant="ghost" disabled={pending !== null} onClick={() => setDeployTarget(null)}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={handleTriggerDeployment}
              disabled={!canDeploy || blocked}
              data-environments-deploy-submit="true"
            >
              {t("environments.deploy.submit")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={deleteTarget !== null}
        onOpenChange={(open) => !open && pending === null && setDeleteTarget(null)}
        title={t("environments.deleteTitle")}
        description={<>
          <strong className="block break-all">{deleteTarget?.name}</strong>
          {t("environments.deleteDesc")}
          {confirmationError && <span role="alert" className="block text-danger">{confirmationError}</span>}
        </>}
        confirmLabel={t("environments.delete")}
        cancelLabel={t("common.cancel")}
        tone="destructive"
        loading={pending !== null}
        confirmDisabled={blocked || !canConfirmDelete || (deleteTarget.id === selectedEnvironmentId && !historyReady)}
        onCancel={() => setDeleteTarget(null)}
        onConfirm={handleDelete}
      />

      <Dialog open={cancelTarget !== null} onOpenChange={(open) => !open && pending === null && setCancelTarget(null)}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("environments.cancel")}</DialogTitle>
          </DialogHeader>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="env-cancel-reason">
            {t("environments.cancelReason")}
            <Input
              id="env-cancel-reason"
              disabled={pending !== null}
              value={cancelReason}
              onChange={(event) => setCancelReason(event.target.value)}
            />
          </label>
          {confirmationError && <p role="alert" className="text-xs text-danger">{confirmationError}</p>}
          <DialogFooter>
            <Button variant="ghost" disabled={pending !== null} onClick={() => setCancelTarget(null)}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="danger"
              onClick={handleCancelDeployment}
              disabled={!historyReady || !canCancel}
              data-environments-cancel-confirm="true"
            >
              {t("environments.cancel")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={rollbackTarget !== null} onOpenChange={(open) => !open && pending === null && setRollbackTarget(null)}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("environments.rollback.title")}</DialogTitle>
            <DialogDescription>{t("environments.rollback.desc")}</DialogDescription>
          </DialogHeader>
          {rollbackTarget ? (
            <div
              data-rollback-confirm-target={rollbackTarget.deployment.id}
              data-rollback-confirm-revision={rollbackTarget.expected_revision}
              className="grid gap-1 rounded-sm border border-subtle bg-panel-raised p-2 text-xs"
            >
              <span className="text-muted">{t("environments.rollback.target")}:</span>
              <span className="font-mono text-xs">
                {rollbackTarget.deployment.commit_sha}
              </span>
              <span className="text-muted">
                {t("environments.rollback.confirmRevision", {
                  revision: rollbackTarget.expected_revision,
                })}
              </span>
            </div>
          ) : null}
          <label className="grid gap-1 text-xs text-secondary" htmlFor="env-rollback-reason">
            {t("environments.rollback.reason")}
            <Input
              id="env-rollback-reason"
              disabled={pending !== null}
              value={rollbackReason}
              onChange={(event) => setRollbackReason(event.target.value)}
            />
          </label>
          {confirmationError && <p role="alert" className="text-xs text-danger">{confirmationError}</p>}
          <DialogFooter>
            <Button variant="ghost" disabled={pending !== null} onClick={() => setRollbackTarget(null)}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={handleRollback}
              disabled={!historyReady || !canRollback}
              data-environments-rollback-confirm="true"
            >
              {t("environments.rollback.confirm")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  );
}

function EnvironmentCard({
  api,
  projectId,
  environments,
  environment,
  permissions,
  selected,
  blocked,
  active,
  voted,
  lockedHistory,
  onSelect,
  onEdit,
  onDelete,
  onDeploy,
  onAction,
}: {
  api: HubApi;
  projectId: string;
  environments: EnvironmentView[];
  environment: EnvironmentView;
  permissions: HubPermissions;
  selected: boolean;
  blocked: boolean;
  active: EnvironmentDeploymentView[];
  voted: boolean;
  lockedHistory: boolean;
  onSelect: () => void;
  onEdit: () => void;
  onDelete: (() => void) | undefined;
  onDeploy: () => void;
  onAction: RunEnvironmentAction;
}) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const last = environment.last_deployment ?? null;
  const current = currentDeployment(environment);
  const isProduction = environment.kind === "production";
  const watching = observesPush(environment);
  const knownHistory = last || (!environment.pending_alpha && !environment.unresolved_dispatch);
  return (
    <article
      data-environment-id={environment.id}
      data-environment-kind={environment.kind}
      data-environment-status={environment.status}
      data-environment-revision={environment.revision}
      aria-current={selected ? "true" : undefined}
      className={cn(
        "grid gap-2 rounded-md border bg-panel p-3 text-xs",
        selected ? "border-brand" : "border-subtle",
      )}
    >
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={onSelect}
          disabled={lockedHistory && !selected}
          aria-label={t("environments.select", { name: environment.name })}
          className="rounded-sm text-left text-sm font-semibold text-primary underline-offset-2 hover:underline focus-visible:outline-2 focus-visible:outline-brand"
        >
          {environment.name}
        </button>
        <Badge variant="outline">{t(`environments.kind.${environment.kind}`)}</Badge>
        <Badge variant={ENV_STATUS_TONE[environment.status] ?? "neutral"}>
          {t(`environments.status.${environment.status}`)}
        </Badge>
        <Badge variant={environment.deploy_policy === "auto" ? "info" : "outline"}>
          {watching ? t("push.readOnly") : t(`environments.policy.${environment.deploy_policy}`)}
        </Badge>
        {environment.protected ? (
          <Badge variant="warning">{t("environments.protected")}</Badge>
        ) : null}
        <div className="ml-auto flex flex-wrap items-center gap-1">
          {!watching && !isProduction && permissions.canDeployEnvironment && environment.status === "active" ? (
            <Button
              variant="secondary"
              size="sm"
              onClick={onDeploy}
              disabled={blocked || waitingForAlpha(environment) || (environment.kind !== "beta" && active.length > 0)}
              data-environment-deploy={environment.id}
            >
              {t(environment.kind === "beta" ? "environments.beta.choose" : "environments.deploy")}
            </Button>
          ) : null}
          {permissions.canManageEnvironments && (!watching || permissions.canManagePushObservation) ? (
            <>
              <Button
                variant="ghost"
                size="sm"
                onClick={onEdit}
                disabled={blocked}
                data-environment-edit={environment.id}
              >
                {t("environments.edit")}
              </Button>
              {onDelete && (
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={onDelete}
                  disabled={blocked}
                  data-environment-delete={environment.id}
                >
                  <Trash2 className="size-3.5" aria-hidden="true" />
                  {t("environments.delete")}
                </Button>
              )}
            </>
          ) : null}
        </div>
      </div>
      <div className="flex flex-wrap items-center gap-3 text-secondary">
        {environment.url ? (
          safeExternalLink(environment.url) ? (
            <a
              href={safeExternalLink(environment.url) ?? undefined}
              target="_blank"
              rel="noreferrer"
              className="text-brand underline underline-offset-2"
            >
              {environment.url}
            </a>
          ) : (
            <span data-unsafe-environment-url="true" className="break-all text-muted">
              {t("environments.unavailableLink")}
            </span>
          )
        ) : null}
        {environment.target_branch ? (
          <span>
            {t("environments.branch")}: <span className="font-mono">{environment.target_branch}</span>
          </span>
        ) : null}
        {environment.target_tag ? (
          <span>
            {t("environments.tag")}: <span className="font-mono">{environment.target_tag}</span>
          </span>
        ) : null}
      </div>
      {current ? (
        <div
          data-environment-current-deployment={current.id}
          className="flex flex-wrap items-center gap-2"
        >
          <span className="text-muted">{t("environments.current")}:</span>
          <Badge variant={STATUS_TONE[current.status]}>{t(`environments.status.${current.status}`)}</Badge>
          <span className="font-mono text-xs text-secondary">{shortSha(current.commit_sha)}</span>
          {current.version_tag && <span className="text-secondary">{current.version_tag}</span>}
        </div>
      ) : null}
      {watching && environment.push_observation && <PushProgress observation={environment.push_observation} />}
      {knownHistory && (!watching || !current) && <div
        data-environment-last-deployment={last?.id ?? "none"}
        className="flex flex-wrap items-center gap-2"
      >
        <span className="text-muted">{t("environments.lastDeployment")}:</span>
        {last ? (
          <>
            <Badge variant={STATUS_TONE[last.status]}>
              {t(`environments.status.${last.status}`)}
            </Badge>
            <span className="font-mono text-xs text-secondary">
              {shortSha(last.commit_sha)}
            </span>
            {last.version_tag ? <span className="text-secondary">{last.version_tag}</span> : null}
          </>
        ) : (
          <span data-environment-not-deployed="true" className="text-secondary">
            {t("environments.notDeployed")}
          </span>
        )}
      </div>}
      {!isProduction && active.length > 0 && (
        <p className="text-secondary">{t("environments.busy")}</p>
      )}
      {environment.pending_alpha && <p className="text-secondary">{t("environments.pendingAlpha")}</p>}
      {environment.unresolved_dispatch && <p role="alert" className="text-warning">{t("environments.unresolved")}</p>}
      {isProduction ? (
        <ProductionPanel
          api={api}
          projectId={projectId}
          environments={environments}
          environment={environment}
          permissions={permissions}
          blocked={blocked}
          active={active}
          voted={voted}
          onAction={onAction}
        />
      ) : null}
    </article>
  );
}

function ProductionPanel({
  api,
  projectId,
  environments,
  environment,
  permissions,
  blocked,
  active,
  voted,
  onAction,
}: {
  api: HubApi;
  projectId: string;
  environments: EnvironmentView[];
  environment: EnvironmentView;
  permissions: HubPermissions;
  blocked: boolean;
  active: EnvironmentDeploymentView[];
  voted: boolean;
  onAction: RunEnvironmentAction;
}) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const client = useQueryClient();
  const key = [...queryKeys.environments(projectId), environment.id, "production-target"];
  const targetQuery = useQuery({
    queryKey: key,
    queryFn: async () => checkProductionTarget(projectId, environment.id, await api.getProductionTarget(projectId, environment.id)),
    retry: false,
  });
  const target: ProductionTargetView | null = targetQuery.isSuccess ? targetQuery.data : null;
  const consistent = !!target && matchesProductionTarget(environments, target);
  const checking = blocked || targetQuery.fetchStatus !== "idle";
  const [dialogOpen, setDialogOpen] = React.useState(false);
  const [confirmTarget, setConfirmTarget] = React.useState<{
    beta: EnvironmentDeploymentView;
    expected_revision: number;
    required: number;
    approval: ReturnType<typeof openApproval>;
  } | null>(null);
  const latest = target?.latest_stable_beta;
  const approval = latest && consistent ? openApproval(environment, latest, active) : null;
  const allowed = !!latest && environment.status === "active" &&
    environment.protected && environment.deploy_policy === "approval" && permissions.canApproveEnvironment &&
    (active.length === 0 || (!!approval && !voted));
  // A newer legitimate beta gets its own ID. Reusing the frozen ID for
  // different content would change what the pending approval authorizes.
  const changed = !!confirmTarget && (
    (!!latest && latest.id === confirmTarget.beta.id && !sameDeployment(latest, confirmTarget.beta)) ||
    (!checking && (approval?.id !== confirmTarget.approval?.id || approval?.count !== confirmTarget.approval?.count)));
  const ready = allowed && consistent && !checking && !changed;
  const current = () => currentQuery(client, key, target) &&
    currentQuery(client, queryKeys.environments(projectId), environments);
  const [reason, setReason] = React.useState("");
  const [confirmed, setConfirmed] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);

  React.useLayoutEffect(() => {
    if (!dialogOpen || (allowed && !changed && (consistent || checking))) return;
    setDialogOpen(false);
    setConfirmTarget(null);
    setReason("");
    setConfirmed(false);
  }, [allowed, changed, consistent, checking, dialogOpen]);

  const handleSubmit = () => {
    if (!confirmTarget || !ready || !current()) return;
    if (!reason.trim() || !confirmed) {
      setError(t("common.error.validation"));
      return;
    }
    setError(null);
    void onAction(
      `production:${environment.id}`,
      async () =>
        checkProduction(projectId, environment.id, confirmTarget.beta.id, await api.deployProduction(projectId, environment.id, {
          // Submit the exact beta snapshot and destination environment revision frozen when the
          // confirmation dialog opened, never a target/destination refetched while the user was
          // confirming (an edit in the meantime must surface a revision conflict).
          beta_deployment_id: confirmTarget.beta.id,
          reason: reason.trim(),
          confirmed: true,
          expected_revision: confirmTarget.expected_revision,
        }), confirmTarget),
      "environments.production.done",
      environment,
      cause => setError(localizedError(i18n, cause)),
    ).then((result) => {
      if (result !== "rejected") {
        setDialogOpen(false);
        setConfirmTarget(null);
        setReason("");
        setConfirmed(false);
      }
    });
  };

  return (
    <section
      aria-label={t("environments.production.title")}
      data-production-environment={environment.id}
      data-update-pending={dialogOpen}
      className="grid gap-1.5 rounded-sm border border-subtle bg-panel-raised p-2"
    >
      <h4 className="text-xs font-semibold text-primary">{t("environments.production.title")}</h4>
      <p data-production-required-approvals={environment.required_approvals} className="text-muted">
        {t("environments.production.requiredApprovals", {
          count: environment.required_approvals,
        })}
      </p>
      {approval ? (
        <p className="text-secondary">{t("environments.production.progress", approval)}
          {voted && ` ${t("environments.production.voted")}`}
        </p>
      ) : active.length > 0 && <p className="text-secondary">{t("environments.busy")}</p>}
      {targetQuery.isPending ? (
        <p className="text-secondary">{t("common.loading")}</p>
      ) : targetQuery.error ? (
        <p role="alert" className="text-danger">
          {localizedError(i18n, targetQuery.error)}
        </p>
      ) : !consistent ? (
        checking ? <p className="text-secondary">{t("common.loading")}</p> :
          <p role="alert" className="text-danger">{t("common.error.unverified")}</p>
      ) : !target?.latest_stable_beta ? (
        <p data-production-no-stable-beta="true" className="text-secondary">
          {t("environments.production.noStableBeta")}
        </p>
      ) : (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-muted">{t("environments.production.latestBeta")}:</span>
            <span className="font-mono text-xs">
              {shortSha(target.latest_stable_beta.commit_sha)}
            </span>
            {target.latest_stable_beta.version_tag ? (
              <Badge variant="outline">{target.latest_stable_beta.version_tag}</Badge>
            ) : null}
          </div>
          {target.previous_succeeded_deployment ? (
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-muted">{t("environments.production.previous")}:</span>
              <span className="font-mono text-xs">
                {shortSha(target.previous_succeeded_deployment.commit_sha)}
              </span>
            </div>
          ) : null}
          {permissions.canApproveEnvironment ? (
            <div>
              <Button
                variant="primary"
                size="sm"
                onClick={() => {
                  const beta = target.latest_stable_beta;
                  if (!beta || !ready || !current()) return;
                  setConfirmTarget({
                    beta: { ...beta },
                    expected_revision: environment.revision,
                    required: environment.required_approvals,
                    approval,
                  });
                  setReason("");
                  setConfirmed(false);
                  setError(null);
                  setDialogOpen(true);
                }}
                disabled={!ready}
                data-production-deploy={environment.id}
              >
                {t("environments.production.deploy")}
              </Button>
            </div>
          ) : (
            <p data-production-cannot-approve="true" className="text-muted">
              {t("environments.production.denied")}
            </p>
          )}
        </>
      )}
      <Dialog open={dialogOpen} onOpenChange={open => {
        if (blocked) return;
        setDialogOpen(open);
        if (!open) setConfirmTarget(null);
      }}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("environments.production.confirmTitle")}</DialogTitle>
            <DialogDescription>{t("environments.production.confirmDesc")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            {confirmTarget ? (
              <div
                data-production-confirm-target={confirmTarget.beta.id}
                data-production-confirm-revision={confirmTarget.expected_revision}
                className="grid gap-1 rounded-sm border border-subtle bg-panel-raised p-2 text-xs"
              >
                <span className="text-muted">{t("environments.production.confirmTarget")}:</span>
                <span className="break-all font-mono text-xs">{confirmTarget.beta.commit_sha}</span>
                {confirmTarget.beta.version_tag ? (
                  <Badge variant="outline">{confirmTarget.beta.version_tag}</Badge>
                ) : null}
                <span className="text-muted">
                  {t("environments.production.confirmRevision", {
                    revision: confirmTarget.expected_revision,
                  })}
                </span>
                <span className="text-secondary">
                  {t("environments.production.progress", {
                    count: confirmTarget.approval?.count ?? 0, required: confirmTarget.required,
                  })}
                </span>
              </div>
            ) : null}
            <label className="grid gap-1 text-xs text-secondary" htmlFor={`prod-reason-${environment.id}`}>
              {t("environments.production.reason")}
              <Textarea
                  id={`prod-reason-${environment.id}`}
                  disabled={blocked}
                value={reason}
                onChange={(event) => setReason(event.target.value)}
                required
              />
            </label>
            <label className="flex items-center gap-2 text-xs text-secondary" htmlFor={`prod-confirm-${environment.id}`}>
              <input
                id={`prod-confirm-${environment.id}`}
                disabled={blocked}
                type="checkbox"
                checked={confirmed}
                onChange={(event) => setConfirmed(event.target.checked)}
              />
              {t("environments.production.confirmCheckbox")}
            </label>
            {error ? (
              <p role="alert" data-production-error="true" className="text-danger">
                {error}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button variant="ghost" disabled={blocked} onClick={() => { setDialogOpen(false); setConfirmTarget(null); }}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={handleSubmit}
              disabled={!ready || !reason.trim() || !confirmed}
              data-production-confirm="true"
            >
              {t("environments.production.submit")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  );
}

function BetaCandidateSection({
  environments,
  betaPicker,
  betaEnvironmentId,
  betaReady,
  betaActive,
  checkBetaResult,
  onBetaEnvironmentChange,
  permissions,
  doneTasks,
  doneTasksLoading,
  checkingTasks,
  doneTasksError,
  onRetryDoneTasks,
  candidates,
  candidatesLoading,
  candidatesError,
  onRetryCandidates,
  candidateName,
  onCandidateNameChange,
  selectedTaskIds,
  onToggleTask,
  testsPassed,
  onTestsPassedChange,
  testSummary,
  onTestSummaryChange,
  candidateError,
  pending,
  onCreate,
  onPromote,
}: {
  environments: EnvironmentView[];
  betaPicker: React.Ref<HTMLSelectElement>;
  betaEnvironmentId: string;
  betaReady: boolean;
  betaActive: EnvironmentDeploymentView[];
  checkBetaResult: boolean;
  onBetaEnvironmentChange: (value: string) => void;
  permissions: HubPermissions;
  doneTasks: Array<{ id: string; title: string; status: string }>;
  doneTasksLoading: boolean;
  checkingTasks: boolean;
  doneTasksError: unknown;
  onRetryDoneTasks: () => void;
  candidates: EnvironmentCandidateView[];
  candidatesLoading: boolean;
  candidatesError: unknown;
  onRetryCandidates: () => void;
  candidateName: string;
  onCandidateNameChange: (value: string) => void;
  selectedTaskIds: string[];
  onToggleTask: (taskId: string) => void;
  testsPassed: boolean;
  onTestsPassedChange: (value: boolean) => void;
  testSummary: string;
  onTestSummaryChange: (value: string) => void;
  candidateError: string | null;
  pending: string | null;
  onCreate: () => void;
  onPromote: (candidate: EnvironmentCandidateView) => void;
}) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const betaEnvironments = environments.filter((environment) => environment.kind === "beta");
  const active = betaEnvironments.some(row => row.id === betaEnvironmentId && row.status === "active");
  return (
    <section
      aria-label={t("environments.beta.title")}
      data-beta-candidates="true"
      className="grid gap-2 rounded-md border border-subtle bg-panel p-3 text-xs"
    >
      <h3 className="text-xs font-semibold text-primary">{t("environments.beta.title")}</h3>
      <p className="text-secondary">{t("environments.beta.impact")}</p>
      {betaEnvironments.length > 0 ? (
        <label className="grid max-w-xs gap-1 text-secondary" htmlFor="env-beta-environment">
          {t("environments.beta.environment")}
          <Select
            id="env-beta-environment"
            ref={betaPicker}
            disabled={pending !== null}
            value={betaEnvironmentId}
            onChange={(event) => onBetaEnvironmentChange(event.target.value)}
          >
            {betaEnvironments.map((environment) => (
              <option key={environment.id} value={environment.id}>
                {environment.name}{environment.status === "disabled" ? ` (${t("environments.status.disabled")})` : ""}
              </option>
            ))}
          </Select>
        </label>
      ) : null}
      {checkBetaResult ? (
        <p role="status" className="text-secondary">{t("environments.beta.checkResult")}</p>
      ) : !active && permissions.canDeployEnvironment ? (
        <p className="text-secondary">{t("environments.beta.selectActive")}</p>
      ) : null}
      {permissions.canDeployEnvironment ? (
        <fieldset disabled={pending === "candidate:create"} className="grid min-w-0 gap-2 rounded-sm border border-subtle bg-panel-raised p-2">
          <label className="grid gap-1 text-secondary" htmlFor="env-candidate-name">
            {t("environments.beta.name")}
            <Input
              id="env-candidate-name"
              value={candidateName}
              onChange={(event) => onCandidateNameChange(event.target.value)}
            />
          </label>
          <fieldset className="grid gap-1">
            <legend className="text-secondary">{t("environments.beta.tasks")}</legend>
            {doneTasksLoading ? (
              <p className="text-secondary">{t("common.loading")}</p>
            ) : doneTasksError ? (
              <div
                role="alert"
                data-beta-tasks-error="true"
                className="grid gap-1 text-danger"
              >
                <p>{localizedError(i18n, doneTasksError)}</p>
                <div>
                  <Button variant="secondary" size="sm" onClick={onRetryDoneTasks}>
                    {t("common.retry")}
                  </Button>
                </div>
              </div>
            ) : doneTasks.length === 0 ? (
              <p data-beta-no-tasks="true" className="text-muted">
                {t("environments.beta.noTasks")}
              </p>
            ) : (
              <ul className="grid gap-1">
                {doneTasks.map((task) => (
                  <li key={task.id}>
                    <label className="flex items-center gap-2 text-primary" htmlFor={`env-beta-task-${task.id}`}>
                      <input
                        id={`env-beta-task-${task.id}`}
                        type="checkbox"
                        checked={selectedTaskIds.includes(task.id)}
                        onChange={() => onToggleTask(task.id)}
                      />
                      <span>{task.title}</span>
                      <span className="font-mono text-xs text-muted">{shortSha(task.id)}</span>
                    </label>
                  </li>
                ))}
              </ul>
            )}
          </fieldset>
          <label className="flex items-center gap-2 text-secondary" htmlFor="env-candidate-tests">
            <input
              id="env-candidate-tests"
              type="checkbox"
              disabled={!betaReady || checkingTasks || !!doneTasksError || selectedTaskIds.length === 0}
              checked={testsPassed}
              onChange={(event) => onTestsPassedChange(event.target.checked)}
            />
            {t("environments.beta.testsPassed")}
          </label>
          <label className="grid gap-1 text-secondary" htmlFor="env-candidate-summary">
            {t("environments.beta.testSummary")}
            <Input
              id="env-candidate-summary"
              value={testSummary}
              onChange={(event) => onTestSummaryChange(event.target.value)}
            />
          </label>
          {candidateError ? (
            <p role="alert" data-beta-candidate-error="true" className="text-danger">
              {candidateError}
            </p>
          ) : null}
          <div>
            <Button
              variant="primary"
              size="sm"
              onClick={onCreate}
              disabled={pending !== null || !betaReady || checkingTasks || !!doneTasksError || selectedTaskIds.length === 0 || !testsPassed}
              data-beta-freeze="true"
            >
              {t("environments.beta.freeze")}
            </Button>
          </div>
        </fieldset>
      ) : null}
      <div className="grid gap-1">
        <h4 className="font-semibold text-secondary">{t("environments.beta.candidates")}</h4>
        {candidatesLoading ? (
          <p className="text-secondary">{t("common.loading")}</p>
        ) : candidatesError ? (
          <div
            role="alert"
            data-beta-candidates-error="true"
            className="grid gap-1 rounded-sm border border-danger-border bg-danger-bg p-2 text-danger"
          >
            <p>{localizedError(i18n, candidatesError)}</p>
            <div>
              <Button variant="secondary" size="sm" onClick={onRetryCandidates}>
                {t("common.retry")}
              </Button>
            </div>
          </div>
        ) : candidates.length === 0 ? (
          <p data-beta-no-candidates="true" className="text-muted">
            {t("environments.beta.noCandidates")}
          </p>
        ) : (
          <ul role="list" className="grid gap-1">
            {candidates.map((candidate) => (
              <li
                key={candidate.id}
                data-candidate-id={candidate.id}
                data-candidate-status={candidate.status}
                className="flex flex-wrap items-center gap-2 rounded-sm border border-subtle bg-panel-raised px-2 py-1"
              >
                <span className="font-semibold text-primary">{candidate.name}</span>
                <Badge variant="outline">
                  {t(`environments.beta.status.${candidate.status}`)}
                </Badge>
                <span className="text-secondary">
                  {t("environments.beta.tasksCount", { count: candidate.manifest.tasks.length })}
                </span>
                <span className="font-mono text-xs text-muted">
                  {t("environments.beta.digest")}: {shortSha(candidate.digest)}
                </span>
                {permissions.canDeployEnvironment &&
                active && verifiedCandidate(candidate, betaEnvironmentId) ? (
                  <Button
                    variant="secondary"
                    size="sm"
                    className="ml-auto"
                    onClick={() => onPromote(candidate)}
                    disabled={pending !== null || !betaReady || !canPromote(candidate, betaActive)}
                    data-candidate-promote={candidate.id}
                    data-candidate-promote-mode={
                      candidate.status === "promoted" ? "retry" : "promote"
                    }
                  >
                    {candidate.status === "promoted"
                      ? t("environments.beta.retry")
                      : t("environments.beta.promote")}
                  </Button>
                ) : null}
              </li>
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}

import { requireResponseMatch } from "./errors";
import {
  ENVIRONMENT_KINDS,
  type DeploymentStatus,
  type EnvironmentDeploymentEventView,
  type EnvironmentDeploymentView,
  type EnvironmentView,
  type ProductionTargetView,
  type PushObservationView,
  type TaskDeploymentSummaryView,
  type TriggerDeploymentInput,
} from "./environments";

type Deployment = EnvironmentDeploymentView;
const statuses: DeploymentStatus[] = ["queued", "building", "deploying", "succeeded", "failed", "cancelled", "rolled_back"];

export function text(value: unknown): value is string {
  return typeof value === "string" && !!value.trim();
}

export function commit(value: unknown): value is string {
  return text(value) && /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/i.test(value);
}

function optionalText(value: unknown) {
  return value == null || typeof value === "string";
}

export function checkPush(item: PushObservationView, environment?: string) {
  requireResponseMatch(text(item?.environment_id) && (environment === undefined || item.environment_id === environment) &&
    text(item.environment_name) && commit(item.commit_sha) && optionalText(item.image_digest) &&
    optionalText(item.reason) && optionalText(item.external_run_url) &&
    ["push_ci", "publish", "activation", "readiness", "confirmed", "superseded"].includes(item.stage));
}

/** History may include failures and unconfirmed attempts. Only a separate,
 * matching confirmation can be displayed as live or used as a restore target. */
export function confirmed(row: Deployment): boolean {
  return row.status === "succeeded" && text(row.finished_at) &&
    (row.provider_status === "confirmed_success" || row.provider_status === "push_confirmed") &&
    commit(row.commit_sha) && row.confirmed_commit_sha === row.commit_sha &&
    (row.version_tag == null || row.confirmed_version_tag === row.version_tag);
}

export function checkDeployment(project: string, environment: string, row: Deployment) {
  requireResponseMatch(text(row?.id) && row.project_id === project && text(row.environment_id) &&
    row.environment_id === environment && statuses.includes(row.status) &&
    ["branch", "tag", "commit", "task", "candidate"].includes(row.source_type) &&
    commit(row.commit_sha) && optionalText(row.version_tag) && optionalText(row.confirmed_commit_sha) &&
    optionalText(row.confirmed_version_tag) && optionalText(row.external_run_url) && optionalText(row.error) &&
    text(row.updated_at) && typeof row.snapshot === "object" && !!row.snapshot && !Array.isArray(row.snapshot));
  return row;
}

export function checkDeployments(project: string, environment: string, rows?: Deployment[]) {
  requireResponseMatch(Array.isArray(rows));
  const seen = new Set<string>();
  for (const row of rows) {
    checkDeployment(project, environment, row);
    requireResponseMatch(!seen.has(row.id));
    seen.add(row.id);
  }
  return rows;
}

export function checkEvents(environment: string, rows?: EnvironmentDeploymentEventView[]) {
  requireResponseMatch(Array.isArray(rows));
  const seen = new Set<number>();
  for (const row of rows) {
    requireResponseMatch(row?.environment_id === environment && text(row.deployment_id) &&
      Number.isSafeInteger(row.id) && row.id > 0 && !seen.has(row.id) &&
      text(row.event_type) && text(row.actor_id) && text(row.created_at) &&
      (row.from_status == null || statuses.includes(row.from_status)) &&
      (row.to_status == null || statuses.includes(row.to_status)));
    seen.add(row.id);
  }
  return rows;
}

export function checkProductionTarget(project: string, environment: string, target: ProductionTargetView) {
  requireResponseMatch(target?.project_id === project && target.environment_id === environment &&
    target.requires_approval === true);
  const beta = target.latest_stable_beta;
  const ids = new Set<string>();
  if (beta != null) {
    checkDeployment(project, beta.environment_id, beta);
    requireResponseMatch(beta.environment_id !== environment && confirmed(beta) &&
      beta.source_type === "candidate" && text(beta.candidate_id) && beta.source_ref === `candidate:${beta.candidate_id}`);
    ids.add(beta.id);
  }
  for (const row of [target.current_deployment, target.previous_succeeded_deployment]) {
    if (row == null) continue;
    checkDeployment(project, environment, row);
    requireResponseMatch(!ids.has(row.id) && confirmed(row));
    ids.add(row.id);
  }
  return target;
}

export function checkReceipt(project: string, environment: string, row: Deployment, id?: string) {
  checkDeployment(project, environment, row);
  requireResponseMatch((id === undefined || row.id === id) && (row.status !== "succeeded" || confirmed(row)));
  return row;
}

export function checkTrigger(project: string, environment: string, input: TriggerDeploymentInput, row: Deployment) {
  checkReceipt(project, environment, row);
  const ref = input.source_type === "candidate" ? `candidate:${input.candidate_id}` : input.source_ref?.trim();
  requireResponseMatch(row.source_type === input.source_type && (row.source_ref ?? undefined) === ref &&
    row.commit_sha === input.commit_sha.trim().toLowerCase() && (row.version_tag ?? "") === (input.version_tag?.trim() ?? "") &&
    (row.candidate_id ?? undefined) === input.candidate_id && (row.task_id ?? undefined) === input.task_id &&
    row.rollback_of_deployment_id == null);
  return row;
}

export function checkCancel(project: string, environment: string, id: string, row: Deployment) {
  checkReceipt(project, environment, row, id);
  requireResponseMatch(row.status === "cancelled");
  return row;
}

export function checkRollback(project: string, environment: string, target: string, row: Deployment, original?: Deployment) {
  checkReceipt(project, environment, row);
  requireResponseMatch(row.id !== target && row.rollback_of_deployment_id === target &&
    (!original || (sameBuild(row, original) && original.id === target)));
  return row;
}

export function sameBuild(row: Deployment, original: Deployment) {
  return row.environment_id === original.environment_id && row.project_id === original.project_id &&
    row.commit_sha === original.commit_sha && (row.version_tag ?? null) === (original.version_tag ?? null) &&
    row.source_type === original.source_type && (row.source_ref ?? null) === (original.source_ref ?? null) &&
    (row.candidate_id ?? null) === (original.candidate_id ?? null) && (row.task_id ?? null) === (original.task_id ?? null);
}

export function currentDeployment(environment: EnvironmentView) {
  const live = environment.current_deployment;
  return live && live.id === environment.current_deployment_id && confirmed(live) ? live : null;
}

export function sameDeployment(a: Deployment, b: Deployment) {
  return a.id === b.id && sameBuild(a, b) &&
    (a.rollback_of_deployment_id ?? null) === (b.rollback_of_deployment_id ?? null) &&
    a.provider_status === b.provider_status && (a.confirmed_version_tag ?? null) === (b.confirmed_version_tag ?? null);
}

export function isActiveDeployment(row: Deployment): boolean {
  return row.status === "queued" || row.status === "building" || row.status === "deploying";
}

/** Either independent read can be the first to report an in-flight request.
 * Keep both copies so an exception (approval or replay) has to match both. */
export function activeDeployments(environment: EnvironmentView, history: Deployment[]) {
  const rows = history.filter(row => row.environment_id === environment.id && isActiveDeployment(row));
  const last = environment.last_deployment;
  if (last && isActiveDeployment(last)) rows.push(last);
  return rows;
}

export function approvalNumber(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 1 && value <= 10;
}

function approvalProgress(row: Deployment) {
  const { required_approvals: required, approval_count: count, approval_pending: pending } = row.snapshot;
  if (!approvalNumber(required) || !approvalNumber(count) || count > required ||
      pending !== (count < required) || pending !== (row.status === "queued")) return null;
  return { count, required, pending };
}

/** Only an active request can await approval. Cancellation keeps its original
 * snapshot for the audit trail. Production rollbacks have a separate approval path. */
export function approvalOutstanding(environment: EnvironmentView, row: Deployment) {
  if (!isActiveDeployment(row)) return false;
  if (row.status === "queued") return true;
  const snapshot = row.snapshot;
  const production = environment.kind === "production" || snapshot.environment_kind === "production";
  const evidence = snapshot.approval_pending !== undefined || snapshot.required_approvals !== undefined ||
    snapshot.approval_count !== undefined;
  return (evidence || (production && !row.rollback_of_deployment_id)) && !approvalProgress(row);
}

/** The directory and the production target are independent reads. Do not mix
 * the current release from one snapshot with the approval controls of another. */
export function matchesProductionTarget(environments: EnvironmentView[], target: ProductionTargetView) {
  const destination = environments.find(env => env.id === target.environment_id);
  if (!destination || destination.kind !== "production") return false;
  const current = currentDeployment(destination);
  if (target.current_deployment) {
    if (!current || !sameDeployment(current, target.current_deployment)) return false;
  } else if (destination.current_deployment != null || destination.current_deployment_id != null) {
    return false;
  }
  const beta = target.latest_stable_beta;
  if (!beta) return true;
  const source = environments.find(env => env.id === beta.environment_id);
  if (source?.kind !== "beta" || source.status !== "active") return false;
  const live = currentDeployment(source);
  return !!live && sameDeployment(live, beta);
}

function matchesProductionSource(row: Deployment, betaId: string, beta?: Deployment) {
  const snapshot = row.snapshot;
  return row.id !== betaId && row.source_type === "tag" && row.source_ref === `beta:${betaId}` &&
    row.rollback_of_deployment_id == null && snapshot.beta_deployment_id === betaId &&
    snapshot.beta_commit_sha === row.commit_sha && snapshot.environment_id === row.environment_id &&
    snapshot.environment_kind === "production" && text(snapshot.beta_environment_id) &&
    snapshot.beta_environment_id !== row.environment_id && text(row.candidate_id) &&
    Number.isSafeInteger(snapshot.environment_revision) && Number(snapshot.environment_revision) > 0 &&
    row.version_tag === (snapshot.beta_version_tag ?? `production-${row.commit_sha.slice(0, 12)}`) &&
    (!beta || (beta.id === betaId && snapshot.beta_environment_id === beta.environment_id &&
      row.candidate_id === beta.candidate_id && row.commit_sha === beta.commit_sha &&
      (snapshot.beta_version_tag ?? null) === (beta.version_tag ?? null)));
}

export function openApproval(environment: EnvironmentView, beta: Deployment, active: Deployment[]) {
  const first = active[0];
  if (!first || first.status !== "queued") return null;
  const votes = approvalProgress(first);
  if (!votes?.pending || votes.required !== environment.required_approvals ||
      !active.every(row => row.id === first.id && row.status === "queued" &&
        row.snapshot.environment_revision === environment.revision && matchesProductionSource(row, beta.id, beta) &&
        row.snapshot.required_approvals === votes.required && approvalProgress(row)?.count === votes.count)) return null;
  return { id: first.id, count: votes.count, required: votes.required };
}

export function checkProduction(
  project: string, environment: string, betaId: string, row: Deployment,
  expected?: { beta: Deployment; expected_revision: number; required: number; approval: ReturnType<typeof openApproval> },
) {
  checkReceipt(project, environment, row);
  const votes = approvalProgress(row);
  requireResponseMatch(!!votes && matchesProductionSource(row, betaId, expected?.beta));
  if (expected && isActiveDeployment(row)) {
    requireResponseMatch(row.snapshot.environment_revision === expected.expected_revision &&
      votes.required === expected.required && (!expected.approval ||
        (row.id === expected.approval.id && votes.count === expected.approval.count + 1)));
  }
  return row;
}

/** Task badges and the detail panel must agree on exactly which lanes are live. */
export function checkTaskDeployments(task: string, summary: TaskDeploymentSummaryView, project?: string) {
  requireResponseMatch(summary?.task_id === task && text(summary.project_id) &&
    (project === undefined || summary.project_id === project) && Array.isArray(summary.deployments) &&
    typeof summary.checkout_sync_needs_attention === "boolean" &&
    (summary.checkout_sync_status !== "needs_attention" || summary.checkout_sync_needs_attention) &&
    optionalText(summary.checkout_sync_status) && optionalText(summary.checkout_sync_message));
  const envs = new Set<string>();
  const ids = new Set<string>();
  for (const row of summary.deployments) {
    requireResponseMatch(text(row?.environment_id) && !envs.has(row.environment_id) && text(row.environment_name) &&
      ENVIRONMENT_KINDS.includes(row.environment_kind) && text(row.deployment_id) && !ids.has(row.deployment_id) &&
      statuses.includes(row.status) && commit(row.commit_sha) && optionalText(row.version_tag) &&
      (!row.is_current || row.status === "succeeded") &&
      row.deployed === (row.is_current === true && !summary.checkout_sync_needs_attention));
    envs.add(row.environment_id);
    ids.add(row.deployment_id);
  }
  requireResponseMatch(summary.deployed === summary.deployments.some(row => row.deployed));
  if (summary.push_observations != null) {
    requireResponseMatch(Array.isArray(summary.push_observations));
    const observed = new Set<string>();
    for (const item of summary.push_observations) {
      checkPush(item);
      requireResponseMatch(!observed.has(item.environment_id));
      observed.add(item.environment_id);
    }
  }
  return summary;
}

export function safeExternalLink(raw: string | null | undefined): string | null {
  if (!text(raw) || raw.length > 2048 || /[\u0000-\u0020\u007f\\?#]/.test(raw)) return null;
  try {
    const parsed = new URL(raw);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    if (parsed.username || parsed.password) return null;
    return parsed.toString();
  } catch {
    return null;
  }
}

/**
 * Environment Management wire models (AT-S16). Mirrors `atrium-contracts::environments`.
 * All visible text is rendered through the Hub EN/CS catalogs.
 */

export type EnvironmentKind = "alpha" | "beta" | "production" | "custom";
export type DeployPolicy = "auto" | "manual" | "approval";
export type EnvironmentStatus = "active" | "disabled";
export type DeploymentSourceType = "branch" | "tag" | "commit" | "task" | "candidate";
export type DeploymentStatus =
  | "queued"
  | "building"
  | "deploying"
  | "succeeded"
  | "failed"
  | "cancelled"
  | "rolled_back";
export type CandidateStatus = "draft" | "frozen" | "promoted" | "superseded";

export interface PushObservationView {
  environment_id: string;
  environment_name: string;
  commit_sha: string;
  stage: "push_ci" | "publish" | "activation" | "readiness" | "confirmed" | "superseded";
  reason?: string | null;
  run_id?: number | null;
  run_attempt?: number | null;
  external_run_url?: string | null;
  image_digest?: string | null;
  updated_at: string;
}

export function observesPush(environment: EnvironmentView): boolean {
  return Object.hasOwn(environment.provider_config ?? {}, "observe_push");
}

export interface EnvironmentDeploymentView {
  id: string;
  project_id: string;
  environment_id: string;
  source_type: DeploymentSourceType;
  source_ref?: string | null;
  commit_sha: string;
  version_tag?: string | null;
  status: DeploymentStatus;
  requested_by?: string | null;
  approved_by?: string | null;
  reason?: string | null;
  external_run_url?: string | null;
  error?: string | null;
  idempotency_key: string;
  snapshot: Record<string, unknown>;
  candidate_id?: string | null;
  task_id?: string | null;
  rollback_of_deployment_id?: string | null;
  confirmed_commit_sha?: string | null;
  confirmed_version_tag?: string | null;
  provider_status?: string | null;
  created_at: string;
  updated_at: string;
  started_at?: string | null;
  finished_at?: string | null;
}

export interface EnvironmentView {
  id: string;
  project_id: string;
  name: string;
  slug: string;
  kind: EnvironmentKind;
  order: number;
  url?: string | null;
  target_branch?: string | null;
  target_tag?: string | null;
  deploy_policy: DeployPolicy;
  provider_config: Record<string, unknown>;
  required_approvals: number;
  protected: boolean;
  current_deployment_id?: string | null;
  status: EnvironmentStatus;
  revision: number;
  created_at: string;
  updated_at: string;
  last_deployment?: EnvironmentDeploymentView | null;
  current_deployment?: EnvironmentDeploymentView | null;
  pending_alpha?: boolean;
  unresolved_dispatch?: boolean;
  push_observation?: PushObservationView | null;
}

export interface EnvironmentCandidateTaskView {
  task_id: string;
  merge_commit: string;
  base_commit?: string | null;
  head_commit?: string | null;
}

export interface EnvironmentCandidateView {
  id: string;
  project_id: string;
  environment_id?: string | null;
  name: string;
  status: CandidateStatus;
  digest: string;
  manifest: {
    name: string;
    head_commit: string;
    tasks: EnvironmentCandidateTaskView[];
    test_summary: string;
    digest: string;
    verified?: boolean;
    selection_contiguous?: boolean;
    tree_sha?: string | null;
    artifact_digest?: string | null;
    request_digest?: string | null;
    base_commit?: string | null;
    verified_ancestors?: string[];
  };
  created_by: string;
  created_at: string;
  frozen_at: string;
  promoted_deployment_id?: string | null;
}

export interface EnvironmentDeploymentEventView {
  id: number;
  deployment_id: string;
  environment_id: string;
  event_type: string;
  from_status?: DeploymentStatus | null;
  to_status?: DeploymentStatus | null;
  actor_id: string;
  payload: Record<string, unknown>;
  created_at: string;
}

export interface ProductionTargetView {
  environment_id: string;
  project_id: string;
  latest_stable_beta?: EnvironmentDeploymentView | null;
  current_deployment?: EnvironmentDeploymentView | null;
  previous_succeeded_deployment?: EnvironmentDeploymentView | null;
  requires_approval: boolean;
}

export interface TaskDeploymentView {
  environment_id: string;
  environment_name: string;
  environment_kind: EnvironmentKind;
  deployment_id: string;
  status: DeploymentStatus;
  commit_sha: string;
  version_tag?: string | null;
  deployed: boolean;
  is_current?: boolean;
  environment_url?: string | null;
  updated_at: string;
}

export interface TaskDeploymentSummaryView {
  task_id: string;
  project_id: string;
  task_status: string;
  deployed: boolean;
  deployments: TaskDeploymentView[];
  push_observations?: PushObservationView[];
  checkout_sync_needs_attention: boolean;
  checkout_sync_message?: string | null;
  checkout_sync_status?: string | null;
}

export interface CreateEnvironmentInput {
  name: string;
  slug: string;
  kind: EnvironmentKind;
  order?: number;
  url?: string;
  target_branch?: string;
  target_tag?: string;
  deploy_policy?: DeployPolicy;
  provider_config?: Record<string, unknown>;
  required_approvals?: number;
  protected?: boolean;
  status?: EnvironmentStatus;
}

export interface UpdateEnvironmentInput {
  name?: string;
  kind?: EnvironmentKind;
  order?: number;
  url?: string | null;
  target_branch?: string | null;
  target_tag?: string | null;
  deploy_policy?: DeployPolicy;
  provider_config?: Record<string, unknown>;
  required_approvals?: number;
  protected?: boolean;
  status?: EnvironmentStatus;
  expected_revision?: number;
}

export interface TriggerDeploymentInput {
  source_type: DeploymentSourceType;
  source_ref?: string;
  commit_sha: string;
  version_tag?: string;
  task_id?: string;
  candidate_id?: string;
  reason?: string;
  expected_revision?: number;
}

export interface CreateCandidateInput {
  name: string;
  task_ids: string[];
  /** Revisions follow the submitted task order, before server-side sorting. */
  expected_task_revisions?: number[];
  expected_revision?: number;
  tests_passed: boolean;
  test_summary: string;
  conflicts?: string[];
  environment_id?: string;
}

export interface ProductionDeployInput {
  beta_deployment_id: string;
  reason: string;
  confirmed: boolean;
  expected_revision?: number;
}

export interface RollbackDeploymentInput {
  target_deployment_id: string;
  reason?: string;
  expected_revision?: number;
}

export const ENVIRONMENT_KINDS: EnvironmentKind[] = ["alpha", "beta", "production", "custom"];
export const DEPLOY_POLICIES: DeployPolicy[] = ["auto", "manual", "approval"];

import { replaceEqualDeep } from "@tanstack/react-query";
import { requireResponseMatch } from "./errors";
import { approvalNumber, checkDeployment, checkPush, checkReceipt, commit, text } from "./deployments";
import {
  DEPLOY_POLICIES,
  ENVIRONMENT_KINDS,
  type CreateCandidateInput,
  type CreateEnvironmentInput,
  type EnvironmentCandidateView,
  type EnvironmentDeploymentView,
  type EnvironmentView,
  type UpdateEnvironmentInput,
} from "./environments";

function projectRows<T extends EnvironmentView | EnvironmentCandidateView>(project: string, rows?: T[]) {
  requireResponseMatch(Array.isArray(rows));
  const seen = new Set<string>();
  for (const row of rows) {
    requireResponseMatch(row?.project_id === project && text(row.id) && !seen.has(row.id) && text(row.name));
    seen.add(row.id);
  }
  return rows;
}

export function checkEnvironments(project: string, rows?: EnvironmentView[]) {
  const checked = projectRows(project, rows);
  for (const row of checked) {
    requireResponseMatch(Number.isSafeInteger(row.revision) && row.revision > 0 && text(row.slug) &&
      typeof row.protected === "boolean" && DEPLOY_POLICIES.includes(row.deploy_policy) &&
      (row.pending_alpha === undefined || typeof row.pending_alpha === "boolean") &&
      (row.unresolved_dispatch === undefined || typeof row.unresolved_dispatch === "boolean") &&
      approvalNumber(row.required_approvals) && Number.isInteger(row.order) &&
      row.order >= -2147483648 && row.order <= 2147483647 &&
      !!row.provider_config && typeof row.provider_config === "object" && !Array.isArray(row.provider_config) &&
      ENVIRONMENT_KINDS.includes(row.kind) && (row.status === "active" || row.status === "disabled"));
    for (const deployment of [row.current_deployment, row.last_deployment]) {
      if (deployment == null) continue;
      checkDeployment(project, row.id, deployment);
    }
    if (row.push_observation != null) checkPush(row.push_observation, row.id);
  }
  return checked;
}

export function checkEnvironmentWrite(
  project: string, input: CreateEnvironmentInput | UpdateEnvironmentInput, row: EnvironmentView, id?: string,
) {
  checkEnvironments(project, [row]);
  if ("slug" in input) {
    requireResponseMatch(row.revision === 1 && row.slug === input.slug.trim());
  } else {
    requireResponseMatch(row.id === id &&
      (input.expected_revision === undefined || row.revision === input.expected_revision + 1));
  }
  for (const field of ["url", "target_branch", "target_tag"] as const) {
    if (input[field] === undefined) continue;
    const expected = "slug" in input ? input[field]?.trim() || null : input[field];
    requireResponseMatch((row[field] ?? null) === expected);
  }
  if (input.provider_config) {
    // JSONB may reorder object keys, including those in nested observation settings.
    requireResponseMatch(replaceEqualDeep(input.provider_config, row.provider_config) === input.provider_config);
  }
  requireResponseMatch((input.order === undefined || row.order === input.order) &&
    (input.required_approvals === undefined || row.required_approvals === input.required_approvals) &&
    (input.name === undefined || row.name === input.name.trim()) && (input.kind === undefined || row.kind === input.kind) &&
    (input.status === undefined || row.status === input.status) &&
    (input.deploy_policy === undefined || row.deploy_policy === input.deploy_policy) &&
    (input.protected === undefined || row.protected === input.protected));
  return row;
}

export function checkCandidates(project: string, rows?: EnvironmentCandidateView[]) {
  const checked = projectRows(project, rows);
  for (const row of checked) {
    requireResponseMatch(["draft", "frozen", "promoted", "superseded"].includes(row.status) &&
      text(row.digest) && row.manifest?.name === row.name && Array.isArray(row.manifest.tasks));
  }
  return checked;
}

/** Historical rows remain visible. Actions require a complete composed tree
 * for this destination, including the provider's source and baseline proof. */
export function verifiedCandidate(row: EnvironmentCandidateView, environmentId: string): boolean {
  const { manifest } = row;
  if (!environmentId || row.environment_id !== environmentId ||
      (row.status !== "frozen" && row.status !== "promoted") ||
      manifest.verified !== true || manifest.selection_contiguous !== true ||
      !text(manifest.test_summary) || manifest.digest !== row.digest || !/^[a-f0-9]{64}$/i.test(row.digest) ||
      !commit(manifest.head_commit) || !commit(manifest.tree_sha) || !commit(manifest.base_commit) ||
      !text(manifest.request_digest) || !/^[a-f0-9]{64}$/i.test(manifest.request_digest) ||
      !text(manifest.artifact_digest) || !/^(?:sha256:)?[a-f0-9]{64}$/i.test(manifest.artifact_digest) ||
      !Array.isArray(manifest.verified_ancestors) || !manifest.verified_ancestors.every(commit) ||
      !manifest.tasks.length) return false;
  const ancestors = new Set(manifest.verified_ancestors);
  const ids = new Set<string>();
  const heads = new Set<string>();
  const merges = new Set<string>();
  if (!ancestors.has(manifest.base_commit)) return false;
  for (const task of manifest.tasks) {
    if (!text(task?.task_id) || ids.has(task.task_id) || !commit(task.merge_commit) || merges.has(task.merge_commit) ||
        !commit(task.base_commit) || !commit(task.head_commit) || heads.has(task.head_commit) ||
        !ancestors.has(task.head_commit)) return false;
    ids.add(task.task_id);
    heads.add(task.head_commit);
    merges.add(task.merge_commit);
  }
  return true;
}

export function checkFreeze(project: string, input: CreateCandidateInput, row: EnvironmentCandidateView) {
  checkCandidates(project, [row]);
  const ids = new Set(input.task_ids);
  requireResponseMatch(verifiedCandidate(row, input.environment_id ?? row.environment_id ?? "") &&
    row.name === input.name.trim() && ids.size === input.task_ids.length && row.manifest.tasks.length === ids.size &&
    row.manifest.tasks.every(task => ids.has(task.task_id)));
  return row;
}

export function checkPromotion(
  project: string, environment: string, candidate: string, deployment: EnvironmentDeploymentView, head?: string,
) {
  checkReceipt(project, environment, deployment);
  requireResponseMatch(deployment.source_type === "candidate" && deployment.candidate_id === candidate &&
    deployment.source_ref === `candidate:${candidate}` && deployment.rollback_of_deployment_id == null &&
    (head === undefined || head === deployment.commit_sha));
  return deployment;
}

/** Repeating the current promotion returns its existing attempt. Starting a
 * different build must wait until the entire destination is idle. */
export function canPromote(candidate: EnvironmentCandidateView, active: EnvironmentDeploymentView[]) {
  return active.every(row => candidate.status === "promoted" && row.id === candidate.promoted_deployment_id &&
    row.candidate_id === candidate.id && row.source_type === "candidate" && row.source_ref === `candidate:${candidate.id}` &&
    row.commit_sha === candidate.manifest.head_commit && row.rollback_of_deployment_id == null);
}

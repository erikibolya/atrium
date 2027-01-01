/**
 * Hub wire DTOs mirroring `crates/atrium-contracts` (snake_case fields preserved) and the
 * injectable `HubApi` adapter surface used by the Hub/Board module.
 */

import type {
  CreateCandidateInput,
  CreateEnvironmentInput,
  EnvironmentCandidateView,
  EnvironmentDeploymentEventView,
  EnvironmentDeploymentView,
  EnvironmentView,
  ProductionDeployInput,
  ProductionTargetView,
  RollbackDeploymentInput,
  TaskDeploymentSummaryView,
  TriggerDeploymentInput,
  UpdateEnvironmentInput,
} from "./environments";

export type HubLocale = "en" | "cs";

export type GlobalRole = "owner" | "admin" | "member";
export type ProjectRole = "manager" | "member" | "viewer" | "tester";
export type ProjectStatus = "active" | "archived";
export type PrincipalKind = "session" | "pat" | "agent_token";
export type TaskStatus =
  | "backlog"
  | "ready"
  | "running"
  | "review"
  | "done"
  | "blocked"
  | "cancelled";
export type TaskKind = "implementation" | "design_study" | "audit" | "visual_task";
export type BoardTab = "backlog" | "queued" | "in_progress" | "failed" | "done" | "cancelled";
export type RunStatus =
  | "starting"
  | "running"
  | "waiting_for_approval"
  | "succeeded"
  | "failed"
  | "cancelled";
export type ReviewVerdict = "approve" | "reject" | "request_changes";
export type ReviewDecisionSource = "reviewer_agent" | "human" | "system";
export type ReviewDecisionVerdict = ReviewVerdict;
export type ReviewFindingSeverity = "blocker" | "major" | "minor" | "info";
export type KnowledgeScope = "project" | "role";
export type KnowledgeStatus = "proposed" | "active" | "superseded" | "rejected";
export type PreferencesDensity = "compact" | "comfortable";
export type ThemeAppearance = "dark" | "light" | "high-contrast";

export interface SessionView {
  account: {
    id: string;
    email: string;
    display_name: string;
    global_role: GlobalRole;
    status: "active" | "disabled";
    revision: number;
  };
  principal: {
    kind: PrincipalKind;
    token_id?: string;
    account_id?: string;
    global_role?: GlobalRole;
    scopes: string[];
    project_ids: string[];
    read_only: boolean;
  };
  available_projects: Array<{
    id: string;
    name: string;
    slug: string;
    status: ProjectStatus;
    role?: ProjectRole;
  }>;
  csrf_token?: string;
  server_time: string;
}

export interface ProjectView {
  id: string;
  name: string;
  slug: string;
  description?: string;
  status: ProjectStatus;
  archived_at?: string;
  default_branch: string;
  repository_url?: string;
  verify_command?: string;
  review_policy: "human_approval" | "full_autonomy";
  settings: Record<string, unknown>;
  created_by: string;
  revision: number;
  created_at: string;
  updated_at: string;
}

export interface CursorPage<T> {
  items: T[];
  next_cursor?: string;
  has_more: boolean;
}

export type ProjectPage = CursorPage<ProjectView>;

export interface BoardTabCounts {
  /** Servers predating the separate tab include backlog items in queued. */
  backlog?: number;
  queued: number;
  in_progress: number;
  failed: number;
  done: number;
  cancelled: number;
  total: number;
}

export interface SubmissionInfo {
  created_by_name?: string;
  pending_approver_id?: string;
}

export interface BoardChildView extends SubmissionInfo {
  pending_dependency_count?: number;
  id: string;
  parent_id?: string;
  title: string;
  kind: TaskKind;
  priority: number;
  status: TaskStatus;
  needs_attention: boolean;
  needs_attention_reason?: string;
  revision: number;
  created_at: string;
  updated_at: string;
}

export interface BoardCardView extends SubmissionInfo {
  pending_dependency_count?: number;
  id: string;
  title: string;
  description?: string;
  kind: TaskKind;
  priority: number;
  status: TaskStatus;
  derived_status?: TaskStatus;
  tab: BoardTab;
  needs_attention: boolean;
  needs_attention_reason?: string;
  is_goal: boolean;
  child_count: number;
  open_child_count: number;
  closed_child_count: number;
  active_child_count: number;
  attention_child_count: number;
  expanded: boolean;
  children: BoardChildView[];
  revision: number;
  created_at: string;
  updated_at: string;
}

export interface BoardSnapshotView {
  project_id: string;
  revision: number;
  as_of_seq: number;
  server_time: string;
  counts: BoardTabCounts;
  total_count: number;
  items: BoardCardView[];
  next_cursor?: string;
  has_more: boolean;
}

export interface NeedsAttentionItemView {
  task_id: string;
  title: string;
  kind?: string;
  status?: string;
  priority?: number;
  reasons: string[];
  detail?: string;
}

export interface NeedsAttentionResult {
  items: NeedsAttentionItemView[];
  count: number;
}

export interface BoardQueryParams {
  tab?: BoardTab;
  q?: string;
  priority?: number;
  team_id?: string;
  expanded?: string[];
  include_cancelled?: boolean;
  limit?: number;
  cursor?: string;
}

export interface TaskView extends SubmissionInfo {
  id: string;
  project_id: string;
  parent_id?: string;
  depends_on_task_ids?: string[];
  title: string;
  description?: string;
  kind: TaskKind;
  status: TaskStatus;
  priority: number;
  team_id?: string;
  required_capabilities?: string[];
  role_key?: string;
  acceptance_criteria?: string;
  retry_guidance?: string;
  attempts_used: number;
  max_attempts: number;
  infrastructure_attempts: number;
  last_feedback_signature?: string;
  same_signature_streak: number;
  needs_attention_reason?: string;
  branch_name?: string;
  autonomy_session_id?: string;
  autonomy_proposal_id?: string;
  autonomy_scope?: string;
  created_by?: string;
  updated_by?: string;
  revision: number;
  created_at: string;
  updated_at: string;
}

export interface ReviewFinding {
  file: string;
  line?: number;
  severity: ReviewFindingSeverity;
  message: string;
}

export interface ReviewDecisionView {
  id: string;
  run_id: string;
  task_id: string;
  source: ReviewDecisionSource;
  actor_account_id?: string;
  verdict: ReviewDecisionVerdict;
  feedback?: string;
  feedback_signature?: string;
  findings: ReviewFinding[];
  policy_snapshot: Record<string, unknown>;
  created_at: string;
}

export interface FeedbackDecisionView extends ReviewDecisionView {}

export type RemediationChatStatus = "active" | "waiting" | "closed" | "unavailable";
export type RemediationChatAuthor = "human" | "agent" | "system";
export type RemediationChatMessageKind = "context" | "message" | "notice";

export interface RemediationChatMessageView {
  id: string;
  author: RemediationChatAuthor;
  kind: RemediationChatMessageKind;
  content: string;
  created_at: string;
}

export interface RemediationChatView {
  id: string;
  project_id: string;
  task_id: string;
  run_id?: string;
  status: RemediationChatStatus;
  messages: RemediationChatMessageView[];
  created_at: string;
  updated_at: string;
  closed_at?: string;
}

export interface TaskFeedbackView {
  task_id: string;
  project_id: string;
  task_status: TaskStatus;
  task_revision: number;
  retry_guidance?: string;
  last_feedback_signature?: string;
  same_signature_streak: number;
  needs_attention_reason?: string;
  unblock_guidance?: "evidence" | "revised_scope" | "extra_attempts";
  attempts_used: number;
  max_attempts: number;
  infrastructure_attempts: number;
  max_infrastructure_attempts: number;
  decisions: CursorPage<FeedbackDecisionView>;
}

export type CommentTargetKind = "task" | "run" | "capture" | "round";

/** Plain-text comment read model (deleted comments are tombstones with `body` omitted). */
export interface CommentView {
  id: string;
  project_id: string;
  target_kind: CommentTargetKind;
  target_id: string;
  parent_id?: string;
  author_account_id?: string;
  author_display_name: string;
  body?: string;
  deleted: boolean;
  edited_at?: string;
  created_at: string;
  updated_at: string;
  revision: number;
}

export interface CommentPage extends CursorPage<CommentView> {}

export interface CreateCommentInput {
  body: string;
  parent_id?: string;
}

export interface UpdateCommentInput {
  body: string;
}

export interface TaskQueueResponse {
  task: TaskView;
}
export interface TaskCancelResponse {
  task: TaskView;
}
export interface StopTaskResponse {
  task: TaskView;
  cancelled_command_count: number;
  cancelled_run_count: number;
  replayed: boolean;
}
export interface ConfirmProofResponse {
  acknowledgement_only: true;
  confirmation: {
    acknowledgement_only: true;
    round_id: string;
    project_id: string;
    task_id: string;
    actor_account_id: string;
    created_at: string;
    note?: string;
  };
}
export interface UnblockRequest {
  reset_signature_streak?: boolean;
  grant_extra_attempts?: number;
  reason?: string;
  expected_revision?: number;
}
export interface UnblockResponse {
  task: TaskView;
  reset_signature_streak: boolean;
  granted_extra_attempts: number;
  next_command_id?: string;
}
export interface CreateTaskInput {
  title: string;
  description?: string;
  kind?: TaskKind;
  priority?: number;
  parent_id?: string;
  team_id?: string;
  required_capabilities?: string[];
  acceptance_criteria?: string;
  retry_guidance?: string;
  role_key?: string;
  depends_on_task_ids?: string[];
}

export interface IntakeAttachmentInput {
  filename: string;
  data_base64: string;
}

export interface CreateIntakeInput {
  message: string;
  team_id?: string;
  acceptance_criteria?: string;
  role_key?: string;
  kind?: TaskKind;
  priority?: number;
  attachments?: IntakeAttachmentInput[];
}

export interface GoalIntakeResponse {
  task: TaskView;
  artifacts: ArtifactView[];
}

export interface ProjectArtifactsQuery {
  task_id?: string;
  run_id?: string;
  kind?: string;
  limit?: number;
  cursor?: string;
  include_deleted?: boolean;
}

export interface ArtifactPage extends CursorPage<ArtifactView> {}

export interface UpdateTaskInput {
  title?: string;
  description?: string | null;
  priority?: number;
  parent_id?: string | null;
  team_id?: string;
  required_capabilities?: string[];
  acceptance_criteria?: string | null;
  retry_guidance?: string | null;
  role_key?: string | null;
  depends_on_task_ids?: string[] | null;
  expected_revision?: number;
}

export interface UpdateRetryGuidanceInput {
  retry_guidance: string | null;
  expected_revision?: number;
}

export interface DeleteTaskResponse {
  deleted: boolean;
  task_id: string;
}

export interface PermanentDeleteProjectInput {
  confirmation: string;
  replacement_project_id?: string;
  expected_replacement_revision?: number;
  expected_revision: number;
}

export interface PermanentDeleteTaskInput {
  confirmation: string;
  expected_revision?: number;
}

export interface DeleteCleanupInventory {
  task_ids: string[];
  run_ids: string[];
  branches: string[];
  evidence_directories: string[];
  intake_directories: string[];
  repository_untouched: boolean;
}

export interface PermanentDeleteSummary {
  tasks_tombstoned: number;
  dependency_edges_removed: number;
  brief_links_removed: number;
  visual_links_removed: number;
  notifications_removed: number;
  budgets_removed: number;
  artifacts_marked_deleted: number;
  comments_scrubbed: number;
  membership_links_removed: number;
  proposals_removed: number;
}

export interface DeleteCleanupJobView {
  id: string;
  receipt_id: string;
  target_type: "project" | "task";
  target_id: string;
  project_id: string;
  kind: string;
  status: "queued" | "running" | "succeeded" | "partial" | "failed" | "cancelled";
  inventory: DeleteCleanupInventory;
  attempts: number;
  created_at: string;
  updated_at: string;
  started_at?: string;
  finished_at?: string;
  last_error_code?: string;
}

export interface PermanentDeleteProjectResponse {
  deleted: boolean;
  already_deleted: boolean;
  target_type: "project";
  project_id: string;
  receipt_id: string;
  replacement_project_id?: string;
  repository_untouched: boolean;
  summary: PermanentDeleteSummary;
  cleanup_job: DeleteCleanupJobView;
}

export interface PermanentDeleteTaskResponse {
  deleted: boolean;
  already_deleted: boolean;
  target_type: "task";
  task_id: string;
  project_id: string;
  receipt_id: string;
  repository_untouched: boolean;
  summary: PermanentDeleteSummary;
  cleanup_job: DeleteCleanupJobView;
}

export interface UpdateProjectInput {
  name?: string;
  slug?: string;
  description?: string | null;
  default_branch?: string;
  repository_url?: string | null;
  verify_command?: string | null;
  review_policy?: "human_approval" | "full_autonomy";
  settings?: Record<string, unknown>;
  expected_revision?: number;
}

export interface DeleteProjectResponse {
  deleted: boolean;
  project_id: string;
}

export interface SplitChildDraftRequest {
  key?: string;
  title: string;
  description?: string;
  acceptance_criteria?: string;
  kind?: TaskKind;
  priority?: number;
  parent_id?: string;
}
export type SplitTaskRequest = { expected_revision?: number } & (
  | { children: SplitChildDraftRequest[]; findings?: never }
  | { findings: ReviewFinding[]; children?: never }
);
export interface SplitChildView {
  key: string;
  task: TaskView;
}
export interface SplitTaskResponse {
  parent: TaskView;
  parent_derived_status: TaskStatus;
  children: SplitChildView[];
}

export interface TokenUsage {
  input_tokens?: number;
  output_tokens?: number;
  total_tokens?: number;
  cost_micros?: number;
}

export type RunUsageStatus = Record<
  "input_tokens" | "output_tokens" | "cost_micros",
  "known" | "partial" | "unknown"
>;

export interface RunEscalationView {
  reason: string;
  failure_reason?: string;
  hypothesis: string;
  model: string;
  estimated_cost_micros: number;
  trigger_run_id?: string;
}

export interface RunView {
  id: string;
  task_id: string;
  project_id: string;
  attempt_number: number;
  worker_id?: string;
  agent_id?: string;
  temporary_agent_id?: string;
  /** Suspended review released the desk; the run keeps its original assignment for history. */
  agent_released_at?: string;
  status: RunStatus;
  failure_class?: string;
  failure_reason?: string;
  branch_name?: string;
  base_branch?: string;
  base_commit?: string;
  head_commit?: string;
  merge_commit?: string;
  /** Active while a previous merge may have advanced Git and its original inputs cannot be verified. */
  merge_evidence_held_at?: string;
  verify_command?: string;
  verify_exit_code?: number;
  verify_output?: string;
  verify_timed_out?: boolean;
  verify_duration_ms?: number;
  verify_output_truncated?: boolean;
  usage?: TokenUsage;
  usage_status?: RunUsageStatus;
  escalation?: RunEscalationView;
  /** Agent model snapshotted when the run was claimed (distinct from next-work settings). */
  agent_model?: string;
  agent_model_source?: string;
  /** Resolved team scope for the recorded task-role model. */
  agent_team_id?: string;
  /** Independent reviewer model snapshotted when the run was claimed. */
  reviewer_model?: string;
  reviewer_model_source?: string;
  /** Deterministic reviewer agent whose model was recorded when the run was claimed. */
  reviewer_agent_id?: string;
  /** Resolved team scope for the recorded independent reviewer model. */
  reviewer_team_id?: string;
  started_at?: string;
  finished_at?: string;
  created_at: string;
  updated_at: string;
  revision: number;
}

export interface VerifyResultView {
  command?: string;
  exit_code?: number;
  output?: string;
  passed?: boolean;
  timed_out?: boolean;
  duration_ms?: number;
  output_truncated?: boolean;
}

export interface FailureSummaryView {
  class: string;
  reason: string;
  message?: string;
  provider_auth_required?: boolean;
  merge_reconciliation_required?: boolean;
}

export interface ReviewSummaryView {
  awaiting_human: boolean;
  latest_decision?: ReviewDecisionView;
  reviewer_verdict?: "approve" | "reject" | "request_changes" | string;
  reviewer_findings: ReviewFinding[];
  reviewer_feedback?: string;
  feedback_signature?: string;
}

export interface ArtifactView {
  id: string;
  project_id: string;
  task_id?: string;
  run_id?: string;
  uploaded_by?: string;
  filename: string;
  mime: string;
  size_bytes: number;
  sha256: string;
  kind?: string;
  created_at: string;
}

export interface RunPromptCitationView {
  marker: string;
  document_id: string;
  scope: KnowledgeScope;
  title: string;
}

export interface RunPromptEvidenceView {
  agent_prompt_sha256?: string;
  agent_prompt_excerpt?: string;
  agent_citations: RunPromptCitationView[];
  reviewer_prompt_sha256?: string;
  reviewer_prompt_excerpt?: string;
  reviewer_citations: RunPromptCitationView[];
}

export interface RunEvidenceView {
  run_id: string;
  task_id: string;
  project_id: string;
  branch_name?: string;
  base_branch?: string;
  base_commit?: string;
  head_commit?: string;
  merge_commit?: string;
  changed_files: string[];
  diff_stat?: string;
  summary?: string;
  reviewer_summary?: string;
  prompt?: RunPromptEvidenceView;
  verify?: VerifyResultView;
  review?: ReviewSummaryView;
  agent_model?: string;
  reviewer_model?: string;
  usage?: TokenUsage;
  usage_status?: RunUsageStatus;
  failure?: FailureSummaryView;
  artifacts: ArtifactView[];
}

export interface RunDetailView {
  run: RunView;
  evidence: RunEvidenceView;
}

export interface RunEventView {
  id: string;
  seq: number;
  project_id: string;
  task_id?: string;
  run_id?: string;
  worker_id?: string;
  type: string;
  version: number;
  occurred_at: string;
  actor: { kind: string; id: string };
  payload: Record<string, unknown>;
}

export type RunPage = CursorPage<RunView>;
export type RunEventPage = CursorPage<RunEventView>;

export interface ReviewSubmitRequest {
  decision: ReviewVerdict;
  feedback?: string;
  findings?: ReviewFinding[];
}
export interface ReviewSubmitResponse {
  decision: ReviewDecisionView;
  run_status: RunStatus;
  task_status: TaskStatus;
}
export interface RunCancelResponse {
  run: RunView;
}

export interface KnowledgeCitation {
  kind: "project" | "task" | "run" | "artifact" | "url";
  reference: string;
  label?: string;
}

export interface KnowledgeDocumentView {
  id: string;
  project_id: string;
  stable_key?: string;
  scope: KnowledgeScope;
  role_key?: string;
  team_id?: string;
  source_run_id?: string;
  source_design_decision_id?: string;
  status: KnowledgeStatus;
  origin: "proposal" | "curator";
  title: string;
  summary?: string;
  body: string;
  citations: KnowledgeCitation[];
  content_bytes: number;
  version: number;
  supersedes_id?: string;
  superseded_by?: string;
  created_by?: string;
  approved_by?: string;
  approved_at?: string;
  rejected_by?: string;
  rejected_at?: string;
  decision_note?: string;
  curation?: { actor: string; source: string; idempotency_key?: string };
  /** Extended curation metadata (P9); omitted by older servers. */
  tags?: string[];
  pinned?: boolean;
  archived_at?: string;
  disabled_at?: string;
  review_after?: string;
  revision: number;
  created_at: string;
  updated_at: string;
}

export interface KnowledgeSearchQuery {
  q?: string;
  status?: KnowledgeStatus[];
  scope?: KnowledgeScope;
  role_key?: string;
  pinned?: boolean;
  review_after?: string;
  include_archived?: boolean;
  limit?: number;
  cursor?: string;
}

export interface UpdateKnowledgeInput {
  title?: string;
  summary?: string | null;
  body?: string;
  citations?: KnowledgeCitation[];
  tags?: string[];
  scope?: KnowledgeScope;
  role_key?: string | null;
  review_after?: string | null;
  expected_revision?: number;
}

export interface SupersedeKnowledgeInput {
  title?: string;
  summary?: string | null;
  body?: string;
  citations?: KnowledgeCitation[];
  tags?: string[];
  scope?: KnowledgeScope;
  role_key?: string | null;
  review_after?: string | null;
  note?: string;
}

export type KnowledgeLifecycleAction =
  | "archive"
  | "restore"
  | "disable"
  | "enable"
  | "pin"
  | "unpin";

export interface KnowledgeFieldChangeView {
  field: string;
  before: unknown;
  after: unknown;
}

export interface KnowledgeVersionCompareView {
  document_id: string;
  project_id: string;
  from: KnowledgeDocumentView;
  to: KnowledgeDocumentView;
  changes: KnowledgeFieldChangeView[];
  identical: boolean;
}

export interface KnowledgeHistoryEntryView {
  action: string;
  status_after: KnowledgeStatus;
  version: number;
  actor: { kind: string; id: string } | string;
  provenance?: Record<string, unknown>;
  supersedes_id?: string;
  superseded_by?: string;
  note?: string;
  created_at: string;
}

export interface KnowledgeHistoryView {
  document_id: string;
  project_id: string;
  stable_key?: string;
  scope: KnowledgeScope;
  role_key?: string;
  versions: KnowledgeDocumentView[];
  history: KnowledgeHistoryEntryView[];
}

export interface ProjectMetricsQuery {
  from?: string;
  to?: string;
  bucket?: "hour" | "day";
  role_key?: string;
  team_id?: string;
}

export interface RoleCapacityMetricsView {
  active_agents: number;
  disabled_agents: number;
  active_runs: number;
  utilization_ratio: number | null;
  utilization_percent: number | null;
}

export interface RoleQueueMetricsView {
  total: number;
  backlog: number;
  ready: number;
  running: number;
  review: number;
  done: number;
  blocked: number;
  cancelled: number;
  queue_depth: number;
}

export interface RoleRunMetricsView {
  total: number;
  active_in_window: number;
  succeeded: number;
  failed: number;
  cancelled: number;
}

export interface HiringProjectionEvidence {
  queue_depth: number;
  ready_tasks: number;
  active_agents: number;
  active_runs: number;
  runs_succeeded: number;
  runs_failed: number;
}

export interface HiringProjectionView {
  recommendation: "hire" | "no_hire" | string;
  rationale: string;
  suggested_extra_agents: number;
  confidence: "low" | "medium" | "high" | string;
  evidence: HiringProjectionEvidence;
}

export interface RoleMetricsView {
  role_key: string;
  capacity: RoleCapacityMetricsView;
  queue: RoleQueueMetricsView;
  runs: RoleRunMetricsView;
  hiring_projection: HiringProjectionView;
}

export interface TeamCountsView {
  agents: number;
  active_agents: number;
  tasks: number;
  roles: number;
  boosts: number;
}

export interface TeamView {
  id: string;
  project_id: string;
  name: string;
  slug: string;
  color: string;
  icon: string;
  description?: string;
  preset: string;
  is_default: boolean;
  archived_at?: string;
  revision: number;
  counts: TeamCountsView;
  created_at: string;
  updated_at: string;
}

export interface TeamPage extends CursorPage<TeamView> {}

export interface CreateTeamInput {
  name: string;
  slug?: string;
  color?: string;
  icon?: string;
  description?: string;
  preset?: string;
}

export interface UpdateTeamInput {
  name?: string;
  color?: string;
  icon?: string;
  description?: string | null;
  expected_revision?: number;
}

export interface RoleDraftAssistantInput {
  name?: string;
  key?: string;
  brief?: string;
  team_id?: string;
}

export interface RoleDraftAssistantView {
  source: string;
  name: string;
  key: string;
  agent_name: string;
  model?: string;
  prompt: string;
  permissions: Record<string, string>;
  team_id?: string;
  requires_human_confirmation: boolean;
}

export type RolePermissionValue = "allow" | "ask" | "deny";

export interface RoleView {
  id: string;
  project_id: string;
  key: string;
  name: string;
  description?: string;
  is_system: boolean;
  status: string;
  team_id?: string;
  team_name?: string;
  required_capabilities?: string[];
  agent_name: string;
  model?: string;
  /** Effective full model reference resolved through the inheritance chain. */
  effective_model?: string;
  effective_model_name?: string;
  effective_model_variant?: string;
  effective_variant?: string;
  effective_model_source?: string;
  effective_source?: string;
  prompt: string;
  permissions: Record<string, string>;
  agent_count: number;
  revision: number;
  created_at: string;
  updated_at: string;
}

export interface RoleExtPage extends CursorPage<RoleView> {}

export interface RoleListQuery {
  teamId?: string;
  team_id?: string;
  scope?: "shared" | "team";
  roleKey?: string;
  role_key?: string;
  limit?: number;
  cursor?: string;
}

export interface CreateRoleInput {
  key: string;
  name: string;
  description?: string;
  team_id?: string;
  required_capabilities?: string[];
  agent_name?: string;
  model?: string;
  prompt?: string;
  permissions?: Record<string, RolePermissionValue>;
}

export interface UpdateRoleInput {
  name?: string;
  description?: string | null;
  team_id?: string;
  agent_name?: string;
  model?: string | null;
  prompt?: string;
  permissions?: Record<string, RolePermissionValue>;
  expected_revision?: number;
}

export type AgentStatus = "active" | "disabled";

export interface AgentRosterView {
  id: string;
  project_id: string;
  role_id?: string;
  role_key?: string;
  team_id?: string;
  team_name?: string;
  name: string;
  status: AgentStatus;
  desk_index?: number;
  model?: string;
  /** Effective full model reference resolved through the inheritance chain. */
  effective_model?: string;
  effective_model_name?: string;
  effective_model_variant?: string;
  effective_variant?: string;
  effective_model_source?: string;
  effective_source?: string;
  avatar?: string;
  active_run_id?: string;
  active_task_id?: string;
  active_run_status?: string;
  active_model?: string;
  config: Record<string, unknown>;
  revision: number;
  created_at: string;
  updated_at: string;
}

export type ModelAvailabilityReason =
  | "agent_model_not_offered"
  | "reviewer_model_not_offered"
  | "agent_model_missing"
  | "reviewer_model_missing"
  | string;

export interface ModelAvailabilityPauseView {
  id: string;
  project_id: string;
  task_id: string;
  task_title?: string;
  /** Resolved team scope used when the unavailable requirement was selected. */
  team_id?: string;
  /** Deterministic agent whose requirement was unavailable, when resolved. */
  agent_id?: string;
  command_id?: string;
  worker_id?: string;
  worker_name: string;
  role_key: string;
  role_name: string;
  required_model?: string;
  reviewer_model?: string;
  reason: ModelAvailabilityReason;
  status: "active" | "resolved" | string;
  created_at: string;
  updated_at: string;
  resolved_at?: string;
}

export interface ModelAvailabilityView {
  project_id: string;
  generated_at: string;
  items: ModelAvailabilityPauseView[];
}

export interface AgentExtPage extends CursorPage<AgentRosterView> {}

export interface AgentListQuery {
  teamId?: string;
  team_id?: string;
  roleKey?: string;
  role_key?: string;
  status?: AgentStatus;
  limit?: number;
  cursor?: string;
}

export interface CreateAgentInput {
  name: string;
  role_id?: string;
  role_key?: string;
  team_id?: string;
  desk_index?: number;
  model?: string;
  avatar?: string;
  config?: Record<string, unknown>;
}

export interface UpdateAgentInput {
  name?: string;
  role_id?: string;
  role_key?: string;
  team_id?: string;
  desk_index?: number;
  status?: AgentStatus;
  model?: string | null;
  avatar?: string | null;
  config?: Record<string, unknown>;
  expected_revision?: number;
}

export interface BudgetLimitView {
  limit_micros?: number;
  limit_tokens?: number;
}

export interface TaskBudgetLimitView {
  task_id: string;
  limit_micros?: number;
  limit_tokens?: number;
}

export interface BudgetLimitsView {
  project_id: string;
  project: BudgetLimitView;
  daily: BudgetLimitView;
  tasks: TaskBudgetLimitView[];
  revision: number;
  updated_at: string;
}

export interface BudgetWaitStatusView {
  task_id: string;
  task_title: string;
  reason_code: string;
  reasons: Array<Record<string, unknown>>;
  wake_at?: string;
  started_at: string;
}

export interface BudgetStatusView {
  project_id: string;
  task_id?: string;
  decision: "allow" | "wait" | "block";
  reasons: Array<{
    code: string;
    metric?: string;
    spent?: number;
    limit?: number;
    over_by?: number;
  }>;
  project_spent_micros: number;
  project_spent_tokens: number;
  project_limit_micros?: number;
  project_limit_tokens?: number;
  project_remaining_micros?: number;
  project_remaining_tokens?: number;
  daily_spent_micros: number;
  daily_spent_tokens: number;
  daily_limit_micros?: number;
  daily_limit_tokens?: number;
  daily_remaining_micros?: number;
  daily_remaining_tokens?: number;
  task_spent_micros: number;
  task_spent_tokens: number;
  task_limit_micros?: number;
  task_limit_tokens?: number;
  task_remaining_micros?: number;
  task_remaining_tokens?: number;
  reserved_micros: number;
  reserved_tokens: number;
  unknown_cost_entries: number;
  unknown_token_entries: number;
  waits: BudgetWaitStatusView[];
  bucket_date: string;
  next_utc_day_rollover: string;
  evaluated_at: string;
}

export interface UpdateBudgetLimitsInput {
  project_limit_micros?: number | null;
  project_limit_tokens?: number | null;
  daily_limit_micros?: number | null;
  daily_limit_tokens?: number | null;
  task_limits?: Array<{
    task_id: string;
    limit_micros?: number | null;
    limit_tokens?: number | null;
  }>;
  expected_revision?: number;
}

export type BoostStatus = "scheduled" | "active" | "expired" | "revoked";

export interface BoostView {
  id: string;
  project_id: string;
  team_id?: string;
  kind: string;
  slots: number;
  reason?: string;
  starts_at: string;
  expires_at: string;
  status: BoostStatus;
  effective_slots: number;
  revoked_at?: string;
  revoke_reason?: string;
  released_at?: string;
  released_reason?: string;
  created_by?: string;
  created_at: string;
  updated_at: string;
}

export interface BoostListQuery {
  status?: BoostStatus;
  limit?: number;
  cursor?: string;
}

export interface BoostPage extends CursorPage<BoostView> {}

export interface CreateBoostInput {
  kind?: string;
  slots: number;
  starts_at: string;
  expires_at: string;
  reason?: string;
  team_id?: string;
}

export type TemporaryAgentBoostMode = "duration" | "taskset" | "auto";
export type TemporaryAgentBoostStatus = "active" | "expired" | "completed" | "stopped";

export interface TemporaryAgentBoostRole {
  role_key: string;
  agents: number;
}

export interface TemporaryAgentBoostAgentView {
  id: string;
  role_key: string;
  name: string;
  status: "active" | "released" | string;
  created_at: string;
  released_at?: string;
  active_run_id?: string;
  active_task_id?: string;
}

export interface TemporaryAgentBoostView {
  id: string;
  project_id: string;
  team_id?: string;
  mode: TemporaryAgentBoostMode;
  status: TemporaryAgentBoostStatus;
  requested_agents: number;
  granted_agents: number;
  ceiling?: number;
  roles: TemporaryAgentBoostRole[];
  task_ids?: string[];
  warning?: string;
  created_by?: string;
  starts_at: string;
  expires_at?: string;
  completed_at?: string;
  stopped_at?: string;
  status_changed_at: string;
  last_evaluated_at?: string;
  created_at: string;
  updated_at: string;
  agents?: TemporaryAgentBoostAgentView[];
}

export interface TemporaryAgentBoostPreviewView {
  team_id?: string;
  mode: TemporaryAgentBoostMode;
  requested_agents: number;
  granted_agents: number;
  capped_agents: number;
  capped: boolean;
  worker_lane_capacity: number;
  reviewer_reserved_lanes: number;
  worker_available_slots: number;
  fair_share_limit?: number;
  other_ready_projects: number;
  project_temporary_remaining: number;
  active_temporary_agents_in_project: number;
  permanent_agents_in_project: number;
  role_mix: TemporaryAgentBoostRole[];
  task_ids: string[];
  expires_at?: string;
  can_start: boolean;
  warning?: string;
  error?: string;
}

export interface TemporaryAgentBoostListResponse {
  project_id: string;
  active_agents: number;
  boosts: TemporaryAgentBoostView[];
}

export interface TemporaryAgentBoostStartInput {
  team_id?: string;
  mode: TemporaryAgentBoostMode;
  roles?: TemporaryAgentBoostRole[];
  duration_minutes?: number;
  task_ids?: string[];
  snapshot_claimable_tasks?: boolean;
  ceiling?: number;
}

export interface TemporaryAgentBoostStartResponse {
  boost: TemporaryAgentBoostView;
  preview: TemporaryAgentBoostPreviewView;
}

export interface TemporaryAgentBoostStopResponse {
  released_agents: number;
  boosts: TemporaryAgentBoostView[];
}

export interface ScheduleWindowView {
  days: number[];
  day_mask: number;
  start: string;
  end: string;
}

export interface ProjectScheduleView {
  project_id: string;
  enabled: boolean;
  timezone: string;
  windows: ScheduleWindowView[];
  finish_in_progress: boolean;
  manual_override_until?: string;
  is_open_now: boolean;
  revision: number;
  updated_at: string;
}

export interface ScheduleWindowInput {
  days?: number[];
  day_mask?: number;
  start: string;
  end: string;
}

export interface PutProjectScheduleInput {
  enabled: boolean;
  timezone: string;
  windows: ScheduleWindowInput[];
  finish_in_progress?: boolean;
  manual_override_until?: string | null;
  expected_revision?: number;
}

export type AutonomyCadence = "once" | "interval" | "daily" | "weekly";

export type AutonomyScheduleState =
  | "draft"
  | "enabled"
  | "paused"
  | "completed"
  | "cancelled";

export interface AutonomyScheduleView {
  id: string;
  project_id: string;
  name: string;
  state: AutonomyScheduleState;
  cadence: AutonomyCadence;
  timezone: string;
  starts_at: string;
  local_time?: string;
  days_of_week: number[];
  interval_minutes?: number;
  duration_minutes: number;
  budget_cap_micros: number;
  max_proposals: number;
  ends_at?: string;
  max_occurrences?: number;
  occurrence_count: number;
  consecutive_skipped: number;
  next_occurrence_at?: string;
  revision: number;
  created_by?: string;
  updated_by: string;
  created_at: string;
  updated_at: string;
}

export interface CreateAutonomyScheduleInput {
  name: string;
  cadence: AutonomyCadence;
  timezone: string;
  starts_at: string;
  local_time?: string;
  days_of_week?: number[];
  interval_minutes?: number;
  duration_minutes: number;
  budget_cap_micros: number;
  max_proposals?: number;
  ends_at?: string;
  max_occurrences?: number;
  enabled?: boolean;
}

export interface UpdateAutonomyScheduleInput {
  name?: string;
  timezone?: string;
  starts_at?: string;
  local_time?: string | null;
  days_of_week?: number[];
  interval_minutes?: number | null;
  duration_minutes?: number;
  budget_cap_micros?: number;
  max_proposals?: number;
  ends_at?: string | null;
  max_occurrences?: number | null;
  expected_revision?: number;
}

export interface AutonomyScheduleActionInput {
  expected_revision?: number;
}

export interface AutonomySessionView {
  id: string;
  schedule_id: string;
  project_id: string;
  occurrence_at: string;
  occurrence_at_local: string;
  timezone: string;
  dst_adjustment: string;
  state: string;
  stop_reason?: string;
  stop_detail?: string;
  started_at?: string;
  ends_at?: string;
  ended_at?: string;
  finalized_at?: string;
  budget_cap_micros: number;
  spend_micros: number;
  proposal_spend_micros: number;
  loop_started_by_session: boolean;
  loop_status_at_start?: string;
  loop_status_at_end?: string;
  report_version?: number;
  report_generated_at?: string;
  report_error?: string;
  created_at: string;
  updated_at: string;
  features?: AutonomyFeatureView[];
  features_next_cursor?: string;
}

export interface AutonomyFeaturePage {
  items: AutonomyFeatureView[];
  /** Older servers return just the first (and only) page. */
  has_more?: boolean;
  next_cursor?: string;
}

export interface AutonomyFeatureDecisionView {
  decision: string;
  actor: string;
  actor_account_id?: string;
  note?: string;
  review_decision_id?: string;
  task_status: string;
  run_status: string;
  merged: boolean;
  merge_command_id?: string;
  next_run_command_id?: string;
  decided_at: string;
}

export interface AutonomyFeatureView {
  task_id: string;
  session_id: string;
  proposal_id?: string;
  title: string;
  description?: string;
  acceptance_criteria?: string;
  status: string;
  run_id?: string;
  run_status?: string;
  attempt_number?: number;
  branch_name?: string;
  commit_sha?: string;
  merge_commit?: string;
  verify_command?: string;
  verify_exit_code?: number;
  verify_output?: string;
  verify_timed_out?: boolean;
  verify_duration_ms?: number;
  verify_output_truncated?: boolean;
  reviewer_verdict?: string;
  reviewer_feedback?: string;
  reviewer_findings?: unknown[];
  decision?: AutonomyFeatureDecisionView;
  can_decide: boolean;
  can_request_changes: boolean;
}

export type AutonomyFeatureDecision = "approve" | "request_changes" | "reject";

export interface AutonomyFeatureDecisionInput {
  decision: AutonomyFeatureDecision;
  note?: string;
  run_id: string;
}

export interface AutonomyFeatureDecisionResponse {
  session_id: string;
  task_id: string;
  run_id: string;
  decision: AutonomyFeatureDecision;
  note?: string;
  review_decision_id?: string;
  task_status: string;
  run_status: string;
  merged: boolean;
  merge_command_id?: string;
  next_run_command_id?: string;
  replayed: boolean;
  feature: AutonomyFeatureView;
}

export interface AutonomyReportView {
  id: string;
  session_id: string;
  project_id: string;
  version: number;
  schema_version: string;
  trigger: string;
  report: Record<string, unknown>;
  content_hash: string;
  generated_at: string;
  reviewed_at?: string;
  reviewed_by?: string;
  review_note?: string;
}

export interface AutonomyProposalView {
  id: string;
  session_id: string;
  project_id: string;
  title: string;
  description: string;
  acceptance_criteria: string;
  rationale: string;
  role_key?: string;
  priority: number;
  estimated_budget_micros: number;
  state: string;
  ordinal: number;
  task_id?: string;
  feedback?: string;
  decided_by?: string;
  decided_at?: string;
  created_at: string;
  updated_at: string;
}

export interface AutonomyDecisionView {
  id: string;
  project_id: string;
  schedule_id?: string;
  session_id?: string;
  proposal_id?: string;
  kind: string;
  actor: string;
  actor_account_id?: string;
  feedback?: string;
  payload: Record<string, unknown>;
  created_at: string;
}

export type AuditFindingSeverity = "critical" | "high" | "medium" | "low" | "info";

export type AuditFindingStatus = "open" | "created" | "dismissed";

export interface AuditScopeView {
  description: string;
  paths: string[];
}

export interface AuditFindingView {
  finding_key: string;
  severity: AuditFindingSeverity;
  title?: string;
  description: string;
  evidence_refs: string[];
  recommended_remediation: string;
  status?: AuditFindingStatus;
  dismiss_reason?: string;
  dismissed_at?: string;
  dismissed_by?: string;
  restored_at?: string;
  restored_by?: string;
}

export interface WorkerArtifactRef {
  kind: string;
  path: string;
  sha256: string;
  size_bytes: number;
  mime: string;
}

export interface AuditRedactionInfo {
  redacted: boolean;
  redacted_fields: number;
}

export interface AuditRemediationLinkView {
  report_id: string;
  finding_key: string;
  remediation_task_id: string;
  created_at: string;
}

export interface AuditReportView {
  id: string;
  project_id: string;
  task_id: string;
  run_id: string;
  schema_version: number;
  summary: string;
  scope: AuditScopeView;
  findings: AuditFindingView[];
  content_bytes: number;
  redaction: AuditRedactionInfo;
  artifact_refs: WorkerArtifactRef[];
  remediation_links: AuditRemediationLinkView[];
  created_at: string;
}

export interface AuditReportPage extends CursorPage<AuditReportView> {}

export type AuditScopeKind = "code" | "docs" | "all";
export type AuditCreationMode = "report_only" | "auto_create";

export interface AuditRequestView {
  id: string;
  project_id: string;
  task_id: string;
  title: string;
  scope: AuditScopeKind;
  mode: AuditCreationMode;
  auto_threshold: AuditFindingSeverity;
  auto_max_tasks: number;
  budget_micros?: number;
  focus_note?: string;
  auto_created_count: number;
  auto_completed_at?: string;
  created_by?: string;
  task_status: TaskStatus;
  report_id?: string;
  created_at: string;
  updated_at: string;
}

export interface AuditRequestPage extends CursorPage<AuditRequestView> {}

export interface AuditRequestQuery {
  limit?: number;
  cursor?: string;
}

export interface AuditRequestStartInput {
  scope?: AuditScopeKind;
  mode?: AuditCreationMode;
  auto_threshold?: AuditFindingSeverity;
  auto_max_tasks?: number;
  budget_micros?: number;
  focus_note?: string;
}

export interface AuditReportQuery {
  limit?: number;
  cursor?: string;
  task_id?: string;
  run_id?: string;
  severity?: AuditFindingSeverity[];
  created_after?: string;
  created_before?: string;
}

export interface CreateRemediationTasksInput {
  mode: "all" | "selected";
  finding_keys?: string[];
  priority?: number;
  role_key?: string;
  parent_id?: string;
}

export interface CreateRemediationTasksResponse {
  report_id: string;
  links: AuditRemediationLinkView[];
  tasks: TaskView[];
}

export interface DismissFindingInput {
  reason?: string;
}

export interface RestoreFindingInput {}

export interface MembershipAccountView {
  id: string;
  email: string;
  display_name: string;
  global_role: GlobalRole;
  status: "active" | "disabled";
  revision: number;
  created_at: string;
  updated_at: string;
}

export interface MembershipView {
  project_id: string;
  account_id: string;
  role: ProjectRole;
  account?: MembershipAccountView;
  created_by?: string;
  created_at: string;
  updated_at: string;
}

export interface MembershipPage extends CursorPage<MembershipView> {}

export type ReadyWaitCause =
  | "worker_unavailable"
  | "capacity"
  | "dependencies"
  | "working_hours"
  | "review"
  | "budget";

export type ReadyWaitState = "healthy" | "waiting" | "alert" | "suppressed";

export interface ReadyWaitIncidentView {
  id: string;
  project_id: string;
  cause: ReadyWaitCause;
  status: "open" | "resolved";
  severity: "warning" | "critical";
  ready_task_count: number;
  oldest_ready_at: string;
  oldest_wait_ms: number;
  summary: string;
  explanation: string;
  recommendation: string;
  task_ids: string[];
  opened_at: string;
  last_observed_at: string;
  resolved_at?: string;
  resolution?: "picked_up" | "legitimate_wait" | "cleared";
}

export interface ReadyHoldView {
  reason: "deadline" | "preview_only" | "preview_paused" | "working_hours";
  ready_count: number;
  preview_revision?: number;
}

export interface ReadyWaitView {
  project_id: string;
  hold?: ReadyHoldView;
  evaluated_at: string;
  threshold_ms: number;
  state: ReadyWaitState;
  cause?: ReadyWaitCause;
  alert: boolean;
  total_ready_count: number;
  long_waiting_count: number;
  primary_task_count: number;
  design_waiting_count?: number;
  capture_waiting_count?: number;
  primary_oldest_ready_at?: string;
  primary_oldest_wait_ms?: number;
  oldest_ready_at?: string;
  oldest_wait_ms?: number;
  task_ids: string[];
  summary: string;
  explanation: string;
  recommendation: string;
  cause_counts: Record<string, number>;
  open_incident?: ReadyWaitIncidentView;
  incidents: ReadyWaitIncidentView[];
}

export interface AddMembershipInput {
  account_id: string;
  role: ProjectRole;
}

export interface ProjectRunsQuery {
  limit?: number;
  cursor?: string;
  status?: RunStatus[];
  task_id?: string;
}

export interface ArtifactMetadataView extends ArtifactView {
  deleted_at?: string;
  retention_until?: string;
  purged_at?: string;
  deleted_by?: string;
  revision: number;
  updated_at: string;
  source?: string;
}

export interface ArtifactPreviewDescriptorView {
  artifact_id?: string;
  state?: string;
  preview_url?: string;
  content_type?: string;
  [key: string]: unknown;
}

export interface ProposeKnowledgeRequest {
  title: string;
  summary?: string;
  body: string;
  scope: KnowledgeScope;
  role_key?: string;
  stable_key?: string;
  citations?: KnowledgeCitation[];
}

export interface ProjectMetricsMetricsWindow {
  from: string;
  to: string;
  bucket: "hour" | "day";
}

export interface ProjectMetricsView {
  project_id: string;
  server_time: string;
  as_of: string;
  as_of_seq: number;
  window: ProjectMetricsMetricsWindow;
  runs: {
    total_runs: number;
    tasks_with_runs: number;
    active_runs: number;
    retry_runs: number;
    completed_runs: number;
    merged_runs: number;
    by_status: {
      starting: number;
      running: number;
      waiting_for_approval: number;
      succeeded: number;
      failed: number;
      cancelled: number;
      total: number;
    };
    verify: { passed: number; failed: number; not_run: number; total: number };
    durations: {
      started_runs: number;
      finished_runs: number;
      timed_runs: number;
      total_ms: number;
      average_ms: number;
      max_ms: number;
    };
  };
  throughput: Array<{
    bucket_start: string;
    bucket_end: string;
    runs_started: number;
    runs_finished: number;
    runs_succeeded: number;
    runs_failed: number;
    runs_cancelled: number;
  }>;
  tasks: {
    total_tasks: number;
    blocked_tasks: number;
    needs_attention_tasks: number;
    repeated_failure_tasks: number;
    agent_attempts_total: number;
    infra_attempts_total: number;
    by_status: {
      backlog: number;
      ready: number;
      running: number;
      review: number;
      done: number;
      blocked: number;
      cancelled: number;
      total: number;
    };
  };
  failures: {
    classified_failures: number;
    infrastructure: number;
    task_attributable: number;
    review_rejection: number;
    configuration: number;
    non_infrastructure: number;
    by_reason: Array<{ reason: string; count: number }>;
  };
  reviews: {
    total_decisions: number;
    approve: number;
    reject: number;
    request_changes: number;
    human: number;
    reviewer_agent: number;
    system: number;
  };
  design: {
    studies_total: number;
    studies_draft: number;
    studies_brief_ready: number;
    studies_rendering: number;
    studies_awaiting_decision: number;
    studies_approved: number;
    studies_rejected: number;
    variants_total: number;
    variants_ready: number;
    variants_approved: number;
    variants_rejected: number;
    decisions_total: number;
    approve_brief: number;
    approve_variant: number;
    reject_variant: number;
    request_revision: number;
    render_jobs_total: number;
    render_jobs_active: number;
    render_jobs_succeeded: number;
    render_jobs_failed: number;
    render_jobs_cancelled: number;
  };
  cost: {
    entries: number;
    cost_micros: number;
    tokens_in: number;
    tokens_out: number;
    total_tokens: number;
    known_cost_entries: number;
    unknown_cost_entries: number;
    by_bucket: Array<{
      bucket_start: string;
      bucket_end: string;
      entries: number;
      cost_micros: number;
      tokens_in: number;
      tokens_out: number;
      total_tokens: number;
    }>;
  };
  loop_summary: {
    state: "active" | "paused" | "draining" | "stopped" | string;
    revision: number;
    ready_tasks: number;
    running_tasks: number;
    blocked_tasks: number;
    needs_attention_tasks: number;
    queued_commands: number;
    active_commands: number;
    stop_reason?: string;
    stop_detail?: string;
    stopped_at?: string;
    deadline_at?: string;
  };
  /** Per-role capacity/queue/run metrics and hiring projection (P9 additive). */
  role_metrics?: RoleMetricsView[];
  role_filter?: string;
}

export interface ThemeDocument {
  schemaVersion: number;
  id: string;
  name: string;
  description?: string;
  extends?: string;
  appearance?: ThemeAppearance;
  tokens?: Record<string, Record<string, string | number>>;
}

export interface LayoutHints {
  inspector_width?: number;
  inspector_percent?: number;
  inspector_collapsed?: boolean;
  sidebar_width?: number;
  sidebar_collapsed?: boolean;
  window_width?: number;
  window_height?: number;
  window_maximized?: boolean;
}

export interface AccountPreferencesView {
  schema_version: number;
  revision: number;
  updated_at?: string;
  theme_id: string;
  accent_override?: string;
  density: PreferencesDensity;
  locale: HubLocale;
  layout: LayoutHints;
  custom_themes: ThemeDocument[];
}

export interface UpdatePreferencesRequest {
  schema_version?: number;
  theme_id: string;
  accent_override?: string | null;
  density: PreferencesDensity;
  locale: HubLocale;
  layout: LayoutHints;
  custom_themes: ThemeDocument[];
  expected_revision?: number;
}

export interface PreferencesSnapshot {
  preferences: AccountPreferencesView;
  etag?: string;
}

export interface HubApiErrorShape {
  code: string;
  message: string;
  request_id?: string;
  retryable?: boolean;
  details?: {
    revision?: number;
    max_bytes?: number;
    issues?: Array<{
      location?: string;
      path?: string;
      code?: string;
      message?: string;
    }>;
    [key: string]: unknown;
  };
}

export class HubApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly requestId?: string;
  readonly revision?: number;
  readonly issues?: NonNullable<HubApiErrorShape["details"]>["issues"];
  readonly details?: HubApiErrorShape["details"];

  constructor(status: number, body?: Partial<HubApiErrorShape> | null) {
    super(body?.message ?? `HTTP ${status}`);
    this.name = "HubApiError";
    this.status = status;
    this.code = body?.code ?? "unknown_error";
    this.requestId = body?.request_id;
    this.details = body?.details;
    this.revision = body?.details?.revision;
    this.issues = body?.details?.issues;
  }
}

export interface GoalAcceptance {
  task_id: string;
  title: string;
  status: string;
  revision: number;
  version: string;
  build_commit: string | null;
  requested_at: string | null;
  accepted_at: string | null;
  reason: string | null;
  checks: {
    key: string;
    source?: string;
    initial?: string;
    expected: string;
    test: string;
    service?: { environment: string; operation: string; import: boolean };
    environment_id: string | null;
    deployment_id?: string | null;
    deployment_commit?: string | null;
    outcome: string | null;
    reported_at: string | null;
    last_success: string | null;
    data_at_ms: number | null;
    fresh: boolean | null;
  }[];
}

export interface HubApi {
  listAcceptance(projectId: string): Promise<GoalAcceptance[]>;
  repeatAcceptance(taskId: string, revision: number): Promise<void>;
  getSession(): Promise<SessionView>;
  listProjects(scope?: "active"): Promise<ProjectView[]>;
  /** Adapters without a separate archive endpoint return both lists from listProjects. */
  listArchivedProjects?(): Promise<ProjectView[]>;
  createProject(input: {
    name: string;
    slug?: string;
    description?: string;
    default_branch?: string;
    repository_url?: string;
    verify_command?: string;
    review_policy?: "human_approval" | "full_autonomy";
    settings?: Record<string, unknown>;
  }): Promise<ProjectView>;
  updateProject(projectId: string, input: UpdateProjectInput): Promise<ProjectView>;
  archiveProject(projectId: string, expectedRevision: number): Promise<ProjectView>;
  restoreProject(projectId: string, expectedRevision: number): Promise<ProjectView>;
  deleteProject(projectId: string, expectedRevision: number): Promise<DeleteProjectResponse>;
  permanentlyDeleteProject(
    projectId: string,
    input: PermanentDeleteProjectInput,
  ): Promise<PermanentDeleteProjectResponse>;
  getBoard(projectId: string, query: BoardQueryParams): Promise<BoardSnapshotView>;
  /** Server project-scoped needs-attention projection shared by the board and status bar. */
  getNeedsAttention(projectId: string): Promise<NeedsAttentionResult>;
  createTask(projectId: string, input: CreateTaskInput, idempotencyKey?: string): Promise<TaskView>;
  createIntake(projectId: string, input: CreateIntakeInput, idempotencyKey?: string): Promise<GoalIntakeResponse>;
  replayTask?(projectId: string, input: CreateTaskInput, idempotencyKey: string): Promise<TaskView>;
  replayIntake?(projectId: string, input: CreateIntakeInput, idempotencyKey: string): Promise<GoalIntakeResponse>;
  listProjectArtifacts(
    projectId: string,
    query?: ProjectArtifactsQuery,
  ): Promise<ArtifactPage>;
  listProjectTasks(projectId: string, status?: TaskStatus): Promise<TaskView[]>;
  getTask(taskId: string): Promise<TaskView>;
  updateTask(taskId: string, input: UpdateTaskInput): Promise<TaskView>;
  updateRetryGuidance(taskId: string, input: UpdateRetryGuidanceInput): Promise<TaskView>;
  deleteTask(taskId: string, expectedRevision: number): Promise<DeleteTaskResponse>;
  permanentlyDeleteTask(
    taskId: string,
    input: PermanentDeleteTaskInput,
  ): Promise<PermanentDeleteTaskResponse>;
  getTaskFeedback(taskId: string): Promise<TaskFeedbackView>;
  openRemediationChat(
    projectId: string,
    taskId: string,
    input?: { new?: boolean },
  ): Promise<RemediationChatView>;
  getRemediationChat(
    projectId: string,
    taskId: string,
    chatId: string,
  ): Promise<RemediationChatView>;
  sendRemediationChatMessage(
    projectId: string,
    taskId: string,
    chatId: string,
    message: string,
  ): Promise<RemediationChatView>;
  closeRemediationChat(
    projectId: string,
    taskId: string,
    chatId: string,
  ): Promise<RemediationChatView>;
  listTaskComments(taskId: string): Promise<CommentView[]>;
  createTaskComment(taskId: string, input: CreateCommentInput): Promise<CommentView>;
  updateComment(commentId: string, input: UpdateCommentInput): Promise<CommentView>;
  deleteComment(commentId: string): Promise<CommentView>;
  listTaskRuns(taskId: string): Promise<RunView[]>;
  listProjectRuns(projectId: string, query?: ProjectRunsQuery): Promise<RunPage>;
  getRunDetail(runId: string): Promise<RunDetailView>;
  listRunEvents(runId: string): Promise<RunEventView[]>;
  getArtifactMetadata(artifactId: string): Promise<ArtifactMetadataView>;
  getArtifactPreviewDescriptor(artifactId: string): Promise<ArtifactPreviewDescriptorView>;
  queueTask(taskId: string, expectedRevision: number): Promise<TaskQueueResponse>;
  stopTask(taskId: string, input: { reason: string; expected_revision: number }): Promise<StopTaskResponse>;
  confirmProof(taskId: string, input: { round_id: string; note?: string }): Promise<ConfirmProofResponse>;
  cancelTask(
    taskId: string,
    input: { reason?: string; expected_revision: number },
  ): Promise<TaskCancelResponse>;
  unblockTask(taskId: string, input: UnblockRequest): Promise<UnblockResponse>;
  splitTask(taskId: string, input: SplitTaskRequest): Promise<SplitTaskResponse>;
  submitReview(runId: string, input: ReviewSubmitRequest, expectedRevision: number): Promise<ReviewSubmitResponse>;
  cancelRun(runId: string, reason: string | undefined, expectedRevision: number): Promise<RunCancelResponse>;
  listKnowledge(
    projectId: string,
    statuses: KnowledgeStatus[],
  ): Promise<KnowledgeDocumentView[]>;
  proposeKnowledge(
    projectId: string,
    input: ProposeKnowledgeRequest,
  ): Promise<KnowledgeDocumentView>;
  approveKnowledge(
    projectId: string,
    documentId: string,
    expectedRevision: number,
    note?: string,
  ): Promise<KnowledgeDocumentView>;
  rejectKnowledge(
    projectId: string,
    documentId: string,
    expectedRevision: number,
    note?: string,
  ): Promise<KnowledgeDocumentView>;
  searchKnowledge(
    projectId: string,
    query: KnowledgeSearchQuery,
  ): Promise<KnowledgeDocumentView[]>;
  updateKnowledge(
    projectId: string,
    documentId: string,
    input: UpdateKnowledgeInput,
  ): Promise<KnowledgeDocumentView>;
  knowledgeLifecycleAction(
    projectId: string,
    documentId: string,
    action: KnowledgeLifecycleAction,
    expectedRevision?: number,
  ): Promise<KnowledgeDocumentView>;
  supersedeKnowledge(
    projectId: string,
    documentId: string,
    input: SupersedeKnowledgeInput,
  ): Promise<KnowledgeDocumentView>;
  compareKnowledge(
    projectId: string,
    documentId: string,
    params?: { from?: string; to?: string },
  ): Promise<KnowledgeVersionCompareView>;
  getKnowledgeHistory(
    projectId: string,
    documentId: string,
  ): Promise<KnowledgeHistoryView>;
  listTeams(projectId: string): Promise<TeamView[]>;
  getTeam(projectId: string, teamId: string): Promise<TeamView>;
  createTeam(projectId: string, input: CreateTeamInput): Promise<TeamView>;
  updateTeam(projectId: string, teamId: string, input: UpdateTeamInput): Promise<TeamView>;
  deleteTeam(projectId: string, teamId: string, confirmation?: string): Promise<void>;
  archiveTeam(projectId: string, teamId: string): Promise<TeamView>;
  restoreTeam(projectId: string, teamId: string): Promise<TeamView>;
  makeDefaultTeam(projectId: string, teamId: string): Promise<TeamView>;
  draftRoleAssistant(
    projectId: string,
    input: RoleDraftAssistantInput,
  ): Promise<RoleDraftAssistantView>;
  listRoles(projectId: string, query?: RoleListQuery): Promise<RoleView[]>;
  createRole(projectId: string, input: CreateRoleInput): Promise<RoleView>;
  updateRole(projectId: string, roleId: string, input: UpdateRoleInput): Promise<RoleView>;
  listAgents(projectId: string, query?: AgentListQuery): Promise<AgentRosterView[]>;
  listModelAvailability(
    projectId: string,
    includeResolved?: boolean,
  ): Promise<ModelAvailabilityPauseView[]>;
  createAgent(projectId: string, input: CreateAgentInput): Promise<AgentRosterView>;
  updateAgent(
    projectId: string,
    agentId: string,
    input: UpdateAgentInput,
  ): Promise<AgentRosterView>;
  deleteAgent(projectId: string, agentId: string): Promise<void>;
  getQuota(projectId: string): Promise<import("./settings/quota").QuotaView>;
  saveQuota(projectId: string, input: import("./settings/quota").Manual): Promise<void>;
  getBudgets(projectId: string): Promise<BudgetLimitsView>;
  getBudgetStatus(projectId: string, taskId?: string): Promise<BudgetStatusView>;
  putBudgets(projectId: string, input: UpdateBudgetLimitsInput): Promise<BudgetLimitsView>;
  listBoosts(projectId: string, query?: BoostListQuery): Promise<BoostView[]>;
  getBoost(projectId: string, boostId: string): Promise<BoostView>;
  createBoost(projectId: string, input: CreateBoostInput): Promise<BoostView>;
  revokeBoost(projectId: string, boostId: string, reason: string): Promise<BoostView>;
  listTemporaryAgentBoosts(projectId: string): Promise<TemporaryAgentBoostListResponse>;
  previewTemporaryAgentBoost(
    projectId: string,
    input: TemporaryAgentBoostStartInput,
  ): Promise<TemporaryAgentBoostPreviewView>;
  startTemporaryAgentBoost(
    projectId: string,
    input: TemporaryAgentBoostStartInput,
  ): Promise<TemporaryAgentBoostStartResponse>;
  stopAllTemporaryAgentBoosts(projectId: string): Promise<TemporaryAgentBoostStopResponse>;
  getSchedule(projectId: string): Promise<ProjectScheduleView>;
  putSchedule(
    projectId: string,
    input: PutProjectScheduleInput,
  ): Promise<ProjectScheduleView>;
  getReadyWait(projectId: string): Promise<ReadyWaitView>;
  resumeProjectQueue(projectId: string, revision: number, deadline: string): Promise<void>;
  listAutonomySchedules(
    projectId: string,
    query?: { state?: string; cadence?: string },
  ): Promise<AutonomyScheduleView[]>;
  createAutonomySchedule(
    projectId: string,
    input: CreateAutonomyScheduleInput,
  ): Promise<AutonomyScheduleView>;
  getAutonomySchedule(projectId: string, scheduleId: string): Promise<AutonomyScheduleView>;
  updateAutonomySchedule(
    projectId: string,
    scheduleId: string,
    input: UpdateAutonomyScheduleInput,
  ): Promise<AutonomyScheduleView>;
  autonomyScheduleAction(
    projectId: string,
    scheduleId: string,
    action: "enable" | "pause" | "resume" | "cancel",
    expectedRevision?: number,
  ): Promise<AutonomyScheduleView>;
  listAutonomySessions(
    projectId: string,
    query?: { schedule_id?: string; state?: string; limit?: number },
  ): Promise<AutonomySessionView[]>;
  getAutonomySession(projectId: string, sessionId: string): Promise<AutonomySessionView>;
  stopAutonomySession(
    projectId: string,
    sessionId: string,
    detail?: string,
  ): Promise<AutonomySessionView>;
  getAutonomyReport(
    projectId: string,
    sessionId: string,
    version?: number,
  ): Promise<AutonomyReportView>;
  markAutonomyReportReviewed(
    projectId: string,
    sessionId: string,
    note?: string,
    expectedVersion?: number,
  ): Promise<AutonomyReportView>;
  regenerateAutonomyReport(
    projectId: string,
    sessionId: string,
  ): Promise<AutonomyReportView>;
  listAutonomySessionFeatures(
    projectId: string,
    sessionId: string,
    cursor?: string,
  ): Promise<AutonomyFeaturePage>;
  decideAutonomyFeature(
    projectId: string,
    sessionId: string,
    taskId: string,
    input: AutonomyFeatureDecisionInput,
  ): Promise<AutonomyFeatureDecisionResponse>;
  listAutonomyProposals(
    projectId: string,
    query?: { session_id?: string; state?: string },
  ): Promise<AutonomyProposalView[]>;
  getAutonomyProposal(projectId: string, proposalId: string): Promise<AutonomyProposalView>;
  approveAutonomyProposal(
    projectId: string,
    proposalId: string,
  ): Promise<AutonomyProposalView>;
  rejectAutonomyProposal(
    projectId: string,
    proposalId: string,
    feedback: string,
  ): Promise<AutonomyProposalView>;
  listAutonomyDecisions(projectId: string): Promise<AutonomyDecisionView[]>;
  listAuditReports(projectId: string, query?: AuditReportQuery): Promise<AuditReportView[]>;
  listAuditRequests(projectId: string, query?: AuditRequestQuery): Promise<AuditRequestView[]>;
  createAuditRequest(projectId: string, input: AuditRequestStartInput): Promise<AuditRequestView>;
  getAuditReport(reportId: string): Promise<AuditReportView>;
  createRemediationTasks(
    reportId: string,
    input: CreateRemediationTasksInput,
  ): Promise<CreateRemediationTasksResponse>;
  dismissAuditFinding(
    reportId: string,
    findingKey: string,
    input: DismissFindingInput,
  ): Promise<AuditReportView>;
  restoreAuditFinding(
    reportId: string,
    findingKey: string,
    input?: RestoreFindingInput,
  ): Promise<AuditReportView>;
  listMemberships(projectId: string): Promise<MembershipView[]>;
  addMembership(projectId: string, input: AddMembershipInput): Promise<MembershipView>;
  updateMembership(
    projectId: string,
    accountId: string,
    role: ProjectRole,
  ): Promise<MembershipView>;
  removeMembership(projectId: string, accountId: string): Promise<void>;
  getMetrics(projectId: string, query?: ProjectMetricsQuery): Promise<ProjectMetricsView>;
  getPreferences(): Promise<PreferencesSnapshot>;
  putPreferences(
    input: UpdatePreferencesRequest,
    ifMatchRevision?: number,
  ): Promise<PreferencesSnapshot>;
  listEnvironments(projectId: string): Promise<EnvironmentView[]>;
  createEnvironment(projectId: string, input: CreateEnvironmentInput): Promise<EnvironmentView>;
  updateEnvironment(
    projectId: string,
    environmentId: string,
    input: UpdateEnvironmentInput,
  ): Promise<EnvironmentView>;
  deleteEnvironment(
    projectId: string,
    environmentId: string,
    expectedRevision?: number,
  ): Promise<void>;
  listEnvironmentDeployments(
    projectId: string,
    environmentId: string,
  ): Promise<EnvironmentDeploymentView[]>;
  listEnvironmentEvents(
    projectId: string,
    environmentId: string,
  ): Promise<EnvironmentDeploymentEventView[]>;
  triggerEnvironmentDeployment(
    projectId: string,
    environmentId: string,
    input: TriggerDeploymentInput,
  ): Promise<EnvironmentDeploymentView>;
  refreshEnvironmentDeployment(
    projectId: string,
    environmentId: string,
    deploymentId: string,
  ): Promise<EnvironmentDeploymentView>;
  cancelEnvironmentDeployment(
    projectId: string,
    environmentId: string,
    deploymentId: string,
    reason?: string,
  ): Promise<EnvironmentDeploymentView>;
  rollbackEnvironmentDeployment(
    projectId: string,
    environmentId: string,
    input: RollbackDeploymentInput,
  ): Promise<EnvironmentDeploymentView>;
  listEnvironmentCandidates(projectId: string): Promise<EnvironmentCandidateView[]>;
  createEnvironmentCandidate(
    projectId: string,
    input: CreateCandidateInput,
  ): Promise<EnvironmentCandidateView>;
  promoteEnvironmentCandidate(
    projectId: string,
    environmentId: string,
    candidateId: string,
    input?: { reason?: string; version_tag?: string; expected_revision?: number },
  ): Promise<EnvironmentDeploymentView>;
  getProductionTarget(
    projectId: string,
    environmentId: string,
  ): Promise<ProductionTargetView>;
  deployProduction(
    projectId: string,
    environmentId: string,
    input: ProductionDeployInput,
  ): Promise<EnvironmentDeploymentView>;
  getTaskDeployments(taskId: string): Promise<TaskDeploymentSummaryView>;
}

export interface HubTransportRequest {
  idempotencyKey?: string;
  method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  path: string;
  query?: Record<string, string | string[] | number | boolean | undefined>;
  body?: unknown;
  headers?: Record<string, string>;
  ifMatch?: string;
  signal?: AbortSignal;
}

export interface HubTransportResponse {
  status: number;
  ok: boolean;
  body: unknown;
  etag?: string;
  headers?: Record<string, string>;
}

export type HubTransport = (request: HubTransportRequest) => Promise<HubTransportResponse>;

export interface PreferencesCache {
  load(): AccountPreferencesView | null;
  save(preferences: AccountPreferencesView): void;
  clear(): void;
}

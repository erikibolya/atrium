/**
 * Hub wire DTOs mirroring `crates/atrium-contracts` (snake_case fields preserved) and the
 * injectable `HubApi` adapter surface used by the Hub/Board module.
 */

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
export type BoardTab = "queued" | "in_progress" | "failed" | "done" | "cancelled";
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
  queued: number;
  in_progress: number;
  failed: number;
  done: number;
  cancelled: number;
  total: number;
}

export interface BoardChildView {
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

export interface BoardCardView {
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

export interface BoardQueryParams {
  tab?: BoardTab;
  q?: string;
  priority?: number;
  expanded?: string[];
  include_cancelled?: boolean;
  limit?: number;
  cursor?: string;
}

export interface TaskView {
  id: string;
  project_id: string;
  parent_id?: string;
  title: string;
  description?: string;
  kind: TaskKind;
  status: TaskStatus;
  priority: number;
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

export interface TaskFeedbackView {
  task_id: string;
  project_id: string;
  task_status: TaskStatus;
  task_revision: number;
  retry_guidance?: string;
  last_feedback_signature?: string;
  same_signature_streak: number;
  needs_attention_reason?: string;
  attempts_used: number;
  max_attempts: number;
  infrastructure_attempts: number;
  max_infrastructure_attempts: number;
  decisions: CursorPage<FeedbackDecisionView>;
}

export interface TaskQueueResponse {
  task: TaskView;
}
export interface TaskCancelResponse {
  task: TaskView;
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
export interface SplitChildDraftRequest {
  key?: string;
  title: string;
  description?: string;
  acceptance_criteria?: string;
  kind?: TaskKind;
  priority?: number;
  parent_id?: string;
}
export interface SplitTaskRequest {
  children: SplitChildDraftRequest[];
  expected_revision?: number;
}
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

export interface RunView {
  id: string;
  task_id: string;
  project_id: string;
  attempt_number: number;
  worker_id?: string;
  status: RunStatus;
  failure_class?: string;
  failure_reason?: string;
  branch_name?: string;
  base_branch?: string;
  base_commit?: string;
  head_commit?: string;
  merge_commit?: string;
  verify_command?: string;
  verify_exit_code?: number;
  verify_output?: string;
  usage?: TokenUsage;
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
  passed: boolean;
  timed_out: boolean;
  duration_ms?: number;
}

export interface FailureSummaryView {
  class: string;
  reason: string;
  message?: string;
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
  verify?: VerifyResultView;
  review?: ReviewSummaryView;
  usage?: TokenUsage;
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
  revision: number;
  created_at: string;
  updated_at: string;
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
    state: "active" | "paused" | "draining" | string;
    revision: number;
    ready_tasks: number;
    running_tasks: number;
    blocked_tasks: number;
    needs_attention_tasks: number;
    queued_commands: number;
    active_commands: number;
  };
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

export interface HubApi {
  getSession(): Promise<SessionView>;
  listProjects(): Promise<ProjectView[]>;
  createProject(input: {
    name: string;
    slug?: string;
    description?: string;
  }): Promise<ProjectView>;
  archiveProject(projectId: string, expectedRevision: number): Promise<ProjectView>;
  getBoard(projectId: string, query: BoardQueryParams): Promise<BoardSnapshotView>;
  getTask(taskId: string): Promise<TaskView>;
  getTaskFeedback(taskId: string): Promise<TaskFeedbackView>;
  listTaskRuns(taskId: string): Promise<RunView[]>;
  getRunDetail(runId: string): Promise<RunDetailView>;
  listRunEvents(runId: string): Promise<RunEventView[]>;
  queueTask(taskId: string, expectedRevision: number): Promise<TaskQueueResponse>;
  cancelTask(
    taskId: string,
    input: { reason?: string; expected_revision: number },
  ): Promise<TaskCancelResponse>;
  unblockTask(taskId: string, input: UnblockRequest): Promise<UnblockResponse>;
  splitTask(taskId: string, input: SplitTaskRequest): Promise<SplitTaskResponse>;
  submitReview(runId: string, input: ReviewSubmitRequest): Promise<ReviewSubmitResponse>;
  cancelRun(runId: string, reason?: string): Promise<RunCancelResponse>;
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
  getMetrics(projectId: string): Promise<ProjectMetricsView>;
  getPreferences(): Promise<PreferencesSnapshot>;
  putPreferences(
    input: UpdatePreferencesRequest,
    ifMatchRevision?: number,
  ): Promise<PreferencesSnapshot>;
}

export interface HubTransportRequest {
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

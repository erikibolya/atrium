/**
 * Ops wire DTOs mirroring `crates/atrium-contracts` (P7-01/P7-02, snake_case preserved) and the
 * injectable `OpsApi` adapter surface. Only safe metadata ever appears here; hashes and secret
 * values are never part of these views.
 */

export type OpsLocale = "en" | "cs";
export type GlobalRole = "owner" | "admin" | "member";
export type AccountStatus = "active" | "disabled";
export type PrincipalKind = "session" | "pat" | "agent_token";
export type PreferencesDensity = "compact" | "comfortable";

export interface AccountView {
  id: string;
  email: string;
  display_name: string;
  global_role: GlobalRole;
  status: AccountStatus;
  revision?: number;
  created_at?: string;
  updated_at?: string;
}

export interface SessionView {
  account: AccountView;
  principal: {
    kind: PrincipalKind;
    account_id?: string;
    global_role?: GlobalRole;
    scopes: string[];
    project_ids: string[];
    read_only: boolean;
    token_id?: string;
    agent_token_id?: string;
    worker_id?: string;
  };
  csrf_token?: string;
  available_projects?: Array<{
    id: string;
    name: string;
    slug: string;
    status: string;
    role?: string;
  }>;
  session_id?: string;
  expires_at?: string;
  server_time: string;
}

export interface CursorPage<T> {
  items: T[];
  next_cursor?: string;
  has_more: boolean;
}

export interface OpsApiErrorShape {
  code?: string;
  message?: string;
  request_id?: string;
  retryable?: boolean;
  details?: Record<string, unknown>;
}

// ---------------------------------------------------------------------------
// P7-01 observability DTOs
// ---------------------------------------------------------------------------

export type ComponentStatus = "ok" | "failing";
export type ReadinessStatus = "ready" | "not_ready";
export type OpsAlertState = "normal" | "warning" | "critical";

export interface OpsConfigSummaryView {
  supervisor_enabled: boolean;
  supervisor_tick_interval_ms: number;
  supervisor_wake_fallback_ms: number;
  deploy_drain_timeout_ms: number;
  worker_offline_after_ms: number;
  cookie_secure: boolean;
  dev_insecure_cookies: boolean;
  public_url_configured: boolean;
  log_filter: string;
  log_ring_capacity_entries: number;
  log_ring_max_bytes: number;
  log_ring_retention_ms: number;
  artifact_project_quota_bytes?: number | null;
  artifact_project_quota_count?: number | null;
  artifact_total_quota_bytes?: number | null;
  artifact_total_quota_count?: number | null;
}

export interface OpsRuntimeView {
  service: string;
  version: string;
  build_commit?: string;
  expected_worker_commit?: string;
  migration_version?: number;
  started_at: string;
  uptime_ms: number;
  config: OpsConfigSummaryView;
}

export interface OpsVersionView {
  server_time: string;
  as_of: string;
  as_of_seq: number;
  runtime: OpsRuntimeView;
}

export interface OpsReadinessView {
  status: ReadinessStatus;
  checks: {
    database: ComponentStatus;
    migrations: ComponentStatus;
    artifact_store: ComponentStatus;
  };
  db_latency_ms?: number;
  migration_version?: number;
  artifact_root_writable: boolean;
}

export interface OpsQuotaView {
  max_bytes?: number | null;
  max_count?: number | null;
}

export interface OpsStorageSummaryView {
  artifact_root_writable: boolean;
  total_artifacts: number;
  active_artifacts: number;
  soft_deleted_artifacts: number;
  purged_artifacts: number;
  total_metadata_bytes: number;
  total_quota: OpsQuotaView;
}

export interface OpsRetentionConfigView {
  soft_delete_grace_seconds: number;
  tombstone_retention_seconds: number;
  default_retention_seconds?: number | null;
  orphan_temp_max_age_seconds: number;
}

export interface OpsBackupVerificationView {
  verified_at: string;
  healthy: boolean;
  total_artifacts: number;
  active_artifacts: number;
  soft_deleted_artifacts: number;
  purged_artifacts: number;
  total_metadata_bytes: number;
  referenced_blobs: number;
  verified_blobs: number;
  missing_blobs: number;
  hash_mismatches: number;
  size_mismatches: number;
  unsafe_blobs: number;
  stored_blobs: number;
  stored_bytes: number;
  orphan_blobs: number;
  orphan_bytes: number;
  temp_files: number;
}

export interface OpsProjectStorageView {
  project_id: string;
  project_name: string;
  artifact_count: number;
  total_bytes: number;
  quota: OpsQuotaView;
  bytes_usage_bps?: number;
  count_usage_bps?: number;
  over_quota: boolean;
}

export interface OpsStorageView {
  server_time: string;
  as_of: string;
  as_of_seq: number;
  summary: OpsStorageSummaryView;
  retention: OpsRetentionConfigView;
  last_cleanup_at?: string;
  projects: OpsProjectStorageView[];
  backup_verification: OpsBackupVerificationView;
}

export type WorkerHealthStatus =
  | "idle"
  | "busy"
  | "draining"
  | "updating"
  | "degraded"
  | "offline"
  | "revoked";

export interface WorkerHealthView {
  worker_id: string;
  name: string;
  worker_key?: string;
  version: string;
  build_commit: string;
  opencode_version?: string;
  platform: string;
  arch?: string;
  status: WorkerHealthStatus;
  wire_status: string;
  stale_build: boolean;
  last_heartbeat_at?: string;
  last_heartbeat_age_ms?: number;
  registered_at: string;
  updated_at: string;
  revoked_at?: string;
  capacity_slots: number;
  recommended_capacity_slots: number;
  build_capacity_slots: number;
  capacity_override?: number;
  build_capacity_override?: number;
  used_slots: number;
  active_leases: number;
}

export interface WorkerHealthSummaryView {
  registered: number;
  online: number;
  idle: number;
  busy: number;
  offline: number;
  revoked: number;
  degraded: number;
  draining: number;
  updating: number;
  stale_build: number;
  total_capacity_slots: number;
  used_slots: number;
  active_leases: number;
}

export interface OpsWorkersView {
  server_time: string;
  as_of: string;
  as_of_seq: number;
  expected_commit?: string;
  summary: WorkerHealthSummaryView;
  workers: WorkerHealthView[];
}

export interface OpsProjectAllowlistView {
  project_id: string;
  name: string;
  status: "active" | "archived";
}

export interface OpsWorkerDetailView extends WorkerHealthView {
  active_update_job_id?: string;
  update_recovery_available?: boolean;
  server_time: string;
  as_of: string;
  as_of_seq: number;
  expected_commit?: string;
  protocol_version: number;
  desired_state: string;
  capabilities?: {
    command_kinds?: string[];
    sandboxes?: string[];
    renderers?: Array<{ name?: string; adapter_version?: string; protocol_versions?: number[] }>;
    opencode?: { version?: string };
    hardware?: {
      logical_cores?: number;
      physical_cores?: number;
      total_ram_bytes?: number;
    };
    disk?: {
      pressure: "normal" | "clean" | "stop" | "unavailable";
      local_free_bytes?: number;
      host_free_bytes?: number;
      host_required: boolean;
      cleanup_enabled: boolean;
      removed_bytes: number;
      cache_gib: number;
    };
    opencode_live?: {
      online: boolean;
      version?: string;
      message: string;
      sessions?: Array<{ session_id: string; status?: string; title?: string }>;
      probed_at: string;
    };
    [key: string]: unknown;
  };
  toolchains?: Array<{ name: string; version: string; path_class?: string }>;
  capacity_labels?: string[];
  capability_tags?: string[];
  project_allowlist: OpsProjectAllowlistView[];
  build_status?: {
    worker_id: string;
    build_status: string;
    renderer_status: string;
    stale_build: boolean;
    stale_renderer: boolean;
    degraded: boolean;
    design_render_allowed: boolean;
    reasons?: unknown[];
    evaluated_at: string;
  };
}

export interface CommandStatusCountsView {
  queued: number;
  claimed: number;
  running: number;
  completed: number;
  failed: number;
  cancelled: number;
  total: number;
}

export interface TaskStatusCountsView {
  backlog: number;
  ready: number;
  running: number;
  review: number;
  done: number;
  blocked: number;
  cancelled: number;
  total: number;
}

export interface LoopStateCountsView {
  active: number;
  paused: number;
  draining: number;
  stopped: number;
  total: number;
}

export interface QueueHealthView {
  commands: CommandStatusCountsView;
  tasks: TaskStatusCountsView;
  active_leases: number;
  expired_leases: number;
  pending_recovery: number;
  oldest_queued_age_ms?: number;
  oldest_queued_at?: string;
  oldest_queued_command_id?: string;
  stuck_runs: number;
  loops: LoopStateCountsView;
}

export interface ProjectQueueSummaryView {
  project_id: string;
  project_name: string;
  project_status: "active" | "archived";
  loop_state: "active" | "paused" | "draining" | "stopped";
  loop_revision: number;
  ready_tasks: number;
  running_tasks: number;
  blocked_tasks: number;
  needs_attention_tasks: number;
  queued_commands: number;
  active_commands: number;
  active_runs: number;
  loop_stop_reason?: string;
  loop_stop_detail?: string;
  loop_stopped_at?: string;
  loop_deadline_at?: string;
}

export interface OpsQueueView {
  server_time: string;
  as_of: string;
  as_of_seq: number;
  health: QueueHealthView;
  projects: ProjectQueueSummaryView[];
}

export interface OpsRunSummaryView {
  active: number;
  stuck: number;
  awaiting_review: number;
  recent_failed: number;
  recent_failed_window_ms: number;
  expired_leases: number;
}

export type OpsRunCategory = "active" | "stuck" | "awaiting_review" | "recent_failed";

export interface OpsRunView {
  run_id: string;
  task_id: string;
  task_title: string;
  project_id: string;
  project_name: string;
  status: string;
  failure_class?: string;
  failure_reason?: string;
  attempt_number: number;
  worker_id?: string;
  worker_name?: string;
  worker_last_heartbeat_at?: string;
  worker_heartbeat_age_ms?: number;
  lease_id?: string;
  lease_claimed_at?: string;
  lease_expires_at?: string;
  lease_age_ms?: number;
  lease_expired: boolean;
  stuck: boolean;
  awaiting_review: boolean;
  created_at: string;
  started_at?: string;
  finished_at?: string;
  last_event_at?: string;
  last_event_type?: string;
  last_event_summary?: string;
}

export interface OpsRunsView {
  server_time: string;
  as_of: string;
  as_of_seq: number;
  summary: OpsRunSummaryView;
  stuck_criteria: string;
  items: OpsRunView[];
  next_cursor?: string;
  has_more: boolean;
}

export type OpsLogLevel = "trace" | "debug" | "info" | "warn" | "error";

export interface OpsLogEntry {
  seq: number;
  timestamp: string;
  level: OpsLogLevel;
  target: string;
  message: string;
  request_id?: string;
  project_id?: string;
  actor_id?: string;
  worker_id?: string;
  action?: string;
  status?: string;
  latency_ms?: number;
  fields?: Record<string, unknown>;
}

export interface OpsLogRetentionView {
  capacity_entries: number;
  max_bytes: number;
  retention_ms: number;
  stored_entries: number;
  stored_bytes: number;
  dropped_entries: number;
  oldest_timestamp?: string;
  newest_timestamp?: string;
  persistent: boolean;
  single_process: boolean;
}

export interface OpsLogsView {
  server_time: string;
  as_of: string;
  items: OpsLogEntry[];
  next_cursor?: string;
  has_more: boolean;
  retention: OpsLogRetentionView;
}

export interface OpsLogsQuery {
  level?: OpsLogLevel;
  target?: string;
  request_id?: string;
  project_id?: string;
  worker_id?: string;
  actor_id?: string;
  q?: string;
  since?: string;
  limit?: number;
  cursor?: string;
}

export interface RunStatusCountsView {
  starting: number;
  running: number;
  waiting_for_approval: number;
  succeeded: number;
  failed: number;
  cancelled: number;
  total: number;
}

export interface RunMetricsView {
  total_runs: number;
  tasks_with_runs: number;
  by_status: RunStatusCountsView;
  active_runs: number;
  retry_runs: number;
  max_attempt_number: number;
  verify: {
    passed: number;
    failed: number;
    not_run: number;
    total: number;
  };
  durations: {
    started_runs: number;
    finished_runs: number;
    timed_runs: number;
    total_ms: number;
    average_ms: number;
    max_ms: number;
  };
  completed_runs: number;
  merged_runs: number;
}

export interface ThroughputBucketView {
  bucket_start: string;
  bucket_end: string;
  runs_started: number;
  runs_finished: number;
  runs_succeeded: number;
  runs_failed: number;
  runs_cancelled: number;
}

export interface CostBucketView {
  bucket_start: string;
  bucket_end: string;
  entries: number;
  cost_micros: number;
  tokens_in: number;
  tokens_out: number;
  total_tokens: number;
  known_cost_entries: number;
  unknown_cost_entries: number;
  known_token_entries: number;
  unknown_token_entries: number;
}

export interface OpsMetricsView {
  server_time: string;
  as_of: string;
  as_of_seq: number;
  window: {
    from: string;
    to: string;
    bucket: "hour" | "day";
  };
  runs: RunMetricsView;
  throughput: ThroughputBucketView[];
  tasks: TaskStatusCountsView;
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
    reviewer_agent: number;
    human: number;
    system: number;
    with_feedback_signature: number;
    distinct_feedback_signatures: number;
  };
  cost: {
    entries: number;
    cost_micros: number;
    tokens_in: number;
    tokens_out: number;
    total_tokens: number;
    known_cost_entries: number;
    unknown_cost_entries: number;
    known_token_entries: number;
    unknown_token_entries: number;
    by_bucket: CostBucketView[];
  };
  workers: WorkerHealthSummaryView;
  queue: QueueHealthView;
  projects: ProjectQueueSummaryView[];
}

export interface OpsMetricsQuery {
  from?: string;
  to?: string;
  bucket?: "hour" | "day";
}

export interface OpsAlertView {
  kind: string;
  state: OpsAlertState;
  measured_value: number;
  unit: "count" | "milliseconds" | "basis_points" | "boolean";
  warning_threshold?: number;
  critical_threshold?: number;
  description: string;
  since: string;
  last_changed: string;
  evaluated_at: string;
}

export interface OpsAlertSummaryView {
  normal: number;
  warning: number;
  critical: number;
  total: number;
  highest: OpsAlertState;
}

export interface OpsAlertsView {
  server_time: string;
  as_of: string;
  items: OpsAlertView[];
  summary: OpsAlertSummaryView;
}

export interface OpsTemporaryBoostSummaryView {
  active_boosts: number;
  active_agents: number;
}

export interface OpsOverviewView {
  server_time: string;
  as_of: string;
  as_of_seq: number;
  runtime: OpsRuntimeView;
  readiness: OpsReadinessView;
  workers: WorkerHealthSummaryView;
  queue: QueueHealthView;
  runs: OpsRunSummaryView;
  storage: OpsStorageSummaryView;
  alerts: OpsAlertSummaryView;
  temporary_boosts: OpsTemporaryBoostSummaryView;
}

// ---------------------------------------------------------------------------
// P7-02 Ops admin read DTOs
// ---------------------------------------------------------------------------

export interface OpsAdminAccountView {
  id: string;
  email: string;
  display_name: string;
  global_role: GlobalRole;
  status: AccountStatus;
  created_at: string;
  updated_at: string;
}

export interface OpsAdminAccountListQuery {
  limit?: number;
  cursor?: string;
  q?: string;
  status?: AccountStatus;
  global_role?: GlobalRole;
}

export type OpsAdminTokenState = "active" | "revoked" | "expired";

export interface OpsAdminPatView {
  id: string;
  account_id: string;
  account_email: string;
  account_display_name: string;
  account_global_role: GlobalRole;
  name: string;
  token_prefix: string;
  scopes: string[];
  read_only: boolean;
  state: OpsAdminTokenState;
  project_ids: string[];
  projects: OpsProjectAllowlistView[];
  expires_at?: string;
  last_used_at?: string;
  revoked_at?: string;
  created_at: string;
  updated_at: string;
}

export interface OpsAdminPatListQuery {
  limit?: number;
  cursor?: string;
  status?: OpsAdminTokenState;
  account_id?: string;
}

export interface OpsAdminAgentTokenView {
  id: string;
  name: string;
  token_prefix: string;
  scopes: string[];
  state: OpsAdminTokenState;
  worker_id?: string;
  project_ids: string[];
  projects: OpsProjectAllowlistView[];
  created_by: string;
  created_by_email: string;
  created_by_display_name: string;
  expires_at?: string;
  last_used_at?: string;
  revoked_at?: string;
  created_at: string;
  updated_at: string;
}

export interface OpsAdminAgentTokenListQuery {
  limit?: number;
  cursor?: string;
  status?: OpsAdminTokenState;
  account_id?: string;
}

export type OpsAdminSessionState =
  | "active"
  | "idle_expired"
  | "expired"
  | "revoked"
  | "account_disabled";

export interface OpsAdminSessionView {
  id: string;
  account_id: string;
  account_email: string;
  account_display_name: string;
  account_global_role: GlobalRole;
  account_status: AccountStatus;
  state: OpsAdminSessionState;
  current: boolean;
  ip_address?: string;
  user_agent?: string;
  created_at: string;
  last_seen_at: string;
  expires_at: string;
  revoked_at?: string;
}

export interface OpsAdminSessionListQuery {
  limit?: number;
  cursor?: string;
  status?: OpsAdminSessionState;
  account_id?: string;
}

export type OpsAdminAuditOutcome = "success" | "failure" | "denied";
export type OpsAdminAuditActorType = "user" | "agent" | "worker" | "system" | "anonymous";

export interface OpsAdminAuditEventView {
  id: string;
  seq: number;
  actor_type: OpsAdminAuditActorType;
  actor_id?: string;
  account_id?: string;
  actor_token_id?: string;
  project_id?: string;
  action: string;
  target?: { kind: string; id: string };
  outcome: OpsAdminAuditOutcome;
  metadata: Record<string, unknown>;
  ip_address?: string;
  user_agent?: string;
  request_id?: string;
  created_at: string;
}

export interface OpsAdminAuditEventListQuery {
  limit?: number;
  cursor?: string;
  account_id?: string;
  action?: string;
  project_id?: string;
  outcome?: OpsAdminAuditOutcome;
  created_after?: string;
  created_before?: string;
}

// ---------------------------------------------------------------------------
// P7-04 Ops parity admin DTOs (accounts, invites, resets, tokens, updates)
// ---------------------------------------------------------------------------

export interface CreateAccountRequest {
  email: string;
  display_name: string;
  password: string;
  global_role?: GlobalRole;
}

export interface UpdateAccountRequest {
  display_name?: string;
  global_role?: GlobalRole;
  status?: AccountStatus;
  expected_revision?: number;
}

export type InviteStatus = "pending" | "accepted" | "revoked" | "expired";

export interface InviteView {
  id: string;
  email: string;
  global_role: GlobalRole;
  status: InviteStatus;
  created_by?: string;
  expires_at: string;
  accepted_at?: string;
  accepted_by?: string;
  revoked_at?: string;
  created_at: string;
  updated_at: string;
}

export interface InviteCreateRequest {
  email: string;
  global_role?: GlobalRole;
  expires_in_ms?: number;
}

export interface InviteCreatedResponse {
  invite: InviteView;
  token: string;
  accept_url: string;
}

export interface InviteListQuery {
  limit?: number;
  cursor?: string;
  status?: InviteStatus;
}

export type PasswordResetStatus = "pending" | "used" | "revoked" | "expired";

export interface PasswordResetView {
  id: string;
  account_id: string;
  status: PasswordResetStatus;
  created_by?: string;
  expires_at: string;
  used_at?: string;
  revoked_at?: string;
  created_at: string;
}

export interface PasswordResetCreateRequest {
  expires_in_ms?: number;
}

export interface PasswordResetCreatedResponse {
  password_reset: PasswordResetView;
  token: string;
  reset_url: string;
}

export interface PasswordResetListQuery {
  limit?: number;
  cursor?: string;
}

export interface PersonalAccessTokenView {
  id: string;
  account_id: string;
  name: string;
  token_prefix: string;
  scopes: string[];
  project_ids: string[];
  read_only: boolean;
  expires_at?: string;
  last_used_at?: string;
  revoked_at?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateTokenRequest {
  name: string;
  scopes: string[];
  project_ids: string[];
  read_only?: boolean;
  expires_at?: string;
}

export interface PatCreateResponse {
  token: string;
  pat: PersonalAccessTokenView;
}

export interface PatSelfRevokeResponse {
  pat: PersonalAccessTokenView;
}

export interface AgentTokenView {
  id: string;
  name: string;
  token_prefix: string;
  scopes: string[];
  project_ids: string[];
  worker_id?: string;
  expires_at?: string;
  last_used_at?: string;
  revoked_at?: string;
  created_by: string;
  created_at: string;
  updated_at: string;
}

export interface CreateAgentTokenRequest {
  name: string;
  scopes: string[];
  project_ids: string[];
  worker_id?: string;
  expires_at?: string;
}

export interface AgentTokenCreateResponse {
  token: string;
  agent_token: AgentTokenView;
}

export interface AgentTokenRevokeResponse {
  agent_token: AgentTokenView;
}

export type RendererAdapterName = "static-html" | "playwright-web" | "blazor-static";
export type WorkerRestartPolicy = "drain_then_restart";

export interface UpdateWorkerArtifact {
  version: string;
  commit: string;
  artifact_url: string;
  sha256: string;
  size_bytes: number;
}

export interface UpdateRendererArtifact {
  name: RendererAdapterName;
  adapter_version: string;
  protocol_versions: number[];
  artifact_url: string;
  sha256: string;
  size_bytes: number;
}

export interface UpdateDependencyArtifact {
  name: string;
  version: string;
  artifact_url: string;
  sha256: string;
  size_bytes: number;
}

export interface UpdateManifest {
  manifest_version: 1;
  update_id: string;
  target_version: string;
  expected_commit: string;
  issued_at: string;
  expires_at: string;
  worker: UpdateWorkerArtifact;
  renderers: UpdateRendererArtifact[];
  dependencies: UpdateDependencyArtifact[];
  restart_policy: WorkerRestartPolicy;
  drain_timeout_ms: number;
}

export interface SignedUpdateManifest {
  signing_key_id: string;
  signature: string;
  manifest: UpdateManifest;
}

export interface ScheduleUpdateRequest {
  worker_ids: string[];
  signed_manifest: SignedUpdateManifest;
}

export type UpdateJobStatus =
  | "requested"
  | "verified"
  | "draining"
  | "installed"
  | "restarted"
  | "failed";

export interface AbandonUpdateRequest {
  worker_id: string;
  expected_status: "requested" | "verified" | "draining" | "installed";
  attempt: number;
  sha256: string;
  worker_stopped: true;
}

export interface UpdateJobView {
  job_id: string;
  worker_id: string;
  status: UpdateJobStatus;
  target_version: string;
  expected_commit: string;
  artifact_url: string;
  sha256: string;
  signing_key_id: string;
  restart_policy: WorkerRestartPolicy;
  drain_timeout_ms: number;
  attempt: number;
  manifest: UpdateManifest;
  requested_by?: string;
  installed_version?: string;
  drained?: boolean;
  restart_scheduled?: boolean;
  last_error_code?: string;
  last_error_message?: string;
  drain_deadline_at?: string;
  created_at: string;
  updated_at: string;
  finished_at?: string;
}

export interface ScheduleUpdateResponse {
  jobs: UpdateJobView[];
}

export interface UpdateJobListResponse {
  items: UpdateJobView[];
}

export type Freshness = "current" | "stale" | "unknown";

export interface StaleReason {
  code: string;
  component?: string;
  expected?: string;
  actual?: string;
}

export interface RendererRegistration {
  name: RendererAdapterName;
  adapter_version: string;
  protocol_versions: number[];
}

export interface WorkerStaleBuildView {
  worker_id: string;
  name: string;
  reported_version: string;
  reported_build_commit: string;
  build_status: Freshness;
  renderer_status: Freshness;
  stale_build: boolean;
  stale_renderer: boolean;
  degraded: boolean;
  design_render_allowed: boolean;
  reasons: StaleReason[];
  evaluated_at: string;
}

export interface StaleBuildSnapshot {
  server_time: string;
  expected_version?: string;
  expected_commit?: string;
  expected_renderers: RendererRegistration[];
  workers: WorkerStaleBuildView[];
}

// P7-05 deploy-wide maintenance drain DTOs (`/api/v1/ops/drain*`).
export interface DeployDrainView {
  active: boolean;
  drained: boolean;
  timed_out: boolean;
  revision: number;
  started_at?: string;
  drained_at?: string;
  timed_out_at?: string;
  resumed_at?: string;
  timeout_ms?: number;
  reason?: string;
  active_leases: number;
  active_projects: number;
  active_workers: number;
}

export interface StartDrainRequest {
  reason?: string;
  timeout_ms?: number;
}

export interface DrainWaitRequest {
  timeout_ms?: number;
}

// ---------------------------------------------------------------------------
// P7-03 Ops actions DTOs (crates/atrium-contracts/src/ops_actions.rs)
// ---------------------------------------------------------------------------

export type OpsActionReasonCode =
  | "incident"
  | "maintenance"
  | "deploy"
  | "stuck_lease"
  | "worker_compromised"
  | "token_leak"
  | "session_risk"
  | "backup_restore"
  | "other";

export type OpsLoopActionKind = "pause" | "resume" | "drain";
export type OpsRunActionKind = "recover" | "retry";
export type OpsLoopState = "active" | "paused" | "draining" | "stopped";

export interface OpsActionReasonedRequest {
  reason_code: OpsActionReasonCode;
  note?: string;
}

export interface OpsLoopActionRequest extends OpsActionReasonedRequest {
  expected_revision?: number;
}

export interface OpsRunActionRequest extends OpsActionReasonedRequest {
  expected_run_revision?: number;
  expected_task_revision?: number;
}

export interface OpsLoopCountsView {
  queued: number;
  ready: number;
  running: number;
  blocked: number;
}

export interface OpsLoopItemView {
  project_id: string;
  project_name: string;
  project_status: "active" | "archived";
  state: OpsLoopState;
  counts: OpsLoopCountsView;
  revision: number;
  updated_by?: string;
  updated_at: string;
  stop_reason?: string;
  stop_detail?: string;
  stopped_at?: string;
  deadline_at?: string;
}

export interface OpsLoopListView {
  server_time: string;
  items: OpsLoopItemView[];
  next_cursor?: string;
  has_more: boolean;
}

export interface OpsLoopActionResponse {
  project_id: string;
  action: OpsLoopActionKind;
  state: OpsLoopState;
  counts: OpsLoopCountsView;
  revision: number;
  updated_at: string;
  replayed: boolean;
}

export interface OpsRunActionResponse {
  run_id: string;
  task_id: string;
  project_id: string;
  action: OpsRunActionKind;
  run_status: string;
  failure_reason?: string;
  task_status: string;
  attempts_used: number;
  infra_attempts: number;
  new_command_id?: string;
  replayed: boolean;
}

export interface OpsWorkerRevokeResponse {
  worker_id: string;
  revoked_at: string;
  status: string;
  revoked_agent_tokens: number;
  active_leases: number;
  replayed: boolean;
}

export interface OpsWorkerCapacityRequest extends OpsActionReasonedRequest {
  /** Omitted = unchanged, null = clear, value = set. */
  capacity_override?: number | null;
  /** Omitted = unchanged, null = clear, value = set. */
  build_capacity_override?: number | null;
}

export interface OpsWorkerCapacityResponse {
  worker_id: string;
  capacity_slots: number;
  recommended_capacity_slots: number;
  build_capacity_slots: number;
  capacity_override?: number;
  build_capacity_override?: number;
  changed: boolean;
  updated_at: string;
  replayed: boolean;
}

export interface OpsWorkerProjectAllowRequest extends OpsActionReasonedRequest {
  project_id: string;
  confirm_project_name: string;
  confirm_worker_name: string;
}

export interface OpsWorkerProjectAllowResponse {
  worker_id: string;
  project_id: string;
  project_name: string;
  added: boolean;
  allowlist_count: number;
  replayed: boolean;
}

export interface OpsPatRevokeResponse {
  token_id: string;
  account_id: string;
  revoked_at: string;
  replayed: boolean;
}

export interface OpsAgentTokenRevokeResponse {
  token_id: string;
  worker_id?: string;
  revoked_at: string;
  replayed: boolean;
}

export interface OpsSessionRevokeResponse {
  session_id: string;
  account_id: string;
  revoked_at: string;
  revoked_current_session: boolean;
  replayed: boolean;
}

export interface OpsAccountSessionsRevokeResponse {
  account_id: string;
  revoked_count: number;
  includes_current_session: boolean;
  replayed: boolean;
}

export interface OpsBackupVerifyResponse {
  verified_at: string;
  healthy: boolean;
  metadata_digest: string;
  report: OpsBackupVerificationView;
  replayed: boolean;
}

export interface OpsRestoreDrillPlanView {
  plan_version: number;
  requires_owner_approval: boolean;
  uses_disposable_database_and_artifact_root: boolean;
  steps: string[];
  cli_command_template: string;
  verification_checks: string[];
}

export interface OpsRestoreDrillPlanResponse {
  plan: OpsRestoreDrillPlanView;
  replayed: boolean;
}

export interface OpsLoopListQuery {
  limit?: number;
  cursor?: string;
}

/** Wrapper returned by every mutating Ops action call (typed data + replay/request metadata). */
export interface OpsActionCall<T> {
  data: T;
  /** True when the server returned `X-Atrium-Idempotent-Replay: true`. */
  idempotentReplay: boolean;
  requestId?: string;
}

export interface OpsActionOptions {
  /** Revision the operator saw when opening the maintenance dialog. */
  expectedRevision?: number;
  /** Optional caller-supplied Idempotency-Key; generated when omitted. */
  idempotencyKey?: string;
  /** Optional explicit CSRF token; the browser transport supplies the in-memory token otherwise. */
  csrfToken?: string;
  signal?: AbortSignal;
}

// ---------------------------------------------------------------------------
// Preferences (P6-03) and API surface
// ---------------------------------------------------------------------------

export interface ThemeDocument {
  schemaVersion: number;
  id: string;
  name: string;
  description?: string;
  extends?: string;
  appearance?: "dark" | "light" | "high-contrast";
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
  locale: OpsLocale;
  layout: LayoutHints;
  custom_themes: ThemeDocument[];
}

export interface UpdatePreferencesRequest {
  schema_version: 1;
  theme_id: string;
  accent_override?: string | null;
  density: PreferencesDensity;
  locale: OpsLocale;
  layout: LayoutHints;
  custom_themes: ThemeDocument[];
  expected_revision?: number;
}

export interface PreferencesSnapshot {
  preferences: AccountPreferencesView;
  etag?: string;
}

export interface PreferencesCache {
  load: () => AccountPreferencesView | null;
  save: (preferences: AccountPreferencesView) => void;
  clear: () => void;
}

export interface OpsTransportRequest {
  method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  path: string;
  query?: Record<string, string | number | boolean | undefined | null>;
  body?: unknown;
  headers?: Record<string, string>;
  signal?: AbortSignal;
}

export interface OpsTransportResponse {
  ok: boolean;
  status: number;
  headers?: Record<string, string>;
  body: unknown;
}

export type OpsTransport = (request: OpsTransportRequest) => Promise<OpsTransportResponse>;

export interface OpsApiErrorShapeView extends OpsApiErrorShape {}

export interface OpsInitialCredentials {
  csrfToken?: string;
  bearerToken?: string;
}

export interface OpsApi {
  /** Optional credential hook implemented by the browser transport wrapper (memory only). */
  setCredentials?(credentials: OpsInitialCredentials): void;
  getSession(signal?: AbortSignal): Promise<SessionView>;
  login(input: { email: string; password: string }): Promise<SessionView>;
  logout(csrfToken?: string): Promise<void>;
  getPreferences(signal?: AbortSignal): Promise<PreferencesSnapshot>;
  putPreferences(input: UpdatePreferencesRequest, expectedRevision: number): Promise<PreferencesSnapshot>;
  getOverview(signal?: AbortSignal): Promise<OpsOverviewView>;
  getVersion(signal?: AbortSignal): Promise<OpsVersionView>;
  getWorkers(signal?: AbortSignal): Promise<OpsWorkersView>;
  getWorkerDetail(workerId: string, signal?: AbortSignal): Promise<OpsWorkerDetailView>;
  getQueue(signal?: AbortSignal): Promise<OpsQueueView>;
  getRuns(query: { category?: OpsRunCategory; project_id?: string; limit?: number; cursor?: string }, signal?: AbortSignal): Promise<OpsRunsView>;
  getLogs(query: OpsLogsQuery, signal?: AbortSignal): Promise<OpsLogsView>;
  getMetrics(query: OpsMetricsQuery, signal?: AbortSignal): Promise<OpsMetricsView>;
  getAlerts(signal?: AbortSignal): Promise<OpsAlertsView>;
  getStorage(signal?: AbortSignal): Promise<OpsStorageView>;
  listAccounts(query: OpsAdminAccountListQuery, signal?: AbortSignal): Promise<CursorPage<OpsAdminAccountView>>;
  listPats(query: OpsAdminPatListQuery, signal?: AbortSignal): Promise<CursorPage<OpsAdminPatView>>;
  listAgentTokens(query: OpsAdminAgentTokenListQuery, signal?: AbortSignal): Promise<CursorPage<OpsAdminAgentTokenView>>;
  listSessions(query: OpsAdminSessionListQuery, signal?: AbortSignal): Promise<CursorPage<OpsAdminSessionView>>;
  listAuditEvents(query: OpsAdminAuditEventListQuery, signal?: AbortSignal): Promise<CursorPage<OpsAdminAuditEventView>>;
  // P7-04 Ops parity admin actions
  createAccount(input: CreateAccountRequest): Promise<AccountView>;
  updateAccount(accountId: string, input: UpdateAccountRequest): Promise<AccountView>;
  createPasswordReset(accountId: string, input?: PasswordResetCreateRequest): Promise<PasswordResetCreatedResponse>;
  listPasswordResets(
    accountId: string,
    query?: PasswordResetListQuery,
    signal?: AbortSignal,
  ): Promise<CursorPage<PasswordResetView>>;
  revokePasswordReset(accountId: string, resetId: string): Promise<PasswordResetView>;
  listInvites(query: InviteListQuery, signal?: AbortSignal): Promise<CursorPage<InviteView>>;
  createInvite(input: InviteCreateRequest): Promise<InviteCreatedResponse>;
  revokeInvite(inviteId: string): Promise<InviteView>;
  createPat(input: CreateTokenRequest): Promise<PatCreateResponse>;
  rotatePat(tokenId: string): Promise<PatCreateResponse>;
  revokeOwnPat(tokenId: string): Promise<PatSelfRevokeResponse>;
  createAgentToken(input: CreateAgentTokenRequest): Promise<AgentTokenCreateResponse>;
  rotateAgentToken(tokenId: string): Promise<AgentTokenCreateResponse>;
  revokeAgentTokenAdmin(tokenId: string): Promise<AgentTokenRevokeResponse>;
  listUpdateJobs(query?: { limit?: number }, signal?: AbortSignal): Promise<UpdateJobListResponse>;
  getUpdateJob(jobId: string, signal?: AbortSignal): Promise<UpdateJobView>;
  abandonUpdate(jobId: string, input: AbandonUpdateRequest): Promise<UpdateJobView>;
  scheduleUpdate(
    input: ScheduleUpdateRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<ScheduleUpdateResponse>>;
  getStaleBuilds(signal?: AbortSignal): Promise<StaleBuildSnapshot>;
  refreshStaleBuilds(options?: OpsActionOptions): Promise<StaleBuildSnapshot>;
  // P7-05 deploy-wide maintenance drain actions
  getDeployDrain(signal?: AbortSignal): Promise<DeployDrainView>;
  startDeployDrain(
    input: StartDrainRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<DeployDrainView>>;
  waitDeployDrain(
    input?: DrainWaitRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<DeployDrainView>>;
  resumeDeployDrain(options?: OpsActionOptions): Promise<OpsActionCall<DeployDrainView>>;
  abortDeployDrain(options?: OpsActionOptions): Promise<OpsActionCall<DeployDrainView>>;
  // P7-03 Ops actions (cookie+CSRF session or owner/admin PAT with ops:action/ops:admin)
  getLoops(query?: OpsLoopListQuery, signal?: AbortSignal): Promise<OpsLoopListView>;
  pauseLoop(
    projectId: string,
    body: OpsLoopActionRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsLoopActionResponse>>;
  resumeLoop(
    projectId: string,
    body: OpsLoopActionRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsLoopActionResponse>>;
  drainLoop(
    projectId: string,
    body: OpsLoopActionRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsLoopActionResponse>>;
  recoverRun(
    runId: string,
    body: OpsRunActionRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsRunActionResponse>>;
  retryRun(
    runId: string,
    body: OpsRunActionRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsRunActionResponse>>;
  revokeWorker(
    workerId: string,
    body: OpsActionReasonedRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsWorkerRevokeResponse>>;
  updateWorkerCapacity(
    workerId: string,
    body: OpsWorkerCapacityRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsWorkerCapacityResponse>>;
  allowWorkerProject(
    workerId: string,
    body: OpsWorkerProjectAllowRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsWorkerProjectAllowResponse>>;
  revokePat(
    tokenId: string,
    body: OpsActionReasonedRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsPatRevokeResponse>>;
  revokeAgentToken(
    tokenId: string,
    body: OpsActionReasonedRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsAgentTokenRevokeResponse>>;
  revokeSession(
    sessionId: string,
    body: OpsActionReasonedRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsSessionRevokeResponse>>;
  revokeAccountSessions(
    accountId: string,
    body: OpsActionReasonedRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsAccountSessionsRevokeResponse>>;
  verifyBackup(
    body: OpsActionReasonedRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsBackupVerifyResponse>>;
  restoreDrillPlan(
    body: OpsActionReasonedRequest,
    options?: OpsActionOptions,
  ): Promise<OpsActionCall<OpsRestoreDrillPlanResponse>>;
}

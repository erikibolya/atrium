import { vi } from "vitest";
import { OpsApiError } from "../src/lib/api";
import type {
  AccountPreferencesView,
  OpsAdminAccountView,
  OpsAdminAgentTokenView,
  OpsAdminAuditEventView,
  OpsAdminPatView,
  OpsAdminSessionView,
  OpsAlertsView,
  OpsApi,
  OpsInitialCredentials,
  OpsLogsView,
  OpsMetricsView,
  OpsOverviewView,
  OpsQueueView,
  OpsRunsView,
  OpsStorageView,
  OpsWorkersView,
  OpsWorkerDetailView,
  PreferencesCache,
  SessionView,
} from "../src/lib/types";
import { BUILT_IN_THEMES } from "@atrium/tokens";

export const NOW = "2026-12-15T12:35:00.000Z";

export function makeAdminSession(overrides: Partial<SessionView> = {}): SessionView {
  return {
    account: {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
      email: "owner@ops.test",
      display_name: "Owner",
      global_role: "owner",
      status: "active",
      revision: 1,
    },
    principal: {
      kind: "session",
      account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
      global_role: "owner",
      scopes: [],
      project_ids: [],
      read_only: false,
    },
    csrf_token: "TEST_CSRF_TOKEN_VALUE",
    session_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02",
    server_time: NOW,
    ...overrides,
  };
}

export function makeMemberSession(): SessionView {
  return makeAdminSession({
    account: {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03",
      email: "member@ops.test",
      display_name: "Member",
      global_role: "member",
      status: "active",
      revision: 1,
    },
    principal: {
      ...makeAdminSession().principal,
      global_role: "member",
    },
    session_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04",
  });
}

export function makePatSession(options: { readOnly?: boolean; scopes?: string[] } = {}): SessionView {
  const readOnly = options.readOnly ?? true;
  const scopes = options.scopes ?? ["ops:read"];
  return makeAdminSession({
    csrf_token: undefined,
    principal: {
      kind: "pat",
      account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
      global_role: "owner",
      scopes,
      project_ids: [],
      read_only: readOnly,
      token_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e05",
    },
  });
}

export function emptyPreferences(): AccountPreferencesView {
  return {
    schema_version: 1,
    revision: 2,
    theme_id: "atrium-dark",
    density: "compact",
    locale: "en",
    layout: {},
    custom_themes: [],
  };
}

export function fixtureOverview(): OpsOverviewView {
  return {
    server_time: NOW,
    as_of: NOW,
    as_of_seq: 42,
    runtime: {
      service: "atrium-server",
      version: "0.1.0",
      build_commit: "abc1234",
      expected_worker_commit: "abc1234",
      migration_version: 16,
      started_at: "2026-12-15T11:00:00.000Z",
      uptime_ms: 5_700_000,
      config: {
        supervisor_enabled: true,
        supervisor_tick_interval_ms: 1000,
        supervisor_wake_fallback_ms: 5000,
        deploy_drain_timeout_ms: 60000,
        worker_offline_after_ms: 300000,
        cookie_secure: true,
        dev_insecure_cookies: false,
        public_url_configured: false,
        log_filter: "atrium_server=info",
        log_ring_capacity_entries: 2000,
        log_ring_max_bytes: 1048576,
        log_ring_retention_ms: 3600000,
      },
    },
    readiness: {
      status: "ready",
      checks: { database: "ok", migrations: "ok", artifact_store: "ok" },
      db_latency_ms: 4,
      migration_version: 16,
      artifact_root_writable: true,
    },
    workers: {
      registered: 2,
      online: 1,
      idle: 1,
      busy: 0,
      offline: 1,
      revoked: 0,
      degraded: 0,
      draining: 0,
      updating: 0,
      stale_build: 1,
      total_capacity_slots: 4,
      used_slots: 1,
      active_leases: 1,
    },
    queue: {
      commands: {
        queued: 3,
        claimed: 1,
        running: 1,
        completed: 10,
        failed: 1,
        cancelled: 0,
        total: 16,
      },
      tasks: {
        backlog: 1,
        ready: 2,
        running: 1,
        review: 1,
        done: 5,
        blocked: 1,
        cancelled: 0,
        total: 11,
      },
      active_leases: 1,
      expired_leases: 1,
      pending_recovery: 1,
      oldest_queued_age_ms: 900_000,
      stuck_runs: 1,
      loops: { active: 2, paused: 0, draining: 1, total: 3 },
    },
    runs: {
      active: 2,
      stuck: 1,
      awaiting_review: 1,
      recent_failed: 1,
      recent_failed_window_ms: 86_400_000,
      expired_leases: 1,
    },
    storage: {
      artifact_root_writable: true,
      total_artifacts: 12,
      active_artifacts: 10,
      soft_deleted_artifacts: 1,
      purged_artifacts: 1,
      total_metadata_bytes: 1_500_000,
      total_quota: { max_bytes: 10_000_000, max_count: 100 },
    },
    alerts: { normal: 7, warning: 1, critical: 1, total: 9, highest: "critical" },
  };
}

export function fixtureWorkers(): OpsWorkersView {
  return {
    server_time: NOW,
    as_of: NOW,
    as_of_seq: 42,
    expected_commit: "abc1234",
    summary: fixtureOverview().workers,
    workers: [
      {
        worker_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10",
        name: "wsl-worker-1",
        worker_key: "wsl-1",
        version: "0.9.0",
        build_commit: "abc1234",
        opencode_version: "0.15.2",
        platform: "linux",
        arch: "x86_64",
        status: "idle",
        wire_status: "online",
        stale_build: false,
        last_heartbeat_at: "2026-12-15T12:34:30.000Z",
        last_heartbeat_age_ms: 30_000,
        registered_at: "2026-12-15T10:00:00.000Z",
        updated_at: "2026-12-15T12:34:30.000Z",
        capacity_slots: 2,
        used_slots: 0,
        active_leases: 0,
      },
      {
        worker_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11",
        name: "offline-worker",
        version: "0.8.0",
        build_commit: "old0000",
        platform: "linux",
        arch: "x86_64",
        status: "offline",
        wire_status: "offline",
        stale_build: true,
        last_heartbeat_at: "2026-12-15T12:20:00.000Z",
        last_heartbeat_age_ms: 900_000,
        registered_at: "2026-12-15T09:00:00.000Z",
        updated_at: "2026-12-15T12:20:00.000Z",
        capacity_slots: 2,
        used_slots: 0,
        active_leases: 0,
      },
    ],
  };
}

export function fixtureWorkerDetail(): OpsWorkerDetailView {
  const worker = fixtureWorkers().workers[0]!;
  return {
    ...worker,
    server_time: NOW,
    as_of: NOW,
    as_of_seq: 42,
    expected_commit: "abc1234",
    protocol_version: 1,
    desired_state: "run",
    capabilities: {
      command_kinds: ["run_task", "merge_run"],
      sandboxes: ["bubblewrap"],
      renderers: [{ name: "playwright-web", adapter_version: "0.1.0", protocol_versions: [1] }],
      opencode: { version: "0.15.2" },
    },
    toolchains: [{ name: "node", version: "22.11.0", path_class: "project_local" }],
    capacity_labels: ["wsl", "gpu-none"],
    project_allowlist: [
      {
        project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
        name: "P702 Project",
        status: "active",
      },
    ],
    build_status: {
      worker_id: worker.worker_id,
      build_status: "fresh",
      renderer_status: "fresh",
      stale_build: false,
      stale_renderer: false,
      degraded: false,
      design_render_allowed: true,
      reasons: [],
      evaluated_at: NOW,
    },
  };
}

export function fixtureQueue(): OpsQueueView {
  const overview = fixtureOverview();
  return {
    server_time: NOW,
    as_of: NOW,
    as_of_seq: 42,
    health: overview.queue,
    projects: [
      {
        project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
        project_name: "P702 Project",
        project_status: "active",
        loop_state: "active",
        loop_revision: 3,
        ready_tasks: 2,
        running_tasks: 1,
        blocked_tasks: 1,
        needs_attention_tasks: 1,
        queued_commands: 3,
        active_commands: 1,
        active_runs: 2,
      },
    ],
  };
}

export function fixtureRuns(): OpsRunsView {
  const run = (suffix: string, overrides: Record<string, unknown> = {}) => ({
    run_id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${suffix}`,
    task_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30",
    task_title: "Stuck task atr_pat_TEST_task_secret",
    project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
    project_name: "P702 Project",
    status: "running",
    attempt_number: 1,
    worker_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10",
    worker_name: "wsl-worker-1",
    worker_last_heartbeat_at: "2026-12-15T12:34:30.000Z",
    worker_heartbeat_age_ms: 30_000,
    lease_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e40",
    lease_claimed_at: "2026-12-15T12:25:00.000Z",
    lease_expires_at: "2026-12-15T12:40:00.000Z",
    lease_age_ms: 600_000,
    lease_expired: false,
    stuck: false,
    awaiting_review: false,
    created_at: "2026-12-15T12:25:00.000Z",
    last_event_type: "run.progress",
    last_event_summary: "verify",
    ...overrides,
  });
  return {
    server_time: NOW,
    as_of: NOW,
    as_of_seq: 42,
    summary: {
      active: 2,
      stuck: 1,
      awaiting_review: 1,
      recent_failed: 1,
      recent_failed_window_ms: 86_400_000,
      expired_leases: 1,
    },
    stuck_criteria:
      "A run in starting/running status with no active unexpired command lease.",
    items: [
      run("9e50"),
      run("9e51", {
        status: "failed",
        failure_class: "infrastructure",
        failure_reason: "timeout",
        stuck: true,
        lease_id: undefined,
        lease_expired: true,
        last_event_summary: "timeout atr_pat_TEST_event_secret",
      }),
    ],
    next_cursor: "cursor-runs-2",
    has_more: true,
  };
}

export function fixtureLogs(): OpsLogsView {
  return {
    server_time: NOW,
    as_of: NOW,
    items: [
      {
        seq: 2,
        timestamp: "2026-12-15T12:34:59.000Z",
        level: "error",
        target: "atrium_server::http",
        message: "request failed [REDACTED] <script>alert('xss')</script>",
        request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e60",
        actor_id: "actor-1",
        action: "http.request",
        status: "500",
        latency_ms: 12,
        fields: {
          authorization: "[REDACTED]",
          detail: "password=[REDACTED]",
        },
      },
      {
        seq: 1,
        timestamp: "2026-12-15T12:34:50.000Z",
        level: "info",
        target: "atrium_server::auth",
        message: "login succeeded",
        request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e61",
      },
    ],
    next_cursor: "cursor-logs-2",
    has_more: true,
    retention: {
      capacity_entries: 2000,
      max_bytes: 1048576,
      retention_ms: 3600000,
      stored_entries: 2,
      stored_bytes: 512,
      dropped_entries: 1,
      persistent: false,
      single_process: true,
    },
  };
}

export function fixtureMetrics(): OpsMetricsView {
  return {
    server_time: NOW,
    as_of: NOW,
    as_of_seq: 42,
    window: {
      from: "2026-12-14T12:00:00.000Z",
      to: "2026-12-15T12:00:00.000Z",
      bucket: "hour",
    },
    runs: {
      total_runs: 25,
      tasks_with_runs: 8,
      by_status: {
        starting: 0,
        running: 1,
        waiting_for_approval: 1,
        succeeded: 18,
        failed: 4,
        cancelled: 1,
        total: 25,
      },
      active_runs: 2,
      retry_runs: 3,
      max_attempt_number: 3,
      verify: { passed: 12, failed: 2, not_run: 11, total: 25 },
      durations: {
        started_runs: 24,
        finished_runs: 23,
        timed_runs: 20,
        total_ms: 2_000_000,
        average_ms: 100_000,
        max_ms: 450_000,
      },
      completed_runs: 23,
      merged_runs: 10,
    },
    throughput: [
      {
        bucket_start: "2026-12-15T10:00:00.000Z",
        bucket_end: "2026-12-15T11:00:00.000Z",
        runs_started: 4,
        runs_finished: 3,
        runs_succeeded: 2,
        runs_failed: 1,
        runs_cancelled: 0,
      },
      {
        bucket_start: "2026-12-15T11:00:00.000Z",
        bucket_end: "2026-12-15T12:00:00.000Z",
        runs_started: 6,
        runs_finished: 5,
        runs_succeeded: 4,
        runs_failed: 1,
        runs_cancelled: 0,
      },
    ],
    tasks: fixtureOverview().queue.tasks,
    failures: {
      classified_failures: 7,
      infrastructure: 4,
      task_attributable: 2,
      review_rejection: 1,
      configuration: 0,
      non_infrastructure: 3,
      by_reason: [
        { reason: "timeout", count: 3 },
        { reason: "verify_failed", count: 2 },
      ],
    },
    reviews: {
      total_decisions: 5,
      approve: 3,
      reject: 1,
      request_changes: 1,
      reviewer_agent: 4,
      human: 1,
      system: 0,
      with_feedback_signature: 2,
      distinct_feedback_signatures: 2,
    },
    cost: {
      entries: 12,
      cost_micros: 1_234_567,
      tokens_in: 10_000,
      tokens_out: 4_000,
      total_tokens: 14_000,
      known_cost_entries: 11,
      unknown_cost_entries: 1,
      known_token_entries: 12,
      unknown_token_entries: 0,
      by_bucket: [
        {
          bucket_start: "2026-12-15T10:00:00.000Z",
          bucket_end: "2026-12-15T11:00:00.000Z",
          entries: 5,
          cost_micros: 500_000,
          tokens_in: 4_000,
          tokens_out: 2_000,
          total_tokens: 6_000,
          known_cost_entries: 5,
          unknown_cost_entries: 0,
          known_token_entries: 5,
          unknown_token_entries: 0,
        },
        {
          bucket_start: "2026-12-15T11:00:00.000Z",
          bucket_end: "2026-12-15T12:00:00.000Z",
          entries: 7,
          cost_micros: 734_567,
          tokens_in: 6_000,
          tokens_out: 2_000,
          total_tokens: 8_000,
          known_cost_entries: 6,
          unknown_cost_entries: 1,
          known_token_entries: 7,
          unknown_token_entries: 0,
        },
      ],
    },
    workers: fixtureOverview().workers,
    queue: fixtureOverview().queue,
    projects: fixtureQueue().projects,
  };
}

export function fixtureAlerts(): OpsAlertsView {
  const alerts = [
    {
      kind: "workers_offline",
      state: "warning" as const,
      measured_value: 1,
      unit: "count" as const,
      warning_threshold: 1,
      critical_threshold: 3,
      description: "Offline non-revoked workers.",
    },
    {
      kind: "artifact_quota_usage",
      state: "critical" as const,
      measured_value: 10_000,
      unit: "basis_points" as const,
      warning_threshold: 8_000,
      critical_threshold: 9_500,
      description: "Highest project artifact quota usage.",
    },
    {
      kind: "queue_oldest_age",
      state: "normal" as const,
      measured_value: 60_000,
      unit: "milliseconds" as const,
      warning_threshold: 300_000,
      critical_threshold: 1_800_000,
      description: "Oldest queued command age.",
    },
  ];
  return {
    server_time: NOW,
    as_of: NOW,
    items: alerts.map((alert) => ({
      ...alert,
      since: NOW,
      last_changed: NOW,
      evaluated_at: NOW,
    })),
    summary: { normal: 1, warning: 1, critical: 1, total: 3, highest: "critical" },
  };
}

export function fixtureStorage(): OpsStorageView {
  return {
    server_time: NOW,
    as_of: NOW,
    as_of_seq: 42,
    summary: {
      artifact_root_writable: true,
      total_artifacts: 12,
      active_artifacts: 10,
      soft_deleted_artifacts: 1,
      purged_artifacts: 1,
      total_metadata_bytes: 1_500_000,
      total_quota: { max_bytes: 10_000_000, max_count: 100 },
    },
    retention: {
      soft_delete_grace_seconds: 604_800,
      tombstone_retention_seconds: 2_592_000,
      default_retention_seconds: 7_776_000,
      orphan_temp_max_age_seconds: 86_400,
    },
    last_cleanup_at: "2026-12-15T11:30:00.000Z",
    projects: [
      {
        project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
        project_name: "P702 Project",
        artifact_count: 10,
        total_bytes: 1_500_000,
        quota: { max_bytes: 1_500_000, max_count: 50 },
        bytes_usage_bps: 10_000,
        count_usage_bps: 2_000,
        over_quota: false,
      },
    ],
    backup_verification: {
      verified_at: NOW,
      healthy: true,
      total_artifacts: 12,
      active_artifacts: 10,
      soft_deleted_artifacts: 1,
      purged_artifacts: 1,
      total_metadata_bytes: 1_500_000,
      referenced_blobs: 11,
      verified_blobs: 11,
      missing_blobs: 0,
      hash_mismatches: 0,
      size_mismatches: 0,
      unsafe_blobs: 0,
      stored_blobs: 11,
      stored_bytes: 1_500_000,
      orphan_blobs: 0,
      orphan_bytes: 0,
      temp_files: 0,
    },
  };
}

export function fixtureAccounts(): OpsAdminAccountView[] {
  const rows = [
    {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
      email: "owner@ops.test",
      display_name: "Owner",
      global_role: "owner",
      status: "active",
      created_at: "2026-12-15T10:00:00.000Z",
      updated_at: "2026-12-15T10:00:00.000Z",
      // Unknown secret-shaped fields must never be rendered by the UI.
      password_hash: "$argon2id$TEST_PASSWORD_HASH_SECRET",
    },
  ];
  return rows as unknown as OpsAdminAccountView[];
}

export function fixturePats(): OpsAdminPatView[] {
  const rows = [
    {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e70",
      account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
      account_email: "owner@ops.test",
      account_display_name: "Owner",
      account_global_role: "owner",
      name: "ops read token",
      token_prefix: "atr_pat_TESTprfx",
      scopes: ["ops:read"],
      read_only: true,
      state: "active",
      project_ids: ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20"],
      projects: [
        {
          project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
          name: "P702 Project",
          status: "active",
        },
      ],
      expires_at: "2027-01-01T00:00:00.000Z",
      created_at: "2026-12-15T10:00:00.000Z",
      updated_at: "2026-12-15T10:00:00.000Z",
      token_hash: "TEST_TOKEN_HASH_SECRET_PAT",
      plaintext: "atr_pat_TEST_PLAINTEXT_SECRET",
    },
  ];
  return rows as unknown as OpsAdminPatView[];
}

export function fixtureAgentTokens(): OpsAdminAgentTokenView[] {
  const rows = [
    {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e71",
      name: "worker token",
      token_prefix: "atr_agt_TESTprfx",
      scopes: ["worker:claim", "worker:result"],
      state: "active",
      worker_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10",
      project_ids: ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20"],
      projects: [
        {
          project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
          name: "P702 Project",
          status: "active",
        },
      ],
      created_by: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
      created_by_email: "owner@ops.test",
      created_by_display_name: "Owner",
      created_at: "2026-12-15T10:00:00.000Z",
      updated_at: "2026-12-15T10:00:00.000Z",
      token_hash: "TEST_TOKEN_HASH_SECRET_AGENT",
      plaintext: "atr_agt_TEST_PLAINTEXT_SECRET",
    },
  ];
  return rows as unknown as OpsAdminAgentTokenView[];
}

export function fixtureSessions(): OpsAdminSessionView[] {
  const rows = [
    {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e80",
      account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
      account_email: "owner@ops.test",
      account_display_name: "Owner",
      account_global_role: "owner",
      account_status: "active",
      state: "active",
      current: true,
      ip_address: "127.0.0.1",
      user_agent: "AtriumOpsTest/1.0 [REDACTED]",
      created_at: "2026-12-15T10:00:00.000Z",
      last_seen_at: NOW,
      expires_at: "2026-12-22T10:00:00.000Z",
      token_hash: "TEST_SESSION_TOKEN_HASH_SECRET",
      csrf_token_hash: "TEST_CSRF_TOKEN_HASH_SECRET",
    },
  ];
  return rows as unknown as OpsAdminSessionView[];
}

export function fixtureAuditEvents(): OpsAdminAuditEventView[] {
  const rows = [
    {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e90",
      seq: 9,
      actor_type: "user",
      actor_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
      account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
      action: "token.revoked",
      target: { kind: "token", id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e70" },
      outcome: "success",
      metadata: { token_prefix: "atr_pat_TESTprfx", detail: "[REDACTED]" },
      request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e91",
      created_at: NOW,
      token_hash: "TEST_AUDIT_SECRET",
    },
  ];
  return rows as unknown as OpsAdminAuditEventView[];
}

export interface FakeApiCall {
  method: string;
  args: unknown[];
}

export interface FakeOpsApi extends OpsApi {
  calls: FakeApiCall[];
  credentials: OpsInitialCredentials[];
}

export function createPreferencesCache(
  initial: AccountPreferencesView | null = null,
): PreferencesCache & { stored: AccountPreferencesView | null } {
  const cache = {
    stored: initial,
    load: () => cache.stored,
    save: (preferences: AccountPreferencesView) => {
      cache.stored = preferences;
    },
    clear: () => {
      cache.stored = null;
    },
  };
  return cache;
}

export function createFakeApi(overrides: Partial<OpsApi> = {}): FakeOpsApi {
  const calls: FakeApiCall[] = [];
  const credentials: OpsInitialCredentials[] = [];
  const defaults: Record<string, (...args: never[]) => unknown> = {
    getSession: async () => makeAdminSession(),
    login: async () => makeAdminSession(),
    logout: async () => undefined,
    getPreferences: async () => ({ preferences: emptyPreferences() }),
    putPreferences: async (_input: unknown, _expectedRevision: number) => ({
      preferences: { ...emptyPreferences(), revision: 3 },
    }),
    getOverview: async () => fixtureOverview(),
    getVersion: async () => ({
      server_time: NOW,
      as_of: NOW,
      as_of_seq: 42,
      runtime: fixtureOverview().runtime,
    }),
    getWorkers: async () => fixtureWorkers(),
    getWorkerDetail: async () => fixtureWorkerDetail(),
    getQueue: async () => fixtureQueue(),
    getRuns: async () => fixtureRuns(),
    getLogs: async () => fixtureLogs(),
    getMetrics: async () => fixtureMetrics(),
    getAlerts: async () => fixtureAlerts(),
    getStorage: async () => fixtureStorage(),
    listAccounts: async () => ({ items: fixtureAccounts(), has_more: false }),
    listPats: async () => ({ items: fixturePats(), has_more: false }),
    listAgentTokens: async () => ({ items: fixtureAgentTokens(), has_more: false }),
    listSessions: async () => ({ items: fixtureSessions(), has_more: false }),
    listAuditEvents: async () => ({ items: fixtureAuditEvents(), has_more: false }),
  };
  const methods = [
    "getSession",
    "login",
    "logout",
    "getPreferences",
    "putPreferences",
    "getOverview",
    "getVersion",
    "getWorkers",
    "getWorkerDetail",
    "getQueue",
    "getRuns",
    "getLogs",
    "getMetrics",
    "getAlerts",
    "getStorage",
    "listAccounts",
    "listPats",
    "listAgentTokens",
    "listSessions",
    "listAuditEvents",
  ] as const;
  const api = {
    calls,
    credentials,
    setCredentials(next: OpsInitialCredentials) {
      credentials.push(next);
    },
  } as unknown as FakeOpsApi;
  for (const method of methods) {
    const implementation = overrides[method] ?? defaults[method];
    (api as unknown as Record<string, unknown>)[method] = (...args: unknown[]) => {
      calls.push({ method, args });
      return (implementation as (...inner: unknown[]) => unknown)(...args);
    };
  }
  return api;
}

export function revokedError(): OpsApiError {
  return new OpsApiError(401, { code: "session_expired", message: "Session expired." });
}

export function forbiddenError(): OpsApiError {
  return new OpsApiError(403, { code: "forbidden", message: "Forbidden." });
}

export function networkError(): OpsApiError {
  return new OpsApiError(0, { code: "network_error", message: "Network failed.", retryable: true });
}

export const themeBrandValue = (): string =>
  BUILT_IN_THEMES.find((theme) => theme.id === "atrium-light")?.tokens.brand.brand ?? "";

export function customThemeDocument() {
  return {
    schemaVersion: 1,
    id: "ops-custom",
    name: "Ops Custom",
    extends: "atrium-dark",
    tokens: {
      brand: {
        brand: themeBrandValue(),
      },
    },
  };
}

export { vi };

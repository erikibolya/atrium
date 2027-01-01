import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import type {
  EnvironmentCandidateView,
  EnvironmentDeploymentEventView,
  EnvironmentDeploymentView,
  EnvironmentView,
  ProductionTargetView,
  TaskDeploymentSummaryView,
} from "../src/modules/hub/environments";
import {
  HubApiError,
  type AccountPreferencesView,
  type AgentRosterView,
  type ArtifactMetadataView,
  type ArtifactView,
  type ArtifactPreviewDescriptorView,
  type AuditReportView,
  type AuditRequestView,
  type AutonomyDecisionView,
  type AutonomyFeatureView,
  type AutonomyProposalView,
  type AutonomyReportView,
  type AutonomyScheduleView,
  type AutonomySessionView,
  type BoardQueryParams,
  type BoardSnapshotView,
  type BoostView,
  type BudgetLimitsView,
  type TemporaryAgentBoostPreviewView,
  type TemporaryAgentBoostStartInput,
  type TemporaryAgentBoostView,
  type BudgetStatusView,
  type CommentView,
  type HubApi,
  type KnowledgeDocumentView,
  type KnowledgeHistoryView,
  type KnowledgeStatus,
  type KnowledgeVersionCompareView,
  type MembershipView,
  type ModelAvailabilityPauseView,
  type NeedsAttentionResult,
  type PreferencesSnapshot,
  type ProjectMetricsView,
  type ProjectScheduleView,
  type ProjectView,
  type RemediationChatView,
  type ReadyWaitView,
  type RoleDraftAssistantView,
  type RoleView,
  type RunDetailView,
  type RunEventView,
  type RunView,
  type SessionView,
  type TaskFeedbackView,
  type TaskView,
  type TeamView,
  type ThemeDocument,
  type UpdatePreferencesRequest,
} from "../src/modules/hub/types";

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, "..", "..", "..");

export function loadBoardFixture(): BoardSnapshotView {
  const file = path.join(
    repoRoot,
    "crates",
    "atrium-contracts",
    "tests",
    "fixtures",
    "board_snapshot.json",
  );
  return JSON.parse(readFileSync(file, "utf8")) as BoardSnapshotView;
}

export const DEFAULT_TEAM_COLOR = ["#", "38bdf8"].join("");
export const PROJECT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
export const TASK_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e44";
export const SECOND_TASK_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e45";
export const GOAL_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e40";
export const RUN_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e70";
export const TEAM_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f01";
export const ROLE_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f02";
export const AGENT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f03";
export const BOOST_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f04";
export const SCHEDULE_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f05";
export const SESSION_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f06";
export const PROPOSAL_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f07";
export const AUTONOMY_REPORT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f08";
export const DECISION_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f09";
export const AUDIT_REPORT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f10";
export const OTHER_ACCOUNT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f11";

export function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export function makeProject(overrides: Partial<ProjectView> = {}): ProjectView {
  return {
    id: PROJECT_ID,
    name: "Checkout Revamp",
    slug: "checkout-revamp",
    description: "Storefront checkout work.",
    status: "active",
    default_branch: "dev",
    review_policy: "human_approval",
    settings: {},
    created_by: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
    revision: 3,
    created_at: "2026-12-15T10:00:00.000Z",
    updated_at: "2026-12-15T11:00:00.000Z",
    ...overrides,
  };
}

export function makeSession(overrides: Partial<SessionView> = {}): SessionView {
  const base: SessionView = {
    account: {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
      email: "erik@example.test",
      display_name: "Erik Tester",
      global_role: "member",
      status: "active",
      revision: 1,
    },
    principal: {
      kind: "session",
      account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
      global_role: "member",
      scopes: [],
      project_ids: [],
      read_only: false,
    },
    available_projects: [
      {
        id: PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "active",
        role: "member",
      },
    ],
    csrf_token: "csrf-test-token",
    server_time: "2026-12-15T12:35:56.789Z",
  };
  return {
    ...base,
    ...overrides,
    account: { ...base.account, ...(overrides.account ?? {}) },
    principal: { ...base.principal, ...(overrides.principal ?? {}) },
    available_projects: overrides.available_projects ?? base.available_projects,
  };
}

export function makeTask(overrides: Partial<TaskView> = {}): TaskView {
  return {
    id: TASK_ID,
    project_id: PROJECT_ID,
    depends_on_task_ids: [],
    team_id: TEAM_ID,
    title: "Add receipt PDF export",
    description: "Export a receipt as PDF with <script>alert(1)</script> markup kept as text.",
    kind: "implementation",
    status: "backlog",
    priority: 0,
    role_key: "programmer",
    acceptance_criteria: "Receipt PDF contains totals and tax lines.",
    retry_guidance: "Check the pagination test before retrying.",
    attempts_used: 1,
    max_attempts: 3,
    infrastructure_attempts: 0,
    same_signature_streak: 0,
    branch_name: "feat/receipt-pdf",
    revision: 4,
    created_at: "2026-12-15T11:00:00.000Z",
    updated_at: "2026-12-15T11:05:00.000Z",
    ...overrides,
  };
}

export function makeFeedback(overrides: Partial<TaskFeedbackView> = {}): TaskFeedbackView {
  return {
    task_id: TASK_ID,
    project_id: PROJECT_ID,
    task_status: "backlog",
    task_revision: 4,
    retry_guidance: "Check the pagination test before retrying.",
    last_feedback_signature: "sig-abc",
    same_signature_streak: 1,
    attempts_used: 1,
    max_attempts: 3,
    infrastructure_attempts: 0,
    max_infrastructure_attempts: 5,
    decisions: {
      items: [
        {
          id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e81",
          run_id: RUN_ID,
          task_id: TASK_ID,
          source: "reviewer_agent",
          verdict: "request_changes",
          feedback: "Add a test for the footer overlap.",
          feedback_signature: "sig-abc",
          findings: [
            {
              file: "src/receipt.ts",
              line: 14,
              severity: "major",
              message: "Missing pagination check",
            },
          ],
          policy_snapshot: {},
          created_at: "2026-12-15T11:30:00.000Z",
        },
      ],
      has_more: false,
    },
    ...overrides,
  };
}

export function makeRun(overrides: Partial<RunView> = {}): RunView {
  return {
    id: RUN_ID,
    task_id: TASK_ID,
    project_id: PROJECT_ID,
    attempt_number: 2,
    worker_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e90",
    status: "waiting_for_approval",
    branch_name: "feat/receipt-pdf",
    base_branch: "dev",
    verify_command: "npm test -- receipt",
    verify_exit_code: 0,
    verify_output: "12 passing (0 failing)",
    usage: { input_tokens: 1200, output_tokens: 450, total_tokens: 1650, cost_micros: 125000 },
    agent_model: "openai/gpt-5",
    agent_model_source: "agent",
    reviewer_model: "openai/gpt-6.3-astra#high",
    reviewer_model_source: "global_default",
    started_at: "2026-12-15T12:00:00.000Z",
    finished_at: "2026-12-15T12:02:30.000Z",
    created_at: "2026-12-15T11:59:00.000Z",
    updated_at: "2026-12-15T12:02:30.000Z",
    revision: 3,
    ...overrides,
  };
}

export function makeModelAvailabilityPause(
  overrides: Partial<ModelAvailabilityPauseView> = {},
): ModelAvailabilityPauseView {
  return {
    id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fa1",
    project_id: PROJECT_ID,
    task_id: TASK_ID,
    task_title: "Add receipt PDF export",
    worker_name: "WSL Worker 1",
    role_key: "programmer",
    role_name: "Programmer",
    required_model: "deepseek/deepseek-flash",
    reviewer_model: "openai/gpt-6.3-astra#high",
    reason: "agent_model_not_offered",
    status: "active",
    created_at: "2026-12-15T12:40:00.000Z",
    updated_at: "2026-12-15T12:40:00.000Z",
    ...overrides,
  };
}

export function makeRunDetail(overrides: Partial<RunDetailView> = {}): RunDetailView {
  const run = overrides.run ?? makeRun();
  const base: RunDetailView = {
    run,
    evidence: {
      run_id: run.id,
      task_id: TASK_ID,
      project_id: PROJECT_ID,
      branch_name: "feat/receipt-pdf",
      base_branch: "dev",
      head_commit: "abcdef1234567890",
      changed_files: ["src/receipt.ts", "tests/receipt.test.ts"],
      diff_stat: "2 files changed, 48 insertions(+), 3 deletions(-)",
      summary: "Implemented deterministic receipt export.",
      reviewer_summary: "Reviewer approved deterministic export.",
      prompt: {
        agent_prompt_sha256: `sha256:${"a".repeat(64)}`,
        agent_prompt_excerpt: "Agent prompt excerpt with [K1] project guidance.",
        agent_citations: [
          {
            marker: "[K1]",
            document_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e80",
            scope: "project",
            title: "Project guideline",
          },
        ],
        reviewer_prompt_sha256: `sha256:${"b".repeat(64)}`,
        reviewer_prompt_excerpt: "Reviewer prompt excerpt with [K1].",
        reviewer_citations: [
          {
            marker: "[K1]",
            document_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e80",
            scope: "project",
            title: "Project guideline",
          },
        ],
      },
      verify: {
        command: "npm test -- receipt",
        exit_code: 0,
        output: "12 passing (0 failing)",
        passed: true,
        timed_out: false,
        duration_ms: 4200,
      },
      review: {
        awaiting_human: true,
        reviewer_verdict: "approve",
        reviewer_findings: [],
        reviewer_feedback: "Agent review looks good; human decision required.",
        feedback_signature: "sig-abc",
      },
      agent_model: "anthropic/claude-implementation",
      reviewer_model: "anthropic/claude-reviewer",
      usage: { input_tokens: 1200, output_tokens: 450, total_tokens: 1650, cost_micros: 125000 },
      artifacts: [
        {
          id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e95",
          project_id: PROJECT_ID,
          task_id: TASK_ID,
          run_id: run.id,
          filename: "receipt.pdf",
          mime: "application/pdf",
          size_bytes: 2048,
          sha256: `sha256:${"a".repeat(64)}`,
          kind: "report",
          created_at: "2026-12-15T12:02:30.000Z",
        },
      ],
    },
  };
  return { ...base, ...(overrides.evidence ? { evidence: { ...base.evidence, ...overrides.evidence } } : {}) };
}

export function makeRunEvents(): RunEventView[] {
  return [
    {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ea1",
      seq: 1,
      project_id: PROJECT_ID,
      task_id: TASK_ID,
      run_id: RUN_ID,
      type: "run.started",
      version: 1,
      occurred_at: "2026-12-15T12:00:00.000Z",
      actor: { kind: "worker", id: "wsl-worker-1" },
      payload: { attempt: 2 },
    },
    {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ea2",
      seq: 2,
      project_id: PROJECT_ID,
      task_id: TASK_ID,
      run_id: RUN_ID,
      type: "run.log",
      version: 1,
      occurred_at: "2026-12-15T12:01:00.000Z",
      actor: { kind: "worker", id: "wsl-worker-1" },
      payload: { line: "tests passed" },
    },
  ];
}

export function makeKnowledgeDoc(
  overrides: Partial<KnowledgeDocumentView> = {},
): KnowledgeDocumentView {
  return {
    id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eb1",
    project_id: PROJECT_ID,
    scope: "project",
    status: "active",
    origin: "proposal",
    title: "Always run receipt tests",
    summary: "Keep receipt tests green.",
    body: "Run the receipt test suite before merging.",
    citations: [{ kind: "task", reference: TASK_ID, label: "Receipt task" }],
    tags: [],
    pinned: false,
    content_bytes: 82,
    version: 2,
    revision: 2,
    created_at: "2026-12-14T10:00:00.000Z",
    updated_at: "2026-12-14T11:00:00.000Z",
    ...overrides,
  };
}

export function makeTeam(overrides: Partial<TeamView> = {}): TeamView {
  return {
    id: TEAM_ID,
    project_id: PROJECT_ID,
    name: "Development",
    slug: "development",
    color: DEFAULT_TEAM_COLOR,
    icon: "code",
    description: "Core development team",
    preset: "development",
    is_default: true,
    revision: 1,
    created_at: "2026-12-14T09:00:00.000Z",
    updated_at: "2026-12-14T09:00:00.000Z",
    ...overrides,
    counts: { agents: 1, active_agents: 1, tasks: 0, roles: 1, boosts: 0, ...(overrides.counts ?? {}) },
  };
}

export function makeRole(overrides: Partial<RoleView> = {}): RoleView {
  return {
    id: ROLE_ID,
    project_id: PROJECT_ID,
    key: "programmer",
    name: "Programmer",
    description: "Builds features",
    is_system: true,
    status: "active",
    team_id: TEAM_ID,
    team_name: "Development",
    agent_name: "programmer-agent",
    model: "openai/gpt-5",
    prompt: "Implement tasks carefully.",
    permissions: { edit: "allow", shell: "ask", subagent: "deny" },
    agent_count: 1,
    revision: 1,
    created_at: "2026-12-14T09:00:00.000Z",
    updated_at: "2026-12-14T09:00:00.000Z",
    ...overrides,
  };
}

export function makeAgent(overrides: Partial<AgentRosterView> = {}): AgentRosterView {
  return {
    id: AGENT_ID,
    project_id: PROJECT_ID,
    role_id: ROLE_ID,
    role_key: "programmer",
    team_id: TEAM_ID,
    team_name: "Development",
    name: "Builder",
    status: "active",
    desk_index: 0,
    model: "openai/gpt-5",
    avatar: "builder",
    config: {},
    revision: 1,
    created_at: "2026-12-14T09:00:00.000Z",
    updated_at: "2026-12-14T09:00:00.000Z",
    ...overrides,
  };
}

export function makeBudgets(overrides: Partial<BudgetLimitsView> = {}): BudgetLimitsView {
  return {
    project_id: PROJECT_ID,
    project: { limit_micros: 5_000_000, limit_tokens: 100_000 },
    daily: { limit_micros: 1_000_000, limit_tokens: 20_000 },
    tasks: [],
    revision: 1,
    updated_at: "2026-12-14T09:00:00.000Z",
    ...overrides,
  };
}

export function makeBudgetStatus(
  overrides: Partial<BudgetStatusView> = {},
): BudgetStatusView {
  return {
    project_id: PROJECT_ID,
    decision: "allow",
    reasons: [],
    project_spent_micros: 0,
    project_spent_tokens: 0,
    project_limit_micros: 5_000_000,
    project_limit_tokens: 100_000,
    project_remaining_micros: 5_000_000,
    project_remaining_tokens: 100_000,
    daily_spent_micros: 0,
    daily_spent_tokens: 0,
    daily_limit_micros: 1_000_000,
    daily_limit_tokens: 20_000,
    daily_remaining_micros: 1_000_000,
    daily_remaining_tokens: 20_000,
    task_spent_micros: 0,
    task_spent_tokens: 0,
    reserved_micros: 0,
    reserved_tokens: 0,
    unknown_cost_entries: 0,
    unknown_token_entries: 0,
    waits: [],
    bucket_date: "2026-12-14",
    next_utc_day_rollover: "2026-12-15T00:00:00.000Z",
    evaluated_at: "2026-12-14T09:00:00.000Z",
    ...overrides,
  };
}

export function makeBoost(overrides: Partial<BoostView> = {}): BoostView {
  return {
    id: BOOST_ID,
    project_id: PROJECT_ID,
    team_id: TEAM_ID,
    kind: "capacity_slots",
    slots: 2,
    reason: "Release crunch",
    starts_at: "2026-12-15T09:00:00.000Z",
    expires_at: "2026-12-15T12:00:00.000Z",
    status: "active",
    effective_slots: 2,
    created_by: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
    created_at: "2026-12-15T08:00:00.000Z",
    updated_at: "2026-12-15T08:00:00.000Z",
    ...overrides,
  };
}

export function makeSchedule(overrides: Partial<ProjectScheduleView> = {}): ProjectScheduleView {
  return {
    project_id: PROJECT_ID,
    enabled: false,
    timezone: "UTC",
    windows: [],
    finish_in_progress: true,
    is_open_now: true,
    revision: 0,
    updated_at: "2026-12-14T09:00:00.000Z",
    ...overrides,
  };
}

export function makeReadyWait(overrides: Partial<ReadyWaitView> = {}): ReadyWaitView {
  const longWaitingCount = overrides.long_waiting_count ?? 0;
  return {
    project_id: PROJECT_ID,
    evaluated_at: "2026-12-15T12:35:56.789Z",
    threshold_ms: 300_000,
    state: "healthy",
    alert: false,
    total_ready_count: 0,
    long_waiting_count: longWaitingCount,
    primary_task_count: longWaitingCount,
    primary_oldest_ready_at: overrides.oldest_ready_at,
    primary_oldest_wait_ms: overrides.oldest_wait_ms,
    task_ids: [],
    summary: "Ready queue is healthy.",
    explanation: "No Ready task has waited longer than the 5 min threshold.",
    recommendation: "No action needed.",
    cause_counts: {},
    incidents: [],
    ...overrides,
  };
}

export function makeAutonomySchedule(
  overrides: Partial<AutonomyScheduleView> = {},
): AutonomyScheduleView {
  return {
    id: SCHEDULE_ID,
    project_id: PROJECT_ID,
    name: "Morning review",
    state: "draft",
    cadence: "once",
    timezone: "UTC",
    starts_at: "2026-12-16T10:00:00.000Z",
    days_of_week: [],
    duration_minutes: 30,
    budget_cap_micros: 1_000_000,
    max_proposals: 2,
    occurrence_count: 0,
    consecutive_skipped: 0,
    revision: 1,
    updated_by: "human",
    created_at: "2026-12-15T09:00:00.000Z",
    updated_at: "2026-12-15T09:00:00.000Z",
    ...overrides,
  };
}

export function makeAutonomySession(
  overrides: Partial<AutonomySessionView> = {},
): AutonomySessionView {
  return {
    id: SESSION_ID,
    schedule_id: SCHEDULE_ID,
    project_id: PROJECT_ID,
    occurrence_at: "2026-12-16T10:00:00.000Z",
    occurrence_at_local: "2026-12-16T10:00:00+00:00",
    timezone: "UTC",
    dst_adjustment: "none",
    state: "running",
    started_at: "2026-12-16T10:00:00.000Z",
    ends_at: "2026-12-16T10:30:00.000Z",
    budget_cap_micros: 1_000_000,
    spend_micros: 250_000,
    proposal_spend_micros: 50_000,
    loop_started_by_session: true,
    report_version: 1,
    created_at: "2026-12-16T10:00:00.000Z",
    updated_at: "2026-12-16T10:00:00.000Z",
    ...overrides,
  };
}

export function makeAutonomyFeature(
  overrides: Partial<AutonomyFeatureView> = {},
): AutonomyFeatureView {
  return {
    task_id: TASK_ID,
    session_id: SESSION_ID,
    title: "Add retry metrics",
    description: "Track retries by role.",
    acceptance_criteria: "Metrics include retry counts.",
    status: "review",
    run_id: RUN_ID,
    run_status: "waiting_for_approval",
    attempt_number: 1,
    branch_name: "atrium/task-autonomy",
    commit_sha: "abc123",
    verify_command: "cargo test",
    verify_exit_code: 0,
    reviewer_verdict: "approve",
    reviewer_feedback: "Verified.",
    reviewer_findings: [],
    can_decide: true,
    can_request_changes: true,
    ...overrides,
  };
}

export function makeAutonomyReport(
  overrides: Partial<AutonomyReportView> = {},
): AutonomyReportView {
  return {
    id: AUTONOMY_REPORT_ID,
    session_id: SESSION_ID,
    project_id: PROJECT_ID,
    version: 1,
    schema_version: "autonomy-report/v1",
    trigger: "window_end",
    report: {
      schema: "autonomy-report/v1",
      summary: { tasks_in_window: 2, proposals_count: 1 },
    },
    content_hash: `sha256:${"b".repeat(64)}`,
    generated_at: "2026-12-16T10:30:00.000Z",
    ...overrides,
  };
}

export function makeAutonomyProposal(
  overrides: Partial<AutonomyProposalView> = {},
): AutonomyProposalView {
  return {
    id: PROPOSAL_ID,
    session_id: SESSION_ID,
    project_id: PROJECT_ID,
    title: "Add retry metrics",
    description: "Track retries by role.",
    acceptance_criteria: "Metrics include retry counts.",
    rationale: "Retries are increasing.",
    role_key: "programmer",
    priority: 3,
    estimated_budget_micros: 200_000,
    state: "proposed",
    ordinal: 0,
    created_at: "2026-12-16T10:30:00.000Z",
    updated_at: "2026-12-16T10:30:00.000Z",
    ...overrides,
  };
}

export function makeAutonomyDecision(
  overrides: Partial<AutonomyDecisionView> = {},
): AutonomyDecisionView {
  return {
    id: DECISION_ID,
    project_id: PROJECT_ID,
    schedule_id: SCHEDULE_ID,
    session_id: SESSION_ID,
    kind: "session.started",
    actor: "system",
    payload: {},
    created_at: "2026-12-16T10:00:00.000Z",
    ...overrides,
  };
}

export function makeAuditReport(overrides: Partial<AuditReportView> = {}): AuditReportView {
  return {
    id: AUDIT_REPORT_ID,
    project_id: PROJECT_ID,
    task_id: TASK_ID,
    run_id: RUN_ID,
    schema_version: 1,
    summary: "Audit found one configuration gap.",
    scope: { description: "Repository configuration", paths: ["config/app.toml"] },
    findings: [
      {
        finding_key: "missing-timeout",
        severity: "high",
        title: "Missing timeout",
        description: "The HTTP client has no timeout configured.",
        evidence_refs: ["src/http.rs:42"],
        recommended_remediation: "Add a bounded request timeout.",
        status: "open",
      },
      {
        finding_key: "stale-doc",
        severity: "low",
        title: "Stale documentation",
        description: "The README still describes the old retry policy.",
        evidence_refs: ["README.md:12"],
        recommended_remediation: "Update the README retry section.",
        status: "open",
      },
    ],
    content_bytes: 512,
    redaction: { redacted: false, redacted_fields: 0 },
    artifact_refs: [
      {
        kind: "log",
        path: "artifacts/audit.log",
        sha256: `sha256:${"c".repeat(64)}`,
        size_bytes: 1024,
        mime: "text/plain",
      },
    ],
    remediation_links: [],
    created_at: "2026-12-15T12:00:00.000Z",
    ...overrides,
  };
}

export function makeRemediationChat(
  overrides: Partial<RemediationChatView> = {},
): RemediationChatView {
  return {
    id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fa1",
    project_id: PROJECT_ID,
    task_id: TASK_ID,
    run_id: RUN_ID,
    status: "active",
    messages: [
      {
        id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fa2",
        author: "system",
        kind: "context",
        content:
          "Task: Add receipt PDF export\nRead-only notice: this conversation cannot edit files.",
        created_at: "2026-12-16T10:00:00.000Z",
      },
    ],
    created_at: "2026-12-16T10:00:00.000Z",
    updated_at: "2026-12-16T10:00:00.000Z",
    ...overrides,
  };
}

export function makeAuditRequest(
  overrides: Partial<AuditRequestView> = {},
): AuditRequestView {
  return {
    id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f20",
    project_id: PROJECT_ID,
    task_id: TASK_ID,
    title: "Audit: Code — Checkout Revamp",
    scope: "code",
    mode: "report_only",
    auto_threshold: "high",
    auto_max_tasks: 8,
    auto_created_count: 0,
    task_status: "ready",
    created_by: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
    created_at: "2026-12-16T10:00:00.000Z",
    updated_at: "2026-12-16T10:00:00.000Z",
    ...overrides,
  };
}

export function makeMembership(
  overrides: Partial<MembershipView> = {},
): MembershipView {
  return {
    project_id: PROJECT_ID,
    account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
    role: "manager",
    account: {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
      email: "erik@example.test",
      display_name: "Erik Tester",
      global_role: "member",
      status: "active",
      revision: 1,
      created_at: "2026-12-14T09:00:00.000Z",
      updated_at: "2026-12-14T09:00:00.000Z",
    },
    created_at: "2026-12-14T09:00:00.000Z",
    updated_at: "2026-12-14T09:00:00.000Z",
    ...overrides,
  };
}

export function makeRoleMetrics(
  overrides: Partial<NonNullable<ProjectMetricsView["role_metrics"]>[number]> = {},
): NonNullable<ProjectMetricsView["role_metrics"]>[number] {
  const base = {
    role_key: "programmer",
    capacity: {
      active_agents: 1,
      disabled_agents: 1,
      active_runs: 1,
      utilization_ratio: 1,
      utilization_percent: 100,
    },
    queue: {
      total: 3,
      backlog: 0,
      ready: 2,
      running: 1,
      review: 0,
      done: 0,
      blocked: 0,
      cancelled: 0,
      queue_depth: 2,
    },
    runs: { total: 4, active_in_window: 1, succeeded: 2, failed: 1, cancelled: 0 },
    hiring_projection: {
      recommendation: "hire",
      rationale: "Queued work exceeds the role's active agent capacity.",
      suggested_extra_agents: 2,
      confidence: "medium",
      evidence: {
        queue_depth: 2,
        ready_tasks: 2,
        active_agents: 1,
        active_runs: 1,
        runs_succeeded: 2,
        runs_failed: 1,
      },
    },
  };
  return {
    ...base,
    ...overrides,
    capacity: { ...base.capacity, ...(overrides.capacity ?? {}) },
    queue: { ...base.queue, ...(overrides.queue ?? {}) },
    runs: { ...base.runs, ...(overrides.runs ?? {}) },
    hiring_projection: {
      ...base.hiring_projection,
      ...(overrides.hiring_projection ?? {}),
      evidence: {
        ...base.hiring_projection.evidence,
        ...(overrides.hiring_projection?.evidence ?? {}),
      },
    },
  };
}

export function makeMetrics(overrides: Partial<ProjectMetricsView> = {}): ProjectMetricsView {
  return {
    project_id: PROJECT_ID,
    server_time: "2026-12-15T12:35:56.789Z",
    as_of: "2026-12-15T12:35:56.789Z",
    as_of_seq: 42,
    window: {
      from: "2026-12-14T12:00:00.000Z",
      to: "2026-12-15T12:00:00.000Z",
      bucket: "hour",
    },
    runs: {
      total_runs: 7,
      tasks_with_runs: 4,
      active_runs: 1,
      retry_runs: 2,
      completed_runs: 6,
      merged_runs: 3,
      by_status: {
        starting: 0,
        running: 1,
        waiting_for_approval: 0,
        succeeded: 4,
        failed: 2,
        cancelled: 0,
        total: 7,
      },
      verify: { passed: 4, failed: 1, not_run: 2, total: 7 },
      durations: {
        started_runs: 6,
        finished_runs: 6,
        timed_runs: 6,
        total_ms: 60000,
        average_ms: 10000,
        max_ms: 25000,
      },
    },
    throughput: [
      {
        bucket_start: "2026-12-14T12:00:00.000Z",
        bucket_end: "2026-12-14T13:00:00.000Z",
        runs_started: 4,
        runs_finished: 3,
        runs_succeeded: 2,
        runs_failed: 1,
        runs_cancelled: 0,
      },
      {
        bucket_start: "2026-12-14T13:00:00.000Z",
        bucket_end: "2026-12-14T14:00:00.000Z",
        runs_started: 2,
        runs_finished: 3,
        runs_succeeded: 2,
        runs_failed: 1,
        runs_cancelled: 0,
      },
    ],
    tasks: {
      total_tasks: 5,
      blocked_tasks: 1,
      needs_attention_tasks: 2,
      repeated_failure_tasks: 1,
      agent_attempts_total: 9,
      infra_attempts_total: 2,
      by_status: {
        backlog: 1,
        ready: 1,
        running: 1,
        review: 1,
        done: 1,
        blocked: 0,
        cancelled: 0,
        total: 5,
      },
    },
    failures: {
      classified_failures: 3,
      infrastructure: 1,
      task_attributable: 1,
      review_rejection: 1,
      configuration: 0,
      non_infrastructure: 2,
      by_reason: [
        { reason: "verify_failed", count: 1 },
        { reason: "worker_offline", count: 1 },
      ],
    },
    reviews: {
      total_decisions: 3,
      approve: 1,
      reject: 1,
      request_changes: 1,
      human: 2,
      reviewer_agent: 1,
      system: 0,
    },
    design: {
      studies_total: 2,
      studies_draft: 0,
      studies_brief_ready: 0,
      studies_rendering: 0,
      studies_awaiting_decision: 1,
      studies_approved: 1,
      studies_rejected: 0,
      variants_total: 4,
      variants_ready: 3,
      variants_approved: 1,
      variants_rejected: 0,
      decisions_total: 2,
      approve_brief: 1,
      approve_variant: 1,
      reject_variant: 0,
      request_revision: 0,
      render_jobs_total: 2,
      render_jobs_active: 0,
      render_jobs_succeeded: 1,
      render_jobs_failed: 1,
      render_jobs_cancelled: 0,
    },
    cost: {
      entries: 5,
      cost_micros: 2500000,
      tokens_in: 5000,
      tokens_out: 2000,
      total_tokens: 7000,
      known_cost_entries: 4,
      unknown_cost_entries: 1,
      by_bucket: [
        {
          bucket_start: "2026-12-14T12:00:00.000Z",
          bucket_end: "2026-12-14T13:00:00.000Z",
          entries: 3,
          cost_micros: 2000000,
          tokens_in: 4000,
          tokens_out: 1500,
          total_tokens: 5500,
        },
        {
          bucket_start: "2026-12-14T13:00:00.000Z",
          bucket_end: "2026-12-14T14:00:00.000Z",
          entries: 2,
          cost_micros: 500000,
          tokens_in: 1000,
          tokens_out: 500,
          total_tokens: 1500,
        },
      ],
    },
    loop_summary: {
      state: "active",
      revision: 2,
      ready_tasks: 1,
      running_tasks: 1,
      blocked_tasks: 1,
      needs_attention_tasks: 2,
      queued_commands: 1,
      active_commands: 1,
    },
    ...overrides,
  };
}

export function makePreferences(
  overrides: Partial<AccountPreferencesView> = {},
): AccountPreferencesView {
  return {
    schema_version: 1,
    revision: 2,
    updated_at: "2026-12-15T10:00:00.000Z",
    theme_id: "atrium-dark",
    density: "compact",
    locale: "en",
    layout: {},
    custom_themes: [],
    ...overrides,
  };
}

export interface FakeState {
  session: SessionView;
  projects: ProjectView[];
  board: BoardSnapshotView;
  needsAttention: NeedsAttentionResult;
  task: TaskView;
  projectTasks: TaskView[];
  feedback: TaskFeedbackView;
  comments: CommentView[];
  runs: RunView[];
  runDetail: RunDetailView;
  runEvents: RunEventView[];
  knowledge: KnowledgeDocumentView[];
  metrics: ProjectMetricsView;
  preferences: AccountPreferencesView;
  teams: TeamView[];
  roles: RoleView[];
  agents: AgentRosterView[];
  modelAvailability: ModelAvailabilityPauseView[];
  budgets: BudgetLimitsView;
  budgetStatus: BudgetStatusView;
  boosts: BoostView[];
  temporaryAgentBoosts: TemporaryAgentBoostView[];
  schedule: ProjectScheduleView;
  readyWait: ReadyWaitView;
  autonomySchedules: AutonomyScheduleView[];
  autonomySessions: AutonomySessionView[];
  autonomyFeatures: AutonomyFeatureView[];
  autonomyReports: AutonomyReportView[];
  autonomyProposals: AutonomyProposalView[];
  autonomyDecisions: AutonomyDecisionView[];
  auditReports: AuditReportView[];
  auditRequests: AuditRequestView[];
  remediationChats: RemediationChatView[];
  memberships: MembershipView[];
  artifacts: ArtifactView[];
  environments: EnvironmentView[];
  environmentDeployments: Record<string, EnvironmentDeploymentView[]>;
  environmentEvents: Record<string, EnvironmentDeploymentEventView[]>;
  environmentCandidates: EnvironmentCandidateView[];
  productionTargets: Record<string, ProductionTargetView>;
  taskDeployments: Record<string, TaskDeploymentSummaryView>;
  providerDispatches: Record<string, number>;
}

export interface FakeHubApi extends HubApi {
  state: FakeState;
  calls: Array<{ method: string; args: unknown[] }>;
  failNext: Partial<Record<keyof HubApi, unknown>>;
  sessionError: unknown;
  preferencesGetError: unknown;
  preferencesPutError: unknown;
  boardCallCount: number;
  lastPutPreferencesInput: UpdatePreferencesRequest | null;
  lastPutPreferencesIfMatch: number | undefined;
}

export interface FakeOptions {
  state?: Partial<FakeState>;
}

function deriveNeedsAttention(board: BoardSnapshotView): NeedsAttentionResult {
  const items: NeedsAttentionResult["items"] = [];
  const push = (task: {
    id: string;
    title: string;
    kind: string;
    status: string;
    priority: number;
    needs_attention: boolean;
    needs_attention_reason?: string;
  }) => {
    if (!task.needs_attention) return;
    const reasons = [task.status === "blocked" ? "blocked" : "needs_attention"];
    items.push({
      task_id: task.id,
      title: task.title,
      kind: task.kind,
      status: task.status,
      priority: task.priority,
      reasons,
      ...(task.needs_attention_reason ? { detail: task.needs_attention_reason } : {}),
    });
  };
  for (const item of board.items) {
    push(item);
    for (const child of item.children) push(child);
  }
  return { items, count: items.length };
}

export function createFakeHubApi(options: FakeOptions = {}): FakeHubApi {
  const sessionState = options.state?.session ?? makeSession();
  const initialBoard = options.state?.board ?? loadBoardFixture();
  const state: FakeState = {
    session: sessionState,
    projects: options.state?.projects ?? [makeProject()],
    board: initialBoard,
    needsAttention: options.state?.needsAttention ?? deriveNeedsAttention(initialBoard),
    task: options.state?.task ?? makeTask(),
    projectTasks:
      options.state?.projectTasks ??
      [
        options.state?.task ?? makeTask(),
        makeTask({
          id: SECOND_TASK_ID,
          title: "Prepare receipt data",
          status: "done",
          depends_on_task_ids: [],
          attempts_used: 0,
          max_attempts: 3,
          infrastructure_attempts: 0,
          same_signature_streak: 0,
          branch_name: undefined,
          retry_guidance: undefined,
        }),
      ],
    feedback: options.state?.feedback ?? makeFeedback(),
    comments: options.state?.comments ?? [],
    runs: options.state?.runs ?? [makeRun()],
    runDetail: options.state?.runDetail ?? makeRunDetail(),
    runEvents: options.state?.runEvents ?? makeRunEvents(),
    knowledge: options.state?.knowledge ?? [makeKnowledgeDoc()],
    metrics: options.state?.metrics ?? makeMetrics(),
    preferences: options.state?.preferences ?? makePreferences(),
    teams: options.state?.teams ?? [makeTeam()],
    roles: options.state?.roles ?? [makeRole()],
    agents: options.state?.agents ?? [makeAgent()],
    modelAvailability: options.state?.modelAvailability ?? [],
    budgets: options.state?.budgets ?? makeBudgets(),
    budgetStatus: options.state?.budgetStatus ?? makeBudgetStatus(),
    boosts: options.state?.boosts ?? [makeBoost()],
    temporaryAgentBoosts: options.state?.temporaryAgentBoosts ?? [],
    schedule: options.state?.schedule ?? makeSchedule(),
    readyWait: options.state?.readyWait ?? makeReadyWait(),
    autonomySchedules: options.state?.autonomySchedules ?? [makeAutonomySchedule()],
    autonomySessions: options.state?.autonomySessions ?? [makeAutonomySession()],
    autonomyFeatures: options.state?.autonomyFeatures ?? [],
    autonomyReports: options.state?.autonomyReports ?? [makeAutonomyReport()],
    autonomyProposals: options.state?.autonomyProposals ?? [makeAutonomyProposal()],
    autonomyDecisions: options.state?.autonomyDecisions ?? [makeAutonomyDecision()],
    auditReports: options.state?.auditReports ?? [makeAuditReport()],
    auditRequests: options.state?.auditRequests ?? [],
    remediationChats: options.state?.remediationChats ?? [],
    artifacts: options.state?.artifacts ?? [],
    environments: options.state?.environments ?? [],
    environmentDeployments: { ...options.state?.environmentDeployments },
    environmentEvents: options.state?.environmentEvents ?? {},
    environmentCandidates: options.state?.environmentCandidates ?? [],
    productionTargets: { ...options.state?.productionTargets },
    taskDeployments: options.state?.taskDeployments ?? {},
    providerDispatches:
      options.state?.providerDispatches ??
      Object.fromEntries(
        Object.entries(options.state?.environmentDeployments ?? {}).map(([environmentId, list]) => [
          environmentId,
          list.filter((deployment) => deployment.status !== "queued").length,
        ]),
      ),
    memberships:
      options.state?.memberships ??
      [
        makeMembership({
          account_id: sessionState.account.id,
          account: {
            id: sessionState.account.id,
            email: sessionState.account.email,
            display_name: sessionState.account.display_name,
            global_role: sessionState.account.global_role,
            status: sessionState.account.status,
            revision: sessionState.account.revision,
            created_at: "2026-12-14T09:00:00.000Z",
            updated_at: "2026-12-14T09:00:00.000Z",
          },
          role:
            sessionState.available_projects.find((project) => project.id === PROJECT_ID)?.role ??
            "manager",
        }),
      ],
  };
  const originalBoard = clone(state.board);
  const calls: Array<{ method: string; args: unknown[] }> = [];
  function findReport(sessionId: string, version?: number) {
    const report = state.autonomyReports
      .filter(item => item.session_id === sessionId && (version === undefined || item.version === version))
      .sort((a, b) => b.version - a.version)[0];
    if (!report) throw new HubApiError(404, { code: "not_found", message: "Report not found." });
    return report;
  }

  function featurePage(sessionId: string, cursor?: string) {
    const features = state.autonomyFeatures.filter(feature => feature.session_id === sessionId);
    const start = cursor === undefined ? 0 : Number(cursor);
    const items = features.slice(start, start + 200);
    const end = start + items.length;
    return { items, has_more: end < features.length, next_cursor: end < features.length ? String(end) : undefined };
  }

  const api: FakeHubApi = {
    state,
    calls,
    failNext: {},
    sessionError: null,
    preferencesGetError: null,
    preferencesPutError: null,
    boardCallCount: 0,
    lastPutPreferencesInput: null,
    lastPutPreferencesIfMatch: undefined,
    async getSession() {
      calls.push({ method: "getSession", args: [] });
      if (api.sessionError) throw api.sessionError;
      return clone(state.session);
    },
    async listProjects() {
      calls.push({ method: "listProjects", args: [] });
      return clone(state.projects);
    },
    async createProject(input) {
      calls.push({ method: "createProject", args: [input] });
      const created = makeProject({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e${String(90 + state.projects.length).padStart(2, "0")}`,
        name: input.name,
        slug: input.slug ?? input.name.toLowerCase().replace(/\s+/g, "-"),
        description: input.description,
        default_branch: input.default_branch ?? "dev",
        repository_url: input.repository_url,
        verify_command: input.verify_command,
        review_policy: input.review_policy ?? "human_approval",
        settings: input.settings ?? {},
        revision: 1,
      });
      state.projects = [created, ...state.projects];
      return clone(created);
    },
    async updateProject(projectId, input) {
      calls.push({ method: "updateProject", args: [projectId, clone(input)] });
      const project = state.projects.find((item) => item.id === projectId);
      if (!project) throw new HubApiError(404, { code: "not_found", message: "Project not found." });
      if (input.expected_revision !== undefined && input.expected_revision !== project.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: project.revision },
        });
      }
      if (input.name !== undefined) project.name = input.name;
      if (input.description !== undefined) project.description = input.description ?? undefined;
      if (input.default_branch !== undefined) project.default_branch = input.default_branch;
      if (input.repository_url !== undefined) {
        project.repository_url = input.repository_url ?? undefined;
      }
      if (input.verify_command !== undefined) project.verify_command = input.verify_command ?? undefined;
      if (input.review_policy !== undefined) project.review_policy = input.review_policy;
      if (input.settings !== undefined) project.settings = input.settings;
      project.revision += 1;
      project.updated_at = "2026-12-15T13:05:00.000Z";
      return clone(project);
    },
    async archiveProject(projectId, expectedRevision) {
      calls.push({ method: "archiveProject", args: [projectId, expectedRevision] });
      const project = state.projects.find((item) => item.id === projectId);
      if (!project) throw new HubApiError(404, { code: "not_found", message: "Project not found." });
      if (expectedRevision !== project.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: project.revision },
        });
      }
      project.status = "archived";
      project.archived_at = "2026-12-15T13:00:00.000Z";
      project.revision += 1;
      return clone(project);
    },
    async restoreProject(projectId, expectedRevision) {
      calls.push({ method: "restoreProject", args: [projectId, expectedRevision] });
      const project = state.projects.find((item) => item.id === projectId);
      if (!project) throw new HubApiError(404, { code: "not_found", message: "Project not found." });
      if (expectedRevision !== undefined && expectedRevision !== project.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: project.revision },
        });
      }
      project.status = "active";
      project.archived_at = undefined;
      project.revision += 1;
      return clone(project);
    },
    async deleteProject(projectId, expectedRevision) {
      calls.push({ method: "deleteProject", args: [projectId, expectedRevision] });
      const index = state.projects.findIndex((item) => item.id === projectId);
      if (index === -1) {
        throw new HubApiError(404, { code: "not_found", message: "Project not found." });
      }
      if (state.projects[index]!.revision !== expectedRevision) {
        throw new HubApiError(409, { code: "revision_conflict", message: "Project has changed." });
      }
      state.projects.splice(index, 1);
      return { deleted: true, project_id: projectId };
    },
    async permanentlyDeleteProject(projectId, input) {
      calls.push({ method: "permanentlyDeleteProject", args: [projectId, clone(input)] });
      const index = state.projects.findIndex((item) => item.id === projectId);
      if (index === -1) {
        throw new HubApiError(404, { code: "not_found", message: "Project not found." });
      }
      const project = state.projects[index]!;
      if (project.revision !== input.expected_revision) {
        throw new HubApiError(409, { code: "revision_conflict", message: "Project has changed." });
      }
      if (input.confirmation.trim() !== project.name) {
        throw new HubApiError(409, {
          code: "conflict",
          message: "Project name confirmation does not match.",
          details: { reason: "confirmation_mismatch" },
        });
      }
      if (input.replacement_project_id) {
        const replacement = state.projects.find(item => item.id === input.replacement_project_id);
        if (!replacement || replacement.revision !== input.expected_replacement_revision) {
          throw new HubApiError(409, { code: "revision_conflict", message: "Replacement has changed." });
        }
        replacement.status = "active";
        replacement.archived_at = undefined;
        replacement.revision += 1;
      }
      state.projects.splice(index, 1);
      const receiptId = `0193b7a2-5c1e-7f30-9a44-2b8f1c6da0${String(api.calls.length).padStart(2, "0")}`;
      return {
        deleted: true,
        already_deleted: false,
        target_type: "project",
        project_id: projectId,
        receipt_id: receiptId,
        ...(input.replacement_project_id
          ? { replacement_project_id: input.replacement_project_id }
          : {}),
        repository_untouched: true,
        summary: {
          tasks_tombstoned: 0,
          dependency_edges_removed: 0,
          brief_links_removed: 0,
          visual_links_removed: 0,
          notifications_removed: 0,
          budgets_removed: 0,
          artifacts_marked_deleted: 0,
          comments_scrubbed: 0,
          membership_links_removed: 0,
          proposals_removed: 0,
        },
        cleanup_job: {
          id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6da1${String(api.calls.length).padStart(2, "0")}`,
          receipt_id: receiptId,
          target_type: "project",
          target_id: projectId,
          project_id: projectId,
          kind: "workspace_artifacts",
          status: "queued",
          inventory: {
            task_ids: [],
            run_ids: [],
            branches: [],
            evidence_directories: [],
            intake_directories: [],
            repository_untouched: true,
          },
          attempts: 0,
          created_at: "2026-12-15T13:20:00.000Z",
          updated_at: "2026-12-15T13:20:00.000Z",
        },
      };
    },
    async getBoard(projectId: string, query: BoardQueryParams) {
      calls.push({ method: "getBoard", args: [projectId, clone(query)] });
      api.boardCallCount += 1;
      // Calls without an explicit `expanded` query return the contract fixture verbatim
      // (consumed directly by tests); explicit expanded arrays apply server expansion.
      let base = clone(state.board);
      if (query.expanded !== undefined) {
        const expanded = new Set(query.expanded);
        base = {
          ...base,
          items: base.items.map((item) => {
            if (!item.is_goal) return item;
            const isExpanded = expanded.has(item.id);
            return {
              ...item,
              expanded: isExpanded,
              children: isExpanded
                ? originalBoard.items.find((source) => source.id === item.id)?.children ?? []
                : [],
            };
          }),
        };
      }
      const q = query.q?.trim().toLowerCase();
      const searched = base.items.filter((item) => {
        if (q && !`${item.title} ${item.description ?? ""}`.toLowerCase().includes(q)) return false;
        if (query.priority !== undefined && item.priority !== query.priority) return false;
        return true;
      });
      const counts = {
        backlog: searched.filter((item) => item.tab === "backlog").length,
        queued: searched.filter((item) => item.tab === "queued").length,
        in_progress: searched.filter((item) => item.tab === "in_progress").length,
        failed: searched.filter((item) => item.tab === "failed").length,
        done: searched.filter((item) => item.tab === "done").length,
        cancelled: searched.filter((item) => item.tab === "cancelled").length,
        total: searched.length,
      };
      const items = query.tab ? searched.filter((item) => item.tab === query.tab) : searched;
      return {
        ...base,
        counts,
        total_count: counts.total,
        items,
        has_more: false,
        ...(query.cursor ? { next_cursor: undefined } : {}),
      } as BoardSnapshotView;
    },
    async getNeedsAttention(projectId: string): Promise<NeedsAttentionResult> {
      calls.push({ method: "getNeedsAttention", args: [projectId] });
      if (typeof api.failNext.getNeedsAttention !== "undefined") {
        const error = api.failNext.getNeedsAttention;
        delete api.failNext.getNeedsAttention;
        throw error;
      }
      return clone(state.needsAttention);
    },
    async createTask(projectId, input) {
      calls.push({ method: "createTask", args: [projectId, clone(input)] });
      const index = calls.length;
      const created = makeTask({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(index).padStart(2, "0").slice(-2)}`,
        project_id: projectId,
        team_id: input.team_id ?? state.teams.find(team => team.is_default)?.id,
        title: input.title,
        description: input.description,
        kind: input.kind ?? "implementation",
        status: "backlog",
        priority: input.priority ?? 0,
        role_key: input.role_key,
        acceptance_criteria: input.acceptance_criteria,
        retry_guidance: input.retry_guidance,
        parent_id: input.parent_id,
        branch_name: undefined,
        attempts_used: 0,
        max_attempts: 3,
        infrastructure_attempts: 0,
        same_signature_streak: 0,
        revision: 1,
        created_at: "2026-12-15T13:10:00.000Z",
        updated_at: "2026-12-15T13:10:00.000Z",
      });
      state.board = {
        ...state.board,
        revision: state.board.revision + 1,
        items: [
          {
            id: created.id,
            title: created.title,
            description: created.description,
            kind: created.kind,
            priority: created.priority,
            status: created.status,
            tab: "backlog",
            needs_attention: false,
            is_goal: false,
            child_count: 0,
            open_child_count: 0,
            closed_child_count: 0,
            active_child_count: 0,
            attention_child_count: 0,
            expanded: false,
            children: [],
            revision: created.revision,
            created_at: created.created_at,
            updated_at: created.updated_at,
          },
          ...state.board.items,
        ],
      };
      return clone(created);
    },
    async createIntake(projectId, input) {
      calls.push({ method: "createIntake", args: [projectId, clone(input)] });
      if (typeof api.failNext.createIntake !== "undefined") {
        const error = api.failNext.createIntake;
        delete api.failNext.createIntake;
        throw error;
      }
      const firstLine =
        input.message
          .split(String.fromCharCode(10))
          .map((line) => line.trim())
          .find((line) => line.length > 0) ?? "New request";
      const title = firstLine.length > 160 ? `${firstLine.slice(0, 157)}…` : firstLine;
      const kind = input.kind ?? "implementation";
      const roleKey =
        input.role_key?.trim() ||
        (kind === "implementation" ? "orchestrator" : undefined);
      const index = calls.length;
      const created = makeTask({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e${String(index).padStart(2, "0")}`,
        project_id: projectId,
        team_id: input.team_id ?? state.teams.find(team => team.is_default)?.id,
        title,
        description: input.message.trim(),
        kind,
        status: "ready",
        priority: input.priority ?? 0,
        role_key: roleKey,
        acceptance_criteria:
          input.acceptance_criteria ??
          (roleKey === "orchestrator"
            ? "Aria's child tasks together satisfy the original request and every requirement in it."
            : undefined),
        retry_guidance: undefined,
        parent_id: undefined,
        branch_name: undefined,
        attempts_used: 0,
        max_attempts: 3,
        infrastructure_attempts: 0,
        same_signature_streak: 0,
        revision: 1,
        created_at: "2026-12-15T13:10:00.000Z",
        updated_at: "2026-12-15T13:10:00.000Z",
      });
      const createdArtifacts: ArtifactView[] = (input.attachments ?? []).map((attachment, artifactIndex) => {
        const rawBytes = Math.floor((attachment.data_base64.length * 3) / 4);
        return {
          id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9a${String(artifactIndex).padStart(2, "0")}`,
          project_id: projectId,
          task_id: created.id,
          filename: attachment.filename,
          mime: attachment.filename.toLowerCase().endsWith(".pdf") ? "application/pdf" : "image/png",
          size_bytes: Math.max(1, rawBytes),
          sha256: "0".repeat(64),
          kind: "intake_attachment",
          created_at: "2026-12-15T13:10:00.000Z",
        };
      });
      state.artifacts = [...createdArtifacts, ...state.artifacts];
      state.board = {
        ...state.board,
        revision: state.board.revision + 1,
        items: [
          {
            id: created.id,
            title: created.title,
            description: created.description,
            kind: created.kind,
            priority: created.priority,
            status: created.status,
            tab: "queued",
            needs_attention: false,
            is_goal: false,
            child_count: 0,
            open_child_count: 0,
            closed_child_count: 0,
            active_child_count: 0,
            attention_child_count: 0,
            expanded: false,
            children: [],
            revision: created.revision,
            created_at: created.created_at,
            updated_at: created.updated_at,
          },
          ...state.board.items,
        ],
      };
      return { task: clone(created), artifacts: clone(createdArtifacts) };
    },
    async listProjectArtifacts(projectId, query) {
      calls.push({ method: "listProjectArtifacts", args: [projectId, clone(query ?? {})] });
      const items = state.artifacts.filter((artifact) => {
        if (artifact.project_id !== projectId) return false;
        if (query?.task_id && artifact.task_id !== query.task_id) return false;
        if (query?.run_id && artifact.run_id !== query.run_id) return false;
        if (query?.kind && artifact.kind !== query.kind) return false;
        return true;
      });
      const limit = query?.limit ?? 50;
      return { items: clone(items.slice(0, limit)), has_more: items.length > limit };
    },
    async listProjectTasks(projectId) {
      calls.push({ method: "listProjectTasks", args: [projectId] });
      return clone(state.projectTasks.filter((task) => task.project_id === projectId));
    },
    async getTask(taskId) {
      calls.push({ method: "getTask", args: [taskId] });
      if (state.task.id === taskId) return clone(state.task);
      const card = state.board.items.find((item) => item.id === taskId);
      if (card) {
        return makeTask({
          id: card.id,
          project_id: PROJECT_ID,
          title: card.title,
          description: card.description,
          kind: card.kind,
          status: card.status,
          priority: card.priority,
          revision: card.revision,
          created_at: card.created_at,
          updated_at: card.updated_at,
        });
      }
      throw new HubApiError(404, { code: "not_found", message: "Task not found." });
    },
    async updateTask(taskId, input) {
      calls.push({ method: "updateTask", args: [taskId, clone(input)] });
      if (input.expected_revision !== undefined && input.expected_revision !== state.task.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: state.task.revision },
        });
      }
      const next: TaskView = {
        ...state.task,
        ...(input.title !== undefined ? { title: input.title } : {}),
        ...(input.description !== undefined
          ? { description: input.description ?? undefined }
          : {}),
        ...(input.priority !== undefined ? { priority: input.priority } : {}),
        ...(input.acceptance_criteria !== undefined
          ? { acceptance_criteria: input.acceptance_criteria ?? undefined }
          : {}),
        ...(input.retry_guidance !== undefined
          ? { retry_guidance: input.retry_guidance ?? undefined }
          : {}),
        ...(input.role_key !== undefined ? { role_key: input.role_key ?? undefined } : {}),
        ...(input.depends_on_task_ids !== undefined
          ? { depends_on_task_ids: input.depends_on_task_ids ?? [] }
          : {}),
        revision: state.task.revision + 1,
        updated_at: "2026-12-15T13:15:00.000Z",
      };
      state.task = next;
      state.projectTasks = state.projectTasks.map((item) =>
        item.id === taskId ? clone(next) : item,
      );
      state.board = {
        ...state.board,
        items: state.board.items.map((item) =>
          item.id === taskId
            ? {
                ...item,
                title: next.title,
                description: next.description,
                priority: next.priority,
                revision: next.revision,
                updated_at: next.updated_at,
              }
            : item,
        ),
      };
      return clone(next);
    },
    async updateRetryGuidance(taskId, input) {
      calls.push({ method: "updateRetryGuidance", args: [taskId, clone(input)] });
      if (input.expected_revision !== undefined && input.expected_revision !== state.task.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: state.task.revision },
        });
      }
      state.task = {
        ...state.task,
        retry_guidance: input.retry_guidance ?? undefined,
        revision: state.task.revision + 1,
        updated_at: "2026-12-15T13:16:00.000Z",
      };
      return clone(state.task);
    },
    async deleteTask(taskId, expectedRevision) {
      calls.push({ method: "deleteTask", args: [taskId, expectedRevision] });
      if (expectedRevision !== state.task.revision) {
        throw new HubApiError(409, { code: "revision_conflict", details: { revision: state.task.revision } });
      }
      state.board = {
        ...state.board,
        items: state.board.items.filter((item) => item.id !== taskId),
      };
      return { deleted: true, task_id: taskId };
    },
    async permanentlyDeleteTask(taskId, input) {
      calls.push({ method: "permanentlyDeleteTask", args: [taskId, clone(input)] });
      if (input.expected_revision !== undefined && input.expected_revision !== state.task.revision) {
        throw new HubApiError(409, { code: "revision_conflict", details: { revision: state.task.revision } });
      }
      if (input.confirmation.trim() !== state.task.title) {
        throw new HubApiError(409, {
          code: "conflict",
          message: "Task title confirmation does not match.",
          details: { reason: "confirmation_mismatch" },
        });
      }
      state.board = {
        ...state.board,
        items: state.board.items.filter((item) => item.id !== taskId),
      };
      const receiptId = `0193b7a2-5c1e-7f30-9a44-2b8f1c6da2${String(api.calls.length).padStart(2, "0")}`;
      return {
        deleted: true,
        already_deleted: false,
        target_type: "task",
        task_id: taskId,
        project_id: state.task.project_id,
        receipt_id: receiptId,
        repository_untouched: true,
        summary: {
          tasks_tombstoned: 1,
          dependency_edges_removed: 1,
          brief_links_removed: 0,
          visual_links_removed: 0,
          notifications_removed: 0,
          budgets_removed: 0,
          artifacts_marked_deleted: 0,
          comments_scrubbed: 0,
          membership_links_removed: 0,
          proposals_removed: 0,
        },
        cleanup_job: {
          id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6da3${String(api.calls.length).padStart(2, "0")}`,
          receipt_id: receiptId,
          target_type: "task",
          target_id: taskId,
          project_id: state.task.project_id,
          kind: "workspace_artifacts",
          status: "queued",
          inventory: {
            task_ids: [taskId],
            run_ids: [],
            branches: [`atrium/task-${taskId}`],
            evidence_directories: [],
            intake_directories: [`.atrium/intake/${taskId}`],
            repository_untouched: true,
          },
          attempts: 0,
          created_at: "2026-12-15T13:20:00.000Z",
          updated_at: "2026-12-15T13:20:00.000Z",
        },
      };
    },
    async getTaskFeedback(taskId) {
      calls.push({ method: "getTaskFeedback", args: [taskId] });
      if (state.feedback.task_id !== taskId) {
        const task = state.task.id === taskId ? state.task :
          state.board.items.find(row => row.id === taskId) ?? state.projectTasks.find(row => row.id === taskId);
        if (!task) throw new HubApiError(404, { code: "not_found" });
        return makeFeedback({
          task_id: taskId,
          project_id: "project_id" in task ? task.project_id : state.board.project_id,
          task_status: task.status,
          task_revision: task.revision,
          retry_guidance: "retry_guidance" in task ? task.retry_guidance : undefined,
          attempts_used: 0,
          same_signature_streak: 0,
          last_feedback_signature: undefined,
          decisions: { items: [], has_more: false },
        });
      }
      return clone({
        ...state.feedback,
        task_status: state.task.status,
        task_revision: state.task.revision,
        retry_guidance: state.task.retry_guidance,
      });
    },
    async openRemediationChat(projectId, taskId, input) {
      calls.push({ method: "openRemediationChat", args: [projectId, taskId, clone(input ?? {})] });
      const existing = state.remediationChats.find(
        (chat) => chat.project_id === projectId && chat.task_id === taskId && chat.status !== "closed",
      );
      if (existing && !input?.new) return clone(existing);
      if (existing && input?.new) {
        existing.status = "closed";
        existing.closed_at = "2026-12-16T10:05:00.000Z";
        existing.messages = [
          ...existing.messages,
          {
            id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(70 + existing.messages.length).padStart(2, "0")}`,
            author: "system",
            kind: "notice",
            content: "Conversation closed.",
            created_at: "2026-12-16T10:05:00.000Z",
          },
        ];
      }
      const created = makeRemediationChat({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(80 + state.remediationChats.length).padStart(2, "0")}`,
        project_id: projectId,
        task_id: taskId,
        run_id: state.runs[0]?.id,
        status: "active",
      });
      state.remediationChats = [...state.remediationChats, created];
      return clone(created);
    },
    async getRemediationChat(projectId, taskId, chatId) {
      calls.push({ method: "getRemediationChat", args: [projectId, taskId, chatId] });
      const chat = state.remediationChats.find(
        (item) => item.id === chatId && item.project_id === projectId && item.task_id === taskId,
      );
      if (!chat) throw new HubApiError(404, { code: "not_found", message: "Chat not found." });
      return clone(chat);
    },
    async sendRemediationChatMessage(projectId, taskId, chatId, message) {
      calls.push({
        method: "sendRemediationChatMessage",
        args: [projectId, taskId, chatId, message],
      });
      const chat = state.remediationChats.find(
        (item) => item.id === chatId && item.project_id === projectId && item.task_id === taskId,
      );
      if (!chat) throw new HubApiError(404, { code: "not_found", message: "Chat not found." });
      if (chat.status === "closed") {
        throw new HubApiError(409, { code: "conflict", message: "Conversation is closed." });
      }
      const stamp = "2026-12-16T10:01:00.000Z";
      chat.messages = [
        ...chat.messages,
        {
          id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(90 + chat.messages.length).padStart(2, "0")}`,
          author: "human",
          kind: "message",
          content: message.replace(/token=\S+/g, "token=[REDACTED]"),
          created_at: stamp,
        },
        {
          id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(95 + chat.messages.length).padStart(2, "0")}`,
          author: "agent",
          kind: "message",
          content: "Inspect the failing pagination test and rerun verification.",
          created_at: stamp,
        },
      ];
      chat.status = "active";
      chat.updated_at = stamp;
      return clone(chat);
    },
    async closeRemediationChat(projectId, taskId, chatId) {
      calls.push({ method: "closeRemediationChat", args: [projectId, taskId, chatId] });
      const chat = state.remediationChats.find(
        (item) => item.id === chatId && item.project_id === projectId && item.task_id === taskId,
      );
      if (!chat) throw new HubApiError(404, { code: "not_found", message: "Chat not found." });
      if (chat.status !== "closed") {
        chat.status = "closed";
        chat.closed_at = "2026-12-16T10:02:00.000Z";
        chat.messages = [
          ...chat.messages,
          {
            id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(60 + chat.messages.length).padStart(2, "0")}`,
            author: "system",
            kind: "notice",
            content: "Conversation closed.",
            created_at: "2026-12-16T10:02:00.000Z",
          },
        ];
      }
      return clone(chat);
    },
    async listTaskComments(taskId) {
      calls.push({ method: "listTaskComments", args: [taskId] });
      return clone(state.comments);
    },
    async createTaskComment(taskId, input) {
      calls.push({ method: "createTaskComment", args: [taskId, clone(input)] });
      if (typeof api.failNext.createTaskComment !== "undefined") {
        const error = api.failNext.createTaskComment;
        delete api.failNext.createTaskComment;
        throw error;
      }
      const created: CommentView = {
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9c${String(state.comments.length + 1).padStart(2, "0")}`,
        project_id: state.task.project_id,
        target_kind: "task",
        target_id: taskId,
        ...(input.parent_id ? { parent_id: input.parent_id } : {}),
        author_account_id: state.session.account.id,
        author_display_name: state.session.account.display_name,
        body: input.body,
        deleted: false,
        created_at: "2026-12-16T11:00:00.000Z",
        updated_at: "2026-12-16T11:00:00.000Z",
        revision: 1,
      };
      state.comments = [created, ...state.comments];
      return clone(created);
    },
    async updateComment(commentId, input) {
      calls.push({ method: "updateComment", args: [commentId, clone(input)] });
      const index = state.comments.findIndex((comment) => comment.id === commentId);
      if (index === -1) {
        throw new HubApiError(404, { code: "not_found", message: "Comment not found." });
      }
      const existing = state.comments[index]!;
      const updated: CommentView = {
        ...existing,
        body: input.body,
        edited_at: "2026-12-16T11:05:00.000Z",
        updated_at: "2026-12-16T11:05:00.000Z",
        revision: existing.revision + 1,
      };
      state.comments[index] = updated;
      return clone(updated);
    },
    async deleteComment(commentId) {
      calls.push({ method: "deleteComment", args: [commentId] });
      const index = state.comments.findIndex((comment) => comment.id === commentId);
      if (index === -1) {
        throw new HubApiError(404, { code: "not_found", message: "Comment not found." });
      }
      const existing = state.comments[index]!;
      const deleted: CommentView = {
        ...existing,
        body: undefined,
        deleted: true,
        updated_at: "2026-12-16T11:10:00.000Z",
        revision: existing.revision + 1,
      };
      state.comments[index] = deleted;
      return clone(deleted);
    },
    async listTaskRuns(taskId) {
      calls.push({ method: "listTaskRuns", args: [taskId] });
      return clone(state.runs.filter(run => run.task_id === taskId));
    },
    async getRunDetail(runId) {
      calls.push({ method: "getRunDetail", args: [runId] });
      return clone({ ...state.runDetail, run: { ...state.runDetail.run, id: runId } });
    },
    async listRunEvents(runId) {
      calls.push({ method: "listRunEvents", args: [runId] });
      return clone(state.runEvents.map((event) => ({ ...event, run_id: runId })));
    },
    async queueTask(taskId, expectedRevision) {
      calls.push({ method: "queueTask", args: [taskId, expectedRevision] });
      const current = state.task.id === taskId ? state.task : await api.getTask(taskId);
      state.task = { ...current, status: "ready", needs_attention_reason: undefined, pending_approver_id: undefined, revision: current.revision + 1 };
      state.board.items = state.board.items.map(item => item.id === taskId
        ? { ...item, status: "ready", tab: "queued", pending_approver_id: undefined, revision: state.task.revision }
        : item);
      state.projectTasks = state.projectTasks.map(task => task.id === taskId ? state.task : task);
      state.board.revision += 1;
      return clone({ task: state.task });
    },
    async stopTask() { throw new Error("Provide a STOP fixture"); },
    async confirmProof() { throw new Error("Provide a visual confirmation fixture"); },
    async cancelTask(taskId, input) {
      calls.push({ method: "cancelTask", args: [taskId, clone(input)] });
      state.task = { ...state.task, status: "cancelled", revision: state.task.revision + 1 };
      return clone({ task: state.task });
    },
    async unblockTask(taskId, input) {
      calls.push({ method: "unblockTask", args: [taskId, clone(input)] });
      state.task = {
        ...state.task,
        status: "ready",
        needs_attention_reason: undefined,
        ...(input.reason?.startsWith("Guidance: ") ? { retry_guidance: input.reason.slice(10) } : {}),
        same_signature_streak: input.reset_signature_streak ? 0 : state.task.same_signature_streak,
        max_attempts: state.task.max_attempts + (input.grant_extra_attempts ?? 0),
        revision: state.task.revision + 1,
      };
      return clone({
        task: state.task,
        reset_signature_streak: Boolean(input.reset_signature_streak),
        granted_extra_attempts: input.grant_extra_attempts ?? 0,
      });
    },
    async splitTask(taskId, input) {
      calls.push({ method: "splitTask", args: [taskId, clone(input)] });
      const drafts = input.children ?? input.findings.map(finding => ({ title: finding.message }));
      const children = drafts.map((child, index) => ({
        key: `child-${index + 1}`,
        task: makeTask({
          id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(index + 1).padStart(2, "0")}`,
          title: child.title,
          status: "backlog",
          parent_id: taskId,
          revision: 1,
        }),
      }));
      state.projectTasks.push(...children.map(child => child.task));
      state.task = { ...state.task, revision: state.task.revision + 1 };
      return clone({
        parent: state.task,
        parent_derived_status: "backlog",
        children,
      });
    },
    async submitReview(runId, input, expectedRevision) {
      calls.push({ method: "submitReview", args: [runId, clone(input), expectedRevision] });
      const runStatus =
        input.decision === "approve" ? "succeeded" : input.decision === "reject" ? "failed" : "failed";
      const taskStatus =
        input.decision === "approve" ? "done" : input.decision === "reject" ? "blocked" : "blocked";
      const decision = {
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e${String(90 + calls.length).padStart(2, "0")}`,
        run_id: runId,
        task_id: state.task.id,
        source: "human" as const,
        actor_account_id: state.session.account.id,
        verdict: input.decision,
        feedback: input.feedback,
        findings: [],
        policy_snapshot: {},
        created_at: "2026-12-15T12:10:00.000Z",
      };
      state.runDetail = {
        ...state.runDetail,
        run: { ...state.runDetail.run, status: runStatus as RunView["status"] },
        evidence: {
          ...state.runDetail.evidence,
          review: {
            ...(state.runDetail.evidence.review ?? {
              awaiting_human: false,
              reviewer_findings: [],
            }),
            awaiting_human: false,
            latest_decision: decision,
          },
        },
      };
      state.runs = state.runs.map((run) =>
        run.id === runId ? { ...run, status: runStatus as RunView["status"] } : run,
      );
      state.task = { ...state.task, status: taskStatus as TaskView["status"], revision: state.task.revision + 1 };
      state.feedback = {
        ...state.feedback,
        decisions: {
          ...state.feedback.decisions,
          items: [decision, ...state.feedback.decisions.items],
        },
      };
      return clone({
        decision,
        run_status: runStatus,
        task_status: taskStatus,
      });
    },
    async cancelRun(runId, reason, expectedRevision) {
      calls.push({ method: "cancelRun", args: [runId, reason, expectedRevision] });
      if (state.runDetail.run.id !== runId || state.runDetail.run.revision !== expectedRevision) {
        throw new HubApiError(409, { code: "revision_conflict" });
      }
      state.runs = state.runs.map((run) => run.id === runId ? { ...run, status: "cancelled" } : run);
      state.task = {
        ...state.task, status: "blocked", needs_attention_reason: "run_stopped",
        attempts_used: Math.max(0, state.task.attempts_used - 1), revision: state.task.revision + 1,
      };
      const { review } = state.runDetail.evidence;
      state.runDetail = {
        ...state.runDetail,
        run: { ...state.runDetail.run, status: "cancelled" },
        evidence: { ...state.runDetail.evidence, review: review && { ...review, awaiting_human: false } },
      };
      return clone({ run: state.runDetail.run });
    },
    async listKnowledge(_projectId, statuses: KnowledgeStatus[]) {
      calls.push({ method: "listKnowledge", args: [statuses] });
      return clone(
        state.knowledge.filter(
          (doc) => statuses.includes(doc.status) && !doc.archived_at && !doc.disabled_at,
        ),
      );
    },
    async searchKnowledge(projectId, query) {
      calls.push({ method: "searchKnowledge", args: [projectId, clone(query)] });
      const statuses = query.status && query.status.length > 0 ? query.status : ["active", "proposed"];
      const needle = query.q?.trim().toLowerCase();
      return clone(
        state.knowledge.filter((doc) => {
          if (!statuses.includes(doc.status)) return false;
          if (!query.include_archived && doc.archived_at) return false;
          if (query.scope && doc.scope !== query.scope) return false;
          if (query.role_key && doc.role_key !== query.role_key) return false;
          if (query.pinned !== undefined && Boolean(doc.pinned) !== query.pinned) return false;
          if (query.review_after) {
            if (!doc.review_after) return false;
            if (Date.parse(doc.review_after) > Date.parse(query.review_after)) return false;
          }
          if (needle) {
            const haystack = `${doc.title} ${doc.summary ?? ""} ${doc.body}`.toLowerCase();
            if (!haystack.includes(needle)) return false;
          }
          return true;
        }),
      );
    },
    async updateKnowledge(_projectId, documentId, input) {
      calls.push({ method: "updateKnowledge", args: [documentId, clone(input)] });
      const doc = state.knowledge.find((item) => item.id === documentId);
      if (!doc) throw new HubApiError(404, { code: "not_found", message: "Not found" });
      if (input.expected_revision !== undefined && input.expected_revision !== doc.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Conflict",
          details: { revision: doc.revision },
        });
      }
      if (input.title !== undefined) doc.title = input.title;
      if (input.summary !== undefined) doc.summary = input.summary ?? undefined;
      if (input.body !== undefined) doc.body = input.body;
      if (input.citations !== undefined) doc.citations = clone(input.citations);
      if (input.tags !== undefined) doc.tags = [...input.tags];
      if (input.scope !== undefined) doc.scope = input.scope;
      if (input.role_key !== undefined) doc.role_key = input.role_key ?? undefined;
      if (input.review_after !== undefined) doc.review_after = input.review_after ?? undefined;
      doc.revision += 1;
      doc.updated_at = "2026-12-16T12:00:00.000Z";
      return clone(doc);
    },
    async knowledgeLifecycleAction(_projectId, documentId, action, expectedRevision) {
      calls.push({ method: "knowledgeLifecycleAction", args: [documentId, action, expectedRevision] });
      const doc = state.knowledge.find((item) => item.id === documentId);
      if (!doc) throw new HubApiError(404, { code: "not_found", message: "Not found" });
      if (expectedRevision !== undefined && expectedRevision !== doc.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Conflict",
          details: { revision: doc.revision },
        });
      }
      if (action === "archive") doc.archived_at = "2026-12-16T12:05:00.000Z";
      if (action === "restore") doc.archived_at = undefined;
      if (action === "disable") doc.disabled_at = "2026-12-16T12:05:00.000Z";
      if (action === "enable") doc.disabled_at = undefined;
      if (action === "pin") doc.pinned = true;
      if (action === "unpin") doc.pinned = false;
      doc.revision += 1;
      doc.updated_at = "2026-12-16T12:05:00.000Z";
      return clone(doc);
    },
    async supersedeKnowledge(_projectId, documentId, input) {
      calls.push({ method: "supersedeKnowledge", args: [documentId, clone(input)] });
      const source = state.knowledge.find((item) => item.id === documentId);
      if (!source) throw new HubApiError(404, { code: "not_found", message: "Not found" });
      const created = makeKnowledgeDoc({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ec${state.knowledge.length + 1}`,
        stable_key: source.stable_key ?? `doc-${source.id.slice(-6)}`,
        team_id: source.team_id,
        scope: input.scope ?? source.scope,
        role_key: input.role_key === undefined ? source.role_key : input.role_key ?? undefined,
        status: "proposed",
        origin: "proposal",
        title: input.title ?? source.title,
        summary: input.summary === undefined ? source.summary : input.summary ?? undefined,
        body: input.body ?? source.body,
        citations: clone(input.citations ?? source.citations),
        tags: [...(input.tags ?? source.tags ?? [])],
        pinned: false,
        version: source.version + 1,
        supersedes_id: source.id,
        review_after: input.review_after === undefined ? source.review_after : input.review_after ?? undefined,
        revision: 1,
        created_at: "2026-12-16T12:10:00.000Z",
        updated_at: "2026-12-16T12:10:00.000Z",
      });
      state.knowledge = [created, ...state.knowledge];
      return clone(created);
    },
    async compareKnowledge(_projectId, documentId, params) {
      calls.push({ method: "compareKnowledge", args: [documentId, clone(params ?? {})] });
      const to =
        state.knowledge.find((item) => item.id === (params?.to ?? documentId)) ??
        state.knowledge.find((item) => item.id === documentId);
      if (!to) throw new HubApiError(404, { code: "not_found", message: "Not found" });
      const from =
        (params?.from ? state.knowledge.find((item) => item.id === params.from) : undefined) ??
        (to.supersedes_id
          ? state.knowledge.find((item) => item.id === to.supersedes_id)
          : undefined) ??
        state.knowledge.find(
          (item) =>
            item.id !== to.id &&
            item.stable_key === to.stable_key &&
            item.scope === to.scope &&
            item.role_key === to.role_key,
        ) ??
        to;
      const changes: KnowledgeVersionCompareView["changes"] = [];
      const push = (field: string, before: unknown, after: unknown) => {
        if (JSON.stringify(before) !== JSON.stringify(after)) {
          changes.push({ field, before, after });
        }
      };
      push("title", from.title, to.title);
      push("summary", from.summary ?? null, to.summary ?? null);
      push("body", from.body, to.body);
      push("scope", from.scope, to.scope);
      push("role_key", from.role_key ?? null, to.role_key ?? null);
      push("status", from.status, to.status);
      push("tags", from.tags ?? [], to.tags ?? []);
      push("citations", from.citations ?? [], to.citations ?? []);
      return clone({
        document_id: to.id,
        project_id: to.project_id,
        from,
        to,
        changes,
        identical: changes.length === 0,
      });
    },
    async getKnowledgeHistory(_projectId, documentId) {
      calls.push({ method: "getKnowledgeHistory", args: [documentId] });
      const doc = state.knowledge.find((item) => item.id === documentId);
      if (!doc) throw new HubApiError(404, { code: "not_found", message: "Not found" });
      const versions = state.knowledge.filter(
        (item) =>
          item.id === doc.id ||
          (doc.stable_key ? item.stable_key === doc.stable_key : false),
      );
      const history: KnowledgeHistoryView["history"] = versions.map((item, index) => ({
        action: item.status === "proposed" ? "proposed" : "curated",
        status_after: item.status,
        version: item.version,
        actor: { kind: "user", id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99" },
        note: index === versions.length - 1 ? undefined : item.decision_note,
        created_at: item.created_at,
      }));
      return clone({
        document_id: doc.id,
        project_id: doc.project_id,
        stable_key: doc.stable_key,
        scope: doc.scope,
        role_key: doc.role_key,
        versions,
        history,
      });
    },
    async proposeKnowledge(_projectId, input) {
      calls.push({ method: "proposeKnowledge", args: [clone(input)] });
      const created: KnowledgeDocumentView = makeKnowledgeDoc({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ec${state.knowledge.length + 1}`,
        status: "proposed",
        title: input.title,
        summary: input.summary,
        body: input.body,
        scope: input.scope,
        role_key: input.role_key,
        citations: input.citations ?? [],
        content_bytes: input.title.length + input.body.length,
        version: 1,
        revision: 1,
        created_at: "2026-12-15T12:20:00.000Z",
        updated_at: "2026-12-15T12:20:00.000Z",
      });
      state.knowledge = [created, ...state.knowledge];
      return clone(created);
    },
    async approveKnowledge(_projectId, documentId, expectedRevision, note) {
      calls.push({ method: "approveKnowledge", args: [documentId, expectedRevision, note] });
      const doc = state.knowledge.find((item) => item.id === documentId);
      if (!doc) throw new HubApiError(404, { code: "not_found", message: "Not found" });
      if (doc.revision !== expectedRevision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Conflict",
          details: { revision: doc.revision },
        });
      }
      doc.status = "active";
      doc.revision += 1;
      doc.approved_at = "2026-12-15T12:30:00.000Z";
      doc.decision_note = note;
      doc.updated_at = "2026-12-15T12:30:00.000Z";
      return clone(doc);
    },
    async rejectKnowledge(_projectId, documentId, expectedRevision, note) {
      calls.push({ method: "rejectKnowledge", args: [documentId, expectedRevision, note] });
      const doc = state.knowledge.find((item) => item.id === documentId);
      if (!doc) throw new HubApiError(404, { code: "not_found", message: "Not found" });
      if (doc.revision !== expectedRevision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Conflict",
          details: { revision: doc.revision },
        });
      }
      doc.status = "rejected";
      doc.revision += 1;
      doc.rejected_at = "2026-12-15T12:30:00.000Z";
      doc.decision_note = note;
      doc.updated_at = "2026-12-15T12:30:00.000Z";
      return clone(doc);
    },
    async listTeams(projectId) {
      calls.push({ method: "listTeams", args: [projectId] });
      return clone(state.teams);
    },
    async getTeam(projectId, teamId) {
      calls.push({ method: "getTeam", args: [projectId, teamId] });
      const team = state.teams.find((item) => item.id === teamId);
      if (!team) throw new HubApiError(404, { code: "not_found", message: "Team not found." });
      return clone(team);
    },
    async createTeam(projectId, input) {
      calls.push({ method: "createTeam", args: [projectId, clone(input)] });
      const slug =
        input.slug ??
        input.name
          .trim()
          .toLowerCase()
          .replace(/[^a-z0-9]+/g, "-")
          .replace(/^-+|-+$/g, "");
      if (state.teams.some((team) => team.slug === slug || team.name.toLowerCase() === input.name.trim().toLowerCase())) {
        throw new HubApiError(409, { code: "conflict", message: "Team name or slug already exists in this project." });
      }
      const created = makeTeam({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(20 + state.teams.length).padStart(2, "0")}`,
        name: input.name.trim(),
        slug,
        color: (input.color ?? DEFAULT_TEAM_COLOR).toLowerCase(),
        icon: input.icon ?? "code",
        description: input.description,
        preset: input.preset ?? "custom",
        is_default: false,
        revision: 1,
        counts: { agents: 0, active_agents: 0, tasks: 0, roles: 0, boosts: 0 },
        created_at: "2026-12-16T12:00:00.000Z",
        updated_at: "2026-12-16T12:00:00.000Z",
      });
      state.teams = [created, ...state.teams];
      return clone(created);
    },
    async updateTeam(projectId, teamId, input) {
      calls.push({ method: "updateTeam", args: [projectId, teamId, clone(input)] });
      const team = state.teams.find((item) => item.id === teamId);
      if (!team) throw new HubApiError(404, { code: "not_found", message: "Team not found." });
      if (input.expected_revision !== undefined && input.expected_revision !== team.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: team.revision },
        });
      }
      if (input.name !== undefined) team.name = input.name;
      if (input.color !== undefined) team.color = input.color.toLowerCase();
      if (input.icon !== undefined) team.icon = input.icon;
      if (input.description !== undefined) team.description = input.description ?? undefined;
      team.revision += 1;
      team.updated_at = "2026-12-16T12:05:00.000Z";
      return clone(team);
    },
    async deleteTeam(projectId, teamId, confirmation) {
      calls.push({ method: "deleteTeam", args: [projectId, teamId, confirmation] });
      const team = state.teams.find((item) => item.id === teamId);
      if (!team) throw new HubApiError(404, { code: "not_found", message: "Team not found." });
      if (
        confirmation &&
        confirmation.trim() !== team.name
      ) {
        throw new HubApiError(409, { code: "conflict", message: "Team name confirmation does not match." });
      }
      const counts = team.counts;
      if (counts.agents + counts.tasks + counts.roles + counts.boosts > 0) {
        throw new HubApiError(409, { code: "conflict", message: "Team is in use and cannot be deleted." });
      }
      state.teams = state.teams.filter((item) => item.id !== teamId);
    },
    async archiveTeam(projectId, teamId) {
      calls.push({ method: "archiveTeam", args: [projectId, teamId] });
      const team = state.teams.find((item) => item.id === teamId);
      if (!team) throw new HubApiError(404, { code: "not_found", message: "Team not found." });
      if (team.is_default) {
        throw new HubApiError(409, { code: "conflict", message: "Default team cannot be archived." });
      }
      team.archived_at = "2026-12-16T12:10:00.000Z";
      team.revision += 1;
      return clone(team);
    },
    async restoreTeam(projectId, teamId) {
      calls.push({ method: "restoreTeam", args: [projectId, teamId] });
      const team = state.teams.find((item) => item.id === teamId);
      if (!team) throw new HubApiError(404, { code: "not_found", message: "Team not found." });
      team.archived_at = undefined;
      team.revision += 1;
      return clone(team);
    },
    async makeDefaultTeam(projectId, teamId) {
      calls.push({ method: "makeDefaultTeam", args: [projectId, teamId] });
      const team = state.teams.find((item) => item.id === teamId);
      if (!team) throw new HubApiError(404, { code: "not_found", message: "Team not found." });
      if (team.archived_at) {
        throw new HubApiError(409, { code: "conflict", message: "Archived team cannot become the default team." });
      }
      state.teams = state.teams.map((item) => ({
        ...item,
        is_default: item.id === teamId,
        revision: item.is_default !== (item.id === teamId) ? item.revision + 1 : item.revision,
      }));
      return clone(state.teams.find((item) => item.id === teamId) as TeamView);
    },
    async draftRoleAssistant(projectId, input) {
      calls.push({ method: "draftRoleAssistant", args: [projectId, clone(input)] });
      const name = input.name?.trim() || "Custom Role";
      const snake = (value: string) =>
        value
          .trim()
          .toLowerCase()
          .replace(/[^a-z0-9]+/g, "_")
          .replace(/^_+|_+$/g, "") || "custom_role";
      const key = input.key?.trim() || snake(name);
      const brief = input.brief?.trim();
      const result: RoleDraftAssistantView = {
        source: "deterministic_template",
        name,
        key,
        agent_name: snake(name).replace(/_/g, "-"),
        prompt: brief
          ? `You are ${name}. Work only inside the assigned project, follow the task acceptance criteria, verify your changes, and report evidence honestly. Brief: ${brief}`
          : `You are ${name}. Work only inside the assigned project, follow the task acceptance criteria, verify your changes, and report evidence honestly.`,
        permissions: { edit: "ask", shell: "ask", subagent: "deny" },
        ...(input.team_id ? { team_id: input.team_id } : {}),
        requires_human_confirmation: true,
      };
      return clone(result);
    },
    async listRoles(projectId, query) {
      calls.push({ method: "listRoles", args: [projectId, clone(query ?? {})] });
      const teamId = query?.teamId ?? query?.team_id;
      const roleKey = query?.roleKey ?? query?.role_key;
      return clone(
        state.roles.filter((role) => {
          if (role.status !== "active") return false;
          if (teamId && role.team_id !== teamId) return false;
          if (query?.scope === "shared" && role.team_id) return false;
          if (query?.scope === "team" && !role.team_id) return false;
          if (roleKey && role.key !== roleKey) return false;
          return true;
        }),
      );
    },
    async createRole(projectId, input) {
      calls.push({ method: "createRole", args: [projectId, clone(input)] });
      if (state.roles.some((role) => role.key === input.key)) {
        throw new HubApiError(409, { code: "conflict", message: "Role key already exists in this project." });
      }
      const created = makeRole({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(30 + state.roles.length).padStart(2, "0")}`,
        key: input.key,
        name: input.name,
        description: input.description,
        is_system: false,
        team_id: input.team_id,
        team_name: input.team_id
          ? state.teams.find((team) => team.id === input.team_id)?.name
          : undefined,
        agent_name: input.agent_name ?? "",
        model: input.model,
        prompt: input.prompt ?? "",
        permissions: (input.permissions as Record<string, string>) ?? {},
        agent_count: 0,
        revision: 1,
        created_at: "2026-12-16T12:00:00.000Z",
        updated_at: "2026-12-16T12:00:00.000Z",
      });
      state.roles = [created, ...state.roles];
      return clone(created);
    },
    async updateRole(projectId, roleId, input) {
      calls.push({ method: "updateRole", args: [projectId, roleId, clone(input)] });
      const role = state.roles.find((item) => item.id === roleId);
      if (!role) throw new HubApiError(404, { code: "not_found", message: "Role not found." });
      if (input.expected_revision !== undefined && input.expected_revision !== role.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: role.revision },
        });
      }
      if (input.name !== undefined) role.name = input.name;
      if (input.description !== undefined) role.description = input.description ?? undefined;
      if (input.agent_name !== undefined) role.agent_name = input.agent_name;
      if (input.model !== undefined) {
        role.model = input.model ?? undefined;
        role.effective_model = role.model ?? "deepseek/deepseek-flash";
        role.effective_model_source = role.model ? "project_role" : "global_default";
        role.effective_source = role.model ? "project_role" : "global_default";
      }
      if (input.prompt !== undefined) role.prompt = input.prompt;
      if (input.permissions !== undefined) {
        role.permissions = input.permissions as Record<string, string>;
      }
      role.updated_at = "2026-12-16T12:05:00.000Z";
      return clone(role);
    },
    async listAgents(projectId, query) {
      calls.push({ method: "listAgents", args: [projectId, clone(query ?? {})] });
      const teamId = query?.teamId ?? query?.team_id;
      const roleKey = query?.roleKey ?? query?.role_key;
      return clone(
        state.agents.filter((agent) => {
          if (teamId && agent.team_id !== teamId) return false;
          if (roleKey && agent.role_key !== roleKey) return false;
          if (query?.status && agent.status !== query.status) return false;
          return true;
        }),
      );
    },
    async listModelAvailability(projectId, includeResolved = false) {
      calls.push({ method: "listModelAvailability", args: [projectId, includeResolved] });
      return clone(
        state.modelAvailability.filter(
          (item) => includeResolved || item.status === "active",
        ),
      );
    },
    async createAgent(projectId, input) {
      calls.push({ method: "createAgent", args: [projectId, clone(input)] });
      const role = state.roles.find(
        (item) => (input.role_id && item.id === input.role_id) || (input.role_key && item.key === input.role_key),
      );
      if (!role) {
        throw new HubApiError(422, { code: "validation_failed", message: "Role not found." });
      }
      const requestedTeam = input.team_id ?? role.team_id ?? state.teams.find((team) => team.is_default)?.id;
      if (role.team_id && requestedTeam && role.team_id !== requestedTeam) {
        throw new HubApiError(422, {
          code: "validation_failed",
          message: "Role is scoped to a different team.",
          details: { issues: [{ path: "/team_id", message: "Role is scoped to a different team." }] },
        });
      }
      const team = state.teams.find((item) => item.id === requestedTeam);
      if (!team) throw new HubApiError(422, { code: "validation_failed", message: "Team not found." });
      if (team.archived_at) throw new HubApiError(409, { code: "conflict", message: "Team is archived." });
      const activeCount = state.agents.filter((agent) => agent.status === "active").length;
      if (activeCount >= 500) {
        throw new HubApiError(409, { code: "conflict", message: "Project agent capacity reached." });
      }
      const deskIndex =
        input.desk_index ??
        (state.agents.reduce((max, agent) => Math.max(max, agent.desk_index ?? -1), -1) + 1);
      if (state.agents.some((agent) => agent.desk_index === deskIndex)) {
        throw new HubApiError(409, { code: "conflict", message: "Desk is already occupied." });
      }
      const created = makeAgent({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(40 + state.agents.length).padStart(2, "0")}`,
        role_id: role.id,
        role_key: role.key,
        team_id: team.id,
        team_name: team.name,
        name: input.name,
        status: "active",
        desk_index: deskIndex,
        model: input.model,
        effective_model:
          input.model ?? role.effective_model ?? role.model ?? "openai/gpt-5",
        effective_model_source: input.model
          ? "agent"
          : (role.effective_model_source ?? "global_default"),
        effective_source: input.model
          ? "agent"
          : (role.effective_model_source ?? "global_default"),
        avatar: input.avatar,
        config: input.config ?? {},
        revision: 1,
        created_at: "2026-12-16T12:00:00.000Z",
        updated_at: "2026-12-16T12:00:00.000Z",
      });
      state.agents = [created, ...state.agents];
      return clone(created);
    },
    async updateAgent(projectId, agentId, input) {
      calls.push({ method: "updateAgent", args: [projectId, agentId, clone(input)] });
      const agent = state.agents.find((item) => item.id === agentId);
      if (!agent) throw new HubApiError(404, { code: "not_found", message: "Agent not found." });
      if (input.expected_revision !== undefined && input.expected_revision !== agent.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: agent.revision },
        });
      }
      if (input.desk_index !== undefined && input.desk_index !== agent.desk_index) {
        if (state.agents.some((item) => item.id !== agentId && item.desk_index === input.desk_index)) {
          throw new HubApiError(409, { code: "conflict", message: "Desk is already occupied." });
        }
        agent.desk_index = input.desk_index;
      }
      if (input.status === "active" && agent.status !== "active") {
        const activeCount = state.agents.filter((item) => item.id !== agentId && item.status === "active").length;
        if (activeCount >= 500) {
          throw new HubApiError(409, { code: "conflict", message: "Project agent capacity reached." });
        }
      }
      if (input.name !== undefined) agent.name = input.name;
      if (input.role_key !== undefined) {
        const role = state.roles.find((item) => item.key === input.role_key);
        if (role) {
          agent.role_id = role.id;
          agent.role_key = role.key;
        }
      }
      if (input.team_id !== undefined) {
        const team = state.teams.find((item) => item.id === input.team_id);
        if (!team) throw new HubApiError(422, { code: "validation_failed", message: "Team not found." });
        if (team.archived_at) throw new HubApiError(409, { code: "conflict", message: "Team is archived." });
        agent.team_id = team.id;
        agent.team_name = team.name;
      }
      if (input.status !== undefined) agent.status = input.status;
      if (input.model !== undefined) {
        agent.model = input.model ?? undefined;
        if (input.model) {
          agent.effective_model = input.model;
          agent.effective_model_source = "agent";
          agent.effective_source = "agent";
        } else {
          const role = state.roles.find(
            (item) => item.id === agent.role_id || item.key === agent.role_key,
          );
          agent.effective_model = role?.effective_model ?? role?.model ?? "deepseek/deepseek-flash";
          agent.effective_model_source = role?.effective_model_source ?? "global_default";
          agent.effective_source = role?.effective_model_source ?? "global_default";
        }
      }
      if (input.avatar !== undefined) agent.avatar = input.avatar ?? undefined;
      if (input.config !== undefined) agent.config = input.config;
      agent.updated_at = "2026-12-16T12:05:00.000Z";
      return clone(agent);
    },
    async deleteAgent(projectId, agentId) {
      calls.push({ method: "deleteAgent", args: [projectId, agentId] });
      if (!state.agents.some((agent) => agent.id === agentId)) {
        throw new HubApiError(404, { code: "not_found", message: "Agent not found." });
      }
      state.agents = state.agents.filter((agent) => agent.id !== agentId);
    },
    async getQuota() { return { windows: [], phases: [] }; },
    async saveQuota() { throw new Error("Use a quota fixture for writes"); },
    async getBudgets(projectId) {
      calls.push({ method: "getBudgets", args: [projectId] });
      return clone(state.budgets);
    },
    async getBudgetStatus(projectId, taskId) {
      calls.push({ method: "getBudgetStatus", args: [projectId, taskId] });
      return clone(state.budgetStatus);
    },
    async putBudgets(projectId, input) {
      calls.push({ method: "putBudgets", args: [projectId, clone(input)] });
      if (input.expected_revision !== undefined && input.expected_revision !== state.budgets.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: state.budgets.revision },
        });
      }
      const next: BudgetLimitsView = {
        project_id: PROJECT_ID,
        project: {
          ...(input.project_limit_micros !== undefined
            ? input.project_limit_micros !== null
              ? { limit_micros: input.project_limit_micros }
              : {}
            : state.budgets.project),
          ...(input.project_limit_tokens !== undefined
            ? input.project_limit_tokens !== null
              ? { limit_tokens: input.project_limit_tokens }
              : {}
            : state.budgets.project),
        },
        daily: {
          ...(input.daily_limit_micros !== undefined
            ? input.daily_limit_micros !== null
              ? { limit_micros: input.daily_limit_micros }
              : {}
            : state.budgets.daily),
          ...(input.daily_limit_tokens !== undefined
            ? input.daily_limit_tokens !== null
              ? { limit_tokens: input.daily_limit_tokens }
              : {}
            : state.budgets.daily),
        },
        tasks:
          input.task_limits !== undefined
            ? input.task_limits.map((entry) => ({
                task_id: entry.task_id,
                ...(entry.limit_micros !== undefined && entry.limit_micros !== null
                  ? { limit_micros: entry.limit_micros }
                  : {}),
                ...(entry.limit_tokens !== undefined && entry.limit_tokens !== null
                  ? { limit_tokens: entry.limit_tokens }
                  : {}),
              }))
            : state.budgets.tasks,
        revision: state.budgets.revision + 1,
        updated_at: "2026-12-16T12:00:00.000Z",
      };
      state.budgets = next;
      return clone(next);
    },
    async listBoosts(projectId, query) {
      calls.push({ method: "listBoosts", args: [projectId, clone(query ?? {})] });
      return clone(
        state.boosts.filter((boost) => (query?.status ? boost.status === query.status : true)),
      );
    },
    async getBoost(projectId, boostId) {
      calls.push({ method: "getBoost", args: [projectId, boostId] });
      const boost = state.boosts.find((item) => item.id === boostId);
      if (!boost) throw new HubApiError(404, { code: "not_found", message: "Boost not found." });
      return clone(boost);
    },
    async createBoost(projectId, input) {
      calls.push({ method: "createBoost", args: [projectId, clone(input)] });
      const created = makeBoost({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(50 + state.boosts.length).padStart(2, "0")}`,
        team_id: input.team_id,
        kind: input.kind ?? "capacity_slots",
        slots: input.slots,
        reason: input.reason,
        starts_at: input.starts_at,
        expires_at: input.expires_at,
        status: "active",
        effective_slots: input.slots,
        created_at: "2026-12-16T12:00:00.000Z",
        updated_at: "2026-12-16T12:00:00.000Z",
      });
      state.boosts = [created, ...state.boosts];
      return clone(created);
    },
    async revokeBoost(projectId, boostId, reason) {
      calls.push({ method: "revokeBoost", args: [projectId, boostId, reason] });
      const boost = state.boosts.find((item) => item.id === boostId);
      if (!boost) throw new HubApiError(404, { code: "not_found", message: "Boost not found." });
      if (!reason.trim()) {
        throw new HubApiError(422, { code: "validation_failed", message: "Reason is required." });
      }
      boost.status = "revoked";
      boost.effective_slots = 0;
      boost.revoked_at = "2026-12-16T12:05:00.000Z";
      boost.revoke_reason = reason.trim();
      boost.released_at = "2026-12-16T12:05:00.000Z";
      boost.released_reason = "revoked";
      boost.updated_at = "2026-12-16T12:05:00.000Z";
      return clone(boost);
    },
    async listTemporaryAgentBoosts(projectId) {
      calls.push({ method: "listTemporaryAgentBoosts", args: [projectId] });
      const activeAgents = state.temporaryAgentBoosts
        .filter((boost) => boost.status === "active")
        .flatMap((boost) => boost.agents ?? [])
        .filter((agent) => agent.status === "active").length;
      return {
        project_id: projectId,
        active_agents: activeAgents,
        boosts: clone(state.temporaryAgentBoosts),
      };
    },
    async previewTemporaryAgentBoost(projectId, input) {
      calls.push({ method: "previewTemporaryAgentBoost", args: [projectId, clone(input)] });
      const activeTemporary = state.temporaryAgentBoosts
        .filter((boost) => boost.status === "active")
        .reduce((sum, boost) => sum + boost.granted_agents, 0);
      const requested =
        input.mode === "auto"
          ? (input.ceiling ?? 0)
          : (input.roles ?? []).reduce((sum, role) => sum + role.agents, 0);
      const available = Math.max(0, 7 - activeTemporary);
      const granted = Math.min(requested, available, 8);
      const roleMix =
        input.mode === "auto"
          ? granted > 0
            ? [{ role_key: "programmer", agents: granted }]
            : []
          : (() => {
              let remaining = granted;
              const mix: Array<{ role_key: string; agents: number }> = [];
              for (const role of input.roles ?? []) {
                const take = Math.min(role.agents, remaining);
                if (take > 0) mix.push({ role_key: role.role_key, agents: take });
                remaining -= take;
              }
              return mix;
            })();
      const taskIds = input.task_ids ?? [];
      const canStart =
        granted > 0 &&
        (input.mode !== "taskset" ||
          taskIds.length > 0 ||
          input.snapshot_claimable_tasks === true);
      return {
        mode: input.mode,
        requested_agents: requested,
        granted_agents: granted,
        capped_agents: requested - granted,
        capped: granted < requested,
        worker_lane_capacity: 8,
        reviewer_reserved_lanes: 1,
        worker_available_slots: available,
        other_ready_projects: 0,
        project_temporary_remaining: Math.max(0, 8 - activeTemporary),
        active_temporary_agents_in_project: activeTemporary,
        permanent_agents_in_project: 1,
        role_mix: roleMix,
        task_ids: taskIds,
        ...(input.duration_minutes
          ? { expires_at: "2026-12-16T12:30:00.000Z" }
          : {}),
        can_start: canStart,
        ...(granted < requested
          ? { warning: `Capped at ${granted} of ${requested} externalist(s).` }
          : {}),
        ...(canStart ? {} : { error: "The temporary boost cannot start." }),
      };
    },
    async startTemporaryAgentBoost(projectId, input) {
      calls.push({ method: "startTemporaryAgentBoost", args: [projectId, clone(input)] });
      const preview = await api.previewTemporaryAgentBoost(projectId, input);
      if (!preview.can_start) {
        throw new HubApiError(422, {
          code: "validation_failed",
          message: preview.error ?? "The temporary boost could not be started.",
        });
      }
      const agents = preview.role_mix.flatMap((role) =>
        Array.from({ length: role.agents }, (_, index) => ({
          id: `tb-${state.temporaryAgentBoosts.length}-${role.role_key}-${index + 1}`,
          role_key: role.role_key,
          name: `Temporary ${role.role_key} #${index + 1}`,
          status: "active" as const,
          created_at: "2026-12-16T12:00:00.000Z",
        })),
      );
      const boost: TemporaryAgentBoostView = {
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${String(9100 + state.temporaryAgentBoosts.length)}`,
        project_id: projectId,
        mode: input.mode,
        status: "active",
        requested_agents: preview.requested_agents,
        granted_agents: preview.granted_agents,
        ...(input.ceiling ? { ceiling: input.ceiling } : {}),
        roles: preview.role_mix,
        ...(preview.task_ids.length > 0 ? { task_ids: preview.task_ids } : {}),
        ...(preview.warning ? { warning: preview.warning } : {}),
        starts_at: "2026-12-16T12:00:00.000Z",
        ...(preview.expires_at ? { expires_at: preview.expires_at } : {}),
        status_changed_at: "2026-12-16T12:00:00.000Z",
        last_evaluated_at: "2026-12-16T12:00:00.000Z",
        created_at: "2026-12-16T12:00:00.000Z",
        updated_at: "2026-12-16T12:00:00.000Z",
        agents,
      };
      state.temporaryAgentBoosts = [boost, ...state.temporaryAgentBoosts];
      return { boost: clone(boost), preview };
    },
    async stopAllTemporaryAgentBoosts(projectId) {
      calls.push({ method: "stopAllTemporaryAgentBoosts", args: [projectId] });
      let released = 0;
      state.temporaryAgentBoosts = state.temporaryAgentBoosts.map((boost) => {
        if (boost.status !== "active") return boost;
        released += boost.agents?.filter((agent) => agent.status === "active").length ?? 0;
        return {
          ...boost,
          status: "stopped" as const,
          stopped_at: "2026-12-16T12:10:00.000Z",
          status_changed_at: "2026-12-16T12:10:00.000Z",
          updated_at: "2026-12-16T12:10:00.000Z",
          agents: (boost.agents ?? []).map((agent) => ({
            ...agent,
            status: "released" as const,
            released_at: "2026-12-16T12:10:00.000Z",
          })),
        };
      });
      return {
        released_agents: released,
        boosts: clone(state.temporaryAgentBoosts),
      };
    },
    async getSchedule(projectId) {
      calls.push({ method: "getSchedule", args: [projectId] });
      return clone(state.schedule);
    },
    async getReadyWait(projectId) {
      calls.push({ method: "getReadyWait", args: [projectId] });
      if (typeof api.failNext.getReadyWait !== "undefined") {
        const error = api.failNext.getReadyWait;
        delete api.failNext.getReadyWait;
        throw error;
      }
      return clone({ ...state.readyWait, project_id: projectId });
    },
    async resumeProjectQueue(projectId, revision, deadline) {
      calls.push({ method: "resumeProjectQueue", args: [projectId, revision, deadline] });
      const hold = state.readyWait.hold;
      if (projectId !== state.readyWait.project_id || hold?.reason !== "preview_paused" ||
          revision !== hold.preview_revision) {
        throw new HubApiError(409, { code: "revision_conflict" });
      }
      state.readyWait = makeReadyWait({ project_id: projectId, total_ready_count: hold.ready_count });
    },
    async putSchedule(projectId, input) {
      calls.push({ method: "putSchedule", args: [projectId, clone(input)] });
      if (input.expected_revision !== undefined && input.expected_revision !== state.schedule.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: state.schedule.revision },
        });
      }
      const next: ProjectScheduleView = {
        project_id: PROJECT_ID,
        enabled: input.enabled,
        timezone: input.timezone,
        windows: input.windows.map((window) => {
          const days = window.days ?? [];
          const dayMask =
            window.day_mask ?? days.reduce((mask, day) => mask | (1 << (day - 1)), 0);
          return { days: [...days].sort((a, b) => a - b), day_mask: dayMask, start: window.start, end: window.end };
        }),
        finish_in_progress: true,
        manual_override_until: input.manual_override_until ?? undefined,
        is_open_now: !input.enabled || true,
        revision: state.schedule.revision + 1,
        updated_at: "2026-12-16T12:00:00.000Z",
      };
      state.schedule = next;
      return clone(next);
    },
    async listAutonomySchedules(projectId, query) {
      calls.push({ method: "listAutonomySchedules", args: [projectId, clone(query ?? {})] });
      return clone(
        state.autonomySchedules.filter((schedule) => {
          if (query?.state && schedule.state !== query.state) return false;
          if (query?.cadence && schedule.cadence !== query.cadence) return false;
          return true;
        }),
      );
    },
    async createAutonomySchedule(projectId, input) {
      calls.push({ method: "createAutonomySchedule", args: [projectId, clone(input)] });
      if (input.enabled && state.projects.find((project) => project.id === PROJECT_ID)?.review_policy === "full_autonomy") {
        throw new HubApiError(409, {
          code: "conflict",
          message:
            "Autonomy requires human_approval review mode; switch the project review policy to human_approval or cancel this schedule.",
        });
      }
      const created = makeAutonomySchedule({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(60 + state.autonomySchedules.length).padStart(2, "0")}`,
        name: input.name,
        cadence: input.cadence,
        timezone: input.timezone,
        starts_at: input.starts_at,
        local_time: input.local_time,
        days_of_week: input.days_of_week ?? [],
        interval_minutes: input.interval_minutes,
        duration_minutes: input.duration_minutes,
        budget_cap_micros: input.budget_cap_micros,
        max_proposals: input.max_proposals ?? 3,
        ends_at: input.ends_at,
        max_occurrences: input.max_occurrences,
        state: input.enabled ? "enabled" : "draft",
        next_occurrence_at: input.enabled ? input.starts_at : undefined,
        revision: 1,
        created_at: "2026-12-16T12:00:00.000Z",
        updated_at: "2026-12-16T12:00:00.000Z",
      });
      state.autonomySchedules = [created, ...state.autonomySchedules];
      return clone(created);
    },
    async getAutonomySchedule(projectId, scheduleId) {
      calls.push({ method: "getAutonomySchedule", args: [projectId, scheduleId] });
      const schedule = state.autonomySchedules.find((item) => item.id === scheduleId);
      if (!schedule) throw new HubApiError(404, { code: "not_found", message: "Schedule not found." });
      return clone(schedule);
    },
    async updateAutonomySchedule(projectId, scheduleId, input) {
      calls.push({ method: "updateAutonomySchedule", args: [projectId, scheduleId, clone(input)] });
      const schedule = state.autonomySchedules.find((item) => item.id === scheduleId);
      if (!schedule) throw new HubApiError(404, { code: "not_found", message: "Schedule not found." });
      if (input.expected_revision !== undefined && input.expected_revision !== schedule.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: schedule.revision },
        });
      }
      if (schedule.state === "completed" || schedule.state === "cancelled") {
        throw new HubApiError(409, { code: "conflict", message: "Completed or cancelled schedules cannot be edited." });
      }
      if (input.name !== undefined) schedule.name = input.name;
      if (input.timezone !== undefined) schedule.timezone = input.timezone;
      if (input.starts_at !== undefined) schedule.starts_at = input.starts_at;
      if (input.local_time !== undefined) schedule.local_time = input.local_time ?? undefined;
      if (input.days_of_week !== undefined) schedule.days_of_week = [...input.days_of_week];
      if (input.interval_minutes !== undefined) schedule.interval_minutes = input.interval_minutes ?? undefined;
      if (input.duration_minutes !== undefined) schedule.duration_minutes = input.duration_minutes;
      if (input.budget_cap_micros !== undefined) schedule.budget_cap_micros = input.budget_cap_micros;
      if (input.max_proposals !== undefined) schedule.max_proposals = input.max_proposals;
      if (input.ends_at !== undefined) schedule.ends_at = input.ends_at ?? undefined;
      if (input.max_occurrences !== undefined) schedule.max_occurrences = input.max_occurrences ?? undefined;
      schedule.revision += 1;
      schedule.updated_at = "2026-12-16T12:05:00.000Z";
      if (schedule.state === "enabled") schedule.next_occurrence_at = schedule.starts_at;
      return clone(schedule);
    },
    async autonomyScheduleAction(projectId, scheduleId, action, expectedRevision) {
      calls.push({ method: "autonomyScheduleAction", args: [projectId, scheduleId, action, expectedRevision] });
      const schedule = state.autonomySchedules.find((item) => item.id === scheduleId);
      if (!schedule) throw new HubApiError(404, { code: "not_found", message: "Schedule not found." });
      if (expectedRevision !== undefined && expectedRevision !== schedule.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: schedule.revision },
        });
      }
      const policy = state.projects.find((project) => project.id === PROJECT_ID)?.review_policy;
      if (action === "enable") {
        if (schedule.state !== "draft" && schedule.state !== "paused") {
          throw new HubApiError(409, { code: "conflict", message: "Only draft or paused schedules can be enabled." });
        }
        if (policy === "full_autonomy") {
          throw new HubApiError(409, {
            code: "conflict",
            message: "Autonomy requires human_approval review mode; switch the project review policy to human_approval or cancel this schedule.",
          });
        }
        schedule.state = "enabled";
        schedule.next_occurrence_at = schedule.starts_at;
      } else if (action === "resume") {
        if (schedule.state !== "paused") {
          throw new HubApiError(409, { code: "conflict", message: "Only paused schedules can be resumed." });
        }
        if (policy === "full_autonomy") {
          throw new HubApiError(409, {
            code: "conflict",
            message: "Autonomy requires human_approval review mode; switch the project review policy to human_approval or cancel this schedule.",
          });
        }
        schedule.state = "enabled";
        schedule.next_occurrence_at = schedule.starts_at;
      } else if (action === "pause") {
        if (schedule.state !== "enabled") {
          if (schedule.state === "paused") return clone(schedule);
          throw new HubApiError(409, { code: "conflict", message: "Only enabled schedules can be paused." });
        }
        schedule.state = "paused";
        schedule.next_occurrence_at = undefined;
      } else if (action === "cancel") {
        schedule.state = "cancelled";
        schedule.next_occurrence_at = undefined;
      }
      schedule.revision += 1;
      schedule.updated_at = "2026-12-16T12:05:00.000Z";
      return clone(schedule);
    },
    async listAutonomySessions(projectId, query) {
      calls.push({ method: "listAutonomySessions", args: [projectId, clone(query ?? {})] });
      return clone(
        state.autonomySessions
          .filter((session) => {
            if (query?.schedule_id && session.schedule_id !== query.schedule_id) return false;
            if (query?.state && session.state !== query.state) return false;
            return true;
          })
          .slice(0, query?.limit ?? 50),
      );
    },
    async getAutonomySession(projectId, sessionId) {
      calls.push({ method: "getAutonomySession", args: [projectId, sessionId] });
      const session = state.autonomySessions.find((item) => item.id === sessionId);
      if (!session) throw new HubApiError(404, { code: "not_found", message: "Session not found." });
      const page = featurePage(sessionId);
      return clone({
        ...session,
        features: page.items,
        features_next_cursor: page.next_cursor,
      });
    },
    async stopAutonomySession(projectId, sessionId, detail) {
      calls.push({ method: "stopAutonomySession", args: [projectId, sessionId, detail] });
      const session = state.autonomySessions.find((item) => item.id === sessionId);
      if (!session) throw new HubApiError(404, { code: "not_found", message: "Session not found." });
      session.state = "stopped";
      session.stop_reason = "human_stopped";
      session.stop_detail = detail;
      session.ended_at = "2026-12-16T10:20:00.000Z";
      session.updated_at = "2026-12-16T10:20:00.000Z";
      return clone(session);
    },
    async getAutonomyReport(projectId, sessionId, version) {
      calls.push({ method: "getAutonomyReport", args: [projectId, sessionId, version] });
      return clone(findReport(sessionId, version));
    },
    async markAutonomyReportReviewed(projectId, sessionId, note, expectedVersion) {
      calls.push({ method: "markAutonomyReportReviewed", args: [projectId, sessionId, note, expectedVersion] });
      const report = findReport(sessionId);
      if (expectedVersion !== undefined && expectedVersion !== report.version) {
        throw new HubApiError(409, { code: "conflict", message: "Report version changed." });
      }
      if (!report.reviewed_at) {
        report.reviewed_at = "2026-12-16T11:00:00.000Z";
        report.reviewed_by = state.session.account.id;
        report.review_note = note;
      }
      return clone(report);
    },
    async regenerateAutonomyReport(projectId, sessionId) {
      calls.push({ method: "regenerateAutonomyReport", args: [projectId, sessionId] });
      const latest = findReport(sessionId);
      const next: AutonomyReportView = {
        ...clone(latest),
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(20 + latest.version).padStart(2, "0")}`,
        version: latest.version + 1,
        trigger: "on_demand",
        generated_at: "2026-12-16T12:10:00.000Z",
        reviewed_at: undefined,
        reviewed_by: undefined,
        review_note: undefined,
      };
      state.autonomyReports.push(next);
      const session = state.autonomySessions.find((item) => item.id === sessionId);
      if (session) {
        session.report_version = next.version;
        session.report_generated_at = next.generated_at;
      }
      return clone(next);
    },
    async listAutonomySessionFeatures(projectId, sessionId, cursor) {
      calls.push({ method: "listAutonomySessionFeatures", args: [projectId, sessionId, cursor] });
      return clone(featurePage(sessionId, cursor));
    },
    async decideAutonomyFeature(projectId, sessionId, taskId, input) {
      calls.push({
        method: "decideAutonomyFeature",
        args: [projectId, sessionId, taskId, clone(input)],
      });
      const feature = state.autonomyFeatures.find(
        (item) => item.task_id === taskId && item.session_id === sessionId,
      );
      if (!feature) throw new HubApiError(404, { code: "not_found", message: "Feature not found." });
      if (input.decision !== "approve" && !(input.note ?? "").trim()) {
        throw new HubApiError(422, {
          code: "validation_failed",
          message: "Request changes and reject decisions require a note.",
        });
      }
      feature.decision = {
        decision: input.decision,
        actor: "human",
        actor_account_id: state.session.account.id,
        note: input.note,
        review_decision_id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(30 + calls.length).slice(-2)}`,
        task_status:
          input.decision === "approve"
            ? "review"
            : input.decision === "reject"
              ? "blocked"
              : "ready",
        run_status:
          input.decision === "approve"
            ? "running"
            : input.decision === "reject"
              ? "failed"
              : "failed",
        merged: input.decision === "approve",
        merge_command_id:
          input.decision === "approve"
            ? `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(40 + calls.length).slice(-2)}`
            : undefined,
        decided_at: "2026-12-16T12:15:00.000Z",
      };
      feature.status = feature.decision.task_status;
      feature.run_status = feature.decision.run_status;
      feature.can_decide = false;
      feature.can_request_changes = false;
      return clone({
        session_id: sessionId,
        task_id: taskId,
        run_id: input.run_id,
        decision: input.decision,
        note: input.note,
        review_decision_id: feature.decision.review_decision_id,
        task_status: feature.decision.task_status,
        run_status: feature.decision.run_status,
        merged: feature.decision.merged,
        merge_command_id: feature.decision.merge_command_id,
        replayed: false,
        feature,
      });
    },
    async listAutonomyProposals(projectId, query) {
      calls.push({ method: "listAutonomyProposals", args: [projectId, clone(query ?? {})] });
      return clone(
        state.autonomyProposals.filter((proposal) => {
          if (query?.session_id && proposal.session_id !== query.session_id) return false;
          if (query?.state && proposal.state !== query.state) return false;
          return true;
        }),
      );
    },
    async getAutonomyProposal(projectId, proposalId) {
      calls.push({ method: "getAutonomyProposal", args: [projectId, proposalId] });
      const proposal = state.autonomyProposals.find((item) => item.id === proposalId);
      if (!proposal) throw new HubApiError(404, { code: "not_found", message: "Proposal not found." });
      return clone(proposal);
    },
    async approveAutonomyProposal(projectId, proposalId) {
      calls.push({ method: "approveAutonomyProposal", args: [projectId, proposalId] });
      const proposal = state.autonomyProposals.find((item) => item.id === proposalId);
      if (!proposal) throw new HubApiError(404, { code: "not_found", message: "Proposal not found." });
      if (proposal.state === "promoted") return clone(proposal);
      if (proposal.state !== "proposed") {
        throw new HubApiError(409, { code: "conflict", message: "Proposal has already been decided." });
      }
      proposal.state = "promoted";
      proposal.task_id = proposal.task_id ?? `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e${String(80 + calls.length).slice(-2)}`;
      proposal.decided_by = state.session.account.id;
      proposal.decided_at = "2026-12-16T12:00:00.000Z";
      proposal.updated_at = "2026-12-16T12:00:00.000Z";
      return clone(proposal);
    },
    async rejectAutonomyProposal(projectId, proposalId, feedback) {
      calls.push({ method: "rejectAutonomyProposal", args: [projectId, proposalId, feedback] });
      const proposal = state.autonomyProposals.find((item) => item.id === proposalId);
      if (!proposal) throw new HubApiError(404, { code: "not_found", message: "Proposal not found." });
      if (!feedback.trim()) {
        throw new HubApiError(422, { code: "validation_failed", message: "Rejection feedback is required." });
      }
      if (proposal.state !== "proposed") {
        throw new HubApiError(409, { code: "conflict", message: "Proposal has already been decided." });
      }
      proposal.state = "rejected";
      proposal.feedback = feedback.trim();
      proposal.decided_by = state.session.account.id;
      proposal.decided_at = "2026-12-16T12:00:00.000Z";
      proposal.updated_at = "2026-12-16T12:00:00.000Z";
      return clone(proposal);
    },
    async listAutonomyDecisions(projectId) {
      calls.push({ method: "listAutonomyDecisions", args: [projectId] });
      return clone(state.autonomyDecisions);
    },
    async listAuditReports(projectId, query) {
      calls.push({ method: "listAuditReports", args: [projectId, clone(query ?? {})] });
      return clone(
        state.auditReports.filter((report) => {
          if (query?.task_id && report.task_id !== query.task_id) return false;
          if (query?.run_id && report.run_id !== query.run_id) return false;
          if (
            query?.severity &&
            query.severity.length > 0 &&
            !report.findings.some((finding) => query.severity?.includes(finding.severity))
          ) {
            return false;
          }
          return true;
        }),
      );
    },
    async listAuditRequests(projectId, query) {
      calls.push({ method: "listAuditRequests", args: [projectId, clone(query ?? {})] });
      return clone(state.auditRequests.slice(0, query?.limit ?? 200));
    },
    async createAuditRequest(projectId, input) {
      calls.push({ method: "createAuditRequest", args: [projectId, clone(input)] });
      const scope = input.scope ?? "code";
      const scopeLabel = scope === "code" ? "Code" : scope === "docs" ? "Docs" : "All";
      const projectName =
        state.projects.find((project) => project.id === projectId)?.name ?? "Project";
      const created: AuditRequestView = makeAuditRequest({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(20 + state.auditRequests.length).padStart(2, "0")}`,
        project_id: projectId,
        task_id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e${String(50 + state.auditRequests.length).padStart(2, "0")}`,
        title: `Audit: ${scopeLabel} — ${projectName}`,
        scope,
        mode: input.mode ?? "report_only",
        auto_threshold: input.auto_threshold ?? "high",
        auto_max_tasks: input.auto_max_tasks ?? 8,
        budget_micros: input.budget_micros,
        focus_note: input.focus_note?.trim() || undefined,
        created_by: state.session.account.id,
      });
      state.auditRequests = [created, ...state.auditRequests];
      return clone(created);
    },
    async getAuditReport(reportId) {
      calls.push({ method: "getAuditReport", args: [reportId] });
      const report = state.auditReports.find((item) => item.id === reportId);
      if (!report) throw new HubApiError(404, { code: "not_found", message: "Report not found." });
      return clone(report);
    },
    async createRemediationTasks(reportId, input) {
      calls.push({ method: "createRemediationTasks", args: [reportId, clone(input)] });
      const report = state.auditReports.find((item) => item.id === reportId);
      if (!report) throw new HubApiError(404, { code: "not_found", message: "Report not found." });
      let keys: string[];
      if (input.mode === "all") {
        keys = report.findings
          .filter((finding) => (finding.status ?? "open") !== "dismissed")
          .map((finding) => finding.finding_key);
      } else {
        const requested = input.finding_keys ?? [];
        if (requested.length === 0) {
          throw new HubApiError(422, { code: "validation_failed", message: "Select at least one finding." });
        }
        const known = new Set(report.findings.map((finding) => finding.finding_key));
        if (requested.some((key) => !known.has(key))) {
          throw new HubApiError(422, { code: "validation_failed", message: "Unknown finding key." });
        }
        const dismissed = new Set(
          report.findings
            .filter((finding) => (finding.status ?? "open") === "dismissed")
            .map((finding) => finding.finding_key),
        );
        if (requested.some((key) => dismissed.has(key))) {
          throw new HubApiError(422, { code: "validation_failed", message: "Dismissed findings cannot be remediated." });
        }
        keys = requested;
      }
      const links = keys.map((key, index) => ({
        report_id: report.id,
        finding_key: key,
        remediation_task_id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e${String(60 + index).padStart(2, "0")}`,
        created_at: "2026-12-16T12:00:00.000Z",
      }));
      const tasks = keys.map((key, index) =>
        makeTask({
          id: links[index]!.remediation_task_id,
          project_id: report.project_id,
          title: `Remediate audit finding: ${key}`,
          kind: "implementation",
          status: "backlog",
          priority: input.priority ?? 0,
          role_key: input.role_key,
          revision: 1,
        }),
      );
      const existing = new Set(
        report.remediation_links.map((link) => `${link.finding_key}:${link.remediation_task_id}`),
      );
      report.remediation_links = [
        ...report.remediation_links,
        ...links.filter((link) => !existing.has(`${link.finding_key}:${link.remediation_task_id}`)),
      ];
      for (const finding of report.findings) {
        if (keys.includes(finding.finding_key) && (finding.status ?? "open") !== "dismissed") {
          finding.status = "created";
        }
      }
      return clone({ report_id: report.id, links, tasks });
    },
    async dismissAuditFinding(reportId, findingKey, input) {
      calls.push({ method: "dismissAuditFinding", args: [reportId, findingKey, clone(input)] });
      const report = state.auditReports.find((item) => item.id === reportId);
      if (!report) throw new HubApiError(404, { code: "not_found", message: "Report not found." });
      const finding = report.findings.find((item) => item.finding_key === findingKey);
      if (!finding) throw new HubApiError(404, { code: "not_found", message: "Finding not found." });
      if ((finding.status ?? "open") === "created") {
        throw new HubApiError(409, { code: "conflict", message: "Created findings cannot be dismissed." });
      }
      if ((finding.status ?? "open") !== "dismissed") {
        finding.status = "dismissed";
        if (input.reason && input.reason.trim()) finding.dismiss_reason = input.reason.trim();
        finding.dismissed_at = "2026-12-16T12:00:00.000Z";
        finding.dismissed_by = state.session.account.id;
      }
      return clone(report);
    },
    async restoreAuditFinding(reportId, findingKey) {
      calls.push({ method: "restoreAuditFinding", args: [reportId, findingKey] });
      const report = state.auditReports.find((item) => item.id === reportId);
      if (!report) throw new HubApiError(404, { code: "not_found", message: "Report not found." });
      const finding = report.findings.find((item) => item.finding_key === findingKey);
      if (!finding) throw new HubApiError(404, { code: "not_found", message: "Finding not found." });
      if ((finding.status ?? "open") === "created") {
        throw new HubApiError(409, { code: "conflict", message: "Created findings cannot be restored." });
      }
      if ((finding.status ?? "open") === "dismissed") {
        finding.status = "open";
        delete finding.dismiss_reason;
        delete finding.dismissed_at;
        delete finding.dismissed_by;
        finding.restored_at = "2026-12-16T12:00:00.000Z";
        finding.restored_by = state.session.account.id;
      }
      return clone(report);
    },
    async listMemberships(projectId) {
      calls.push({ method: "listMemberships", args: [projectId] });
      return clone(state.memberships);
    },
    async addMembership(projectId, input) {
      calls.push({ method: "addMembership", args: [projectId, clone(input)] });
      if (state.memberships.some((member) => member.account_id === input.account_id)) {
        throw new HubApiError(409, { code: "conflict", message: "Membership already exists." });
      }
      const created = makeMembership({
        account_id: input.account_id,
        role: input.role,
        account: {
          id: input.account_id,
          email: `member-${input.account_id.slice(-4)}@example.test`,
          display_name: "New Member",
          global_role: "member",
          status: "active",
          revision: 1,
          created_at: "2026-12-16T12:00:00.000Z",
          updated_at: "2026-12-16T12:00:00.000Z",
        },
        created_at: "2026-12-16T12:00:00.000Z",
        updated_at: "2026-12-16T12:00:00.000Z",
      });
      state.memberships = [created, ...state.memberships];
      return clone(created);
    },
    async updateMembership(projectId, accountId, role) {
      calls.push({ method: "updateMembership", args: [projectId, accountId, role] });
      const member = state.memberships.find((item) => item.account_id === accountId);
      if (!member) throw new HubApiError(404, { code: "not_found", message: "Membership not found." });
      member.role = role;
      member.updated_at = "2026-12-16T12:05:00.000Z";
      return clone(member);
    },
    async removeMembership(projectId, accountId) {
      calls.push({ method: "removeMembership", args: [projectId, accountId] });
      if (!state.memberships.some((member) => member.account_id === accountId)) {
        throw new HubApiError(404, { code: "not_found", message: "Membership not found." });
      }
      state.memberships = state.memberships.filter((member) => member.account_id !== accountId);
    },
    async listProjectRuns(projectId, query) {
      calls.push({ method: "listProjectRuns", args: [projectId, clone(query ?? {})] });
      const statuses = query?.status;
      const filtered = state.runs.filter((run) => {
        if (statuses && statuses.length > 0 && !statuses.includes(run.status)) return false;
        if (query?.task_id && run.task_id !== query.task_id) return false;
        return true;
      });
      return clone({
        items: filtered,
        has_more: false,
        ...(query?.cursor ? { next_cursor: undefined } : {}),
      });
    },
    async getArtifactMetadata(artifactId) {
      calls.push({ method: "getArtifactMetadata", args: [artifactId] });
      const artifact = state.runDetail.evidence.artifacts.find((item) => item.id === artifactId);
      if (!artifact) throw new HubApiError(404, { code: "not_found", message: "Artifact not found." });
      const metadata: ArtifactMetadataView = {
        ...artifact,
        revision: 1,
        updated_at: artifact.created_at,
        source: "worker",
      };
      return clone(metadata);
    },
    async getArtifactPreviewDescriptor(artifactId) {
      calls.push({ method: "getArtifactPreviewDescriptor", args: [artifactId] });
      const artifact = state.runDetail.evidence.artifacts.find((item) => item.id === artifactId);
      if (!artifact) throw new HubApiError(404, { code: "not_found", message: "Artifact not found." });
      const descriptor: ArtifactPreviewDescriptorView = {
        artifact_id: artifact.id,
        state: "ready",
        content_type: artifact.mime,
        preview_url: `/api/v1/artifacts/${artifact.id}/preview`,
      };
      return clone(descriptor);
    },
    async getMetrics(projectId, query) {
      calls.push({ method: "getMetrics", args: query ? [projectId, clone(query)] : [projectId] });
      return clone(state.metrics);
    },
    async getPreferences(): Promise<PreferencesSnapshot> {
      calls.push({ method: "getPreferences", args: [] });
      if (api.preferencesGetError) throw api.preferencesGetError;
      return {
        preferences: clone(state.preferences),
        etag: `W/"${state.preferences.revision}"`,
      };
    },
    async putPreferences(input, ifMatchRevision): Promise<PreferencesSnapshot> {
      calls.push({ method: "putPreferences", args: [clone(input), ifMatchRevision] });
      api.lastPutPreferencesInput = clone(input);
      api.lastPutPreferencesIfMatch = ifMatchRevision;
      if (api.preferencesPutError) throw api.preferencesPutError;
      if (ifMatchRevision !== undefined && ifMatchRevision !== state.preferences.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: state.preferences.revision },
        });
      }
      const next: AccountPreferencesView = {
        schema_version: 1,
        revision: state.preferences.revision + 1,
        updated_at: "2026-12-15T12:45:00.000Z",
        theme_id: input.theme_id,
        accent_override: input.accent_override ?? undefined,
        density: input.density,
        locale: input.locale,
        layout: input.layout,
        custom_themes: input.custom_themes as ThemeDocument[],
      };
      state.preferences = next;
      return { preferences: clone(next), etag: `W/"${next.revision}"` };
    },
    async listAcceptance() { return []; },
    async repeatAcceptance(taskId, revision) {
      calls.push({ method: "repeatAcceptance", args: [taskId, revision] });
    },
    async listEnvironments(projectId) {
      calls.push({ method: "listEnvironments", args: [projectId] });
      return clone(state.environments.filter((environment) => environment.project_id === projectId));
    },
    async createEnvironment(projectId, input) {
      calls.push({ method: "createEnvironment", args: [projectId, clone(input)] });
      const nowIso = "2026-12-23T10:00:00.000Z";
      const created: EnvironmentView = {
        id: `0193b7a2-5c1e-7f30-9a44-${String(state.environments.length + 1).padStart(12, "0")}`,
        project_id: projectId,
        name: input.name,
        slug: input.slug,
        kind: input.kind,
        order: input.order ?? 100,
        url: input.url ?? null,
        target_branch: input.target_branch ?? null,
        target_tag: input.target_tag ?? null,
        deploy_policy:
          input.deploy_policy ?? (input.kind === "production" ? "approval" : "manual"),
        provider_config: input.provider_config ?? {},
        required_approvals: input.required_approvals ?? 1,
        protected: input.protected ?? input.kind === "production",
        current_deployment_id: null,
        status: input.status ?? "active",
        revision: 1,
        created_at: nowIso,
        updated_at: nowIso,
        last_deployment: null,
      };
      state.environments.push(created);
      return clone(created);
    },
    async updateEnvironment(projectId, environmentId, input) {
      calls.push({ method: "updateEnvironment", args: [projectId, environmentId, clone(input)] });
      const current = state.environments.find(
        (environment) => environment.id === environmentId && environment.project_id === projectId,
      );
      if (!current) throw new HubApiError(404, { code: "not_found", message: "Not found." });
      if (input.expected_revision !== undefined && input.expected_revision !== current.revision) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: current.revision },
        });
      }
      const next: EnvironmentView = {
        ...current,
        name: input.name ?? current.name,
        kind: input.kind ?? current.kind,
        order: input.order ?? current.order,
        url: input.url === undefined ? current.url : input.url,
        target_branch:
          input.target_branch === undefined ? current.target_branch : input.target_branch,
        target_tag: input.target_tag === undefined ? current.target_tag : input.target_tag,
        deploy_policy: input.deploy_policy ?? current.deploy_policy,
        provider_config: input.provider_config ?? current.provider_config,
        required_approvals: input.required_approvals ?? current.required_approvals,
        protected: input.protected ?? current.protected,
        status: input.status ?? current.status,
        revision: current.revision + 1,
      };
      state.environments = state.environments.map((environment) =>
        environment.id === environmentId ? next : environment,
      );
      return clone(next);
    },
    async deleteEnvironment(projectId, environmentId, expectedRevision) {
      calls.push({ method: "deleteEnvironment", args: [projectId, environmentId, expectedRevision] });
      state.environments = state.environments.filter(
        (environment) => !(environment.id === environmentId && environment.project_id === projectId),
      );
    },
    async listEnvironmentDeployments(projectId, environmentId) {
      calls.push({ method: "listEnvironmentDeployments", args: [projectId, environmentId] });
      return clone(state.environmentDeployments[environmentId] ?? []);
    },
    async listEnvironmentEvents(projectId, environmentId) {
      calls.push({ method: "listEnvironmentEvents", args: [projectId, environmentId] });
      return clone(state.environmentEvents[environmentId] ?? []);
    },
    async triggerEnvironmentDeployment(projectId, environmentId, input) {
      calls.push({
        method: "triggerEnvironmentDeployment",
        args: [projectId, environmentId, clone(input)],
      });
      const environment = state.environments.find((item) => item.id === environmentId && item.project_id === projectId);
      if (!environment) throw new HubApiError(404, { code: "not_found", message: "Not found." });
      if (input.expected_revision !== undefined && input.expected_revision !== environment.revision) {
        throw new HubApiError(409, { code: "revision_conflict", details: { revision: environment.revision } });
      }
      const deployment: EnvironmentDeploymentView = {
        id: `0193b7a2-5c1e-7f30-9a44-${String(
          (state.environmentDeployments[environmentId]?.length ?? 0) + 100,
        ).padStart(12, "0")}`,
        project_id: projectId,
        environment_id: environmentId,
        source_type: input.source_type,
        source_ref: input.source_ref ?? null,
        commit_sha: input.commit_sha,
        version_tag: input.version_tag ?? null,
        status: "building",
        requested_by: state.session.account.id,
        approved_by: null,
        reason: input.reason ?? null,
        external_run_url: null,
        error: null,
        idempotency_key: `fake:${environmentId}:${input.commit_sha}`,
        snapshot: {},
        candidate_id: input.candidate_id ?? null,
        task_id: input.task_id ?? null,
        rollback_of_deployment_id: null,
        confirmed_commit_sha: null,
        confirmed_version_tag: null,
        provider_status: "building",
        created_at: "2026-12-23T10:00:00.000Z",
        updated_at: "2026-12-23T10:00:00.000Z",
        started_at: "2026-12-23T10:00:00.000Z",
        finished_at: null,
      };
      state.environmentDeployments[environmentId] = [
        deployment,
        ...(state.environmentDeployments[environmentId] ?? []),
      ];
      state.environments = state.environments.map((item) =>
        item.id === environmentId ? { ...item, last_deployment: deployment } : item,
      );
      return clone(deployment);
    },
    async refreshEnvironmentDeployment(projectId, environmentId, deploymentId) {
      calls.push({ method: "refreshEnvironmentDeployment", args: [projectId, environmentId, deploymentId] });
      const list = state.environmentDeployments[environmentId] ?? [];
      const target = list.find((item) => item.id === deploymentId);
      if (!target) throw new HubApiError(404, { code: "not_found", message: "Not found." });
      const updated: EnvironmentDeploymentView = {
        ...target,
        status: "succeeded",
        confirmed_commit_sha: target.commit_sha,
        confirmed_version_tag: target.version_tag ?? null,
        provider_status: "confirmed_success",
        finished_at: "2026-12-23T10:05:00.000Z",
        updated_at: "2026-12-23T10:05:00.000Z",
      };
      state.environmentDeployments[environmentId] = list.map((item) =>
        item.id === deploymentId ? updated : item,
      );
      state.environments = state.environments.map((item) =>
        item.id === environmentId
          ? { ...item, revision: item.revision + 1,
              current_deployment_id: updated.id, current_deployment: updated, last_deployment: updated }
          : item,
      );
      const targetView = state.productionTargets[environmentId];
      if (targetView) state.productionTargets[environmentId] = {
        ...targetView, previous_succeeded_deployment: targetView.current_deployment, current_deployment: updated,
      };
      return clone(updated);
    },
    async cancelEnvironmentDeployment(projectId, environmentId, deploymentId, reason) {
      calls.push({
        method: "cancelEnvironmentDeployment",
        args: [projectId, environmentId, deploymentId, reason],
      });
      const list = state.environmentDeployments[environmentId] ?? [];
      const target = list.find((item) => item.id === deploymentId);
      if (!target) throw new HubApiError(404, { code: "not_found", message: "Not found." });
      const updated: EnvironmentDeploymentView = {
        ...target,
        status: "cancelled",
        error: reason ?? "Cancelled by user.",
        updated_at: "2026-12-23T10:06:00.000Z",
        finished_at: "2026-12-23T10:06:00.000Z",
      };
      state.environmentDeployments[environmentId] = list.map((item) =>
        item.id === deploymentId ? updated : item,
      );
      state.environments = state.environments.map(item =>
        item.id === environmentId && item.last_deployment?.id === deploymentId
          ? { ...item, last_deployment: updated } : item);
      return clone(updated);
    },
    async rollbackEnvironmentDeployment(projectId, environmentId, input) {
      calls.push({
        method: "rollbackEnvironmentDeployment",
        args: [projectId, environmentId, clone(input)],
      });
      const environment = state.environments.find(
        (item) => item.id === environmentId && item.project_id === projectId,
      );
      if (!environment) {
        throw new HubApiError(404, { code: "not_found", message: "Not found." });
      }
      if (
        input.expected_revision !== undefined &&
        input.expected_revision !== environment.revision
      ) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: environment.revision },
        });
      }
      const list = state.environmentDeployments[environmentId] ?? [];
      const target = list.find((item) => item.id === input.target_deployment_id);
      if (!target) throw new HubApiError(404, { code: "not_found", message: "Not found." });
      const deployment: EnvironmentDeploymentView = {
        ...target,
        id: `0193b7a2-5c1e-7f30-9a44-${String(list.length + 200).padStart(12, "0")}`,
        status: "building",
        reason: input.reason ?? null,
        rollback_of_deployment_id: target.id,
        confirmed_commit_sha: null,
        confirmed_version_tag: null,
        created_at: "2026-12-23T10:07:00.000Z",
        updated_at: "2026-12-23T10:07:00.000Z",
        finished_at: null,
      };
      state.environmentDeployments[environmentId] = [deployment, ...list];
      state.environments = state.environments.map(item =>
        item.id === environmentId ? { ...item, last_deployment: deployment } : item);
      return clone(deployment);
    },
    async listEnvironmentCandidates(projectId) {
      calls.push({ method: "listEnvironmentCandidates", args: [projectId] });
      return clone(state.environmentCandidates.filter((item) => item.project_id === projectId));
    },
    async createEnvironmentCandidate(projectId, input) {
      calls.push({ method: "createEnvironmentCandidate", args: [projectId, clone(input)] });
      const digest = "d".repeat(64);
      const headCommit = "a".repeat(40);
      const base = "0".repeat(40);
      const tasks = input.task_ids.map((task_id, index) => {
        const head = (index + 1).toString(16).padStart(40, "0");
        return { task_id, merge_commit: head, head_commit: head, base_commit: base };
      });
      const candidate: EnvironmentCandidateView = {
        id: `0193b7a2-5c1e-7f30-9a44-${String(state.environmentCandidates.length + 300).padStart(12, "0")}`,
        project_id: projectId,
        environment_id: input.environment_id ?? null,
        name: input.name,
        status: "frozen",
        digest,
        manifest: {
          name: input.name,
          head_commit: headCommit,
          tasks,
          test_summary: input.test_summary,
          digest,
          verified: true,
          selection_contiguous: true,
          tree_sha: "b".repeat(40),
          artifact_digest: `sha256:${"e".repeat(64)}`,
          request_digest: "f".repeat(64),
          base_commit: base,
          verified_ancestors: [base, ...tasks.map(task => task.head_commit)],
        },
        created_by: state.session.account.id,
        created_at: "2026-12-23T10:00:00.000Z",
        frozen_at: "2026-12-23T10:00:00.000Z",
        promoted_deployment_id: null,
      };
      state.environmentCandidates = [candidate, ...state.environmentCandidates];
      return clone(candidate);
    },
    async promoteEnvironmentCandidate(projectId, environmentId, candidateId, input = {}) {
      calls.push({
        method: "promoteEnvironmentCandidate",
        args: [projectId, environmentId, candidateId, clone(input)],
      });
      const candidate = state.environmentCandidates.find((item) => item.id === candidateId);
      if (!candidate) throw new HubApiError(404, { code: "not_found", message: "Not found." });
      const environment = state.environments.find(
        (item) => item.id === environmentId && item.project_id === projectId,
      );
      if (!environment) {
        throw new HubApiError(404, { code: "not_found", message: "Not found." });
      }
      if (candidate.status === "superseded") {
        throw new HubApiError(409, { code: "conflict", message: "Candidate is immutable." });
      }
      const existingList = state.environmentDeployments[environmentId] ?? [];
      if (candidate.status === "promoted" && candidate.promoted_deployment_id) {
        const existing = existingList.find(
          (item) => item.id === candidate.promoted_deployment_id,
        );
        if (
          existing &&
          existing.status !== "failed" &&
          existing.status !== "cancelled" &&
          existing.status !== "rolled_back"
        ) {
          return clone(existing);
        }
      }
      if (
        input.expected_revision !== undefined &&
        input.expected_revision !== environment.revision
      ) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: environment.revision },
        });
      }
      const previousPromotedId = candidate.promoted_deployment_id ?? null;
      const deployment: EnvironmentDeploymentView = {
        id: `0193b7a2-5c1e-7f30-9a44-${String(
          (state.environmentDeployments[environmentId]?.length ?? 0) + 400,
        ).padStart(12, "0")}`,
        project_id: projectId,
        environment_id: environmentId,
        source_type: "candidate",
        source_ref: `candidate:${candidateId}`,
        commit_sha: candidate.manifest.head_commit,
        version_tag: input.version_tag ?? null,
        status: "building",
        requested_by: state.session.account.id,
        approved_by: null,
        reason: input.reason ?? null,
        external_run_url: null,
        error: null,
        idempotency_key:
          previousPromotedId === null
            ? `fake:candidate:${candidateId}:${input.version_tag ?? ""}`
            : `fake:candidate:${candidateId}:${input.version_tag ?? ""}:fresh:${existingList.length + 1}`,
        snapshot: {},
        candidate_id: candidateId,
        task_id: null,
        rollback_of_deployment_id: null,
        confirmed_commit_sha: null,
        confirmed_version_tag: null,
        provider_status: "building",
        created_at: "2026-12-23T10:00:00.000Z",
        updated_at: "2026-12-23T10:00:00.000Z",
        started_at: "2026-12-23T10:00:00.000Z",
        finished_at: null,
      };
      state.environmentDeployments[environmentId] = [deployment, ...existingList];
      state.environments = state.environments.map(item =>
        item.id === environmentId ? { ...item, last_deployment: deployment } : item);
      state.providerDispatches[environmentId] =
        (state.providerDispatches[environmentId] ?? 0) + 1;
      state.environmentCandidates = state.environmentCandidates.map((item) =>
        item.id === candidateId
          ? { ...item, status: "promoted", promoted_deployment_id: deployment.id }
          : item,
      );
      return clone(deployment);
    },
    async getProductionTarget(projectId, environmentId) {
      calls.push({ method: "getProductionTarget", args: [projectId, environmentId] });
      const provided = state.productionTargets[environmentId];
      if (provided) return clone(provided);
      const all = Object.values(state.environmentDeployments).flat();
      const succeeded = all
        .filter((deployment) => deployment.status === "succeeded")
        .sort((left, right) => right.updated_at.localeCompare(left.updated_at));
      const environment = state.environments.find((item) => item.id === environmentId);
      const current = environment?.current_deployment_id
        ? all.find((deployment) => deployment.id === environment?.current_deployment_id) ?? null
        : null;
      return clone({
        environment_id: environmentId,
        project_id: projectId,
        latest_stable_beta: succeeded.find(row => row.environment_id !== environmentId && row.source_type === "candidate") ?? null,
        current_deployment: current,
        previous_succeeded_deployment:
          succeeded.find((deployment) => deployment.environment_id === environmentId && deployment.id !== current?.id) ?? null,
        requires_approval: environment?.deploy_policy === "approval",
      });
    },
    async deployProduction(projectId, environmentId, input) {
      calls.push({ method: "deployProduction", args: [projectId, environmentId, clone(input)] });
      const environment = state.environments.find(
        (item) => item.id === environmentId && item.project_id === projectId,
      );
      if (!environment) {
        throw new HubApiError(404, { code: "not_found", message: "Not found." });
      }
      if (
        input.expected_revision !== undefined &&
        input.expected_revision !== environment.revision
      ) {
        throw new HubApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: environment.revision },
        });
      }
      const all = Object.values(state.environmentDeployments).flat();
      const beta = all.find((deployment) => deployment.id === input.beta_deployment_id);
      if (!beta) throw new HubApiError(404, { code: "not_found", message: "Not found." });
      const list = state.environmentDeployments[environmentId] ?? [];
      const open = list.find(row => row.status === "queued" && row.snapshot.beta_deployment_id === beta.id);
      if (open && (open.approved_by === state.session.account.id || open.requested_by === state.session.account.id)) {
        throw new HubApiError(409, { code: "conflict" });
      }
      const count = open ? Number(open.snapshot.approval_count) + 1 : 1;
      const pending = count < environment.required_approvals;
      const deployment: EnvironmentDeploymentView = {
        ...beta,
        id: open?.id ?? `0193b7a2-5c1e-7f30-9a44-${String(list.length + 500).padStart(12, "0")}`,
        project_id: projectId,
        environment_id: environmentId,
        source_type: "tag",
        source_ref: `beta:${beta.id}`,
        rollback_of_deployment_id: null,
        version_tag: beta.version_tag ?? `production-${beta.commit_sha.slice(0, 12)}`,
        snapshot: {
          environment_id: environmentId, environment_kind: "production", environment_revision: environment.revision,
          beta_environment_id: beta.environment_id, beta_deployment_id: beta.id,
          beta_commit_sha: beta.commit_sha, beta_version_tag: beta.version_tag ?? null,
          approval_pending: pending, required_approvals: environment.required_approvals, approval_count: count,
        },
        status: pending ? "queued" : "building",
        provider_status: pending ? null : "building",
        requested_by: open?.requested_by ?? state.session.account.id,
        approved_by: state.session.account.id,
        reason: open?.reason ?? input.reason,
        confirmed_commit_sha: null,
        confirmed_version_tag: null,
        created_at: "2026-12-23T10:00:00.000Z",
        updated_at: "2026-12-23T10:00:00.000Z",
        finished_at: null,
      };
      state.environmentDeployments[environmentId] = [deployment, ...list.filter(row => row.id !== deployment.id)];
      state.environments = state.environments.map(item =>
        item.id === environmentId ? { ...item, last_deployment: deployment } : item);
      if (!pending) state.providerDispatches[environmentId] = (state.providerDispatches[environmentId] ?? 0) + 1;
      return clone(deployment);
    },
    async getTaskDeployments(taskId) {
      calls.push({ method: "getTaskDeployments", args: [taskId] });
      const provided = state.taskDeployments[taskId];
      if (provided) return clone(provided);
      return clone({
        task_id: taskId,
        project_id: state.task.project_id,
        task_status: state.task.status,
        deployed: false,
        deployments: [],
        checkout_sync_needs_attention: false,
        checkout_sync_message: null,
        checkout_sync_status: null,
      });
    },
  };
  return api;
}

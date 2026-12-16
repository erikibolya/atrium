import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  HubApiError,
  type AccountPreferencesView,
  type BoardQueryParams,
  type BoardSnapshotView,
  type HubApi,
  type KnowledgeDocumentView,
  type KnowledgeStatus,
  type PreferencesSnapshot,
  type ProjectMetricsView,
  type ProjectView,
  type RunDetailView,
  type RunEventView,
  type RunView,
  type SessionView,
  type TaskFeedbackView,
  type TaskView,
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

export const PROJECT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
export const TASK_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e44";
export const GOAL_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e40";
export const RUN_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e70";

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
    started_at: "2026-12-15T12:00:00.000Z",
    finished_at: "2026-12-15T12:02:30.000Z",
    created_at: "2026-12-15T11:59:00.000Z",
    updated_at: "2026-12-15T12:02:30.000Z",
    revision: 3,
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
    content_bytes: 82,
    version: 2,
    revision: 2,
    created_at: "2026-12-14T10:00:00.000Z",
    updated_at: "2026-12-14T11:00:00.000Z",
    ...overrides,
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
  task: TaskView;
  feedback: TaskFeedbackView;
  runs: RunView[];
  runDetail: RunDetailView;
  runEvents: RunEventView[];
  knowledge: KnowledgeDocumentView[];
  metrics: ProjectMetricsView;
  preferences: AccountPreferencesView;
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

export function createFakeHubApi(options: FakeOptions = {}): FakeHubApi {
  const state: FakeState = {
    session: options.state?.session ?? makeSession(),
    projects: options.state?.projects ?? [makeProject()],
    board: options.state?.board ?? loadBoardFixture(),
    task: options.state?.task ?? makeTask(),
    feedback: options.state?.feedback ?? makeFeedback(),
    runs: options.state?.runs ?? [makeRun()],
    runDetail: options.state?.runDetail ?? makeRunDetail(),
    runEvents: options.state?.runEvents ?? makeRunEvents(),
    knowledge: options.state?.knowledge ?? [makeKnowledgeDoc()],
    metrics: options.state?.metrics ?? makeMetrics(),
    preferences: options.state?.preferences ?? makePreferences(),
  };
  const originalBoard = clone(state.board);
  const calls: Array<{ method: string; args: unknown[] }> = [];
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
        revision: 1,
      });
      state.projects = [created, ...state.projects];
      return clone(created);
    },
    async archiveProject(projectId, expectedRevision) {
      calls.push({ method: "archiveProject", args: [projectId, expectedRevision] });
      const project = state.projects.find((item) => item.id === projectId);
      if (!project) throw new HubApiError(404, { code: "not_found", message: "Project not found." });
      project.status = "archived";
      project.archived_at = "2026-12-15T13:00:00.000Z";
      project.revision += 1;
      return clone(project);
    },
    async getBoard(projectId: string, query: BoardQueryParams) {
      calls.push({ method: "getBoard", args: [projectId, clone(query)] });
      api.boardCallCount += 1;
      // Calls without an explicit `expanded` query return the contract fixture verbatim
      // (consumed directly by tests); explicit expanded arrays apply server expansion.
      let base = clone(originalBoard);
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
    async getTask(taskId) {
      calls.push({ method: "getTask", args: [taskId] });
      return clone(state.task);
    },
    async getTaskFeedback(taskId) {
      calls.push({ method: "getTaskFeedback", args: [taskId] });
      return clone({
        ...state.feedback,
        task_status: state.task.status,
        task_revision: state.task.revision,
        retry_guidance: state.task.retry_guidance,
      });
    },
    async listTaskRuns(taskId) {
      calls.push({ method: "listTaskRuns", args: [taskId] });
      return clone(state.runs.map((run) => ({ ...run, task_id: taskId })));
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
      state.task = { ...state.task, status: "ready", revision: state.task.revision + 1 };
      return clone({ task: state.task });
    },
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
      const children = input.children.map((child, index) => ({
        key: `child-${index + 1}`,
        task: makeTask({
          id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(index + 1).padStart(2, "0")}`,
          title: child.title,
          status: "backlog",
          parent_id: taskId,
          revision: 1,
        }),
      }));
      state.task = { ...state.task, revision: state.task.revision + 1 };
      return clone({
        parent: { ...state.task, status: "backlog" },
        parent_derived_status: "backlog",
        children,
      });
    },
    async submitReview(runId, input) {
      calls.push({ method: "submitReview", args: [runId, clone(input)] });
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
    async cancelRun(runId, reason) {
      calls.push({ method: "cancelRun", args: [runId, reason] });
      state.runDetail = {
        ...state.runDetail,
        run: { ...state.runDetail.run, status: "cancelled" },
      };
      return clone({ run: state.runDetail.run });
    },
    async listKnowledge(_projectId, statuses: KnowledgeStatus[]) {
      calls.push({ method: "listKnowledge", args: [statuses] });
      return clone(state.knowledge.filter((doc) => statuses.includes(doc.status)));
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
    async getMetrics(projectId) {
      calls.push({ method: "getMetrics", args: [projectId] });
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
  };
  return api;
}

import type {
  OpsAccountSessionsRevokeResponse,
  OpsActionCall,
  OpsAgentTokenRevokeResponse,
  OpsApi,
  OpsBackupVerifyResponse,
  OpsLoopActionKind,
  OpsLoopActionResponse,
  OpsLoopListView,
  OpsPatRevokeResponse,
  OpsRestoreDrillPlanResponse,
  OpsRunActionResponse,
  OpsSessionRevokeResponse,
  OpsWorkerRevokeResponse,
} from "../src/lib/types";
import {
  NOW,
  createFakeApi,
  fixtureStorage,
  type FakeApiCall,
  type FakeOpsApi,
} from "./fakes";

export const PROJECT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20";
export const ACCOUNT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01";
export const WORKER_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10";
export const RUN_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e50";
export const PAT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e70";
export const AGENT_TOKEN_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e71";
export const SESSION_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e80";

export function actionCall<T>(
  data: T,
  options: { idempotentReplay?: boolean; requestId?: string } = {},
): OpsActionCall<T> {
  return {
    data,
    idempotentReplay: options.idempotentReplay ?? false,
    ...(options.requestId ? { requestId: options.requestId } : {}),
  };
}

export function fixtureLoops(): OpsLoopListView {
  return {
    server_time: NOW,
    items: [
      {
        project_id: PROJECT_ID,
        project_name: "P702 Project",
        project_status: "active",
        state: "active",
        counts: { queued: 3, ready: 2, running: 1, blocked: 1 },
        revision: 3,
        updated_at: NOW,
      },
      {
        project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e21",
        project_name: "Archived Project",
        project_status: "archived",
        state: "paused",
        counts: { queued: 0, ready: 0, running: 0, blocked: 0 },
        revision: 1,
        updated_at: NOW,
      },
    ],
    has_more: false,
  };
}

const LOOP_TARGET_STATE: Record<OpsLoopActionKind, OpsLoopActionResponse["state"]> = {
  pause: "paused",
  resume: "active",
  drain: "draining",
};

export function fixtureLoopActionResponse(
  projectId: string,
  action: OpsLoopActionKind,
  overrides: Partial<OpsLoopActionResponse> = {},
): OpsLoopActionResponse {
  return {
    project_id: projectId,
    action,
    state: LOOP_TARGET_STATE[action],
    counts: { queued: 3, ready: 2, running: 1, blocked: 1 },
    revision: 4,
    updated_at: NOW,
    replayed: false,
    ...overrides,
  };
}

export function fixtureRunActionResponse(
  runId: string,
  action: "recover" | "retry",
  overrides: Partial<OpsRunActionResponse> = {},
): OpsRunActionResponse {
  return {
    run_id: runId,
    task_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30",
    project_id: PROJECT_ID,
    action,
    run_status: "failed",
    failure_reason: action === "recover" ? "lease_expired" : "timeout",
    task_status: "ready",
    attempts_used: 1,
    infra_attempts: 1,
    new_command_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
    replayed: false,
    ...overrides,
  };
}

export function fixtureWorkerRevokeResponse(
  workerId: string,
  overrides: Partial<OpsWorkerRevokeResponse> = {},
): OpsWorkerRevokeResponse {
  return {
    worker_id: workerId,
    revoked_at: NOW,
    status: "offline",
    revoked_agent_tokens: 2,
    active_leases: 1,
    replayed: false,
    ...overrides,
  };
}

export function fixturePatRevokeResponse(
  tokenId: string,
  overrides: Partial<OpsPatRevokeResponse> = {},
): OpsPatRevokeResponse {
  return {
    token_id: tokenId,
    account_id: ACCOUNT_ID,
    revoked_at: NOW,
    replayed: false,
    ...overrides,
  };
}

export function fixtureAgentTokenRevokeResponse(
  tokenId: string,
  overrides: Partial<OpsAgentTokenRevokeResponse> = {},
): OpsAgentTokenRevokeResponse {
  return {
    token_id: tokenId,
    worker_id: WORKER_ID,
    revoked_at: NOW,
    replayed: false,
    ...overrides,
  };
}

export function fixtureSessionRevokeResponse(
  sessionId: string,
  overrides: Partial<OpsSessionRevokeResponse> = {},
): OpsSessionRevokeResponse {
  return {
    session_id: sessionId,
    account_id: ACCOUNT_ID,
    revoked_at: NOW,
    revoked_current_session: false,
    replayed: false,
    ...overrides,
  };
}

export function fixtureAccountSessionsRevokeResponse(
  accountId: string,
  overrides: Partial<OpsAccountSessionsRevokeResponse> = {},
): OpsAccountSessionsRevokeResponse {
  return {
    account_id: accountId,
    revoked_count: 2,
    includes_current_session: false,
    replayed: false,
    ...overrides,
  };
}

export function fixtureBackupVerifyResponse(
  overrides: Partial<OpsBackupVerifyResponse> = {},
): OpsBackupVerifyResponse {
  return {
    verified_at: NOW,
    healthy: true,
    metadata_digest: "abcdef0123456789",
    report: fixtureStorage().backup_verification,
    replayed: false,
    ...overrides,
  };
}

export function fixtureRestoreDrillPlanResponse(
  overrides: Partial<OpsRestoreDrillPlanResponse> = {},
): OpsRestoreDrillPlanResponse {
  return {
    plan: {
      plan_version: 1,
      requires_owner_approval: true,
      uses_disposable_database_and_artifact_root: true,
      steps: ["Drain claims.", "Create a clean disposable database."],
      cli_command_template:
        "atrium-cli ops backup restore-drill --backup-dir <BACKUP_DIR> --admin-database-url-env <TEMP_DB_ADMIN_URL_ENV>",
      verification_checks: ["manifest_valid", "core_table_counts"],
    },
    replayed: false,
    ...overrides,
  };
}

type AnyFn = (...args: unknown[]) => unknown;

const ACTION_METHODS = [
  "getLoops",
  "pauseLoop",
  "resumeLoop",
  "drainLoop",
  "recoverRun",
  "retryRun",
  "revokeWorker",
  "revokePat",
  "revokeAgentToken",
  "revokeSession",
  "revokeAccountSessions",
  "verifyBackup",
  "restoreDrillPlan",
] as const;

const actionDefaults: Record<string, AnyFn> = {
  getLoops: async () => fixtureLoops(),
  pauseLoop: async (projectId: unknown) =>
    actionCall(fixtureLoopActionResponse(String(projectId), "pause")),
  resumeLoop: async (projectId: unknown) =>
    actionCall(fixtureLoopActionResponse(String(projectId), "resume")),
  drainLoop: async (projectId: unknown) =>
    actionCall(fixtureLoopActionResponse(String(projectId), "drain")),
  recoverRun: async (runId: unknown) =>
    actionCall(fixtureRunActionResponse(String(runId), "recover")),
  retryRun: async (runId: unknown) =>
    actionCall(fixtureRunActionResponse(String(runId), "retry")),
  revokeWorker: async (workerId: unknown) =>
    actionCall(fixtureWorkerRevokeResponse(String(workerId))),
  revokePat: async (tokenId: unknown) =>
    actionCall(fixturePatRevokeResponse(String(tokenId))),
  revokeAgentToken: async (tokenId: unknown) =>
    actionCall(fixtureAgentTokenRevokeResponse(String(tokenId))),
  revokeSession: async (sessionId: unknown) =>
    actionCall(fixtureSessionRevokeResponse(String(sessionId))),
  revokeAccountSessions: async (accountId: unknown) =>
    actionCall(fixtureAccountSessionsRevokeResponse(String(accountId))),
  verifyBackup: async () => actionCall(fixtureBackupVerifyResponse()),
  restoreDrillPlan: async () => actionCall(fixtureRestoreDrillPlanResponse()),
};

/** Fake Ops API including the 13 P7-03 action methods, recording every call in `calls`. */
export function createActionApi(overrides: Partial<OpsApi> = {}): FakeOpsApi {
  const base = createFakeApi(overrides);
  const overrideMap = overrides as Record<string, unknown>;
  for (const method of ACTION_METHODS) {
    const override = overrideMap[method];
    const implementation =
      typeof override === "function" ? (override as AnyFn) : actionDefaults[method]!;
    (base as unknown as Record<string, unknown>)[method] = (...args: unknown[]) => {
      const call: FakeApiCall = { method, args };
      base.calls.push(call);
      return implementation(...args);
    };
  }
  return base;
}

export function actionCalls(api: FakeOpsApi, method: string): FakeApiCall[] {
  return api.calls.filter((call) => call.method === method);
}

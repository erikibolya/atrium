import { describe, expect, it, vi } from "vitest";
import {
  OpsApiError,
  createFetchTransport,
  createOpsApi,
  generateIdempotencyKey,
} from "../src/lib/api";
import { deriveOpsPermissions } from "../src/lib/permissions";
import type { OpsTransport, OpsTransportRequest } from "../src/lib/types";
import {
  OPS_ACTION_NOTE_MAX_CHARS,
  OPS_ACTION_REASON_CODES,
  hasControlChars,
  noteCharCount,
  validateActionNote,
} from "../src/features/actions/reason-codes";
import {
  makeAdminSession,
  makeMemberSession,
  makePatSession,
} from "./fakes";

function assertIdempotencyKey(value: unknown): void {
  expect(typeof value).toBe("string");
  const key = String(value);
  expect(key.length).toBeGreaterThan(0);
  expect(key.length).toBeLessThanOrEqual(200);
  expect(/[\u0000-\u001f\u007f-\u009f]/.test(key)).toBe(false);
}

describe("P7-03 Ops actions API client", () => {
  it("maps every action endpoint with JSON body, headers, generated Idempotency-Key and encoding", async () => {
    const requests: OpsTransportRequest[] = [];
    const transport: OpsTransport = async (request) => {
      requests.push(request);
      return { ok: true, status: 200, body: { echoed: true } };
    };
    const api = createOpsApi(transport);

    await api.getLoops({ limit: 10, cursor: "cursor-1" });
    expect(requests[0]).toMatchObject({
      method: "GET",
      path: "/api/v1/ops/loops",
      query: { limit: 10, cursor: "cursor-1" },
    });
    expect(requests[0]?.headers?.["Idempotency-Key"]).toBeUndefined();

    await api.pauseLoop(
      "project-1",
      { reason_code: "maintenance", note: "planned window", expected_revision: 3 },
      { idempotencyKey: "explicit-key-1", csrfToken: "TEST_CSRF_TOKEN" },
    );
    expect(requests[1]).toMatchObject({
      method: "POST",
      path: "/api/v1/ops/actions/loops/project-1/pause",
      headers: {
        Accept: "application/json",
        "Content-Type": "application/json",
        "Idempotency-Key": "explicit-key-1",
        "X-CSRF-Token": "TEST_CSRF_TOKEN",
      },
      body: {
        reason_code: "maintenance",
        note: "planned window",
        expected_revision: 3,
      },
    });

    const allCalls: Array<{
      run: () => Promise<unknown>;
      path: string;
      body: Record<string, unknown>;
    }> = [
      {
        run: () => api.resumeLoop("project-1", { reason_code: "deploy" }),
        path: "/api/v1/ops/actions/loops/project-1/resume",
        body: { reason_code: "deploy" },
      },
      {
        run: () => api.drainLoop("project-1", { reason_code: "deploy", note: "drain" }),
        path: "/api/v1/ops/actions/loops/project-1/drain",
        body: { reason_code: "deploy", note: "drain" },
      },
      {
        run: () => api.recoverRun("run-1", { reason_code: "stuck_lease" }),
        path: "/api/v1/ops/actions/runs/run-1/recover",
        body: { reason_code: "stuck_lease" },
      },
      {
        run: () =>
          api.retryRun("run-1", {
            reason_code: "incident",
            note: "retry",
            expected_run_revision: 2,
          }),
        path: "/api/v1/ops/actions/runs/run-1/retry",
        body: { reason_code: "incident", note: "retry", expected_run_revision: 2 },
      },
      {
        run: () => api.revokeWorker("worker-1", { reason_code: "worker_compromised" }),
        path: "/api/v1/ops/actions/workers/worker-1/revoke",
        body: { reason_code: "worker_compromised" },
      },
      {
        run: () =>
          api.updateWorkerCapacity("worker-1", {
            reason_code: "maintenance",
            capacity_override: 2,
            build_capacity_override: null,
          }),
        path: "/api/v1/ops/actions/workers/worker-1/capacity",
        body: {
          reason_code: "maintenance",
          capacity_override: 2,
          build_capacity_override: null,
        },
      },
      {
        run: () => api.revokePat("token/with space", { reason_code: "token_leak" }),
        path: "/api/v1/ops/actions/pat-tokens/token%2Fwith%20space/revoke",
        body: { reason_code: "token_leak" },
      },
      {
        run: () => api.revokeAgentToken("agent-1", { reason_code: "token_leak" }),
        path: "/api/v1/ops/actions/agent-tokens/agent-1/revoke",
        body: { reason_code: "token_leak" },
      },
      {
        run: () => api.revokeSession("session-1", { reason_code: "session_risk" }),
        path: "/api/v1/ops/actions/sessions/session-1/revoke",
        body: { reason_code: "session_risk" },
      },
      {
        run: () =>
          api.revokeAccountSessions("account-1", {
            reason_code: "session_risk",
            note: "suspicious",
          }),
        path: "/api/v1/ops/actions/accounts/account-1/sessions/revoke",
        body: { reason_code: "session_risk", note: "suspicious" },
      },
      {
        run: () => api.verifyBackup({ reason_code: "backup_restore" }),
        path: "/api/v1/ops/actions/backup/verify",
        body: { reason_code: "backup_restore" },
      },
      {
        run: () => api.restoreDrillPlan({ reason_code: "backup_restore" }),
        path: "/api/v1/ops/actions/backup/restore-drill-plan",
        body: { reason_code: "backup_restore" },
      },
    ];

    for (const call of allCalls) {
      const before = requests.length;
      const result = await call.run();
      expect(result).toMatchObject({ data: { echoed: true }, idempotentReplay: false });
      const request = requests[before];
      expect(request).toMatchObject({
        method: "POST",
        path: call.path,
        body: call.body,
      });
      expect(request?.headers?.["Accept"]).toBe("application/json");
      expect(request?.headers?.["Content-Type"]).toBe("application/json");
      expect(request?.headers?.["X-CSRF-Token"]).toBeUndefined();
      assertIdempotencyKey(request?.headers?.["Idempotency-Key"]);
    }

    const generatedKeys = requests
      .slice(2)
      .map((request) => request.headers?.["Idempotency-Key"]);
    expect(new Set(generatedKeys).size).toBe(generatedKeys.length);
  });

  it("parses idempotency replay headers case-insensitively and surfaces request ids", async () => {
    let index = 0;
    const transport: OpsTransport = async () => {
      index += 1;
      if (index === 1) {
        const headers: Record<string, string> = {
          "x-atrium-idempotent-replay": "true",
          "X-Request-Id": "resp-req-7",
        };
        return {
          ok: true,
          status: 200,
          headers,
          body: { healthy: true, metadata_digest: "abc", verified_at: "t", report: {}, replayed: false },
        };
      }
      const headers: Record<string, string> = { "X-Atrium-Idempotent-Replay": "false" };
      return {
        ok: true,
        status: 200,
        headers,
        body: { healthy: true, metadata_digest: "abc", verified_at: "t", report: {}, replayed: false },
      };
    };
    const api = createOpsApi(transport);
    const first = await api.verifyBackup(
      { reason_code: "backup_restore" },
      { idempotencyKey: "key-1" },
    );
    expect(first.idempotentReplay).toBe(true);
    expect(first.requestId).toBe("resp-req-7");
    expect(first.data).toMatchObject({ metadata_digest: "abc" });

    const second = await api.verifyBackup(
      { reason_code: "backup_restore" },
      { idempotencyKey: "key-2" },
    );
    expect(second.idempotentReplay).toBe(false);
    expect(second.requestId).toBeUndefined();
  });

  it("uses cookie+CSRF for session mutations and in-memory bearer PAT without CSRF", async () => {
    const fetchImpl = vi.fn(async (_input: RequestInfo | URL, _init?: RequestInit) =>
      new Response(JSON.stringify({ state: "paused", replayed: false }), {
        status: 200,
        headers: {
          "content-type": "application/json",
          "x-atrium-idempotent-replay": "true",
          "x-request-id": "req-http-1",
        },
      }),
    );
    let credentials: { csrfToken?: string; bearerToken?: string } = {
      csrfToken: "TEST_CSRF_VALUE",
    };
    const transport = createFetchTransport({
      fetchImpl: fetchImpl as unknown as typeof fetch,
      auth: () => credentials,
    });
    const api = createOpsApi(transport);

    const cookieResult = await api.pauseLoop(
      "proj-1",
      { reason_code: "maintenance", note: "window" },
      { idempotencyKey: "key-cookie-1" },
    );
    expect(cookieResult.idempotentReplay).toBe(true);
    expect(cookieResult.requestId).toBe("req-http-1");
    expect(cookieResult.data).toMatchObject({ state: "paused" });

    const cookieInput = fetchImpl.mock.calls[0]?.[0];
    const cookieInit = (fetchImpl.mock.calls[0]?.[1] ?? {}) as RequestInit;
    expect(cookieInput).toBe("/api/v1/ops/actions/loops/proj-1/pause");
    expect(cookieInit.method).toBe("POST");
    expect(cookieInit.credentials).toBe("include");
    const cookieHeaders = cookieInit.headers as Record<string, string>;
    expect(cookieHeaders["X-CSRF-Token"]).toBe("TEST_CSRF_VALUE");
    expect(cookieHeaders["Idempotency-Key"]).toBe("key-cookie-1");
    expect(cookieHeaders["Content-Type"]).toBe("application/json");
    expect(cookieHeaders.Authorization).toBeUndefined();
    expect(JSON.parse(String(cookieInit.body))).toEqual({
      reason_code: "maintenance",
      note: "window",
    });

    credentials = { bearerToken: "atr_pat_TEST_ops_action" };
    await api.revokeWorker(
      "worker-1",
      { reason_code: "worker_compromised" },
      { idempotencyKey: "key-pat-1" },
    );
    const patInput = String(fetchImpl.mock.calls[1]?.[0]);
    const patInit = (fetchImpl.mock.calls[1]?.[1] ?? {}) as RequestInit;
    expect(patInput).toBe("/api/v1/ops/actions/workers/worker-1/revoke");
    expect(patInit.credentials).toBe("omit");
    const patHeaders = patInit.headers as Record<string, string>;
    expect(patHeaders.Authorization).toBe("Bearer atr_pat_TEST_ops_action");
    expect(patHeaders["X-CSRF-Token"]).toBeUndefined();
    expect(patHeaders["Idempotency-Key"]).toBe("key-pat-1");
    expect(patInput).not.toContain("atr_pat_TEST_ops_action");
    expect(String(patInit.body)).not.toContain("atr_pat_TEST_ops_action");
  });

  it("parses typed action error envelopes (conflict, rate limit, scope, validation)", async () => {
    const cases: Array<{
      status: number;
      error: Record<string, unknown>;
      call: (api: ReturnType<typeof createOpsApi>) => Promise<unknown>;
      expected: Record<string, unknown>;
    }> = [
      {
        status: 409,
        error: {
          code: "conflict",
          message: "Run has an active lease.",
          request_id: "req-conflict",
          retryable: false,
          details: { reason_code: "active_lease" },
        },
        call: (api) => api.recoverRun("run-1", { reason_code: "stuck_lease" }),
        expected: { status: 409, code: "conflict", requestId: "req-conflict" },
      },
      {
        status: 409,
        error: {
          code: "idempotency_conflict",
          message: "Idempotency key reused.",
          retryable: false,
        },
        call: (api) => api.revokePat("pat-1", { reason_code: "token_leak" }),
        expected: { status: 409, code: "idempotency_conflict" },
      },
      {
        status: 429,
        error: {
          code: "rate_limited",
          message: "Too many requests.",
          retryable: true,
          details: { retry_after_ms: 7000 },
        },
        call: (api) => api.revokeSession("session-1", { reason_code: "session_risk" }),
        expected: { status: 429, code: "rate_limited", retryable: true },
      },
      {
        status: 403,
        error: { code: "insufficient_scope", message: "Token is read-only.", retryable: false },
        call: (api) => api.revokeWorker("worker-1", { reason_code: "token_leak" }),
        expected: { status: 403, code: "insufficient_scope" },
      },
      {
        status: 403,
        error: { code: "forbidden", message: "Forbidden.", retryable: false },
        call: (api) => api.revokeAccountSessions("account-1", { reason_code: "session_risk" }),
        expected: { status: 403, code: "forbidden" },
      },
      {
        status: 422,
        error: {
          code: "validation_failed",
          message: "Request validation failed.",
          request_id: "req-val",
          retryable: false,
          details: {
            issues: [{ location: "body", path: "/note", code: "too_long" }],
          },
        },
        call: (api) => api.verifyBackup({ reason_code: "backup_restore" }),
        expected: { status: 422, code: "validation_failed", requestId: "req-val" },
      },
      {
        status: 401,
        error: { code: "auth_required", message: "Auth required.", retryable: false },
        call: (api) => api.revokeAgentToken("agent-1", { reason_code: "token_leak" }),
        expected: { status: 401, code: "auth_required" },
      },
    ];

    for (const testCase of cases) {
      const api = createOpsApi(async () => ({
        ok: false,
        status: testCase.status,
        body: { error: testCase.error },
      }));
      await expect(testCase.call(api)).rejects.toMatchObject(testCase.expected);
    }

    const conflict = createOpsApi(async () => ({
      ok: false,
      status: 409,
      body: {
        error: {
          code: "conflict",
          message: "Active lease.",
          details: { reason_code: "active_lease" },
        },
      },
    }));
    let caught: unknown;
    try {
      await conflict.recoverRun("run-1", { reason_code: "stuck_lease" });
    } catch (error) {
      caught = error;
    }
    expect(caught).toBeInstanceOf(OpsApiError);
    expect((caught as OpsApiError).details?.reason_code).toBe("active_lease");
  });

  it("derives read-only/agent/non-admin action permissions", () => {
    const admin = deriveOpsPermissions(makeAdminSession());
    expect(admin).toMatchObject({ canView: true, canMutate: true, readOnly: false });

    const readOnlyPat = deriveOpsPermissions(
      makePatSession({ readOnly: true, scopes: ["ops:read"] }),
    );
    expect(readOnlyPat).toMatchObject({
      canView: true,
      canMutate: false,
      readOnly: true,
      patMode: true,
    });

    const readOnlyActionPat = deriveOpsPermissions(
      makePatSession({ readOnly: true, scopes: ["ops:read", "ops:action"] }),
    );
    expect(readOnlyActionPat.canView).toBe(true);
    expect(readOnlyActionPat.canMutate).toBe(false);

    const readScopeWritablePat = deriveOpsPermissions(
      makePatSession({ readOnly: false, scopes: ["ops:read"] }),
    );
    expect(readScopeWritablePat.canView).toBe(true);
    expect(readScopeWritablePat.canMutate).toBe(false);

    const actionPat = deriveOpsPermissions(
      makePatSession({ readOnly: false, scopes: ["ops:read", "ops:action"] }),
    );
    expect(actionPat.canView).toBe(true);
    expect(actionPat.canMutate).toBe(true);

    const adminPat = deriveOpsPermissions(
      makePatSession({ readOnly: false, scopes: ["ops:admin"] }),
    );
    expect(adminPat.canView).toBe(true);
    expect(adminPat.canMutate).toBe(true);

    const member = deriveOpsPermissions(makeMemberSession());
    expect(member).toMatchObject({
      authenticated: true,
      globalAdmin: false,
      canView: false,
      canMutate: false,
    });

    const agentSession = makeAdminSession({
      principal: {
        kind: "agent_token",
        scopes: ["worker:claim"],
        project_ids: [],
        read_only: false,
      },
      csrf_token: undefined,
    });
    expect(deriveOpsPermissions(agentSession)).toMatchObject({
      authenticated: false,
      canView: false,
      canMutate: false,
    });
  });

  it("matches the server reason enum and validates bounded notes", () => {
    expect([...OPS_ACTION_REASON_CODES]).toEqual([
      "incident",
      "maintenance",
      "deploy",
      "stuck_lease",
      "worker_compromised",
      "token_leak",
      "session_risk",
      "backup_restore",
      "other",
    ]);
    expect(OPS_ACTION_NOTE_MAX_CHARS).toBe(500);
    expect(validateActionNote("")).toBeNull();
    expect(validateActionNote("planned rolling restart")).toBeNull();
    expect(validateActionNote("x".repeat(500))).toBeNull();
    expect(validateActionNote("x".repeat(501))).toBe("too_long");
    expect(validateActionNote("line\nbreak")).toBe("control_chars");
    expect(validateActionNote("tab\tchar")).toBe("control_chars");
    expect(hasControlChars("plain text")).toBe(false);
    expect(noteCharCount("abc")).toBe(3);

    const keys = new Set<string>();
    for (let index = 0; index < 5; index += 1) {
      const key = generateIdempotencyKey();
      assertIdempotencyKey(key);
      keys.add(key);
    }
    expect(keys.size).toBe(5);
  });
});

import { describe, expect, it } from "vitest";
import { createOpsApi } from "../src/lib/api";
import { deriveOpsPermissions } from "../src/lib/permissions";
import {
  containsSecretMaterial,
  normalizeSha256,
  normalizeWireTimestamp,
  splitList,
} from "../src/app/parity";
import type { OpsTransport, OpsTransportRequest } from "../src/lib/types";
import {
  fixtureSignedUpdateManifest,
  makeAdminSession,
  makePatSession,
} from "./fakes";

function createRecorder() {
  const requests: OpsTransportRequest[] = [];
  const transport: OpsTransport = async (request) => {
    requests.push(request);
    if (request.path === "/api/v1/ops/updates" && request.method === "POST") {
      return {
        ok: true,
        status: 200,
        headers: {
          "x-atrium-idempotent-replay": "true",
          "x-request-id": "req-schedule-1",
        },
        body: { jobs: [] },
      };
    }
    return { ok: true, status: 200, body: { ok: true } };
  };
  return { transport, requests };
}

describe("P7-04 Ops parity API client", () => {
  it("maps account, password-reset and invite endpoints with exact paths and bodies", async () => {
    const { transport, requests } = createRecorder();
    const api = createOpsApi(transport);
    const accountId = "account/with space";
    const resetId = "reset/with space";
    const inviteId = "invite/with space";

    await api.createAccount({
      email: "new@ops.test",
      display_name: "New User",
      password: "TEST_PASSWORD",
      global_role: "member",
    });
    expect(requests.at(-1)).toMatchObject({
      method: "POST",
      path: "/api/v1/accounts",
      body: {
        email: "new@ops.test",
        display_name: "New User",
        password: "TEST_PASSWORD",
        global_role: "member",
      },
    });

    await api.updateAccount(accountId, { display_name: "Renamed", status: "disabled" });
    expect(requests.at(-1)).toMatchObject({
      method: "PATCH",
      path: "/api/v1/accounts/account%2Fwith%20space",
      body: { display_name: "Renamed", status: "disabled" },
    });

    await api.createPasswordReset(accountId);
    expect(requests.at(-1)).toMatchObject({
      method: "POST",
      path: "/api/v1/accounts/account%2Fwith%20space/password-reset",
      body: {},
    });

    await api.listPasswordResets(accountId, { limit: 25, cursor: "cursor-1" });
    expect(requests.at(-1)).toMatchObject({
      method: "GET",
      path: "/api/v1/accounts/account%2Fwith%20space/password-resets",
      query: { limit: 25, cursor: "cursor-1" },
    });

    await api.revokePasswordReset(accountId, resetId);
    expect(requests.at(-1)).toMatchObject({
      method: "DELETE",
      path: "/api/v1/accounts/account%2Fwith%20space/password-resets/reset%2Fwith%20space",
    });

    await api.listInvites({ limit: 50, status: "pending", cursor: "invite-cursor" });
    expect(requests.at(-1)).toMatchObject({
      method: "GET",
      path: "/api/v1/invites",
      query: { limit: 50, status: "pending", cursor: "invite-cursor" },
    });

    await api.createInvite({
      email: "invite@ops.test",
      global_role: "admin",
      expires_in_ms: 86_400_000,
    });
    expect(requests.at(-1)).toMatchObject({
      method: "POST",
      path: "/api/v1/invites",
      body: { email: "invite@ops.test", global_role: "admin", expires_in_ms: 86_400_000 },
    });

    await api.revokeInvite(inviteId);
    expect(requests.at(-1)).toMatchObject({
      method: "DELETE",
      path: "/api/v1/invites/invite%2Fwith%20space",
    });
  });

  it("maps PAT self-service and agent-token admin endpoints", async () => {
    const { transport, requests } = createRecorder();
    const api = createOpsApi(transport);
    const patId = "pat/1";
    const agentId = "agent/1";

    await api.createPat({
      name: "my pat",
      scopes: ["ops:read"],
      project_ids: ["project-1"],
      read_only: true,
      expires_at: "2027-01-01T00:00:00.000Z",
    });
    expect(requests.at(-1)).toMatchObject({
      method: "POST",
      path: "/api/v1/tokens",
      body: {
        name: "my pat",
        scopes: ["ops:read"],
        project_ids: ["project-1"],
        read_only: true,
        expires_at: "2027-01-01T00:00:00.000Z",
      },
    });

    await api.rotatePat(patId);
    expect(requests.at(-1)).toMatchObject({
      method: "POST",
      path: "/api/v1/tokens/pat%2F1/rotate",
      body: {},
    });

    await api.revokeOwnPat(patId);
    expect(requests.at(-1)).toMatchObject({
      method: "DELETE",
      path: "/api/v1/tokens/pat%2F1",
    });

    await api.createAgentToken({
      name: "agent",
      scopes: ["worker:claim", "worker:result"],
      project_ids: ["project-1"],
      worker_id: "worker-1",
    });
    expect(requests.at(-1)).toMatchObject({
      method: "POST",
      path: "/api/v1/admin/agent-tokens",
      body: {
        name: "agent",
        scopes: ["worker:claim", "worker:result"],
        project_ids: ["project-1"],
        worker_id: "worker-1",
      },
    });

    await api.rotateAgentToken(agentId);
    expect(requests.at(-1)).toMatchObject({
      method: "POST",
      path: "/api/v1/admin/agent-tokens/agent%2F1/rotate",
      body: {},
    });

    await api.revokeAgentTokenAdmin(agentId);
    expect(requests.at(-1)).toMatchObject({
      method: "DELETE",
      path: "/api/v1/admin/agent-tokens/agent%2F1",
    });
  });

  it("maps update listing, stale-builds, job detail and schedule with idempotency", async () => {
    const { transport, requests } = createRecorder();
    const api = createOpsApi(transport);
    const signed = fixtureSignedUpdateManifest();

    await api.listUpdateJobs({ limit: 20 });
    expect(requests.at(-1)).toMatchObject({
      method: "GET",
      path: "/api/v1/ops/updates",
      query: { limit: 20 },
    });

    await api.getUpdateJob("job/1");
    expect(requests.at(-1)).toMatchObject({
      method: "GET",
      path: "/api/v1/ops/updates/job%2F1",
    });

    await api.getStaleBuilds();
    expect(requests.at(-1)).toMatchObject({
      method: "GET",
      path: "/api/v1/ops/updates/stale-builds",
    });

    await api.refreshStaleBuilds({ csrfToken: "TEST_CSRF" });
    expect(requests.at(-1)).toMatchObject({
      method: "POST",
      path: "/api/v1/ops/updates/stale-builds/refresh",
      headers: { Accept: "application/json", "X-CSRF-Token": "TEST_CSRF" },
    });
    expect(requests.at(-1)?.body).toBeUndefined();

    const call = await api.scheduleUpdate(
      { worker_ids: ["worker-1"], signed_manifest: signed },
      { idempotencyKey: "schedule-key-1", csrfToken: "TEST_CSRF" },
    );
    expect(requests.at(-1)).toMatchObject({
      method: "POST",
      path: "/api/v1/ops/updates",
      headers: {
        Accept: "application/json",
        "Content-Type": "application/json",
        "Idempotency-Key": "schedule-key-1",
        "X-CSRF-Token": "TEST_CSRF",
      },
      body: { worker_ids: ["worker-1"], signed_manifest: signed },
    });
    expect(call.idempotentReplay).toBe(true);
    expect(call.requestId).toBe("req-schedule-1");
    expect(call.data).toEqual({ jobs: [] });
  });

  it("derives admin-route/token/update capabilities for sessions and PATs", () => {
    const owner = deriveOpsPermissions(makeAdminSession());
    expect(owner).toMatchObject({
      isOwner: true,
      accountId: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
      canReadAdminRoutes: true,
      canMutateAdminRoutes: true,
      canManageOwnPats: true,
      canManageAgentTokens: true,
      canManageUpdates: true,
    });

    const readOnlyOpsAdmin = deriveOpsPermissions(
      makePatSession({ readOnly: true, scopes: ["ops:admin"] }),
    );
    expect(readOnlyOpsAdmin).toMatchObject({
      canView: true,
      canReadAdminRoutes: true,
      canMutateAdminRoutes: false,
      canManageOwnPats: false,
      canManageAgentTokens: false,
      canManageUpdates: false,
    });

    const writableOpsRead = deriveOpsPermissions(
      makePatSession({ readOnly: false, scopes: ["ops:read"] }),
    );
    expect(writableOpsRead).toMatchObject({
      canView: true,
      canReadAdminRoutes: false,
      canMutateAdminRoutes: false,
      canManageOwnPats: false,
      canManageAgentTokens: false,
      canManageUpdates: false,
    });

    const actionPat = deriveOpsPermissions(
      makePatSession({ readOnly: false, scopes: ["ops:read", "ops:action"] }),
    );
    expect(actionPat.canMutate).toBe(true);
    expect(actionPat.canManageUpdates).toBe(false);
    expect(actionPat.canManageAgentTokens).toBe(false);

    const tokenManagePat = deriveOpsPermissions(
      makePatSession({ readOnly: false, scopes: ["ops:read", "token:manage"] }),
    );
    expect(tokenManagePat.canManageOwnPats).toBe(true);
    expect(tokenManagePat.canManageAgentTokens).toBe(true);
    expect(tokenManagePat.canManageUpdates).toBe(false);
  });

  it("provides safe form parsing and secret detection helpers", () => {
    expect(splitList("a, b\nc a")).toEqual(["a", "b", "c"]);
    expect(normalizeWireTimestamp("2027-01-01T00:00:00Z")).toBe("2027-01-01T00:00:00.000Z");
    expect(normalizeWireTimestamp("not-a-date")).toBeNull();
    expect(normalizeWireTimestamp("  ")).toBeUndefined();
    expect(normalizeSha256("A".repeat(64))).toBe(`sha256:${"a".repeat(64)}`);
    expect(normalizeSha256(`SHA256:${"B".repeat(64)}`)).toBe(`sha256:${"b".repeat(64)}`);
    expect(containsSecretMaterial('{"manifest":{}}')).toBe(false);
    expect(containsSecretMaterial('{"private_key":"abc"}')).toBe(true);
    expect(containsSecretMaterial("-----BEGIN PRIVATE KEY-----")).toBe(true);
    expect(containsSecretMaterial('{"password":"nope"}')).toBe(true);
    expect(containsSecretMaterial('{"secret":"nope"}')).toBe(true);
    expect(containsSecretMaterial("atr_pat_TEST_SECRET_VALUE")).toBe(true);
  });
});

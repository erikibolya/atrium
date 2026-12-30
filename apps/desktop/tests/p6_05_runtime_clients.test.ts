import { describe, expect, it } from "vitest";

import { createApiClient } from "../src/lib/api/client";
import type { ApiResponse, ProxyRequest } from "../src/lib/runtime/types";
import {
  briefConnectionState,
  captureConnectionState,
  createCaptureDefaultsForRuntime,
  createHubBridgeTransport,
  createStudioBridgeTransport,
} from "../src/app/runtime/module-clients";
import {
  toCaptureProjects,
  toStudioProjects,
  toStudioSession as mapSession,
} from "../src/app/runtime/runtime-shell";
import type { AuthSessionView } from "../src/lib/runtime/types";
import { createFakeRuntime } from "./helpers/fake-runtime";
import { RUNTIME_PROJECTS, makeRuntimeSession } from "./p6_05_runtime_fakes";

function jsonResponse(status: number, body: unknown, extra: Partial<ApiResponse> = {}): ApiResponse {
  return {
    status,
    body: typeof body === "string" ? body : JSON.stringify(body),
    content_type: "application/json",
    ...extra,
  };
}

function makeApi(handler: (request: ProxyRequest) => ApiResponse | Promise<ApiResponse>) {
  const requests: ProxyRequest[] = [];
  const api = createApiClient(
    {
      apiRequest: async (_profileId, request) => {
        requests.push(request);
        return await handler(request);
      },
    },
    () => "profile-1",
  );
  return { api, requests };
}

describe("P6-05 runtime module clients and context mappers", () => {
  it("forwards the Hub submission key only when supplied", async () => {
    const { api, requests } = makeApi(() => jsonResponse(200, {}));
    const transport = createHubBridgeTransport(api);
    const create = { method: "POST" as const, path: "/api/v1/projects/p1/tasks", body: { title: "Export" } };
    await transport({ ...create, idempotencyKey: "submission-1" });
    await transport(create);
    expect(requests).toStrictEqual([{ ...create, idempotency_key: "submission-1" }, create]);
  });

  it("keeps the run revision and the safe conflict reason through the native transport", async () => {
    const { api, requests } = makeApi(() => jsonResponse(409, { error: {
      code: "conflict", message: "Merge started", details: {
        reason_code: "merge_started", revision: 6, diagnostic: "private diagnostic",
      },
    } }));
    const transport = createHubBridgeTransport(api);
    const stop = { method: "POST" as const, path: "/api/v1/runs/r1/cancel", body: { reason: "Stop" } };
    const rejected = await transport({ ...stop, ifMatch: 'W/"5"' });
    expect(requests).toEqual([{ ...stop, if_match_revision: 5 }]);
    expect(rejected.status).toBe(409);
    expect(rejected.body).toMatchObject({ error: {
      code: "conflict", details: { reason_code: "merge_started", revision: 6 },
    } });
    expect(JSON.stringify(rejected.body)).not.toContain("private diagnostic");
    for (const ifMatch of ['W/"5"\r\nX-Injection: bad', "*", 'W/"9007199254740993"', "", 'W/"-1"']) {
      expect((await transport({ ...stop, ifMatch })).ok).toBe(false);
    }
    expect(requests).toHaveLength(1);
  });

  it("routes Hub JSON through the P6-01 Rust proxy with encoded queries, bodies and typed errors", async () => {
    const { api, requests } = makeApi((request) => {
      if (request.path.startsWith("/api/v1/projects?")) {
        return jsonResponse(200, { items: [], has_more: false }, { etag: 'W/"2"' });
      }
      if (request.path === "/api/v1/projects/p1/board") {
        return jsonResponse(200, { project_id: "p1", items: [] }, { stream_seq: 4 });
      }
      return jsonResponse(
        403,
        {
          error: {
            code: "insufficient_scope",
            message: "Token lacks the required scope.",
            request_id: "req-403",
            retryable: false,
          },
        },
      );
    });
    const transport = createHubBridgeTransport(api);
    const ok = await transport({
      method: "GET",
      path: "/api/v1/projects",
      query: {
        limit: 200,
        q: "checkout",
        include_cancelled: true,
        status: ["active", "archived"],
        skipped: undefined,
      },
    });
    expect(ok.status).toBe(200);
    expect(ok.ok).toBe(true);
    expect(ok.etag).toBe('W/"2"');
    expect(ok.body).toEqual({ items: [], has_more: false });
    expect(requests[0]).toEqual({
      method: "GET",
      path: "/api/v1/projects?limit=200&q=checkout&include_cancelled=true&status=active&status=archived",
    });

    const post = await transport({
      method: "PUT",
      path: "/api/v1/me/preferences",
      body: { theme_id: "atrium-light" },
    });
    expect(post.status).toBe(403);
    expect(post.ok).toBe(false);
    expect((post.body as { error: { code: string } }).error.code).toBe("insufficient_scope");
    expect(requests[1]).toEqual({
      method: "PUT",
      path: "/api/v1/me/preferences",
      body: { theme_id: "atrium-light" },
    });

    // Proxy-level network/auth failures become typed transport responses (never thrown raw).
    const broken = createApiClient({
      apiRequest: async () => {
        throw { code: "auth_required", message: "Sign in before calling the API.", status: null, retryable: false };
      },
    });
    const failed = await createHubBridgeTransport(broken)({
      method: "GET",
      path: "/api/v1/projects",
    });
    expect(failed.ok).toBe(false);
    expect(failed.status).toBe(0);
    expect((failed.body as { error: { code: string } }).error.code).toBe("auth_required");
  });

  it("routes Studio JSON through the proxy and preserves ETag/idempotent bodies", async () => {
    const { api, requests } = makeApi((request) => {
      if (request.method === "PATCH") {
        return jsonResponse(200, { id: "study-1", revision: 6 }, { etag: 'W/"6"' });
      }
      return jsonResponse(200, { items: [], has_more: false });
    });
    const transport = createStudioBridgeTransport(api);
    const listed = await transport({
      method: "GET",
      path: "/api/v1/projects/p1/design/studies",
      query: { limit: 200, status: "draft" },
    });
    expect(listed.ok).toBe(true);
    expect(requests[0]?.path).toBe(
      "/api/v1/projects/p1/design/studies?limit=200&status=draft",
    );
    const patched = await transport({
      method: "PATCH",
      path: "/api/v1/projects/p1/design/studies/s1",
      body: { title: "New", expected_revision: 5 },
      ifMatch: 'W/"5"',
      idempotencyKey: "idem-1",
    });
    expect(patched.status).toBe(200);
    expect(patched.etag).toBe('W/"6"');
    expect(patched.body).toEqual({ id: "study-1", revision: 6 });
    expect(requests[1]).toEqual({
      method: "PATCH",
      path: "/api/v1/projects/p1/design/studies/s1",
      body: { title: "New", expected_revision: 5 },
      idempotency_key: "idem-1",
      if_match_revision: 5,
    });
  });

  it("maps auth/projects into Studio/Capture contexts and connection states", () => {
    const session = makeRuntimeSession();
    const studio = mapSession(session);
    expect(studio).not.toBeNull();
    expect(studio?.account.global_role).toBe("owner");
    expect(studio?.principal.kind).toBe("session");
    expect(studio?.available_projects[0]).toMatchObject({
      id: RUNTIME_PROJECTS[0].id,
      role: "manager",
    });
    expect(studio?.csrf_token).toBeUndefined();
    expect(mapSession(null)).toBeNull();
    const agent: AuthSessionView = {
      ...session,
      principal: { ...session.principal, kind: "agent_token" },
    };
    expect(mapSession(agent)?.principal.kind).toBe("agent_token");
    const pat: AuthSessionView = {
      ...session,
      account: { ...session.account, global_role: "member" },
      principal: { ...session.principal, kind: "pat", scopes: ["design:read"], read_only: true },
    };
    const mappedPat = mapSession(pat);
    expect(mappedPat?.account.global_role).toBe("member");
    expect(mappedPat?.principal).toMatchObject({ kind: "pat", read_only: true });

    const projects = RUNTIME_PROJECTS.map((project) => ({ ...project }));
    expect(toStudioProjects(projects)).toEqual([
      expect.objectContaining({
        id: RUNTIME_PROJECTS[0].id,
        name: "Checkout Revamp",
        status: "active",
        slug: "checkout",
        default_branch: "dev",
        revision: 1,
      }),
      expect.objectContaining({ id: RUNTIME_PROJECTS[1].id, status: "active" }),
    ]);
    expect(toCaptureProjects(projects)).toEqual([
      { id: RUNTIME_PROJECTS[0].id, name: "Checkout Revamp", slug: "checkout", archived: false },
      { id: RUNTIME_PROJECTS[1].id, name: "Billing Portal", slug: "billing", archived: false },
    ]);

    expect(captureConnectionState("live")).toBe("online");
    expect(captureConnectionState("idle")).toBe("online");
    expect(captureConnectionState("connecting")).toBe("reconnecting");
    expect(captureConnectionState("reconnecting")).toBe("reconnecting");
    expect(captureConnectionState("offline")).toBe("offline");
    expect(captureConnectionState("error")).toBe("unknown");
    expect(briefConnectionState("live")).toBe("online");
    expect(briefConnectionState("closed")).toBe("online");
    expect(briefConnectionState("connecting")).toBe("reconnecting");
    expect(briefConnectionState("offline")).toBe("offline");
    expect(briefConnectionState("revoked")).toBe("offline");
    expect(briefConnectionState("error")).toBe("offline");
  });

  it("uses P5-05 Rust capture commands when invoke is available and fails closed otherwise", async () => {
    const fake = createFakeRuntime({ initialAuth: "authenticated" });
    const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
    const runtime = {
      ...fake.runtime,
      invoke: async (command: string, args?: Record<string, unknown>) => {
        calls.push({ command, args });
        if (command === "capture_capabilities") {
          return {
            screenshots: true,
            regions: true,
            windows: false,
            video: {
              available: false,
              max_duration_ms: 0,
              max_width: 0,
              max_height: 0,
              max_fps: 0,
              max_bytes: 0,
            },
            backend: "test",
            platform: "test",
          };
        }
        if (command === "capture_list_sources") return [];
        if (command === "capture_draft_list") return [];
        if (command === "capture_upload") {
          return {
            capture: { id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30" },
            round: {
              id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e31",
              round_number: 1,
              created_at: "2026-12-16T10:00:00.000Z",
            },
          };
        }
        return null;
      },
    };
    const owner = { profileId: "profile-runtime", serverUrl: "https://atrium.example.test", accountId: "account-a" };
    const defaults = createCaptureDefaultsForRuntime(runtime, owner);
    const caps = await defaults.provider.capabilities();
    expect(caps.backend).toBe("test");
    expect(await defaults.storage.list()).toEqual([]);
    const uploaded = await defaults.api.uploadCapture({
      draft_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9d01",
      revision: "reserved",
      project_id: RUNTIME_PROJECTS[0].id,
      task_id: null,
      idempotency_key: "idem-upload",
      metadata: {
        schema_version: 1,
        kind: "screenshot",
        source: "desktop",
        viewport: {
          width: 1280,
          height: 720,
          device_scale_factor: 1,
          scroll_x: 0,
          scroll_y: 0,
        },
        media: { width: 1280, height: 720 },
        annotations: [],
      },
      media: { mime: "image/png", base64: "iVBORw0KGgo=" },
    });
    expect(uploaded.receipt.round_number).toBe(1);
    expect(calls.map((entry) => entry.command)).toEqual([
      "capture_capabilities",
      "capture_draft_list",
      "capture_upload",
    ]);
    expect(calls[1]?.args?.owner).toEqual(owner);
    expect(calls[2]?.args?.owner).toEqual(owner);
    expect(calls[2]?.args?.expectedRevision).toBe("reserved");
    const uploadRequest = calls[2]?.args?.request as Record<string, unknown>;
    expect(uploadRequest).toMatchObject({
      project_id: RUNTIME_PROJECTS[0].id,
      task_id: null,
      idempotency_key: "idem-upload",
      media_base64: "iVBORw0KGgo=",
      media_mime: "image/png",
    });

    // No invoke (preview/jsdom fake runtime) -> fail-closed unavailable provider, no network.
    const fallback = createCaptureDefaultsForRuntime(fake.runtime, owner);
    const fallbackCaps = await fallback.provider.capabilities();
    expect(fallbackCaps.screenshots).toBe(false);
    expect(fallbackCaps.backend).toBe("unavailable");
    await expect(fallback.provider.captureSnapshot({ mode: "screen" })).rejects.toMatchObject({
      code: "capture_backend_unavailable",
    });
    expect(await fallback.storage.list()).toEqual([]);
  });
});

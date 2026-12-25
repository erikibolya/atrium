import { describe, expect, it, vi } from "vitest";
import {
  createBrowserPreferencesCache,
  createFetchTransport,
  createOpsApi,
  defaultLocalePreferences,
  OpsApiError,
} from "../src/lib/api";
import type { OpsTransport, OpsTransportRequest } from "../src/lib/types";

function recordingTransport(
  responder: (request: OpsTransportRequest) => Promise<unknown> | unknown,
): { transport: OpsTransport; requests: OpsTransportRequest[] } {
  const requests: OpsTransportRequest[] = [];
  const transport: OpsTransport = async (request) => {
    requests.push(request);
    const body = await responder(request);
    return { ok: true, status: 200, body };
  };
  return { transport, requests };
}

describe("Ops API adapter", () => {
  it("builds wire paths/queries and parses the error envelope", async () => {
    const requests: OpsTransportRequest[] = [];
    const transport: OpsTransport = async (request) => {
      requests.push(request);
      if (request.path.endsWith("/logs") && request.query?.limit === 0) {
        return {
          ok: false,
          status: 422,
          body: {
            error: {
              code: "validation_failed",
              message: "Request validation failed.",
              request_id: "req-1",
              retryable: false,
              details: { issues: [{ path: "/limit", code: "out_of_range" }] },
            },
          },
        };
      }
      return { ok: true, status: 200, body: { items: [], has_more: false } };
    };
    const api = createOpsApi(transport);

    await api.getLogs({
      level: "warn",
      target: "atrium_server::http",
      request_id: "req-1",
      since: "2026-12-15T12:00:00.000Z",
      cursor: "cursor-1",
      limit: 50,
    });
    expect(requests[0]).toMatchObject({
      method: "GET",
      path: "/api/v1/ops/logs",
      query: {
        level: "warn",
        target: "atrium_server::http",
        request_id: "req-1",
        since: "2026-12-15T12:00:00.000Z",
        cursor: "cursor-1",
        limit: 50,
      },
    });

    await api.listSessions({ limit: 50, status: "active", account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01" });
    expect(requests[1]).toMatchObject({
      method: "GET",
      path: "/api/v1/ops/admin/sessions",
      query: {
        limit: 50,
        status: "active",
        account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
      },
    });

    await expect(api.getLogs({ limit: 0 })).rejects.toMatchObject({
      name: "OpsApiError",
      status: 422,
      code: "validation_failed",
      requestId: "req-1",
    });
    await expect(api.getOverview()).resolves.toEqual({ items: [], has_more: false });
  });

  it("maps transport failures and propagates aborts", async () => {
    const network = createOpsApi(async () => {
      throw new TypeError("Failed to fetch");
    });
    await expect(network.getOverview()).rejects.toMatchObject({
      code: "network_error",
      status: 0,
      retryable: true,
    });

    const abortError = new DOMException("Aborted", "AbortError");
    const aborting = createOpsApi(async () => {
      throw abortError;
    });
    await expect(aborting.getOverview(new AbortController().signal)).rejects.toBe(abortError);
  });

  it("handles login/logout CSRF and preferences expected_revision payloads", async () => {
    const { transport, requests } = recordingTransport((request) => {
      if (request.path.endsWith("/auth/login")) {
        return { account: {}, principal: {}, server_time: "2026-12-15T12:35:00.000Z" };
      }
      if (request.path.endsWith("/auth/logout")) return { logged_out: true };
      if (request.path.endsWith("/me/preferences")) {
        return { ...defaultLocalePreferences("cs"), revision: 4 };
      }
      return {};
    });
    const api = createOpsApi(transport);
    await api.login({ email: "owner@ops.test", password: "TEST_PASSWORD" });
    expect(requests[0]).toMatchObject({
      method: "POST",
      path: "/api/v1/auth/login",
      body: { email: "owner@ops.test", password: "TEST_PASSWORD" },
    });

    await api.logout("TEST_CSRF");
    expect(requests[1]).toMatchObject({
      method: "POST",
      path: "/api/v1/auth/logout",
      headers: { "X-CSRF-Token": "TEST_CSRF" },
      body: {},
    });

    const saved = await api.putPreferences(
      {
        schema_version: 1,
        theme_id: "atrium-light",
        accent_override: null,
        density: "compact",
        locale: "cs",
        layout: {},
        custom_themes: [],
      },
      3,
    );
    expect(saved.preferences.revision).toBe(4);
    expect(requests[2]).toMatchObject({
      method: "PUT",
      path: "/api/v1/me/preferences",
      body: { expected_revision: 3, theme_id: "atrium-light", locale: "cs" },
    });
  });

  it("browser transport sends cookies+CSRF for session calls and in-memory bearer PAT only", async () => {
    const fetchImpl = vi.fn(async (_input: RequestInfo | URL, _init?: RequestInit) =>
      new Response(JSON.stringify({ ok: true }), {
        status: 200,
        headers: { "content-type": "application/json", etag: 'W/"2"' },
      }),
    );
    let credentials: { csrfToken?: string; bearerToken?: string } = {
      csrfToken: "TEST_CSRF",
    };
    const transport = createFetchTransport({
      fetchImpl: fetchImpl as unknown as typeof fetch,
      auth: () => credentials,
    });
    const getResponse = await transport({ method: "GET", path: "/api/v1/ops/overview", query: { limit: 5 } });
    expect(getResponse.headers?.etag).toBe('W/"2"');
    const getInit = (fetchImpl.mock.calls[0]?.[1] ?? {}) as RequestInit;
    expect(fetchImpl.mock.calls[0]?.[0]).toBe("/api/v1/ops/overview?limit=5");
    expect(getInit.credentials).toBe("include");
    expect((getInit.headers as Record<string, string>)["X-CSRF-Token"]).toBeUndefined();

    await transport({
      method: "PUT",
      path: "/api/v1/me/preferences",
      body: { theme_id: "atrium-light" },
    });
    const putInit = (fetchImpl.mock.calls[1]?.[1] ?? {}) as RequestInit;
    expect(putInit.credentials).toBe("include");
    expect((putInit.headers as Record<string, string>)["X-CSRF-Token"]).toBe("TEST_CSRF");
    expect((putInit.headers as Record<string, string>)["Content-Type"]).toBe("application/json");

    credentials = { bearerToken: "atr_pat_TEST_memory_only" };
    await transport({ method: "GET", path: "/api/v1/ops/overview" });
    const patInit = (fetchImpl.mock.calls[2]?.[1] ?? {}) as RequestInit;
    expect(patInit.credentials).toBe("omit");
    expect((patInit.headers as Record<string, string>).Authorization).toBe(
      "Bearer atr_pat_TEST_memory_only",
    );
    expect((patInit.headers as Record<string, string>)["X-CSRF-Token"]).toBeUndefined();
  });

  it("preferences cache round-trips safe preferences and rejects malformed stored data", () => {
    const store = new Map<string, string>();
    const storage = {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => {
        store.set(key, value);
      },
      removeItem: (key: string) => {
        store.delete(key);
      },
    };
    const cache = createBrowserPreferencesCache(storage);
    expect(cache.load()).toBeNull();
    const preferences = defaultLocalePreferences("cs");
    cache.save(preferences);
    expect(cache.load()).toEqual(preferences);
    const raw = [...store.values()][0] ?? "";
    expect(raw).not.toContain("TEST_CSRF");
    expect(raw).not.toContain("atr_pat_");
    storage.setItem("atrium.ops.preferences.v1", "{not-json");
    expect(cache.load()).toBeNull();
    storage.setItem("atrium.ops.preferences.v1", JSON.stringify({ theme_id: "x" }));
    expect(cache.load()).toBeNull();
    cache.save(preferences);
    cache.clear();
    expect(cache.load()).toBeNull();
  });

  it("OpsApiError is an Error with stable fields", () => {
    const error = new OpsApiError(403, {
      code: "insufficient_scope",
      message: "Token lacks scope.",
      request_id: "r",
      retryable: false,
    });
    expect(error).toBeInstanceOf(Error);
    expect(error.name).toBe("OpsApiError");
    expect(error.code).toBe("insufficient_scope");
    expect(error.status).toBe(403);
  });
});

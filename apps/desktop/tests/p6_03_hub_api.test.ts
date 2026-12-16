import { describe, expect, it, vi } from "vitest";
import {
  HubApiError,
  createFetchTransport,
  createHubApi,
} from "../src/modules/hub";
import {
  createFakeHubApi,
  loadBoardFixture,
  makePreferences,
  makeProject,
} from "./p6_03_fakes";

function jsonResponse(body: unknown, init: { status?: number; etag?: string } = {}) {
  const headers = new Headers({ "Content-Type": "application/json" });
  if (init.etag) headers.set("ETag", init.etag);
  return new Response(JSON.stringify(body), {
    status: init.status ?? 200,
    headers,
  });
}

describe("Hub injectable API client (wire contract alignment)", () => {
  it("builds strict snake_case paths/queries and delegates auth/CSRF headers to the shell", async () => {
    const calls: Array<{ url: string; init: RequestInit }> = [];
    const fixture = loadBoardFixture();
    const project = makeProject();
    const fetchImpl = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      calls.push({ url, init: init ?? {} });
      if (url.includes("/board")) return jsonResponse(fixture, { etag: 'W/"42"' });
      if (url.includes("/knowledge")) {
        return jsonResponse({ items: [], has_more: false });
      }
      if (url.includes("/projects?") && url.includes("status=archived")) {
        return jsonResponse({ items: [{ ...project, id: "archived-1", status: "archived" }], has_more: false });
      }
      if (url.includes("/projects?")) {
        return jsonResponse({ items: [project], has_more: false });
      }
      if (url.endsWith("/api/v1/me/preferences")) {
        if (init?.method === "PUT") {
          return jsonResponse(
            makePreferences({ revision: 4, theme_id: "atrium-brand" }),
            { etag: 'W/"4"' },
          );
        }
        return jsonResponse(makePreferences({ revision: 3 }), { etag: 'W/"3"' });
      }
      if (url.endsWith("/api/v1/auth/session")) {
        return jsonResponse({ account: {}, principal: {}, available_projects: [] });
      }
      return jsonResponse({ error: { code: "not_found", message: "Resource not found." } }, { status: 404 });
    });
    const transport = createFetchTransport({
      baseUrl: "https://atrium.example.test",
      fetchImpl: fetchImpl as unknown as typeof fetch,
      headers: async () => ({
        "X-CSRF-Token": "csrf-token-1",
        Authorization: "Bearer atr_pat_TEST_client_only_header",
      }),
    });
    const api = createHubApi(transport);

    const board = await api.getBoard(project.id, {
      tab: "in_progress",
      q: "ship",
      priority: 10,
      expanded: ["goal-a", "goal-b"],
    });
    expect(board.revision).toBe(42);
    expect(calls[0]?.url).toBe(
      "https://atrium.example.test/api/v1/projects/0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00/board?tab=in_progress&q=ship&priority=10&expanded=goal-a&expanded=goal-b",
    );
    expect(calls[0]?.init.credentials).toBe("include");
    expect((calls[0]?.init.headers as Record<string, string>)["X-CSRF-Token"]).toBe("csrf-token-1");
    // Token stays in the Authorization header, never in the URL.
    expect(calls[0]?.url).not.toContain("atr_pat_");

    const projects = await api.listProjects();
    expect(projects.map((item) => item.id)).toEqual([project.id, "archived-1"]);
    expect(calls.some((call) => call.url.includes("status=archived"))).toBe(true);

    await api.listKnowledge(project.id, ["active", "proposed"]);
    const knowledgeCall = calls.find((call) => call.url.includes("/knowledge"));
    expect(knowledgeCall?.url).toContain("status=active&status=proposed");

    const before = await api.getPreferences();
    expect(before.etag).toBe('W/"3"');
    expect(before.preferences.revision).toBe(3);

    const after = await api.putPreferences(
      {
        schema_version: 1,
        theme_id: "atrium-brand",
        density: "compact",
        locale: "en",
        layout: {},
        custom_themes: [],
      },
      3,
    );
    expect(after.etag).toBe('W/"4"');
    const putCall = calls.find((call) => call.init.method === "PUT");
    expect(putCall?.url).toBe("https://atrium.example.test/api/v1/me/preferences");
    expect((putCall?.init.headers as Record<string, string>)["If-Match"]).toBe('W/"3"');
    expect((putCall?.init.headers as Record<string, string>)["Content-Type"]).toBe("application/json");
    expect(JSON.parse(String(putCall?.init.body))).toMatchObject({
      schema_version: 1,
      theme_id: "atrium-brand",
    });
  });

  it("maps typed error envelopes, revision conflicts and network failures", async () => {
    let mode: "conflict" | "forbidden" | "network" | "malformed" = "conflict";
    const transport = createFetchTransport({
      baseUrl: "",
      fetchImpl: (async () => {
        if (mode === "network") throw new TypeError("fetch failed");
        if (mode === "conflict") {
          return jsonResponse(
            {
              error: {
                code: "revision_conflict",
                message: "Resource revision does not match.",
                request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
                retryable: false,
                details: { revision: 9 },
              },
            },
            { status: 409 },
          );
        }
        if (mode === "forbidden") {
          return jsonResponse(
            { error: { code: "insufficient_scope", message: "Token is read-only." } },
            { status: 403 },
          );
        }
        return new Response("<html>not json</html>", { status: 500 });
      }) as unknown as typeof fetch,
    });
    const api = createHubApi(transport);

    await expect(api.getPreferences()).rejects.toMatchObject({
      name: "HubApiError",
      status: 409,
      code: "revision_conflict",
      revision: 9,
      requestId: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
    });
    mode = "forbidden";
    try {
      await api.queueTask("task-1", 2);
      expect.unreachable("expected error");
    } catch (error) {
      expect(error).toBeInstanceOf(HubApiError);
      expect((error as HubApiError).status).toBe(403);
      expect((error as HubApiError).code).toBe("insufficient_scope");
    }
    mode = "network";
    await expect(api.getBoard("project-1", {})).rejects.toMatchObject({
      code: "network_error",
      status: 0,
    });
    mode = "malformed";
    await expect(api.getSession()).rejects.toMatchObject({ status: 500, code: "unknown_error" });
  });

  it("exposes a deterministic fake API contract used by the UI tests", async () => {
    const api = createFakeHubApi();
    const session = await api.getSession();
    expect(session.principal.kind).toBe("session");
    const project = await api.createProject({ name: "New Project" });
    expect(project.name).toBe("New Project");
    expect((await api.listProjects()).some((item) => item.id === project.id)).toBe(true);
  });
});

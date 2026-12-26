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
  makeRunEvents,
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
  it("binds a human decision to the displayed run revision", async () => {
    const api = createHubApi(createFetchTransport({
      baseUrl: "https://atrium.example.test",
      fetchImpl: async (url, init) => {
        expect(String(url)).toBe("https://atrium.example.test/api/v1/runs/run-1/review");
        expect(new Headers(init?.headers).get("If-Match")).toBe('W/"7"');
        expect(JSON.parse(String(init?.body))).toEqual({ decision: "request_changes", feedback: "Revise" });
        return jsonResponse({ error: { code: "revision_conflict" } }, { status: 409 });
      },
    }));
    await expect(api.submitReview("run-1", { decision: "request_changes", feedback: "Revise" }, 7))
      .rejects.toMatchObject({ status: 409, code: "revision_conflict" });
  });

  it("only stops the run revision shown when the operator opened the dialog", async () => {
    const calls: RequestInit[] = [];
    const api = createHubApi(createFetchTransport({
      baseUrl: "https://atrium.example.test",
      fetchImpl: async (url, init) => {
        expect(String(url)).toBe("https://atrium.example.test/api/v1/runs/run-1/cancel");
        calls.push(init!);
        return jsonResponse({ error: { code: "revision_conflict", details: { revision: 6 } } }, { status: 409 });
      },
    }));
    await expect(api.cancelRun("run-1", "Pause for inspection", 5))
      .rejects.toMatchObject({ status: 409, code: "revision_conflict", revision: 6 });
    expect(new Headers(calls[0]?.headers).get("If-Match")).toBe('W/"5"');
    expect(JSON.parse(String(calls[0]?.body))).toEqual({ reason: "Pause for inspection" });
  });

  it("rejects partial or cross-project board pages before caching them", async () => {
    const snapshot = loadBoardFixture();
    for (const body of [
      { ...snapshot, counts: undefined },
      { ...snapshot, counts: { ...snapshot.counts, backlog: null } },
      { ...snapshot, items: null },
      { ...snapshot, project_id: "another-project" },
    ]) {
      const api = createHubApi(createFetchTransport({
        baseUrl: "https://atrium.example.test",
        fetchImpl: async () => jsonResponse(body),
      }));
      await expect(api.getBoard(snapshot.project_id, { tab: "queued", cursor: "next" }))
        .rejects.toMatchObject({ status: 502, code: "invalid_server_response" });
    }
  });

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

  it("wires task and project CRUD endpoints with expected revisions", async () => {
    const calls: Array<{ url: string; method: string; body: unknown }> = [];
    const project = makeProject({ revision: 3 });
    const task = {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e44",
      project_id: project.id,
      title: "Task",
      kind: "implementation",
      status: "backlog",
      priority: 1,
      attempts_used: 0,
      max_attempts: 3,
      infrastructure_attempts: 0,
      same_signature_streak: 0,
      revision: 4,
      created_at: "2026-12-15T11:00:00.000Z",
      updated_at: "2026-12-15T11:05:00.000Z",
    };
    const fetchImpl = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? "GET";
      const body = init?.body ? JSON.parse(String(init.body)) : null;
      calls.push({ url, method, body });
      if (method === "POST" && url.endsWith(`/api/v1/projects/${project.id}/tasks`)) {
        return jsonResponse({ ...task, title: body.title });
      }
      if (method === "PATCH" && url.endsWith(`/api/v1/tasks/${task.id}`)) {
        return jsonResponse({ ...task, ...body, revision: 5 });
      }
      if (method === "PATCH" && url.endsWith(`/api/v1/tasks/${task.id}/feedback`)) {
        return jsonResponse({ task: { ...task, retry_guidance: body.retry_guidance, revision: 5 } });
      }
      if (method === "DELETE" && url.endsWith(`/api/v1/tasks/${task.id}`)) {
        return jsonResponse({ deleted: true, task_id: task.id });
      }
      if (method === "PATCH" && url.endsWith(`/api/v1/projects/${project.id}`)) {
        return jsonResponse({ ...project, ...body, revision: 4 });
      }
      if (method === "POST" && url.endsWith(`/api/v1/projects/${project.id}/restore`)) {
        return jsonResponse({ ...project, status: "active", revision: 4 });
      }
      if (method === "DELETE" && url.endsWith(`/api/v1/projects/${project.id}`)) {
        return jsonResponse({ deleted: true, project_id: project.id });
      }
      return jsonResponse({ error: { code: "not_found", message: "NotFound" } }, { status: 404 });
    });
    const api = createHubApi(
      createFetchTransport({ fetchImpl: fetchImpl as unknown as typeof fetch }),
    );

    const created = await api.createTask(project.id, {
      title: "Task",
      description: "desc",
      acceptance_criteria: "accept",
      kind: "audit",
      priority: 5,
      role_key: "reviewer",
    });
    expect(created.title).toBe("Task");
    expect(calls[0]).toMatchObject({
      url: `/api/v1/projects/${project.id}/tasks`,
      method: "POST",
      body: {
        title: "Task",
        description: "desc",
        acceptance_criteria: "accept",
        kind: "audit",
        priority: 5,
        role_key: "reviewer",
      },
    });

    const updated = await api.updateTask(task.id, {
      title: "Renamed",
      description: null,
      acceptance_criteria: "new accept",
      priority: 9,
      role_key: "programmer",
      expected_revision: 4,
    });
    expect(updated.title).toBe("Renamed");
    expect(calls[1]).toMatchObject({
      url: `/api/v1/tasks/${task.id}`,
      method: "PATCH",
      body: {
        title: "Renamed",
        description: null,
        acceptance_criteria: "new accept",
        priority: 9,
        role_key: "programmer",
        expected_revision: 4,
      },
    });

    const guidance = await api.updateRetryGuidance(task.id, {
      retry_guidance: "Try again",
      expected_revision: 5,
    });
    expect(guidance.retry_guidance).toBe("Try again");
    expect(calls[2]).toMatchObject({
      url: `/api/v1/tasks/${task.id}/feedback`,
      method: "PATCH",
      body: { retry_guidance: "Try again", expected_revision: 5 },
    });

    const deletedTask = await api.deleteTask(task.id);
    expect(deletedTask).toEqual({ deleted: true, task_id: task.id });
    expect(calls[3]).toMatchObject({
      url: `/api/v1/tasks/${task.id}`,
      method: "DELETE",
    });

    const updatedProject = await api.updateProject(project.id, {
      name: "Renamed project",
      repository_url: "https://github.com/acme/repo",
      verify_command: null,
      default_branch: "main",
      review_policy: "full_autonomy",
      expected_revision: 3,
    });
    expect(updatedProject.name).toBe("Renamed project");
    expect(calls[4]).toMatchObject({
      url: `/api/v1/projects/${project.id}`,
      method: "PATCH",
      body: {
        name: "Renamed project",
        repository_url: "https://github.com/acme/repo",
        verify_command: null,
        default_branch: "main",
        review_policy: "full_autonomy",
        expected_revision: 3,
      },
    });

    const restored = await api.restoreProject(project.id, 4);
    expect(restored.status).toBe("active");
    expect(calls[5]).toMatchObject({
      url: `/api/v1/projects/${project.id}/restore`,
      method: "POST",
      body: { expected_revision: 4 },
    });

    const deletedProject = await api.deleteProject(project.id);
    expect(deletedProject).toMatchObject({ deleted: true });
    expect(calls[6]).toMatchObject({
      url: `/api/v1/projects/${project.id}`,
      method: "DELETE",
    });
  });

  it("follows run event pagination cursors so late recovery events are loaded", async () => {
    const [started] = makeRunEvents();
    const recovery = {
      ...makeRunEvents()[1]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ec2",
      seq: 120,
      type: "run.event",
      payload: {
        event_type: "run.infrastructure_failure",
        failure_class: "infrastructure",
        failure_reason: "lease_expired",
        outcome: "auto_takeover",
        task_status: "ready",
        next_command_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ed2",
      },
    };
    const urls: string[] = [];
    const fetchImpl = vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      urls.push(url);
      if (url.includes("cursor=cursor-page-2")) {
        return jsonResponse({ items: [recovery], has_more: false });
      }
      return jsonResponse({
        items: [started],
        has_more: true,
        next_cursor: "cursor-page-2",
      });
    });
    const api = createHubApi(
      createFetchTransport({
        baseUrl: "https://atrium.example.test",
        fetchImpl: fetchImpl as unknown as typeof fetch,
      }),
    );

    const events = await api.listRunEvents("run-1");
    expect(events.map((event) => event.seq)).toEqual([1, 120]);
    expect(events.at(-1)?.payload.outcome).toBe("auto_takeover");
    expect(urls).toEqual([
      "https://atrium.example.test/api/v1/runs/run-1/events?limit=50",
      "https://atrium.example.test/api/v1/runs/run-1/events?limit=50&cursor=cursor-page-2",
    ]);
  });

  it("loads every run event page past the former fixed page cap and stops on a repeated cursor", async () => {
    const [template] = makeRunEvents();
    const urls: string[] = [];
    const pageCount = 25;
    const fetchImpl = vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      urls.push(url);
      const match = /[?&]cursor=page-(\d+)/.exec(url);
      const page = match ? Number(match[1]) : 1;
      const item = {
        ...template!,
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e${String(page).padStart(2, "0")}`,
        seq: page,
      };
      return jsonResponse({
        items: [item],
        has_more: page < pageCount,
        next_cursor: page < pageCount ? `page-${page + 1}` : undefined,
      });
    });
    const api = createHubApi(
      createFetchTransport({
        baseUrl: "https://atrium.example.test",
        fetchImpl: fetchImpl as unknown as typeof fetch,
      }),
    );

    const events = await api.listRunEvents("run-1");
    expect(events).toHaveLength(pageCount);
    expect(events.map((event) => event.seq)).toEqual(
      Array.from({ length: pageCount }, (_, index) => index + 1),
    );
    expect(urls).toHaveLength(pageCount);

    const repeatedUrls: string[] = [];
    const repeatedFetch = vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      repeatedUrls.push(url);
      if (url.includes("cursor=stuck")) {
        return jsonResponse({
          items: [{ ...template!, seq: 2 }],
          has_more: true,
          next_cursor: "stuck",
        });
      }
      return jsonResponse({
        items: [{ ...template!, seq: 1 }],
        has_more: true,
        next_cursor: "stuck",
      });
    });
    const repeatedApi = createHubApi(
      createFetchTransport({
        baseUrl: "https://atrium.example.test",
        fetchImpl: repeatedFetch as unknown as typeof fetch,
      }),
    );
    const repeatedEvents = await repeatedApi.listRunEvents("run-1");
    expect(repeatedEvents.map((event) => event.seq)).toEqual([1, 2]);
    expect(repeatedUrls).toHaveLength(2);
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

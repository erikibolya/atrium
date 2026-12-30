import test from "node:test";
import { createHash } from "node:crypto";
import assert from "node:assert/strict";
import { ApiError, AtriumApi, isRetryableApiError } from "../src/lib/api.ts";
import { draftToUploadMetadata } from "../src/lib/annotation-bridge.ts";
import {
  BASE_TIME,
  IDS,
  VALID_PAT,
  intakeResponse,
  intakeSource,
  makeDraft,
  makePngBytes,
  toArrayBuffer,
  validAuthMe,
} from "./helpers.ts";

type FetchCall = { url: string; init: RequestInit };

function mockFetch(handler: (url: string, init: RequestInit) => Response | Promise<Response>) {
  const calls: FetchCall[] = [];
  const impl = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url =
      typeof input === "string" ? input : input instanceof URL ? input.toString() : input.url;
    const options = init ?? {};
    calls.push({ url, init: options });
    return handler(url, options);
  }) as typeof fetch;
  return { impl, calls };
}

function jsonResponse(body: unknown, status = 200, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json", ...headers },
  });
}

function envelopeError(
  status: number,
  code: string,
  message: string,
  extra: Record<string, unknown> = {},
  headers: Record<string, string> = {},
) {
  return jsonResponse(
    {
      error: {
        code,
        message,
        request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
        retryable: status === 429 || status === 503,
        ...extra,
      },
    },
    status,
    headers,
  );
}

test("testConnection probes /health/live, /api/v1/auth/me and projects with a Bearer token", async () => {
  const { impl, calls } = mockFetch((url) => {
    if (url.endsWith("/health/live")) {
      return jsonResponse({ status: "ok", server_time: BASE_TIME });
    }
    if (url.endsWith("/api/v1/auth/me")) {
      return jsonResponse(validAuthMe());
    }
    if (url.endsWith("/api/v1/projects?limit=50")) {
      return jsonResponse({
        items: [
          { id: IDS.project, name: "Atrium", slug: "atrium", status: "active" },
        ],
        next_cursor: null,
        has_more: false,
      });
    }
    return jsonResponse({ error: { code: "not_found", message: "no route" } }, 404);
  });
  const api = new AtriumApi({ serverUrl: "https://atrium.test/", token: VALID_PAT, fetchImpl: impl });
  const result = await api.testConnection();
  assert.equal(result.ok, true);
  assert.equal(result.server_time, BASE_TIME);
  assert.equal(result.auth.kind, "pat");
  assert.equal(result.auth.display_name, "Erik Example");
  assert.equal(result.auth.email, "erik@atrium.test");
  assert.deepEqual(result.auth.scopes.includes("capture:write"), true);
  assert.equal(result.auth.read_only, false);
  assert.deepEqual(result.projects, [
    { id: IDS.project, name: "Atrium", slug: "atrium", status: "active", role: "member" },
  ]);
  assert.equal(calls.length, 3);
  assert.equal(calls[0]!.url, "https://atrium.test/health/live");
  assert.equal(calls[0]!.init.method, "GET");
  assert.equal(calls[0]!.init.credentials, "omit");
  assert.equal((calls[0]!.init.headers as Record<string, string>).Authorization, undefined);
  assert.equal(calls[1]!.url, "https://atrium.test/api/v1/auth/me");
  assert.equal((calls[1]!.init.headers as Record<string, string>).Authorization, `Bearer ${VALID_PAT}`);
  assert.equal(calls[1]!.init.credentials, "omit");
  assert.equal(calls[2]!.url, "https://atrium.test/api/v1/projects?limit=50");
  assert.equal((calls[2]!.init.headers as Record<string, string>).Authorization, `Bearer ${VALID_PAT}`);
  assert.equal(JSON.stringify(calls).includes("atrium.test/?"), false);
  assert.equal(calls.some((call) => call.url.includes(VALID_PAT)), false);
});

test("auth-required and network failures produce typed ApiErrors without calling fetch for missing token", async () => {
  const { impl, calls } = mockFetch(() => jsonResponse({}));
  const noToken = new AtriumApi({ serverUrl: "https://atrium.test", fetchImpl: impl });
  const health = await noToken.healthLive();
  assert.deepEqual(health, {});
  assert.equal(calls.length, 1);
  await assert.rejects(
    () => noToken.listProjects(),
    (error: unknown) =>
      error instanceof ApiError &&
      error.code === "auth_required" &&
      error.status === 401 &&
      error.retryable === false &&
      isRetryableApiError(error) === false,
  );
  assert.equal(calls.length, 1);

  const broken = new AtriumApi({
    serverUrl: "https://atrium.test/app",
    token: VALID_PAT,
    fetchImpl: async () => {
      throw new TypeError("fetch failed with " + VALID_PAT);
    },
  });
  await assert.rejects(
    () => broken.listProjects(),
    (error: unknown) =>
      error instanceof ApiError &&
      error.code === "network_error" &&
      error.status === 0 &&
      error.retryable === true &&
      isRetryableApiError(error) === true &&
      error.message === "Could not reach Atrium at https://atrium.test." &&
      !error.message.includes(VALID_PAT),
  );
});

test("Atrium error envelopes are parsed and token echoes are redacted", async () => {
  const { impl } = mockFetch(() =>
    jsonResponse(
      {
        error: {
          code: "validation_failed",
          message: `Bad request with ${VALID_PAT}`,
          request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
          retryable: false,
          details: { issues: [{ location: "body", path: "/title", code: "too_long", message: "x" }] },
        },
      },
      422,
    ),
  );
  const api = new AtriumApi({ serverUrl: "https://atrium.test", token: VALID_PAT, fetchImpl: impl });
  await assert.rejects(
    () => api.listProjects(),
    (error: unknown) =>
      error instanceof ApiError &&
      error.status === 422 &&
      error.code === "validation_failed" &&
      error.requestId === "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99" &&
      error.retryable === false &&
      error.message.includes("[REDACTED]") &&
      !error.message.includes(VALID_PAT) &&
      (error.details as { issues: unknown[] }).issues.length === 1,
  );

  const legacy = new AtriumApi({
    serverUrl: "https://atrium.test",
    token: VALID_PAT,
    fetchImpl: async () => jsonResponse({ error: "unauthorized" }, 401),
  });
  await assert.rejects(
    () => legacy.testConnection(),
    (error: unknown) =>
      error instanceof ApiError &&
      error.status === 401 &&
      error.code === "http_401" &&
      error.message === "unauthorized",
  );

  const textFailure = new AtriumApi({
    serverUrl: "https://atrium.test",
    token: VALID_PAT,
    fetchImpl: async () => new Response("gateway exploded", { status: 502 }),
  });
  await assert.rejects(
    () => textFailure.listProjects(),
    (error: unknown) =>
      error instanceof ApiError && error.status === 502 && error.message === "gateway exploded",
  );
});

test("typed API errors cover 401/403/404/409/413/429 and retry metadata", async () => {
  const cases: Array<{
    status: number;
    code: string;
    extra?: Record<string, unknown>;
    headers?: Record<string, string>;
    retryable: boolean;
    retryAfterMs?: number;
  }> = [
    { status: 401, code: "invalid_token", retryable: false },
    { status: 403, code: "insufficient_scope", retryable: false },
    { status: 404, code: "not_found", retryable: false },
    { status: 409, code: "idempotency_conflict", retryable: false },
    {
      status: 413,
      code: "payload_too_large",
      extra: { details: { max_bytes: 25 * 1024 * 1024 } },
      retryable: false,
    },
    { status: 429, code: "rate_limited", headers: { "retry-after": "12" }, retryable: true, retryAfterMs: 12_000 },
  ];
  for (const entry of cases) {
    const api = new AtriumApi({
      serverUrl: "https://atrium.test",
      token: VALID_PAT,
      fetchImpl: async () =>
        envelopeError(entry.status, entry.code, `failed ${entry.code}`, entry.extra ?? {}, entry.headers ?? {}),
    });
    await assert.rejects(
      () => api.listProjects(),
      (error: unknown) => {
        assert.ok(error instanceof ApiError);
        assert.equal(error.status, entry.status);
        assert.equal(error.code, entry.code);
        assert.equal(error.retryable, entry.retryable);
        assert.equal(isRetryableApiError(error), entry.retryable);
        if (entry.retryAfterMs !== undefined) assert.equal(error.retryAfterMs, entry.retryAfterMs);
        return true;
      },
    );
  }
  // Retry-After header on 429 is converted into details.retry_after_ms.
  const withHeader = new AtriumApi({
    serverUrl: "https://atrium.test",
    token: VALID_PAT,
    fetchImpl: async () =>
      jsonResponse(
        {
          error: {
            code: "rate_limited",
            message: "slow down",
            request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
            retryable: true,
          },
        },
        429,
        { "retry-after": "7" },
      ),
  });
  await assert.rejects(
    () => withHeader.listProjects(),
    (error: unknown) =>
      error instanceof ApiError &&
      error.retryAfterMs === 7_000 &&
      (error.details as { retry_after_ms?: number }).retry_after_ms === 7_000,
  );
});

test("unexpected projects/auth responses yield invalid_response", async () => {
  const api = new AtriumApi({
    serverUrl: "https://atrium.test",
    token: VALID_PAT,
    fetchImpl: async () => jsonResponse({ projects: [] }),
  });
  await assert.rejects(
    () => api.listProjects(),
    (error: unknown) =>
      error instanceof ApiError && error.code === "invalid_response" && error.status === 502,
  );
  const badMe = new AtriumApi({
    serverUrl: "https://atrium.test",
    token: VALID_PAT,
    fetchImpl: async () => jsonResponse("not-an-object"),
  });
  await assert.rejects(
    () => badMe.getMe(),
    (error: unknown) => error instanceof ApiError && error.code === "invalid_response",
  );
});

test("submitCapture sends P5-02 multipart metadata + media with idempotency headers", async () => {
  const { impl, calls } = mockFetch(() =>
    jsonResponse(
      {
        capture: { id: IDS.capture, kind: "screenshot", project_id: IDS.project },
        round: { id: IDS.round, kind: "intake", round_number: 1 },
        uploaded_parts: [{ part_name: "media", artifact_id: IDS.capture }],
      },
      201,
    ),
  );
  const ids = ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e61", "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e62"];
  let index = 0;
  const api = new AtriumApi({
    serverUrl: "https://atrium.test",
    token: VALID_PAT,
    fetchImpl: impl,
    newId: () => ids[index++]!,
  });
  const draft = makeDraft({ summary: "Checkout overlap" });
  const metadata = draftToUploadMetadata(draft, { task_id: IDS.task });
  const imageBytes = makePngBytes(1440, 900);
  const imageBlob = new Blob([toArrayBuffer(imageBytes)], { type: "image/png" });
  const result = await api.submitCapture({
    projectId: IDS.project,
    submission: metadata,
    imageBlob,
  });
  assert.equal(result.capture_id, IDS.capture);
  assert.equal(result.round_id, IDS.round);
  assert.equal(result.uploaded_parts.length, 1);
  assert.equal(calls.length, 1);
  const call = calls[0]!;
  assert.equal(call.url, `https://atrium.test/api/v1/projects/${IDS.project}/captures`);
  assert.equal(call.url.includes(VALID_PAT), false);
  assert.equal(call.init.method, "POST");
  const headers = call.init.headers as Record<string, string>;
  assert.equal(headers.Authorization, `Bearer ${VALID_PAT}`);
  assert.equal(headers["Idempotency-Key"], ids[0]);
  assert.equal(headers["X-Request-Id"], ids[1]);
  assert.equal(headers["Content-Type"], undefined);
  assert.equal(call.init.credentials, "omit");
  assert.ok(call.init.body instanceof FormData);
  const form = call.init.body as FormData;
  const parts = [...form.keys()];
  assert.deepEqual(parts, ["metadata", "media"]);
  const metadataText = form.get("metadata");
  assert.equal(typeof metadataText, "string");
  const parsed = JSON.parse(metadataText as string);
  assert.equal(parsed.schema_version, 1);
  assert.equal(parsed.kind, "screenshot");
  assert.equal(parsed.source, "extension");
  assert.equal(parsed.page_title, "Checkout");
  assert.equal(parsed.summary, "Checkout overlap");
  assert.equal(parsed.task_id, IDS.task);
  assert.equal(parsed.source_client, "extension");
  assert.deepEqual(parsed.viewport, draft.viewport);
  assert.deepEqual(parsed.media, { width: 1440, height: 900 });
  assert.deepEqual(parsed.annotations, []);
  assert.equal("draft_id" in parsed, false);
  assert.equal("image_data_url" in parsed, false);
  assert.equal("project_id" in parsed, false);
  assert.equal("upload_state" in parsed, false);
  assert.equal("duration_ms" in parsed.media, false);
  assert.equal(JSON.stringify(parsed).includes("data:image/png"), false);
  assert.equal(JSON.stringify(parsed).includes(VALID_PAT), false);
  const media = form.get("media");
  assert.ok(media instanceof Blob);
  assert.equal(media.type, "image/png");
  assert.equal(media.size, imageBytes.length);
  assert.equal((media as File).name, "capture.png");
});

test("submitCapture validates project/idempotency and handles unexpected success responses", async () => {
  const { impl, calls } = mockFetch(() => new Response(null, { status: 204 }));
  const api = new AtriumApi({ serverUrl: "https://atrium.test", token: VALID_PAT, fetchImpl: impl });
  const submission = draftToUploadMetadata(makeDraft());
  const blob = new Blob(["png"], { type: "image/png" });
  await assert.rejects(
    () => api.submitCapture({ projectId: "   ", submission, imageBlob: blob }),
    (error: unknown) =>
      error instanceof ApiError && error.code === "validation_failed" && error.status === 422,
  );
  assert.equal(calls.length, 0);
  await assert.rejects(
    () => api.submitCapture({ projectId: IDS.project, submission, imageBlob: blob }),
    (error: unknown) => error instanceof ApiError && error.code === "invalid_response",
  );
  const okFetch = mockFetch(() =>
    jsonResponse({ capture: { id: IDS.capture }, round: { id: IDS.round } }, 201),
  );
  const api2 = new AtriumApi({ serverUrl: "https://atrium.test", token: VALID_PAT, fetchImpl: okFetch.impl });
  const result = await api2.submitCapture({
    projectId: IDS.project,
    submission,
    imageBlob: blob,
    idempotencyKey: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e63",
  });
  assert.equal(result.capture_id, IDS.capture);
  assert.equal(result.round_id, IDS.round);
  const headers = okFetch.calls[0]!.init.headers as Record<string, string>;
  assert.equal(headers["Idempotency-Key"], "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e63");
  assert.match(
    headers["X-Request-Id"]!,
    /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/,
  );
  assert.equal(BASE_TIME.length, 24);
});

test("task search stays within the project, encodes one query and only returns selectable summaries", async () => {
  const task = { id: IDS.task, title: "Číslo + číslo", project_id: IDS.project, kind: "visual_task", status: "backlog" };
  const search = "Číslo + číslo &limit=400?#=%";
  const { impl, calls } = mockFetch(() => jsonResponse({ items: [
    { ...task, description: "Internal" },
    { ...task, id: IDS.user, project_id: IDS.round, title: "Other project" },
    { ...task, id: IDS.draft, kind: "design_study" },
    { ...task, id: "local" },
    { ...task, title: "Duplicate" },
  ] }));
  const api = new AtriumApi({ serverUrl: "https://atrium.test/sub", token: VALID_PAT, fetchImpl: impl });
  assert.deepEqual(await api.listTasks(IDS.project, 50, search),
    [{ id: IDS.task, title: task.title, kind: task.kind, status: task.status }]);
  const url = new URL(calls[0]!.url);
  assert.equal(url.pathname, `/sub/api/v1/projects/${IDS.project}/tasks`);
  assert.deepEqual([...url.searchParams], [["limit", "50"], ["q", search]]);
  assert.equal(url.hash, "");
  for (const q of [VALID_PAT, "a\nb", "abc\0", "x".repeat(201)]) {
    await assert.rejects(api.listTasks(IDS.project, 50, q), { code: "validation_failed" });
  }
  await assert.rejects(api.request("/api/v1/auth/me", { taskSearch: search }));
  await assert.rejects(api.request("/api/v1/auth/me", { commentCursor: "abc" }));
  assert.equal(calls.length, 1);
});

test("checking an older destination requires exactly that task and project, and drops private fields", async () => {
  const summary = { id: IDS.task, title: "Older issue", kind: "visual_task", status: "backlog" };
  const detail = { ...summary, project_id: IDS.project, description: VALID_PAT };
  const { impl, calls } = mockFetch(() => jsonResponse(detail));
  const api = new AtriumApi({ serverUrl: "https://atrium.test", token: VALID_PAT, fetchImpl: impl });
  assert.deepEqual(await api.taskById(IDS.project, IDS.task), summary);
  assert.equal(calls[0]?.url, `https://atrium.test/api/v1/tasks/${IDS.task}`);
  assert.equal(calls[0]?.init.method, "GET");
  await assert.rejects(api.taskById(IDS.project, "local"));
  assert.equal(calls.length, 1);
  for (const change of [{ id: IDS.user }, { project_id: undefined }, { project_id: IDS.user },
    { title: " " }, { kind: "design_study" }, { kind: undefined }, { status: undefined }]) {
    await assert.rejects(client({ ...detail, ...change }).taskById(IDS.project, IDS.task), invalid);
  }
});

test("an opaque cursor can only extend an authenticated comment page", async () => {
  const { impl, calls } = mockFetch(() => jsonResponse({ items: [] }));
  const api = new AtriumApi({ serverUrl: "https://atrium.test", token: VALID_PAT, fetchImpl: impl });
  const path = `/api/v1/tasks/${IDS.task}/comments?limit=50`;
  await api.request(path, { commentCursor: "abc_123-test" });
  assert.equal(calls[0]?.url, `https://atrium.test${path}&cursor=abc_123-test`);
  for (const commentCursor of ["", "a&b", "a".repeat(1025), VALID_PAT]) {
    await assert.rejects(api.request(path, { commentCursor }));
  }
  await assert.rejects(api.request(path, { commentCursor: "abc", auth: false }));
  await assert.rejects(api.request(path, { commentCursor: "abc", method: "POST" }));
  assert.equal(calls.length, 1);
});

test("intake checks project, task, capture and distinct submitted round before acknowledging a link", async () => {
  const data = intakeResponse();
  for (const change of [{ id: IDS.round }, { id: IDS.capture }, { id: "local" }, { id: undefined },
    { capture_id: IDS.draft }, { task_id: IDS.draft }, { project_id: IDS.draft }, { kind: "proof" },
    { status: "draft" }, { round_number: 0 }, { run_id: IDS.draft }, { previous_round_id: IDS.draft },
    { round_number: 2, previous_round_id: null }, { error: "bad" }]) {
    const round = { ...data.round, ...change };
    await assert.rejects(client({ ...data, round }).createTaskFromCapture(intakeSource, { title: "Test" }), invalid);
    await assert.rejects(client(round).attachCaptureToTask(intakeSource, { task_id: IDS.task }), invalid);
  }
  for (const change of [{ id: IDS.draft }, { title: "" }, { kind: "design_study" }, { status: "ready" },
    { created_by: IDS.draft }, { project_id: IDS.draft }]) {
    await assert.rejects(client({ ...data, task: { ...data.task, ...change } })
      .createTaskFromCapture(intakeSource, { title: "Test" }), invalid);
  }
  for (const change of [{ role_key: "programmer" }, { priority: 1 }, { priority: undefined }, { role_key: null }]) {
    await assert.rejects(client({ ...data, task: { ...data.task, priority: 0, role_key: "qa", ...change } })
      .createTaskFromCapture(intakeSource, { title: "Fix overlap", priority: 0, role_key: "qa" }), invalid);
  }
  for (const change of [{ task_id: IDS.draft }, { round_id: IDS.draft }, { capture_id: IDS.draft },
    { kind: "attached" }, { project_id: IDS.draft }]) {
    await assert.rejects(client({ ...data, link: { ...data.link, ...change } })
      .createTaskFromCapture(intakeSource, { title: "Test" }), invalid);
  }
  await assert.rejects(client({ round: data.round }).attachCaptureToTask(intakeSource, { task_id: IDS.task }), invalid);
  const next = { ...data.round, round_number: 2, previous_round_id: IDS.draft };
  const result = await client(next).attachCaptureToTask(intakeSource, { task_id: IDS.task });
  assert.deepEqual(result, { task_id: IDS.task, round_id: IDS.taskRound });
});

test("task intake client methods use P5-02/P5-07 routes and never put tokens in URLs or bodies", async () => {
  const { impl, calls } = mockFetch((url) => {
    if (url.includes("/tasks?limit=50")) {
      return jsonResponse({
        items: [
          { id: IDS.task, project_id: IDS.project, title: "Fix overlap", kind: "visual_task", status: "backlog" },
          { title: "missing id" },
        ],
        has_more: false,
      });
    }
    if (url.endsWith(`/api/v1/captures/${IDS.capture}/task`)) {
      return jsonResponse(intakeResponse());
    }
    if (url.endsWith(`/api/v1/captures/${IDS.capture}/attach`)) {
      return jsonResponse(intakeResponse().round);
    }
    if (url.endsWith(`/api/v1/tasks/${IDS.task}/rounds`)) {
      return jsonResponse({ round: { id: IDS.round } });
    }
    if (url.endsWith(`/api/v1/projects/${IDS.project}/captures/uploads`)) {
      return jsonResponse({ max_media_bytes_for_kind: 26214400, metadata_part: "metadata" });
    }
    return envelopeError(404, "not_found", "no route");
  });
  const ids = Array.from({ length: 12 }, (_, i) => `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(i).padStart(2, "0")}`);
  let index = 0;
  const api = new AtriumApi({
    serverUrl: "https://atrium.test",
    token: VALID_PAT,
    fetchImpl: impl,
    newId: () => ids[index++]!,
  });
  const tasks = await api.listTasks(IDS.project);
  assert.deepEqual(tasks, [{ id: IDS.task, title: "Fix overlap", kind: "visual_task", status: "backlog" }]);

  const created = await api.createTaskFromCapture(intakeSource, {
    title: "Fix overlap",
    description: "From capture",
  });
  assert.equal(created.task_id, IDS.task);
  assert.deepEqual(created, { task_id: IDS.task, round_id: IDS.taskRound, task_title: "Fix overlap" });
  const createCall = calls.at(-1)!;
  assert.equal(createCall.url, `https://atrium.test/api/v1/captures/${IDS.capture}/task`);
  assert.equal(createCall.init.method, "POST");
  const createHeaders = createCall.init.headers as Record<string, string>;
  assert.equal(createHeaders.Authorization, `Bearer ${VALID_PAT}`);
  assert.equal(createHeaders["Idempotency-Key"], `extension-task:${IDS.capture}`);
  assert.equal(createHeaders["Content-Type"], "application/json");
  const createBody = JSON.parse(String(createCall.init.body));
  assert.deepEqual(createBody, { title: "Fix overlap", description: "From capture" });
  assert.equal(JSON.stringify(createBody).includes(VALID_PAT), false);

  await api.attachCaptureToTask(intakeSource, { task_id: IDS.task, summary: "Looks broken" });
  const attachCall = calls.at(-1)!;
  assert.equal(new Headers(attachCall.init.headers).get("Idempotency-Key"), `extension-task:${IDS.capture}`);
  assert.equal(attachCall.url, `https://atrium.test/api/v1/captures/${IDS.capture}/attach`);
  assert.deepEqual(JSON.parse(String(attachCall.init.body)), {
    task_id: IDS.task,
    summary: "Looks broken",
  });

  await api.createRoundForTask(IDS.task, { capture_id: IDS.capture, kind: "revision" });
  assert.equal(calls.at(-1)!.url, `https://atrium.test/api/v1/tasks/${IDS.task}/rounds`);
  assert.deepEqual(JSON.parse(String(calls.at(-1)!.init.body)), {
    capture_id: IDS.capture,
    kind: "revision",
  });

  const init = await api.initUpload(IDS.project, { kind: "screenshot", source: "extension", declared_size_bytes: 1234 });
  assert.equal(init.metadata_part, "metadata");
  assert.equal(calls.at(-1)!.url, `https://atrium.test/api/v1/projects/${IDS.project}/captures/uploads`);

  for (const call of calls) {
    assert.equal(call.url.includes(VALID_PAT), false);
    assert.equal(String(call.init.body ?? "").includes(VALID_PAT), false);
    assert.equal(call.init.credentials, "omit");
    assert.equal(call.init.cache, "no-store");
    assert.equal(call.init.redirect, "error");
  }
  await assert.rejects(
    () => api.request("https://evil.test/steal"),
    (error: unknown) => error instanceof ApiError && error.code === "malformed_request",
  );
  await assert.rejects(
    () => api.createTaskFromCapture(intakeSource, { title: "   " }),
    (error: unknown) => error instanceof ApiError && error.code === "validation_failed",
  );
});

const serverUrl = "https://atrium.test/sub";
function client(response: unknown) {
  return new AtriumApi({ serverUrl, token: VALID_PAT, fetchImpl: async () => jsonResponse(response) });
}
const invalid = (error: unknown) => error instanceof ApiError && error.code === "invalid_response";

test("all requests stay under the configured prefix and refuse redirects", async () => {
  const { impl, calls } = mockFetch(() => jsonResponse({}));
  const api = new AtriumApi({ serverUrl, token: VALID_PAT, fetchImpl: impl });
  for (const path of ["/../x", "/%2e%2e/x", "/api/v1/../../x", "/\\other.test", "/api/v1/%252e%252e%252fx", "/api/v1/a#b", "/api/v1/a\nb"]) {
    await assert.rejects(api.request(path), { code: "malformed_request" });
  }
  assert.equal(calls.length, 0);
  await api.healthLive();
  assert.equal(calls[0]!.url, `${serverUrl}/health/live`);
  assert.equal(calls[0]!.init.redirect, "error");
  assert.equal(calls[0]!.init.cache, "no-store");
  for (const props of [{ redirected: true }, { url: "https://other.test/sub/health/live" }, { url: "https://atrium.test/health/live" }]) {
    const response = jsonResponse({});
    for (const [key, value] of Object.entries(props)) Object.defineProperty(response, key, { value });
    await assert.rejects(new AtriumApi({ serverUrl, fetchImpl: async () => response }).healthLive(), invalid);
  }
});

test("deadline aborts a stalled body and reports retryable transport errors", async () => {
  let cancelled = false;
  const options = { serverUrl, timeoutMs: 15, fetchImpl: async () => new Response(new ReadableStream({
    start(controller) { controller.enqueue(new Uint8Array([123])); },
    cancel() { cancelled = true; },
  })) };
  const api = new AtriumApi(options);
  await assert.rejects(Promise.race([api.healthLive(), new Promise(resolve => setTimeout(resolve, 150))]), isRetryableApiError);
  assert.ok(cancelled);
});

test("reject non-JSON success and bound decoded response bytes despite incorrect content-length", async () => {
  for (const body of ["ok", JSON.stringify("é".repeat(4 * 1024 * 1024))]) {
    const api = new AtriumApi({ serverUrl, fetchImpl: async () => new Response(body, { headers: { "content-length": "2" } }) });
    await assert.rejects(api.healthLive(), invalid);
  }
});

test("Retry-After dates and zero delays survive malformed details; diagnostics omit PAT echoes", async () => {
  const date = new Date(Date.now() + 60_000).toUTCString();
  for (const header of [date, "0", "1.5", "-1"]) {
    const api = new AtriumApi({ serverUrl, token: VALID_PAT, fetchImpl: async () =>
      envelopeError(429, VALID_PAT, VALID_PAT, { request_id: VALID_PAT, details: { retry_after_ms: "bad", [VALID_PAT]: [VALID_PAT] } }, { "retry-after": header }) });
    await assert.rejects(api.healthLive(), (error: unknown) => {
      assert.ok(error instanceof ApiError);
      assert.ok(!JSON.stringify(error).includes(VALID_PAT));
      if (header === date) assert.ok(Math.abs(error.retryAfterMs! - (Date.parse(date) - Date.now())) < 500);
      else assert.equal(error.retryAfterMs, header === "0" ? 0 : null);
      return true;
    });
  }
});

test("pairing requires an active account with consistent global roles and unambiguous project grants", async () => {
  const { account, principal, available_projects: [project] } = validAuthMe();
  for (const change of [{ status: "disabled" }, { status: undefined }, { global_role: "unknown" },
    { global_role: undefined }, { global_role: "member" }]) {
    await assert.rejects(client(validAuthMe({ account: { ...account, ...change } })).getMe(), invalid);
  }
  for (const global_role of ["unknown", null, undefined]) {
    await assert.rejects(client(validAuthMe({
      account: { ...account, global_role }, principal: { ...principal, global_role },
    })).getMe(), invalid);
  }
  for (const change of [{ role: "other" }, { status: "pending" }, { status: undefined }]) {
    await assert.rejects(client(validAuthMe({ available_projects: [{ ...project, ...change }] })).getMe(), invalid);
  }
  await assert.rejects(client(validAuthMe({ available_projects: [project, { ...project, role: "viewer" }] })).getMe(), invalid);
  await assert.rejects(client({ items: [project, { ...project, status: "archived" }] }).listProjects(), invalid);
  for (const global_role of ["owner", "admin", "member"]) {
    const me = await client(validAuthMe({
      account: { ...account, global_role }, principal: { ...principal, global_role },
      available_projects: [{ ...project, role: global_role === "member" ? "tester" : undefined }],
    })).getMe();
    assert.equal(me.global_role, global_role);
  }
});

test("only /auth/me grants project roles and either project response may close writes", async () => {
  const { account, principal, available_projects: [project] } = validAuthMe();
  for (const source of ["auth", "list", "neither", "missing"]) {
    const auth = validAuthMe({
      account: { ...account, global_role: "member" }, principal: { ...principal, global_role: "member" },
      available_projects: source === "missing" ? [] :
        [{ ...project, status: source === "auth" ? "archived" : "active", role: "tester" }],
    });
    const { impl } = mockFetch(url => jsonResponse(url.endsWith("/auth/me") ? auth : {
      items: [{ ...project, status: source === "list" ? "archived" : "active", role: "manager" }],
    }));
    const result = await new AtriumApi({ serverUrl, token: VALID_PAT, fetchImpl: impl }).testConnection();
    assert.equal(result.projects[0]?.status, ["auth", "list"].includes(source) ? "archived" : "active");
    assert.equal(result.projects[0]?.role ?? null, source === "missing" ? null : "tester");
  }
});

test("reject malformed PAT principal and project records instead of dropping invalid scopes or ids", async () => {
  await assert.rejects(client(validAuthMe({ available_projects: [{ id: IDS.task, name: "Outside grant" }] })).getMe(), invalid);
  for (const principal of [{}, ...[{ account_id: IDS.task }, { kind: "session" }, { scopes: [1] }, { read_only: "false" }, { project_ids: ["x"] }].map(change => ({ ...validAuthMe().principal, ...change }))]) {
    await assert.rejects(client(validAuthMe({ principal })).getMe(), invalid);
  }
  for (const item of [{ name: "missing id" }, { id: "../x" }, { id: IDS.project, name: 7 }]) {
    await assert.rejects(client({ items: [item] }).listProjects(), invalid);
  }
});

test("only coherent nested UUIDv7 capture/round receipts acknowledge an upload", async () => {
  const submission = draftToUploadMetadata(makeDraft(), { task_id: IDS.task });
  const input = { projectId: IDS.project, submission, mediaBlob: new Blob(["png"], { type: "image/png" }) };
  const part = { part_name: "media", artifact_id: IDS.draft, mime: "image/png", size_bytes: 3,
    sha256: "sha256:8f8cbb7dcf46e0bc7d53265749a6c17d116093a6ba95e442764060c76fd4a86c" };
  const capture = { id: IDS.capture, project_id: IDS.project, task_id: IDS.task, round_id: IDS.round, source: "extension", kind: "screenshot",
    media: { ...part, ...submission.media, duration_ms: null, frame_count: null, fps: null }, trace_artifact_id: null };
  const round = { id: IDS.round, capture_id: IDS.capture, task_id: IDS.task, project_id: IDS.project, kind: "intake", artifacts: [{ kind: "screenshot", artifact_id: part.artifact_id, sha256: part.sha256 }] };
  const receipt = { capture, round, uploaded_parts: [part] };
  await assert.rejects(client(receipt).submitCapture({ ...input, mediaBlob: new Blob(["abc"], { type: "image/png" }) }), invalid);
  const annotations = Array.from({ length: 500 }, (_, i) => ({
    id: `${IDS.draft.slice(0, -4)}${i.toString(16).padStart(4, "0")}`, type: "rectangle" as const,
    x: 0, y: 0, width: 0.1, height: 0.1, style: { color: "#123456", stroke_width: 0.01, opacity: 1 },
    note: "a".repeat(3950), author: { kind: "user" as const, id: IDS.user }, created_at: BASE_TIME,
  }));
  const annotated = { ...input, submission: { ...submission, annotations: annotations.map(({ author, created_at, ...shape }) => shape) } };
  assert.equal((await client({ ...receipt, capture: { ...capture, annotations } }).submitCapture(annotated)).round_id, IDS.round);
  await assert.rejects(client({ ...receipt, capture: { ...capture, annotations: [] } }).submitCapture(annotated), invalid);
  for (const change of [
    { capture: null, capture_id: IDS.capture }, { round: null, round_id: IDS.round },
    { capture_id: IDS.task }, { round_id: IDS.task }, { project_id: IDS.task }, { server_origin: "https://other.test" },
    { link: { task_id: IDS.user } }, { round: undefined }, { capture: undefined },
    { uploaded_parts: {} }, { uploaded_parts: [{ ...part, artifact_id: IDS.task }] },
    ...[{ id: "x" }, { id: IDS.capture.replace("-7", "-4") }, { source: "desktop" }, { kind: "video" }, { task_id: null },
      { project_id: IDS.task }, { round_id: IDS.project }, { media: null }, { media: { width: 1 } }, { media: { size_bytes: 4 } },
      { media: { mime: "image/jpeg" } }, { url: "https://other.test/" }].map(change => ({ capture: { ...capture, ...change } })),
    ...[{ id: "x" }, { capture_id: IDS.project }, { project_id: IDS.task }, { task_id: IDS.project }, { kind: "revision" },
      { artifacts: [{ kind: "screenshot", artifact_id: IDS.task }] }].map(change => ({ round: { ...round, ...change } })),
  ]) await assert.rejects(client({ ...receipt, ...change }).submitCapture(input), invalid, JSON.stringify(change));
  await assert.rejects(client(receipt).submitCapture({ ...input, submission: draftToUploadMetadata(makeDraft()) }), invalid);
  await assert.rejects(client(receipt).submitCapture({ ...input, projectId: "proj/1" }), { code: "validation_failed" });
});

test("video receipt verifies all three SHA-256 references in one bounded pass after checking trace metadata", async () => {
  const bytes = new Uint8Array(4 * 1024 * 1024 + 1);
  bytes[bytes.length - 1] = 123;
  const sha256 = `sha256:${createHash("sha256").update(bytes).digest("hex")}`;
  const mediaBlob = new Blob([bytes], { type: "video/webm;codecs=vp9" });
  let bytesRead = 0;
  mediaBlob.arrayBuffer = async () => { throw new Error("whole video read"); };
  mediaBlob.slice = (start, end) => {
    const slice = Blob.prototype.slice.call(mediaBlob, start, end);
    assert.ok(slice.size <= 4 * 1024 * 1024);
    bytesRead += slice.size;
    return slice;
  };
  const media = { width: 1440, height: 900, duration_ms: 5000 };
  const input = {
    projectId: IDS.project, submission: { ...draftToUploadMetadata(makeDraft()), kind: "video" as const, media },
    mediaBlob, traceBlob: new Blob(["{}"]),
  };
  const primary = { artifact_id: IDS.draft, sha256 };
  const trace = { artifact_id: IDS.draft2, sha256: `sha256:${"a".repeat(64)}` };
  const stored = { ...primary, mime: "video/webm", size_bytes: bytes.length };
  const shared = {
    schema_version: 1, project_id: IDS.project, task_id: null, run_id: null,
    status: "submitted", source_client: "extension", round_number: 1,
  };
  const receipt = {
    capture: { ...shared, id: IDS.capture, round_id: IDS.round, round_kind: "intake", source: "extension",
      kind: "video", viewport: input.submission.viewport, annotations: [],
      media: { ...media, ...stored, fps: null, frame_count: null }, trace_artifact_id: trace.artifact_id },
    round: { ...shared, id: IDS.round, capture_id: IDS.capture, kind: "intake",
      artifacts: [{ kind: "video", ...primary }, { kind: "trace", ...trace }] },
    uploaded_parts: [{ part_name: "media", ...stored },
      { part_name: "trace", mime: "application/json", size_bytes: 51, ...trace }],
  };
  assert.equal((await client(receipt).submitCapture(input)).capture_id, IDS.capture);
  assert.equal(bytesRead, bytes.length);
  await assert.rejects(client({ ...receipt, capture: { ...receipt.capture, trace_artifact_id: IDS.user } })
    .submitCapture(input), invalid);
  for (const ref of [receipt.capture.media, ...receipt.round.artifacts, ...receipt.uploaded_parts]) {
    const original = ref.sha256;
    ref.sha256 = `sha256:${"b".repeat(64)}`;
    await assert.rejects(client(receipt).submitCapture(input), invalid);
    ref.sha256 = original;
  }
  assert.equal(bytesRead, bytes.length);
  bytes[bytes.length - 1] = 122;
  await assert.rejects(client(receipt).submitCapture({ ...input, mediaBlob: new Blob([bytes], { type: mediaBlob.type }) }), invalid);
});

test("video without measured statistics matches only null response values", async () => {
  const media = { width: 640, height: 480, duration_ms: 1000 };
  const submission = { ...draftToUploadMetadata(makeDraft()), kind: "video" as const, media };
  const input = { projectId: IDS.project, submission, mediaBlob: new Blob(["webm"], { type: "video/webm" }) };
  const receipt = (stats: object) => ({
    capture: { id: IDS.capture, schema_version: 1, media: { ...media, ...stats } }, round: { id: IDS.round },
  });
  const unknown = { fps: null, frame_count: null };
  const { impl, calls } = mockFetch(() => jsonResponse(receipt(unknown), 201));
  const api = new AtriumApi({ serverUrl: "https://atrium.test", token: VALID_PAT, fetchImpl: impl });
  assert.equal((await api.submitCapture(input)).capture_id, IDS.capture);
  const request = new Request(calls[0]!.url, calls[0]!.init);
  const form = await request.formData();
  assert.deepEqual(JSON.parse(String(form.get("metadata"))).media, media);
  assert.equal(await (form.get("media") as File).text(), "webm");
  for (const stats of [{ fps: 30 }, { frame_count: 30 }, { fps: 0 }, { frame_count: 0 }]) {
    await assert.rejects(client(receipt({ ...unknown, ...stats })).submitCapture(input), invalid);
  }
  for (const stats of [{ fps: null }, { frame_count: null }, { fps: undefined }, { frame_count: undefined }]) {
    await assert.rejects(api.submitCapture({
      ...input, submission: { ...submission, media: { ...media, ...stats } as typeof media },
    }), { code: "validation_failed" });
  }
  assert.equal(calls.length, 1);
});

test("video with trace checks timing and links primary media and canonical trace separately", async () => {
  const media = { width: 1440, height: 900, duration_ms: 5000, fps: 30, frame_count: 150 };
  const input = {
    projectId: IDS.project, submission: { ...draftToUploadMetadata(makeDraft()), kind: "video" as const, media },
    mediaBlob: new Blob(["webm"], { type: "video/webm;codecs=vp9" }), traceBlob: new Blob(["{}"]),
  };
  const primary = { part_name: "media", mime: "video/webm", size_bytes: 4, artifact_id: IDS.draft };
  const trace = { part_name: "trace", mime: "application/json", size_bytes: 51, artifact_id: IDS.draft2 };
  const capture = { id: IDS.capture, task_id: null, media: { ...media, ...primary }, trace_artifact_id: IDS.draft2 };
  const receipt = { capture, round: { id: IDS.round, task_id: null }, uploaded_parts: [primary, trace] };
  assert.equal((await client(receipt).submitCapture(input)).capture_id, IDS.capture);
  for (const change of [{ trace_artifact_id: IDS.draft }, { media: { ...media, duration_ms: 5 } }, { task_id: IDS.task }]) {
    await assert.rejects(client({ ...receipt, capture: { ...capture, ...change } }).submitCapture(input), invalid);
  }
});

test("trace-only uploads use canonical scrubbed JSON as media and require the trace part", async () => {
  const submission = { ...draftToUploadMetadata(makeDraft()), kind: "trace" as const };
  const part = { part_name: "trace", artifact_id: IDS.draft, mime: "application/json", size_bytes: 123 };
  const api = client({ capture: { id: IDS.capture, media: { ...part, ...submission.media }, trace_artifact_id: IDS.draft },
    round: { id: IDS.round }, uploaded_parts: [part] });
  const input = { projectId: IDS.project, submission };
  assert.equal((await api.submitCapture({ ...input, traceBlob: new Blob(["{}"]) })).capture_id, IDS.capture);
  await assert.rejects(api.submitCapture({ ...input, mediaBlob: new Blob(["png"]) }), { code: "validation_failed" });
});

test("submitCapture supports P5-04 additive media/trace parts (video and trace metadata)", async () => {
  const { impl, calls } = mockFetch(() =>
    jsonResponse({ capture: { id: IDS.capture }, round: { id: IDS.round } }, 201),
  );
  const api = new AtriumApi({ serverUrl: "https://atrium.test", token: VALID_PAT, fetchImpl: impl });
  const traceMetadata = {
    schema_version: 1 as const,
    kind: "trace" as const,
    source: "extension" as const,
    viewport: makeDraft().viewport,
    media: { width: 1440, height: 900 },
    annotations: [],
    source_client: "extension",
  };
  await api.submitCapture({
    projectId: IDS.project,
    submission: traceMetadata,
    mediaBlob: new Blob(["png"], { type: "image/png" }),
    traceBlob: new Blob(["{}"], { type: "application/json" }),
  });
  const form = calls[0]!.init.body as FormData;
  assert.deepEqual([...form.keys()], ["metadata", "media", "trace"]);
  assert.equal((form.get("trace") as File).name, "trace.json");
  assert.equal((form.get("media") as File).name, "capture.png");
  await assert.rejects(
    () =>
      api.submitCapture({
        projectId: IDS.project,
        submission: traceMetadata,
      }),
    (error: unknown) => error instanceof ApiError && error.code === "validation_failed",
  );
  await assert.rejects(
    () =>
      api.submitCapture({
        projectId: IDS.project,
        submission: { ...traceMetadata, kind: "screenshot" },
      }),
    (error: unknown) => error instanceof ApiError && error.code === "validation_failed",
  );
});

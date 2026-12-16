import test from "node:test";
import assert from "node:assert/strict";
import { ApiError, AtriumApi, isRetryableApiError } from "../src/lib/api.ts";
import { draftToUploadMetadata } from "../src/lib/annotation-bridge.ts";
import {
  BASE_TIME,
  IDS,
  VALID_PAT,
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
          { name: "missing id" },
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
    projectId: "proj/1",
    submission: metadata,
    imageBlob,
  });
  assert.equal(result.capture_id, IDS.capture);
  assert.equal(result.round_id, IDS.round);
  assert.equal(result.uploaded_parts.length, 1);
  assert.equal(calls.length, 1);
  const call = calls[0]!;
  assert.equal(call.url, "https://atrium.test/api/v1/projects/proj%2F1/captures");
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

test("task intake client methods use P5-02/P5-07 routes and never put tokens in URLs or bodies", async () => {
  const { impl, calls } = mockFetch((url) => {
    if (url.includes("/tasks?limit=50")) {
      return jsonResponse({
        items: [
          { id: IDS.task, title: "Fix overlap", kind: "visual_task", status: "backlog" },
          { title: "missing id" },
        ],
        has_more: false,
      });
    }
    if (url.endsWith(`/api/v1/captures/${IDS.capture}/task`)) {
      return jsonResponse({
        task: { id: IDS.task, title: "Fix overlap" },
        round: { id: IDS.round },
        link: { task_id: IDS.task, capture_id: IDS.capture, kind: "created_task" },
      });
    }
    if (url.endsWith(`/api/v1/captures/${IDS.capture}/attach`)) {
      return jsonResponse({ round: { id: IDS.round } });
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

  const created = await api.createTaskFromCapture(IDS.capture, {
    title: "Fix overlap",
    description: "From capture",
  });
  assert.equal(created.task_id, IDS.task);
  assert.equal(created.round_id, IDS.round);
  const createCall = calls.at(-1)!;
  assert.equal(createCall.url, `https://atrium.test/api/v1/captures/${IDS.capture}/task`);
  assert.equal(createCall.init.method, "POST");
  const createHeaders = createCall.init.headers as Record<string, string>;
  assert.equal(createHeaders.Authorization, `Bearer ${VALID_PAT}`);
  assert.match(createHeaders["Idempotency-Key"]!, /^[0-9a-f-]{36}$/);
  assert.equal(createHeaders["Content-Type"], "application/json");
  const createBody = JSON.parse(String(createCall.init.body));
  assert.deepEqual(createBody, { title: "Fix overlap", description: "From capture" });
  assert.equal(JSON.stringify(createBody).includes(VALID_PAT), false);

  await api.attachCaptureToTask(IDS.capture, { task_id: IDS.task, summary: "Looks broken" });
  const attachCall = calls.at(-1)!;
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
  }
  await assert.rejects(
    () => api.request("https://evil.test/steal"),
    (error: unknown) => error instanceof ApiError && error.code === "malformed_request",
  );
  await assert.rejects(
    () => api.createTaskFromCapture(IDS.capture, { title: "   " }),
    (error: unknown) => error instanceof ApiError && error.code === "validation_failed",
  );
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

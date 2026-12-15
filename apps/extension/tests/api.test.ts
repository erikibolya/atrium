import test from "node:test";
import assert from "node:assert/strict";
import { ApiError, AtriumApi } from "../src/lib/api.ts";
import { draftToSubmissionPayload } from "../src/lib/annotation-bridge.ts";
import { makeDraft, BASE_TIME, IDS, VALID_PAT, makePngBytes, toArrayBuffer } from "./helpers.ts";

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

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

test("testConnection probes /health/live then lists projects with a Bearer token", async () => {
  const { impl, calls } = mockFetch((url) => {
    if (url.endsWith("/health/live")) {
      return jsonResponse({ status: "ok", server_time: BASE_TIME });
    }
    if (url.endsWith("/api/v1/projects?limit=50")) {
      return jsonResponse({
        items: [
          { id: IDS.project, name: "Atrium", slug: "atrium" },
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
  assert.deepEqual(result, {
    ok: true,
    server_time: BASE_TIME,
    projects: [{ id: IDS.project, name: "Atrium", slug: "atrium" }],
  });
  assert.equal(calls.length, 2);
  assert.equal(calls[0]!.url, "https://atrium.test/health/live");
  assert.equal(calls[0]!.init.method, "GET");
  assert.equal(calls[0]!.init.credentials, "omit");
  assert.equal((calls[0]!.init.headers as Record<string, string>).Authorization, undefined);
  assert.equal(calls[1]!.url, "https://atrium.test/api/v1/projects?limit=50");
  assert.equal((calls[1]!.init.headers as Record<string, string>).Authorization, `Bearer ${VALID_PAT}`);
  assert.equal(calls[1]!.init.credentials, "omit");
  assert.equal(JSON.stringify(calls).includes("atrium.test/?") , false);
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
      error.retryable === false,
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
      error.message.includes("[redacted]") &&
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

test("unexpected projects payload yields invalid_response", async () => {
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
});

test("submitCapture sends multipart capture JSON + image blob with idempotency headers", async () => {
  const { impl, calls } = mockFetch(() => jsonResponse({ capture_id: IDS.capture, round_id: IDS.round }, 201));
  const ids = ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e61", "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e62"];
  let index = 0;
  const api = new AtriumApi({
    serverUrl: "https://atrium.test",
    token: VALID_PAT,
    fetchImpl: impl,
    newId: () => ids[index++]!,
  });
  const draft = makeDraft();
  const submission = draftToSubmissionPayload(draft);
  const imageBytes = makePngBytes(1440, 900);
  const imageBlob = new Blob([toArrayBuffer(imageBytes)], { type: "image/png" });
  const result = await api.submitCapture({ projectId: "proj/1", submission, imageBlob });
  assert.deepEqual(result, { capture_id: IDS.capture, round_id: IDS.round });
  assert.equal(calls.length, 1);
  const call = calls[0]!;
  assert.equal(call.url, "https://atrium.test/api/v1/projects/proj%2F1/captures");
  assert.equal(call.init.method, "POST");
  const headers = call.init.headers as Record<string, string>;
  assert.equal(headers.Authorization, `Bearer ${VALID_PAT}`);
  assert.equal(headers["Idempotency-Key"], ids[0]);
  assert.equal(headers["X-Request-Id"], ids[1]);
  assert.equal(headers["Content-Type"], undefined);
  assert.ok(call.init.body instanceof FormData);
  const form = call.init.body as FormData;
  const captureText = form.get("capture");
  assert.equal(typeof captureText, "string");
  const parsed = JSON.parse(captureText as string);
  assert.equal(parsed.draft_id, IDS.draft);
  assert.equal(parsed.page_title, "Checkout");
  assert.deepEqual(parsed.media, draft.media);
  assert.equal("image_data_url" in parsed, false);
  assert.equal(JSON.stringify(parsed).includes("data:image/png"), false);
  const image = form.get("image");
  assert.ok(image instanceof Blob);
  assert.equal(image.type, "image/png");
  assert.equal(image.size, imageBytes.length);
  assert.equal((image as File).name, "capture.png");
});

test("submitCapture validates project id and handles empty success responses", async () => {
  const { impl, calls } = mockFetch(() => new Response(null, { status: 204 }));
  const api = new AtriumApi({ serverUrl: "https://atrium.test", token: VALID_PAT, fetchImpl: impl });
  const submission = draftToSubmissionPayload(makeDraft());
  const blob = new Blob(["png"], { type: "image/png" });
  await assert.rejects(
    () => api.submitCapture({ projectId: "   ", submission, imageBlob: blob }),
    (error: unknown) =>
      error instanceof ApiError && error.code === "validation_failed" && error.status === 422,
  );
  assert.equal(calls.length, 0);
  const result = await api.submitCapture({
    projectId: IDS.project,
    submission,
    imageBlob: blob,
    idempotencyKey: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e63",
  });
  assert.deepEqual(result, {});
  const headers = calls[0]!.init.headers as Record<string, string>;
  assert.equal(headers["Idempotency-Key"], "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e63");
  assert.match(
    headers["X-Request-Id"]!,
    /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/,
  );
  assert.equal(BASE_TIME.length, 24);
});

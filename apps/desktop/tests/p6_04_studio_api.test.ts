import { describe, expect, it, vi } from "vitest";
import {
  StudioApiError,
  createFetchTransport,
  createStudioApi,
  sanitizePreviewUrl,
  type StudioTransport,
  type StudioTransportRequest,
} from "../src/modules/studio";
import {
  STUDIO_PROJECT_ID,
  STUDIO_ROUND1_ID,
  STUDIO_STUDY_ID,
  STUDIO_VARIANT_A_ID,
  makeComment,
  makeDecision,
  makeHandoff,
  makeJob,
  makeRound,
  makeSecondVariant,
  makeStudioProject,
  makeStudioSession,
  makeStudy,
  makeVariant,
} from "./p6_04_fakes";

function jsonResponse(
  body: unknown,
  init: { status?: number; etag?: string; headers?: Record<string, string> } = {},
) {
  const headers = new Headers({ "Content-Type": "application/json" });
  if (init.etag) headers.set("ETag", init.etag);
  for (const [key, value] of Object.entries(init.headers ?? {})) headers.set(key, value);
  return new Response(JSON.stringify(body), {
    status: init.status ?? 200,
    headers,
  });
}

describe("Studio injectable API adapter (P4-06 wire contract)", () => {
  it("builds wire-accurate routes/headers with ETag, If-Match, idempotency and shell auth/CSRF headers", async () => {
    const calls: Array<{ url: string; init: RequestInit }> = [];
    const study = makeStudy();
    const project = makeStudioProject();
    const round = makeRound();
    const variant = makeVariant();
    const secondVariant = makeSecondVariant();
    const job = makeJob({ state: "queued" });
    const decision = makeDecision({
      decision: "approve_brief",
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f41",
    });
    const comment = makeComment();
    const handoff = makeHandoff();
    const session = makeStudioSession();

    const fetchImpl = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? "GET";
      calls.push({ url, init: init ?? {} });
      if (url.endsWith("/api/v1/auth/session")) return jsonResponse(session);
      if (url.includes("/api/v1/projects?") && url.includes("status=active")) {
        return jsonResponse({ items: [project], has_more: false });
      }
      if (url.includes("/api/v1/projects?") && url.includes("status=archived")) {
        return jsonResponse({ items: [], has_more: false });
      }
      if (url.endsWith("/api/v1/projects") && method === "GET") {
        return jsonResponse({ items: [project], has_more: false });
      }
      if (url.includes("/design/studies?") && method === "GET") {
        return jsonResponse({ items: [study], has_more: false });
      }
      if (url.endsWith(`/api/v1/projects/${STUDIO_PROJECT_ID}/design/studies`) && method === "POST") {
        return jsonResponse(study, { etag: 'W/"5"' });
      }
      if (url.endsWith(`/api/v1/projects/${STUDIO_PROJECT_ID}/design/studies/${STUDIO_STUDY_ID}`)) {
        if (method === "PATCH") {
          return jsonResponse({ ...study, revision: 6, title: "Updated" }, { etag: 'W/"6"' });
        }
        return jsonResponse(study, { etag: 'W/"5"' });
      }
      if (url.endsWith(`/studies/${STUDIO_STUDY_ID}/rounds`)) {
        return jsonResponse({ items: [round], has_more: false });
      }
      if (url.includes(`/studies/${STUDIO_STUDY_ID}/variants?`)) {
        if (url.includes("cursor=c2")) {
          return jsonResponse({ items: [secondVariant], has_more: false });
        }
        return jsonResponse({
          items: [variant],
          has_more: true,
          next_cursor: "c2",
        });
      }
      if (url.includes(`/studies/${STUDIO_STUDY_ID}/decisions`) && method === "GET") {
        return jsonResponse({ items: [decision], has_more: false });
      }
      if (url.endsWith(`/studies/${STUDIO_STUDY_ID}/decisions`) && method === "POST") {
        return jsonResponse(
          { decision, study: { ...study, state: "brief_approved" }, implementation_task_id: null },
          { etag: 'W/"6"' },
        );
      }
      if (url.endsWith(`/studies/${STUDIO_STUDY_ID}/variants/${STUDIO_VARIANT_A_ID}/decisions`)) {
        return jsonResponse({
          decision: { ...decision, decision: "reject_variant", variant_id: STUDIO_VARIANT_A_ID },
          study: { ...study, state: "variants_ready" },
          variant: { ...variant, state: "rejected" },
        });
      }
      if (url.includes(`/studies/${STUDIO_STUDY_ID}/renders`) && method === "GET" && url.split("/renders")[1] === "") {
        return jsonResponse({ items: [job], has_more: false });
      }
      if (url.includes(`/studies/${STUDIO_STUDY_ID}/renders?`)) {
        return jsonResponse({ items: [job], has_more: false });
      }
      if (url.endsWith(`/studies/${STUDIO_STUDY_ID}/renders`) && method === "POST") {
        return jsonResponse(
          { job, study: { ...study, state: "rendering", revision: 6 }, replayed: false },
          { etag: 'W/"6"', headers: { "X-Atrium-Idempotent-Replay": "true" } },
        );
      }
      if (url.endsWith(`/studies/${STUDIO_STUDY_ID}/renders/${job.id}`) && method === "GET") {
        return jsonResponse(job);
      }
      if (url.endsWith(`/studies/${STUDIO_STUDY_ID}/renders/${job.id}/retry`) && method === "POST") {
        return jsonResponse({
          job: { ...job, state: "queued", attempt: 2 },
          study: { ...study, revision: 6 },
          replayed: false,
        });
      }
      if (url.includes(`/studies/${STUDIO_STUDY_ID}/comments`) && method === "GET") {
        return jsonResponse({ items: [comment], has_more: false });
      }
      if (url.endsWith(`/studies/${STUDIO_STUDY_ID}/comments`) && method === "POST") {
        return jsonResponse(comment);
      }
      if (url.endsWith(`/studies/${STUDIO_STUDY_ID}/decision-handoff`) && method === "GET") {
        return jsonResponse({ error: { code: "not_found", message: "Not found." } }, { status: 404 });
      }
      if (url.endsWith(`/studies/${STUDIO_STUDY_ID}/decision-handoff`) && method === "POST") {
        return jsonResponse(
          { ...handoff, replayed: false },
          { headers: { "X-Atrium-Idempotent-Replay": "true" } },
        );
      }
      if (url.endsWith(`/api/v1/design/variants/${STUDIO_VARIANT_A_ID}/preview/descriptor`)) {
        return jsonResponse({
          state: "available",
          artifacts: [{ role: "preview", artifact_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f70", state: "available" }],
          latest_rebuild: null,
        });
      }
      if (
        url.endsWith(
          `/api/v1/projects/${STUDIO_PROJECT_ID}/design/variants/${STUDIO_VARIANT_A_ID}/rebuild`,
        )
      ) {
        return jsonResponse({
          job: { id: job.id, state: "queued", variant_id: STUDIO_VARIANT_A_ID },
          replayed: false,
        });
      }
      return jsonResponse({ error: { code: "not_found", message: "Not found." } }, { status: 404 });
    });

    const transport = createFetchTransport({
      baseUrl: "https://atrium.example.test",
      fetchImpl: fetchImpl as unknown as typeof fetch,
      headers: async () => ({
        "X-CSRF-Token": "csrf-token-1",
        Authorization: "Bearer atr_pat_STUDIO_TEST_ONLY",
      }),
    });
    const api = createStudioApi(transport, {
      idempotencyKey: () => "idem-default-1",
    });

    const loadedSession = await api.getSession();
    expect(loadedSession.account.id).toBe(session.account.id);
    const projects = await api.listProjects();
    expect(projects.map((item) => item.id)).toEqual([project.id]);
    expect(calls.some((call) => call.url.includes("status=archived"))).toBe(true);

    const page = await api.listStudies(STUDIO_PROJECT_ID, {
      limit: 50,
      status: "draft",
      q: "checkout",
    });
    expect(page.items[0]?.id).toBe(STUDIO_STUDY_ID);
    const listCall = calls.find((call) => call.url.includes("/design/studies?"));
    expect(listCall?.url).toBe(
      `https://atrium.example.test/api/v1/projects/${STUDIO_PROJECT_ID}/design/studies?limit=50&status=draft&q=checkout`,
    );
    expect((listCall?.init.headers as Record<string, string>)["X-CSRF-Token"]).toBe("csrf-token-1");
    expect((listCall?.init.headers as Record<string, string>).Authorization).toBe(
      "Bearer atr_pat_STUDIO_TEST_ONLY",
    );
    // Credentials stay in headers, never in URLs.
    expect(listCall?.url).not.toContain("atr_pat_");

    const created = await api.createStudy(STUDIO_PROJECT_ID, {
      title: study.title,
      brief: study.brief,
    });
    expect(created.revision).toBe(5);
    expect(created.etag).toBe('W/"5"');
    const createCall = calls.find((call) => call.init.method === "POST" && call.url.endsWith("/design/studies"));
    expect(JSON.parse(String(createCall?.init.body))).toEqual({
      title: study.title,
      brief: study.brief,
    });
    expect((createCall?.init.headers as Record<string, string>)["Idempotency-Key"]).toBe(
      "idem-default-1",
    );
    expect((createCall?.init.headers as Record<string, string>)["Content-Type"]).toBe(
      "application/json",
    );

    const studySnapshot = await api.getStudy(STUDIO_PROJECT_ID, STUDIO_STUDY_ID);
    expect(studySnapshot.study.id).toBe(STUDIO_STUDY_ID);
    expect(studySnapshot.etag).toBe('W/"5"');

    const updated = await api.updateBrief(
      STUDIO_PROJECT_ID,
      STUDIO_STUDY_ID,
      { title: "Updated", brief: null },
      5,
      "idem-edit-1",
    );
    expect(updated.study.revision).toBe(6);
    const patchCall = calls.find((call) => call.init.method === "PATCH");
    expect(patchCall?.url).toBe(
      `https://atrium.example.test/api/v1/projects/${STUDIO_PROJECT_ID}/design/studies/${STUDIO_STUDY_ID}`,
    );
    expect((patchCall?.init.headers as Record<string, string>)["If-Match"]).toBe('W/"5"');
    expect((patchCall?.init.headers as Record<string, string>)["Idempotency-Key"]).toBe(
      "idem-edit-1",
    );
    expect(JSON.parse(String(patchCall?.init.body))).toEqual({
      title: "Updated",
      brief: null,
      expected_revision: 5,
    });

    const rounds = await api.listRounds(STUDIO_PROJECT_ID, STUDIO_STUDY_ID);
    expect(rounds).toHaveLength(1);
    expect(rounds[0]?.id).toBe(STUDIO_ROUND1_ID);

    const variants = await api.listVariants(STUDIO_PROJECT_ID, STUDIO_STUDY_ID);
    expect(variants.map((item) => item.id)).toEqual([variant.id, secondVariant.id]);
    expect(
      calls.some((call) => call.url.includes("/variants?") && call.url.includes("cursor=c2")),
    ).toBe(true);

    const decisions = await api.listDecisions(STUDIO_PROJECT_ID, STUDIO_STUDY_ID);
    expect(decisions).toHaveLength(1);

    const decisionResponse = await api.createDecision(
      STUDIO_PROJECT_ID,
      STUDIO_STUDY_ID,
      { decision: "approve_brief" },
      5,
      "idem-decision-1",
    );
    expect(decisionResponse.decision.decision).toBe("approve_brief");
    const decisionCall = calls.find(
      (call) => call.init.method === "POST" && call.url.endsWith(`/studies/${STUDIO_STUDY_ID}/decisions`),
    );
    expect(JSON.parse(String(decisionCall?.init.body))).toEqual({
      decision: "approve_brief",
      expected_revision: 5,
    });
    expect((decisionCall?.init.headers as Record<string, string>)["If-Match"]).toBe('W/"5"');
    expect((decisionCall?.init.headers as Record<string, string>)["Idempotency-Key"]).toBe(
      "idem-decision-1",
    );

    const variantDecision = await api.createVariantDecision(
      STUDIO_PROJECT_ID,
      STUDIO_STUDY_ID,
      STUDIO_VARIANT_A_ID,
      { decision: "reject_variant", feedback: "Needs work" },
      5,
      "idem-vd-1",
    );
    expect(variantDecision.variant?.state).toBe("rejected");
    const variantDecisionCall = calls.find(
      (call) => call.url.endsWith(`/variants/${STUDIO_VARIANT_A_ID}/decisions`),
    );
    expect(JSON.parse(String(variantDecisionCall?.init.body))).toEqual({
      decision: "reject_variant",
      feedback: "Needs work",
      expected_revision: 5,
    });
    expect((variantDecisionCall?.init.headers as Record<string, string>)["Idempotency-Key"]).toBe(
      "idem-vd-1",
    );

    const jobs = await api.listRenderJobs(STUDIO_PROJECT_ID, STUDIO_STUDY_ID);
    expect(jobs).toHaveLength(1);
    const fetchedJob = await api.getRenderJob(STUDIO_PROJECT_ID, STUDIO_STUDY_ID, job.id);
    expect(fetchedJob.id).toBe(job.id);

    const renderRequest = await api.requestRender(
      STUDIO_PROJECT_ID,
      STUDIO_STUDY_ID,
      {
        adapter: "playwright-web",
        adapter_config: {},
        source_ref: "dev",
        variants: [
          {
            id: "desktop",
            name: "Desktop 1440",
            viewport: { width: 1440, height: 900, device_scale_factor: 1 },
            route: "/",
          },
        ],
      },
      5,
      "idem-render-1",
    );
    expect(renderRequest.replayed).toBe(true);
    const renderCall = calls.find(
      (call) => call.init.method === "POST" && call.url.endsWith(`/studies/${STUDIO_STUDY_ID}/renders`),
    );
    expect((renderCall?.init.headers as Record<string, string>)["If-Match"]).toBe('W/"5"');
    expect((renderCall?.init.headers as Record<string, string>)["Idempotency-Key"]).toBe(
      "idem-render-1",
    );
    expect(JSON.parse(String(renderCall?.init.body))).toMatchObject({
      adapter: "playwright-web",
      source_ref: "dev",
      expected_revision: 5,
    });

    const retried = await api.retryRender(
      STUDIO_PROJECT_ID,
      STUDIO_STUDY_ID,
      job.id,
      5,
      "idem-retry-1",
    );
    expect(retried.job.attempt).toBe(2);
    const retryCall = calls.find((call) => call.url.endsWith(`/renders/${job.id}/retry`));
    expect(JSON.parse(String(retryCall?.init.body))).toEqual({ expected_revision: 5 });
    expect((retryCall?.init.headers as Record<string, string>)["If-Match"]).toBe('W/"5"');

    const comments = await api.listComments(STUDIO_PROJECT_ID, STUDIO_STUDY_ID);
    expect(comments[0]?.id).toBe(comment.id);
    const createdComment = await api.createComment(
      STUDIO_PROJECT_ID,
      STUDIO_STUDY_ID,
      { body: "Looks good", round_id: STUDIO_ROUND1_ID, variant_id: STUDIO_VARIANT_A_ID },
      "idem-comment-1",
    );
    expect(createdComment.body).toBe(comment.body);
    const commentCall = calls.find(
      (call) => call.init.method === "POST" && call.url.endsWith(`/studies/${STUDIO_STUDY_ID}/comments`),
    );
    expect(JSON.parse(String(commentCall?.init.body))).toEqual({
      body: "Looks good",
      round_id: STUDIO_ROUND1_ID,
      variant_id: STUDIO_VARIANT_A_ID,
    });

    expect(await api.getHandoff(STUDIO_PROJECT_ID, STUDIO_STUDY_ID)).toBeNull();
    const createdHandoff = await api.createHandoff(
      STUDIO_PROJECT_ID,
      STUDIO_STUDY_ID,
      { variant_id: STUDIO_VARIANT_A_ID },
      5,
      "idem-handoff-1",
    );
    expect(createdHandoff.replayed).toBe(true);
    const handoffCall = calls.find(
      (call) =>
        call.init.method === "POST" &&
        call.url.endsWith(`/studies/${STUDIO_STUDY_ID}/decision-handoff`),
    );
    expect(JSON.parse(String(handoffCall?.init.body))).toEqual({
      variant_id: STUDIO_VARIANT_A_ID,
      expected_revision: 5,
    });
    expect((handoffCall?.init.headers as Record<string, string>)["If-Match"]).toBe('W/"5"');
    expect((handoffCall?.init.headers as Record<string, string>)["Idempotency-Key"]).toBe(
      "idem-handoff-1",
    );

    const previewUrl = api.variantPreviewUrl({
      projectId: STUDIO_PROJECT_ID,
      studyId: STUDIO_STUDY_ID,
      variantId: STUDIO_VARIANT_A_ID,
    });
    expect(previewUrl).toBe(`/api/v1/design/variants/${STUDIO_VARIANT_A_ID}/preview`);
    expect(
      api.variantScreenshotUrl({
        projectId: STUDIO_PROJECT_ID,
        studyId: STUDIO_STUDY_ID,
        variantId: STUDIO_VARIANT_A_ID,
      }),
    ).toBeNull();
    const screenshotUrl = api.variantScreenshotUrl({
      projectId: STUDIO_PROJECT_ID,
      studyId: STUDIO_STUDY_ID,
      variantId: STUDIO_VARIANT_A_ID,
      screenshotArtifactId: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f71",
    });
    expect(screenshotUrl).toBe(
      "/api/v1/artifacts/0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f71/preview",
    );

    const descriptor = await api.getPreviewDescriptor?.(
      STUDIO_PROJECT_ID,
      STUDIO_STUDY_ID,
      STUDIO_VARIANT_A_ID,
    );
    expect(descriptor).toMatchObject({ state: "available" });
    expect(
      await api.getPreviewDescriptor?.(STUDIO_PROJECT_ID, STUDIO_STUDY_ID, "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f99"),
    ).toBeNull();

    const rebuild = await api.requestRebuild?.(
      STUDIO_PROJECT_ID,
      STUDIO_STUDY_ID,
      STUDIO_VARIANT_A_ID,
      5,
      "idem-rebuild-1",
    );
    expect(rebuild).toMatchObject({ requested: true, status: "queued", job_id: job.id });
    const rebuildCall = calls.find((call) =>
      call.url.endsWith(
        `/api/v1/projects/${STUDIO_PROJECT_ID}/design/variants/${STUDIO_VARIANT_A_ID}/rebuild`,
      ),
    );
    expect((rebuildCall?.init.headers as Record<string, string>)["If-Match"]).toBe('W/"5"');
    expect((rebuildCall?.init.headers as Record<string, string>)["Idempotency-Key"]).toBe(
      "idem-rebuild-1",
    );
    expect(JSON.parse(String(rebuildCall?.init.body))).toEqual({ expected_revision: 5 });
  });

  it("supports P4-07 preview origin/path seams and optional rebuild", async () => {
    const transport = vi.fn<StudioTransport>(async () => ({ status: 200, ok: true, body: {} }));
    const api = createStudioApi(transport, {
      preview: {
        baseUrl: "https://preview.atrium.test/",
      },
    });
    const ctx = {
      projectId: STUDIO_PROJECT_ID,
      studyId: STUDIO_STUDY_ID,
      variantId: STUDIO_VARIANT_A_ID,
    };
    expect(api.variantPreviewUrl(ctx)).toBe(
      `https://preview.atrium.test/api/v1/design/variants/${STUDIO_VARIANT_A_ID}/preview`,
    );
    expect(api.variantScreenshotUrl(ctx)).toBeNull();
    expect(
      api.variantScreenshotUrl({
        ...ctx,
        screenshotArtifactId: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f71",
      }),
    ).toBe(
      "https://preview.atrium.test/api/v1/artifacts/0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f71/preview",
    );

    const custom = createStudioApi(transport, {
      preview: {
        previewPath: (context) => `/preview/${context.variantId}`,
        screenshotPath: () => null,
        enableRebuild: false,
      },
    });
    expect(custom.variantPreviewUrl(ctx)).toBe(`/preview/${STUDIO_VARIANT_A_ID}`);
    expect(custom.variantScreenshotUrl(ctx)).toBeNull();
    expect(custom.requestRebuild).toBeUndefined();

    const unsafeOrigin = createStudioApi(transport, {
      preview: { baseUrl: "javascript:alert(1)" },
    });
    expect(unsafeOrigin.variantPreviewUrl(ctx)).toBeNull();

    const hookCalls: string[] = [];
    const hooked = createStudioApi(transport, {
      preview: {
        requestRebuild: async (context) => {
          hookCalls.push(context.variantId);
          return { requested: true, status: "hook-queued" };
        },
      },
    });
    const response = await hooked.requestRebuild?.(
      STUDIO_PROJECT_ID,
      STUDIO_STUDY_ID,
      STUDIO_VARIANT_A_ID,
    );
    expect(response?.status).toBe("hook-queued");
    expect(hookCalls).toEqual([STUDIO_VARIANT_A_ID]);
    expect(transport).not.toHaveBeenCalled();
  });

  it("maps typed error envelopes, revision conflicts, validation issues and network failures", async () => {
    let mode: "conflict" | "forbidden" | "network" | "malformed" | "validation" | "rate" = "conflict";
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
        if (mode === "validation") {
          return jsonResponse(
            {
              error: {
                code: "validation_failed",
                message: "Request validation failed.",
                details: {
                  issues: [
                    {
                      location: "body",
                      path: "/feedback",
                      code: "required",
                      message: "Feedback is required.",
                    },
                  ],
                },
              },
            },
            { status: 422 },
          );
        }
        if (mode === "rate") {
          return jsonResponse(
            {
              error: {
                code: "rate_limited",
                message: "Too many requests.",
                retryable: true,
                details: { retry_after_ms: 2500 },
              },
            },
            { status: 429 },
          );
        }
        return new Response("<html>not json</html>", { status: 500 });
      }) as unknown as typeof fetch,
    });
    const api = createStudioApi(transport);

    await expect(api.getStudy(STUDIO_PROJECT_ID, STUDIO_STUDY_ID)).rejects.toMatchObject({
      name: "StudioApiError",
      status: 409,
      code: "revision_conflict",
      revision: 9,
      requestId: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
    });
    mode = "forbidden";
    try {
      await api.createDecision(STUDIO_PROJECT_ID, STUDIO_STUDY_ID, { decision: "approve_brief" }, 5);
      expect.unreachable("expected error");
    } catch (error) {
      expect(error).toBeInstanceOf(StudioApiError);
      expect((error as StudioApiError).status).toBe(403);
      expect((error as StudioApiError).code).toBe("insufficient_scope");
    }
    mode = "validation";
    try {
      await api.createDecision(STUDIO_PROJECT_ID, STUDIO_STUDY_ID, { decision: "request_revision" }, 5);
      expect.unreachable("expected error");
    } catch (error) {
      expect((error as StudioApiError).code).toBe("validation_failed");
      expect((error as StudioApiError).issues).toEqual([
        {
          location: "body",
          path: "/feedback",
          code: "required",
          message: "Feedback is required.",
        },
      ]);
    }
    mode = "rate";
    await expect(api.getStudy(STUDIO_PROJECT_ID, STUDIO_STUDY_ID)).rejects.toMatchObject({
      status: 429,
      code: "rate_limited",
      retryable: true,
      retryAfterMs: 2500,
    });
    mode = "network";
    await expect(api.getStudy(STUDIO_PROJECT_ID, STUDIO_STUDY_ID)).rejects.toMatchObject({
      code: "network_error",
      status: 0,
    });
    mode = "malformed";
    await expect(api.getSession()).rejects.toMatchObject({ status: 500, code: "unknown_error" });
  });

  it("calls bounded live preview GET/POST/DELETE study routes", async () => {
    const requests: StudioTransportRequest[] = [];
    const transport = vi.fn<StudioTransport>(async (request) => {
      requests.push(request);
      return { status: 200, ok: true, body: { enabled: true } };
    });
    const api = createStudioApi(transport);
    await api.getLivePreview?.(STUDIO_PROJECT_ID, STUDIO_STUDY_ID);
    await api.startLivePreview?.(
      STUDIO_PROJECT_ID,
      STUDIO_STUDY_ID,
      STUDIO_VARIANT_A_ID,
    );
    await api.stopLivePreview?.(STUDIO_PROJECT_ID, STUDIO_STUDY_ID);
    const base = `/api/v1/projects/${STUDIO_PROJECT_ID}/design/studies/${STUDIO_STUDY_ID}/live-preview`;
    expect(requests.map((request) => [request.method, request.path, request.body])).toEqual([
      ["GET", base, undefined],
      ["POST", base, { variant_id: STUDIO_VARIANT_A_ID }],
      ["DELETE", base, undefined],
    ]);
  });

  it("sanitizes preview URLs (no javascript:/data:/protocol-relative/credentials)", () => {
    expect(sanitizePreviewUrl("/api/v1/projects/p/design/preview")).toBe(
      "/api/v1/projects/p/design/preview",
    );
    expect(sanitizePreviewUrl("https://preview.atrium.test/variant/a")).toBe(
      "https://preview.atrium.test/variant/a",
    );
    expect(sanitizePreviewUrl(" http://127.0.0.1:9999/x ")).toBe("http://127.0.0.1:9999/x");
    for (const unsafe of [
      "javascript:alert(1)",
      "JAVASCRIPT:alert(1)",
      "data:text/html,<script>alert(1)</script>",
      "blob:https://atrium.test/abc",
      "file:///C:/secret.txt",
      "vbscript:msgbox(1)",
      "//evil.example/preview",
      "/\\evil.example",
      "https://user:pass@evil.example/preview",
      "https:///nohost",
      "/preview with space",
      "/preview\nX-Injected: 1",
      "",
      null,
      undefined,
    ]) {
      expect(sanitizePreviewUrl(unsafe)).toBeNull();
    }
  });
});

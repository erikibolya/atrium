import test from "node:test";
import assert from "node:assert/strict";
import type { CaptureDraft, Viewport } from "@atrium/annotations";
import { isUuidV7 } from "@atrium/annotations";
import { createAnnotationForDraft } from "../src/lib/annotation-bridge.ts";
import { connectionReference, saveConfig, setSelectedProject } from "../src/lib/config.ts";
import { DRAFTS_STORAGE_KEY, loadDraftStore } from "../src/lib/drafts.ts";
import { MSG } from "../src/lib/messages.ts";
import {
  ACTIVE_SESSION_KEY,
  createRouter,
  isCapturableUrl,
  type RouterDeps,
  type RouterTab,
} from "../src/lib/router.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import {
  BASE_DATE,
  BASE_TIME,
  IDS,
  OTHER_PAT,
  VALID_PAT,
  call,
  expectOk,
  intakeResponse,
  makePngDataUrl,
  makePngBytes,
  validAuthMe,
  validViewport,
} from "./helpers.ts";
import { loadConfig } from "../src/lib/config.ts";
import {
  QUEUE_STORAGE_KEY,
  RECEIPTS_STORAGE_KEY,
  loadQueueStore,
  loadReceiptStore,
  parseOfflineBundle,
} from "../src/lib/offline.ts";

type FetchCall = { url: string; init: RequestInit };

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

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

function createHarness(options: { fetchImpl?: typeof fetch } = {}) {
  const storage = createMemoryStorage();
  const sessionStorage = createMemoryStorage();
  const calls = {
    captureWindows: [] as number[],
    injectedTabs: [] as number[],
    tabMessages: [] as Array<{ tabId: number; message: Record<string, unknown> }>,
  };
  let activeTab: RouterTab = {
    id: 7,
    windowId: 3,
    url: "https://example.test/checkout",
    title: "Checkout",
  };
  let viewport: Viewport = validViewport();
  let pngDataUrl = makePngDataUrl(1440, 900);
  let overlayFails = false;
  let captureError: Error | null = null;
  let viewportFails = false;
  let fetchImpl: typeof fetch | undefined = options.fetchImpl;
  let granted = true;
  let nowDate = BASE_DATE;

  const deps: RouterDeps = {
    storage,
    sessionStorage,
    now: () => nowDate,
    version: "0.1.0",
    hasOriginPermission: async () => granted,
    fetchImpl: (input, init) => (fetchImpl ?? globalThis.fetch)(input, init),
    getActiveTab: async () => activeTab,
    captureVisibleTab: async (windowId) => {
      calls.captureWindows.push(windowId);
      if (captureError) throw captureError;
      return pngDataUrl;
    },
    readViewport: async () => {
      if (viewportFails) throw new Error("viewport unavailable");
      return viewport;
    },
    injectOverlayHost: async (tabId) => {
      if (overlayFails) throw new Error("inject failed");
      calls.injectedTabs.push(tabId);
    },
    sendToTab: async (tabId, message) => {
      calls.tabMessages.push({ tabId, message: message as Record<string, unknown> });
    },
  };
  const router = createRouter(deps);
  return {
    router,
    revokeGrant() {
      granted = false;
    },
    storage,
    sessionStorage,
    calls,
    setActiveTab(tab: RouterTab) {
      activeTab = tab;
    },
    setViewport(next: Viewport) {
      viewport = next;
    },
    setPng(next: string) {
      pngDataUrl = next;
    },
    setOverlayFails(value: boolean) {
      overlayFails = value;
    },
    setCaptureError(error: Error | null) {
      captureError = error;
    },
    setViewportFails(value: boolean) {
      viewportFails = value;
    },
    setFetch(impl: typeof fetch) {
      fetchImpl = impl;
    },
    setNow(date: Date) {
      nowDate = date;
    },
  };
}

type Harness = ReturnType<typeof createHarness>;

async function captureOnce(harness: Harness): Promise<{ draft: CaptureDraft; overlayOpen: boolean }> {
  return expectOk(
    await call<{ draft: CaptureDraft; overlayOpen: boolean }>(harness.router, {
      type: MSG.captureScreenshot,
    }),
  );
}

test("isCapturableUrl allows only http(s) pages", () => {
  assert.equal(isCapturableUrl("https://example.test/a"), true);
  assert.equal(isCapturableUrl("http://127.0.0.1:8080"), true);
  assert.equal(isCapturableUrl("chrome://extensions"), false);
  assert.equal(isCapturableUrl("file:///C:/x"), false);
  assert.equal(isCapturableUrl(undefined), false);
});

test("capture flow saves a validated draft, injects the host and opens the overlay", async () => {
  const harness = createHarness();
  const response = await captureOnce(harness);
  assert.equal(response.overlayOpen, true);
  const draft = response.draft;
  assert.equal(isUuidV7(draft.draft_id), true);
  assert.equal(draft.created_at, BASE_TIME);
  assert.equal(draft.updated_at, BASE_TIME);
  assert.equal(draft.kind, "screenshot");
  assert.equal(draft.source, "extension");
  assert.equal(draft.url, "https://example.test/checkout");
  assert.equal(draft.page_title, "Checkout");
  assert.deepEqual(draft.viewport, validViewport());
  assert.deepEqual(draft.media, {
    mime: "image/png",
    size_bytes: makePngBytes(1440, 900).length,
    width: 1440,
    height: 900,
  });
  assert.deepEqual(draft.annotations, []);
  assert.equal(draft.upload_state, "local");
  assert.equal(draft.image_data_url, makePngDataUrl(1440, 900));

  const store = await loadDraftStore(harness.storage);
  assert.equal(store.drafts.length, 1);
  assert.equal(store.active_draft_id, draft.draft_id);
  assert.deepEqual(harness.calls.captureWindows, [3]);
  assert.deepEqual(harness.calls.injectedTabs, [7]);
  const grant = harness.calls.tabMessages[0]?.message.grant;
  assert.ok(typeof grant === "string" && isUuidV7(grant) && grant !== draft.draft_id);
  assert.deepEqual(harness.calls.tabMessages, [
    { tabId: 7, message: { type: MSG.hostOpen, draftId: draft.draft_id, grant } },
  ]);
  const session = await harness.sessionStorage.get(ACTIVE_SESSION_KEY);
  assert.deepEqual(session[ACTIVE_SESSION_KEY], {
    schema_version: 1,
    draft_id: draft.draft_id,
    tab_id: 7,
    grant,
  });
});

test("capture falls back to screenshot dimensions when viewport read fails", async () => {
  const harness = createHarness();
  harness.setPng(makePngDataUrl(800, 600));
  harness.setViewportFails(true);
  const { draft } = await captureOnce(harness);
  assert.deepEqual(draft.viewport, {
    width: 800,
    height: 600,
    device_scale_factor: 1,
    scroll_x: 0,
    scroll_y: 0,
  });
});

test("capture rejects restricted pages and browser capture failures", async () => {
  const restricted = createHarness();
  restricted.setActiveTab({ id: 7, windowId: 3, url: "chrome://extensions", title: "Extensions" });
  const unsupported = await call(restricted.router, { type: MSG.captureScreenshot });
  assert.equal(unsupported.ok, false);
  if (!unsupported.ok) {
    assert.equal(unsupported.error.code, "unsupported_page");
    assert.match(unsupported.error.message, /http\(s\)/);
  }
  assert.deepEqual(restricted.calls.captureWindows, []);
  assert.deepEqual(restricted.calls.injectedTabs, []);
  assert.equal((await loadDraftStore(restricted.storage)).drafts.length, 0);

  const unavailable = createHarness();
  unavailable.setCaptureError(new Error("activeTab required"));
  const failed = await call(unavailable.router, { type: MSG.captureScreenshot });
  assert.equal(failed.ok, false);
  if (!failed.ok) assert.equal(failed.error.code, "capture_unavailable");

  const unreadable = createHarness();
  unreadable.setPng("data:image/png;base64,AAAA");
  const failedPng = await call(unreadable.router, { type: MSG.captureScreenshot });
  assert.equal(failedPng.ok, false);
  if (!failedPng.ok) assert.equal(failedPng.error.code, "capture_failed");
});

test("capture keeps the draft when overlay injection fails but reports overlayOpen false", async () => {
  const harness = createHarness();
  harness.setOverlayFails(true);
  const response = await captureOnce(harness);
  assert.equal(response.overlayOpen, false);
  const store = await loadDraftStore(harness.storage);
  assert.equal(store.drafts.length, 1);
  assert.equal(store.active_draft_id, response.draft.draft_id);
  const session = await harness.sessionStorage.get(ACTIVE_SESSION_KEY);
  assert.equal(session[ACTIVE_SESSION_KEY], undefined);
});

test("draft messages validate annotations, notes and summaries persisted to storage", async () => {
  const harness = createHarness();
  const { draft } = await captureOnce(harness);
  const annotation = createAnnotationForDraft(
    draft,
    { type: "rectangle", start: { x: 0.1, y: 0.2 }, end: { x: 0.4, y: 0.45 } },
    { color: "#f43f5e" },
  );

  const setResponse = expectOk(
    await call<{ draft: CaptureDraft }>(harness.router, {
      type: MSG.draftSetAnnotations,
      draftId: draft.draft_id,
      annotations: [annotation],
    }),
  );
  assert.equal(setResponse.draft.annotations.length, 1);
  assert.equal(setResponse.draft.annotations[0]!.id, annotation.id);
  assert.equal((await loadDraftStore(harness.storage)).drafts[0]!.annotations.length, 1);

  const invalid = await call(harness.router, {
    type: MSG.draftSetAnnotations,
    draftId: draft.draft_id,
    annotations: [{ ...annotation, x: 2 }],
  });
  assert.equal(invalid.ok, false);
  if (!invalid.ok) {
    assert.equal(invalid.error.code, "validation_failed");
    assert.equal(invalid.error.status, 422);
    const issues = (invalid.error.details as { issues: Array<{ path: string; code: string }> }).issues;
    assert.ok(issues.some((issue) => issue.path === "/annotations/0/x" && issue.code === "invalid_coordinate"));
  }
  assert.equal((await loadDraftStore(harness.storage)).drafts[0]!.annotations.length, 1);

  const noted = expectOk(
    await call<{ draft: CaptureDraft }>(harness.router, {
      type: MSG.draftUpdateNote,
      draftId: draft.draft_id,
      annotationId: annotation.id,
      note: "Overlaps footer",
    }),
  );
  assert.equal(noted.draft.annotations[0]!.note, "Overlaps footer");

  const missingNote = await call(harness.router, {
    type: MSG.draftUpdateNote,
    draftId: draft.draft_id,
    annotationId: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
    note: "x",
  });
  assert.equal(missingNote.ok, false);
  if (!missingNote.ok) assert.equal(missingNote.error.code, "not_found");

  const longNote = await call(harness.router, {
    type: MSG.draftUpdateNote,
    draftId: draft.draft_id,
    annotationId: annotation.id,
    note: "n".repeat(4001),
  });
  assert.equal(longNote.ok, false);
  if (!longNote.ok) assert.equal(longNote.error.code, "validation_failed");

  expectOk(
    await call<{ draft: CaptureDraft }>(harness.router, {
      type: MSG.draftSetSummary,
      draftId: draft.draft_id,
      summary: "Checkout overlap at 1440px",
    }),
  );
  const fetched = expectOk(
    await call<{ draft: CaptureDraft }>(harness.router, {
      type: MSG.draftGet,
      draftId: draft.draft_id,
    }),
  );
  assert.equal(fetched.draft.summary, "Checkout overlap at 1440px");
  assert.equal(fetched.draft.annotations[0]!.note, "Overlaps footer");

  const listed = expectOk(
    await call<{ store: { drafts: CaptureDraft[] } }>(harness.router, { type: MSG.draftList }),
  );
  assert.equal(listed.store.drafts.length, 1);

  const missingDraft = await call(harness.router, {
    type: MSG.draftGet,
    draftId: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
  });
  assert.equal(missingDraft.ok, false);
  if (!missingDraft.ok) assert.equal(missingDraft.error.code, "not_found");

  const malformed = await call(harness.router, { type: MSG.draftGet });
  assert.equal(malformed.ok, false);
  if (!malformed.ok) assert.equal(malformed.error.code, "malformed_request");
  const unknown = await call(harness.router, { type: "atrium.unknown" });
  assert.equal(unknown.ok, false);
  if (!unknown.ok) assert.equal(unknown.error.code, "unknown_message");
  const badMessage = await call(harness.router, null);
  assert.equal(badMessage.ok, false);
  if (!badMessage.ok) assert.equal(badMessage.error.code, "malformed_request");
});

test("overlay close routes to the host, clears the session and is idempotent", async () => {
  const harness = createHarness();
  const { draft } = await captureOnce(harness);

  const wrongId = expectOk(
    await call<{ closed: boolean }>(harness.router, {
      type: MSG.overlayClose,
      draftId: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
    }),
  );
  assert.equal(wrongId.closed, false);
  assert.ok((await harness.sessionStorage.get(ACTIVE_SESSION_KEY))[ACTIVE_SESSION_KEY]);

  const closed = expectOk(
    await call<{ closed: boolean }>(harness.router, {
      type: MSG.overlayClose,
      draftId: draft.draft_id,
    }),
  );
  assert.equal(closed.closed, true);
  assert.deepEqual(harness.calls.tabMessages.at(-1), {
    tabId: 7,
    message: { type: MSG.hostClose, draftId: draft.draft_id, grant: harness.calls.tabMessages[0]!.message.grant },
  });
  assert.equal((await harness.sessionStorage.get(ACTIVE_SESSION_KEY))[ACTIVE_SESSION_KEY], undefined);

  const again = expectOk(
    await call<{ closed: boolean }>(harness.router, {
      type: MSG.overlayClose,
      draftId: draft.draft_id,
    }),
  );
  assert.equal(again.closed, false);
});

test("draft delete removes the draft, closes its overlay and clears the session", async () => {
  const harness = createHarness();
  const { draft } = await captureOnce(harness);
  const response = expectOk(
    await call<{ store: { drafts: CaptureDraft[] } }>(harness.router, {
      type: MSG.draftDelete,
      draftId: draft.draft_id,
    }),
  );
  assert.equal(response.store.drafts.length, 0);
  const stored = await harness.storage.get(DRAFTS_STORAGE_KEY);
  const store = stored[DRAFTS_STORAGE_KEY] as { drafts: CaptureDraft[] };
  assert.equal(store.drafts.length, 0);
  assert.deepEqual(harness.calls.tabMessages.at(-1), {
    tabId: 7,
    message: { type: MSG.hostClose, draftId: draft.draft_id, grant: harness.calls.tabMessages[0]!.message.grant },
  });
  assert.equal((await harness.sessionStorage.get(ACTIVE_SESSION_KEY))[ACTIVE_SESSION_KEY], undefined);
});

test("overlay reopen injects the host for an existing draft and validates the active tab", async () => {
  const harness = createHarness();
  const { draft } = await captureOnce(harness);
  harness.setOverlayFails(true);
  const failed = await call(harness.router, { type: MSG.overlayReopen, draftId: draft.draft_id });
  assert.equal(failed.ok, false);
  if (!failed.ok) assert.equal(failed.error.code, "overlay_unavailable");

  harness.setOverlayFails(false);
  harness.setActiveTab({ id: 9, windowId: 4, url: "https://example.test/other", title: "Other" });
  const reopened = expectOk(
    await call<{ overlayOpen: boolean; draft: CaptureDraft }>(harness.router, {
      type: MSG.overlayReopen,
      draftId: draft.draft_id,
    }),
  );
  assert.equal(reopened.overlayOpen, true);
  assert.equal(reopened.draft.draft_id, draft.draft_id);
  assert.deepEqual(harness.calls.injectedTabs.at(-1), 9);
  const grant = harness.calls.tabMessages.at(-1)?.message.grant;
  assert.ok(typeof grant === "string" && isUuidV7(grant));
  assert.notEqual(grant, harness.calls.tabMessages[0]?.message.grant);
  assert.deepEqual(harness.calls.tabMessages.at(-1), {
    tabId: 9,
    message: { type: MSG.hostOpen, draftId: draft.draft_id, grant },
  });

  harness.setActiveTab({ id: 9, windowId: 4, url: "about:blank", title: "Blank" });
  const unsupported = await call(harness.router, { type: MSG.overlayReopen, draftId: draft.draft_id });
  assert.equal(unsupported.ok, false);
  if (!unsupported.ok) assert.equal(unsupported.error.code, "unsupported_page");

  const missing = await call(harness.router, {
    type: MSG.overlayReopen,
    draftId: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
  });
  assert.equal(missing.ok, false);
  if (!missing.ok) assert.equal(missing.error.code, "not_found");
});

test("api.testConnection relays health + auth/me + projects through the background client", async () => {
  const harness = createHarness();
  const { impl, calls } = mockFetch((url) => {
    if (url.endsWith("/health/live")) return jsonResponse({ status: "ok", server_time: BASE_TIME });
    if (url.endsWith("/api/v1/auth/me")) {
      return jsonResponse(validAuthMe({ available_projects: [] }));
    }
    if (url.endsWith("/api/v1/projects?limit=50")) {
      return jsonResponse({ items: [{ id: IDS.project, name: "Atrium" }], has_more: false });
    }
    return jsonResponse({ error: { code: "not_found", message: "no route" } }, 404);
  });
  harness.setFetch(impl);

  const response = expectOk(
    await call<{
      result: {
        ok: true;
        server_time: string | null;
        projects: Array<{ id: string }>;
        profile: { display_name: string | null; scopes: string[] };
      };
    }>(harness.router, {
      type: MSG.apiTestConnection,
      server_url: "https://atrium.test/",
      token: VALID_PAT,
    }),
  );
  assert.equal(response.result.ok, true);
  assert.equal(response.result.server_time, BASE_TIME);
  assert.deepEqual(response.result.projects, [{ id: IDS.project, name: "Atrium", role: null }]);
  assert.equal(response.result.profile.display_name, "Erik Example");
  assert.ok(response.result.profile.scopes.includes("capture:write"));
  assert.equal(calls.length, 3);
  assert.equal(calls[1]!.url, "https://atrium.test/api/v1/auth/me");
  assert.equal(calls[2]!.url, "https://atrium.test/api/v1/projects?limit=50");
  assert.equal(
    (calls[2]!.init.headers as Record<string, string>).Authorization,
    `Bearer ${VALID_PAT}`,
  );

  const before = calls.length;
  const badToken = await call(harness.router, {
    type: MSG.apiTestConnection,
    server_url: "https://atrium.test",
    token: "atr_agt_" + "A".repeat(43),
  });
  assert.equal(badToken.ok, false);
  if (!badToken.ok) assert.equal(badToken.error.code, "validation_failed");
  const badUrl = await call(harness.router, {
    type: MSG.apiTestConnection,
    server_url: "ftp://atrium.test",
    token: VALID_PAT,
  });
  assert.equal(badUrl.ok, false);
  if (!badUrl.ok) assert.equal(badUrl.error.code, "validation_failed");
  assert.equal(calls.length, before);
});

test("api.testConnection with saved config persists profile/projects and rejects admin/read-only PATs", async () => {
  // Admin-scoped PAT is rejected and the non-compliant saved token is cleared.
  const adminHarness = createHarness();
  await saveConfig(
    { server_url: "https://atrium.test", token: VALID_PAT, connected: false },
    adminHarness.storage,
  );
  adminHarness.setFetch(
    mockFetch((url) => {
      if (url.endsWith("/health/live")) return jsonResponse({ status: "ok", server_time: BASE_TIME });
      if (url.endsWith("/api/v1/auth/me")) {
        return jsonResponse(
          validAuthMe({
            principal: {
              ...validAuthMe().principal,
              scopes: ["capture:write", "ops:admin"],
            },
          }),
        );
      }
      return jsonResponse({ items: [] });
    }).impl,
  );
  const admin = await call(adminHarness.router, { type: MSG.apiTestConnection });
  assert.equal(admin.ok, false);
  if (!admin.ok) assert.equal(admin.error.code, "admin_token");
  assert.equal((await loadConfig(adminHarness.storage)).token, "");
  assert.equal((await loadConfig(adminHarness.storage)).connected, false);

  // Read-only PAT rejected.
  const roHarness = createHarness();
  await saveConfig(
    { server_url: "https://atrium.test", token: VALID_PAT, connected: false },
    roHarness.storage,
  );
  roHarness.setFetch(
    mockFetch((url) => {
      if (url.endsWith("/health/live")) return jsonResponse({ status: "ok" });
      if (url.endsWith("/api/v1/auth/me")) {
        return jsonResponse(
          validAuthMe({
            principal: { ...validAuthMe().principal, read_only: true },
          }),
        );
      }
      return jsonResponse({ items: [] });
    }).impl,
  );
  const readOnly = await call(roHarness.router, { type: MSG.apiTestConnection });
  assert.equal(readOnly.ok, false);
  if (!readOnly.ok) assert.equal(readOnly.error.code, "read_only_token");
  assert.equal((await loadConfig(roHarness.storage)).token, "");

  // Valid saved PAT promotes config to connected with bounded projects/roles.
  const harness = createHarness();
  await saveConfig(
    { server_url: "https://atrium.test/", token: VALID_PAT, connected: false },
    harness.storage,
  );
  harness.setFetch(
    mockFetch((url) => {
      if (url.endsWith("/health/live")) return jsonResponse({ status: "ok", server_time: BASE_TIME });
      if (url.endsWith("/api/v1/auth/me")) return jsonResponse(validAuthMe());
      return jsonResponse({ items: [{ id: IDS.project, name: "Atrium", slug: "atrium" }] });
    }).impl,
  );
  const ok = await call(harness.router, { type: MSG.apiTestConnection });
  assert.equal(ok.ok, true);
  const stored = await loadConfig(harness.storage);
  assert.equal(stored.connected, true);
  assert.equal(stored.project_id, IDS.project);
  assert.equal(stored.projects[0]!.role, "member");
  assert.equal(stored.profile?.email, "erik@atrium.test");
  assert.equal(stored.profile?.token_id, validAuthMe().principal.token_id);
  assert.equal(stored.profile?.global_role, "owner");
  assert.equal(JSON.stringify(ok).includes(VALID_PAT), false);
});

test("api.testConnection maps API errors without leaking the PAT", async () => {
  const harness = createHarness();
  const { impl } = mockFetch((url) => {
    if (url.endsWith("/health/live")) return jsonResponse({ status: "ok" });
    return jsonResponse(
      {
        error: {
          code: "invalid_token",
          message: `Token ${VALID_PAT} rejected`,
          request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
          retryable: false,
        },
      },
      401,
    );
  });
  harness.setFetch(impl);
  const response = await call(harness.router, {
    type: MSG.apiTestConnection,
    server_url: "https://atrium.test",
    token: VALID_PAT,
  });
  assert.equal(response.ok, false);
  if (!response.ok) {
    assert.equal(response.error.code, "invalid_token");
    assert.equal(response.error.status, 401);
    assert.equal(response.error.message.includes(VALID_PAT), false);
    assert.match(response.error.message, /\[REDACTED\]/);
  }
});

test("api.submitCapture uploads the draft, removes it on success and records failures", async () => {
  const harness = createHarness();
  await saveConfig(
    {
      server_url: "https://atrium.test",
      token: VALID_PAT,
      connected: true,
      connected_at: BASE_TIME,
      project_id: IDS.project,
      profile: verified,
      projects: [{ id: IDS.project, name: "Atrium", role: "member" }],
    },
    harness.storage,
  );
  const { draft } = await captureOnce(harness);
  const annotation = createAnnotationForDraft(
    draft,
    { type: "pin", point: { x: 0.5, y: 0.5 } },
    { color: "#f43f5e" },
  );
  expectOk(
    await call(harness.router, {
      type: MSG.draftSetAnnotations,
      draftId: draft.draft_id,
      annotations: [annotation],
    }),
  );

  const { impl, calls } = mockFetch(() =>
    jsonResponse(
      {
        capture: { id: IDS.capture, kind: "screenshot" },
        round: { id: IDS.round, round_number: 1 },
        uploaded_parts: [],
      },
      201,
    ),
  );
  harness.setFetch(impl);
  const response = expectOk(
    await call<{
      result: { capture_id: string; round_id: string | null };
      draft_id: string;
      receipt: { capture_id: string; round_id: string | null };
    }>(harness.router, {
      type: MSG.apiSubmitCapture,
      draftId: draft.draft_id,
    }),
  );
  assert.equal(response.result.capture_id, IDS.capture);
  assert.equal(response.result.round_id, IDS.round);
  assert.equal(response.receipt.capture_id, IDS.capture);
  assert.equal(response.draft_id, draft.draft_id);
  assert.equal(calls.length, 1);
  assert.equal(calls[0]!.url, `https://atrium.test/api/v1/projects/${IDS.project}/captures`);
  assert.equal(calls[0]!.init.method, "POST");
  const headers = calls[0]!.init.headers as Record<string, string>;
  assert.equal(headers.Authorization, `Bearer ${VALID_PAT}`);
  assert.ok(isUuidV7(headers["Idempotency-Key"]));
  const form = calls[0]!.init.body as FormData;
  const metadata = JSON.parse(form.get("metadata") as string);
  assert.equal(metadata.schema_version, 1);
  assert.equal(metadata.kind, "screenshot");
  assert.equal(metadata.source, "extension");
  assert.equal(metadata.annotations.length, 1);
  assert.equal(metadata.annotations[0].number, 1);
  assert.equal("draft_id" in metadata, false);
  assert.equal("image_data_url" in metadata, false);
  assert.equal(JSON.stringify(metadata).includes(VALID_PAT), false);
  assert.ok(form.get("media") instanceof Blob);
  assert.equal((await loadDraftStore(harness.storage)).drafts.length, 0);
  assert.equal((await loadQueueStore(harness.storage)).items.length, 0);
  const receipts = await loadReceiptStore(harness.storage);
  assert.equal(receipts.receipts.length, 1);
  assert.equal(receipts.receipts[0]!.capture_id, IDS.capture);
  assert.equal((await harness.sessionStorage.get(ACTIVE_SESSION_KEY))[ACTIVE_SESSION_KEY], undefined);
  assert.deepEqual(harness.calls.tabMessages.at(-1), {
    tabId: 7,
    message: { type: MSG.hostClose, draftId: draft.draft_id, grant: harness.calls.tabMessages[0]!.message.grant },
  });
});

test("api.submitCapture records a failed draft with a redacted error and enforces connection state", async () => {
  // not connected
  const notConnected = createHarness();
  const draftA = (await captureOnce(notConnected)).draft;
  const missingConfig = await call(notConnected.router, {
    type: MSG.apiSubmitCapture,
    draftId: draftA.draft_id,
  });
  assert.equal(missingConfig.ok, false);
  if (!missingConfig.ok) assert.equal(missingConfig.error.code, "not_connected");

  // connected but no project id
  const harness = createHarness();
  await saveConfig(
    {
      server_url: "https://atrium.test",
      token: VALID_PAT,
      connected: true,
      connected_at: BASE_TIME,
      project_id: null,
    },
    harness.storage,
  );
  const { draft } = await captureOnce(harness);
  const noProject = await call(harness.router, {
    type: MSG.apiSubmitCapture,
    draftId: draft.draft_id,
  });
  assert.equal(noProject.ok, false);
  if (!noProject.ok) assert.equal(noProject.error.code, "project_required");

  // provide project and fail the upload with the token echoed by the server
  await saveConfig(
    {
      server_url: "https://atrium.test",
      token: VALID_PAT,
      connected: true,
      connected_at: BASE_TIME,
      project_id: IDS.project,
      profile: verified,
      projects: [{ id: IDS.project, name: "Atrium", role: "member" }],
    },
    harness.storage,
  );
  const { impl } = mockFetch(() =>
    jsonResponse(
      {
        error: {
          code: "validation_failed",
          message: `Upload rejected for ${VALID_PAT}`,
          request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
          retryable: false,
        },
      },
      422,
    ),
  );
  harness.setFetch(impl);
  const failed = await call(harness.router, {
    type: MSG.apiSubmitCapture,
    draftId: draft.draft_id,
  });
  assert.equal(failed.ok, false);
  if (!failed.ok) {
    assert.equal(failed.error.code, "validation_failed");
    assert.equal(failed.error.status, 422);
    assert.equal(failed.error.message.includes(VALID_PAT), false);
    assert.match(failed.error.message, /\[REDACTED\]/);
  }
  const store = await loadDraftStore(harness.storage);
  assert.equal(store.drafts.length, 1);
  assert.equal(store.drafts[0]!.upload_state, "failed");
  assert.match(store.drafts[0]!.last_error ?? "", /\[REDACTED\]/);
  assert.equal((store.drafts[0]!.last_error ?? "").includes(VALID_PAT), false);
  assert.ok((await harness.sessionStorage.get(ACTIVE_SESSION_KEY))[ACTIVE_SESSION_KEY]);
  const queue = await loadQueueStore(harness.storage);
  assert.equal(queue.items.length, 1);
  assert.equal(queue.items[0]!.status, "failed");
  assert.equal(queue.items[0]!.attempts, 1);
});

test("offline submit queues with backoff, redacts notes before upload and retries with the same idempotency key", async () => {
  const harness = createHarness();
  await saveConfig(
    {
      server_url: "https://atrium.test",
      token: VALID_PAT,
      connected: true,
      connected_at: BASE_TIME,
      project_id: IDS.project,
      profile: {
        account_id: IDS.user,
        display_name: "Erik",
        email: "erik@atrium.test",
        scopes: ["capture:write", "task:write"],
        read_only: false,
      },
      projects: [{ id: IDS.project, name: "Atrium", role: "member" }],
    },
    harness.storage,
  );
  const { draft } = await captureOnce(harness);
  const annotation = createAnnotationForDraft(
    draft,
    { type: "pin", point: { x: 0.5, y: 0.5 } },
    { color: "#f43f5e" },
  );
  expectOk(
    await call(harness.router, {
      type: MSG.draftSetAnnotations,
      draftId: draft.draft_id,
      annotations: [annotation],
    }),
  );
  expectOk(
    await call(harness.router, {
      type: MSG.draftUpdateNote,
      draftId: draft.draft_id,
      annotationId: annotation.id,
      note: `secret ${VALID_PAT} and password=hunter2`,
    }),
  );

  // Server unreachable -> queued with retry_wait and no upload failure state on the draft.
  const offline = await call(harness.router, {
    type: MSG.apiSubmitCapture,
    draftId: draft.draft_id,
  });
  assert.equal(offline.ok, false);
  if (!offline.ok) {
    assert.equal(offline.error.code, "network_error");
    assert.equal(offline.error.message.includes(VALID_PAT), false);
  }
  let queue = await loadQueueStore(harness.storage);
  assert.equal(queue.items.length, 1);
  const queued = queue.items[0]!;
  assert.equal(queued.status, "retry_wait");
  assert.equal(queued.attempts, 1);
  assert.equal(isUuidV7(queued.idempotency_key), true);
  assert.equal(queued.next_retry_at, BASE_DATE.getTime() + 2_000);
  assert.equal(queued.project_id, IDS.project);
  assert.equal(queued.account_id, IDS.user);
  assert.equal(queued.server_origin, "https://atrium.test");
  assert.equal(queued.last_error?.includes(VALID_PAT), false);
  const storedDraft = (await loadDraftStore(harness.storage)).drafts[0]!;
  assert.equal(storedDraft.upload_state, "local");
  assert.equal(storedDraft.last_error, undefined);

  // Not due yet -> automatic flush skips the item.
  const notDue = expectOk(
    await call<{ processed: number; remaining: number }>(harness.router, {
      type: MSG.apiProcessQueue,
    }),
  );
  assert.equal(notDue.processed, 0);
  assert.equal(notDue.remaining, 1);

  // After backoff elapses the queue retries and uploads the redacted metadata.
  harness.setNow(new Date(BASE_DATE.getTime() + 3_000));
  const { impl, calls } = mockFetch((url, init) => {
    assert.equal(url, `https://atrium.test/api/v1/projects/${IDS.project}/captures`);
    assert.equal((init.headers as Record<string, string>)["Idempotency-Key"], queued.idempotency_key);
    return jsonResponse(
      { capture: { id: IDS.capture }, round: { id: IDS.round }, uploaded_parts: [] },
      201,
    );
  });
  harness.setFetch(impl);
  const flushed = expectOk(
    await call<{ processed: number; sent: string[]; remaining: number }>(harness.router, {
      type: MSG.apiProcessQueue,
    }),
  );
  assert.equal(flushed.processed, 1);
  assert.deepEqual(flushed.sent, [draft.draft_id]);
  assert.equal(flushed.remaining, 0);
  assert.equal(calls.length, 1);
  const form = calls[0]!.init.body as FormData;
  const metadata = JSON.parse(form.get("metadata") as string);
  assert.equal(metadata.annotations[0].note.includes(VALID_PAT), false);
  assert.equal(metadata.annotations[0].note.includes("hunter2"), false);
  assert.match(metadata.annotations[0].note, /\[REDACTED\]/);
  assert.equal(calls[0]!.url.includes(VALID_PAT), false);
  assert.equal(String(form.get("metadata")).includes(VALID_PAT), false);
  assert.equal((calls[0]!.init.headers as Record<string, string>).Authorization, `Bearer ${VALID_PAT}`);
  queue = await loadQueueStore(harness.storage);
  assert.equal(queue.items.length, 0);
  assert.equal((await loadDraftStore(harness.storage)).drafts.length, 0);
  const receipts = await loadReceiptStore(harness.storage);
  assert.equal(receipts.receipts.length, 1);
  assert.equal(receipts.receipts[0]!.capture_id, IDS.capture);
});

test("rate-limited failures honor Retry-After and manual retry resets the queue item", async () => {
  const harness = createHarness();
  await saveConfig(
    {
      server_url: "https://atrium.test",
      token: VALID_PAT,
      connected: true,
      connected_at: BASE_TIME,
      project_id: IDS.project,
      profile: verified,
      projects: [{ id: IDS.project, name: "Atrium", role: "member" }],
    },
    harness.storage,
  );
  const { draft } = await captureOnce(harness);
  harness.setFetch(
    mockFetch(() =>
      jsonResponse(
        {
          error: {
            code: "rate_limited",
            message: "slow down",
            request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
            retryable: true,
            details: { retry_after_ms: 30_000 },
          },
        },
        429,
      ),
    ).impl,
  );
  const limited = await call(harness.router, { type: MSG.apiSubmitCapture, draftId: draft.draft_id });
  assert.equal(limited.ok, false);
  if (!limited.ok) assert.equal(limited.error.code, "rate_limited");
  const queue = await loadQueueStore(harness.storage);
  assert.equal(queue.items[0]!.status, "retry_wait");
  assert.equal(queue.items[0]!.next_retry_at, BASE_DATE.getTime() + 30_000);
  const key = queue.items[0]!.idempotency_key;

  // Manual retryAll resets the waiting item immediately and preserves the idempotency key.
  const retry = mockFetch(() =>
    jsonResponse({ capture: { id: IDS.capture }, round: { id: IDS.round } }, 201),
  );
  harness.setFetch(retry.impl);
  const processed = expectOk(
    await call<{ processed: number; sent: string[] }>(harness.router, {
      type: MSG.apiProcessQueue,
      retryAll: true,
    }),
  );
  assert.deepEqual(processed.sent, [draft.draft_id]);
  assert.equal(
    (retry.calls[0]!.init.headers as Record<string, string>)["Idempotency-Key"],
    key,
  );
});

test("queue items bound to another server/account stay untouched and hidden in the current connection", async () => {
  const harness = createHarness();
  await saveConfig(
    {
      server_url: "https://atrium.test",
      token: VALID_PAT,
      connected: true,
      connected_at: BASE_TIME,
      project_id: IDS.project,
      profile: {
        account_id: IDS.user,
        display_name: "Erik",
        email: "erik@atrium.test",
        scopes: ["capture:write"],
        read_only: false,
      },
      projects: [{ id: IDS.project, name: "Atrium", role: "member" }],
    },
    harness.storage,
  );
  const { draft } = await captureOnce(harness);
  harness.setFetch(async () => {
    throw new TypeError("offline");
  });
  await call(harness.router, { type: MSG.apiSubmitCapture, draftId: draft.draft_id });
  const raw = await harness.storage.get(QUEUE_STORAGE_KEY);
  await harness.storage.set({
    [QUEUE_STORAGE_KEY]: {
      schema_version: 1,
      items: [
        {
          ...(raw[QUEUE_STORAGE_KEY] as { items: Array<Record<string, unknown>> }).items[0],
          server_origin: "https://other.atrium.test",
          account_id: IDS.draft2,
        },
      ],
    },
  });
  const before = await loadQueueStore(harness.storage);
  const { impl, calls } = mockFetch(() => jsonResponse({}));
  harness.setFetch(impl);
  const result = expectOk(
    await call<{ processed: number; sent: string[]; remaining: number }>(harness.router, {
      type: MSG.apiProcessQueue,
      retryAll: true,
    }),
  );
  assert.equal(result.processed, 0);
  assert.equal(result.sent.length, 0);
  assert.equal(result.remaining, 0);
  assert.deepEqual(await loadQueueStore(harness.storage), before);
  assert.equal(calls.length, 0);
  assert.equal((await loadDraftStore(harness.storage)).drafts.length, 1);
});

const otherProject = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01";
const verified = {
  account_id: IDS.user, display_name: "Operator", email: null, scopes: ["capture:write"], read_only: false,
};
async function connectedHarness() {
  const h = createHarness();
  await saveConfig({
    server_url: "https://atrium.test/team", token: VALID_PAT,
    connected: true, connected_at: BASE_TIME, project_id: IDS.project,
    profile: { ...verified, scopes: ["capture:write", "task:read", "task:write"] },
    projects: [IDS.project, otherProject].map(id => ({ id, name: "Team", role: "member" })),
  }, h.storage);
  const { draft } = await captureOnce(h);
  h.setFetch(async () => { throw new TypeError("offline"); });
  return { ...h, draftId: draft.draft_id };
}

function uploaded() {
  return jsonResponse({ capture: { id: IDS.capture }, round: { id: IDS.round } }, 201);
}

for (const type of [MSG.draftSetDestination, MSG.apiSubmitCapture]) {
  test(`${type}: a stale destination cannot modify an existing screenshot retry`, async () => {
    const h = await connectedHarness();
    const id = { draftId: h.draftId, projectId: IDS.project };
    expectOk(await call(h.router, { type: MSG.draftSetDestination, ...id, taskId: IDS.task }));
    await call(h.router, { type: MSG.apiSubmitCapture, ...id, taskId: IDS.task });
    const queue = await loadQueueStore(h.storage);
    assert.equal(queue.items[0]?.task_id, IDS.task);
    const before = await loadDraftStore(h.storage);
    const fetch = mockFetch(uploaded);
    h.setFetch(fetch.impl);
    for (const expectedDestination of [
      { kind: "screenshot", projectId: otherProject, taskId: IDS.task },
      { kind: "screenshot", projectId: IDS.project, taskId: null },
      { kind: "trace", projectId: IDS.project, taskId: IDS.task },
      null, {},
    ]) {
      const result = await call(h.router, { type, ...id, taskId: null, expectedDestination });
      assert.equal(result.ok, false);
      if (!result.ok) assert.equal(result.error.code, "upload_changed");
    }
    assert.deepEqual(await loadQueueStore(h.storage), queue);
    assert.deepEqual(await loadDraftStore(h.storage), before);
    assert.equal(fetch.calls.length, 0);
  });
}

test("queue retries bind the explicit task override and original key even when destination is null", async () => {
  for (const taskId of [IDS.task, null]) {
    const h = await connectedHarness();
    expectOk(await call(h.router, {
      type: MSG.draftSetDestination, draftId: h.draftId, taskId: taskId ? null : IDS.task,
    }));
    await call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId, taskId });
    const queued = (await loadQueueStore(h.storage)).items[0]!;
    h.setNow(new Date(BASE_DATE.getTime() + 3000));
    const retry = mockFetch(uploaded);
    h.setFetch(retry.impl);
    const response = expectOk(await call<{ sent: string[] }>(h.router, { type: MSG.apiProcessQueue }));
    assert.deepEqual(response.sent, [h.draftId]);
    const request = retry.calls[0]!.init;
    assert.equal(JSON.parse((request.body as FormData).get("metadata") as string).task_id ?? null, taskId);
    assert.equal(new Headers(request.headers).get("Idempotency-Key"), queued.idempotency_key);
    assert.equal((await loadReceiptStore(h.storage)).receipts[0]?.task_id ?? null, taskId);
  }
});

test("automatic and retry-all never retarget queue entries across accounts, project or server base paths", async () => {
  const h = await connectedHarness();
  await call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId });
  const config = await loadConfig(h.storage);
  const before = await loadQueueStore(h.storage);
  const retry = mockFetch(uploaded);
  h.setFetch(retry.impl);
  h.setNow(new Date(BASE_DATE.getTime() + 5000));
  for (const override of [
    { project_id: otherProject }, { server_url: "https://atrium.test/other" },
    { token: OTHER_PAT, profile: { ...verified, account_id: IDS.draft2 } },
    { token: OTHER_PAT, profile: null },
  ]) {
    await saveConfig({ ...config, ...override }, h.storage);
    for (const retryAll of [false, true]) {
      const response = expectOk(await call<{processed: number; remaining: number; next_retry_at: number | null}>(
        h.router, { type: MSG.apiProcessQueue, retryAll },
      ));
      assert.equal(response.processed, 0);
      assert.equal(response.remaining, 0);
      assert.equal(response.next_retry_at, null);
      assert.deepEqual(await loadQueueStore(h.storage), before);
    }
    const direct = await call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId });
    assert.equal(direct.ok, false);
    assert.deepEqual(await loadQueueStore(h.storage), before);
  }
  assert.equal(retry.calls.length, 0);
});

test("expired and legacy unbound uploads are held for review, even on Retry all", async () => {
  for (const legacy of [false, true]) {
    const h = await connectedHarness();
    await call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId });
    if (legacy) {
      const queue = await loadQueueStore(h.storage);
      const item = queue.items[0]! as unknown as Record<string, unknown>;
      delete item.fingerprint;
      await h.storage.set({ [QUEUE_STORAGE_KEY]: queue });
    }
    const retry = mockFetch(uploaded);
    h.setFetch(retry.impl);
    h.setNow(new Date(BASE_DATE.getTime() + (legacy ? 5000 : 24 * 3600_000)));
    for (const retryAll of [false, true]) {
      const state = expectOk(await call<{ sent: string[]; next_retry_at: number | null }>(h.router, {
        type: MSG.apiProcessQueue, retryAll,
      }));
      assert.deepEqual(state.sent, []);
      assert.equal(state.next_retry_at, null);
      assert.equal((await loadQueueStore(h.storage)).items[0]?.status, "failed");
    }
    assert.equal(retry.calls.length, 0);
    assert.equal((await loadDraftStore(h.storage)).drafts.length, 1);
  }
});

test("pending changes before Send are persisted first, cancellation cannot affect a different account", async () => {
  const h = await connectedHarness();
  const change = call(h.router, { type: MSG.draftSetSummary, draftId: h.draftId, summary: "After blur" });
  const send = call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId });
  expectOk(await change);
  const failure = await send;
  assert.equal(failure.ok, false);
  if (!failure.ok) assert.equal(failure.error.code, "network_error");
  const queue = await loadQueueStore(h.storage);
  const key = queue.items[0]!.idempotency_key;
  const cancel = { type: MSG.cancelUpload, draftId: h.draftId, key };
  assert.equal((await call(h.router, { ...cancel, key: IDS.draft2 })).ok, false);
  const config = await loadConfig(h.storage);
  await saveConfig({ ...config, token: OTHER_PAT, profile: { ...verified, account_id: IDS.draft2 } }, h.storage);
  assert.equal((await call(h.router, cancel)).ok, false);
  for (const action of [
    { type: MSG.draftGet, draftId: h.draftId },
    { type: MSG.draftSetActive, draftId: h.draftId },
    { type: MSG.overlayReopen, draftId: h.draftId },
    { type: MSG.draftSetSummary, draftId: h.draftId, summary: "Not mine" },
    { type: MSG.draftDelete, draftId: h.draftId },
    { type: MSG.draftClearAll },
  ]) {
    const reply = await call(h.router, action);
    assert.equal(reply.ok, false, `blocked ${action.type} from a stale panel`);
  }
  const list = expectOk<{ store: { drafts: CaptureDraft[] } }>(await call(h.router, { type: MSG.draftList }));
  assert.equal(list.store.drafts.length, 0);
  const exported = expectOk<{ count: number }>(await call(h.router, { type: MSG.draftExportBundle }));
  assert.equal(exported.count, 0);
  assert.deepEqual(await loadQueueStore(h.storage), queue);
  await saveConfig(config, h.storage);
  expectOk(await call(h.router, cancel));
  assert.equal((await loadQueueStore(h.storage)).items.length, 0);
  assert.equal((await loadDraftStore(h.storage)).drafts[0]?.summary, "After blur");
});

test("a stale Send cannot move an unsent local draft to a different account on the same project", async () => {
  const h = await connectedHarness();
  const old = await loadConfig(h.storage);
  const expected = connectionReference(old);
  await saveConfig({ ...old, token: OTHER_PAT, profile: { ...verified, account_id: IDS.draft2 } }, h.storage);
  const network = mockFetch(uploaded);
  h.setFetch(network.impl);
  const response = await call(h.router, {
    type: MSG.apiSubmitCapture, draftId: h.draftId, projectId: IDS.project, expected,
  });
  assert.equal(response.ok, false);
  if (!response.ok) assert.equal(response.error.code, "connection_changed");
  assert.equal(network.calls.length, 0);
  assert.equal((await loadQueueStore(h.storage)).items.length, 0);
  assert.equal((await loadDraftStore(h.storage)).drafts.length, 1);
});

test("a delayed Send cannot switch to another PAT verified for the same project and account", async () => {
  const h = await connectedHarness();
  const current = await loadConfig(h.storage);
  const old = await saveConfig({ ...current, profile: { ...current.profile!, token_id: IDS.draft2 } }, h.storage);
  const expected = connectionReference(old);
  const saved = await saveConfig({
    ...old, token: OTHER_PAT, profile: { ...old.profile!, token_id: validAuthMe().principal.token_id },
  }, h.storage);
  const network = mockFetch(uploaded);
  h.setFetch(network.impl);
  const response = await call(h.router, {
    type: MSG.apiSubmitCapture, draftId: h.draftId, projectId: IDS.project, expected,
  });
  assert.equal(response.ok, false);
  if (!response.ok) assert.equal(response.error.code, "connection_changed");
  assert.equal(network.calls.length, 0);
  assert.deepEqual(await loadConfig(h.storage), saved);
  assert.equal((await loadQueueStore(h.storage)).items.length, 0);
  assert.equal((await loadDraftStore(h.storage)).drafts.length, 1);
});

test("offline JSON stays in the initiating panel scope throughout media selection", async () => {
  for (const delayed of [false, true]) {
    const h = await connectedHarness();
    const before = await loadConfig(h.storage);
    const replaceAccount = () => saveConfig({
      ...before, token: OTHER_PAT, profile: { ...verified, account_id: IDS.draft2 },
    }, h.storage);
    let read = false;
    const get = h.storage.get.bind(h.storage);
    h.storage.get = async keys => {
      const value = await get(keys);
      if (keys === DRAFTS_STORAGE_KEY) {
        read = true;
        if (delayed) await replaceAccount();
      }
      return value;
    };
    if (!delayed) await replaceAccount();
    const reply = await call(h.router, {
      type: MSG.draftExportBundle, expected: connectionReference(before),
    });
    assert.equal(reply.ok, false);
    if (!reply.ok) assert.equal(reply.error.code, "connection_changed");
    assert.equal("json" in reply, false);
    assert.equal(read, delayed);
  }
});

test("an edit to a waiting draft requires a new Send with its own idempotency key", async () => {
  const h = await connectedHarness();
  await call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId });
  const key = (await loadQueueStore(h.storage)).items[0]!.idempotency_key;
  expectOk(await call(h.router, { type: MSG.draftSetSummary, draftId: h.draftId, summary: "Review before sending" }));
  const retry = mockFetch(uploaded);
  h.setFetch(retry.impl);
  h.setNow(new Date(BASE_DATE.getTime() + 3000));
  expectOk(await call(h.router, { type: MSG.apiProcessQueue, retryAll: true }));
  assert.equal(retry.calls.length, 0);
  expectOk(await call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId }));
  assert.equal(retry.calls.length, 1);
  assert.notEqual(new Headers(retry.calls[0]!.init.headers).get("Idempotency-Key"), key);
});

function gate() {
  let resolve!: () => void;
  const promise = new Promise<void>(yes => { resolve = yes; });
  return { promise, resolve };
}

test("progress, cancellation and late receipts stay within the original project, installation and account", async () => {
  for (const override of [
    { project_id: otherProject }, { server_url: "https://atrium.test/other" },
    { token: OTHER_PAT, profile: { ...verified, account_id: IDS.draft2 } },
  ]) {
    const h = await connectedHarness();
    const begun = gate();
    const finish = gate();
    const request = mockFetch(async () => { begun.resolve(); await finish.promise; return uploaded(); });
    h.setFetch(request.impl);
    const pending = call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId });
    await begun.promise;
    const snapshot = await loadQueueStore(h.storage);
    const inspect = async () => expectOk(await call<{ uploads: { attemptId: string }[] }>(h.router,
      { type: MSG.apiProcessQueue, inspect: true })).uploads;
    try {
      const { attemptId } = (await inspect())[0]!;
      const config = await loadConfig(h.storage);
      await saveConfig({ ...config, ...override }, h.storage);
      assert.deepEqual(await inspect(), []);
      assert.equal((await call(h.router, { type: MSG.cancelUpload, draftId: h.draftId, attemptId })).ok, false);
    } finally {
      finish.resolve();
    }
    assert.equal((await pending).ok, false);
    assert.deepEqual(await loadQueueStore(h.storage), snapshot);
    assert.equal((await loadDraftStore(h.storage)).drafts.length, 1);
    assert.equal((await loadReceiptStore(h.storage)).receipts.length, 0);
  }
});

test("a late success or old cancel cannot acknowledge or stop a live retry with the same key", async () => {
  const h = await connectedHarness();
  const started = [gate(), gate()];
  const stopped = [gate(), gate()];
  let index = 0;
  const request = mockFetch(async () => {
    const turn = index++;
    started[turn]!.resolve();
    await stopped[turn]!.promise;
    return uploaded();
  });
  h.setFetch(request.impl);
  const pending = call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId, taskId: IDS.task });
  await started[0]!.promise;
  try {
    const first = (await loadQueueStore(h.storage)).items[0]!;
    const stop = { type: MSG.cancelUpload, draftId: h.draftId, attemptId: first.attempt_id };
    expectOk(await call(h.router, stop));
    assert.equal((await pending).ok, false);
    const retry = call(h.router, { type: MSG.apiProcessQueue, retryId: h.draftId,
      key: first.idempotency_key, attemptId: first.attempt_id });
    await started[1]!.promise;
    const second = (await loadQueueStore(h.storage)).items[0]!;
    assert.notEqual(second.attempt_id, first.attempt_id);
    assert.equal(second.idempotency_key, first.idempotency_key);
    assert.equal(second.task_id, IDS.task);
    stopped[0]!.resolve();
    assert.equal((await call(h.router, stop)).ok, false);
    assert.equal(request.calls[1]!.init.signal?.aborted, false);
    assert.equal((await loadDraftStore(h.storage)).drafts.length, 1);
    assert.equal((await loadReceiptStore(h.storage)).receipts.length, 0);
    stopped[1]!.resolve();
    expectOk(await retry);
    assert.equal((await loadReceiptStore(h.storage)).receipts.length, 1);
  } finally {
    for (const stop of stopped) stop.resolve();
  }
});

test("revoked grants stop a stalled request even if the same pairing returns", async () => {
  const h = await connectedHarness();
  const begun = gate();
  const finish = gate();
  const request = mockFetch(async () => { begun.resolve(); await finish.promise; return uploaded(); });
  h.setFetch(request.impl);
  const pending = call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId });
  await begun.promise;
  h.router.revokeUploadOrigins(["https://other.test/*"]);
  assert.equal(request.calls[0]?.init.signal?.aborted, false);
  h.router.revokeUploadOrigins(["https://atrium.test/*"]);
  try {
    assert.equal(request.calls[0]?.init.signal?.aborted, true);
    assert.equal((await pending).ok, false);
  } finally {
    finish.resolve();
  }
  assert.equal((await loadDraftStore(h.storage)).drafts.length, 1);
  assert.equal((await loadReceiptStore(h.storage)).receipts.length, 0);
  assert.equal(expectOk(await call<{ processed: number }>(h.router, { type: MSG.apiProcessQueue })).processed, 0);
});

test("revocation before a successful response blocks acknowledgement without relying on an event", async () => {
  const h = await connectedHarness();
  h.setFetch(mockFetch(() => {
    h.revokeGrant();
    return uploaded();
  }).impl);
  const response = await call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId });
  assert.equal(response.ok, false);
  assert.equal((await loadDraftStore(h.storage)).drafts.length, 1);
  assert.equal((await loadReceiptStore(h.storage)).receipts.length, 0);
  assert.equal((await loadQueueStore(h.storage)).items[0]?.status, "failed");
});

test("slow uploads allow edits; no duplicate, stale deletion, rollback or resurrection", async () => {
  for (const outcome of ["success", "offline", "delete"]) {
    const h = await connectedHarness();
    const begun = gate();
    const finish = gate();
    const network = mockFetch(async () => {
      begun.resolve();
      await finish.promise;
      if (outcome !== "success") throw new TypeError("offline");
      return uploaded();
    });
    h.setFetch(network.impl);
    const send = call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId });
    await begun.promise;
    const overlap = call(h.router, { type: MSG.apiProcessQueue, retryAll: true });
    expectOk(await call(h.router, outcome === "delete"
      ? { type: MSG.draftDelete, draftId: h.draftId }
      : { type: MSG.draftSetSummary, draftId: h.draftId, summary: "Keep me" }));
    finish.resolve();
    await Promise.all([send, overlap]);
    assert.equal(network.calls.length, 1);
    const drafts = (await loadDraftStore(h.storage)).drafts;
    assert.equal(drafts.length, outcome === "delete" ? 0 : 1);
    if (outcome !== "delete") assert.equal(drafts[0]?.summary, "Keep me");
    assert.equal((await loadReceiptStore(h.storage)).receipts.length, outcome === "success" ? 1 : 0);
    assert.equal((await loadQueueStore(h.storage)).items.some(item => item.status !== "failed"), false);
  }
});

test("receipt, removal and queue acknowledgement use one write, replaying the key after local failure", async () => {
  const h = await connectedHarness();
  const { set } = h.storage;
  let deny = true;
  h.storage.set = async values => {
    if (deny && RECEIPTS_STORAGE_KEY in values) throw new Error("quota");
    return set(values);
  };
  const network = mockFetch(uploaded);
  h.setFetch(network.impl);
  assert.equal((await call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId })).ok, false);
  assert.equal((await loadDraftStore(h.storage)).drafts.length, 1);
  const key = new Headers(network.calls[0]!.init.headers).get("Idempotency-Key");
  assert.equal((await loadQueueStore(h.storage)).items[0]?.idempotency_key, key);
  assert.equal((await loadReceiptStore(h.storage)).receipts.length, 0);
  deny = false;
  expectOk(await call(h.router, { type: MSG.apiProcessQueue, retryAll: true }));
  assert.equal(network.calls.length, 2);
  assert.equal(new Headers(network.calls[1]!.init.headers).get("Idempotency-Key"), key);
  assert.equal((await loadDraftStore(h.storage)).drafts.length, 0);
  assert.equal((await loadReceiptStore(h.storage)).receipts.length, 1);
});

test("task search checks the verified project both before and after each request", async () => {
  const h = await connectedHarness();
  const config = await loadConfig(h.storage);
  const profile = { ...verified, scopes: ["capture:write", "task:read"] };
  const saved = await saveConfig({ ...config, profile }, h.storage);
  const message = { type: MSG.apiListTasks, projectId: IDS.project, expected: connectionReference(saved),
    search: "previous", includeDestinations: true };
  const network = mockFetch(async () => {
    await setSelectedProject(otherProject, h.storage);
    return jsonResponse({ items: [{ id: IDS.task, title: "Previous project", project_id: IDS.project,
      kind: "visual_task", status: "backlog" }] });
  });
  h.setFetch(network.impl);
  for (const change of [{ projectId: otherProject }, { search: null }, { search: VALID_PAT },
    { includeDestinations: [IDS.task] }, { expected: { ...message.expected, account: IDS.task } }]) {
    assert.equal((await call(h.router, { ...message, ...change })).ok, false);
  }
  assert.equal(network.calls.length, 0);
  const result = await call(h.router, message);
  assert.equal(result.ok, false);
  if (!result.ok) assert.equal(result.error.code, "connection_changed");
  assert.equal(network.calls.length, 1);
  assert.equal(JSON.stringify(result).includes("Previous project"), false);
});

for (const lost of ["permission", "account", "token"] as const) {
  test(`refresh drops a late destination after losing ${lost}`, async () => {
    const h = await connectedHarness();
    const config = await loadConfig(h.storage);
    const profile = { ...verified, scopes: ["capture:write", "task:read"] };
    const saved = await saveConfig({ ...config, profile }, h.storage);
    expectOk(await call(h.router, { type: MSG.draftSetDestination, draftId: h.draftId, projectId: IDS.project, taskId: IDS.task }));
    const network = mockFetch(async url => {
      if (url.endsWith("tasks?limit=50")) return jsonResponse({ items: [] });
      if (lost === "permission") h.revokeGrant();
      else if (lost === "account") await saveConfig({ ...config, profile: { ...profile, account_id: IDS.draft } }, h.storage);
      else await saveConfig({ ...config, profile, token: OTHER_PAT }, h.storage);
      return jsonResponse({ id: IDS.task, title: "Former destination", project_id: IDS.project,
        kind: "implementation", status: "ready" });
    });
    h.setFetch(network.impl);
    const result = await call(h.router, { type: MSG.apiListTasks, projectId: IDS.project,
      expected: connectionReference(saved), includeDestinations: true });
    assert.equal(network.calls.length, 2);
    assert.equal(result.ok, false);
    assert.equal(JSON.stringify(result).includes("Former destination"), false);
    assert.equal((await loadDraftStore(h.storage)).drafts[0]?.task_id, IDS.task);
  });
}

async function intakeHarness() {
  const h = await connectedHarness();
  const config = await loadConfig(h.storage);
  const profile = { ...verified, scopes: ["capture:write", "capture:read", "task:read", "task:write"] };
  const saved = await saveConfig({ ...config, profile }, h.storage);
  h.setFetch(mockFetch(uploaded).impl);
  expectOk(await call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId }));
  const store = await loadReceiptStore(h.storage);
  const receipt = store.receipts[0]!;
  const identity = { accountId: IDS.user, projectId: IDS.project, captureId: IDS.capture, expected: connectionReference(saved) };
  return { ...h, store, receipt, identity };
}

for (const restriction of ["tester", "viewer", "unknown", "no-write", "archived", "no-read"] as const) {
  test(`receipt access: ${restriction} cannot send a task link; allowed round comments still work`, async () => {
    const h = await intakeHarness();
    const config = await loadConfig(h.storage);
    const project = config.projects[0]!;
    const profile = config.profile!;
    if (restriction === "tester" || restriction === "viewer") project.role = restriction;
    if (restriction === "unknown") project.role = null;
    if (restriction === "archived") project.status = "archived";
    if (restriction === "no-write") profile.scopes = ["capture:write", "task:read"];
    if (restriction === "no-read") profile.scopes = ["capture:write", "project:read", "task:write"];
    const saved = await saveConfig(config, h.storage);
    const stale = await call(h.router, {
      ...h.identity, type: MSG.apiReceiptComments, targetKind: "round", targetId: IDS.round,
    });
    assert.equal(stale.ok, false);
    if (!stale.ok) assert.equal(stale.error.code, "connection_changed");
    const data = { id: IDS.draft, project_id: IDS.project, target_kind: "round", target_id: IDS.round,
      author_account_id: IDS.user, author_display_name: "Operator", body: "Still allowed", deleted: false,
      created_at: BASE_TIME, updated_at: BASE_TIME, revision: 1 };
    const network = mockFetch((_, init) => jsonResponse(init.method === "GET" ? { items: [data], has_more: false } : data));
    h.setFetch(network.impl);
    const input = { ...h.identity, expected: connectionReference(saved), targetKind: "round",
      targetId: IDS.round, taskId: IDS.task, title: "Test" };
    const denied = [MSG.apiAttachCapture, MSG.apiConversation] as string[];
    if (restriction !== "no-read") denied.push(MSG.apiCreateTaskFromCapture);
    else denied.push(MSG.apiListTasks);
    if (restriction === "archived") denied.push(MSG.apiReceiptComments);
    for (const type of denied) {
      const response = await call(h.router, { ...input, type, body: data.body });
      assert.equal(response.ok, false, type);
      if (!response.ok) assert.equal(response.error.status, restriction === "archived" ? 409 : 403);
    }
    assert.equal(network.calls.length, 0);
    const comments = { ...input, type: MSG.apiReceiptComments };
    expectOk(await call(h.router, comments));
    if (restriction !== "archived") expectOk(await call(h.router, { ...comments, body: data.body }));
    assert.deepEqual(network.calls.map(entry => entry.init.method), restriction === "archived" ? ["GET"] : ["GET", "POST"]);
    assert.deepEqual(await loadReceiptStore(h.storage), h.store);
  });
}

test("changing only permissions revokes an in-flight reply and prevents late disclosure", async () => {
  const h = await intakeHarness();
  const network = mockFetch(async () => {
    const config = await loadConfig(h.storage);
    config.projects[0]!.role = "tester";
    await saveConfig(config, h.storage);
    return jsonResponse({ id: IDS.draft, project_id: IDS.project, target_kind: "round", target_id: IDS.round,
      author_account_id: IDS.user, author_display_name: "Operator", body: "Private", deleted: false,
      created_at: BASE_TIME, updated_at: BASE_TIME, revision: 1 });
  });
  h.setFetch(network.impl);
  const result = await call(h.router, { type: MSG.apiReceiptComments, ...h.identity, targetKind: "round",
    targetId: IDS.round, body: "Private" });
  assert.equal(network.calls.length, 1);
  assert.equal(result.ok, false);
  if (!result.ok) assert.equal(result.error.code, "connection_changed");
  assert.doesNotMatch(JSON.stringify(result), /Private/);
});

test("losing task write access preserves a retry and prevents direct and automatic task uploads", async () => {
  const h = await connectedHarness();
  const config = await loadConfig(h.storage);
  config.profile!.scopes = ["capture:write", "task:write", "task:read"];
  await saveConfig(config, h.storage);
  const input = { type: MSG.apiSubmitCapture, draftId: h.draftId, taskId: IDS.task };
  await call(h.router, input);
  const queued = await loadQueueStore(h.storage);
  assert.equal(queued.items[0]?.task_id, IDS.task);
  config.projects[0]!.role = "tester";
  await saveConfig(config, h.storage);
  const network = mockFetch(uploaded);
  h.setFetch(network.impl);
  const denied = await call(h.router, input);
  assert.equal(denied.ok, false);
  if (!denied.ok) assert.equal(denied.error.status, 403);
  const batch = expectOk(await call<{ sent: string[]; processed: number }>(h.router, {
    type: MSG.apiProcessQueue, retryAll: true,
  }));
  assert.equal(batch.processed, 0);
  assert.deepEqual(batch.sent, []);
  assert.equal(network.calls.length, 0);
  assert.deepEqual(await loadQueueStore(h.storage), queued);
  assert.equal((await loadDraftStore(h.storage)).drafts.length, 1);
});

test("manual task fields reject unsupported, ambiguous and malformed input before using the receipt", async () => {
  const h = await intakeHarness();
  const network = mockFetch(() => jsonResponse(intakeResponse()));
  h.setFetch(network.impl);
  const form = { ...h.identity, type: MSG.apiCreateTaskFromCapture, title: "Fix overlap" };
  for (const bad of [
    { title: "📐".repeat(201) }, { title: "half \ud800" }, { description: false },
    { description: "a".repeat(16001) }, { acceptanceCriteria: ["no"] }, { acceptanceCriteria: "📐".repeat(16001) },
    { priority: "1" }, { priority: null }, { priority: 1.5 }, { priority: -1000001 }, { priority: 1000001 },
    { roleKey: "unknown-role" }, { roleKey: "1qa" }, { roleKey: "a".repeat(65) }, { roleKey: VALID_PAT },
    { queue: true }, { kind: "implementation" }, { acceptanceCriteria: "manual", approvedDraft: {
      turn_id: IDS.draft, documentation: "Checked", acceptance_criteria: "Other" } },
  ]) {
    const denied = await call(h.router, { ...form, ...bad });
    assert.equal(denied.ok, false, Object.keys(bad).join(","));
    if (!denied.ok) assert.equal(denied.error.status, 422);
    assert.doesNotMatch(JSON.stringify(denied), /atr_pat_|Other/);
  }
  assert.equal(network.calls.length, 0);
  assert.deepEqual(await loadReceiptStore(h.storage), h.store);
});

for (const priority of [0, -1_000_000, 1_000_000]) {
  test(`manual task fields: Unicode limits, redaction and exact priority ${priority}`, async () => {
    const h = await intakeHarness();
    const data = intakeResponse();
    const body = { title: "Fix overlap", priority, role_key: "qa", description: "📐".repeat(16000),
      acceptance_criteria: "Check [REDACTED] text" };
    const network = mockFetch(() => jsonResponse({ ...data, task: { ...data.task, ...body } }));
    h.setFetch(network.impl);
    const sent = expectOk(await call(h.router, { ...h.identity, type: MSG.apiCreateTaskFromCapture,
      priority, roleKey: "  qa ", title: body.title, description: body.description,
      acceptanceCriteria: `Check ${VALID_PAT} text` }));
    assert.equal(network.calls.length, 1);
    const { description, ...fields } = JSON.parse(String(network.calls[0]!.init.body));
    assert.ok(description === body.description, "full 16,000 Unicode characters");
    assert.deepEqual({ ...fields, description: undefined }, { ...body, description: undefined });
    assert.doesNotMatch(JSON.stringify(sent), /📐|Check |atr_pat_/);
    assert.equal((await loadReceiptStore(h.storage)).receipts[0]!.task_round_id, IDS.taskRound);
  });
}

for (const action of ["create", "attach", "approved"] as const) {
  test(`receipt ${action} retries after quota failure with the identical key and stores the separate task round`, async () => {
    const h = await intakeHarness();
    const data = intakeResponse();
    const message = action === "attach"
      ? { ...h.identity, type: MSG.apiAttachCapture, taskId: IDS.task, taskTitle: "Fix overlap" }
      : { ...h.identity, type: MSG.apiCreateTaskFromCapture, title: "Fix overlap",
        ...(action === "approved" && { approvedDraft: { turn_id: IDS.draft, documentation: "Checked", acceptance_criteria: "Test" } }) };
    const network = mockFetch(() => jsonResponse(action === "attach" ? data.round : {
      ...data, task: { ...data.task, description: "PRIVATE", extra: VALID_PAT },
    }));
    h.setFetch(network.impl);
    const { set } = h.storage;
    h.storage.set = async values => {
      if (RECEIPTS_STORAGE_KEY in values) throw new Error("quota");
      await set(values);
    };
    const failed = await call(h.router, message);
    assert.equal(failed.ok, false);
    if (!failed.ok) assert.equal(failed.error.code, "receipt_save_failed");
    assert.deepEqual(await loadReceiptStore(h.storage), h.store);
    h.storage.set = set;
    const saved = expectOk(await call(h.router, message));
    assert.doesNotMatch(JSON.stringify(saved), /PRIVATE|atr_pat_|documentation/);
    assert.equal(network.calls.length, 2);
    for (const { init } of network.calls) {
      assert.equal(new Headers(init.headers).get("Idempotency-Key"), `extension-task:${IDS.capture}`);
      assert.equal(init.body, network.calls[0]?.init.body);
    }
    assert.deepEqual((await loadReceiptStore(h.storage)).receipts, [
      { ...h.receipt, task_id: IDS.task, task_title: "Fix overlap", task_round_id: IDS.taskRound },
    ]);
    assert.equal((await call(h.router, message)).ok, false);
    assert.equal(network.calls.length, 2);
  });
}

for (const kind of ["duplicate", "older", "newer", "replaced", "linked", "revoked"] as const) {
  test(`receipt writes and comment results stay bound to the latest unique upload: ${kind}`, async () => {
    for (const comments of [true, false]) {
      const h = await intakeHarness();
      const message = comments
        ? { ...h.identity, type: MSG.apiReceiptComments, targetKind: "round", targetId: IDS.round }
        : { ...h.identity, type: MSG.apiAttachCapture, taskId: IDS.task, taskTitle: "Fix overlap" };
      const other = { ...h.receipt, capture_id: IDS.draft2 };
      const replace = (receipts: typeof h.store.receipts) => h.storage.set({ [RECEIPTS_STORAGE_KEY]: { ...h.store, receipts } });
      if (kind === "older") await replace([other, h.receipt]);
      if (kind === "duplicate") await replace([h.receipt, { ...other, capture_id: IDS.capture.toUpperCase() }]);
      const network = mockFetch(async () => {
        if (kind === "replaced") await replace([{ ...h.receipt, draft_id: IDS.draft2 }]);
        if (kind === "newer") await replace([other, h.receipt]);
        if (kind === "linked") await replace([{ ...h.receipt, task_id: IDS.draft, task_round_id: IDS.draft2 }]);
        if (kind === "revoked") h.revokeGrant();
        return jsonResponse(comments ? { items: [], has_more: false } : intakeResponse().round);
      });
      h.setFetch(network.impl);
      const result = await call(h.router, message);
      assert.equal(result.ok, false);
      assert.equal(network.calls.length, kind === "duplicate" || kind === "older" ? 0 : 1);
      const saved = (await loadReceiptStore(h.storage)).receipts;
      assert.ok(!saved.some(receipt => receipt.task_id === IDS.task));
      if (kind === "linked") assert.equal(saved[0]!.task_round_id, IDS.draft2);
    }
  });
}

test("receipt comments stay in memory and use the exact submitted task round", async () => {
  const h = await intakeHarness();
  await h.storage.set({ [RECEIPTS_STORAGE_KEY]: { ...h.store, receipts: [
    { ...h.receipt, task_id: IDS.task, task_round_id: IDS.taskRound },
  ] } });
  const before = await h.storage.get(null);
  const data = { id: IDS.draft, project_id: IDS.project, target_kind: "round", target_id: IDS.taskRound,
    author_account_id: IDS.user, author_display_name: "Operator", body: "Review this round", deleted: false,
    created_at: BASE_TIME, updated_at: BASE_TIME, revision: 1 };
  const network = mockFetch((_, init) => jsonResponse(init.method === "GET" ? { items: [data], has_more: false } : data));
  h.setFetch(network.impl);
  const message = { type: MSG.apiReceiptComments, ...h.identity, targetKind: "round", targetId: IDS.taskRound };
  assert.equal((await call(h.router, { ...message, targetId: IDS.round })).ok, false);
  assert.equal(network.calls.length, 0);
  const post = expectOk(await call<{ comment: object }>(h.router, { ...message, body: data.body }));
  assert.deepEqual(post.comment, data);
  const result = expectOk(await call<{ page: object }>(h.router, message));
  assert.deepEqual(result.page, { items: [data] });
  assert.deepEqual(network.calls.map(entry => entry.url), ["", "?limit=50"].map(suffix =>
    `https://atrium.test/team/api/v1/rounds/${IDS.taskRound}/comments${suffix}`));
  assert.deepEqual(await h.storage.get(null), before);
});

test("receipts, conversation and task mutations stay in the originating account and project", async () => {
  const h = await connectedHarness();
  const network = mockFetch(uploaded);
  h.setFetch(network.impl);
  expectOk(await call(h.router, { type: MSG.apiSubmitCapture, draftId: h.draftId }));
  const config = await loadConfig(h.storage);
  const list = async () => expectOk(await call<{ store: {receipts: unknown[]} }>(h.router, {
    type: MSG.receiptList,
  })).store.receipts;
  assert.equal((await list()).length, 1);
  await setSelectedProject(otherProject, h.storage);
  assert.equal((await list()).length, 0);
  await saveConfig({ ...config, token: OTHER_PAT, profile: { ...verified, account_id: IDS.draft2 } }, h.storage);
  assert.equal((await list()).length, 0);
  for (const type of [MSG.apiConversation, MSG.apiCreateTaskFromCapture, MSG.apiAttachCapture, MSG.apiReceiptComments]) {
    const response = await call(h.router, {
      type, accountId: IDS.draft2, projectId: IDS.project, captureId: IDS.capture, taskId: IDS.task, title: "Test",
    });
    assert.equal(response.ok, false);
    if (!response.ok) assert.equal(response.error.code, "not_found");
  }
  assert.equal(network.calls.length, 1);
  await saveConfig(config, h.storage);
  assert.equal((await list()).length, 1);
});

test("a connection check finishing after a new pairing cannot confirm or erase the new token", async () => {
  const h = await connectedHarness();
  const begun = gate();
  const finish = gate();
  const seen: string[] = [];
  h.setFetch(mockFetch(async url => {
    seen.push(url);
    if (url.endsWith("/auth/me")) {
      begun.resolve();
      await finish.promise;
      return jsonResponse(validAuthMe());
    }
    return jsonResponse({ items: [] });
  }).impl);
  const checking = call(h.router, { type: MSG.apiTestConnection });
  await begun.promise;
  await saveConfig({ server_url: "https://other.test", token: OTHER_PAT, connected: false }, h.storage);
  finish.resolve();
  assert.equal((await checking).ok, false);
  const saved = await loadConfig(h.storage);
  assert.equal(saved.token, OTHER_PAT);
  assert.equal(saved.connected, false);
  assert.equal(saved.profile, null);
  assert.equal(seen.length, 2, "no further requests after another panel changes the connection");
  const stale = await call(h.router, {
    type: MSG.apiTestConnection, expected: { ...connectionReference(saved), server: "https://old.test" },
  });
  assert.equal(stale.ok, false);
  if (!stale.ok) assert.equal(stale.error.code, "connection_changed");
  assert.equal(seen.length, 2, "a late verification click cannot test a replacement pairing");
});

test("draft list, active selection, destination updates, clear all and offline export/import", async () => {
  const harness = createHarness();
  await saveConfig(
    {
      server_url: "https://atrium.test",
      token: VALID_PAT,
      connected: true,
      connected_at: BASE_TIME,
      project_id: IDS.project,
      projects: [{ id: IDS.project, name: "Atrium", role: "member" }],
    },
    harness.storage,
  );
  const first = (await captureOnce(harness)).draft;
  harness.setNow(new Date(BASE_DATE.getTime() + 1_000));
  const second = (await captureOnce(harness)).draft;
  assert.notEqual(first.draft_id, second.draft_id);

  const selected = expectOk(
    await call<{ store: { active_draft_id: string } }>(harness.router, {
      type: MSG.draftSetActive,
      draftId: first.draft_id,
    }),
  );
  assert.equal(selected.store.active_draft_id, first.draft_id);

  const badProject = await call(harness.router, {
    type: MSG.draftSetDestination,
    draftId: first.draft_id,
    projectId: IDS.task,
  });
  assert.equal(badProject.ok, false);
  if (!badProject.ok) assert.equal(badProject.error.code, "validation_failed");
  const badTask = await call(harness.router, {
    type: MSG.draftSetDestination,
    draftId: first.draft_id,
    taskId: "nope",
  });
  assert.equal(badTask.ok, false);
  if (!badTask.ok) assert.equal(badTask.error.code, "validation_failed");
  const destined = expectOk(
    await call<{ draft: CaptureDraft }>(harness.router, {
      type: MSG.draftSetDestination,
      draftId: first.draft_id,
      projectId: IDS.project,
      taskId: IDS.task,
    }),
  );
  assert.equal(destined.draft.task_id, IDS.task);
  assert.equal(destined.draft.project_id, IDS.project);

  const annotation = createAnnotationForDraft(
    first,
    { type: "pin", point: { x: 0.5, y: 0.5 } },
    { color: "#f43f5e" },
  );
  expectOk(
    await call(harness.router, {
      type: MSG.draftSetAnnotations,
      draftId: first.draft_id,
      annotations: [annotation],
    }),
  );
  expectOk(
    await call(harness.router, {
      type: MSG.draftUpdateNote,
      draftId: first.draft_id,
      annotationId: annotation.id,
      note: `contains ${VALID_PAT} and Bearer abcdef123456`,
    }),
  );
  expectOk(
    await call(harness.router, {
      type: MSG.draftSetSummary,
      draftId: first.draft_id,
      summary: "Summary with password=hunter2",
    }),
  );

  const exported = expectOk(
    await call<{ filename: string; json: string; count: number }>(harness.router, {
      type: MSG.draftExportBundle,
    }),
  );
  assert.equal(exported.count, 2);
  assert.match(exported.filename, /^atrium-capture-offline-\d{8}T\d{6}Z\.json$/);
  assert.equal(exported.json.includes(VALID_PAT), false);
  assert.equal(exported.json.includes("hunter2"), false);
  assert.equal(exported.json.includes("abcdef123456"), false);
  assert.equal(exported.json.includes('"token"'), false);
  assert.equal(exported.json.includes('"token":'), false);
  assert.equal(exported.json.includes('"server_url"'), false);
  assert.equal(exported.json.includes('"password":'), false);
  assert.equal(exported.json.includes("password=[REDACTED]"), true);
  const bundle = parseOfflineBundle(exported.json);
  assert.equal(bundle.kind, "atrium.capture.offline_bundle");
  assert.equal(bundle.drafts.length, 2);
  assert.deepEqual(Object.keys(bundle.files).sort(), ["AI-PROMPT.md", "annotations.json", "review.md"]);
  assert.ok(bundle.files["review.md"].includes("# Atrium Capture review"));
  assert.ok(bundle.files["AI-PROMPT.md"].includes("<<<ATRIUM_VISUAL_EVIDENCE"));
  assert.equal(bundle.files["review.md"].includes(VALID_PAT), false);
  const annotationsFile = JSON.parse(bundle.files["annotations.json"]);
  assert.equal(annotationsFile.schema_version, 1);
  assert.equal(annotationsFile.captures.length, 2);
  assert.equal(bundle.drafts.some((draft) => draft.draft_id === first.draft_id), true);

  const fresh = createHarness();
  const imported = expectOk(
    await call<{ store: { drafts: CaptureDraft[] }; imported_count: number }>(fresh.router, {
      type: MSG.draftImportBundle,
      json: exported.json,
    }),
  );
  assert.equal(imported.imported_count, 2);
  assert.equal(imported.store.drafts.length, 2);
  const importedFirst = imported.store.drafts.find((draft) => draft.draft_id === first.draft_id)!;
  assert.equal(importedFirst.annotations[0]!.note?.includes("[REDACTED]"), true);
  assert.equal(importedFirst.annotations[0]!.note?.includes(VALID_PAT), false);
  assert.equal(importedFirst.upload_state, "local");
  assert.equal((await loadConfig(fresh.storage)).token, "");
  const badImport = await call(fresh.router, { type: MSG.draftImportBundle, json: '{"token":"x"}' });
  assert.equal(badImport.ok, false);
  if (!badImport.ok) assert.equal(badImport.error.code, "invalid_bundle");

  const cleared = expectOk(
    await call<{ store: { drafts: CaptureDraft[]; active_draft_id: string | null } }>(harness.router, {
      type: MSG.draftClearAll,
    }),
  );
  assert.equal(cleared.store.drafts.length, 0);
  assert.equal(cleared.store.active_draft_id, null);
});

test("task intake messages call P5-02/P5-07 endpoints and map 404 task lists to typed tasks_unavailable", async () => {
  const harness = createHarness();
  await saveConfig(
    {
      server_url: "https://atrium.test",
      token: VALID_PAT,
      connected: true,
      connected_at: BASE_TIME,
      project_id: IDS.project,
      profile: {
        account_id: IDS.user,
        display_name: "Erik",
        email: "erik@atrium.test",
        scopes: ["capture:write", "task:read", "task:write"],
        read_only: false,
      },
      projects: [{ id: IDS.project, name: "Atrium", role: "member" }],
    },
    harness.storage,
  );
  const { draft } = await captureOnce(harness);
  const { impl, calls } = mockFetch((url) => {
    if (url.endsWith(`/api/v1/projects/${IDS.project}/captures`)) {
      return jsonResponse(
        { capture: { id: IDS.capture }, round: { id: IDS.round }, uploaded_parts: [] },
        201,
      );
    }
    if (url.endsWith(`/api/v1/captures/${IDS.capture}/task`)) {
      return jsonResponse(intakeResponse());
    }
    if (url.endsWith(`/api/v1/captures/${IDS.capture}/attach`)) {
      return jsonResponse({ round: { id: IDS.round } });
    }
    return jsonResponse({ error: { code: "not_found", message: "missing" } }, 404);
  });
  harness.setFetch(impl);

  const unavailable = await call(harness.router, { type: MSG.apiListTasks });
  assert.equal(unavailable.ok, false);
  if (!unavailable.ok) {
    assert.equal(unavailable.error.code, "tasks_unavailable");
    assert.equal(unavailable.error.status, 404);
  }

  const uploaded = expectOk(
    await call<{ result: { capture_id: string } }>(harness.router, {
      type: MSG.apiSubmitCapture,
      draftId: draft.draft_id,
      taskId: null,
    }),
  );
  assert.equal(uploaded.result.capture_id, IDS.capture);
  const created = expectOk(
    await call<{ result: { task_id: string; task_title: string } }>(harness.router, {
      type: MSG.apiCreateTaskFromCapture,
      captureId: IDS.capture,
      title: "Fix overlap",
      description: `See ${VALID_PAT}`,
    }),
  );
  assert.equal(created.result.task_id, IDS.task);
  const createCall = calls.find((entry) => entry.url.endsWith(`/captures/${IDS.capture}/task`))!;
  assert.equal((createCall.init.headers as Record<string, string>).Authorization, `Bearer ${VALID_PAT}`);
  assert.equal((createCall.init.body as string).includes(VALID_PAT), false);
  assert.match(createCall.init.body as string, /\[REDACTED\]/);
  const receipts = await loadReceiptStore(harness.storage);
  assert.equal(receipts.receipts[0]!.task_id, IDS.task);
  assert.equal(receipts.receipts[0]!.task_title, "Fix overlap");
  assert.equal(receipts.receipts[0]!.round_id, IDS.round);
  assert.equal(receipts.receipts[0]!.task_round_id, IDS.taskRound);

  const attached = await call(harness.router, {
    type: MSG.apiAttachCapture,
    captureId: IDS.capture,
    taskId: IDS.task,
    taskTitle: "Fix overlap",
  });
  assert.equal(attached.ok, false, "linked receipts cannot consume a second action");
  if (!attached.ok) assert.equal(attached.error.code, "idempotency_conflict");
  assert.equal(calls.filter(call => call.url.endsWith("/attach")).length, 0);

  harness.setFetch(
    mockFetch(() =>
      jsonResponse({ items: [{ id: IDS.task, project_id: IDS.project, kind: "visual_task", title: "Fix overlap", status: "backlog" }] }),
    ).impl,
  );
  const listed = expectOk(
    await call<{ tasks: Array<{ id: string; title: string }> }>(harness.router, {
      type: MSG.apiListTasks,
    }),
  );
  assert.deepEqual(listed.tasks, [{ id: IDS.task, kind: "visual_task", title: "Fix overlap", status: "backlog" }]);

  const badCapture = await call(harness.router, {
    type: MSG.apiCreateTaskFromCapture,
    captureId: "nope",
    title: "x",
  });
  assert.equal(badCapture.ok, false);
  if (!badCapture.ok) assert.equal(badCapture.error.code, "validation_failed");
  const emptyTitle = await call(harness.router, {
    type: MSG.apiCreateTaskFromCapture,
    captureId: IDS.capture,
    title: "   ",
  });
  assert.equal(emptyTitle.ok, false);
  if (!emptyTitle.ok) assert.equal(emptyTitle.error.code, "validation_failed");
});


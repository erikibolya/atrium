import { describe, expect, it } from "vitest";
import {
  CaptureApiError,
  CaptureQueue,
  captureErrorKey,
  captureErrorLabel,
  captureWaitingReason,
  createCaptureI18n,
  createVideoDraft,
  nextBackoffMs,
  parseCaptureErrorEnvelope,
  toCaptureApiError,
  translateCapture,
} from "../src/modules/capture/index";
import {
  DRAFT_ID,
  DRAFT_ID_2,
  FIXED_NOW,
  PNG_BASE64,
  PROJECT_ID,
  TASK_ID,
  TINY_WEBM_BYTES,
  apiError,
  createFakeApi,
  createFakeStorage,
  defaultReceipt,
  errorPayload,
  makeDraft,
  makeRuntime,
} from "./p5_05_fakes";

describe("P5-05 offline queue, redaction and typed errors", () => {
  it("computes deterministic capped exponential backoff with Retry-After support", () => {
    expect(nextBackoffMs(1)).toBe(1000);
    expect(nextBackoffMs(2)).toBe(2000);
    expect(nextBackoffMs(3)).toBe(4000);
    expect(nextBackoffMs(10)).toBe(60000);
    expect(nextBackoffMs(0)).toBe(1000);
    expect(nextBackoffMs(2, { baseMs: 500, maxMs: 3000 })).toBe(1000);
    expect(nextBackoffMs(2, { retryAfterMs: 5000 })).toBe(5000);
    expect(nextBackoffMs(4, { retryAfterMs: 3000 })).toBe(8000);
    expect(nextBackoffMs(2, { retryAfterMs: 999999 })).toBe(60000);
  });

  it("loads persisted drafts across restart and resumes interrupted uploads with the same idempotency key", async () => {
    const nowMs = { value: FIXED_NOW.getTime() };
    const now = () => new Date(nowMs.value);
    const runtime = makeRuntime();
    const interrupted = makeDraft({
      draft_id: DRAFT_ID,
      upload_state: "uploading",
      retry_count: 1,
    });
    const storage = createFakeStorage([interrupted]);
    const api = createFakeApi();
    const queue = new CaptureQueue({
      storage,
      api,
      now,
      getContext: () => runtime,
      autoSchedule: false,
    });
    const snapshots: string[] = [];
    queue.subscribe((snapshot) => snapshots.push(snapshot.drafts[0]?.upload_state ?? "none"));
    await queue.init();
    expect(queue.getSnapshot().loaded).toBe(true);
    expect(queue.getSnapshot().drafts[0]!.upload_state).toBe("queued");
    expect(storage.snapshot()[0]!.upload_state).toBe("queued");
    expect(snapshots).toContain("queued");

    // Restart: a fresh queue over the same storage resumes the queued draft.
    const restartedApi = createFakeApi();
    const restarted = new CaptureQueue({
      storage,
      api: restartedApi,
      now,
      getContext: () => runtime,
      autoSchedule: false,
    });
    await restarted.init();
    await restarted.flush();
    expect(restartedApi.calls.upload).toHaveLength(1);
    expect(restartedApi.calls.upload[0]!.idempotency_key).toBe(interrupted.idempotency_key);
    expect(restartedApi.calls.upload[0]!.metadata.source).toBe("desktop");
    expect(restartedApi.calls.upload[0]!.media.base64).toBe(PNG_BASE64);
    expect(restartedApi.calls.upload[0]!.media.mime).toBe("image/png");
    const persisted = storage.snapshot()[0]!;
    expect(persisted.upload_state).toBe("uploaded");
    expect(persisted.receipt).toEqual(defaultReceipt());
    expect(persisted.last_error).toBeNull();
    expect(persisted.retry_count).toBe(0);
    expect(restarted.getSnapshot().drafts[0]!.upload_state).toBe("uploaded");
    // api was not called by the first queue instance.
    expect(api.calls.upload).toHaveLength(0);
    queue.dispose();
    restarted.dispose();
  });

  it("never uploads while offline or signed out and flushes when connectivity returns", async () => {
    const nowMs = { value: FIXED_NOW.getTime() };
    let runtime = makeRuntime({ connection: "offline", authStatus: "authenticated" });
    const storage = createFakeStorage();
    const api = createFakeApi();
    const queue = new CaptureQueue({
      storage,
      api,
      now: () => new Date(nowMs.value),
      getContext: () => runtime,
      autoSchedule: false,
    });
    await queue.init();
    expect(captureWaitingReason(runtime)).toBe("offline");
    const draft = makeDraft({ project_id: PROJECT_ID });
    await queue.enqueue(draft);
    expect(storage.snapshot()[0]!.upload_state).toBe("queued");
    await queue.flush();
    expect(api.calls.upload).toHaveLength(0);
    expect(storage.snapshot()[0]!.upload_state).toBe("queued");
    expect(storage.snapshot()[0]!.last_error).toBeNull();

    runtime = makeRuntime({ connection: "online", authStatus: "signed_out" });
    expect(captureWaitingReason(runtime)).toBe("auth");
    await queue.onContextChanged();
    await queue.flush();
    expect(api.calls.upload).toHaveLength(0);

    runtime = makeRuntime({ connection: "online", authStatus: "authenticated" });
    await queue.flush();
    expect(api.calls.upload).toHaveLength(1);
    expect(api.calls.upload[0]!.idempotency_key).toBe(draft.idempotency_key);
    expect(api.calls.upload[0]!.project_id).toBe(PROJECT_ID);
    expect(storage.snapshot()[0]!.upload_state).toBe("uploaded");
    queue.dispose();
  });

  it("backs off retryable failures, honors 429 Retry-After and reuses the draft idempotency key", async () => {
    const nowMs = { value: FIXED_NOW.getTime() };
    const runtime = makeRuntime();
    let attempt = 0;
    const api = createFakeApi({
      async upload() {
        attempt += 1;
        if (attempt === 1) throw apiError(0, "network_error", { status: null, retryable: true });
        if (attempt === 2) {
          throw apiError(429, "rate_limited", {
            retryable: true,
            retry_after_ms: 5000,
            details: { retry_after_ms: 5000 },
          });
        }
        return { receipt: defaultReceipt() };
      },
    });
    const storage = createFakeStorage();
    const queue = new CaptureQueue({
      storage,
      api,
      now: () => new Date(nowMs.value),
      getContext: () => runtime,
      autoSchedule: false,
    });
    await queue.init();
    const draft = makeDraft({ task_id: TASK_ID });
    await queue.enqueue(draft);
    await queue.flush();
    let stored = storage.snapshot()[0]!;
    expect(stored.upload_state).toBe("queued");
    expect(stored.retry_count).toBe(1);
    expect(stored.next_attempt_at).toBe(new Date(nowMs.value + 1000).toISOString());
    expect(stored.last_error).toMatchObject({
      code: "network_error",
      status: null,
      retryable: true,
    });
    // Not due yet: flush does not attempt again.
    await queue.flush();
    expect(api.calls.upload).toHaveLength(1);

    nowMs.value += 1000;
    await queue.flush();
    stored = storage.snapshot()[0]!;
    expect(stored.upload_state).toBe("queued");
    expect(stored.retry_count).toBe(2);
    expect(stored.next_attempt_at).toBe(new Date(nowMs.value + 5000).toISOString());
    expect(stored.last_error).toMatchObject({
      code: "rate_limited",
      status: 429,
      retryable: true,
    });

    nowMs.value += 4999;
    await queue.flush();
    expect(api.calls.upload).toHaveLength(2);
    nowMs.value += 1;
    await queue.flush();
    expect(api.calls.upload).toHaveLength(3);
    expect(api.calls.upload.map((call) => call.idempotency_key)).toEqual([
      draft.idempotency_key,
      draft.idempotency_key,
      draft.idempotency_key,
    ]);
    expect(api.calls.upload.map((call) => call.metadata.task_id)).toEqual([
      TASK_ID,
      TASK_ID,
      TASK_ID,
    ]);
    stored = storage.snapshot()[0]!;
    expect(stored.upload_state).toBe("uploaded");
    expect(stored.receipt?.capture_id).toBe(defaultReceipt().capture_id);
    expect(stored.retry_count).toBe(0);
    expect(stored.next_attempt_at).toBeNull();
    queue.dispose();
  });

  it.each([
    [401, "auth_required", "capture.error.auth"],
    [403, "insufficient_scope", "capture.error.forbiddenScope"],
    [403, "forbidden", "capture.error.forbidden"],
    [404, "not_found", "capture.error.notFound"],
    [409, "conflict", "capture.error.conflict"],
    [413, "payload_too_large", "capture.error.tooLarge"],
  ] as const)(
    "fails fast with a typed %i error (%s) and allows manual retry",
    async (status, code, expectedKey) => {
      const nowMs = { value: FIXED_NOW.getTime() };
      const runtime = makeRuntime();
      let calls = 0;
      const api = createFakeApi({
        async upload() {
          calls += 1;
          if (calls === 1) throw apiError(status, code, { retryable: false });
          return { receipt: defaultReceipt() };
        },
      });
      const storage = createFakeStorage();
      const queue = new CaptureQueue({
        storage,
        api,
        now: () => new Date(nowMs.value),
        getContext: () => runtime,
        autoSchedule: false,
      });
      await queue.init();
      const draft = makeDraft();
      await queue.enqueue(draft);
      await queue.flush();
      let stored = storage.snapshot()[0]!;
      expect(stored.upload_state).toBe("failed");
      expect(stored.retry_count).toBe(0);
      expect(stored.next_attempt_at).toBeNull();
      expect(stored.last_error).toMatchObject({ code, status, retryable: false });
      const errorKey = captureErrorKey(new CaptureApiError(stored.last_error!));
      expect(errorKey).toBe(expectedKey);
      expect(translateCapture("en", errorKey)).not.toBe(errorKey);
      // Manual retry resets the draft and uploads with the same idempotency key.
      await queue.retry(draft.draft_id);
      await queue.flush();
      stored = storage.snapshot()[0]!;
      expect(stored.upload_state).toBe("uploaded");
      expect(api.calls.upload).toHaveLength(2);
      expect(api.calls.upload[1]!.idempotency_key).toBe(draft.idempotency_key);
      queue.dispose();
    },
  );

  it("handles 429 rate-limit labels with retry-after seconds", () => {
    const error = new CaptureApiError(errorPayload(429, "rate_limited", { retry_after_ms: 4000 }));
    const key = captureErrorKey(error);
    expect(key).toBe("capture.error.rateLimited");
    const i18n = createCaptureI18n("en");
    expect(captureErrorLabel(i18n.t, error)).toBe("Too many uploads. Try again in 4s.");
    const parsed = parseCaptureErrorEnvelope(
      JSON.stringify({
        error: {
          code: "rate_limited",
          message: "Slow down",
          retryable: true,
          request_id: "req-9",
        },
      }),
      429,
      null,
      3000,
    );
    expect(parsed.code).toBe("rate_limited");
    expect(parsed.status).toBe(429);
    expect(parsed.retryAfterMs).toBe(3000);
    expect(parsed.requestId).toBe("req-9");
    expect(toCaptureApiError({ code: "network_error", message: "Offline", retryable: true }).retryable).toBe(
      true,
    );
    expect(captureErrorKey(toCaptureApiError({ code: "consent_required", message: "x" }))).toBe(
      "capture.error.videoConsent",
    );
    expect(translateCapture("cs", "capture.error.tooLarge")).toContain("limit");
  });

  it("attaches optional trace with redaction and rejects missing project without calling the API", async () => {
    const runtime = makeRuntime();
    const storage = createFakeStorage();
    const api = createFakeApi();
    const queue = new CaptureQueue({
      storage,
      api,
      now: () => FIXED_NOW,
      getContext: () => runtime,
      autoSchedule: false,
    });
    await queue.init();
    const traceDraft = makeDraft({
      trace_json: JSON.stringify({
        version: 1,
        console: [],
        network: [{ url: "https://example.test/?token=tracesecret" }],
        actions: [],
      }),
    });
    await queue.enqueue(traceDraft);
    await queue.flush();
    const request = api.calls.upload[0]!;
    expect(request.trace?.mime).toBe("application/json");
    expect(request.trace?.filename).toBe("trace.json");
    const traceText = Buffer.from(request.trace!.base64, "base64").toString("utf8");
    expect(traceText).not.toContain("tracesecret");
    expect(traceText).toContain("[REDACTED]");
    expect(JSON.stringify(request.metadata)).not.toContain("tracesecret");

    const noProject = new CaptureQueue({
      storage: createFakeStorage(),
      api: createFakeApi(),
      now: () => FIXED_NOW,
      getContext: () => runtime,
      autoSchedule: false,
    });
    await noProject.init();
    const draft = makeDraft({ project_id: null, task_id: null, draft_id: DRAFT_ID_2 });
    await noProject.enqueue(draft);
    await noProject.flush();
    const failed = noProject.getSnapshot().drafts[0]!;
    expect(failed.upload_state).toBe("failed");
    expect(failed.last_error?.code).toBe("project_required");
    expect(captureErrorKey(new CaptureApiError(failed.last_error!))).toBe(
      "capture.error.projectRequired",
    );
    queue.dispose();
    noProject.dispose();
  });

  it("supports cancel/edit/fork/delete and ignores corrupt stored drafts", async () => {
    const runtime = makeRuntime();
    const uploaded = makeDraft({
      draft_id: DRAFT_ID,
      upload_state: "uploaded",
      receipt: defaultReceipt(),
    });
    const storage = createFakeStorage([uploaded]);
    const api = createFakeApi();
    const queue = new CaptureQueue({
      storage,
      api,
      now: () => FIXED_NOW,
      getContext: () => runtime,
      autoSchedule: false,
    });
    await queue.init();
    // Corrupt record in storage is skipped on init.
    const corruptId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9d03";
    await storage.save({ ...makeDraft({ draft_id: corruptId }), source: "extension" } as never, null);
    const reloaded = new CaptureQueue({
      storage,
      api,
      now: () => FIXED_NOW,
      getContext: () => runtime,
      autoSchedule: false,
    });
    await reloaded.init();
    expect(reloaded.getSnapshot().drafts.map((d) => d.draft_id)).toEqual([DRAFT_ID]);

    // Editing an uploaded draft forks a new local draft and keeps the original.
    const forked = await reloaded.editDraft(DRAFT_ID, { summary: "Follow-up" });
    expect(forked.forked).toBe(true);
    expect(forked.draft.draft_id).not.toBe(DRAFT_ID);
    expect(forked.draft.upload_state).toBe("local");
    expect(forked.draft.receipt).toBeNull();
    expect(reloaded.getSnapshot().drafts).toHaveLength(2);
    const original = reloaded.getSnapshot().drafts.find((d) => d.draft_id === DRAFT_ID)!;
    expect(original.upload_state).toBe("uploaded");
    expect(original.summary).toBe("");

    // Cancel keeps the draft local; retry queues it again; delete removes persisted data.
    const local = makeDraft({ draft_id: DRAFT_ID_2 });
    await reloaded.saveLocal(local);
    await reloaded.enqueue(local);
    await reloaded.cancel(DRAFT_ID_2);
    expect(reloaded.getSnapshot().drafts.find((d) => d.draft_id === DRAFT_ID_2)?.upload_state).toBe(
      "local",
    );
    await reloaded.deleteDraft(DRAFT_ID_2);
    expect(reloaded.getSnapshot().drafts.some((d) => d.draft_id === DRAFT_ID_2)).toBe(false);
    expect(storage.snapshot().some((d) => d.draft_id === DRAFT_ID_2)).toBe(false);
    expect(storage.snapshot().find(d => d.draft_id === corruptId)?.source).toBe("extension");

    // Video drafts upload with duration/fps/frame metadata.
    const video = createVideoDraft(
      {
        mime: "video/webm",
        width: 1280,
        height: 720,
        duration_ms: 1500,
        fps: 30,
        frame_count: 45,
        size_bytes: TINY_WEBM_BYTES.length,
        media_data_url: `data:video/webm;base64,${Buffer.from(TINY_WEBM_BYTES).toString("base64")}`,
      },
      { mode: "screen", source_id: "screen-1", source_name: "Display 1" },
      { now: FIXED_NOW, draftId: DRAFT_ID_2, projectId: PROJECT_ID },
    );
    await reloaded.enqueue(video);
    await reloaded.flush();
    const videoRequest = api.calls.upload.find((call) => call.metadata.kind === "video");
    expect(videoRequest).toBeDefined();
    expect(videoRequest!.media.mime).toBe("video/webm");
    expect(videoRequest!.metadata.media).toMatchObject({
      duration_ms: 1500,
      fps: 30,
      frame_count: 45,
    });
    queue.dispose();
    reloaded.dispose();
  });
});

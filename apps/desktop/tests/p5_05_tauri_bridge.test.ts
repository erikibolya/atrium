import { describe, expect, it } from "vitest";
import {
  CaptureApiError,
  createTauriCaptureApi,
  createTauriCaptureModuleDefaults,
  createTauriCaptureProvider,
  createTauriDraftStorage,
  parseCaptureErrorEnvelope,
  parseTaskActionResponse,
  parseUploadResponse,
  toCaptureApiError,
  type CaptureInvoke,
  type CaptureUploadRequest,
} from "../src/modules/capture/index";
import {
  CAPTURE_ID,
  DRAFT_ID,
  PNG_BASE64,
  TINY_WEBM_DATA_URL,
  PROJECT_ID,
  ROUND_ID,
  ROUND_ID_2,
  TASK_ID,
  TINY_WEBM_BYTES,
  clone,
  makeDraft,
  makeRuntime,
} from "./p5_05_fakes";

const owner = {
  profileId: "profile-1",
  serverUrl: "https://capture.example.test",
  accountId: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9d02",
};

interface InvokeCall {
  command: string;
  args: Record<string, unknown> | undefined;
}

function createFakeInvoke(
  handler: (command: string, args?: Record<string, unknown>) => unknown,
): { invoke: CaptureInvoke; calls: InvokeCall[] } {
  const calls: InvokeCall[] = [];
  const invoke: CaptureInvoke = async (command, args) => {
    calls.push({ command, args: args ? clone(args) : undefined });
    return handler(command, args);
  };
  return { invoke, calls };
}

function uploadRequest(): CaptureUploadRequest {
  return {
    draft_id: DRAFT_ID,
    revision: "reserved",
    project_id: PROJECT_ID,
    task_id: TASK_ID,
    idempotency_key: "desktop-capture:0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30",
    metadata: {
      schema_version: 1,
      kind: "screenshot",
      source: "desktop",
      viewport: { width: 1280, height: 720, device_scale_factor: 1, scroll_x: 0, scroll_y: 0 },
      media: { width: 1280, height: 720 },
      annotations: [],
      task_id: TASK_ID,
      source_client: "desktop",
    },
    media: { mime: "image/png", base64: PNG_BASE64, filename: "capture.png" },
    trace: {
      mime: "application/json",
      base64: Buffer.from('{"version":1,"console":[],"network":[],"actions":[]}').toString("base64"),
      filename: "trace.json",
    },
  };
}

describe("P5-05 Tauri capture bridge mapping", () => {
  it("maps provider commands and typed errors", async () => {
    const { invoke, calls } = createFakeInvoke((command) => {
      if (command === "capture_capabilities") {
        return {
          screenshots: false,
          regions: false,
          windows: false,
          video: {
            available: false,
            max_duration_ms: 120000,
            max_width: 1920,
            max_height: 1080,
            max_fps: 30,
            max_bytes: 500,
          },
          backend: "unavailable",
          platform: "windows",
          unavailable_reason: "capture_backend_unavailable",
        };
      }
      if (command === "capture_list_sources") {
        return [
          {
            id: "screen-1",
            kind: "screen",
            title: "Display 1",
            bounds: { x: 0, y: 0, width: 1280, height: 720 },
            scale_factor: 1,
            primary: true,
            preview_data_url: null,
          },
        ];
      }
      if (command === "capture_snapshot") {
        return { id: "snap", mode: "region", image_data_url: "data:image/png;base64,AA==" };
      }
      if (command === "capture_thumbnail") {
        return {
          source_id: "screen-1",
          source_name: "Display 1",
          kind: "screen",
          mime: "image/png",
          width: 320,
          height: 180,
          size_bytes: 8,
          image_data_url: "data:image/png;base64,AA==",
          captured_at: "2026-12-16T10:00:00.000Z",
        };
      }
      if (command === "capture_video_start") {
        return { recording: true, recording_id: CAPTURE_ID, started_at_ms: 1, max_duration_ms: 120000 };
      }
      if (command === "capture_video_finished") return true;
      if (command === "capture_video_cancel") {
        return { recording: false, recording_id: null, started_at_ms: null, max_duration_ms: 120000 };
      }
      if (command === "capture_video_stop") {
        return { media_data_url: TINY_WEBM_DATA_URL, mime: "video/webm" };
      }
      return null;
    });
    const provider = createTauriCaptureProvider(invoke);
    const capabilities = await provider.capabilities();
    expect(capabilities.backend).toBe("unavailable");
    expect(capabilities.video.available).toBe(false);
    const sources = await provider.listSources();
    expect(sources[0]!.id).toBe("screen-1");
    await provider.captureSnapshot({
      mode: "region",
      source_id: "screen-1",
      region: { x: 0.1, y: 0.2, width: 0.3, height: 0.4 },
    });
    const thumbnail = await provider.captureThumbnail({ source_id: "screen-1" });
    expect(thumbnail.source_id).toBe("screen-1");
    expect(thumbnail.image_data_url).toMatch(/^data:image\/png;base64,/);
    const startRequest = {
      source_id: "screen-1",
      consent: true as const,
      max_duration_ms: 60000,
      width: 1280,
      height: 720,
      fps: 30,
    };
    const { recordingId, remainingMs } = await provider.startVideo(startRequest);
    expect(recordingId).toBe(CAPTURE_ID);
    expect(remainingMs).toBeNull();
    await provider.cancelVideo(recordingId);

    const find = (command: string) => calls.find((call) => call.command === command);
    expect(find("capture_capabilities")?.args).toBeUndefined();
    expect(find("capture_list_sources")?.args).toBeUndefined();
    expect(find("capture_snapshot")?.args).toEqual({
      request: {
        mode: "region",
        source_id: "screen-1",
        region: { x: 0.1, y: 0.2, width: 0.3, height: 0.4 },
      },
    });
    expect(find("capture_thumbnail")?.args).toEqual({
      request: { source_id: "screen-1" },
    });
    expect(find("capture_video_cancel")?.args).toEqual({ recordingId });
    expect(find("capture_video_start")?.args).toEqual({
      request: {
        source_id: "screen-1",
        consent: true,
        max_duration_ms: 60000,
        width: 1280,
        height: 720,
        fps: 30,
      },
    });
    // Optional fields are sent as explicit nulls for Rust Option deserialization.
    const { recordingId: second } = await provider.startVideo({ source_id: "screen-1", consent: true });
    expect(await provider.videoFinished!(second)).toBe(true);
    expect(find("capture_video_finished")?.args).toEqual({ recordingId: second });
    expect(await provider.stopVideo(second)).toMatchObject({ media_data_url: TINY_WEBM_DATA_URL });
    expect(find("capture_video_stop")?.args).toEqual({ recordingId: second });
    const starts = calls.filter((call) => call.command === "capture_video_start");
    expect(starts[1]?.args).toEqual({
      request: {
        source_id: "screen-1",
        consent: true,
        max_duration_ms: null,
        width: null,
        height: null,
        fps: null,
      },
    });

    const failing = createFakeInvoke(() => {
      throw { code: "capture_backend_unavailable", message: "Screen capture is unavailable.", status: null, retryable: false };
    });
    const failingProvider = createTauriCaptureProvider(failing.invoke);
    await expect(
      failingProvider.captureSnapshot({ mode: "screen", source_id: "screen-1" }),
    ).rejects.toMatchObject({ code: "capture_backend_unavailable", retryable: false });
    await expect(
      failingProvider.captureThumbnail({ source_id: "screen-1" }),
    ).rejects.toMatchObject({ code: "capture_backend_unavailable", retryable: false });
  });

  it("binds a queued start to the document that displayed its capture capabilities", async () => {
    const request = { source_id: "windows:picker", consent: true as const };
    const { invoke, calls } = createFakeInvoke(command => command === "capture_capabilities"
      ? { capture_page_id: DRAFT_ID, video: { available: true } }
      : { recording: true, recording_id: CAPTURE_ID, remaining_ms: 600 });
    const provider = createTauriCaptureProvider(invoke);
    expect(await provider.capabilities()).not.toHaveProperty("capture_page_id");
    await provider.startVideo(request);
    expect(calls.at(-1)?.args).toMatchObject({ capturePageId: DRAFT_ID, request });
    const replacement = createTauriCaptureProvider(invoke);
    await replacement.startVideo(request);
    expect(calls.at(-1)?.args).not.toHaveProperty("capturePageId");
  });

  it("keeps an unconfirmed native stop distinct from a recorded video", async () => {
    const { invoke } = createFakeInvoke(() => null);
    await expect(createTauriCaptureProvider(invoke).stopVideo(CAPTURE_ID)).rejects.toMatchObject({
      code: "invalid_capture",
    });
  });

  it("preserves controls for malformed optional clocks and limits page cleanup to the returned ID", async () => {
    for (const remaining_ms of [0, 123, 123.5, 60001, -1, "123", null]) {
      const { invoke, calls } = createFakeInvoke(command => command === "capture_video_start"
        ? { recording: true, recording_id: CAPTURE_ID, remaining_ms }
        : { recording: false, recording_id: null });
      const provider = createTauriCaptureProvider(invoke);
      const session = await provider.startVideo({ source_id: "screen-1", consent: true, max_duration_ms: 60000 });
      expect(session).toEqual({ recordingId: CAPTURE_ID, remainingMs: remaining_ms === 0 || remaining_ms === 123 ? remaining_ms : null });
      await provider.cancelVideo(session.recordingId, { abandon: true });
      expect(calls[1]?.args).toEqual({ recordingId: CAPTURE_ID, abandon: true });
    }
  });

  it("rejects unconfirmed native video starts and cancellations", async () => {
    for (const status of [null, { recording: true }, { recording: false, recording_id: CAPTURE_ID },
      { recording: true, recording_id: "bad" }]) {
      const { invoke, calls } = createFakeInvoke(() => status);
      const provider = createTauriCaptureProvider(invoke);
      await expect(provider.startVideo({ source_id: "screen-1", consent: true })).rejects.toMatchObject({
        code: "invalid_capture",
      });
      expect(calls.map(c => c.command)).toEqual(["capture_video_start"]);
    }
    const { invoke } = createFakeInvoke(() => ({ recording: true, recording_id: CAPTURE_ID }));
    await expect(createTauriCaptureProvider(invoke).cancelVideo(CAPTURE_ID)).rejects.toMatchObject({
      code: "invalid_capture",
    });
  });

  it("uploads multipart metadata/media/trace with idempotency key and parses receipts", async () => {
    const { invoke, calls } = createFakeInvoke((command) => {
      if (command === "capture_upload") {
        return {
          capture: {
            id: CAPTURE_ID,
            round_id: ROUND_ID,
            status: "submitted",
            annotations: [],
          },
          round: {
            id: ROUND_ID,
            capture_id: CAPTURE_ID,
            round_number: 1,
            status: "submitted",
            created_at: "2026-12-16T10:00:05.000Z",
          },
          uploaded_parts: [],
        };
      }
      if (command === "capture_intake_create_task") {
        return {
          task: { id: TASK_ID, title: "Fix overlap", project_id: PROJECT_ID },
          round: { id: ROUND_ID_2, round_number: 1, capture_id: CAPTURE_ID, task_id: TASK_ID, project_id: PROJECT_ID, status: "submitted" },
          link: { kind: "created_task", capture_id: CAPTURE_ID, task_id: TASK_ID, round_id: ROUND_ID_2, project_id: PROJECT_ID },
        };
      }
      if (command === "capture_intake_attach") {
        return { id: ROUND_ID_2, task_id: TASK_ID, capture_id: CAPTURE_ID, project_id: PROJECT_ID, status: "submitted" };
      }
      return null;
    });
    const api = createTauriCaptureApi(invoke, owner);
    const result = await api.uploadCapture(uploadRequest());
    expect(result.receipt).toEqual({
      capture_id: CAPTURE_ID,
      round_id: ROUND_ID,
      round_number: 1,
      submitted_at: "2026-12-16T10:00:05.000Z",
    });
    const uploadCall = calls.find((call) => call.command === "capture_upload")!;
    expect(uploadCall.args).toMatchObject({
      owner,
      draftId: DRAFT_ID, expectedRevision: "reserved",
      request: {
        project_id: PROJECT_ID,
        task_id: TASK_ID,
        idempotency_key: "desktop-capture:0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30",
        media_base64: PNG_BASE64,
        media_mime: "image/png",
        media_filename: "capture.png",
        trace_mime: "application/json",
        trace_filename: "trace.json",
      },
    });
    const serialized = JSON.stringify(uploadCall.args);
    expect(serialized).not.toContain("atr_pat_");
    expect(serialized).not.toContain("authorization");
    expect(serialized).not.toContain("password");
    const metadata = (uploadCall.args!.request as Record<string, unknown>).metadata as Record<
      string,
      unknown
    >;
    expect(metadata.source).toBe("desktop");
    expect(metadata.task_id).toBe(TASK_ID);

    const request = { request_id: ROUND_ID, question: "Why?", draft: true };
    await api.conversation!(PROJECT_ID, CAPTURE_ID, request);
    expect(calls.at(-1)).toEqual({ command: "capture_conversation", args: {
      owner, projectId: PROJECT_ID, captureId: CAPTURE_ID, request,
    } });
    const approved_draft = { turn_id: ROUND_ID, documentation: "Reviewed", acceptance_criteria: "Verify" };
    const taskResult = await api.createTaskFromCapture({
      project_id: PROJECT_ID,
      capture_id: CAPTURE_ID,
      idempotency_key: "desktop-task:1",
      request: {
        title: "Fix overlap",
        kind: "implementation",
        role_key: "orchestrator",
        queue: true,
        approved_draft,
      },
    });
    expect(taskResult).toEqual({
      capture_id: CAPTURE_ID,
      task_id: TASK_ID,
      task_title: "Fix overlap",
      round_id: ROUND_ID_2,
      link_kind: "created_task",
    });
    const createCall = calls.find((call) => call.command === "capture_intake_create_task")!;
    expect(createCall.args).toEqual({
      owner,
      captureId: CAPTURE_ID,
      idempotencyKey: "desktop-task:1",
      request: {
        title: "Fix overlap",
        kind: "implementation",
        role_key: "orchestrator",
        queue: true,
        approved_draft,
      },
    });

    const attachResult = await api.attachCapture({
      project_id: PROJECT_ID,
      capture_id: CAPTURE_ID,
      idempotency_key: "desktop-attach:1",
      request: { task_id: TASK_ID, kind: "intake", summary: "See attached" },
    });
    expect(attachResult).toEqual({
      capture_id: CAPTURE_ID,
      task_id: TASK_ID,
      task_title: null,
      round_id: ROUND_ID_2,
      link_kind: "attached",
    });
    const attachCall = calls.find((call) => call.command === "capture_intake_attach")!;
    expect(attachCall.args).toEqual({
      owner,
      captureId: CAPTURE_ID,
      idempotencyKey: "desktop-attach:1",
      request: { task_id: TASK_ID, kind: "intake", summary: "See attached" },
    });
  });

  it("rejects contradictory capture, round and destination receipts before any follow-up", async () => {
    const capture = { id: CAPTURE_ID, project_id: PROJECT_ID, task_id: TASK_ID, round_id: ROUND_ID,
      source: "desktop", kind: "screenshot", status: "submitted", round_number: 1 };
    const round = { id: ROUND_ID, capture_id: CAPTURE_ID, project_id: PROJECT_ID, task_id: TASK_ID,
      status: "submitted", round_number: 1 };
    for (const mismatch of [
      { capture: { ...capture, project_id: DRAFT_ID } },
      { capture: { ...capture, round_id: ROUND_ID_2 } },
      { capture: { ...capture, task_id: DRAFT_ID } },
      { capture: { ...capture, status: "rejected" } },
      { capture: { ...capture, kind: "video" } },
      { capture: { ...capture, source: "extension" } },
      { round: { ...round, project_id: DRAFT_ID } },
      { round: { ...round, task_id: DRAFT_ID } },
      { round: { ...round, round_number: 2 } },
      { round: { ...round, capture_id: DRAFT_ID } },
      { round: { ...round, status: "pending" } },
      { round: { ...round, submitted_at: "2026-02-31T12:23:34.000Z" } },
      { round: { ...round, round_number: 0 } },
      { round_id: ROUND_ID_2 },
      { capture_id: DRAFT_ID },
    ]) {
      const { invoke, calls } = createFakeInvoke(() => ({ capture, round, ...mismatch }));
      await expect(createTauriCaptureApi(invoke, owner).uploadCapture(uploadRequest()))
        .rejects.toMatchObject({ code: "invalid_server_response" });
      expect(calls.map(call => call.command)).toEqual(["capture_upload"]);
    }
    const submitted_at = "2026-12-16T10:00:05.000Z";
    const { invoke } = createFakeInvoke(() => ({ capture, round: { ...round, submitted_at, created_at: "2026-12-16T10:00:00.000Z" } }));
    await expect(createTauriCaptureApi(invoke, owner).uploadCapture(uploadRequest()))
      .resolves.toMatchObject({ receipt: { capture_id: CAPTURE_ID, round_id: ROUND_ID, submitted_at } });
  });

  it("rejects task receipts linked to another capture, project, task, round or action", () => {
    const task = { id: TASK_ID, project_id: PROJECT_ID };
    const round = { id: ROUND_ID, project_id: PROJECT_ID, task_id: TASK_ID, capture_id: CAPTURE_ID, status: "submitted" };
    const link = { task_id: TASK_ID, project_id: PROJECT_ID, kind: "created_task", capture_id: CAPTURE_ID, round_id: ROUND_ID };
    for (const mismatch of [
      { link: { ...link, kind: "attached" } },
      { link: { ...link, capture_id: DRAFT_ID } },
      { link: { ...link, project_id: DRAFT_ID } },
      { link: { ...link, task_id: DRAFT_ID } },
      { link: { ...link, round_id: ROUND_ID_2 } },
      { round: { ...round, capture_id: DRAFT_ID } },
      { round: { ...round, task_id: DRAFT_ID } },
      { round: { ...round, status: "pending" } },
    ]) {
      expect(() => parseTaskActionResponse({ task, round, link, ...mismatch }, {
        capture_id: CAPTURE_ID, link_kind: "created_task",
      })).toThrow(CaptureApiError);
    }
    for (const body of [{}, { ...round, task_id: DRAFT_ID }, { ...round, capture_id: DRAFT_ID }]) {
      expect(() => parseTaskActionResponse(body, {
        capture_id: CAPTURE_ID, task_id: TASK_ID, link_kind: "attached",
      })).toThrow(CaptureApiError);
    }
    for (const body of [{ task, round, link }, { task, round }, { round, link }, { task, link }]) {
      expect(() => parseTaskActionResponse(body, {
        project_id: DRAFT_ID, capture_id: CAPTURE_ID, link_kind: "created_task",
      })).toThrow(CaptureApiError);
    }
  });

  it("maps bridge error objects, envelopes and malformed server responses", async () => {
    const failingUpload = createFakeInvoke(() => {
      throw {
        code: "rate_limited",
        message: "Too many uploads",
        status: 429,
        retryable: true,
        retry_after_ms: 2500,
        request_id: "req-429",
      };
    });
    const api = createTauriCaptureApi(failingUpload.invoke, owner);
    await expect(api.uploadCapture(uploadRequest())).rejects.toMatchObject({
      code: "rate_limited",
      status: 429,
      retryable: true,
      retryAfterMs: 2500,
      requestId: "req-429",
    });

    const nested = createFakeInvoke(() => {
      throw { error: { code: "payload_too_large", message: "Too large", status: 413 } };
    });
    await expect(
      createTauriCaptureApi(nested.invoke, owner).uploadCapture(uploadRequest()),
    ).rejects.toMatchObject({ code: "payload_too_large", status: 413, retryable: false });

    const typed = toCaptureApiError(new Error("boom"));
    expect(typed.code).toBe("request_failed");
    const envelope = parseCaptureErrorEnvelope(
      JSON.stringify({
        error: {
          code: "conflict",
          message: "Version conflict",
          retryable: false,
          request_id: "req-c",
          details: { retry_after_ms: 1200 },
        },
      }),
      409,
      null,
    );
    expect(envelope).toBeInstanceOf(CaptureApiError);
    expect(envelope.code).toBe("conflict");
    expect(envelope.retryAfterMs).toBe(1200);
    expect(envelope.requestId).toBe("req-c");

    expect(() => parseUploadResponse({ capture: { id: "bad" } })).toThrow(CaptureApiError);
    expect(() =>
      parseUploadResponse({ capture: { id: CAPTURE_ID }, round: { id: ROUND_ID } }),
    ).not.toThrow();
    expect(() =>
      parseTaskActionResponse({ task: { id: "bad" } }, {
        capture_id: CAPTURE_ID,
        task_id: null,
        link_kind: "created_task",
      }),
    ).toThrow(CaptureApiError);
    const attachFallback = parseTaskActionResponse(
      { id: ROUND_ID_2 },
      { capture_id: CAPTURE_ID, task_id: TASK_ID, link_kind: "attached" },
    );
    expect(attachFallback.task_id).toBe(TASK_ID);
    expect(attachFallback.round_id).toBe(ROUND_ID_2);
  });

  it("refuses an invalid private key, an unchanged acknowledgement or a different confirmed key", async () => {
    const id = crypto.randomUUID();
    const responses = [
      null, { revision: "", request_id: id }, { revision: "start", request_id: CAPTURE_ID },
      { revision: "start", request_id: `${id} ` }, { revision: "start", request_id: id },
      { revision: "start", request_id: id }, { revision: "end", request_id: crypto.randomUUID() },
    ];
    const { invoke, calls } = createFakeInvoke(() => responses.shift());
    const storage = createTauriDraftStorage(invoke, owner);
    const begin = () => storage.studyRequest(DRAFT_ID, CAPTURE_ID, "saved", { kind: "begin" });
    for (let n = 0; n < 4; n++) await expect(begin()).rejects.toMatchObject({ code: "storage_error" });
    const started = await begin();
    expect(started).toEqual({ revision: "start", request_id: id });
    const confirm = () => storage.studyRequest(DRAFT_ID, CAPTURE_ID, started.revision,
      { kind: "confirm", request_id: id });
    await expect(confirm()).rejects.toMatchObject({ code: "storage_error" });
    await expect(confirm()).rejects.toMatchObject({ code: "storage_error" });
    expect(calls.at(-1)).toEqual({ command: "capture_draft_study", args: {
      owner, draftId: DRAFT_ID, captureId: CAPTURE_ID, expectedRevision: "start", operation: { kind: "confirm", request_id: id },
    } });
  });

  it("maps draft storage commands and module defaults without tokens", async () => {
    const draft = makeDraft();
    const draft2 = makeDraft({ draft_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9d02" });
    const loaded = new Map([
      [draft.draft_id, draft],
      [draft2.draft_id, { ...draft2, upload_state: "queued" as const }],
    ]);
    const { invoke, calls } = createFakeInvoke((command, args) => {
      if (command === "capture_draft_list") {
        return [...loaded.values()].map(({ draft_id, project_id, upload_state }) => ({
          draft_id, project_id, upload_state, revision: "first", upload_active: false,
        }));
      }
      if (command === "capture_draft_load") {
        const id = String((args as { draftId?: string } | undefined)?.draftId ?? "");
        return loaded.has(id) ? { draft: loaded.get(id), revision: "first", upload_active: false } : null;
      }
      if (command === "capture_draft_save") {
        return { draft_id: draft.draft_id, project_id: draft.project_id, upload_state: "local", revision: "second", upload_active: false };
      }
      if (command === "capture_draft_delete") {
        loaded.delete(String((args as { draftId?: string } | undefined)?.draftId ?? ""));
        return null;
      }
      return null;
    });
    const storage = createTauriDraftStorage(invoke, owner);
    const listed = await storage.list();
    expect(listed.map((item) => item.draft_id)).toEqual([draft.draft_id, draft2.draft_id]);
    expect(calls).toEqual([{ command: "capture_draft_list", args: { owner } }]);
    const before = await storage.load(draft.draft_id);
    expect(before).toEqual({ draft, revision: "first", upload_active: false });
    expect(calls.filter((call) => call.command === "capture_draft_load")[0]!.args).toEqual({
      owner,
      draftId: draft.draft_id,
    });
    expect(await storage.load("missing")).toBeNull();
    const saved = await storage.save(draft, before!.revision);
    const saveCall = calls.find((call) => call.command === "capture_draft_save")!;
    expect(saveCall.args).toEqual({ owner, draft, expectedRevision: "first" });
    expect(JSON.stringify(saveCall.args)).not.toContain("atr_pat_");
    await storage.delete(draft.draft_id, saved.revision);
    expect(calls.find((call) => call.command === "capture_draft_delete")!.args).toEqual({
      owner,
      draftId: draft.draft_id,
      expectedRevision: "second",
    });
    expect((await storage.list()).some((item) => item.draft_id === draft.draft_id)).toBe(false);

    const defaults = createTauriCaptureModuleDefaults({
      invoke,
      owner,
    });
    expect(typeof defaults.provider.capabilities).toBe("function");
    expect(typeof defaults.provider.captureThumbnail).toBe("function");
    expect(typeof defaults.api.uploadCapture).toBe("function");
    expect(typeof defaults.storage.list).toBe("function");
    const runtime = makeRuntime();
    expect(runtime.authStatus).toBe("authenticated");
    expect(TINY_WEBM_BYTES[0]).toBe(0x1a);
  });
});

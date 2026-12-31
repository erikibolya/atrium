import { isUuidV7, newUuidV7, stableStringify, type CaptureDraft } from "@atrium/annotations";
import { traceDocumentToJson } from "../background/recording-trace.ts";
import { draftToUploadMetadata } from "./annotation-bridge.ts";
import { ApiError, isRetryableApiError, type AtriumApi, type SubmitCaptureInput } from "./api.ts";
import { canUploadTo, intakeAccess, loadConfig, originPattern, sameConnection, type ConnectionConfig } from "./config.ts";
import { matchesDestination } from "./destination.ts";
import { isRecord, type UploadProgress } from "./messages.ts";
import { cleanVideos, cleanupPatch, videoRetirements, type RetiredVideo } from "./media-cleanup.ts";
import { getDraft, loadDraftStore, persistDraftStore, removeDraft, upsertDraft } from "./drafts.ts";
import {
  QUEUE_STORAGE_KEY, RECEIPTS_STORAGE_KEY, dueQueueItems, enqueueDraft, holdUpload, loadQueueStore,
  loadReceiptStore, matchesConnection, nextRetryAt, persistQueueStore, queueForConnection,
  queueItemForDraft, receiptMedia, recordUploadFailure, removeQueueItem, replayHold, retryQueueItem, withReceipt,
  type QueueItem, type QueueStore, type UploadReceipt,
} from "./offline.ts";
import { pngDataUrlToBlob } from "./png.ts";
import {
  RECORDINGS_STORAGE_KEY, getRecordingItem, loadRecordingStore, recordingItemBlob,
  recordingItemToUploadMetadata, redactRecordingItemForUpload, removeRecordingItem,
  upsertRecordingItem, type RecordingDraftLike, type RecordingMediaStore,
} from "./recording-drafts.ts";
import { redactDraftForUpload, redactSecrets } from "./redaction.ts";
import type { StorageAreaLike } from "./storage.ts";
import { serializedStorageWrite } from "./storage-writer.ts";

type Draft = CaptureDraft | RecordingDraftLike;
type Destination = { projectId?: string; taskId?: string | null; expected?: unknown; expectedDestination?: unknown };
interface UploadDeps {
  storage: StorageAreaLike;
  session?: StorageAreaLike;
  media?: RecordingMediaStore;
  now: () => Date;
  connected: (expected?: unknown) => Promise<ConnectionConfig>;
  apiFor: (config: ConnectionConfig, sending: () => void) => AtriumApi;
  notify?: () => void;
  hasOriginPermission?: (url: string) => Promise<boolean>;
  closeOverlay: (id: string) => Promise<boolean>;
  checkLimits: (
    api: AtriumApi, project: string, draft: RecordingDraftLike, video: Blob | undefined, trace: Blob | undefined,
    signal: AbortSignal,
  ) => Promise<void>;
}

function failure(code: string, message: string, status = 409): ApiError {
  return new ApiError({ code, message, status });
}

function changed() {
  return failure("upload_changed", "Check the current draft and destination before sending.");
}

// Blob reads and receipt verification can outlive a worker request. Transport
// also receives this signal. Never race a storage commit against cancellation.
async function cancellable<T>(signal: AbortSignal, read: () => Promise<T>): Promise<T> {
  signal.throwIfAborted();
  let abort!: () => void;
  const stopped = new Promise<never>((_, reject) => {
    abort = () => reject(signal.reason);
    signal.addEventListener("abort", abort, { once: true });
  });
  try {
    return await Promise.race([read(), stopped]);
  } finally {
    signal.removeEventListener("abort", abort);
  }
}

function sameDraft(a: Draft, b: Draft | null) {
  if (!b || b.kind !== a.kind) return false;
  // Compare the actual revision, including identical-millisecond edits. Do not copy
  // a 25 MiB data URL through the JSON serializer.
  if (a.kind === "screenshot" && b.kind === "screenshot") {
    const { image_data_url: first, ...before } = a;
    const { image_data_url: second, ...after } = b;
    return first === second && stableStringify(before) === stableStringify(after);
  }
  return stableStringify(a) === stableStringify(b);
}

async function digest(bytes: ArrayBuffer): Promise<string> {
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return Array.from(hash, byte => byte.toString(16).padStart(2, "0")).join("");
}

// This local fingerprint binds the user's Send action to the exact multipart
// contents, independent of regenerated multipart boundaries or request IDs.
// Hash fixed-size slices so even a 500 MiB recording fits a worker's heap.
async function fingerprint(input: SubmitCaptureInput, draft: Draft, signal: AbortSignal): Promise<string> {
  const parts: unknown[] = [input.projectId, input.submission, draft.project_id, draft.task_id];
  for (const blob of [input.mediaBlob, input.traceBlob]) {
    if (!blob) {
      parts.push(null);
      continue;
    }
    const chunk = 4 * 1024 * 1024;
    const hashes = [];
    for (let offset = 0; offset < blob.size; offset += chunk) {
      signal.throwIfAborted();
      hashes.push(await digest(await blob.slice(offset, offset + chunk).arrayBuffer()));
    }
    parts.push({ type: blob.type, size: blob.size, hashes });
  }
  return digest(new TextEncoder().encode(stableStringify(parts)).buffer);
}

async function prepare(draft: Draft, projectId: string, taskId: string | null, media?: RecordingMediaStore) {
  const input: SubmitCaptureInput = {
    projectId,
    submission: draft.kind === "screenshot"
      ? draftToUploadMetadata(draft, { task_id: taskId })
      : recordingItemToUploadMetadata(draft, { task_id: taskId }),
  };
  if (draft.kind === "screenshot") {
    input.mediaBlob = pngDataUrlToBlob(draft.image_data_url);
  } else {
    if (draft.kind === "video") {
      const blob = draft.media_omitted ? null : await recordingItemBlob(draft, media);
      if (!blob || !blob.size || blob.size !== draft.media.size_bytes || blob.type.split(";")[0] !== draft.media.mime) {
        throw failure("recording_media_missing", "The recorded video is no longer available locally.", 422);
      }
      input.mediaBlob = blob;
      input.mediaFilename = draft.media.mime === "video/mp4" ? "capture.mp4" : "capture.webm";
    }
    if (draft.trace) input.traceBlob = new Blob([traceDocumentToJson(draft.trace)], { type: "application/json" });
  }
  return input;
}

export function createUploads(deps: UploadDeps) {
  const { storage, now } = deps;
  const inFlight = new Map<string, {
    config: ConnectionConfig; controller: AbortController; progress: UploadProgress;
  }>();
  const write = <T>(action: () => Promise<T>) => serializedStorageWrite(storage, action);

  async function snapshot(id: string) {
    const [screens, recordings] = await Promise.all([loadDraftStore(storage), loadRecordingStore(storage)]);
    const image = getDraft(screens, id);
    const recording = getRecordingItem(recordings, id);
    if (image && recording) throw changed();
    return { screens, recordings, draft: image ?? recording };
  }

  async function requireScope(config: ConnectionConfig, item: QueueItem) {
    const current = await loadConfig(storage);
    if (!sameConnection(current, config) || !matchesConnection(item, current)) throw changed();
  }

  function invalidate(current?: ConnectionConfig) {
    for (const { config, controller } of inFlight.values()) {
      if (!current || !sameConnection(config, current) ||
          !current.projects?.some(project => project.id === config.project_id)) controller.abort(changed());
    }
    deps.notify?.();
  }

  function revoke(origins: string[]) {
    for (const { config, controller } of inFlight.values()) {
      if (origins.includes(originPattern(config.server_url))) controller.abort(changed());
    }
    deps.notify?.();
  }

  async function inspect(expected: unknown) {
    const current = await deps.connected(expected);
    if (!current.projects.some(project => project.id === current.project_id)) return [];
    return [...inFlight.values()].filter(run =>
      sameConnection(run.config, current) && !run.controller.signal.aborted
    ).map(run => ({ ...run.progress }));
  }

  // Called within the router's serialized mutation turn. No upload can
  // commit past this point; an old panel cannot stop a later retry.
  async function cancel(id: string, attempt: unknown, expected: unknown) {
    const current = await deps.connected(expected);
    const run = inFlight.get(id);
    if (!run || run.progress.attemptId !== attempt || !sameConnection(run.config, current)) throw changed();
    const queue = await loadQueueStore(storage);
    const item = queueItemForDraft(queue, id);
    if (!item && run.progress.phase !== "preparing") throw changed();
    if (item && (item.attempt_id !== attempt || !matchesConnection(item, current))) throw changed();
    run.controller.abort(failure("upload_cancelled", "Upload cancelled."));
    // A quota error still leaves the pre-transport, manual-only state.
    if (item && !item.hold) await persistQueueStore(holdUpload(queue, id, "cancelled"), storage);
    deps.notify?.();
  }

  // No network call inside the write turn. A late response can acknowledge
  // only its own queue entry, and can delete only the revision that was sent.
  async function finish(
    item: QueueItem, draft: Draft, config: ConnectionConfig, signal: AbortSignal,
    outcome: { receipt: UploadReceipt; retired: RetiredVideo[] } | { error: unknown; token: string },
  ) {
    const id = item.draft_id;
    signal.throwIfAborted();
    if (deps.hasOriginPermission && !await deps.hasOriginPermission(config.server_url).catch(() => false)) {
      throw failure("host_permission_required", "Reconnect to confirm server access.", 403);
    }
    return write(async () => {
      const queue = await loadQueueStore(storage);
      const active = queueItemForDraft(queue, id);
      signal.throwIfAborted();
      if (active?.idempotency_key !== item.idempotency_key || active.attempt_id !== item.attempt_id ||
          active.hold === "cancelled") throw changed();
      const latest = await snapshot(id);
      const unchanged = sameDraft(draft, latest.draft) && !active.hold;
      const changes: Record<string, unknown> = {};
      let updated: Draft | undefined;
      if ("receipt" in outcome) {
        changes[QUEUE_STORAGE_KEY] = removeQueueItem(queue, id);
        changes[RECEIPTS_STORAGE_KEY] = withReceipt(await loadReceiptStore(storage), outcome.receipt);
      } else if (unchanged) {
        const { error, token } = outcome;
        const message = redactSecrets(error instanceof Error ? error.message : "Upload failed.", [token]).slice(0, 500);
        const retryable = isRetryableApiError(error);
        changes[QUEUE_STORAGE_KEY] = recordUploadFailure(queue, id, {
          error: message, retryable, retryAfterMs: error instanceof ApiError ? error.retryAfterMs : null, now: now(),
        });
        const { last_error: _drop, ...safe } = draft.kind === "screenshot"
          ? redactDraftForUpload(draft) : redactRecordingItemForUpload(draft);
        updated = retryable ? { ...safe, upload_state: "local" } : { ...safe, upload_state: "failed", last_error: message };
      } else {
        changes[QUEUE_STORAGE_KEY] = holdUpload(queue, id, active.hold ?? (latest.draft ? "edited" : "missing"));
      }
      await requireScope(config, item);
      signal.throwIfAborted();
      if (!unchanged) {
        await storage.set(changes);
        return false;
      }
      if (draft.kind === "screenshot") {
        const next = updated?.kind === "screenshot"
          ? upsertDraft(latest.screens, updated, { activate: false }) : removeDraft(latest.screens, id);
        await persistDraftStore(next, storage, changes, undefined, false);
      } else {
        changes[RECORDINGS_STORAGE_KEY] = updated && updated.kind !== "screenshot"
          ? upsertRecordingItem(latest.recordings, updated, { activate: false })
          : removeRecordingItem(latest.recordings, id);
        const retired = "receipt" in outcome ? outcome.retired : [];
        Object.assign(changes, await cleanupPatch(storage, retired));
        signal.throwIfAborted();
        await storage.set(changes);
        if (retired.length) await cleanVideos(storage, deps.media, deps.session, id).catch(() => {});
      }
      return true;
    });
  }

  async function park(item: QueueItem, reason: NonNullable<QueueItem["hold"]>) {
    await write(async () => {
      const queue = await loadQueueStore(storage);
      const current = queueItemForDraft(queue, item.draft_id);
      if (current?.idempotency_key === item.idempotency_key && current.attempt_id === item.attempt_id && !current.hold) {
        await persistQueueStore(holdUpload(queue, item.draft_id, reason), storage);
      }
    });
  }

  async function submit(id: string, destination: Destination, retry?: QueueItem, reset = false) {
    const config = await deps.connected(destination.expected);
    if (inFlight.has(id)) throw failure("upload_busy", "This draft is already being sent.");
    const controller = new AbortController();
    const { signal } = controller;
    const progress: UploadProgress = { draftId: id, attemptId: newUuidV7(), phase: "preparing" };
    const phase = (value: UploadProgress["phase"]) => {
      signal.throwIfAborted();
      progress.phase = value;
      deps.notify?.();
    };
    try {
      const projectId = destination.projectId?.trim() || config.project_id;
      if (!projectId) throw failure("project_required", "Select an Atrium project before sending.", 422);
      const accountId = config.profile?.account_id;
      if (!accountId || !isUuidV7(accountId)) throw failure("not_connected", "Verify your Atrium account again.", 400);
      if (!isUuidV7(projectId) || projectId !== config.project_id || !config.projects.some(p => p.id === projectId)) {
        throw failure("validation_failed", "Choose a project available to this connection.", 422);
      }
      if (retry && !matchesConnection(retry, config)) throw changed();
      // A blur/save message may arrive immediately before Send. Read after
      // earlier mutations, then release the turn for hashing and transport.
      const { draft, screens } = await write(async () => {
        if (inFlight.has(id)) throw failure("upload_busy", "This draft is already being sent.");
        const queue = await loadQueueStore(storage);
        const prior = queueItemForDraft(queue, id);
        if (prior && !matchesConnection(prior, config)) throw failure("upload_scope", "This draft is queued for another destination.");
        if (retry && (!prior || prior.idempotency_key !== retry.idempotency_key ||
            prior.attempt_id !== retry.attempt_id || prior.hold !== retry.hold ||
            (!reset && !dueQueueItems(queue, now()).includes(prior)))) throw changed();
        const current = await snapshot(id);
        // Check before touching any existing attempt. A queue retry uses its
        // own original target and fingerprint instead of a panel selection.
        if (destination.expectedDestination !== undefined && current.draft &&
            (!matchesDestination(current.draft, destination.expectedDestination) ||
              destination.taskId !== current.draft.task_id ||
              (current.draft.project_id !== null && current.draft.project_id !== projectId))) throw changed();
        const target = "taskId" in destination ? destination.taskId : current.draft?.task_id;
        if (!canUploadTo(config, target)) {
          if (intakeAccess(config).archived) throw failure("project_archived", "Archived project.");
          throw failure("forbidden", "Check project role and token scopes.", 403);
        }
        if (prior) {
          await requireScope(config, prior);
          // A worker can disappear during hashing, the caps request or the POST.
          // Only a known transport failure may re-enable automatic backoff.
          prior.status = "failed";
          prior.next_retry_at = null;
          prior.attempt_id = progress.attemptId;
          await persistQueueStore(queue, storage);
          if (retry) retry = prior;
        }
        inFlight.set(id, { controller, config, progress });
        phase("preparing");
        return current;
      });
      signal.throwIfAborted();
      if (!draft || (draft.kind === "screenshot" && screens.unavailable_count)) {
        if (retry) await park(retry, "missing");
        throw failure("not_found", "Draft or media unavailable.", 404);
      }
      if (draft.kind !== "screenshot" && !deps.media) {
        if (retry) await park(retry, "missing");
        throw failure("recording_unavailable", "Recording upload is unavailable.", 422);
      }
      const taskId = !("taskId" in destination) ? draft.task_id
        : destination.taskId === "" || destination.taskId === null ? null : destination.taskId;
      if (taskId !== null && (typeof taskId !== "string" || !isUuidV7(taskId))) {
        throw failure("validation_failed", "taskId must be a UUIDv7.", 422);
      }
      const { retired, input } = await cancellable(signal, async () => {
        const retired = draft.kind === "video" ? await videoRetirements([draft], deps.media) : [];
        return { retired, input: await prepare(draft, projectId, taskId, deps.media) };
      }).catch(async error => {
        signal.throwIfAborted();
        if (retry) await park(retry, "missing");
        throw error;
      });
      const hash = await cancellable(signal, () => fingerprint(input, draft, signal));
      const item = await write(async () => {
        signal.throwIfAborted();
        const queue = await loadQueueStore(storage);
        const prior = queueItemForDraft(queue, id);
        if (prior && !matchesConnection(prior, config)) throw failure("upload_scope", "This draft is queued for another destination.");
        if (prior && prior.attempt_id !== progress.attemptId) throw changed();
        if (retry && (!prior || prior.idempotency_key !== retry.idempotency_key || prior.hold !== retry.hold)) throw changed();
        if (!sameDraft(draft, (await snapshot(id)).draft)) throw changed();
        if (prior) {
          const hold = replayHold(prior, now().getTime());
          if (hold === "unverified" || hold === "expired" || (hold === "cancelled" && !retry) ||
              (retry && prior.fingerprint !== hash)) {
            const reason = retry && prior.fingerprint !== hash && hold === "cancelled" ? "edited" : hold ?? "edited";
            await persistQueueStore(holdUpload(queue, id, reason), storage);
            throw failure("upload_review", "Check recorded uploads before starting a new upload.");
          }
        }
        const base = reset ? retryQueueItem(queue, id, now()) : queue;
        const next = enqueueDraft(base, draft, {
          projectId, taskId, accountId, serverUrl: config.server_url, fingerprint: hash, now: now(),
        });
        const item = queueItemForDraft(next, id);
        if (!item || (retry && item.idempotency_key !== retry.idempotency_key)) throw changed();
        item.attempt_id = progress.attemptId;
        item.status = "failed";
        await requireScope(config, item);
        await persistQueueStore(next, storage);
        return item;
      });
      const api = deps.apiFor(config, () => phase("sending"));
      let result;
      try {
        if (draft.kind !== "screenshot") {
          await deps.checkLimits(api, projectId, draft, input.mediaBlob, input.traceBlob, signal);
        }
        const active = queueItemForDraft(await loadQueueStore(storage), id);
        if (active?.idempotency_key !== item.idempotency_key || active.attempt_id !== progress.attemptId || active.hold) throw changed();
        await requireScope(config, item);
        // Limits and hashing may have taken long enough for the media to be
        // replaced. Even the original snapshot now needs a fresh review.
        const local = retired[0];
        if (local && await deps.media?.revision(id).catch(() => undefined) !== local.revision) {
          await park(item, "missing");
          throw failure("recording_media_missing", "The local recording changed before upload.", 422);
        }
        result = await cancellable(signal, () => api.submitCapture({
          ...input, idempotencyKey: item.idempotency_key, signal, onResponse: () => phase("confirming"),
        }));
      } catch (error) {
        await finish(item, draft, config, signal, { error, token: config.token });
        throw error;
      }
      const safe = draft.kind === "screenshot" ? redactDraftForUpload(draft) : redactRecordingItemForUpload(draft);
      // submitCapture has already compared media.sha256 to the submitted Blob.
      // Minimal legacy responses may confirm upload without proving a preview.
      const capture = result.capture;
      const media = draft.kind === "video" && capture?.schema_version === 1 &&
        capture.kind === "video" && capture.source === "extension" &&
        isRecord(capture.created_by) && capture.created_by.kind === "user" && capture.created_by.id === accountId &&
        capture.project_id === projectId && capture.round_id === result.round_id && capture.status === "submitted"
        ? receiptMedia(capture.media) : undefined;
      const receipt: UploadReceipt = {
        kind: draft.kind, ...(media && { media }),
        schema_version: 1, draft_id: id, project_id: projectId, account_id: accountId,
        server_origin: item.server_origin, server_path: item.server_path,
        capture_id: result.capture_id, round_id: result.round_id,
        page_title: safe.page_title, url: safe.url, created_at: now().toISOString(),
        ...(taskId ? { task_id: taskId } : {}),
      };
      // If local confirmation fails the original key remains durable for replay.
      const removed = await finish(item, draft, config, signal, { receipt, retired });
      if (removed && draft.kind === "screenshot") await deps.closeOverlay(id).catch(() => {});
      await requireScope(config, item);
      return { result, receipt };
    } catch (error) {
      signal.throwIfAborted();
      throw error;
    } finally {
      if (inFlight.get(id)?.controller === controller) {
        inFlight.delete(id);
        deps.notify?.();
      }
    }
  }

  async function process(retryAll: boolean, expected?: unknown) {
    const config = await deps.connected(expected);
    const queue = queueForConnection(await loadQueueStore(storage), config);
    const due = retryAll ? queue.items.filter(item => !item.hold) : dueQueueItems(queue, now());
    const sent: string[] = [];
    let failed = 0;
    let processed = 0;
    for (const item of due) {
      if (inFlight.has(item.draft_id) || !canUploadTo(config, item.task_id)) continue;
      const hold = replayHold(item, now().getTime());
      if (hold) {
        await park(item, hold);
        continue;
      }
      processed++;
      try {
        await submit(item.draft_id, { projectId: item.project_id, taskId: item.task_id }, item, retryAll);
        sent.push(item.draft_id);
      } catch (error) {
        if (!isRetryableApiError(error)) failed++;
      }
    }
    const after = queueForConnection(await loadQueueStore(storage), config);
    if (!sameConnection(config, await loadConfig(storage))) throw changed();
    const allowed = after.items.filter(item => canUploadTo(config, item.task_id));
    return { processed, sent, failed, remaining: after.items.length, next_retry_at: nextRetryAt({ ...after, items: allowed }) };
  }

  async function retryOne(id: string, key: unknown, attempt: unknown, expected: unknown) {
    const config = await deps.connected(expected);
    const item = queueItemForDraft(await loadQueueStore(storage), id);
    if (!item || !matchesConnection(item, config) || item.idempotency_key !== key ||
        item.attempt_id !== attempt) throw changed();
    const hold = replayHold(item, now().getTime());
    if (hold && hold !== "cancelled") throw changed();
    return submit(id, { projectId: item.project_id, taskId: item.task_id, expected }, item, true);
  }

  return { submit, process, inspect, invalidate, revoke, cancel, retryOne, busy: (id: string) => inFlight.has(id) };
}

export function queueAfterEdit(store: QueueStore, before: Draft, after: Draft): QueueStore {
  if (!queueItemForDraft(store, before.draft_id)) return store;
  if (before.project_id === after.project_id && before.task_id === after.task_id &&
      before.summary === after.summary && stableStringify(before.annotations) === stableStringify(after.annotations)) return store;
  return holdUpload(store, before.draft_id, "edited");
}

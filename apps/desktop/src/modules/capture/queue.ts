/**
 * Offline draft queue with persisted state, retry/backoff and idempotency-key reuse.
 *
 * Queue state lives inside each user-scoped draft record (upload_state, idempotency_key,
 * retry_count, next_attempt_at, last_error, receipt). Drafts survive restart and resume in the
 * same state; a draft interrupted in `uploading` is safely retried with the same idempotency
 * key. 401/403/404/409/413/415/422 fail fast with typed errors; network/429/5xx back off.
 */
import {
  applyDraftEdits,
  assertValidDesktopDraft,
  buildUploadParts,
  makeStoredError,
  type DraftEditPatch,
} from "./draft";
import {
  CaptureApiError,
  toCaptureApiError,
} from "./errors";
import { redactDesktopDraft, truncateText } from "./redaction";
import { afterRecoveryWrites, RECOVERY_PREFIX } from "./recovery";
import type {
  CaptureApi,
  CaptureDraftError,
  CaptureDraftStorage,
  CaptureRuntimeContext,
  CaptureUploadRequest,
  CaptureUploadResult,
  DesktopCaptureDraft,
} from "./types";

export const DEFAULT_BACKOFF_BASE_MS = 1_000;
export const DEFAULT_BACKOFF_MAX_MS = 60_000;
export const MAX_DRAFT_LAST_ERROR_MESSAGE = 500;

export interface BackoffOptions {
  baseMs?: number;
  maxMs?: number;
  retryAfterMs?: number | null;
}

/** Deterministic exponential backoff (1000ms, 2000ms, 4000ms… capped at 60s). */
export function nextBackoffMs(attempt: number, options: BackoffOptions = {}): number {
  const base = options.baseMs ?? DEFAULT_BACKOFF_BASE_MS;
  const max = options.maxMs ?? DEFAULT_BACKOFF_MAX_MS;
  const safeAttempt = Number.isFinite(attempt) && attempt > 0 ? Math.floor(attempt) : 1;
  const exponential = Math.min(max, base * 2 ** Math.min(safeAttempt - 1, 20));
  const retryAfter =
    typeof options.retryAfterMs === "number" && Number.isFinite(options.retryAfterMs)
      ? Math.max(0, Math.round(options.retryAfterMs))
      : 0;
  return Math.max(exponential, Math.min(max, retryAfter));
}

export function isCaptureContextUploadable(context: CaptureRuntimeContext): boolean {
  return (
    context.authStatus === "authenticated" &&
    (context.connection === "online" || context.connection === "unknown")
  );
}

export function captureWaitingReason(
  context: CaptureRuntimeContext,
): "auth" | "offline" | null {
  if (context.authStatus !== "authenticated") return "auth";
  if (context.connection === "online" || context.connection === "unknown") return null;
  return "offline";
}

export interface CaptureQueueSnapshot {
  drafts: DesktopCaptureDraft[];
  loaded: boolean;
  flushing: boolean;
  storageError: string | null;
}

export interface CaptureQueueOptions {
  storage: CaptureDraftStorage;
  api: CaptureApi;
  now?: () => Date;
  getContext: () => CaptureRuntimeContext;
  baseBackoffMs?: number;
  maxBackoffMs?: number;
  /** Auto schedule retry timers and initial flush (default true). */
  autoSchedule?: boolean;
  onChange?: (snapshot: CaptureQueueSnapshot) => void;
  onRecovery?: (draft: DesktopCaptureDraft) => Promise<void>;
}

function sortDrafts(drafts: DesktopCaptureDraft[]): DesktopCaptureDraft[] {
  return [...drafts].sort((a, b) => {
    if (a.updated_at === b.updated_at) return a.draft_id < b.draft_id ? 1 : -1;
    return a.updated_at < b.updated_at ? 1 : -1;
  });
}

function errorFromDraftError(error: CaptureDraftError): CaptureApiError {
  return new CaptureApiError({
    code: error.code,
    message: error.message,
    status: error.status,
    retryable: error.retryable,
  });
}

function shouldRetry(error: CaptureApiError): boolean {
  if (error.status === 429) return true;
  if (error.status !== null && (error.status === 408 || error.status >= 500)) return true;
  if (error.status === null) {
    if (
      error.code === "project_required" ||
      error.code === "validation_failed" ||
      error.code === "malformed_request" ||
      error.code === "offline_bundle_invalid" ||
      error.code === "storage_error"
    ) {
      return false;
    }
    return error.retryable;
  }
  return false;
}

export class CaptureQueue {
  private readonly storage: CaptureDraftStorage;
  private readonly api: CaptureApi;
  private readonly now: () => Date;
  private readonly getContext: () => CaptureRuntimeContext;
  private readonly baseBackoffMs: number;
  private readonly maxBackoffMs: number;
  private readonly autoSchedule: boolean;
  private readonly onChange?: (snapshot: CaptureQueueSnapshot) => void;
  private readonly onRecovery?: (draft: DesktopCaptureDraft) => Promise<void>;
  private readonly listeners = new Set<(snapshot: CaptureQueueSnapshot) => void>();
  private readonly records = new Map<string, DesktopCaptureDraft>();
  private snapshot: CaptureQueueSnapshot = {
    drafts: [],
    loaded: false,
    flushing: false,
    storageError: null,
  };
  private flushPromise: Promise<void> | null = null;
  private loadPromise: Promise<void> | null = null;
  private retryTimer: ReturnType<typeof setTimeout> | null = null;
  private disposed = false;

  constructor(options: CaptureQueueOptions) {
    this.storage = options.storage;
    this.api = options.api;
    this.now = options.now ?? (() => new Date());
    this.getContext = options.getContext;
    this.baseBackoffMs = options.baseBackoffMs ?? DEFAULT_BACKOFF_BASE_MS;
    this.maxBackoffMs = options.maxBackoffMs ?? DEFAULT_BACKOFF_MAX_MS;
    this.autoSchedule = options.autoSchedule ?? true;
    this.onChange = options.onChange;
    this.onRecovery = options.onRecovery;
  }

  getSnapshot(): CaptureQueueSnapshot {
    return this.snapshot;
  }

  subscribe(listener: (snapshot: CaptureQueueSnapshot) => void): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private emit(): void {
    this.snapshot = {
      drafts: sortDrafts([...this.records.values()]),
      loaded: this.snapshot.loaded,
      flushing: this.flushPromise !== null || this.snapshot.flushing,
      storageError: this.snapshot.storageError,
    };
    this.onChange?.(this.snapshot);
    for (const listener of this.listeners) listener(this.snapshot);
  }

  private setLoaded(loaded: boolean, storageError: string | null = null): void {
    this.snapshot = { ...this.snapshot, loaded, storageError };
    this.emit();
  }

  /** Loads persisted drafts and normalizes interrupted uploads; safe to call once. */
  async init(): Promise<void> {
    if (this.snapshot.loaded) return;
    this.disposed = false;
    if (!this.loadPromise) {
      this.loadPromise = this.loadRecords();
    }
    await this.loadPromise;
    if (this.autoSchedule && isCaptureContextUploadable(this.getContext())) {
      void this.flush();
    }
  }

  private async loadRecords(): Promise<void> {
    let loaded: DesktopCaptureDraft[] = [];
    let storageError: string | null = null;
    try {
      const writes = afterRecoveryWrites();
      if (writes) await writes;
      loaded = await this.storage.list();
    } catch {
      storageError = "storage_error";
    }
    const nowText = this.now().toISOString();
    for (const candidate of loaded) {
      try {
        const draft = assertValidDesktopDraft(redactDesktopDraft(candidate));
        if (draft.idempotency_key.startsWith(RECOVERY_PREFIX)) {
          if (draft.upload_state === "local" && !draft.receipt) await this.onRecovery?.(draft);
          continue;
        }
        const normalized =
          draft.upload_state === "uploading"
            ? {
                ...draft,
                upload_state: "queued" as const,
                updated_at: nowText,
                last_error: null,
              }
            : draft;
        this.records.set(normalized.draft_id, normalized);
        if (normalized !== draft) {
          try {
            await this.storage.save(normalized);
          } catch {
            storageError = "storage_error";
          }
        }
      } catch {
        // Corrupt/unknown draft records are ignored rather than trusted.
      }
    }
    this.snapshot = {
      drafts: sortDrafts([...this.records.values()]),
      loaded: true,
      flushing: this.flushPromise !== null,
      storageError,
    };
    this.emit();
  }

  private async persist(draft: DesktopCaptureDraft): Promise<void> {
    try {
      await this.storage.save(redactDesktopDraft(draft));
      if (this.snapshot.storageError !== null) {
        this.snapshot = { ...this.snapshot, storageError: null };
      }
    } catch {
      this.snapshot = { ...this.snapshot, storageError: "storage_error" };
    }
  }

  /** Saves a local draft (redacted) without enqueueing it. */
  async saveLocal(draft: DesktopCaptureDraft): Promise<DesktopCaptureDraft> {
    const clean = assertValidDesktopDraft(redactDesktopDraft(draft));
    this.records.set(clean.draft_id, clean);
    await this.persist(clean);
    this.emit();
    return clean;
  }

  /** Saves and queues a draft for upload; submits immediately when online + signed in. */
  async enqueue(draft: DesktopCaptureDraft): Promise<DesktopCaptureDraft> {
    const nowText = this.now().toISOString();
    const clean = assertValidDesktopDraft(
      redactDesktopDraft({
        ...draft,
        updated_at: nowText,
        upload_state: "queued",
        retry_count: 0,
        next_attempt_at: null,
        last_error: null,
      }),
    );
    this.records.set(clean.draft_id, clean);
    await this.persist(clean);
    this.emit();
    if (this.autoSchedule && isCaptureContextUploadable(this.getContext())) {
      void this.flush();
    }
    return clean;
  }

  /** Retries one draft now (clears backoff/error); uploads when context allows. */
  async retry(draftId: string): Promise<void> {
    const existing = this.records.get(draftId);
    if (!existing || existing.upload_state === "uploaded" || existing.upload_state === "uploading") {
      return;
    }
    const next: DesktopCaptureDraft = assertValidDesktopDraft({
      ...existing,
      upload_state: "queued",
      retry_count: 0,
      next_attempt_at: null,
      last_error: null,
      updated_at: this.now().toISOString(),
    });
    this.records.set(draftId, next);
    await this.persist(next);
    this.emit();
    if (this.autoSchedule && isCaptureContextUploadable(this.getContext())) {
      await this.flush();
    }
  }

  /** Cancels a pending/failed upload and keeps the draft local. */
  async cancel(draftId: string): Promise<void> {
    const existing = this.records.get(draftId);
    if (!existing || existing.upload_state === "uploading" || existing.upload_state === "uploaded") {
      return;
    }
    const next: DesktopCaptureDraft = assertValidDesktopDraft({
      ...existing,
      upload_state: "local",
      retry_count: 0,
      next_attempt_at: null,
      last_error: null,
      updated_at: this.now().toISOString(),
    });
    this.records.set(draftId, next);
    await this.persist(next);
    this.emit();
  }

  /** Deletes a local draft (queued upload stops). */
  async deleteDraft(draftId: string): Promise<void> {
    if (!this.records.has(draftId)) return;
    try {
      await this.storage.delete(draftId);
    } catch {
      this.snapshot = { ...this.snapshot, storageError: "storage_error" };
    }
    this.records.delete(draftId);
    this.emit();
  }

  /** Applies edits via draft immutability rules (forking uploaded drafts). */
  async editDraft(
    draftId: string,
    patch: DraftEditPatch,
  ): Promise<{ draft: DesktopCaptureDraft; forked: boolean }> {
    const existing = this.records.get(draftId);
    if (!existing) throw new CaptureApiError({ code: "draft_not_found", message: "Draft not found." });
    const result = applyDraftEdits(existing, patch, this.now());
    const clean = assertValidDesktopDraft(redactDesktopDraft(result.draft));
    this.records.set(clean.draft_id, clean);
    await this.persist(clean);
    this.emit();
    return { draft: clean, forked: result.forked };
  }

  /** Upserts imported drafts (already validated/local) into the store. */
  async upsertMany(drafts: readonly DesktopCaptureDraft[]): Promise<void> {
    for (const draft of drafts) {
      const clean = assertValidDesktopDraft(redactDesktopDraft(draft));
      this.records.set(clean.draft_id, clean);
      await this.persist(clean);
    }
    this.emit();
  }

  private buildRequest(draft: DesktopCaptureDraft): CaptureUploadRequest {
    if (!draft.project_id) {
      throw new CaptureApiError({
        code: "project_required",
        message: "Select a project before uploading.",
        status: null,
        retryable: false,
      });
    }
    const parts = buildUploadParts(draft, { taskId: draft.task_id });
    return {
      project_id: draft.project_id,
      task_id: draft.task_id,
      idempotency_key: draft.idempotency_key,
      metadata: parts.metadata,
      media: parts.media,
      ...(parts.trace ? { trace: parts.trace } : {}),
    };
  }

  /** Processes due queued drafts sequentially when online and authenticated. */
  async flush(): Promise<void> {
    if (this.flushPromise) return this.flushPromise;
    this.flushPromise = (async () => {
      if (!this.snapshot.loaded) {
        await this.init();
      }
      await this.flushInternal();
    })().finally(() => {
      this.flushPromise = null;
      this.snapshot = { ...this.snapshot, flushing: false };
      this.emit();
    });
    this.snapshot = { ...this.snapshot, flushing: true };
    this.emit();
    return this.flushPromise;
  }

  private async flushInternal(): Promise<void> {
    if (!isCaptureContextUploadable(this.getContext())) return;
    const attempted = new Set<string>();
    for (;;) {
      if (this.disposed) return;
      if (!isCaptureContextUploadable(this.getContext())) return;
      const nowDate = this.now();
      const nowMs = nowDate.getTime();
      const candidates = sortDrafts([...this.records.values()]).filter((draft) => {
        if (draft.upload_state !== "queued") return false;
        if (attempted.has(draft.draft_id)) return false;
        if (draft.next_attempt_at === null) return true;
        const due = Date.parse(draft.next_attempt_at);
        return !Number.isFinite(due) || due <= nowMs;
      });
      const candidate = candidates[0];
      if (!candidate) break;
      attempted.add(candidate.draft_id);
      await this.processDraft(candidate.draft_id);
    }
    this.scheduleRetry();
  }

  private async processDraft(draftId: string): Promise<void> {
    const current = this.records.get(draftId);
    if (!current || current.upload_state !== "queued") return;
    const nowText = this.now().toISOString();
    let request: CaptureUploadRequest;
    try {
      request = this.buildRequest(current);
    } catch (error) {
      await this.failDraft(current, toCaptureApiError(error), nowText);
      return;
    }
    const uploading: DesktopCaptureDraft = assertValidDesktopDraft({
      ...current,
      upload_state: "uploading",
      updated_at: nowText,
    });
    this.records.set(draftId, uploading);
    await this.persist(uploading);
    this.emit();
    try {
      const result = await this.api.uploadCapture(request);
      await this.completeDraft(draftId, result);
    } catch (error) {
      const typed = toCaptureApiError(error);
      const latest = this.records.get(draftId) ?? uploading;
      if (shouldRetry(typed)) {
        await this.queueForRetry(latest, typed);
      } else {
        await this.failDraft(latest, typed, this.now().toISOString());
      }
    }
  }

  private normalizeReceipt(result: CaptureUploadResult): {
    capture_id: string;
    round_id: string;
    round_number: number | null;
    submitted_at: string | null;
  } {
    const receipt = result.receipt;
    if (!receipt || typeof receipt.capture_id !== "string" || typeof receipt.round_id !== "string") {
      throw new CaptureApiError({
        code: "invalid_server_response",
        message: "The server returned an unexpected capture response.",
        status: null,
        retryable: false,
      });
    }
    return {
      capture_id: receipt.capture_id,
      round_id: receipt.round_id,
      round_number:
        typeof receipt.round_number === "number" && Number.isFinite(receipt.round_number)
          ? receipt.round_number
          : null,
      submitted_at: receipt.submitted_at ?? null,
    };
  }

  private async completeDraft(draftId: string, result: CaptureUploadResult): Promise<void> {
    const current = this.records.get(draftId);
    if (!current) return;
    const receipt = this.normalizeReceipt(result);
    const next: DesktopCaptureDraft = assertValidDesktopDraft({
      ...current,
      upload_state: "uploaded",
      updated_at: this.now().toISOString(),
      next_attempt_at: null,
      last_error: null,
      receipt,
      retry_count: 0,
    });
    this.records.set(draftId, next);
    await this.persist(next);
    this.emit();
  }

  private async queueForRetry(draft: DesktopCaptureDraft, error: CaptureApiError): Promise<void> {
    const now = this.now();
    const retryCount = Math.min(100, draft.retry_count + 1);
    const delay = nextBackoffMs(retryCount, {
      baseMs: this.baseBackoffMs,
      maxMs: this.maxBackoffMs,
      retryAfterMs: error.retryAfterMs,
    });
    const next: DesktopCaptureDraft = assertValidDesktopDraft({
      ...draft,
      upload_state: "queued",
      retry_count: retryCount,
      next_attempt_at: new Date(now.getTime() + delay).toISOString(),
      updated_at: now.toISOString(),
      last_error: makeStoredError({
        code: error.code,
        message: truncateText(error.message, MAX_DRAFT_LAST_ERROR_MESSAGE),
        status: error.status,
        retryable: true,
      }),
    });
    this.records.set(draft.draft_id, next);
    await this.persist(next);
    this.emit();
  }

  private async failDraft(
    draft: DesktopCaptureDraft,
    error: CaptureApiError,
    nowText: string,
  ): Promise<void> {
    const next: DesktopCaptureDraft = assertValidDesktopDraft({
      ...draft,
      upload_state: "failed",
      updated_at: nowText,
      next_attempt_at: null,
      last_error: makeStoredError({
        code: error.code,
        message: truncateText(error.message, MAX_DRAFT_LAST_ERROR_MESSAGE),
        status: error.status,
        retryable: false,
      }),
    });
    this.records.set(draft.draft_id, next);
    await this.persist(next);
    this.emit();
  }

  private scheduleRetry(): void {
    if (this.retryTimer) {
      clearTimeout(this.retryTimer);
      this.retryTimer = null;
    }
    if (!this.autoSchedule || this.disposed) return;
    if (!isCaptureContextUploadable(this.getContext())) return;
    const nowMs = this.now().getTime();
    let earliest: number | null = null;
    for (const draft of this.records.values()) {
      if (draft.upload_state !== "queued" || draft.next_attempt_at === null) continue;
      const due = Date.parse(draft.next_attempt_at);
      if (!Number.isFinite(due)) continue;
      if (due <= nowMs) {
        earliest = 0;
        break;
      }
      if (earliest === null || due - nowMs < earliest) earliest = due - nowMs;
    }
    if (earliest === null) return;
    const delay = Math.max(0, Math.min(earliest, this.maxBackoffMs));
    this.retryTimer = setTimeout(() => {
      this.retryTimer = null;
      if (!this.disposed && isCaptureContextUploadable(this.getContext())) {
        void this.flush();
      }
    }, delay);
  }

  /** Called by the UI when runtime connectivity/auth changes to wake queued uploads. */
  async onContextChanged(): Promise<void> {
    if (this.disposed) return;
    if (this.autoSchedule && isCaptureContextUploadable(this.getContext())) {
      await this.flush();
    } else {
      this.emit();
    }
  }

  draftError(draft: DesktopCaptureDraft): CaptureApiError | null {
    return draft.last_error ? errorFromDraftError(draft.last_error) : null;
  }

  dispose(): void {
    this.disposed = true;
    if (this.retryTimer) {
      clearTimeout(this.retryTimer);
      this.retryTimer = null;
    }
    this.listeners.clear();
  }
}

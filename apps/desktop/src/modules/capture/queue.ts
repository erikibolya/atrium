/**
 * Offline draft queue with persisted state, retry/backoff and idempotency-key reuse.
 *
 * Queue state lives inside each user-scoped draft record (upload_state, idempotency_key,
 * retry_count, next_attempt_at, last_error, receipt). Drafts survive restart and resume in the
 * same state; a draft interrupted in `uploading` is safely retried with the same idempotency
 * key. 401/403/404/409/413/415/422 fail fast with typed errors; network/429/5xx back off.
 */
import { stableStringify } from "@atrium/annotations";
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
import { importedCopy } from "./offline";
import type {
  CaptureApi,
  CaptureDraftError,
  CaptureDraftStorage,
  CaptureRuntimeContext,
  CaptureUploadRequest,
  CaptureUploadResult,
  DesktopCaptureDraft,
  SavedCaptureDraft,
  StudyRequest,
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
  canRetryStorage: boolean;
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
  onRecovery?: (draft: DesktopCaptureDraft, revision: string) => Promise<void>;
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

function storageError(error: unknown): CaptureApiError {
  const typed = toCaptureApiError(error);
  if (typed.code.startsWith("draft_") || typed.code === "account_changed" || typed.status === 401) return typed;
  return new CaptureApiError({ code: "storage_error", message: "Local draft storage failed." });
}

function busyError() {
  return new CaptureApiError({ code: "draft_busy", message: "This capture is already uploading." });
}

function revisionConflict(error: unknown) {
  return error instanceof CaptureApiError && (error.code === "draft_changed" || error.code === "draft_busy");
}

// An editor may adopt another window's receipt only for the same upload.
function sameUpload(a: DesktopCaptureDraft, b: DesktopCaptureDraft) {
  return a.idempotency_key === b.idempotency_key && a.created_at === b.created_at &&
    a.project_id === b.project_id && a.task_id === b.task_id && a.media_data_url === b.media_data_url &&
    a.summary === b.summary && a.page_title === b.page_title && a.url === b.url &&
    a.trace_json === b.trace_json && stableStringify(a.annotations) === stableStringify(b.annotations) &&
    stableStringify(a.media) === stableStringify(b.media) && stableStringify(a.viewport) === stableStringify(b.viewport);
}

type PendingWrite = { previous: SavedCaptureDraft; next: DesktopCaptureDraft };

export class CaptureQueue {
  private readonly storage: CaptureDraftStorage;
  private readonly api: CaptureApi;
  private readonly now: () => Date;
  private readonly getContext: () => CaptureRuntimeContext;
  private readonly baseBackoffMs: number;
  private readonly maxBackoffMs: number;
  private readonly autoSchedule: boolean;
  private readonly onChange?: (snapshot: CaptureQueueSnapshot) => void;
  private readonly onRecovery?: CaptureQueueOptions["onRecovery"];
  private readonly listeners = new Set<(snapshot: CaptureQueueSnapshot) => void>();
  private readonly records = new Map<string, SavedCaptureDraft>();
  // Serialize local writes, including the two sides of an upload, but never
  // hold the queue while waiting for HTTP. Other windows use the native CAS.
  private writes = Promise.resolve();
  private readonly problems = new Map<string, { error: CaptureApiError; retry: boolean; read: boolean }>();
  private readonly pending = new Map<string, PendingWrite>();
  private readonly studyConfirmations = new Map<string, StudyRequest>();
  private preparing: { id: string; interrupted: boolean } | null = null;
  private snapshot: CaptureQueueSnapshot = {
    drafts: [],
    loaded: false,
    flushing: false,
    storageError: null,
    canRetryStorage: false,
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
    const problems = [...this.problems.values()];
    this.snapshot = {
      drafts: sortDrafts(Array.from(this.records.values(), entry => entry.draft)),
      loaded: this.snapshot.loaded,
      flushing: this.flushPromise !== null,
      storageError: problems[0]?.error.code ?? null,
      canRetryStorage: problems.some(problem => problem.retry),
    };
    this.onChange?.(this.snapshot);
    for (const listener of this.listeners) listener(this.snapshot);
  }

  private write<T>(operation: () => Promise<T>): Promise<T> {
    const result = this.writes.then(operation);
    this.writes = result.then(() => undefined, () => undefined);
    return result;
  }

  private interrupt(id: string) {
    if (this.preparing?.id === id) this.preparing.interrupted = true;
  }

  private problem(id: string, error: unknown, retry = false, read = false) {
    const typed = storageError(error);
    this.problems.set(id, { error: typed, retry, read });
    this.emit();
    return typed;
  }

  errorFor(id: string) {
    return this.problems.get(id)?.error;
  }

  /** Loads persisted drafts; an active native upload always keeps its owner. */
  async init(): Promise<void> {
    this.disposed = false;
    if (this.snapshot.loaded) return;
    this.loadPromise ??= this.write(() => this.loadRecords());
    await this.loadPromise;
    if (!this.disposed && this.autoSchedule && isCaptureContextUploadable(this.getContext())) {
      void this.flush();
    }
  }

  private async loadRecords(): Promise<void> {
    try {
      const writes = afterRecoveryWrites();
      if (writes) await writes;
      const summaries = await this.storage.list();
      this.problems.delete("list");
      // Retry a failed restore even with a cached draft. Only an explicit
      // Restore can replace the editor's contents with another window's edit.
      const reads = new Set(summaries.map(item => item.draft_id));
      for (const [id, problem] of this.problems) {
        if (problem.read) reads.add(id);
      }
      for (const id of reads) {
        const cached = this.records.get(id);
        if (!cached || (this.problems.get(id)?.read && !this.pending.has(id))) {
          await this.loadOne(id, cached?.draft);
        }
      }
    } catch (error) {
      this.problem("list", error, true);
    }
    this.snapshot = { ...this.snapshot, loaded: true };
    this.emit();
  }

  private async loadOne(
    id: string, expected?: DesktopCaptureDraft, recover = true, current = () => true,
  ): Promise<void> {
    try {
      const saved = await this.storage.load(id);
      if (!current()) return;
      this.problems.delete(id);
      if (!saved) {
        this.records.delete(id);
        return;
      }
      const draft = assertValidDesktopDraft(redactDesktopDraft(saved.draft));
      if (draft.draft_id !== id) throw new Error("Invalid draft identity");
      if (expected && !sameUpload(draft, expected)) {
        this.problem(id, new CaptureApiError({ code: "draft_changed", message: "Draft changed in another window." }));
        return;
      }
      if (draft.idempotency_key.startsWith(RECOVERY_PREFIX)) {
        this.records.delete(id);
        if (draft.upload_state === "local" && !draft.receipt) await this.onRecovery?.(draft, saved.revision);
        return;
      }
      // Re-reading an unchanged transfer must retain the exact object that
      // its HTTP completion holds. The revision is unique across recreations.
      const existing = this.records.get(id);
      const entry = existing?.revision === saved.revision && existing.upload_active === saved.upload_active
        ? existing : { ...saved, draft };
      this.records.set(id, entry);
      if (recover && draft.upload_state === "uploading" && !saved.upload_active) {
        await this.settle(entry, {
          ...draft, upload_state: "queued", updated_at: this.now().toISOString(), last_error: null,
        });
      }
    } catch (error) {
      if (current()) this.problem(id, error, true, !this.pending.has(id));
    }
  }

  private async persist(
    draft: DesktopCaptureDraft, previous?: SavedCaptureDraft, retry = false,
  ): Promise<SavedCaptureDraft> {
    const clean = assertValidDesktopDraft(redactDesktopDraft(draft));
    const { media_data_url, ...metadata } = clean;
    try {
      const saved = await this.storage.save(
        previous?.draft.media_data_url === media_data_url ? metadata : clean,
        previous?.revision ?? null,
      );
      const entry = { draft: clean, revision: saved.revision, upload_active: saved.upload_active };
      this.records.set(clean.draft_id, entry);
      this.pending.delete(clean.draft_id);
      this.problems.delete(clean.draft_id);
      this.emit();
      return entry;
    } catch (error) {
      throw this.problem(clean.draft_id, error, retry);
    }
  }

  /** A failed status, receipt or cancellation write can be retried without another request. */
  private async settle(previous: SavedCaptureDraft, next: DesktopCaptureDraft) {
    const id = previous.draft.draft_id;
    if (this.records.get(id) !== previous) return;
    this.pending.set(id, { previous, next });
    try {
      await this.persist(next, previous, true);
    } catch (error) {
      if (!revisionConflict(error)) throw error;
      this.pending.delete(id);
      await this.loadOne(id, previous.draft, false);
      this.emit();
    }
  }

  /** A fresh editor creates a new local record. Editing always uses editDraft. */
  saveLocal(draft: DesktopCaptureDraft): Promise<DesktopCaptureDraft> {
    return this.write(async () => (await this.persist(draft)).draft);
  }

  /** Saves and queues a draft for upload; submits immediately when online + signed in. */
  async enqueue(draft: DesktopCaptureDraft, current = () => true): Promise<DesktopCaptureDraft> {
    const previous = this.records.get(draft.draft_id);
    const saved = await this.write(async () => {
      if (!current()) return null;
      if (this.records.get(draft.draft_id) !== previous || previous?.draft.upload_state === "uploading") {
        throw busyError();
      }
      if (previous?.draft.upload_state === "uploaded" || draft.receipt) throw busyError();
      const entry = await this.persist({
        ...draft, updated_at: this.now().toISOString(), upload_state: "queued",
        retry_count: 0, next_attempt_at: null, last_error: null,
      }, previous);
      if (!current()) {
        await this.settle(entry, { ...entry.draft, upload_state: "local" });
        return null;
      }
      return entry;
    });
    if (!saved) return draft;
    if (this.autoSchedule && isCaptureContextUploadable(this.getContext())) {
      void this.flush();
    }
    return saved.draft;
  }

  /** Retries one draft now (clears backoff/error); uploads when context allows. */
  async retry(draftId: string): Promise<void> {
    await this.write(async () => {
      const existing = this.records.get(draftId);
      if (!existing || ["uploaded", "uploading"].includes(existing.draft.upload_state)) return;
      await this.persist({
        ...existing.draft, upload_state: "queued", retry_count: 0, next_attempt_at: null,
        last_error: null, updated_at: this.now().toISOString(),
      }, existing);
    });
    if (this.autoSchedule && isCaptureContextUploadable(this.getContext())) {
      await this.flush();
    }
  }

  /** Cancels a pending/failed upload and keeps the draft local. */
  async cancel(draftId: string): Promise<void> {
    this.interrupt(draftId);
    await this.write(async () => {
      const existing = this.records.get(draftId);
      if (!existing || !["queued", "failed"].includes(existing.draft.upload_state)) return;
      await this.settle(existing, {
        ...existing.draft, upload_state: "local", retry_count: 0, next_attempt_at: null,
        last_error: null, updated_at: this.now().toISOString(),
      });
    });
  }

  /** Deletes a local draft (queued upload stops). */
  async deleteDraft(draftId: string): Promise<void> {
    this.interrupt(draftId);
    await this.write(async () => {
      const current = this.records.get(draftId);
      if (!current) return;
      try {
        await this.storage.delete(draftId, current.revision);
      } catch (error) {
        throw this.problem(draftId, error);
      }
      this.records.delete(draftId);
      this.pending.delete(draftId);
      this.studyConfirmations.delete(draftId);
      this.problems.delete(draftId);
      this.emit();
    });
  }

  /** Only a saved receipt may start a study. The native write checks the
   * revision even when two editors still show the same upload. */
  beginStudy(draft: DesktopCaptureDraft, replaceExpired: boolean): Promise<StudyRequest> {
    return this.write(async () => {
      const id = draft.draft_id;
      const entry = this.records.get(id);
      if (entry?.draft !== draft || draft.upload_state !== "uploaded" || !draft.receipt ||
          this.studyConfirmations.has(id)) {
        throw new CaptureApiError({ code: "draft_changed", message: "Restore the uploaded draft." });
      }
      const request = await this.storage.studyRequest(id, draft.receipt.capture_id, entry.revision,
        { kind: replaceExpired ? "replace_expired" : "begin" });
      this.records.set(id, { ...entry, revision: request.revision });
      return request;
    });
  }

  confirmStudy(id: string, request: StudyRequest) {
    return this.write(() => this.finishStudy(id, request));
  }

  // The HTTP result is already available. A failed disk write must keep the
  // link visible and retry only the local acknowledgement.
  private async finishStudy(id: string, request: StudyRequest): Promise<void> {
    const entry = this.records.get(id);
    if (entry?.revision !== request.revision || !entry.draft.receipt) {
      this.studyConfirmations.delete(id);
      return;
    }
    try {
      const saved = await this.storage.studyRequest(id, entry.draft.receipt.capture_id,
        request.revision, { kind: "confirm", request_id: request.request_id });
      this.records.set(id, { ...entry, revision: saved.revision });
      this.studyConfirmations.delete(id);
      this.problems.delete(id);
      this.emit();
    } catch (error) {
      const stale = toCaptureApiError(error).code === "draft_changed";
      if (stale) this.studyConfirmations.delete(id);
      else this.studyConfirmations.set(id, request);
      this.problem(id, new CaptureApiError({
        code: stale ? "draft_study_changed" : "draft_study_pending",
        message: "Study confirmation could not be saved.",
      }), !stale);
    }
  }

  /** Applies edits via draft immutability rules (forking uploaded drafts). */
  async editDraft(
    draftId: string,
    patch: DraftEditPatch,
  ): Promise<{ draft: DesktopCaptureDraft; forked: boolean }> {
    this.interrupt(draftId);
    return this.write(async () => {
      const existing = this.records.get(draftId);
      if (!existing) throw new CaptureApiError({ code: "draft_not_found", message: "Draft not found." });
      const result = applyDraftEdits(existing.draft, patch, this.now());
      const stored = await this.persist(result.draft, result.forked ? undefined : existing);
      return { draft: stored.draft, forked: result.forked };
    });
  }

  /** Stage independent local copies. Only remove our own revisions on failure. */
  async upsertMany(drafts: readonly DesktopCaptureDraft[]): Promise<void> {
    const copies = drafts.map(draft => importedCopy(draft, this.now()));
    return this.write(async () => {
      const created: SavedCaptureDraft[] = [];
      try {
        for (const draft of copies) {
          const { revision, upload_active } = await this.storage.save(draft, null);
          created.push({ draft, revision, upload_active });
        }
      } catch (error) {
        let incomplete = false;
        for (const entry of created) {
          try {
            await this.storage.delete(entry.draft.draft_id, entry.revision);
          } catch {
            incomplete = true;
            await this.loadOne(entry.draft.draft_id);
          }
        }
        this.emit();
        if (incomplete) throw new CaptureApiError({ code: "draft_import_partial", message: "Partial import." });
        throw storageError(error);
      }
      for (const entry of created) this.records.set(entry.draft.draft_id, entry);
      this.emit();
    });
  }

  private buildRequest(draft: DesktopCaptureDraft): Omit<CaptureUploadRequest, "revision"> {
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
      draft_id: draft.draft_id,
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
    if (this.disposed) return;
    if (this.flushPromise) return this.flushPromise;
    this.flushPromise = Promise.resolve().then(async () => {
      if (!this.snapshot.loaded) {
        await this.init();
      }
      await this.flushInternal();
    }).finally(() => {
      this.flushPromise = null;
      this.scheduleRetry();
      this.emit();
    });
    this.emit();
    return this.flushPromise;
  }

  /** Reconcile uploads owned by other windows without repeatedly loading media. */
  private async refreshUploads(): Promise<void> {
    const active = [...this.records.values()].filter(item =>
      item.draft.upload_state === "uploading" && !this.pending.has(item.draft.draft_id));
    if (!active.length) return;
    const summaries = await this.storage.list();
    for (const entry of active) {
      const current = summaries.find(item => item.draft_id === entry.draft.draft_id);
      if (current?.revision === entry.revision && current.upload_active) continue;
      await this.loadOne(entry.draft.draft_id, entry.draft);
    }
    this.emit();
  }

  async retryStorage(): Promise<void> {
    await this.write(async () => {
      for (const [id, request] of this.studyConfirmations) await this.finishStudy(id, request);
      await this.loadRecords();
    });
    await this.flush();
  }

  private async flushInternal(): Promise<void> {
    const attempted = new Set<string>();
    await this.write(async () => {
      for (const { previous, next } of [...this.pending.values()]) {
        try {
          await this.settle(previous, next);
        } catch {
          attempted.add(previous.draft.draft_id);
        }
      }
      try {
        await this.refreshUploads();
      } catch (error) {
        this.problem("list", error, true);
      }
    });
    for (;;) {
      if (this.disposed) return;
      if (!isCaptureContextUploadable(this.getContext())) return;
      const nowMs = this.now().getTime();
      const candidate = this.snapshot.drafts.find((draft) => {
        if (draft.upload_state !== "queued") return false;
        if (this.pending.has(draft.draft_id)) return false;
        if (attempted.has(draft.draft_id)) return false;
        const problem = this.problems.get(draft.draft_id);
        if (problem && (!problem.retry || problem.read)) return false;
        if (draft.next_attempt_at === null) return true;
        const due = Date.parse(draft.next_attempt_at);
        return !Number.isFinite(due) || due <= nowMs;
      });
      if (!candidate) break;
      attempted.add(candidate.draft_id);
      try {
        await this.processDraft(candidate);
      } catch (error) {
        if (!this.errorFor(candidate.draft_id)) this.problem(candidate.draft_id, error, true);
      }
    }
  }

  private async processDraft(draft: DesktopCaptureDraft): Promise<void> {
    const id = draft.draft_id;
    const marker = { id, interrupted: false };
    this.preparing = marker;
    const allowed = () => !marker.interrupted && !this.disposed && isCaptureContextUploadable(this.getContext());
    let flight: { entry: SavedCaptureDraft; response: Promise<DesktopCaptureDraft> } | undefined;
    try {
      flight = await this.write(async () => {
        const current = this.records.get(id);
        if (!allowed() || current?.draft !== draft || this.pending.has(id) || this.problems.get(id)?.retry === false) return;
        let parts: Omit<CaptureUploadRequest, "revision">;
        try {
          parts = this.buildRequest(draft);
        } catch (error) {
          await this.settle(current, this.failed(draft, toCaptureApiError(error)));
          return;
        }
        let entry: SavedCaptureDraft;
        try {
          entry = await this.persist({
            ...draft, upload_state: "uploading", updated_at: this.now().toISOString(),
          }, current, true);
        } catch (error) {
          if (!revisionConflict(error)) throw error;
          // The other window may have finished, cancelled or deleted it already.
          await this.loadOne(id, draft);
          this.emit();
          return;
        }
        if (!allowed()) {
          // A user interruption withdraws consent. Even if restoring the
          // marker fails, retry only this local write, never the old send.
          await this.settle(entry, marker.interrupted
            ? { ...draft, upload_state: "local", retry_count: 0, next_attempt_at: null, last_error: null }
            : draft);
          return;
        }
        this.preparing = null;
        const response = this.send(entry.draft, { ...parts, revision: entry.revision });
        return { entry, response };
      });
    } finally {
      this.preparing = null;
    }
    if (!flight) return;
    const { entry, response } = flight;
    const next = await response;
    await this.write(() => this.settle(entry, next));
  }

  private async send(draft: DesktopCaptureDraft, request: CaptureUploadRequest): Promise<DesktopCaptureDraft> {
    try {
      const result = await this.api.uploadCapture(request);
      return assertValidDesktopDraft({
        ...draft, upload_state: "uploaded", updated_at: this.now().toISOString(),
        next_attempt_at: null, last_error: null, receipt: this.normalizeReceipt(result), retry_count: 0,
      });
    } catch (error) {
      return this.failed(draft, toCaptureApiError(error));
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

  private failed(draft: DesktopCaptureDraft, error: CaptureApiError): DesktopCaptureDraft {
    const now = this.now();
    const retry = shouldRetry(error);
    const retryCount = retry ? Math.min(100, draft.retry_count + 1) : draft.retry_count;
    const delay = nextBackoffMs(retryCount, {
      baseMs: this.baseBackoffMs,
      maxMs: this.maxBackoffMs,
      retryAfterMs: error.retryAfterMs,
    });
    return assertValidDesktopDraft({
      ...draft,
      upload_state: retry ? "queued" : "failed",
      retry_count: retryCount,
      next_attempt_at: retry ? new Date(now.getTime() + delay).toISOString() : null,
      updated_at: now.toISOString(),
      last_error: makeStoredError({
        code: error.code,
        message: truncateText(error.message, MAX_DRAFT_LAST_ERROR_MESSAGE),
        status: error.status,
        retryable: retry,
      }),
    });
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
    for (const { draft } of this.records.values()) {
      if (this.problems.has(draft.draft_id)) continue;
      if (draft.upload_state === "uploading") {
        earliest = Math.min(earliest ?? 3000, 3000);
        continue;
      }
      if (draft.upload_state !== "queued") continue;
      const due = draft.next_attempt_at === null ? nowMs : Date.parse(draft.next_attempt_at);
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

  async reloadDraft(id: string, current = () => true): Promise<DesktopCaptureDraft | null> {
    return this.write(async () => {
      const pending = this.pending.get(id);
      if (pending) await this.settle(pending.previous, pending.next);
      const study = this.studyConfirmations.get(id);
      if (study) {
        await this.finishStudy(id, study);
        if (this.studyConfirmations.has(id)) throw this.errorFor(id);
      }
      if (!current()) return null;
      await this.loadOne(id, undefined, true, current);
      if (!current()) return null;
      this.emit();
      const error = this.errorFor(id);
      if (error) throw error;
      return this.records.get(id)?.draft ?? null;
    });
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

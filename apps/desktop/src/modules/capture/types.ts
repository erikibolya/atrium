/**
 * Atrium Capture desktop module types (P5-05).
 *
 * Wire types reuse `@atrium/annotations` schema v1 (docs/CONTRACTS.md §8). Local-only desktop
 * drafts carry queue state and captured evidence; they are never submitted verbatim. Tokens and
 * credentials never appear in any type in this module — uploads go through the P6-01 keyring
 * proxy / Rust capture commands.
 */
import type { Annotation, AnnotationStyle, Point, Viewport } from "@atrium/annotations";

export type CaptureLocale = "en" | "cs";

export type CaptureAuthStatus =
  | "loading"
  | "authenticated"
  | "signed_out"
  | "offline"
  | "keyring_unavailable"
  | "unconfigured";

export type CaptureConnectionStatus = "online" | "offline" | "reconnecting" | "unknown";

export interface CaptureProjectOption {
  id: string;
  name: string;
  slug?: string;
  archived?: boolean;
}

export interface CaptureTaskOption {
  id: string;
  title: string;
  status?: string;
}

/** Injectable shell runtime context. No token or credential field is allowed here. */
export interface CaptureRuntimeContext {
  authStatus: CaptureAuthStatus;
  connection: CaptureConnectionStatus;
  profileId?: string | null;
  profileName?: string;
  serverUrl?: string;
  keyring?: string;
  projects: readonly CaptureProjectOption[];
  activeProjectId?: string | null;
  projectLoadError?: string | null;
}

export type CaptureMode = "screen" | "window" | "region";

export interface CaptureRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface NormalizedRegion {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface CaptureDisplaySource {
  id: string;
  kind: "screen" | "window";
  title: string;
  bounds: CaptureRect;
  scale_factor: number;
  primary: boolean;
  preview_data_url?: string | null;
}

export interface CaptureVideoCapabilities {
  available: boolean;
  source_picker?: "windows";
  max_duration_ms: number;
  max_width: number;
  max_height: number;
  max_fps: number;
  max_bytes: number;
}

export interface CaptureCapabilities {
  screenshots: boolean;
  regions: boolean;
  windows: boolean;
  video: CaptureVideoCapabilities;
  backend: string;
  platform: string;
  unavailable_reason?: string | null;
}

export interface CaptureSnapshotRequest {
  mode: CaptureMode;
  source_id?: string | null;
  region?: NormalizedRegion | null;
}

export interface CaptureSnapshot {
  id: string;
  mode: CaptureMode;
  source_id: string | null;
  source_name: string;
  mime: "image/png";
  /** Natural media width in pixels. */
  width: number;
  /** Natural media height in pixels. */
  height: number;
  /** Logical/CSS viewport width reported by the capture backend. */
  logical_width: number;
  logical_height: number;
  scale_factor: number;
  size_bytes: number;
  image_data_url: string;
  captured_at: string;
}

export interface CaptureThumbnailRequest {
  source_id: string;
}

export interface CaptureThumbnail {
  source_id: string;
  source_name: string;
  kind: "screen" | "window";
  mime: "image/png";
  width: number;
  height: number;
  size_bytes: number;
  image_data_url: string;
  captured_at: string;
}

export type CaptureNavigationLock = "recording" | "media" | null;

export interface CaptureVideoStartRequest {
  source_id: string;
  /** Explicit user consent is mandatory before recording starts. */
  consent: true;
  max_duration_ms?: number;
  width?: number;
  height?: number;
  fps?: number;
}

/** Kept in memory by the initiating window. Native time excludes the picker
 * but includes the wait for the first frame after screen sharing starts. */
export interface CaptureVideoSession {
  recordingId: string;
  remainingMs: number | null;
}

export interface CaptureVideoResult {
  mime: "video/webm" | "video/mp4";
  width: number;
  height: number;
  duration_ms: number;
  fps: number;
  frame_count: number | null;
  size_bytes: number;
  media_data_url: string;
}

export interface HotkeyStatus {
  supported: boolean;
  accelerator: string | null;
  backend: string;
  error: string | null;
}

export interface CaptureHotkey {
  status(): Promise<HotkeyStatus>;
  register(): Promise<HotkeyStatus>;
  unregister(): Promise<HotkeyStatus>;
}

/** Injectable capture provider abstraction (Tauri Rust commands or test fake). */
export interface CaptureProvider {
  hotkey?: CaptureHotkey;
  capabilities(): Promise<CaptureCapabilities>;
  listSources(): Promise<CaptureDisplaySource[]>;
  captureSnapshot(request: CaptureSnapshotRequest): Promise<CaptureSnapshot>;
  captureThumbnail(request: CaptureThumbnailRequest): Promise<CaptureThumbnail>;
  /** The session ID is local to the initiating window and never saved in a draft. */
  startVideo(request: CaptureVideoStartRequest): Promise<CaptureVideoSession>;
  /** Read-only check for the native duration limit or a revoked screen share. */
  videoFinished?(recordingId: string): Promise<boolean>;
  stopVideo(recordingId: string): Promise<CaptureVideoResult>;
  /** A leaving page has no controls left to retry an unconfirmed discard. */
  cancelVideo(recordingId: string, options?: { abandon: true }): Promise<void>;
}

export type DesktopDraftKind = "screenshot" | "video";
export type DesktopDraftMime = "image/png" | "video/webm" | "video/mp4";
export type DesktopDraftUploadState = "local" | "queued" | "uploading" | "uploaded" | "failed";

export interface DesktopDraftMedia {
  mime: DesktopDraftMime;
  size_bytes: number;
  width: number;
  height: number;
  duration_ms: number | null;
  fps: number | null;
  frame_count: number | null;
}

export interface CaptureReceipt {
  capture_id: string;
  round_id: string;
  round_number: number | null;
  submitted_at: string | null;
}

export interface CaptureDraftError {
  code: string;
  message: string;
  status: number | null;
  retryable: boolean;
}

/** Local, user-scoped desktop capture draft (schema version 1). */
export interface DesktopCaptureDraft {
  schema_version: 1;
  draft_id: string;
  created_at: string;
  updated_at: string;
  kind: DesktopDraftKind;
  source: "desktop";
  project_id: string | null;
  task_id: string | null;
  url: string;
  page_title: string;
  viewport: Viewport;
  media: DesktopDraftMedia;
  annotations: Annotation[];
  summary: string;
  capture_mode: CaptureMode;
  capture_source_id: string | null;
  capture_source_name: string;
  /** PNG/video data URL kept client-side and uploaded as the media part. */
  media_data_url: string;
  /** Optional scrubbed trace JSON v1 text attached as a multipart trace part. */
  trace_json: string | null;
  upload_state: DesktopDraftUploadState;
  idempotency_key: string;
  retry_count: number;
  next_attempt_at: string | null;
  last_error: CaptureDraftError | null;
  receipt: CaptureReceipt | null;
}

/** Exportable evidence-only view of a draft (no queue state, profile or token data). */
export interface DesktopDraftEvidence {
  schema_version: 1;
  draft_id: string;
  created_at: string;
  updated_at: string;
  kind: DesktopDraftKind;
  source: "desktop";
  project_id: string | null;
  task_id: string | null;
  url: string;
  page_title: string;
  viewport: Viewport;
  media: DesktopDraftMedia;
  annotations: Annotation[];
  summary: string;
  capture_mode: CaptureMode;
  capture_source_id: string | null;
  capture_source_name: string;
  media_data_url: string;
  trace_json: string | null;
}

export interface CaptureDraftIssue {
  path: string;
  code: "required" | "invalid_format" | "invalid_enum" | "out_of_range" | "too_long" | "unknown_field" | "invalid_coordinate";
  message: string;
}

export type CaptureDraftValidation =
  | { ok: true; value: DesktopCaptureDraft }
  | { ok: false; issues: CaptureDraftIssue[] };

/** Revision and upload ownership belong to local storage only. */
export interface SavedCaptureDraft {
  draft: DesktopCaptureDraft;
  revision: string;
  upload_active: boolean;
}

export type CaptureDraftSummary = Omit<SavedCaptureDraft, "draft"> &
  Pick<DesktopCaptureDraft, "draft_id" | "project_id" | "upload_state">;
export type DraftWrite = Omit<DesktopCaptureDraft, "media_data_url"> & { media_data_url?: string };

export type StudyOperation =
  | { kind: "begin" | "replace_expired" }
  | { kind: "confirm"; request_id: string };

export interface StudyRequest {
  revision: string;
  request_id: string;
}

export interface CaptureDraftStorage {
  list(): Promise<CaptureDraftSummary[]>;
  load(draftId: string): Promise<SavedCaptureDraft | null>;
  /** Omit media bytes for a metadata-only update. Null revision means create-only. */
  save(draft: DraftWrite, expectedRevision: string | null): Promise<CaptureDraftSummary>;
  /** Private replay state. The uploaded evidence and its receipt stay immutable. */
  studyRequest(draftId: string, captureId: string, expectedRevision: string, operation: StudyOperation): Promise<StudyRequest>;
  delete(draftId: string, expectedRevision: string): Promise<void>;
}

export interface CaptureUploadMetadataMedia {
  width: number;
  height: number;
  duration_ms?: number;
  fps?: number;
  frame_count?: number;
}

/** Strict P5-02 `CaptureUploadMetadata` multipart `metadata` JSON part. */
export interface CaptureUploadMetadata {
  schema_version: 1;
  kind: "screenshot" | "video" | "trace";
  source: "desktop";
  url?: string;
  page_title?: string;
  viewport: Viewport;
  media: CaptureUploadMetadataMedia;
  annotations: Annotation[];
  summary?: string;
  task_id?: string;
  round_kind?: "intake" | "revision";
  source_client?: string;
}

export interface CaptureUploadRequest {
  draft_id: string;
  revision: string;
  project_id: string;
  task_id: string | null;
  idempotency_key: string;
  metadata: CaptureUploadMetadata;
  media: { mime: string; base64: string; filename?: string };
  trace?: { mime: "application/json"; base64: string; filename?: string };
}

export interface CaptureUploadResult {
  receipt: CaptureReceipt;
}

export interface ApprovedDraft { turn_id: string; documentation: string; acceptance_criteria: string }
export interface CaptureQuestion { request_id: string; question: string; draft: boolean }
export interface CaptureTurn extends Partial<ApprovedDraft> {
  turn_id: string; question: string; draft: boolean; answer?: string;
  status: "queued" | "running" | "completed" | "cancelled" | "unsupported_image" | "budget" | "unavailable" | "invalid_reply";
}
export interface Conversation { project_id: string; capture_id: string; turns: CaptureTurn[] }
export interface CreateTaskFromCaptureInput {
  approved_draft?: ApprovedDraft;
  title: string;
  description?: string;
  /** Design studies are created through the Studio auto-generation API, never as tasks. */
  kind?: "visual_task" | "implementation" | "audit";
  priority?: number;
  acceptance_criteria?: string;
  retry_guidance?: string;
  role_key?: string;
  round_id?: string;
  queue?: boolean;
}

export interface AttachCaptureInput {
  task_id: string;
  kind?: "intake" | "revision";
  summary?: string;
}

export interface CaptureTaskReceipt {
  held?: boolean;
  capture_id: string;
  task_id: string;
  task_title: string | null;
  round_id: string | null;
  link_kind: "created_task" | "attached" | null;
}

export interface CaptureApi {
  preview?: import("./preview").ReadPreview;
  conversation?(projectId: string, captureId: string, request?: CaptureQuestion): Promise<Conversation>;
  uploadCapture(request: CaptureUploadRequest): Promise<CaptureUploadResult>;
  createTaskFromCapture(input: {
    project_id: string;
    capture_id: string;
    idempotency_key: string;
    request: CreateTaskFromCaptureInput;
  }): Promise<CaptureTaskReceipt>;
  attachCapture(input: {
    project_id: string;
    capture_id: string;
    idempotency_key: string;
    request: AttachCaptureInput;
  }): Promise<CaptureTaskReceipt>;
  /**
   * Optional shell-provided bridge to the Studio auto-start generation API. When absent,
   * `CaptureModule` uses its `createDesignStudy` prop (the shell passes both).
   */
  createDesignStudy?: CaptureCreateDesignStudy;
}

/** Request passed to the shell's Studio auto-start generation API from a capture receipt. */
export interface CaptureCreateDesignStudyRequest {
  kind: DesktopCaptureDraft["kind"];
  project_id: string;
  capture_id: string;
  round_id: string | null;
  title: string;
  brief: string;
  idempotency_key: string;
}

/** Created Studio study summary returned after automatic generation has been queued. */
export interface CaptureDesignStudyResult {
  project_id: string;
  study_id: string;
  title: string;
  state: string;
  status?: string;
  revision?: number;
  generation_started: boolean;
  /** `atrium://open?window=studio&project_id=...&study_id=...` deep link target. */
  deep_link: string;
}

export type CaptureCreateDesignStudy = (
  request: CaptureCreateDesignStudyRequest,
) => Promise<CaptureDesignStudyResult>;

export interface CaptureDesignStudyTarget {
  projectId: string;
  studyId: string;
}

export interface CaptureApiErrorPayload {
  code: string;
  message: string;
  status?: number | null;
  retryable?: boolean;
  request_id?: string | null;
  retry_after_ms?: number | null;
  recording_ended?: boolean;
  details?: unknown;
}

/** Annotation tool identifiers used by the editor rail. */
export type CaptureTool = "select" | "rectangle" | "ellipse" | "arrow" | "freehand" | "pin";

export interface CaptureAnnotationDraftInput {
  style: AnnotationStyle;
  tool: Exclude<CaptureTool, "select">;
  start: Point;
  end: Point;
  points?: readonly Point[];
  note?: string;
  id?: string;
  kind?: DesktopDraftKind;
  durationMs?: number | null;
  time?: Annotation["time"];
}

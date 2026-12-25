/**
 * Wire types for Atrium capture / annotation schema v1 (docs/CONTRACTS.md §8).
 * Field names are snake_case because these are wire DTOs; local helper types in geometry.ts /
 * render-plan.ts use camelCase.
 */
import type {
  ACTOR_KINDS,
  ARTIFACT_KINDS,
  CAPTURE_KINDS,
  CAPTURE_SCHEMA_VERSION,
  CAPTURE_SOURCES,
  DRAFT_SCHEMA_VERSION,
  DRAFT_UPLOAD_STATES,
  ROUND_KINDS,
  ROUND_SCHEMA_VERSION,
  SHAPE_TYPES,
} from "./constants.js";

export type ShapeType = (typeof SHAPE_TYPES)[number];
export type CaptureKind = (typeof CAPTURE_KINDS)[number];
export type CaptureSource = (typeof CAPTURE_SOURCES)[number];
export type RoundKind = (typeof ROUND_KINDS)[number];
export type ActorKind = (typeof ACTOR_KINDS)[number];
export type ArtifactKind = (typeof ARTIFACT_KINDS)[number];
export type DraftUploadState = (typeof DRAFT_UPLOAD_STATES)[number];

/** Normalized point in [0,1] (origin top-left, x right, y down). */
export interface Point {
  x: number;
  y: number;
}

/** Normalized rectangle in [0,1]. */
export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface AnnotationStyle {
  /** `#RRGGBB` hex color. */
  color: string;
  /** Fraction of min(media.width, media.height); resolution independent. */
  stroke_width: number;
  /** 0..1 */
  opacity: number;
}

/** Video marker timecode: integer milliseconds from media start. */
export interface VideoMarkerTime {
  at_ms: number;
}

/** Video range timecode: integer milliseconds from media start, 0 <= start_ms < end_ms. */
export interface VideoRangeTime {
  start_ms: number;
  end_ms: number;
}

export type VideoTime = VideoMarkerTime | VideoRangeTime;

export interface ActorRef {
  kind: ActorKind;
  id: string;
}

export interface AnnotationBase {
  id: string;
  style: AnnotationStyle;
  /** Required for video annotations; optional marker/range for other capture kinds. */
  time?: VideoTime;
  /** Plain text shown in the side panel (never burned into the canvas, never HTML). Max 4000. */
  note?: string;
  /** Present only on server-persisted rows. */
  author?: ActorRef;
  /** RFC 3339 UTC with millisecond precision; present only on server-persisted rows. */
  created_at?: string;
}

export interface RectangleAnnotation extends AnnotationBase {
  type: "rectangle";
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface EllipseAnnotation extends AnnotationBase {
  type: "ellipse";
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ArrowAnnotation extends AnnotationBase {
  type: "arrow";
  from: Point;
  to: Point;
}

export interface FreehandAnnotation extends AnnotationBase {
  type: "freehand";
  points: Point[];
  closed: boolean;
}

export interface PinAnnotation extends AnnotationBase {
  type: "pin";
  x: number;
  y: number;
  number: number;
}

export type Annotation =
  | RectangleAnnotation
  | EllipseAnnotation
  | ArrowAnnotation
  | FreehandAnnotation
  | PinAnnotation;

export interface Viewport {
  /** CSS pixels of the captured page viewport. */
  width: number;
  height: number;
  device_scale_factor: number;
  scroll_x: number;
  scroll_y: number;
}

export interface MediaMetadata {
  artifact_id: string;
  sha256: string;
  mime: string;
  size_bytes: number;
  /** Natural pixel dimensions (after orientation and device-pixel-ratio accounting). */
  width: number;
  height: number;
  /** Required positive integer for video captures; otherwise null. */
  duration_ms: number | null;
  fps: number | null;
  frame_count: number | null;
}

export interface VisualCapture {
  schema_version: typeof CAPTURE_SCHEMA_VERSION;
  id: string;
  project_id: string;
  task_id: string | null;
  run_id: string | null;
  round_id: string;
  kind: CaptureKind;
  source: CaptureSource;
  created_at: string;
  created_by: ActorRef;
  url: string;
  page_title: string;
  viewport: Viewport;
  media: MediaMetadata;
  annotations: Annotation[];
  trace_artifact_id: string | null;
  summary?: string;
}

export interface ArtifactRef {
  kind: ArtifactKind;
  artifact_id: string;
  sha256: string;
}

export interface VisualRound {
  schema_version: typeof ROUND_SCHEMA_VERSION;
  id: string;
  project_id: string;
  task_id: string | null;
  run_id: string | null;
  capture_id: string;
  kind: RoundKind;
  round_number: number;
  previous_round_id: string | null;
  created_at: string;
  created_by: ActorRef;
  summary?: string;
  artifacts: ArtifactRef[];
}

/**
 * Client-local offline draft shape (shared by extension and desktop capture before upload).
 * Never submitted as-is: `image_data_url` is uploaded as the media artifact, and
 * `draftToCapture()` materializes the wire VisualCapture once artifact metadata exists.
 * v1 drafts are screenshot-only; video drafts (duration/timecodes) arrive with P5-04.
 */
export interface DraftMedia {
  mime: "image/png";
  size_bytes: number;
  width: number;
  height: number;
}

export interface CaptureDraft {
  schema_version: typeof DRAFT_SCHEMA_VERSION;
  draft_id: string;
  created_at: string;
  updated_at: string;
  kind: "screenshot";
  source: "extension";
  project_id: string | null;
  task_id: string | null;
  url: string;
  page_title: string;
  viewport: Viewport;
  media: DraftMedia;
  annotations: Annotation[];
  summary: string;
  /** PNG data URL kept client-side only. */
  image_data_url: string;
  upload_state: DraftUploadState;
  last_error?: string;
}

export type ValidationIssueCode =
  | "required"
  | "invalid_format"
  | "invalid_coordinate"
  | "out_of_range"
  | "invalid_enum"
  | "too_long"
  | "unknown_field";

export interface ValidationIssue {
  location: "body";
  /** RFC 6901 JSON Pointer relative to the body (`""` for the root). */
  path: string;
  code: ValidationIssueCode;
  message: string;
}

export type ValidationResult<T> =
  | { ok: true; value: T; issues?: undefined }
  | { ok: false; issues: ValidationIssue[]; value?: undefined };

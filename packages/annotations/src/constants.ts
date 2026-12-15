/** Atrium capture/annotation schema v1 constants (docs/CONTRACTS.md §8). */

export const CAPTURE_SCHEMA_VERSION = 1 as const;
export const ROUND_SCHEMA_VERSION = 1 as const;
export const DRAFT_SCHEMA_VERSION = 1 as const;

/**
 * Stable `$id` of the capture/annotation schema v1 exported by `crates/atrium-contracts`
 * (`docs/api/capture.v1.schema.json`). Keep in sync if the export pipeline changes the id.
 */
export const CAPTURE_SCHEMA_ID = "https://contracts.atrium.local/schemas/v1/capture.v1.schema.json";

export const SHAPE_TYPES = ["rectangle", "ellipse", "arrow", "freehand", "pin"] as const;
export const CAPTURE_KINDS = ["screenshot", "video", "trace"] as const;
export const CAPTURE_SOURCES = ["extension", "desktop", "agent_proof"] as const;
export const ROUND_KINDS = ["intake", "proof", "revision"] as const;
export const ACTOR_KINDS = ["user", "agent", "worker", "system"] as const;
export const ARTIFACT_KINDS = [
  "annotated_png",
  "screenshot",
  "video",
  "contact_sheet",
  "trace",
  "manifest",
] as const;
export const DRAFT_UPLOAD_STATES = ["local", "failed"] as const;

export const MAX_NOTE_LENGTH = 4000;
export const MAX_SUMMARY_LENGTH = 4000;
export const MAX_FREEHAND_POINTS = 4096;
export const MAX_ANNOTATIONS_PER_CAPTURE = 200;
export const MAX_ROUND_ARTIFACTS = 100;
export const MAX_URL_LENGTH = 2048;
export const MAX_PAGE_TITLE_LENGTH = 1024;
export const MAX_AUTHOR_ID_LENGTH = 128;
export const MAX_LAST_ERROR_LENGTH = 500;

/** Style.stroke_width is a fraction of min(media.width, media.height); 0 < w <= 1. */
export const MIN_STROKE_WIDTH_EXCLUSIVE = 0;
export const MAX_STROKE_WIDTH = 1;

/** Tolerance used by coordinate bounds checks to absorb float addition noise. */
export const COORDINATE_EPSILON = 1e-9;

export const HEX_COLOR_PATTERN = /^#[0-9a-fA-F]{6}$/;
export const UUID_V7_PATTERN =
  /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
export const SHA256_PATTERN = /^sha256:[0-9a-f]{64}$/;
export const RFC3339_MS_UTC_PATTERN = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$/;
export const MIME_TYPE_PATTERN = /^[a-z0-9][a-z0-9!#$&^_.+-]{0,63}\/[a-z0-9][a-z0-9!#$&^_.+-]{0,63}$/;

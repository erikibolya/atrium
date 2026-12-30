// Redline sanitized session export -> Atrium import payload converter.
// Supported source schema: atrium.legacy.redline.export.v1 (see docs/cutover/LEGACY_IMPORT.md).

import {
  ID_NAMESPACE,
  compareStrings,
  isPlainObject,
  normalizeTimestamp,
  slugify,
  deduplicateSlug,
  isValidSlug,
  clamp,
} from "./util.mjs";
import {
  checkRecordFields,
  normalizeEnum,
  optionalArray,
  optionalInteger,
  optionalNumber,
  optionalString,
  rejectUnknownTopLevel,
  requireArray,
  requireObject,
  requireString,
  validateLegacyId,
  validateSchema,
} from "./validate.mjs";
import { createContext, sortErrors, sortWarnings, LIMITS } from "./context.mjs";
import { createArtifactStore } from "./artifacts.mjs";

const SOURCE_SCHEMA = "atrium.legacy.redline.export.v1";
const SOURCE_SYSTEM = "redline";
const PAYLOAD_SCHEMA = "atrium.legacy-import.payload.v1";
const PLAN_SCHEMA = "atrium.legacy-import.plan.v1";

const TOP_LEVEL = new Set(["schema", "exported_at", "projects", "sessions"]);

const REDLINE_STATUS = { open: "open", submitted: "submitted", resolved: "resolved" };

const PROJECT_FIELDS = new Set(["id", "name", "slug", "description", "default_branch"]);
const SESSION_FIELDS = new Set([
  "id", "project_id", "meta", "annotations", "files", "review_md", "ai_prompt_md", "created_by",
]);
const META_FIELDS = new Set([
  "id", "title", "url", "note", "status", "created_at", "submitted_at", "resolved_at", "updated_at",
  "image", "image_width", "image_height", "media", "poster", "branch", "feature_state",
  "feature_confirmed_at", "feature_cancelled_at", "handoff", "assigned_agent", "claimed_by",
  "agent_state", "last_run", "created_by", "project", "version",
]);
const MEDIA_FIELDS = new Set(["kind", "file", "mime", "width", "height", "duration_ms", "fps"]);
const ANNOTATIONS_FIELDS = new Set(["session", "title", "url", "image", "media", "annotations", "submitted_at"]);
const IMAGE_FIELDS = new Set(["file", "width", "height"]);
const FILE_FIELDS = new Set(["path", "role", "mime", "filename", "sha256", "size_bytes"]);
const ANNOTATION_FIELDS = new Set([
  "id", "type", "color", "width", "start", "end", "points", "x", "y", "text", "note", "at", "until", "time",
]);

const FILE_ROLES = {
  screenshot: "screenshot",
  media: "screenshot",
  image: "screenshot",
  video: "video",
  poster: "poster",
  annotated: "annotated",
  annotated_png: "annotated",
  annotatedpng: "annotated",
  contact_sheet: "contact_sheet",
  contactsheet: "contact_sheet",
  trace: "trace",
  frame: "frame",
};

function normalizeKey(value) {
  return String(value ?? "").trim().toLowerCase().replace(/[\s-]+/g, "_");
}

function normCoordinate(value, total, ctx, { entity, legacyId, path }) {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    ctx.addError("invalid_coordinate", path, "Annotation coordinate must be a finite number.");
    return null;
  }
  const ratio = value / total;
  if (ratio < 0 || ratio > 1) {
    ctx.addWarning("annotation_coordinate_clamped", { entity, legacy_id: legacyId, path });
  }
  return Number(clamp(ratio, 0, 1).toFixed(6));
}

function normalizeColor(raw, ctx, { entity, legacyId, path }) {
  if (typeof raw !== "string") return "#e11d48";
  let value = raw.trim();
  if (/^#[0-9a-fA-F]{3}$/.test(value)) {
    value = `#${value[1]}${value[1]}${value[2]}${value[2]}${value[3]}${value[3]}`;
  }
  if (/^#[0-9a-fA-F]{6}$/.test(value)) return value.toLowerCase();
  ctx.addWarning("annotation_color_defaulted", { entity, legacy_id: legacyId, path });
  return "#e11d48";
}

function normalizeStrokeWidth(rawWidth, widthPx, heightPx, ctx, { entity, legacyId, path }) {
  const minDim = Math.min(widthPx, heightPx);
  if (typeof rawWidth !== "number" || !Number.isFinite(rawWidth) || rawWidth <= 0 || !(minDim > 0)) {
    return 0.003;
  }
  const fraction = rawWidth / minDim;
  if (fraction <= 0 || fraction > 1) {
    ctx.addWarning("annotation_stroke_width_clamped", { entity, legacy_id: legacyId, path });
  }
  return Number(clamp(fraction, 0.0001, 1).toFixed(6));
}

function sanitizeUrl(raw, ctx, path, { entity, legacyId } = {}) {
  if (typeof raw !== "string" || !raw.trim()) return null;
  const cleaned = ctx.redactor.redactText(raw.trim());
  if (cleaned.length > 4096 || !(cleaned.startsWith("http://") || cleaned.startsWith("https://")) || /\s/.test(cleaned)) {
    ctx.addWarning("invalid_url_omitted", { path, entity, legacy_id: legacyId });
    return null;
  }
  return cleaned;
}

function optionalTimestamp(value, path, ctx) {
  if (value === undefined || value === null) return undefined;
  return normalizeTimestamp(value, path, ctx.errors) ?? undefined;
}

export function convertRedline(rawExport, options = {}) {
  const errors = [];
  if (!isPlainObject(rawExport)) {
    return { ok: false, errors: [{ code: "invalid_type", path: "/", message: "Legacy export must be a JSON object." }], warnings: [], redactions: {} };
  }
  if (!validateSchema(rawExport, "/", errors, SOURCE_SCHEMA)) {
    return { ok: false, errors: sortErrors(errors), warnings: [], redactions: {} };
  }
  rejectUnknownTopLevel(rawExport, TOP_LEVEL, errors);
  const exportedAt = normalizeTimestamp(rawExport.exported_at, "/exported_at", errors);
  if (errors.length > 0) {
    return { ok: false, errors: sortErrors(errors), warnings: [], redactions: {} };
  }

  const ctx = createContext({
    sourceSystem: SOURCE_SYSTEM,
    sourceSchema: SOURCE_SCHEMA,
    exportedAt,
    userMap: options.userMap ?? null,
  });
  const artifactStore = createArtifactStore({ artifactRoot: options.artifactRoot, ctx });
  const idMap = [];
  const sourceCounts = {};
  const recordId = (entityKind, legacyId) => {
    const entry = {
      source_system: SOURCE_SYSTEM,
      entity_kind: entityKind,
      legacy_id: legacyId,
      atrium_id: ctx.id(entityKind, legacyId),
      dedupe_key: ctx.key(entityKind, legacyId),
    };
    idMap.push(entry);
    return entry.atrium_id;
  };

  // --- projects ---
  const projects = [];
  const projectIds = new Map();
  const usedSlugs = new Set();
  const projectsRaw = requireArray(rawExport.projects, "/projects", ctx.errors);
  sourceCounts.projects = projectsRaw.length;
  projectsRaw.forEach((record, index) => {
    const path = `/projects/${index}`;
    if (!isPlainObject(record)) {
      ctx.addError("invalid_type", path, "Project record must be an object.");
      return;
    }
    if (!validateLegacyId(record.id, `${path}/id`, ctx.errors, "project id")) return;
    if (projectIds.has(record.id)) {
      ctx.addError("duplicate_legacy_id", `${path}/id`, "Duplicate legacy project id.");
      return;
    }
    checkRecordFields(record, PROJECT_FIELDS, path, ctx, "project", record.id);
    const nameRaw = requireString(record.name, `${path}/name`, ctx.errors, { trim: true, allowEmpty: false, max: 120 });
    if (nameRaw === null) return;
    const id = recordId("project", record.id);
    const name = ctx.cleanText(nameRaw, { path: `${path}/name`, entity: "project", legacy_id: record.id, maxChars: 120, field: "name" });
    let slug = typeof record.slug === "string" && isValidSlug(record.slug.trim())
      ? record.slug.trim()
      : slugify(name, `project-${id.slice(0, 8)}`);
    if (usedSlugs.has(slug)) {
      slug = deduplicateSlug(slug, id, usedSlugs);
      ctx.addWarning("project_slug_deduplicated", { entity: "project", legacy_id: record.id, path: `${path}/slug` });
    }
    usedSlugs.add(slug);
    const branchRaw = typeof record.default_branch === "string" ? record.default_branch.trim() : "";
    const branch = /^[A-Za-z0-9._/-]+$/.test(branchRaw) ? branchRaw : "dev";
    const project = {
      id,
      legacy_id: record.id,
      dedupe_key: ctx.key("project", record.id),
      name,
      slug,
      ...(typeof record.description === "string" && record.description.trim()
        ? { description: ctx.cleanText(record.description, { path: `${path}/description`, entity: "project", legacy_id: record.id, maxChars: 4000, field: "description" }) }
        : {}),
      default_branch: branch,
      review_policy: "human_approval",
      status: "active",
    };
    projects.push(project);
    projectIds.set(record.id, project);
  });
  projects.sort((a, b) => compareStrings(a.id, b.id));
  if (projectsRaw.length === 0) {
    ctx.addError("required", "/projects", "At least one Redline project is required.");
  }

  // --- sessions ---
  const sessionsRaw = optionalArray(rawExport.sessions, "/sessions", ctx.errors);
  sourceCounts.sessions = sessionsRaw.length;
  const tasks = [];
  const captures = [];
  const rounds = [];
  const annotations = [];
  const artifacts = [];
  const accountsByLegacyId = new Map();
  const sessionIds = new Set();
  const fileCounts = { total: 0, imported: 0 };
  let annotationSourceCount = 0;
  const statusWarnings = { open: 0, submitted: 0, resolved: 0 };

  function makeActor(creatorId, path, sessionLegacyId) {
    if (typeof creatorId === "string" && creatorId.trim()) {
      const existing = accountsByLegacyId.get(creatorId);
      const mapped = ctx.mapAccount({ id: creatorId });
      if (mapped) {
        if (!accountsByLegacyId.has(creatorId)) {
          accountsByLegacyId.set(creatorId, {
            legacy_id: creatorId,
            legacy_dedupe_key: ctx.key("account", creatorId),
            display_name: "",
            legacy_global_role: "member",
            status: "mapped",
            mapped_account_id: mapped,
          });
        }
        return { kind: "user", id: mapped };
      }
      if (!accountsByLegacyId.has(creatorId)) {
        accountsByLegacyId.set(creatorId, {
          legacy_id: creatorId,
          legacy_dedupe_key: ctx.key("account", creatorId),
          display_name: "",
          legacy_global_role: "member",
          status: "unmapped_disabled",
          mapped_account_id: null,
        });
      }
      ctx.addWarning("unmapped_redline_creator_actor_uses_system_actor", {
        entity: "session",
        legacy_id: sessionLegacyId,
        path,
      });
    }
    return { kind: "system", id: "legacy-import:redline" };
  }

  sessionsRaw.forEach((session, index) => {
    const path = `/sessions/${index}`;
    if (!isPlainObject(session)) {
      ctx.addError("invalid_type", path, "Session record must be an object.");
      return;
    }
    if (!validateLegacyId(session.id, `${path}/id`, ctx.errors, "session id")) return;
    if (sessionIds.has(session.id)) {
      ctx.addError("duplicate_legacy_id", `${path}/id`, "Duplicate legacy session id.");
      return;
    }
    checkRecordFields(session, SESSION_FIELDS, path, ctx, "session", session.id);
    if (!validateLegacyId(session.project_id, `${path}/project_id`, ctx.errors, "project id")) return;
    if (!projectIds.has(session.project_id)) {
      ctx.addError("unknown_project_reference", `${path}/project_id`, "Session references an unknown project.");
      return;
    }
    const project = projectIds.get(session.project_id);
    if (!isPlainObject(session.meta)) {
      ctx.addError("invalid_type", `${path}/meta`, "Session meta must be an object.");
      return;
    }
    const meta = session.meta;
    checkRecordFields(meta, META_FIELDS, `${path}/meta`, ctx, "session_meta", session.id);
    if (meta.id !== undefined && meta.id !== session.id) {
      ctx.addError("session_id_mismatch", `${path}/meta/id`, "Session meta id must match session id.");
      return;
    }
    const tag = session.id;
    const taskId = recordId("task", tag);
    const captureId = ctx.id("capture", tag);
    const roundId = ctx.id("round", tag);

    // Title / note / URL / status / timestamps.
    const titleRaw = requireString(meta.title ?? session.id, `${path}/meta/title`, ctx.errors, { trim: true, allowEmpty: false, max: 10000 });
    if (titleRaw === null) return;
    const title = ctx.cleanText(titleRaw, { path: `${path}/meta/title`, entity: "task", legacy_id: tag, maxChars: LIMITS.maxTaskTitleChars, field: "title" });
    const statusRaw = requireString(meta.status ?? "open", `${path}/meta/status`, ctx.errors, { allowEmpty: false, max: 32 });
    if (statusRaw === null) return;
    const legacyStatus = normalizeEnum(statusRaw, `${path}/meta/status`, ctx.errors, REDLINE_STATUS, "session status");
    if (!legacyStatus) return;
    const createdAtRaw = optionalTimestamp(meta.created_at, `${path}/meta/created_at`, ctx);
    let createdAt = createdAtRaw;
    if (!createdAt) {
      ctx.addWarning("missing_created_at_using_exported_at", { entity: "session", legacy_id: tag, path: `${path}/meta/created_at` });
      createdAt = exportedAt;
    }
    const metaSubmission = optionalTimestamp(meta.submitted_at, `${path}/meta/submitted_at`, ctx);
    const annotationSubmission = optionalTimestamp(session.annotations?.submitted_at, `${path}/annotations/submitted_at`, ctx);
    if (metaSubmission && annotationSubmission && metaSubmission !== annotationSubmission) {
      ctx.addError("submission_mismatch", `${path}/annotations/submitted_at`, "Redline submission times disagree.");
    }
    const submittedAt = metaSubmission ?? annotationSubmission;
    if (!metaSubmission && annotationSubmission) {
      ctx.addWarning("submitted_at_from_annotations", {
        entity: "session", legacy_id: tag, path: `${path}/annotations/submitted_at`,
      });
    }
    const updatedAt = optionalTimestamp(meta.updated_at, `${path}/meta/updated_at`, ctx);
    const resolvedAt = optionalTimestamp(meta.resolved_at, `${path}/meta/resolved_at`, ctx);
    for (const [field, value, earliest] of [
      [metaSubmission ? "meta/submitted_at" : "annotations/submitted_at", submittedAt, createdAt],
      ["meta/updated_at", updatedAt, createdAt],
      ["meta/resolved_at", resolvedAt, submittedAt ?? createdAt],
    ]) {
      if (value && value < earliest) {
        ctx.addError("invalid_chronology", `${path}/${field}`, "Redline session times are out of order.");
      }
    }
    const confirmedAt = optionalTimestamp(meta.feature_confirmed_at, `${path}/meta/feature_confirmed_at`, ctx);
    const cancelledAt = optionalTimestamp(meta.feature_cancelled_at, `${path}/meta/feature_cancelled_at`, ctx);
    if (meta.branch !== undefined && meta.branch !== null) {
      ctx.addWarning("legacy_branch_metadata_not_imported", { entity: "session", legacy_id: tag, path: `${path}/meta/branch` });
    }
    if (meta.handoff !== undefined && meta.handoff !== null) {
      ctx.addWarning("legacy_handoff_metadata_not_imported", { entity: "session", legacy_id: tag, path: `${path}/meta/handoff` });
    }
    const noteRaw = optionalString(meta.note, `${path}/meta/note`, ctx.errors, { max: 100000 });
    const note = noteRaw !== null && noteRaw.trim()
      ? ctx.cleanText(noteRaw, { path: `${path}/meta/note`, entity: "task", legacy_id: tag, maxChars: LIMITS.maxTaskTextChars, field: "note" })
      : null;
    const url = sanitizeUrl(meta.url, ctx, `${path}/meta/url`, { entity: "session", legacyId: tag });

    // Task status mapping (never auto-queue historical sessions).
    let taskStatus = "backlog";
    if (cancelledAt) {
      taskStatus = "cancelled";
    } else if (confirmedAt) {
      taskStatus = "done";
    } else if (legacyStatus === "open") {
      taskStatus = "backlog";
    } else if (legacyStatus === "submitted") {
      taskStatus = "review";
    } else if (legacyStatus === "resolved") {
      taskStatus = "review";
      ctx.addWarning("legacy_resolved_mapped_to_review", { entity: "task", legacy_id: tag, path: `${path}/meta/status` });
    }
    statusWarnings[legacyStatus] += 1;

    const task = {
      id: taskId,
      legacy_id: tag,
      dedupe_key: ctx.key("task", tag),
      project_id: project.id,
      title,
      ...(note ? { description: note } : {}),
      kind: "visual_task",
      status: taskStatus,
      priority: 0,
      max_attempts: 3,
      attempts_used: 0,
      infrastructure_attempts: 0,
      legacy_source: "redline",
      legacy_session_id: tag,
      legacy_status: legacyStatus,
      ...(url ? { legacy_url: url } : {}),
      legacy_created_at: createdAt,
      ...(updatedAt ? { legacy_updated_at: updatedAt } : {}),
    };
    tasks.push(task);

    // --- files ---
    const filesRaw = optionalArray(session.files, `${path}/files`, ctx.errors);
    fileCounts.total += filesRaw.length;
    const files = [];
    filesRaw.forEach((file, fIndex) => {
      const fPath = `${path}/files/${fIndex}`;
      if (!isPlainObject(file)) {
        ctx.addError("invalid_type", fPath, "File record must be an object.");
        return;
      }
      checkRecordFields(file, FILE_FIELDS, fPath, ctx, "session_file", tag);
      if (typeof file.path !== "string") {
        ctx.addError("invalid_artifact_path", `${fPath}/path`, "File path is required.");
        return;
      }
      const roleRaw = typeof file.role === "string" ? file.role : "screenshot";
      const role = FILE_ROLES[normalizeKey(roleRaw)];
      if (!role) {
        ctx.addWarning("unsupported_file_role_skipped", { entity: "session_file", legacy_id: `${tag}:file:${fIndex}`, path: `${fPath}/role` });
        return;
      }
      files.push({ ...file, role, index: fIndex, jsonPath: fPath });
    });

    // Determine media dimensions and kind.
    const annotationsContainer = isPlainObject(session.annotations) ? session.annotations : null;
    if (session.annotations !== undefined && session.annotations !== null && !annotationsContainer) {
      ctx.addError("invalid_type", `${path}/annotations`, "Session annotations must be an object.");
    }
    let annotationsShape = null;
    if (annotationsContainer) {
      checkRecordFields(annotationsContainer, ANNOTATIONS_FIELDS, `${path}/annotations`, ctx, "session_annotations", tag);
      if (annotationsContainer.annotations !== undefined && annotationsContainer.annotations !== null && !Array.isArray(annotationsContainer.annotations)) {
        ctx.addError("invalid_type", `${path}/annotations/annotations`, "Session annotations list must be an array.");
      }
      if (annotationsContainer.image !== undefined && annotationsContainer.image !== null) {
        if (!isPlainObject(annotationsContainer.image)) {
          ctx.addError("invalid_type", `${path}/annotations/image`, "Annotation image must be an object.");
        } else {
          checkRecordFields(annotationsContainer.image, IMAGE_FIELDS, `${path}/annotations/image`, ctx, "session_annotations", tag);
          annotationsShape = annotationsContainer.image;
        }
      }
    }
    const sourceAnnotations = Array.isArray(annotationsContainer?.annotations) ? annotationsContainer.annotations : [];
    annotationSourceCount += sourceAnnotations.length;
    const metaMedia = isPlainObject(meta.media) ? meta.media : null;
    if (meta.media !== undefined && meta.media !== null && !metaMedia) {
      ctx.addError("invalid_type", `${path}/meta/media`, "Session media must be an object.");
    }
    if (metaMedia) checkRecordFields(metaMedia, MEDIA_FIELDS, `${path}/meta/media`, ctx, "session_meta", tag);

    const videoFile = files.find((file) => file.role === "video");
    const screenshotFile = files.find((file) => file.role === "screenshot");
    const mimeHint = typeof metaMedia?.mime === "string" ? metaMedia.mime.split("/")[0] : "";
    const kindHint = normalizeKey(metaMedia?.kind ?? mimeHint);
    const isVideo = Boolean(videoFile) || kindHint === "video";
    const widthCandidate = metaMedia?.width ?? annotationsShape?.width ?? meta.image_width ?? 0;
    const heightCandidate = metaMedia?.height ?? annotationsShape?.height ?? meta.image_height ?? 0;
    const mediaWidth = Number.isInteger(widthCandidate) && widthCandidate > 0 && widthCandidate <= 100_000 ? widthCandidate : null;
    const mediaHeight = Number.isInteger(heightCandidate) && heightCandidate > 0 && heightCandidate <= 100_000 ? heightCandidate : null;
    const durationMsCandidate = metaMedia?.duration_ms;
    const durationMs = Number.isInteger(durationMsCandidate) && durationMsCandidate > 0 ? durationMsCandidate : null;
    const fps = typeof metaMedia?.fps === "number" && Number.isFinite(metaMedia.fps) && metaMedia.fps > 0 && metaMedia.fps <= 240
      ? metaMedia.fps : undefined;

    // Add file artifacts. Capture/round links only when capture mapping is possible.
    const capturePossible = mediaWidth !== null && mediaHeight !== null &&
      (isVideo ? Boolean(videoFile) && durationMs !== null : Boolean(screenshotFile));
    const captureActor = makeActor(meta.created_by ?? session.created_by, `${path}/meta/created_by`, tag);
    const fileArtifacts = [];
    files.forEach((file) => {
      const legacyArtifactId = `${tag}:file:${file.index}`;
      const kindRaw = file.role === "annotated" ? "annotated_png"
        : file.role === "poster" ? "poster"
          : file.role;
      const expectedSize = optionalInteger(file.size_bytes, `${file.jsonPath}/size_bytes`, ctx.errors, { min: 0, max: 2_147_483_647 });
      const entry = artifactStore.addFromFile({
        legacyId: legacyArtifactId,
        entityKind: "artifact",
        projectId: project.id,
        taskId,
        ...(capturePossible ? { captureId, roundId } : {}),
        kind: kindRaw,
        filename: typeof file.filename === "string" ? file.filename : undefined,
        mime: typeof file.mime === "string" ? file.mime : undefined,
        relativePath: file.path,
        expectedSha256: file.sha256,
        expectedSize,
        pathLabel: `${file.jsonPath}/path`,
      });
      if (!entry) return;
      fileArtifacts.push({ entry, file, role: file.role });
      recordId("artifact", legacyArtifactId);
      artifacts.push(entry);
      fileCounts.imported += 1;
    });
    const fileArtifactByRole = new Map();
    for (const item of fileArtifacts) {
      if (!fileArtifactByRole.has(item.role)) fileArtifactByRole.set(item.role, item);
    }
    const frameArtifacts = fileArtifacts.filter((item) => item.role === "frame");

    if (capturePossible) {
      recordId("capture", tag);
      recordId("round", tag);
      const primary = isVideo ? fileArtifactByRole.get("video")?.entry : fileArtifactByRole.get("screenshot")?.entry;
      const traceArtifact = fileArtifactByRole.get("trace")?.entry;
      if (primary) {
        // --- annotations ---
        const captureAnnotations = [];
        let pinNumber = 0;
        sourceAnnotations.forEach((rawAnnotation, aIndex) => {
          const aPath = `${path}/annotations/annotations/${aIndex}`;
          const legacyAnnotationId = `${tag}:annotation:${aIndex}`;
          if (!isPlainObject(rawAnnotation)) {
            ctx.addError("invalid_type", aPath, "Annotation must be an object.");
            return;
          }
          checkRecordFields(rawAnnotation, ANNOTATION_FIELDS, aPath, ctx, "annotation", legacyAnnotationId);
          const typeRaw = typeof rawAnnotation.type === "string" ? normalizeKey(rawAnnotation.type) : "";
          const color = normalizeColor(rawAnnotation.color, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/color` });
          const strokeWidth = normalizeStrokeWidth(
            rawAnnotation.width,
            mediaWidth,
            mediaHeight,
            ctx,
            { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/width` },
          );
          const style = { color, stroke_width: strokeWidth, opacity: 1 };
          let shape = null;
          let note;
          let time;
          if (typeRaw === "rect" || typeRaw === "rectangle" || typeRaw === "ellipse") {
            const start = isPlainObject(rawAnnotation.start) ? rawAnnotation.start : {};
            const end = isPlainObject(rawAnnotation.end) ? rawAnnotation.end : {};
            const sx = normCoordinate(start.x, mediaWidth, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/start/x` });
            const sy = normCoordinate(start.y, mediaHeight, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/start/y` });
            const ex = normCoordinate(end.x, mediaWidth, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/end/x` });
            const ey = normCoordinate(end.y, mediaHeight, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/end/y` });
            if (sx === null || sy === null || ex === null || ey === null) {
              ctx.addWarning("unsupported_annotation_skipped", { entity: "annotation", legacy_id: legacyAnnotationId, path: aPath });
              return;
            }
            const x = Number(Math.min(sx, ex).toFixed(6));
            const y = Number(Math.min(sy, ey).toFixed(6));
            const width = Number(Math.abs(ex - sx).toFixed(6));
            const height = Number(Math.abs(ey - sy).toFixed(6));
            if (width <= 0 || height <= 0) {
              ctx.addWarning("annotation_degenerate_skipped", { entity: "annotation", legacy_id: legacyAnnotationId, path: aPath });
              return;
            }
            shape = { type: typeRaw === "ellipse" ? "ellipse" : "rectangle", x, y, width, height };
          } else if (typeRaw === "arrow") {
            const start = isPlainObject(rawAnnotation.start) ? rawAnnotation.start : {};
            const end = isPlainObject(rawAnnotation.end) ? rawAnnotation.end : {};
            const fx = normCoordinate(start.x, mediaWidth, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/start/x` });
            const fy = normCoordinate(start.y, mediaHeight, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/start/y` });
            const tx = normCoordinate(end.x, mediaWidth, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/end/x` });
            const ty = normCoordinate(end.y, mediaHeight, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/end/y` });
            if (fx === null || fy === null || tx === null || ty === null) {
              ctx.addWarning("unsupported_annotation_skipped", { entity: "annotation", legacy_id: legacyAnnotationId, path: aPath });
              return;
            }
            shape = { type: "arrow", from: { x: fx, y: fy }, to: { x: tx, y: ty } };
          } else if (typeRaw === "pen" || typeRaw === "freehand") {
            const pointsRaw = Array.isArray(rawAnnotation.points) ? rawAnnotation.points : [];
            if (pointsRaw.length < 2 || pointsRaw.length > 4096) {
              ctx.addWarning("unsupported_annotation_skipped", { entity: "annotation", legacy_id: legacyAnnotationId, path: `${aPath}/points` });
              return;
            }
            const points = [];
            for (let pIndex = 0; pIndex < pointsRaw.length; pIndex += 1) {
              const point = pointsRaw[pIndex];
              if (!isPlainObject(point)) {
                ctx.addError("invalid_type", `${aPath}/points/${pIndex}`, "Point must be an object.");
                return;
              }
              const px = normCoordinate(point.x, mediaWidth, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/points/${pIndex}/x` });
              const py = normCoordinate(point.y, mediaHeight, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/points/${pIndex}/y` });
              if (px === null || py === null) return;
              points.push({ x: px, y: py });
            }
            shape = { type: "freehand", points, closed: false };
          } else if (typeRaw === "text" || typeRaw === "note") {
            const x = normCoordinate(rawAnnotation.x, mediaWidth, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/x` });
            const y = normCoordinate(rawAnnotation.y, mediaHeight, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/y` });
            const textRaw = typeof rawAnnotation.text === "string" ? rawAnnotation.text : "";
            if (x === null || y === null) return;
            if (!textRaw.trim()) {
              ctx.addWarning("annotation_empty_note_skipped", { entity: "annotation", legacy_id: legacyAnnotationId, path: `${aPath}/text` });
              return;
            }
            pinNumber += 1;
            shape = { type: "pin", x, y, number: pinNumber };
            note = ctx.cleanText(textRaw, { path: `${aPath}/text`, entity: "annotation", legacy_id: legacyAnnotationId, maxChars: LIMITS.maxAnnotationNoteChars, field: "text" });
            if (!note.trim()) {
              ctx.addWarning("annotation_empty_note_skipped", { entity: "annotation", legacy_id: legacyAnnotationId, path: `${aPath}/text` });
              pinNumber -= 1;
              return;
            }
          } else if (typeRaw === "pin") {
            const x = normCoordinate(rawAnnotation.x, mediaWidth, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/x` });
            const y = normCoordinate(rawAnnotation.y, mediaHeight, ctx, { entity: "annotation", legacyId: legacyAnnotationId, path: `${aPath}/y` });
            if (x === null || y === null) return;
            pinNumber += 1;
            shape = { type: "pin", x, y, number: pinNumber };
            if (typeof rawAnnotation.note === "string" && rawAnnotation.note.trim()) {
              note = ctx.cleanText(rawAnnotation.note, { path: `${aPath}/note`, entity: "annotation", legacy_id: legacyAnnotationId, maxChars: LIMITS.maxAnnotationNoteChars, field: "note" });
            }
          } else {
            ctx.addWarning("unsupported_annotation_skipped", { entity: "annotation", legacy_id: legacyAnnotationId, path: `${aPath}/type` });
            return;
          }

          if (isVideo) {
            const atRaw = rawAnnotation.at ?? rawAnnotation.time?.at;
            if (typeof atRaw !== "number" || !Number.isFinite(atRaw) || atRaw < 0) {
              ctx.addWarning("annotation_missing_timecode_skipped", { entity: "annotation", legacy_id: legacyAnnotationId, path: `${aPath}/at` });
              if (shape.type === "pin") pinNumber -= 1;
              return;
            }
            const atMs = Math.round(atRaw * 1000);
            if (atMs > durationMs) {
              ctx.addWarning("annotation_timecode_out_of_range_skipped", { entity: "annotation", legacy_id: legacyAnnotationId, path: `${aPath}/at` });
              if (shape.type === "pin") pinNumber -= 1;
              return;
            }
            const untilRaw = rawAnnotation.until ?? rawAnnotation.time?.until;
            if (untilRaw !== undefined && untilRaw !== null) {
              if (typeof untilRaw !== "number" || !Number.isFinite(untilRaw)) {
                ctx.addError("invalid_number", `${aPath}/until`, "Annotation until must be a finite number.");
                return;
              }
              const untilMs = Math.round(untilRaw * 1000);
              if (untilMs <= atMs || untilMs > durationMs) {
                ctx.addWarning("annotation_timecode_out_of_range_skipped", { entity: "annotation", legacy_id: legacyAnnotationId, path: `${aPath}/until` });
                if (shape.type === "pin") pinNumber -= 1;
                return;
              }
              time = { start_ms: atMs, end_ms: untilMs };
            } else {
              time = { at_ms: atMs };
            }
          }

          const id = recordId("annotation", legacyAnnotationId);
          const annotation = {
            id,
            legacy_id: legacyAnnotationId,
            dedupe_key: ctx.key("annotation", legacyAnnotationId),
            ...shape,
            style,
            ...(time ? { time } : {}),
            ...(note ? { note } : {}),
          };
          captureAnnotations.push(annotation);
          annotations.push(annotation);
        });

        const summary = note ? ctx.cleanText(note, { path: `${path}/meta/note`, entity: "capture", legacy_id: tag, maxChars: LIMITS.maxCaptureSummaryChars, field: "summary" }) : undefined;
        if (!submittedAt) {
          ctx.addWarning("submitted_at_inferred_from_created_at", {
            entity: "session", legacy_id: tag, path: `${path}/meta/submitted_at`,
          });
        }
        const capture = {
          schema_version: 1,
          id: captureId,
          legacy_id: tag,
          dedupe_key: ctx.key("capture", tag),
          project_id: project.id,
          task_id: taskId,
          round_id: roundId,
          kind: isVideo ? "video" : "screenshot",
          source: "extension",
          created_at: createdAt,
          legacy_times: {
            submitted_at: submittedAt ?? null,
            updated_at: updatedAt ?? null,
            resolved_at: resolvedAt ?? null,
          },
          created_by: captureActor,
          ...(url ? { url } : {}),
          page_title: title,
          viewport: { width: mediaWidth, height: mediaHeight, device_scale_factor: 1, scroll_x: 0, scroll_y: 0 },
          media: {
            artifact_id: primary.id,
            sha256: primary.sha256,
            mime: primary.mime,
            size_bytes: primary.size_bytes,
            width: mediaWidth,
            height: mediaHeight,
            duration_ms: isVideo ? durationMs : null,
            fps: isVideo && fps !== undefined ? fps : null,
            frame_count: null,
          },
          annotations: captureAnnotations,
          ...(traceArtifact ? { trace_artifact_id: traceArtifact.id } : {}),
          ...(summary ? { summary } : {}),
        };
        captures.push(capture);

        const roundArtifacts = [];
        const addRoundArtifact = (role, kind) => {
          const found = fileArtifactByRole.get(role)?.entry;
          if (found) {
            roundArtifacts.push({ kind, artifact_id: found.id, sha256: found.sha256 });
          }
        };
        addRoundArtifact("annotated", "annotated_png");
        addRoundArtifact("contact_sheet", "contact_sheet");
        addRoundArtifact("poster", "screenshot");
        addRoundArtifact("trace", "trace");
        for (const frame of frameArtifacts) {
          if (!roundArtifacts.some((item) => item.artifact_id === frame.entry.id)) {
            roundArtifacts.push({ kind: "screenshot", artifact_id: frame.entry.id, sha256: frame.entry.sha256 });
          }
        }
        roundArtifacts.sort((a, b) => compareStrings(a.kind, b.kind) || compareStrings(a.artifact_id, b.artifact_id));
        const round = {
          schema_version: 1,
          id: roundId,
          legacy_id: tag,
          dedupe_key: ctx.key("round", tag),
          project_id: project.id,
          task_id: taskId,
          capture_id: captureId,
          kind: "intake",
          round_number: 1,
          previous_round_id: null,
          created_at: submittedAt ?? createdAt,
          created_by: captureActor,
          ...(summary ? { summary } : {}),
          artifacts: roundArtifacts,
        };
        rounds.push(round);
      } else {
        ctx.addWarning("capture_media_missing", { entity: "capture", legacy_id: tag, path: `${path}/files` });
      }
    } else {
      const reason = !(isVideo ? videoFile : screenshotFile) ? "capture_media_missing"
        : isVideo && mediaWidth !== null && mediaHeight !== null && durationMs === null ? "video_duration_missing"
          : "capture_dimensions_missing";
      ctx.addWarning(reason, { entity: "capture", legacy_id: tag, path: `${path}/files` });
    }

    // Inline review.md / AI-PROMPT.md mapped as redacted text artifacts.
    const inlineArtifact = (field, legacySuffix, kind, filename) => {
      const text = session[field];
      if (text === undefined || text === null) return;
      if (typeof text !== "string") {
        ctx.addError("invalid_type", `${path}/${field}`, `${field} must be a string.`);
        return;
      }
      const legacyArtifactId = `${tag}:${legacySuffix}`;
      const entry = artifactStore.addInlineText({
        legacyId: legacyArtifactId,
        projectId: project.id,
        taskId,
        ...(capturePossible ? { captureId, roundId } : {}),
        kind,
        filename,
        mime: "text/plain",
        text,
        pathLabel: `${path}/${field}`,
      });
      if (!entry) return;
      recordId("artifact", legacyArtifactId);
      artifacts.push(entry);
      fileCounts.imported += 1;
    };
    inlineArtifact("review_md", "review_md", "legacy_review", "review.md");
    inlineArtifact("ai_prompt_md", "ai_prompt_md", "legacy_ai_prompt", "AI-PROMPT.md");

    sessionIds.add(session.id);
  });

  if (ctx.errors.length > 0) {
    return {
      ok: false,
      errors: sortErrors(ctx.errors),
      warnings: sortWarnings(ctx.warnings),
      redactions: ctx.redactor.summary(),
    };
  }

  tasks.sort((a, b) => compareStrings(a.id, b.id));
  captures.sort((a, b) => compareStrings(a.id, b.id));
  rounds.sort((a, b) => compareStrings(a.id, b.id));
  annotations.sort((a, b) => compareStrings(a.id, b.id));
  artifacts.sort((a, b) => compareStrings(a.id, b.id));
  const accounts = [...accountsByLegacyId.values()].sort((a, b) => compareStrings(a.legacy_id, b.legacy_id));
  const accountCounts = {
    mapped: accounts.filter((account) => account.status === "mapped").length,
    unmapped: accounts.filter((account) => account.status !== "mapped").length,
  };

  const payload = {
    schema: PAYLOAD_SCHEMA,
    source_system: SOURCE_SYSTEM,
    source_schema: SOURCE_SCHEMA,
    source_exported_at: exportedAt,
    id_namespace: ID_NAMESPACE,
    policy: {
      accounts: "existing_accounts_only_user_map_no_passwords_no_login_created",
      memberships: "not_imported_owner_sets_memberships_manually",
      knowledge_default_status: "proposed",
      redline_sessions: "tasks_plus_visual_capture_intake_round_annotations_artifacts",
      task_active_statuses_not_autoqueued: true,
      legacy_secrets_stripped: true,
      legacy_host_paths_omitted: true,
    },
    accounts,
    projects,
    memberships: [],
    goals: [],
    tasks,
    runs: [],
    run_events: [],
    knowledge_documents: [],
    design_studies: [],
    captures,
    rounds,
    annotations,
    artifacts,
  };

  const manifest = artifactStore.manifest();
  const counts = {
    source: {
      projects: sourceCounts.projects,
      sessions: sourceCounts.sessions,
      files: fileCounts.total,
      annotations: annotationSourceCount,
    },
    import: {
      projects: projects.length,
      tasks: tasks.length,
      goals: 0,
      memberships: { mapped: 0, skipped: 0 },
      accounts: accountCounts,
      knowledge_documents: { proposed: 0, active: 0, skipped: 0 },
      runs: 0,
      run_events: 0,
      design_studies: 0,
      captures: captures.length,
      rounds: rounds.length,
      annotations: annotations.length,
      artifacts: manifest.counts.artifacts,
      artifact_blobs: manifest.counts.blobs,
      artifact_bytes: manifest.counts.total_bytes,
      warnings: ctx.warnings.length,
    },
  };

  return {
    ok: true,
    payload,
    manifest,
    counts,
    warnings: sortWarnings(ctx.warnings),
    redactions: ctx.redactor.summary(),
    idMap: [...idMap].sort((a, b) => compareStrings(a.entity_kind, b.entity_kind) || compareStrings(a.legacy_id, b.legacy_id)),
    blobs: artifactStore.blobs(),
    optionsSummary: { knowledge_activation: null, user_map_entries: options.userMap?.entries?.length ?? 0 },
    sourceSchema: SOURCE_SCHEMA,
    sourceSystem: SOURCE_SYSTEM,
    sourceExportedAt: exportedAt,
  };
}

export const redlineSchemas = {
  sourceSystem: SOURCE_SYSTEM,
  sourceSchema: SOURCE_SCHEMA,
  payloadSchema: PAYLOAD_SCHEMA,
  planSchema: PLAN_SCHEMA,
  topLevelFields: TOP_LEVEL,
};

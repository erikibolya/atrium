// Invariants shared by the staging writer and the independent, source-free verifier.
// Do not trust ids, counts, projections or links just because the JSON hashes match.
import { isDeepStrictEqual as equal } from "node:util";
import { compareStrings, dedupeKey, deterministicUuidV7, ID_NAMESPACE, isPlainObject,
  isUuidV7, isValidSlug, normalizeTimestamp, storageKeyForSha256Hex } from "./util.mjs";
import { validateLegacyId } from "./validate.mjs";
import { canonicalKnowledgeKey } from "./agentatrium.mjs";
import { unsafeJson, isRedactionKind } from "./redaction.mjs";
import { mimeCap, MAX_BUNDLE_BYTES } from "./artifacts.mjs";
import { LIMITS } from "./context.mjs";

function check(ok, path, code = "invalid_record") {
  if (!ok) throw { code, path, message: "Bundle record is inconsistent with the v1 import format." };
}
const int = (n, min = 0, max = Number.MAX_SAFE_INTEGER) => Number.isSafeInteger(n) && n >= min && n <= max;
const text = (s, max) => typeof s === "string" && s.length <= max * 2 && [...s].length <= max;
const bounded = (s, max) => typeof s === "string" && Buffer.byteLength(s) <= max;
const timestamp = s => typeof s === "string" && normalizeTimestamp(s, "", []) === s;
const legacy = s => validateLegacyId(s, "", []);
const unique = list => new Set(list).size === list.length;
const collections = ["accounts", "memberships", "goals", "projects", "tasks", "runs", "run_events",
  "knowledge_documents", "design_studies", "artifacts", "captures", "rounds", "annotations"];

function fields(row, allowed, path) {
  check(isPlainObject(row) && Object.keys(row).every(k => allowed.includes(k)), path, "invalid_payload_schema");
}

// These are staging records. In particular no queue, lease, credentials or
// execution fields may be added by editing an otherwise valid bundle.
const identity = ["id", "legacy_id", "dedupe_key"];
const projectRecord = [...identity, "project_id"];
const times = ["legacy_created_at", "legacy_updated_at"];
const recordFields = {
  projects: [...identity, ...times, "name", "slug", "description", "default_branch", "repository_url", "verify_command",
    "review_policy", "status", "legacy_archived_at", "legacy_owner_account_id"],
  tasks: [...projectRecord, ...times, "title", "kind", "status", "priority", "max_attempts", "attempts_used",
    "infrastructure_attempts", "description", "acceptance_criteria", "retry_guidance", "role_key", "work_scope", "budget_usd",
    "legacy_completed_at", "parent_task_id", "depends_on_task_ids", "legacy_source", "legacy_session_id", "legacy_status", "legacy_url"],
  runs: [...projectRecord, "task_id", "status", "attempt", "branch_name", "commit_sha", "summary", "failure_reason", "feedback",
    "verify_command", "verify_exit_code", "verify_stdout", "verify_stderr", "prompt_excerpt", "started_at", "ended_at", "cost_usd", "tokens"],
  run_events: [...projectRecord, "task_id", "run_id", "type", "payload", "legacy_created_at"],
  knowledge_documents: [...projectRecord, ...times, "scope", "role_key", "stable_key", "title", "summary", "body", "tags", "status",
    "activation_approval", "source_status", "pinned", "citations"],
  design_studies: [...projectRecord, ...times, "task_id", "title", "brief", "status", "adapter_key", "variants", "decisions"],
  variants: [...identity, "round", "index", "name", "rationale", "content_hash", "status", "legacy_created_at"],
  decisions: [...identity, "decision", "variant_id", "feedback", "decided_by", "legacy_variant_hash", "legacy_created_at"],
  captures: [...projectRecord, "schema_version", "task_id", "round_id", "kind", "source", "created_at", "created_by", "url",
    "page_title", "viewport", "media", "annotations", "trace_artifact_id", "summary", "legacy_times"],
  rounds: [...projectRecord, "schema_version", "task_id", "capture_id", "kind", "round_number", "previous_round_id", "created_at",
    "created_by", "summary", "artifacts"],
  annotations: [...identity, "type", "x", "y", "width", "height", "from", "to", "points", "closed", "number", "style", "time", "note"],
};

function identities(p, plan) {
  const expected = [];
  const index = {};
  const ids = new Set();
  function record(row, kind, key = row.legacy_id) {
    const composite = p.source_system === "redline" && ["artifact", "annotation"].includes(kind);
    check(composite ? text(row.legacy_id, 200) : legacy(row.legacy_id), "/id_map", "invalid_legacy_id");
    const id = deterministicUuidV7(p.source_system, kind, key);
    const dedupe = dedupeKey(p.source_system, kind, key);
    check(row.id === id && row.dedupe_key === dedupe && !ids.has(id), "/id_map", "identity_mismatch");
    ids.add(id);
    expected.push({ source_system: p.source_system, entity_kind: kind, legacy_id: key, atrium_id: id, dedupe_key: dedupe });
  }
  for (const name of collections) {
    const rows = p[name];
    check(Array.isArray(rows) && rows.every(isPlainObject), `/${name}`, "invalid_payload_schema");
    if (["accounts", "memberships", "goals"].includes(name)) continue;
    const kind = name === "design_studies" ? "design_study" : name.slice(0, -1);
    index[name] = new Map();
    for (const row of rows) {
      if (recordFields[name]) fields(row, recordFields[name], `/${name}`);
      for (const key of Object.keys(row)) {
        if (key.endsWith("_at")) check(timestamp(row[key]), `/${name}`);
      }
      record(row, kind);
      index[name].set(row.id, row);
      if (name === "design_studies") {
        for (const key of ["variants", "decisions"]) {
          check(Array.isArray(row[key]) && row[key].every(isPlainObject), "/design_studies");
          for (const child of row[key]) {
            fields(child, recordFields[key], `/design_studies/${key}`);
            record(child, `design_${key.slice(0, -1)}`, `${row.legacy_id}:${child.legacy_id}`);
          }
        }
      }
    }
  }
  expected.sort((a, b) => compareStrings(a.entity_kind, b.entity_kind) || compareStrings(a.legacy_id, b.legacy_id));
  check(equal(expected, plan.id_map), "/id_map", "identity_mismatch");
  return index;
}

function checkAccounts(p, index) {
  const accounts = new Map();
  const mapped = new Set();
  for (const a of p.accounts) {
    fields(a, ["legacy_id", "legacy_dedupe_key", "email", "display_name", "legacy_global_role", "status", "mapped_account_id", "legacy_created_at"], "/accounts");
    check(legacy(a.legacy_id) && !accounts.has(a.legacy_id) && text(a.display_name, 120) &&
      a.legacy_dedupe_key === dedupeKey(p.source_system, "account", a.legacy_id), "/accounts");
    if (a.status === "mapped") {
      check(isUuidV7(a.mapped_account_id), "/accounts");
      if (p.source_system === "agentatrium") {
        check(!mapped.has(a.mapped_account_id), "/accounts", "ambiguous_account_mapping");
      }
      mapped.add(a.mapped_account_id);
    } else check(a.status === "unmapped_disabled" && a.mapped_account_id === null, "/accounts");
    accounts.set(a.legacy_id, a.mapped_account_id);
  }
  const members = new Set();
  for (const m of p.memberships) {
    fields(m, ["legacy_project_id", "legacy_account_id", "project_id", "account_id", "dedupe_key", "status", "role"], "/memberships");
    const key = `${m.project_id}:${m.account_id}`;
    check(index.projects.get(m.project_id)?.legacy_id === m.legacy_project_id && index.projects.has(m.project_id) &&
      m.status === "mapped" && mapped.has(m.account_id) && accounts.get(m.legacy_account_id) === m.account_id &&
      ["viewer", "tester", "member", "manager"].includes(m.role) && !members.has(key) &&
      m.dedupe_key === dedupeKey(p.source_system, "membership", `${m.legacy_project_id}:${m.legacy_account_id}`), "/memberships");
    members.add(key);
  }
  check(unique(p.memberships.map(m => m.dedupe_key)), "/memberships");
  for (const project of p.projects) {
    if ("legacy_owner_account_id" in project) check(accounts.has(project.legacy_owner_account_id), "/projects");
    const owner = accounts.get(project.legacy_owner_account_id);
    if (owner) check(members.has(`${project.id}:${owner}`), "/memberships");
  }
  return mapped;
}

function checkTasks(p, index) {
  const children = new Map();
  const edges = new Map();
  const incoming = new Map(p.tasks.map(t => [t.id, 0]));
  for (const t of p.tasks) {
    check(text(t.title, LIMITS.maxTaskTitleChars) && t.title.trim() && int(t.priority, -1e6, 1e6) && int(t.max_attempts, 1, 50) &&
      int(t.attempts_used, 0, 1000) && int(t.infrastructure_attempts, 0, 1000) &&
      ["backlog", "blocked", "cancelled", "review", "done"].includes(t.status) &&
      ["implementation", "audit", "design_study", "visual_task"].includes(t.kind), "/tasks");
    for (const key of ["description", "acceptance_criteria", "retry_guidance"]) {
      if (key in t) check(text(t[key], LIMITS.maxTaskTextChars), "/tasks");
    }
    if ("budget_usd" in t) check(Number.isFinite(t.budget_usd) && t.budget_usd >= 0 && t.budget_usd <= 1e6, "/tasks");
    if ("role_key" in t) check(text(t.role_key, LIMITS.maxTaskRoleChars), "/tasks");
    if (p.source_system === "redline") check(t.kind === "visual_task" && t.legacy_session_id === t.legacy_id &&
      t.legacy_source === "redline" && !("parent_task_id" in t) && !("depends_on_task_ids" in t), "/tasks");
    // Older v1 AgentAtrium bundles have only the projected status.
    if (p.source_system === "agentatrium" && "legacy_status" in t) {
      const original = t.legacy_status;
      check((original === "ready" || original === "running" ? "backlog" : original) === t.status,
        "/tasks/legacy_status", "task_status_mismatch");
    }
    if ("parent_task_id" in t) {
      check(index.tasks.get(t.parent_task_id)?.project_id === t.project_id, "/tasks/parent_task_id");
      children.set(t.parent_task_id, (children.get(t.parent_task_id) ?? 0)+1);
    }
    const deps = t.depends_on_task_ids ?? [];
    check(Array.isArray(deps), "/tasks/depends_on_task_ids");
    const links = "parent_task_id" in t ? [t.parent_task_id, ...deps] : deps;
    check(unique(links), "/tasks/depends_on_task_ids");
    edges.set(t.id, links);
    for (const id of links) {
      check(index.tasks.get(id)?.project_id === t.project_id, "/tasks/depends_on_task_ids");
      incoming.set(id, incoming.get(id)+1);
    }
  }
  // Match the server's single graph, including cycles crossing edge types.
  const ready = p.tasks.filter(t => !incoming.get(t.id));
  for (const t of ready) {
    for (const id of edges.get(t.id)) {
      incoming.set(id, incoming.get(id)-1);
      if (!incoming.get(id)) ready.push(index.tasks.get(id));
    }
  }
  check(ready.length === p.tasks.length, "/tasks", "dependency_cycle");
  const goals = p.tasks.filter(t => children.has(t.id)).map(t => ({ task_id: t.id, legacy_id: t.legacy_id,
    dedupe_key: dedupeKey(p.source_system, "goal", t.legacy_id), project_id: t.project_id, title: t.title,
    child_count: children.get(t.id), derived_status_rule: "children" }));
  check(equal(goals, p.goals), "/goals", "goal_mismatch");
}

function checkHistory(p, index, mapped, approval) {
  for (const r of p.runs) {
    check(["starting", "running", "waiting_for_approval", "succeeded", "failed", "timed_out", "cancelled"].includes(r.status), "/runs");
    for (const [field, cap] of Object.entries({ summary: 4000, feedback: 4000, failure_reason: 1000, prompt_excerpt: 2000,
      verify_stdout: 4000, verify_stderr: 4000, verify_command: 2048, branch_name: 255 })) {
      if (field in r) check(text(r[field], cap), "/runs");
    }
    check(index.tasks.get(r.task_id)?.project_id === r.project_id && int(r.attempt, 1, 10000) &&
      (r.tokens === undefined || int(r.tokens, 0, 1e9)) && (r.cost_usd === undefined ||
      (Number.isFinite(r.cost_usd) && r.cost_usd >= 0 && r.cost_usd <= 1e6)), "/runs");
  }
  for (const e of p.run_events) {
    const run = index.runs.get(e.run_id);
    check(run && run.task_id === e.task_id && run.project_id === e.project_id &&
      typeof e.type === "string" && /^[a-z][a-z0-9_.-]{0,99}$/.test(e.type) && e.payload !== undefined && bounded(JSON.stringify(e.payload), 16384), "/run_events");
  }
  for (const d of p.knowledge_documents) {
    check(text(d.source_status, 32) && (!("stable_key" in d) || (typeof d.stable_key === "string" &&
      canonicalKnowledgeKey(d.stable_key) === d.stable_key)), "/knowledge_documents");
    if ("tags" in d) check(Array.isArray(d.tags) && d.tags.length <= 32 && unique(d.tags) &&
      d.tags.every(tag => text(tag, 64)), "/knowledge_documents/tags");
    const active = approval && d.source_status.trim().toLowerCase() === "active";
    check(active ? d.status === "active" && equal(d.activation_approval, approval) :
      d.status === "proposed" && !("activation_approval" in d), "/knowledge_documents", "activation_mismatch");
    check(bounded(d.title, LIMITS.maxKnowledgeTitleBytes) && bounded(d.body, LIMITS.maxKnowledgeBodyBytes) &&
      bounded(d.summary ?? "", LIMITS.maxKnowledgeSummaryBytes) && (d.scope === "project" ? !d.role_key :
        d.scope === "role" && ["programmer", "reviewer", "orchestrator", "qa"].includes(d.role_key)), "/knowledge_documents");
    const citations = d.citations ?? [];
    check(Array.isArray(citations) && citations.length <= 16, "/knowledge_documents");
    for (const c of citations) {
      const ref = c.reference;
      check(bounded(ref, 2048) && (c.kind === "url" ? /^https?:\/\/\S+$/.test(ref) :
        c.kind === "project" ? ref === d.project_id : ["task", "run"].includes(c.kind) &&
        index[`${c.kind}s`].get(ref)?.project_id === d.project_id), "/knowledge_documents/citations");
    }
  }
  for (const study of p.design_studies) {
    if ("task_id" in study) check(index.tasks.get(study.task_id)?.project_id === study.project_id, "/design_studies");
    check(text(study.title, 200) && text(study.brief ?? "", 16000) &&
      ["draft", "brief_ready", "rendering", "awaiting_decision", "approved", "rejected"].includes(study.status), "/design_studies");
    for (const v of study.variants) {
      check(text(v.name, 200) && text(v.rationale ?? "", 4000) && int(v.round, 1, 1000) && int(v.index, 0, 100) &&
        ["pending", "ready", "approved", "rejected"].includes(v.status), "/design_studies/variants");
    }
    const variants = new Set(study.variants.map(v => v.id));
    for (const d of study.decisions) {
      check(text(d.feedback ?? "", 8000) && (d.decision !== "request_revision" || d.feedback?.trim()), "/design_studies/decisions");
      check(["approve_variant", "reject_variant", "approve_brief", "request_revision"].includes(d.decision) &&
        (d.variant_id ? variants.has(d.variant_id) && d.decision !== "approve_brief" : !d.decision.endsWith("_variant")) &&
        (!("decided_by" in d) || mapped.has(d.decided_by)), "/design_studies/decisions");
    }
  }
  for (const a of p.artifacts) {
    const run = index.runs.get(a.run_id);
    const study = index.design_studies.get(a.design_study_id);
    check(!("capture_id" in a) && !("round_id" in a) &&
      (!("task_id" in a) || index.tasks.get(a.task_id)?.project_id === a.project_id) &&
      (!("run_id" in a) || (run?.project_id === a.project_id && (!a.task_id || a.task_id === run.task_id))) &&
      (!("design_study_id" in a) || (study?.project_id === a.project_id &&
        (!study.task_id || !(a.task_id ?? run?.task_id) || study.task_id === (a.task_id ?? run?.task_id)))) &&
      (!("legacy_variant_id" in a) || study?.variants.some(v => v.legacy_id === a.legacy_variant_id)), "/artifacts");
  }
}

function checkShape(a, duration, pin) {
  const unit = x => Number.isFinite(x) && x >= 0 && x <= 1;
  const point = q => unit(q?.x) && unit(q?.y);
  const time = a.time;
  check(duration === null ? time === undefined : isPlainObject(time) && ("at_ms" in time ?
    int(time.at_ms, 0, duration) && Object.keys(time).length === 1 : int(time.start_ms, 0, duration) &&
    int(time.end_ms, time.start_ms+1, duration)), "/annotations/time");
  check(unit(a.style?.stroke_width) && a.style.stroke_width > 0 && a.style.opacity === 1 &&
    /^#[a-f0-9]{6}$/.test(a.style.color) && text(a.note ?? "", LIMITS.maxAnnotationNoteChars), "/annotations/style");
  switch (a.type) {
    case "pin": return point(a) && a.number === pin;
    case "arrow": return point(a.from) && point(a.to);
    case "freehand": return Array.isArray(a.points) && int(a.points.length, 2, 4096) && a.points.every(point) && a.closed === false;
    case "ellipse": case "rectangle": return point(a) && unit(a.width) && unit(a.height) && a.width > 0 && a.height > 0 &&
      a.x + a.width <= 1.000001 && a.y + a.height <= 1.000001;
    default: return false;
  }
}

function checkVisuals(p, index, mapped) {
  const sessions = new Map(p.captures.map(c => [c.task_id, c]));
  const files = new Map();
  check(sessions.size === p.captures.length && p.rounds.length === sessions.size, "/rounds");
  for (const a of p.artifacts) {
    const task = index.tasks.get(a.task_id);
    const capture = sessions.get(a.task_id);
    check(task?.project_id === a.project_id && a.capture_id === capture?.id && a.round_id === capture?.round_id &&
      !("run_id" in a) && !("design_study_id" in a) && a.legacy_id.startsWith(`${task.legacy_id}:`), "/artifacts");
    const suffix = a.legacy_id.slice(task.legacy_id.length+1);
    if (["legacy_review", "legacy_ai_prompt"].includes(a.kind)) {
      check(suffix === (a.kind === "legacy_review" ? "review_md" : "ai_prompt_md") && a.mime === "text/plain", "/artifacts");
      continue;
    }
    check(/^file:(0|[1-9]\d{0,8})$/.test(suffix) && ["screenshot", "video", "poster", "frame", "annotated_png", "trace", "contact_sheet"].includes(a.kind), "/artifacts");
    if (!files.has(a.task_id)) files.set(a.task_id, []);
    files.get(a.task_id).push({ index: Number(suffix.slice(5)), artifact: a });
  }
  const remaining = new Map(index.annotations);
  for (const c of p.captures) {
    const task = index.tasks.get(c.task_id);
    const round = index.rounds.get(c.round_id);
    check(task?.project_id === c.project_id && task.legacy_id === c.legacy_id && c.schema_version === 1 &&
      c.source === "extension" && c.created_at === task.legacy_created_at && timestamp(c.created_at) &&
      (c.created_by?.kind === "user" ? mapped.has(c.created_by.id) : equal(c.created_by, {kind: "system", id: "legacy-import:redline"})), "/captures");
    // Older v1 plans stored the submission on the task as legacy_updated_at.
    let intake = task.legacy_updated_at ?? c.created_at;
    if ("legacy_times" in c) {
      const source = c.legacy_times;
      const keys = ["submitted_at", "updated_at", "resolved_at"];
      fields(source, keys, "/captures/legacy_times");
      intake = source.submitted_at ?? c.created_at;
      check(keys.every(k => source[k] === null || (timestamp(source[k]) && source[k] >= c.created_at)) &&
        source.updated_at === (task.legacy_updated_at ?? null) &&
        (source.resolved_at === null || source.resolved_at >= intake), "/captures/legacy_times");
    }
    check(round?.capture_id === c.id && round.project_id === c.project_id && round.task_id === c.task_id &&
      round.legacy_id === c.legacy_id && round.schema_version === 1 && round.kind === "intake" && round.round_number === 1 &&
      round.previous_round_id === null && equal(round.created_by, c.created_by) &&
      round.created_at === intake && intake >= c.created_at, "/rounds");
    const media = c.media;
    fields(media, ["artifact_id", "sha256", "mime", "size_bytes", "width", "height", "duration_ms", "fps", "frame_count"], "/captures/media");
    fields(c.created_by, ["kind", "id"], "/captures/created_by");
    check(equal(c.viewport, { width: media.width, height: media.height, device_scale_factor: 1, scroll_x: 0, scroll_y: 0 }) &&
      media.frame_count === null && text(c.summary ?? "", LIMITS.maxCaptureSummaryChars) && round.summary === c.summary, "/captures");
    const ordered = (files.get(c.task_id) ?? []).sort((a, b) => a.index-b.index).map(f => f.artifact);
    const first = kind => ordered.find(a => a.kind === kind);
    const video = first("video");
    const primary = video ?? first("screenshot");
    check(primary && primary.id === media?.artifact_id && c.kind === primary.kind && media.mime === primary.mime &&
      media.sha256 === primary.sha256 && media.size_bytes === primary.size_bytes && int(media.width, 1, 100000) &&
      int(media.height, 1, 100000) && c.viewport?.width === media.width && c.viewport.height === media.height &&
      (video ? media.mime.startsWith("video/") && int(media.duration_ms, 1) && (media.fps === null ||
        (Number.isFinite(media.fps) && media.fps > 0 && media.fps <= 240)) :
        media.mime.startsWith("image/") && media.duration_ms === null && media.fps === null), "/captures/media");
    check(c.trace_artifact_id === first("trace")?.id, "/captures/trace_artifact_id");
    const expected = [first("annotated_png"), first("contact_sheet"), first("poster"), first("trace"), ...ordered.filter(a => a.kind === "frame")]
      .filter(Boolean).map(a => ({ artifact_id: a.id, sha256:a.sha256, kind: ["poster", "frame"].includes(a.kind) ? "screenshot" : a.kind }))
      .sort((a, b) => compareStrings(a.kind, b.kind) || compareStrings(a.artifact_id, b.artifact_id));
    check(equal(round.artifacts, expected), "/rounds/artifacts");
    check(Array.isArray(c.annotations), "/captures/annotations");
    let pins = 0;
    for (const a of c.annotations) {
      const prefix = `${c.legacy_id}:annotation:`;
      if (a.type === "pin") pins++;
      check(equal(remaining.get(a.id), a) && a.legacy_id.startsWith(prefix) && /^(0|[1-9]\d{0,8})$/.test(a.legacy_id.slice(prefix.length)) &&
        checkShape(a, media.duration_ms, pins), "/annotations");
      remaining.delete(a.id);
    }
  }
  check(!remaining.size, "/annotations");
}

function checkManifest(p, m) {
  check(equal(p.artifacts, m.artifacts) && Array.isArray(m.blobs), "/artifact-manifest/artifacts", "artifact_manifest_mismatch");
  const blobs = new Map();
  const types = new Map();
  let total = 0;
  for (const a of p.artifacts) {
    fields(a, ["id", "legacy_id", "dedupe_key", "project_id", "task_id", "run_id", "capture_id", "round_id", "kind", "filename", "mime",
      "size_bytes", "sha256", "storage_key", "design_study_id", "legacy_variant_id", "legacy_created_at"], "/artifacts");
    check(mimeCap(a.mime), "/artifacts", "unsupported_artifact_mime");
    check(a.size_bytes !== 0, "/artifacts", "artifact_empty");
    check(text(a.kind, 64) && typeof a.filename === "string" && /^[A-Za-z0-9_-][A-Za-z0-9_.-]{0,119}$/.test(a.filename) &&
      int(a.size_bytes, 1, mimeCap(a.mime)) && typeof a.sha256 === "string" && /^sha256:[a-f0-9]{64}$/.test(a.sha256) &&
      a.storage_key === storageKeyForSha256Hex(a.sha256.slice(7)), "/artifacts", "invalid_artifact_key");
    const {storage_key, sha256, size_bytes} = a;
    if (!blobs.has(storage_key)) {
      total += size_bytes;
      types.set(storage_key, a.mime);
      blobs.set(storage_key, {storage_key, sha256, size_bytes, path: `artifacts/${storage_key}`});
    }
    check(blobs.get(storage_key).size_bytes === size_bytes && types.get(storage_key) === a.mime, "/artifacts", "artifact_manifest_mismatch");
  }
  check(total <= MAX_BUNDLE_BYTES && blobs.size === m.blobs.length, "/artifact-manifest/blobs", "artifact_manifest_mismatch");
  for (const b of m.blobs) {
    check(equal(b, blobs.get(b.storage_key)), "/artifact-manifest/blobs", "artifact_manifest_mismatch");
    blobs.delete(b.storage_key);
  }
  check(equal(m.counts, { artifacts: p.artifacts.length, blobs: m.blobs.length, total_bytes: total }), "/artifact-manifest/counts", "count_mismatch");
}

function checkCounts(p, m, plan, redline) {
  const {source, import: counts} = plan.counts;
  const skipped = code => plan.warnings.filter(w => w.code === code).length;
  const mapped = p.accounts.filter(a => a.status === "mapped").length;
  const proposed = p.knowledge_documents.filter(d => d.status === "proposed").length;
  const expected = Object.fromEntries(collections.map(name => [name, p[name].length]));
  expected.accounts = {mapped, unmapped: p.accounts.length-mapped};
  expected.memberships = {mapped: p.memberships.length, skipped: skipped("unmapped_account_membership_skipped")};
  expected.knowledge_documents = {proposed, active: p.knowledge_documents.length-proposed,
    skipped: skipped("knowledge_noncurrent_skipped") + skipped("knowledge_role_scope_unsupported")};
  expected.artifact_bytes = m.counts.total_bytes;
  expected.artifact_blobs = m.blobs.length;
  expected.warnings = plan.warnings.length;
  const sourceKeys = redline ? ["projects", "sessions", "files", "annotations"] :
    ["projects", "roles", "accounts", "memberships", "tasks", "runs", "run_events", "knowledge_documents", "design_studies", "artifacts"];
  fields(source, sourceKeys, "/counts/source");
  check(Object.keys(source).length === sourceKeys.length && Object.values(source).every(v => int(v)) && source.projects === p.projects.length, "/counts/source", "count_mismatch");
  if (redline) {
    check(source.sessions === p.tasks.length && source.annotations >= p.annotations.length &&
      source.files === p.artifacts.filter(a => !a.kind.startsWith("legacy_")).length + skipped("unsupported_file_role_skipped"), "/counts/source", "count_mismatch");
  } else {
    expected.design_variants = p.design_studies.reduce((sum, s) => sum+s.variants.length, 0);
    expected.design_decisions = p.design_studies.reduce((sum, s) => sum+s.decisions.length, 0);
    expected.design_decisions_skipped = skipped("legacy_design_decision_skipped");
    for (const key of ["accounts", "tasks", "runs", "run_events", "artifacts", "design_studies"]) {
      check(source[key] === p[key].length, `/counts/source/${key}`, "count_mismatch");
    }
    // The converter may synthesize at most one membership per project owner.
    const outcomes = p.memberships.length + expected.memberships.skipped + skipped("duplicate_membership_merged");
    const owners = p.projects.filter(project => Object.hasOwn(project, "legacy_owner_account_id")).length;
    check(source.memberships <= outcomes && outcomes - source.memberships <= owners,
      "/counts/source/memberships", "count_mismatch");
    check(source.knowledge_documents === p.knowledge_documents.length + expected.knowledge_documents.skipped, "/counts/source", "count_mismatch");
  }
  check(equal(counts, expected), "/counts/import", "count_mismatch");
}

export function checkBundle(p, m, plan) {
  try {
    const redline = p.source_system === "redline";
    check((redline || p.source_system === "agentatrium") && p.source_schema === `atrium.legacy.${p.source_system}.export.v1` &&
      timestamp(p.source_exported_at) && p.id_namespace === ID_NAMESPACE && plan.import_format.payload_schema === p.schema &&
      plan.import_format.artifact_manifest_schema === m.schema, "/source_system", "source_mismatch");
    const common = ["schema", "source_system", "source_schema", "source_exported_at"];
    fields(p, [...common, "policy", "id_namespace", ...collections], "/");
    fields(m, [...common, "artifacts", "blobs", "counts"], "/artifact-manifest");
    fields(plan, [...common, "deterministic", "import_format", "options", "counts", "redactions", "warnings", "id_map", "outputs"], "/import-plan");
    fields(plan.options, ["knowledge_activation", "user_map_entries"], "/options");
    fields(plan.outputs, ["payload_file", "artifact_manifest_file", "plan_file", "payload_sha256", "artifact_manifest_sha256"], "/outputs");
    fields(plan.import_format, ["payload_schema", "artifact_manifest_schema"], "/import_format");
    fields(plan.counts, ["source", "import"], "/counts");
    const approval = plan.options.knowledge_activation;
    if (approval) fields(approval, ["approved_by_label"], "/options");
    check(equal(p.policy, {
      accounts: redline ? "existing_accounts_only_user_map_no_passwords_no_login_created" : "map_existing_by_user_map_only_unmapped_disabled_no_passwords",
      memberships: redline ? "not_imported_owner_sets_memberships_manually" : "least_privilege_mapped_or_skipped",
      knowledge_default_status: "proposed",
      ...(redline ? {redline_sessions: "tasks_plus_visual_capture_intake_round_annotations_artifacts"} : {knowledge_activation: approval}),
      task_active_statuses_not_autoqueued: true,
      legacy_secrets_stripped: true,
      legacy_host_paths_omitted: true,
    }), "/policy");
    check(int(plan.options.user_map_entries) && (approval === null || (!redline && text(approval.approved_by_label, 120) &&
      approval.approved_by_label.trim())), "/policy");
    const r = plan.redactions;
    const patterns = Object.entries(r.secret_patterns);
    fields(r, ["secret_patterns", "total", "secret_fields_dropped", "secret_pattern_matches", "host_paths_redacted", "strings_redacted"], "/redactions");
    check(isPlainObject(r.secret_patterns) && patterns.every(([key, n]) => isRedactionKind(key) && int(n)) &&
      int(r.secret_fields_dropped) && int(r.host_paths_redacted) && int(r.strings_redacted) &&
      r.secret_pattern_matches === patterns.reduce((sum, [, n]) => sum+n, 0) &&
      r.total === r.secret_fields_dropped+r.host_paths_redacted+r.secret_pattern_matches, "/redactions");
    check(Array.isArray(plan.warnings) && !unsafeJson(plan.warnings) && !unsafeJson(plan.options), "/import-plan", "secret_detected");
    for (const w of plan.warnings) {
      fields(w, ["code", "entity", "legacy_id", "path", "detail"], "/warnings");
      check(text(w.code, 128) && text(w.entity, 64) && text(w.path, 512) && text(w.legacy_id, 321) && text(w.detail ?? "", 128), "/warnings");
    }
    const index = identities(p, plan);
    for (const key of collections) {
      check(!unsafeJson(p[key]), `/${key}`, "secret_detected");
      if (!["projects", "accounts", "annotations"].includes(key)) {
        check(p[key].every(row => index.projects.has(row.project_id)), `/${key}`, "unknown_project_reference");
      }
    }
    for (const row of p.projects) {
      check(text(row.default_branch, 120) && /^[A-Za-z0-9_-][A-Za-z0-9._/-]*$/.test(row.default_branch) &&
        !row.default_branch.includes("..") && text(row.verify_command ?? "", 2048) && text(row.description ?? "", 4000), "/projects");
    }
    check(unique(p.projects.map(row => row.slug)) && p.projects.every(row => isValidSlug(row.slug) && text(row.name, 120) &&
      ["active", "archived"].includes(row.status) && ["human_approval", "full_autonomy"].includes(row.review_policy)), "/projects");
    const mapped = checkAccounts(p, index);
    checkTasks(p, index);
    if (redline) {
      check(p.projects.length && ![p.memberships, p.runs, p.run_events, p.design_studies, p.knowledge_documents].some(rows => rows.length), "/projects");
      checkVisuals(p, index, mapped);
    } else {
      check(!p.captures.length && !p.rounds.length && !p.annotations.length, "/captures");
      checkHistory(p, index, mapped, approval);
    }
    checkManifest(p, m);
    checkCounts(p, m, plan, redline);
    return [];
  } catch (issue) {
    return [isPlainObject(issue) && issue.code ? issue : {code: "invalid_bundle", path: "/", message: "Malformed bundle structure."}];
  }
}

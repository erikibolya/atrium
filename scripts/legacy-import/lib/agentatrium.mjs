// AgentAtrium sanitized export -> Atrium import payload converter.
// Supported source schema: atrium.legacy.agentatrium.export.v1 (see docs/cutover/LEGACY_IMPORT.md).

import {
  ID_NAMESPACE,
  compareStrings,
  isPlainObject,
  normalizeTimestamp,
  slugify,
  deduplicateSlug,
  isValidSlug,
} from "./util.mjs";
import {
  checkRecordFields,
  normalizeEnum,
  optionalArray,
  optionalBoolean,
  optionalInteger,
  optionalNumber,
  optionalString,
  rejectUnknownTopLevel,
  requireArray,
  requireObject,
  requireString,
  validateLegacyId,
  validateSchema,
  safeFieldName,
} from "./validate.mjs";
import { createContext, sortErrors, sortWarnings, LIMITS } from "./context.mjs";
import { createArtifactStore } from "./artifacts.mjs";
import { sanitizeJsonValue } from "./sanitize.mjs";

const SOURCE_SCHEMA = "atrium.legacy.agentatrium.export.v1";
const SOURCE_SYSTEM = "agentatrium";
const PAYLOAD_SCHEMA = "atrium.legacy-import.payload.v1";
const PLAN_SCHEMA = "atrium.legacy-import.plan.v1";

const TOP_LEVEL = new Set([
  "schema",
  "exported_at",
  "accounts",
  "projects",
  "memberships",
  "roles",
  "tasks",
  "runs",
  "run_events",
  "knowledge_documents",
  "design_studies",
  "artifacts",
]);

const TASK_STATUS = {
  backlog: "backlog",
  ready: "backlog",
  running: "backlog",
  review: "review",
  blocked: "blocked",
  done: "done",
  cancelled: "cancelled",
};

const TASK_KIND = {
  implementation: "implementation",
  designstudy: "design_study",
  design_study: "design_study",
  audit: "audit",
  visualtask: "visual_task",
  visual_task: "visual_task",
};

const RUN_STATUS = {
  starting: "starting",
  running: "running",
  waitingforapproval: "waiting_for_approval",
  waiting_for_approval: "waiting_for_approval",
  succeeded: "succeeded",
  failed: "failed",
  timedout: "timed_out",
  timed_out: "timed_out",
  cancelled: "cancelled",
};

const DESIGN_STUDY_STATUS = {
  draft: "draft",
  briefapproved: "brief_ready",
  brief_approved: "brief_ready",
  brief_ready: "brief_ready",
  generating: "rendering",
  rendering: "rendering",
  review: "awaiting_decision",
  revisionrequested: "draft",
  revision_requested: "draft",
  awaiting_decision: "awaiting_decision",
  approved: "approved",
  rejected: "rejected",
  cancelled: "rejected",
  canceled: "rejected",
};

const DESIGN_VARIANT_STATUS = {
  pending: "pending",
  rendered: "ready",
  ready: "ready",
  invalid: "rejected",
  selected: "approved",
  approved: "approved",
  rejected: "rejected",
};

const CITATION_KINDS = new Set(["project", "task", "run", "artifact", "url"]);
const RESERVED_KNOWLEDGE_KEYS = new Set([
  "project-guidelines",
  "role-guidelines-programmer",
  "role-guidelines-reviewer",
  "role-guidelines-orchestrator",
]);

function normalizeKey(value) {
  return String(value ?? "").trim().toLowerCase().replace(/[\s-]+/g, "_");
}

function isValidUuidV7String(value) {
  return typeof value === "string" && /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(value);
}

function sanitizeUrl(raw, ctx, path, { entity, legacyId, allowGit = false, max = 4096 } = {}) {
  if (typeof raw !== "string") return null;
  const cleaned = ctx.redactor.redactText(raw.trim());
  if (!cleaned || cleaned.length > max || /\s/.test(cleaned)) {
    ctx.addWarning("invalid_url_omitted", { path, entity, legacy_id: legacyId });
    return null;
  }
  const allowedPrefix = (allowGit
    ? ["https://", "http://", "ssh://", "git@"]
    : ["http://", "https://"]);
  if (!allowedPrefix.some((prefix) => cleaned.startsWith(prefix))) {
    ctx.addWarning(allowGit ? "unsupported_repository_url_omitted" : "invalid_url_omitted", {
      path,
      entity,
      legacy_id: legacyId,
    });
    return null;
  }
  return cleaned;
}

function normalizeRoleName(value) {
  if (typeof value !== "string") return null;
  const normalized = value.trim().toLowerCase().replace(/[^a-z0-9_-]+/g, "-").replace(/^-+|-+$/g, "");
  if (!normalized || normalized.length > 64) return null;
  return normalized;
}

function optionalTimestamp(value, path, ctx) {
  if (value === undefined || value === null) return undefined;
  const normalized = normalizeTimestamp(value, path, ctx.errors);
  return normalized ?? undefined;
}

function validEmail(value) {
  return typeof value === "string" && value.length <= 254 && /^[^\s@]+@[^\s@]+$/.test(value.trim());
}

export function canonicalKnowledgeKey(value) {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  if (!/^[a-z0-9](?:[a-z0-9-]{0,62}[a-z0-9])?$/.test(trimmed) || trimmed.includes("--")) return null;
  if (RESERVED_KNOWLEDGE_KEYS.has(trimmed)) return null;
  return trimmed;
}

export function convertAgentAtrium(rawExport, options = {}) {
  const errors = [];
  if (!isPlainObject(rawExport)) {
    return {
      ok: false,
      errors: [{ code: "invalid_type", path: "/", message: "Legacy export must be a JSON object." }],
      warnings: [],
      redactions: {},
    };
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

  // --- roles map (used to resolve role names; role prompts are never copied) ---
  const roleNames = new Map();
  const rolesRaw = optionalArray(rawExport.roles, "/roles", ctx.errors);
  sourceCounts.roles = rolesRaw.length;
  const ROLE_FIELDS = new Set(["id", "name", "agent_name", "model", "permissions_json", "system_prompt", "team_id"]);
  rolesRaw.forEach((record, index) => {
    const path = `/roles/${index}`;
    if (!isPlainObject(record)) {
      ctx.addError("invalid_type", path, "Role record must be an object.");
      return;
    }
    if (!validateLegacyId(record.id, `${path}/id`, ctx.errors, "role id")) return;
    if (roleNames.has(record.id)) {
      ctx.addError("duplicate_legacy_id", `${path}/id`, "Duplicate legacy role id.");
      return;
    }
    checkRecordFields(record, ROLE_FIELDS, path, ctx, "role", record.id);
    if (typeof record.name !== "string" || !record.name.trim()) {
      ctx.addError("required", `${path}/name`, "Role name is required.");
      return;
    }
    roleNames.set(record.id, record.name);
  });

  // --- accounts ---
  const ACCOUNT_FIELDS = new Set([
    "id", "email", "display_name", "global_role", "role", "status", "deactivated_at", "created_at",
  ]);
  const accounts = [];
  const accountById = new Map();
  const mappedTargets = new Set();
  const accountsRaw = optionalArray(rawExport.accounts, "/accounts", ctx.errors);
  sourceCounts.accounts = accountsRaw.length;
  const accountCounts = { mapped: 0, unmapped: 0 };
  accountsRaw.forEach((record, index) => {
    const path = `/accounts/${index}`;
    if (!isPlainObject(record)) {
      ctx.addError("invalid_type", path, "Account record must be an object.");
      return;
    }
    if (!validateLegacyId(record.id, `${path}/id`, ctx.errors, "account id")) return;
    if (accountById.has(record.id)) {
      ctx.addError("duplicate_legacy_id", `${path}/id`, "Duplicate legacy account id.");
      return;
    }
    checkRecordFields(record, ACCOUNT_FIELDS, path, ctx, "account", record.id);
    const emailRaw = optionalString(record.email, `${path}/email`, ctx.errors, { max: 254 });
    let email = null;
    if (emailRaw !== null && emailRaw.trim()) {
      if (!validEmail(emailRaw)) {
        ctx.addError("invalid_email", `${path}/email`, "Email address is invalid.");
      } else {
        email = ctx.redactor.redactText(emailRaw.trim().toLowerCase());
      }
    }
    const displayNameRaw = optionalString(record.display_name, `${path}/display_name`, ctx.errors, { max: 120 });
    const displayName = displayNameRaw !== null ? ctx.cleanText(displayNameRaw, { path: `${path}/display_name`, entity: "account", legacy_id: record.id, maxChars: 120, field: "display_name" }) : "";
    const legacyRoleRaw = record.global_role ?? record.role;
    let legacyGlobalRole = "member";
    if (legacyRoleRaw !== undefined && legacyRoleRaw !== null) {
      const normalized = normalizeEnum(legacyRoleRaw, `${path}/global_role`, ctx.errors, { user: "member", member: "member", admin: "admin", owner: "owner" }, "global role");
      if (normalized) legacyGlobalRole = normalized;
    }
    if (legacyGlobalRole === "admin" || legacyGlobalRole === "owner") {
      ctx.addWarning("legacy_global_admin_not_granted", { entity: "account", legacy_id: record.id, path });
    }
    const mappedAccountId = ctx.mapAccount({ id: record.id, email });
    // A shared map may contain aliases for other snapshots. Only resolved
    // identities in this source must be one-to-one, even without memberships.
    if (mappedAccountId && mappedTargets.has(mappedAccountId)) {
      ctx.addError("ambiguous_account_mapping", path,
        "Multiple legacy accounts map to one target account. Review the user map.");
      return;
    }
    if (mappedAccountId) mappedTargets.add(mappedAccountId);
    if (mappedAccountId) accountCounts.mapped += 1;
    else accountCounts.unmapped += 1;
    const createdAt = optionalTimestamp(record.created_at, `${path}/created_at`, ctx);
    const account = {
      legacy_id: record.id,
      legacy_dedupe_key: ctx.key("account", record.id),
      ...(email ? { email } : {}),
      display_name: displayName,
      legacy_global_role: legacyGlobalRole,
      status: mappedAccountId ? "mapped" : "unmapped_disabled",
      mapped_account_id: mappedAccountId,
      ...(createdAt ? { legacy_created_at: createdAt } : {}),
    };
    accounts.push(account);
    accountById.set(record.id, { ...account, legacyEmail: emailRaw });
  });
  if (ctx.errors.some(e => e.code === "ambiguous_account_mapping")) {
    return { ok: false, errors: sortErrors(ctx.errors), warnings: [], redactions: ctx.redactor.summary() };
  }
  accounts.sort((a, b) => compareStrings(a.legacy_id, b.legacy_id));

  // --- projects ---
  const PROJECT_FIELDS = new Set([
    "id", "name", "slug", "description", "repository_url", "repo_path", "repository_path",
    "default_branch", "verify_command", "setup_command", "review_mode", "review_policy",
    "status", "archived_at", "owner_account_id", "budget_usd", "daily_budget_usd",
    "created_at", "updated_at",
  ]);
  const projects = [];
  const projectIds = new Map();
  const usedSlugs = new Set();
  const projectsRaw = optionalArray(rawExport.projects, "/projects", ctx.errors);
  sourceCounts.projects = projectsRaw.length;
  const REVIEW_POLICY = {
    human: "human_approval",
    human_approval: "human_approval",
    humanapproval: "human_approval",
    autonomous: "full_autonomy",
    full_autonomy: "full_autonomy",
    fullautonomy: "full_autonomy",
  };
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
    const nameRaw = requireString(record.name, `${path}/name`, ctx.errors, { max: 120, allowEmpty: false });
    if (nameRaw === null) return;
    const name = ctx.cleanText(nameRaw.trim(), { path: `${path}/name`, entity: "project", legacy_id: record.id, maxChars: 120, field: "name" });
    const id = recordId("project", record.id);
    let slug = typeof record.slug === "string" && isValidSlug(record.slug.trim())
      ? record.slug.trim()
      : slugify(name, `project-${id.slice(0, 8)}`);
    if (usedSlugs.has(slug)) {
      slug = deduplicateSlug(slug, id, usedSlugs);
      ctx.addWarning("project_slug_deduplicated", { entity: "project", legacy_id: record.id, path: `${path}/slug` });
    }
    usedSlugs.add(slug);
    let repositoryUrl = null;
    if (record.repository_url !== undefined && record.repository_url !== null) {
      const candidate = String(record.repository_url).trim();
      if (/^[A-Za-z]:[\\/]|^\\\\|^file:\/\//.test(candidate)) {
        ctx.addWarning("host_repo_path_omitted", { entity: "project", legacy_id: record.id, path: `${path}/repository_url` });
      } else {
        repositoryUrl = sanitizeUrl(candidate, ctx, `${path}/repository_url`, { entity: "project", legacyId: record.id, allowGit: true, max: 2048 });
      }
    }
    if (record.repo_path !== undefined || record.repository_path !== undefined) {
      ctx.addWarning("host_repo_path_omitted", { entity: "project", legacy_id: record.id, path: `${path}/repo_path` });
    }
    const defaultBranch = optionalString(record.default_branch, `${path}/default_branch`, ctx.errors, { max: 120 });
    const branch = defaultBranch && /^[A-Za-z0-9._/-]+$/.test(defaultBranch.trim()) ? defaultBranch.trim() : "dev";
    let verifyCommand = optionalString(record.verify_command, `${path}/verify_command`, ctx.errors, { max: 2048 });
    if (verifyCommand !== null) {
      verifyCommand = ctx.cleanText(verifyCommand, { path: `${path}/verify_command`, entity: "project", legacy_id: record.id, maxChars: 2048, field: "verify_command" });
      ctx.addWarning("verify_command_preserved_review_required", { entity: "project", legacy_id: record.id, path: `${path}/verify_command` });
    }
    let reviewPolicy = "human_approval";
    const reviewRaw = record.review_policy ?? record.review_mode;
    if (reviewRaw !== undefined && reviewRaw !== null) {
      const mapped = normalizeEnum(reviewRaw, `${path}/review_policy`, ctx.errors, REVIEW_POLICY, "review policy");
      if (mapped) reviewPolicy = mapped;
    }
    let status = "active";
    if (record.archived_at !== undefined && record.archived_at !== null) status = "archived";
    if (record.status !== undefined && record.status !== null) {
      const normalizedStatus = normalizeEnum(record.status, `${path}/status`, ctx.errors, { active: "active", archived: "archived" }, "project status");
      if (normalizedStatus) status = normalizedStatus;
    }
    const archivedAt = optionalTimestamp(record.archived_at, `${path}/archived_at`, ctx);
    const createdAt = optionalTimestamp(record.created_at, `${path}/created_at`, ctx);
    const updatedAt = optionalTimestamp(record.updated_at, `${path}/updated_at`, ctx);
    const ownerAccountId = typeof record.owner_account_id === "string" ? record.owner_account_id : null;
    if (ownerAccountId && !accountById.has(ownerAccountId)) {
      ctx.addWarning("missing_owner_account_skipped", { entity: "project", legacy_id: record.id, path: `${path}/owner_account_id` });
    }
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
      ...(repositoryUrl ? { repository_url: repositoryUrl } : {}),
      ...(verifyCommand ? { verify_command: verifyCommand } : {}),
      review_policy: reviewPolicy,
      status,
      ...(archivedAt ? { legacy_archived_at: archivedAt } : {}),
      ...(accountById.has(ownerAccountId) ? { legacy_owner_account_id: ownerAccountId } : {}),
      ...(createdAt ? { legacy_created_at: createdAt } : {}),
      ...(updatedAt ? { legacy_updated_at: updatedAt } : {}),
    };
    projects.push(project);
    projectIds.set(record.id, { id, ownerAccountId, raw: record });
  });
  projects.sort((a, b) => compareStrings(a.id, b.id));

  // --- memberships (including mapped project owner) ---
  const MEMBERSHIP_FIELDS = new Set(["id", "project_id", "account_id", "role", "can_review", "created_at", "updated_at"]);
  const membershipRoleRank = { viewer: 1, tester: 2, member: 3, manager: 4 };
  const membershipByKey = new Map();
  const membershipsRaw = optionalArray(rawExport.memberships, "/memberships", ctx.errors);
  sourceCounts.memberships = membershipsRaw.length;
  let membershipMappedCount = 0;
  let membershipSkippedCount = 0;
  function addMembership(legacyProjectId, legacyAccountId, role, path, implicitOwner = false) {
    if (!projectIds.has(legacyProjectId)) {
      ctx.addError("unknown_project_reference", path, "Membership references an unknown project.");
      return;
    }
    if (!accountById.has(legacyAccountId)) {
      ctx.addError("unknown_account_reference", path, "Membership references an unknown account.");
      return;
    }
    const account = accountById.get(legacyAccountId);
    if (!account.mapped_account_id) {
      membershipSkippedCount += 1;
      ctx.addWarning("unmapped_account_membership_skipped", {
        entity: "membership",
        legacy_id: `${legacyProjectId}:${legacyAccountId}`,
        path,
      });
      return;
    }
    const key = `${legacyProjectId}\0${legacyAccountId}`;
    const combinedKey = `${legacyProjectId}:${legacyAccountId}`;
    const existing = membershipByKey.get(key);
    if (existing) {
      if (membershipRoleRank[role] > membershipRoleRank[existing.role]) existing.role = role;
      // Only duplicate source rows count towards the membership inventory.
      if (!implicitOwner) ctx.addWarning("duplicate_membership_merged", { entity: "membership", legacy_id: combinedKey, path });
      return;
    }
    const membership = {
      project_id: projectIds.get(legacyProjectId).id,
      legacy_project_id: legacyProjectId,
      legacy_account_id: legacyAccountId,
      account_id: account.mapped_account_id,
      role,
      status: "mapped",
      dedupe_key: ctx.key("membership", combinedKey),
    };
    membershipByKey.set(key, membership);
    membershipMappedCount += 1;
  }
  membershipsRaw.forEach((record, index) => {
    const path = `/memberships/${index}`;
    if (!isPlainObject(record)) {
      ctx.addError("invalid_type", path, "Membership record must be an object.");
      return;
    }
    checkRecordFields(record, MEMBERSHIP_FIELDS, path, ctx, "membership", typeof record.id === "string" ? record.id : "");
    if (!validateLegacyId(record.project_id, `${path}/project_id`, ctx.errors, "project id")) return;
    if (!validateLegacyId(record.account_id, `${path}/account_id`, ctx.errors, "account id")) return;
    let role = null;
    if (record.role !== undefined && record.role !== null) {
      role = normalizeEnum(record.role, `${path}/role`, ctx.errors, {
        viewer: "viewer",
        tester: "tester",
        member: "member",
        developer: "member",
        manager: "manager",
        owner: "manager",
      }, "membership role");
    }
    const canReview = optionalBoolean(record.can_review, `${path}/can_review`, ctx.errors);
    if (role === null) {
      if (canReview === true) role = "member";
      else {
        role = "viewer";
        ctx.addWarning("legacy_member_without_review_mapped_to_viewer", {
          entity: "membership",
          legacy_id: `${record.project_id}:${record.account_id}`,
          path: `${path}/can_review`,
        });
      }
    } else if (role === "member" && canReview === false) {
      role = "viewer";
      ctx.addWarning("legacy_member_without_review_mapped_to_viewer", {
        entity: "membership",
        legacy_id: `${record.project_id}:${record.account_id}`,
        path: `${path}/can_review`,
      });
    }
    addMembership(record.project_id, record.account_id, role, path);
  });
  // Ensure mapped legacy project owners have a manager membership (least privilege manager, never global admin).
  for (const [legacyProjectId, project] of projectIds) {
    if (!project.ownerAccountId) continue;
    if (!accountById.has(project.ownerAccountId)) continue;
    addMembership(legacyProjectId, project.ownerAccountId, "manager", "/projects", true);
  }
  const memberships = [...membershipByKey.values()].sort((a, b) =>
    compareStrings(a.project_id, b.project_id) || compareStrings(a.account_id, b.account_id));
  // Recompute mapped count after owner memberships.
  membershipMappedCount = memberships.length;

  // --- tasks ---
  const TASK_FIELDS = new Set([
    "id", "project_id", "parent_task_id", "parent_id", "title", "description", "acceptance_criteria",
    "status", "kind", "priority", "role_id", "role_key", "max_attempts", "agent_attempts",
    "attempts", "infrastructure_attempts", "budget_usd", "depends_on_task_ids", "depends_on",
    "work_scope", "created_at", "updated_at", "completed_at", "retry_guidance", "stop_detail",
  ]);
  const tasksRaw = optionalArray(rawExport.tasks, "/tasks", ctx.errors);
  sourceCounts.tasks = tasksRaw.length;
  const taskIds = new Map();
  const taskRecords = [];
  const taskFieldCounts = { readyDowngraded: 0, runningDowngraded: 0 };
  tasksRaw.forEach((record, index) => {
    const path = `/tasks/${index}`;
    if (!isPlainObject(record)) {
      ctx.addError("invalid_type", path, "Task record must be an object.");
      return;
    }
    if (!validateLegacyId(record.id, `${path}/id`, ctx.errors, "task id")) return;
    if (taskIds.has(record.id)) {
      ctx.addError("duplicate_legacy_id", `${path}/id`, "Duplicate legacy task id.");
      return;
    }
    checkRecordFields(record, TASK_FIELDS, path, ctx, "task", record.id);
    if (!validateLegacyId(record.project_id, `${path}/project_id`, ctx.errors, "project id")) return;
    if (!projectIds.has(record.project_id)) {
      ctx.addError("unknown_project_reference", `${path}/project_id`, "Task references an unknown project.");
      return;
    }
    const titleRaw = requireString(record.title, `${path}/title`, ctx.errors, { trim: true, allowEmpty: false, max: 10000 });
    if (titleRaw === null) return;
    const title = ctx.cleanText(titleRaw, { path: `${path}/title`, entity: "task", legacy_id: record.id, maxChars: LIMITS.maxTaskTitleChars, field: "title" });
    if (!title.trim()) {
      ctx.addError("required", `${path}/title`, "Task title must not be empty.");
      return;
    }
    const statusRaw = requireString(record.status, `${path}/status`, ctx.errors, { allowEmpty: false, max: 64 });
    if (statusRaw === null) return;
    const status = normalizeEnum(statusRaw, `${path}/status`, ctx.errors, TASK_STATUS, "task status");
    if (!status) return;
    const legacyStatus = normalizeKey(statusRaw);
    if (legacyStatus === "ready") {
      taskFieldCounts.readyDowngraded += 1;
      ctx.addWarning("legacy_ready_mapped_to_backlog_to_avoid_autoqueue", { entity: "task", legacy_id: record.id, path: `${path}/status` });
    } else if (legacyStatus === "running") {
      taskFieldCounts.runningDowngraded += 1;
      ctx.addWarning("legacy_running_mapped_to_backlog_to_avoid_autoqueue", { entity: "task", legacy_id: record.id, path: `${path}/status` });
    }
    const kindRaw = record.kind === undefined || record.kind === null ? "implementation" : requireString(record.kind, `${path}/kind`, ctx.errors, { allowEmpty: false, max: 64 });
    if (kindRaw === null) return;
    const kind = normalizeEnum(kindRaw, `${path}/kind`, ctx.errors, TASK_KIND, "task kind");
    if (!kind) return;
    const priority = optionalInteger(record.priority, `${path}/priority`, ctx.errors, { min: -1_000_000, max: 1_000_000 }) ?? 0;
    const maxAttempts = optionalInteger(record.max_attempts, `${path}/max_attempts`, ctx.errors, { min: 1, max: 50 }) ?? 3;
    const attemptsUsed = optionalInteger(record.agent_attempts ?? record.attempts, `${path}/attempts`, ctx.errors, { min: 0, max: 1000 }) ?? 0;
    const infrastructureAttempts = optionalInteger(record.infrastructure_attempts, `${path}/infrastructure_attempts`, ctx.errors, { min: 0, max: 1000 }) ?? 0;
    let roleKey = null;
    if (typeof record.role_key === "string") {
      roleKey = normalizeRoleName(record.role_key);
    } else if (typeof record.role_id === "string" && roleNames.has(record.role_id)) {
      roleKey = normalizeRoleName(roleNames.get(record.role_id));
    } else if (record.role_id !== undefined && record.role_id !== null) {
      ctx.addWarning("unknown_role_reference_skipped", { entity: "task", legacy_id: record.id, path: `${path}/role_id` });
    }
    const description = record.description === undefined || record.description === null ? null
      : ctx.cleanText(record.description, { path: `${path}/description`, entity: "task", legacy_id: record.id, maxChars: LIMITS.maxTaskTextChars, field: "description" });
    const acceptance = record.acceptance_criteria === undefined || record.acceptance_criteria === null ? null
      : ctx.cleanText(record.acceptance_criteria, { path: `${path}/acceptance_criteria`, entity: "task", legacy_id: record.id, maxChars: LIMITS.maxTaskTextChars, field: "acceptance_criteria" });
    const retryGuidance = record.retry_guidance === undefined || record.retry_guidance === null ? null
      : ctx.cleanText(record.retry_guidance, { path: `${path}/retry_guidance`, entity: "task", legacy_id: record.id, maxChars: LIMITS.maxTaskTextChars, field: "retry_guidance" });
    const workScope = optionalString(record.work_scope, `${path}/work_scope`, ctx.errors, { max: 128 });
    const budgetUsd = optionalNumber(record.budget_usd, `${path}/budget_usd`, ctx.errors, { min: 0, max: 1_000_000 });
    const parentLegacyId = record.parent_task_id ?? record.parent_id ?? null;
    if (parentLegacyId !== null) validateLegacyId(parentLegacyId, `${path}/parent_task_id`, ctx.errors, "parent task id");
    const dependsRaw = record.depends_on_task_ids ?? record.depends_on ?? [];
    const dependsIds = optionalArray(dependsRaw, `${path}/depends_on_task_ids`, ctx.errors);
    dependsIds.forEach((dep, depIndex) => validateLegacyId(dep, `${path}/depends_on_task_ids/${depIndex}`, ctx.errors, "dependency task id"));
    const createdAt = optionalTimestamp(record.created_at, `${path}/created_at`, ctx);
    const updatedAt = optionalTimestamp(record.updated_at, `${path}/updated_at`, ctx);
    const completedAt = optionalTimestamp(record.completed_at, `${path}/completed_at`, ctx);
    const task = {
      id: recordId("task", record.id),
      legacy_id: record.id,
      dedupe_key: ctx.key("task", record.id),
      project_id: projectIds.get(record.project_id).id,
      parent_legacy_id: parentLegacyId,
      depends_legacy_ids: dependsIds,
      title,
      kind,
      status,
      legacy_status: legacyStatus,
      priority,
      max_attempts: maxAttempts,
      attempts_used: attemptsUsed,
      infrastructure_attempts: infrastructureAttempts,
      ...(description !== null ? { description } : {}),
      ...(acceptance !== null ? { acceptance_criteria: acceptance } : {}),
      ...(retryGuidance !== null ? { retry_guidance: retryGuidance } : {}),
      ...(roleKey ? { role_key: roleKey } : {}),
      ...(workScope ? { work_scope: ctx.cleanText(workScope, { path: `${path}/work_scope`, entity: "task", legacy_id: record.id, maxChars: 128, field: "work_scope" }) } : {}),
      ...(budgetUsd !== undefined ? { budget_usd: budgetUsd } : {}),
      ...(createdAt ? { legacy_created_at: createdAt } : {}),
      ...(updatedAt ? { legacy_updated_at: updatedAt } : {}),
      ...(completedAt ? { legacy_completed_at: completedAt } : {}),
    };
    taskRecords.push({ legacyProjectId: record.project_id, task });
    taskIds.set(record.id, task);
  });

  // Resolve parent/dependency references and reject cycles.
  const tasks = [];
  for (const { legacyProjectId, task } of taskRecords) {
    const parentLegacyId = task.parent_legacy_id;
    const dependsLegacyIds = task.depends_legacy_ids;
    delete task.parent_legacy_id;
    delete task.depends_legacy_ids;
    if (parentLegacyId !== null) {
      const parent = taskIds.get(parentLegacyId);
      if (!parent) {
        ctx.addWarning("missing_parent_skipped", { entity: "task", legacy_id: task.legacy_id, path: "/tasks/parent_task_id" });
      } else if (parent.id === task.id) {
        ctx.addError("parent_cycle", "/tasks", "Task cannot be its own parent.");
      } else if (taskIds.get(parentLegacyId) && taskRecords.find((item) => item.task.id === parent.id)?.legacyProjectId !== legacyProjectId) {
        ctx.addError("cross_project_parent", "/tasks", "Parent task must belong to the same project.");
      } else {
        task.parent_task_id = parent.id;
      }
    }
    const deps = [];
    for (const depLegacyId of dependsLegacyIds) {
      const dep = taskIds.get(depLegacyId);
      if (!dep) {
        ctx.addWarning("missing_dependency_skipped", { entity: "task", legacy_id: task.legacy_id, path: "/tasks/depends_on_task_ids" });
      } else if (dep.id === task.id) {
        ctx.addError("self_dependency", "/tasks", "Task cannot depend on itself.");
      } else if (taskRecords.find((item) => item.task.id === dep.id)?.legacyProjectId !== legacyProjectId) {
        ctx.addError("cross_project_dependency", "/tasks", "Dependency must belong to the same project.");
      } else if (!deps.includes(dep.id)) {
        deps.push(dep.id);
      }
    }
    deps.sort(compareStrings);
    if (deps.length > 0) task.depends_on_task_ids = deps;
    tasks.push(task);
  }
  // Cycle detection for parent chains.
  const taskById = new Map(tasks.map((task) => [task.id, task]));
  for (const task of tasks) {
    const seen = new Set([task.id]);
    let current = task;
    while (current.parent_task_id) {
      if (seen.has(current.parent_task_id)) {
        ctx.addError("parent_cycle", "/tasks", "Task parent chain contains a cycle.");
        break;
      }
      seen.add(current.parent_task_id);
      current = taskById.get(current.parent_task_id);
      if (!current) break;
    }
  }
  tasks.sort((a, b) => compareStrings(a.id, b.id));
  const goals = tasks
    .filter((task) => tasks.some((child) => child.parent_task_id === task.id))
    .map((task) => ({
      task_id: task.id,
      legacy_id: task.legacy_id,
      dedupe_key: ctx.key("goal", task.legacy_id),
      project_id: task.project_id,
      title: task.title,
      child_count: tasks.filter((child) => child.parent_task_id === task.id).length,
      derived_status_rule: "children",
    }));
  goals.sort((a, b) => compareStrings(a.task_id, b.task_id));

  // --- runs and run events ---
  const RUN_FIELDS = new Set([
    "id", "task_id", "status", "attempt", "branch_name", "commit_sha", "summary", "failure_reason",
    "feedback", "verify_command", "verify_exit_code", "verify_stdout", "verify_stderr", "prompt_text",
    "started_at", "ended_at", "cost_usd", "tokens", "worktree_path", "opencode_session_id",
  ]);
  const runsRaw = optionalArray(rawExport.runs, "/runs", ctx.errors);
  sourceCounts.runs = runsRaw.length;
  const runIds = new Map();
  const runs = [];
  runsRaw.forEach((record, index) => {
    const path = `/runs/${index}`;
    if (!isPlainObject(record)) {
      ctx.addError("invalid_type", path, "Run record must be an object.");
      return;
    }
    if (!validateLegacyId(record.id, `${path}/id`, ctx.errors, "run id")) return;
    if (runIds.has(record.id)) {
      ctx.addError("duplicate_legacy_id", `${path}/id`, "Duplicate legacy run id.");
      return;
    }
    checkRecordFields(record, RUN_FIELDS, path, ctx, "run", record.id);
    if (!validateLegacyId(record.task_id, `${path}/task_id`, ctx.errors, "task id")) return;
    const task = taskIds.get(record.task_id);
    if (!task) {
      ctx.addError("unknown_task_reference", `${path}/task_id`, "Run references an unknown task.");
      return;
    }
    const statusRaw = requireString(record.status, `${path}/status`, ctx.errors, { allowEmpty: false, max: 64 });
    if (statusRaw === null) return;
    const status = normalizeEnum(statusRaw, `${path}/status`, ctx.errors, RUN_STATUS, "run status");
    if (!status) return;
    if (record.worktree_path !== undefined || record.opencode_session_id !== undefined) {
      if (record.worktree_path !== undefined) {
        ctx.addWarning("host_worktree_path_omitted", { entity: "run", legacy_id: record.id, path: `${path}/worktree_path` });
      }
      if (record.opencode_session_id !== undefined) {
        ctx.addWarning("opencode_session_reference_skipped", { entity: "run", legacy_id: record.id, path: `${path}/opencode_session_id` });
      }
    }
    const id = recordId("run", record.id);
    const branchName = optionalString(record.branch_name, `${path}/branch_name`, ctx.errors, { max: 255 });
    const verifyExitCode = optionalInteger(record.verify_exit_code, `${path}/verify_exit_code`, ctx.errors);
    const costUsd = optionalNumber(record.cost_usd, `${path}/cost_usd`, ctx.errors, { min: 0, max: 1_000_000 });
    const tokenCount = optionalInteger(record.tokens, `${path}/tokens`, ctx.errors, { min: 0, max: 1_000_000_000 });
    const startedAt = optionalTimestamp(record.started_at, `${path}/started_at`, ctx);
    const endedAt = optionalTimestamp(record.ended_at, `${path}/ended_at`, ctx);
    const run = {
      id,
      legacy_id: record.id,
      dedupe_key: ctx.key("run", record.id),
      project_id: task.project_id,
      task_id: task.id,
      status,
      attempt: optionalInteger(record.attempt, `${path}/attempt`, ctx.errors, { min: 1, max: 10_000 }) ?? 1,
      ...(branchName ? { branch_name: ctx.cleanText(branchName, { path: `${path}/branch_name`, entity: "run", legacy_id: record.id, maxChars: 255, field: "branch_name" }) } : {}),
      ...(typeof record.commit_sha === "string" && /^[0-9a-fA-F]{7,64}$/.test(record.commit_sha.trim()) ? { commit_sha: record.commit_sha.trim().toLowerCase() } : {}),
      ...(record.summary !== undefined && record.summary !== null ? { summary: ctx.cleanText(record.summary, { path: `${path}/summary`, entity: "run", legacy_id: record.id, maxChars: 4000, field: "summary" }) } : {}),
      ...(record.failure_reason !== undefined && record.failure_reason !== null ? { failure_reason: ctx.cleanText(record.failure_reason, { path: `${path}/failure_reason`, entity: "run", legacy_id: record.id, maxChars: 1000, field: "failure_reason" }) } : {}),
      ...(record.feedback !== undefined && record.feedback !== null ? { feedback: ctx.cleanText(record.feedback, { path: `${path}/feedback`, entity: "run", legacy_id: record.id, maxChars: 4000, field: "feedback" }) } : {}),
      ...(record.verify_command !== undefined && record.verify_command !== null ? { verify_command: ctx.cleanText(record.verify_command, { path: `${path}/verify_command`, entity: "run", legacy_id: record.id, maxChars: 2048, field: "verify_command" }) } : {}),
      ...(verifyExitCode !== undefined ? { verify_exit_code: verifyExitCode } : {}),
      ...(record.verify_stdout !== undefined && record.verify_stdout !== null ? { verify_stdout: ctx.cleanText(record.verify_stdout, { path: `${path}/verify_stdout`, entity: "run", legacy_id: record.id, maxChars: 4000, field: "verify_stdout" }) } : {}),
      ...(record.verify_stderr !== undefined && record.verify_stderr !== null ? { verify_stderr: ctx.cleanText(record.verify_stderr, { path: `${path}/verify_stderr`, entity: "run", legacy_id: record.id, maxChars: 4000, field: "verify_stderr" }) } : {}),
      ...(record.prompt_text !== undefined && record.prompt_text !== null ? { prompt_excerpt: ctx.cleanText(record.prompt_text, { path: `${path}/prompt_text`, entity: "run", legacy_id: record.id, maxChars: 2000, field: "prompt_text" }) } : {}),
      ...(startedAt ? { started_at: startedAt } : {}),
      ...(endedAt ? { ended_at: endedAt } : {}),
      ...(costUsd !== undefined ? { cost_usd: costUsd } : {}),
      ...(tokenCount !== undefined ? { tokens: tokenCount } : {}),
    };
    runs.push(run);
    runIds.set(record.id, { id, task });
  });
  runs.sort((a, b) => compareStrings(a.id, b.id));

  const RUN_EVENT_FIELDS = new Set(["id", "run_id", "type", "payload", "created_at"]);
  const runEventsRaw = optionalArray(rawExport.run_events, "/run_events", ctx.errors);
  sourceCounts.run_events = runEventsRaw.length;
  const runEvents = [];
  const runEventIds = new Set();
  runEventsRaw.forEach((record, index) => {
    const path = `/run_events/${index}`;
    if (!isPlainObject(record)) {
      ctx.addError("invalid_type", path, "Run event record must be an object.");
      return;
    }
    if (!validateLegacyId(record.id, `${path}/id`, ctx.errors, "run event id")) return;
    if (runEventIds.has(record.id)) {
      ctx.addError("duplicate_legacy_id", `${path}/id`, "Duplicate legacy run event id.");
      return;
    }
    checkRecordFields(record, RUN_EVENT_FIELDS, path, ctx, "run_event", record.id);
    if (!validateLegacyId(record.run_id, `${path}/run_id`, ctx.errors, "run id")) return;
    if (!runIds.has(record.run_id)) {
      ctx.addError("unknown_run_reference", `${path}/run_id`, "Run event references an unknown run.");
      return;
    }
    const type = requireString(record.type, `${path}/type`, ctx.errors, { trim: true, allowEmpty: false, max: 100 });
    if (type === null) return;
    const safeType = ctx.cleanText(type, { path: `${path}/type`, entity: "run_event", legacy_id: record.id, maxChars: 100, field: "type" });
    if (!/^[a-z][a-z0-9_.-]{0,99}$/.test(safeType)) {
      ctx.addError("invalid_event_type", `${path}/type`, "Run event type must be lowercase dotted text.");
      return;
    }
    const sanitized = sanitizeJsonValue(record.payload ?? {}, ctx.redactor);
    if (sanitized.truncated || sanitized.secretFields > 0) {
      ctx.addWarning("run_event_payload_sanitized", { entity: "run_event", legacy_id: record.id, path: `${path}/payload` });
    }
    let payload = sanitized.value;
    if (Buffer.byteLength(JSON.stringify(payload), "utf8") > 16_384) {
      payload = { truncated: true };
      ctx.addWarning("run_event_payload_truncated", { entity: "run_event", legacy_id: record.id, path: `${path}/payload` });
    }
    const createdAt = optionalTimestamp(record.created_at, `${path}/created_at`, ctx);
    const id = recordId("run_event", record.id);
    runEventIds.add(record.id);
    runEvents.push({
      id,
      legacy_id: record.id,
      dedupe_key: ctx.key("run_event", record.id),
      project_id: runIds.get(record.run_id).task.project_id,
      task_id: runIds.get(record.run_id).task.id,
      run_id: runIds.get(record.run_id).id,
      type: safeType,
      payload,
      ...(createdAt ? { legacy_created_at: createdAt } : {}),
    });
  });
  runEvents.sort((a, b) => compareStrings(a.id, b.id));

  // --- knowledge documents ---
  const KNOWLEDGE_FIELDS = new Set([
    "id", "project_id", "scope", "role_id", "role_key", "key", "stable_key", "title", "summary",
    "body", "tags", "status", "pinned", "created_at", "updated_at", "created_by", "approved_by",
    "rejection_reason", "citations", "supersedes_document_id", "superseded_by_document_id",
  ]);
  const knowledgeRaw = optionalArray(rawExport.knowledge_documents, "/knowledge_documents", ctx.errors);
  sourceCounts.knowledge_documents = knowledgeRaw.length;
  const knowledgeDocuments = [];
  const knowledgeIds = new Set();
  const knowledgeCounts = { proposed: 0, active: 0, skipped: 0 };
  const activateKnowledge = Boolean(options.activateKnowledge);
  const ownerApprovalLabel = typeof options.ownerApprovalLabel === "string" ? options.ownerApprovalLabel.trim() : "";
  knowledgeRaw.forEach((record, index) => {
    const path = `/knowledge_documents/${index}`;
    if (!isPlainObject(record)) {
      ctx.addError("invalid_type", path, "Knowledge document must be an object.");
      return;
    }
    if (!validateLegacyId(record.id, `${path}/id`, ctx.errors, "knowledge document id")) return;
    if (knowledgeIds.has(record.id)) {
      ctx.addError("duplicate_legacy_id", `${path}/id`, "Duplicate legacy knowledge document id.");
      return;
    }
    checkRecordFields(record, KNOWLEDGE_FIELDS, path, ctx, "knowledge_document", record.id);
    if (!validateLegacyId(record.project_id, `${path}/project_id`, ctx.errors, "project id")) return;
    if (!projectIds.has(record.project_id)) {
      ctx.addError("unknown_project_reference", `${path}/project_id`, "Knowledge document references an unknown project.");
      return;
    }
    const scopeRaw = record.scope === undefined || record.scope === null ? "project" : requireString(record.scope, `${path}/scope`, ctx.errors, { allowEmpty: false, max: 32 });
    if (scopeRaw === null) return;
    const scope = normalizeEnum(scopeRaw, `${path}/scope`, ctx.errors, { project: "project", role: "role" }, "knowledge scope");
    if (!scope) return;
    let roleKey = null;
    if (scope === "role") {
      roleKey = typeof record.role_key === "string" ? normalizeRoleName(record.role_key) : null;
      if (!roleKey && typeof record.role_id === "string" && roleNames.has(record.role_id)) {
        roleKey = normalizeRoleName(roleNames.get(record.role_id));
      }
      if (!["programmer", "reviewer", "orchestrator", "qa"].includes(roleKey)) {
        knowledgeCounts.skipped += 1;
        ctx.addWarning("knowledge_role_scope_unsupported", { entity: "knowledge_document", legacy_id: record.id, path: `${path}/role_id` });
        return;
      }
    }
    const statusRaw = record.status === undefined || record.status === null ? "proposed" : requireString(record.status, `${path}/status`, ctx.errors, { allowEmpty: false, max: 64 });
    if (statusRaw === null) return;
    const legacyStatus = normalizeKey(statusRaw);
    let importStatus = "proposed";
    if (legacyStatus === "superseded" || legacyStatus === "archived" || legacyStatus === "rejected") {
      knowledgeCounts.skipped += 1;
      ctx.addWarning("knowledge_noncurrent_skipped", { entity: "knowledge_document", legacy_id: record.id, path: `${path}/status` });
      return;
    }
    if (legacyStatus === "active") {
      if (activateKnowledge && ownerApprovalLabel) {
        importStatus = "active";
      } else {
        ctx.addWarning("legacy_active_knowledge_downgraded_to_proposed", { entity: "knowledge_document", legacy_id: record.id, path: `${path}/status` });
      }
    } else if (legacyStatus !== "proposed") {
      ctx.addWarning("legacy_knowledge_status_normalized_to_proposed", { entity: "knowledge_document", legacy_id: record.id, path: `${path}/status` });
    }
    const titleRaw = requireString(record.title, `${path}/title`, ctx.errors, { trim: true, allowEmpty: false, max: 10000 });
    const bodyRaw = requireString(record.body, `${path}/body`, ctx.errors, { allowEmpty: false, max: 10_000_000 });
    if (titleRaw === null || bodyRaw === null) return;
    const title = ctx.cleanText(titleRaw, { path: `${path}/title`, entity: "knowledge_document", legacy_id: record.id, maxBytes: LIMITS.maxKnowledgeTitleBytes, field: "title" });
    const summary = record.summary !== undefined && record.summary !== null
      ? ctx.cleanText(record.summary, { path: `${path}/summary`, entity: "knowledge_document", legacy_id: record.id, maxBytes: LIMITS.maxKnowledgeSummaryBytes, field: "summary" })
      : undefined;
    const body = ctx.cleanText(bodyRaw, { path: `${path}/body`, entity: "knowledge_document", legacy_id: record.id, maxBytes: LIMITS.maxKnowledgeBodyBytes, field: "body" });
    const tagsRaw = optionalArray(record.tags, `${path}/tags`, ctx.errors);
    const tags = [];
    for (const tag of tagsRaw.slice(0, 64)) {
      if (typeof tag !== "string") continue;
      const cleaned = ctx.cleanText(tag.trim(), { path: `${path}/tags`, entity: "knowledge_document", legacy_id: record.id, maxChars: 64, field: "tag" });
      if (cleaned && !tags.includes(cleaned) && tags.length < 32) tags.push(cleaned);
    }
    tags.sort(compareStrings);
    let stableKey = null;
    const legacyStableKey = record.stable_key ?? record.key;
    if (legacyStableKey !== undefined && legacyStableKey !== null) {
      const candidate = canonicalKnowledgeKey(String(legacyStableKey));
      if (candidate) stableKey = candidate;
      else ctx.addWarning("legacy_stable_key_omitted", { entity: "knowledge_document", legacy_id: record.id, path: `${path}/key` });
    }
    const citations = [];
    if (Array.isArray(record.citations)) {
      const limit = 16;
      if (record.citations.length > limit) {
        ctx.addWarning("knowledge_citations_truncated", {
          entity: "knowledge_document", legacy_id: record.id, path: `${path}/citations`,
          detail: `omitted=${record.citations.length - limit}`,
        });
      }
      for (const citation of record.citations.slice(0, limit)) {
        if (!isPlainObject(citation) || typeof citation.kind !== "string") {
          ctx.addWarning("knowledge_citation_skipped", { entity: "knowledge_document", legacy_id: record.id, path: `${path}/citations` });
          continue;
        }
        const kind = citation.kind.trim().toLowerCase();
        if (!CITATION_KINDS.has(kind)) {
          ctx.addWarning("knowledge_citation_skipped", { entity: "knowledge_document", legacy_id: record.id, path: `${path}/citations` });
          continue;
        }
        let reference = typeof citation.reference === "string" ? citation.reference.trim() : "";
        if (kind === "url") {
          const safe = sanitizeUrl(reference, ctx, `${path}/citations`, { entity: "knowledge_document", legacyId: record.id, max: 2048 });
          if (!safe) continue;
          reference = safe;
        } else {
          const mappedLegacy = citation.legacy_id ?? reference;
          const mapped = kind === "project" ? projectIds.get(mappedLegacy)?.id
            : kind === "task" ? taskIds.get(mappedLegacy)?.id
              : kind === "run" ? runIds.get(mappedLegacy)?.id
                : null;
          if (!mapped) {
            ctx.addWarning("knowledge_citation_skipped", { entity: "knowledge_document", legacy_id: record.id, path: `${path}/citations` });
            continue;
          }
          reference = mapped;
        }
        if (Buffer.byteLength(reference, "utf8") > 2048) continue;
        const labelRaw = typeof citation.label === "string" ? citation.label : undefined;
        const label = labelRaw !== undefined
          ? ctx.cleanText(labelRaw, { path: `${path}/citations`, entity: "knowledge_document", legacy_id: record.id, maxBytes: 256, field: "citation_label" })
          : undefined;
        citations.push({ kind, reference, ...(label ? { label } : {}) });
      }
    }
    const id = recordId("knowledge_document", record.id);
    const createdAt = optionalTimestamp(record.created_at, `${path}/created_at`, ctx);
    const updatedAt = optionalTimestamp(record.updated_at, `${path}/updated_at`, ctx);
    knowledgeIds.add(record.id);
    if (importStatus === "active") knowledgeCounts.active += 1;
    else knowledgeCounts.proposed += 1;
    knowledgeDocuments.push({
      id,
      legacy_id: record.id,
      dedupe_key: ctx.key("knowledge_document", record.id),
      project_id: projectIds.get(record.project_id).id,
      scope,
      ...(roleKey ? { role_key: roleKey } : {}),
      ...(stableKey ? { stable_key: stableKey } : {}),
      title,
      ...(summary !== undefined && summary !== "" ? { summary } : {}),
      body,
      ...(tags.length > 0 ? { tags } : {}),
      status: importStatus,
      ...(importStatus === "active"
        ? { activation_approval: { approved_by_label: ctx.cleanText(ownerApprovalLabel, { path: "/options/activate_knowledge", entity: "knowledge_document", legacy_id: record.id, maxChars: 120, field: "owner_approval" }) } }
        : {}),
      source_status: ctx.cleanText(statusRaw, { path: `${path}/status`, entity: "knowledge_document", legacy_id: record.id, maxChars: 32, field: "status" }),
      ...(record.pinned === true ? { pinned: true } : {}),
      ...(citations.length > 0 ? { citations } : {}),
      ...(createdAt ? { legacy_created_at: createdAt } : {}),
      ...(updatedAt ? { legacy_updated_at: updatedAt } : {}),
    });
  });
  knowledgeDocuments.sort((a, b) => compareStrings(a.id, b.id));

  // --- design studies (metadata mapping; live preview/branch artifacts are not fabricated) ---
  const DESIGN_FIELDS = new Set([
    "id", "project_id", "task_id", "title", "brief", "status", "adapter_key", "round",
    "max_rounds", "variant_count", "selected_variant_id", "branch_name", "base_commit",
    "created_at", "updated_at", "variants", "decisions", "comments",
  ]);
  const VARIANT_FIELDS = new Set([
    "id", "round", "index", "name", "rationale", "component_path", "render_path", "css_path",
    "content_hash", "status", "created_at",
  ]);
  const DECISION_FIELDS = new Set(["id", "variant_id", "round", "decision", "note", "actor_account_id", "variant_hash", "created_at"]);
  const designRaw = optionalArray(rawExport.design_studies, "/design_studies", ctx.errors);
  sourceCounts.design_studies = designRaw.length;
  const designStudies = [];
  const designCounts = { variants: 0, decisions: 0, skipped_decisions: 0 };
  designRaw.forEach((record, index) => {
    const path = `/design_studies/${index}`;
    if (!isPlainObject(record)) {
      ctx.addError("invalid_type", path, "Design study record must be an object.");
      return;
    }
    if (!validateLegacyId(record.id, `${path}/id`, ctx.errors, "design study id")) return;
    checkRecordFields(record, DESIGN_FIELDS, path, ctx, "design_study", record.id);
    if (!validateLegacyId(record.project_id, `${path}/project_id`, ctx.errors, "project id")) return;
    if (!projectIds.has(record.project_id)) {
      ctx.addError("unknown_project_reference", `${path}/project_id`, "Design study references an unknown project.");
      return;
    }
    let taskId = null;
    if (record.task_id !== undefined && record.task_id !== null) {
      if (typeof record.task_id !== "string" || !taskIds.has(record.task_id)) {
        ctx.addError("unknown_task_reference", `${path}/task_id`, "Design study references an unknown task.");
      } else {
        taskId = taskIds.get(record.task_id).id;
      }
    }
    const titleRaw = requireString(record.title, `${path}/title`, ctx.errors, { trim: true, allowEmpty: false, max: 10000 });
    if (titleRaw === null) return;
    const title = ctx.cleanText(titleRaw, { path: `${path}/title`, entity: "design_study", legacy_id: record.id, maxChars: 200, field: "title" });
    const brief = record.brief !== undefined && record.brief !== null
      ? ctx.cleanText(record.brief, { path: `${path}/brief`, entity: "design_study", legacy_id: record.id, maxChars: 16_000, field: "brief" })
      : undefined;
    const status = record.status === undefined || record.status === null
      ? "draft"
      : normalizeEnum(record.status, `${path}/status`, ctx.errors, DESIGN_STUDY_STATUS, "design study status");
    if (!status) return;
    if (normalizeKey(record.status) === "cancelled" || normalizeKey(record.status) === "canceled") {
      ctx.addWarning("legacy_cancelled_design_study_mapped_to_rejected", { entity: "design_study", legacy_id: record.id, path: `${path}/status` });
    }
    const variantsRaw = optionalArray(record.variants, `${path}/variants`, ctx.errors);
    const legacyVariantIds = new Map();
    const variants = [];
    variantsRaw.forEach((variant, vIndex) => {
      const vPath = `${path}/variants/${vIndex}`;
      if (!isPlainObject(variant)) {
        ctx.addError("invalid_type", vPath, "Design variant must be an object.");
        return;
      }
      if (!validateLegacyId(variant.id, `${vPath}/id`, ctx.errors, "variant id")) return;
      checkRecordFields(variant, VARIANT_FIELDS, vPath, ctx, "design_variant", variant.id);
      const vNameRaw = requireString(variant.name, `${vPath}/name`, ctx.errors, { trim: true, allowEmpty: false, max: 10000 });
      if (vNameRaw === null) return;
      const vStatusRaw = variant.status === undefined || variant.status === null ? "pending"
        : requireString(variant.status, `${vPath}/status`, ctx.errors, { allowEmpty: false, max: 64 });
      if (vStatusRaw === null) return;
      const vStatus = normalizeEnum(vStatusRaw, `${vPath}/status`, ctx.errors, DESIGN_VARIANT_STATUS, "design variant status");
      if (!vStatus) return;
      if (variant.render_path || variant.css_path || variant.component_path) {
        ctx.addWarning("design_variant_render_paths_not_imported", { entity: "design_variant", legacy_id: variant.id, path: vPath });
      }
      const vId = recordId("design_variant", `${record.id}:${variant.id}`);
      legacyVariantIds.set(variant.id, vId);
      designCounts.variants += 1;
      variants.push({
        id: vId,
        legacy_id: variant.id,
        dedupe_key: ctx.key("design_variant", `${record.id}:${variant.id}`),
        round: optionalInteger(variant.round, `${vPath}/round`, ctx.errors, { min: 1, max: 1000 }) ?? 1,
        index: optionalInteger(variant.index, `${vPath}/index`, ctx.errors, { min: 0, max: 100 }) ?? vIndex,
        name: ctx.cleanText(vNameRaw, { path: `${vPath}/name`, entity: "design_variant", legacy_id: variant.id, maxChars: 200, field: "name" }),
        ...(typeof variant.rationale === "string" ? { rationale: ctx.cleanText(variant.rationale, { path: `${vPath}/rationale`, entity: "design_variant", legacy_id: variant.id, maxChars: 4000, field: "rationale" }) } : {}),
        ...(typeof variant.content_hash === "string" && /^[0-9a-fA-F]{64}$/.test(variant.content_hash.trim()) ? { content_hash: `sha256:${variant.content_hash.trim().toLowerCase()}` } : {}),
        status: vStatus,
        ...(optionalTimestamp(variant.created_at, `${vPath}/created_at`, ctx) ? { legacy_created_at: optionalTimestamp(variant.created_at, `${vPath}/created_at`, ctx) } : {}),
      });
    });
    variants.sort((a, b) => compareStrings(a.id, b.id));
    const decisionsRaw = optionalArray(record.decisions, `${path}/decisions`, ctx.errors);
    const decisions = [];
    decisionsRaw.forEach((decision, dIndex) => {
      const dPath = `${path}/decisions/${dIndex}`;
      if (!isPlainObject(decision)) {
        ctx.addError("invalid_type", dPath, "Design decision must be an object.");
        return;
      }
      if (!validateLegacyId(decision.id, `${dPath}/id`, ctx.errors, "decision id")) return;
      checkRecordFields(decision, DECISION_FIELDS, dPath, ctx, "design_decision", decision.id);
      const kindRaw = requireString(decision.decision, `${dPath}/decision`, ctx.errors, { allowEmpty: false, max: 64 });
      if (kindRaw === null) return;
      const normalized = normalizeKey(kindRaw);
      let mappedDecision = null;
      let variantId = null;
      if (normalized === "approve") {
        // Legacy study-level "Approve" maps to approve_brief; a decision carrying variant_id maps to approve_variant.
        mappedDecision = decision.variant_id !== undefined && decision.variant_id !== null
          ? "approve_variant"
          : "approve_brief";
      } else if (["approvebrief", "approve_brief"].includes(normalized)) mappedDecision = "approve_brief";
      else if (["approvevariant", "approve_variant"].includes(normalized)) mappedDecision = "approve_variant";
      else if (["rejectvariant", "reject_variant", "reject"].includes(normalized)) mappedDecision = "reject_variant";
      else if (["requestrevision", "request_revision", "revision"].includes(normalized)) mappedDecision = "request_revision";
      else if (["cancel", "cancelled", "canceled"].includes(normalized)) {
        ctx.addWarning("legacy_design_decision_skipped", { entity: "design_decision", legacy_id: decision.id, path: `${dPath}/decision` });
        designCounts.skipped_decisions += 1;
        return;
      } else {
        ctx.addError("invalid_enum", `${dPath}/decision`, "Unsupported design decision kind.");
        return;
      }
      if (decision.variant_id !== undefined && decision.variant_id !== null) {
        if (!legacyVariantIds.has(decision.variant_id)) {
          ctx.addError("unknown_variant_reference", `${dPath}/variant_id`, "Decision references an unknown design variant.");
          return;
        }
        variantId = legacyVariantIds.get(decision.variant_id);
      }
      if ((mappedDecision === "approve_variant" || mappedDecision === "reject_variant") && !variantId) {
        ctx.addWarning("legacy_design_decision_skipped", { entity: "design_decision", legacy_id: decision.id, path: `${dPath}/variant_id` });
        designCounts.skipped_decisions += 1;
        return;
      }
      if (mappedDecision === "approve_brief" && variantId) {
        ctx.addError("invalid_variant_reference", `${dPath}/variant_id`, "Brief approval cannot reference a design variant.");
        return;
      }
      const feedbackRaw = decision.note ?? decision.feedback;
      if (mappedDecision === "request_revision" && !(typeof feedbackRaw === "string" && feedbackRaw.trim())) {
        ctx.addWarning("legacy_design_decision_skipped", { entity: "design_decision", legacy_id: decision.id, path: `${dPath}/note` });
        designCounts.skipped_decisions += 1;
        return;
      }
      const id = recordId("design_decision", `${record.id}:${decision.id}`);
      designCounts.decisions += 1;
      decisions.push({
        id,
        legacy_id: decision.id,
        dedupe_key: ctx.key("design_decision", `${record.id}:${decision.id}`),
        decision: mappedDecision,
        ...(variantId ? { variant_id: variantId } : {}),
        ...(typeof feedbackRaw === "string" && feedbackRaw.trim()
          ? { feedback: ctx.cleanText(feedbackRaw, { path: `${dPath}/note`, entity: "design_decision", legacy_id: decision.id, maxChars: 8000, field: "feedback" }) }
          : {}),
        ...(typeof decision.actor_account_id === "string" && accountById.get(decision.actor_account_id)?.mapped_account_id
          ? { decided_by: accountById.get(decision.actor_account_id).mapped_account_id }
          : {}),
        ...(typeof decision.variant_hash === "string" && /^[0-9a-fA-F]{64}$/.test(decision.variant_hash.trim())
          ? { legacy_variant_hash: `sha256:${decision.variant_hash.trim().toLowerCase()}` }
          : {}),
        ...(optionalTimestamp(decision.created_at, `${dPath}/created_at`, ctx) ? { legacy_created_at: optionalTimestamp(decision.created_at, `${dPath}/created_at`, ctx) } : {}),
      });
    });
    decisions.sort((a, b) => compareStrings(a.id, b.id));
    if (Array.isArray(record.comments) && record.comments.length > 0) {
      ctx.addWarning("design_comments_not_imported", { entity: "design_study", legacy_id: record.id, path: `${path}/comments` });
    }
    if (record.branch_name || record.base_commit) {
      ctx.addWarning("design_branch_metadata_not_imported", { entity: "design_study", legacy_id: record.id, path });
    }
    const id = recordId("design_study", record.id);
    const createdAt = optionalTimestamp(record.created_at, `${path}/created_at`, ctx);
    const updatedAt = optionalTimestamp(record.updated_at, `${path}/updated_at`, ctx);
    designStudies.push({
      id,
      legacy_id: record.id,
      dedupe_key: ctx.key("design_study", record.id),
      project_id: projectIds.get(record.project_id).id,
      ...(taskId ? { task_id: taskId } : {}),
      title,
      ...(brief !== undefined ? { brief } : {}),
      status,
      ...(typeof record.adapter_key === "string" && record.adapter_key.trim()
        ? { adapter_key: ctx.cleanText(record.adapter_key.trim(), { path: `${path}/adapter_key`, entity: "design_study", legacy_id: record.id, maxChars: 64, field: "adapter_key" }) }
        : {}),
      variants,
      decisions,
      ...(createdAt ? { legacy_created_at: createdAt } : {}),
      ...(updatedAt ? { legacy_updated_at: updatedAt } : {}),
    });
  });
  designStudies.sort((a, b) => compareStrings(a.id, b.id));

  // --- artifacts ---
  const ARTIFACT_FIELDS = new Set([
    "id", "project_id", "task_id", "run_id", "design_study_id", "variant_id", "kind", "mime",
    "filename", "path", "relative_path", "size_bytes", "sha256", "created_at",
  ]);
  const artifactsRaw = optionalArray(rawExport.artifacts, "/artifacts", ctx.errors);
  sourceCounts.artifacts = artifactsRaw.length;
  const artifacts = [];
  const artifactIds = new Set();
  const designStudyIdMap = new Map(designStudies.map((study) => [study.legacy_id, study.id]));
  artifactsRaw.forEach((record, index) => {
    const path = `/artifacts/${index}`;
    if (!isPlainObject(record)) {
      ctx.addError("invalid_type", path, "Artifact record must be an object.");
      return;
    }
    if (!validateLegacyId(record.id, `${path}/id`, ctx.errors, "artifact id")) return;
    if (artifactIds.has(record.id)) {
      ctx.addError("duplicate_legacy_id", `${path}/id`, "Duplicate legacy artifact id.");
      return;
    }
    checkRecordFields(record, ARTIFACT_FIELDS, path, ctx, "artifact", record.id);
    if (!validateLegacyId(record.project_id, `${path}/project_id`, ctx.errors, "project id")) return;
    if (!projectIds.has(record.project_id)) {
      ctx.addError("unknown_project_reference", `${path}/project_id`, "Artifact references an unknown project.");
      return;
    }
    let taskId;
    if (record.task_id !== undefined && record.task_id !== null) {
      if (typeof record.task_id !== "string" || !taskIds.has(record.task_id)) {
        ctx.addError("unknown_task_reference", `${path}/task_id`, "Artifact references an unknown task.");
        return;
      }
      taskId = taskIds.get(record.task_id).id;
    }
    let runId;
    if (record.run_id !== undefined && record.run_id !== null) {
      if (typeof record.run_id !== "string" || !runIds.has(record.run_id)) {
        ctx.addError("unknown_run_reference", `${path}/run_id`, "Artifact references an unknown run.");
        return;
      }
      runId = runIds.get(record.run_id).id;
    }
    let designStudyId;
    if (record.design_study_id !== undefined && record.design_study_id !== null) {
      if (typeof record.design_study_id !== "string" || !designStudyIdMap.has(record.design_study_id)) {
        ctx.addError("unknown_design_study_reference", `${path}/design_study_id`, "Artifact references an unknown design study.");
        return;
      }
      designStudyId = designStudyIdMap.get(record.design_study_id);
    }
    const kindRaw = optionalString(record.kind, `${path}/kind`, ctx.errors, { max: 64 }) ?? "artifact";
    const kind = ctx.cleanText(kindRaw.trim() || "artifact", { path: `${path}/kind`, entity: "artifact", legacy_id: record.id, maxChars: 64, field: "kind" });
    const relativePath = record.relative_path ?? record.path;
    if (typeof relativePath !== "string") {
      ctx.addError("invalid_artifact_path", `${path}/path`, "Artifact path is required.");
      return;
    }
    const mime = optionalString(record.mime, `${path}/mime`, ctx.errors, { max: 128 });
    const filename = optionalString(record.filename, `${path}/filename`, ctx.errors, { max: 255 });
    const expectedSize = optionalInteger(record.size_bytes, `${path}/size_bytes`, ctx.errors, { min: 0, max: 2_147_483_647 });
    const createdAt = optionalTimestamp(record.created_at, `${path}/created_at`, ctx);
    const entry = artifactStore.addFromFile({
      legacyId: record.id,
      entityKind: "artifact",
      projectId: projectIds.get(record.project_id).id,
      taskId,
      runId,
      kind,
      filename: filename ?? undefined,
      mime: mime ?? undefined,
      relativePath,
      expectedSha256: record.sha256,
      expectedSize,
      pathLabel: `${path}/path`,
    });
    if (!entry) return;
    if (designStudyId) entry.design_study_id = designStudyId;
    if (typeof record.variant_id === "string" && record.variant_id) entry.legacy_variant_id = record.variant_id;
    if (createdAt) entry.legacy_created_at = createdAt;
    artifactIds.add(record.id);
    recordId("artifact", record.id);
    artifacts.push(entry);
  });
  artifacts.sort((a, b) => compareStrings(a.id, b.id));

  // Finalize errors before output; keep deterministic ordering.
  if (ctx.errors.length > 0) {
    return {
      ok: false,
      errors: sortErrors(ctx.errors),
      warnings: sortWarnings(ctx.warnings),
      redactions: ctx.redactor.summary(),
    };
  }

  const payload = {
    schema: PAYLOAD_SCHEMA,
    source_system: SOURCE_SYSTEM,
    source_schema: SOURCE_SCHEMA,
    source_exported_at: exportedAt,
    id_namespace: ID_NAMESPACE,
    policy: {
      accounts: "map_existing_by_user_map_only_unmapped_disabled_no_passwords",
      memberships: "least_privilege_mapped_or_skipped",
      knowledge_default_status: "proposed",
      knowledge_activation: activateKnowledge && ownerApprovalLabel
        ? { approved_by_label: ctx.cleanText(ownerApprovalLabel, { path: "/options/activate_knowledge", entity: "option", maxChars: 120, field: "owner_approval" }) }
        : null,
      task_active_statuses_not_autoqueued: true,
      legacy_secrets_stripped: true,
      legacy_host_paths_omitted: true,
    },
    accounts,
    projects,
    memberships,
    goals,
    tasks,
    runs,
    run_events: runEvents,
    knowledge_documents: knowledgeDocuments,
    design_studies: designStudies,
    captures: [],
    rounds: [],
    annotations: [],
    artifacts,
  };

  const manifest = artifactStore.manifest();
  const idMapSorted = [...idMap].sort((a, b) =>
    compareStrings(a.entity_kind, b.entity_kind) || compareStrings(a.legacy_id, b.legacy_id));
  const counts = {
    source: sourceCounts,
    import: {
      projects: projects.length,
      tasks: tasks.length,
      goals: goals.length,
      memberships: { mapped: membershipMappedCount, skipped: membershipSkippedCount },
      accounts: accountCounts,
      knowledge_documents: knowledgeCounts,
      runs: runs.length,
      run_events: runEvents.length,
      design_studies: designStudies.length,
      design_variants: designCounts.variants,
      design_decisions: designCounts.decisions,
      design_decisions_skipped: designCounts.skipped_decisions,
      captures: 0,
      rounds: 0,
      annotations: 0,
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
    idMap: idMapSorted,
    blobs: artifactStore.blobs(),
    optionsSummary: {
      knowledge_activation: activateKnowledge && ownerApprovalLabel
        ? { approved_by_label: ctx.cleanText(ownerApprovalLabel, { path: "/options/activate_knowledge", entity: "option", maxChars: 120, field: "owner_approval" }) }
        : null,
      user_map_entries: options.userMap?.entries?.length ?? 0,
    },
    sourceSchema: SOURCE_SCHEMA,
    sourceSystem: SOURCE_SYSTEM,
    sourceExportedAt: exportedAt,
  };
}

export const agentAtriumSchemas = {
  sourceSystem: SOURCE_SYSTEM,
  sourceSchema: SOURCE_SCHEMA,
  payloadSchema: PAYLOAD_SCHEMA,
  planSchema: PLAN_SCHEMA,
  topLevelFields: TOP_LEVEL,
};

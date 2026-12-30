/**
 * Extension connection config: one Atrium server URL + scoped PAT (docs/CONTRACTS.md §3.2).
 * Stored only in chrome.storage.local (never sync, never exported). The token is never logged
 * or rendered back into the UI. Additional non-secret profile/project metadata is cached so the
 * side panel can offer a bounded project/role picker while offline.
 */
import { isUuidV7 } from "@atrium/annotations";
import { defaultLocalStorage, type StorageAreaLike } from "./storage.ts";

export const CONFIG_STORAGE_KEY = "atrium.config.v1";
export const CONFIG_SCHEMA_VERSION = 1 as const;
/** Matches .env.example ATRIUM_BIND default; placeholder until the user enters their server. */
export const DEFAULT_SERVER_URL = "http://127.0.0.1:8080";
export const MAX_CACHED_PROJECTS = 100;

/** PAT format from docs/CONTRACTS.md §3.2: atr_pat_<43 base62/url-safe chars>. */
export const PAT_PATTERN = /^atr_pat_[A-Za-z0-9_-]{43}$/;

/** Admin-level scopes that must never be stored in the extension (least-privilege PAT). */
export const FORBIDDEN_EXTENSION_SCOPES = ["ops:admin", "ops:action", "ops:read", "token:manage", "audit:read"] as const;
/** Minimum scope needed to upload captures from the extension. */
export const REQUIRED_CAPTURE_SCOPE = "capture:write";
/** Recommended least scopes shown in the connect hint/README. */
export const RECOMMENDED_SCOPES = [
  "project:read",
  "task:read",
  "task:write",
  "events:read",
  "artifact:read",
  "capture:read",
  "capture:write",
] as const;

export interface ConnectionProfile {
  account_id: string | null;
  /** Public identifier from /auth/me, omitted in profiles paired before this field existed. */
  token_id?: string;
  global_role?: "owner" | "admin" | "member";
  display_name: string | null;
  email: string | null;
  scopes: string[];
  read_only: boolean;
}

export interface ProjectOption {
  id: string;
  name: string;
  slug?: string;
  role: string | null;
  status?: string | null;
}

export interface ConnectionConfig {
  schema_version: typeof CONFIG_SCHEMA_VERSION;
  server_url: string;
  token: string;
  connected: boolean;
  connected_at: string | null;
  project_id: string | null;
  profile: ConnectionProfile | null;
  projects: ProjectOption[];
}

export interface SaveConfigInput {
  server_url: string;
  token: string;
  connected: boolean;
  connected_at?: string | null;
  project_id?: string | null;
  profile?: ConnectionProfile | null;
  projects?: ProjectOption[];
}

/** Typed config/validation error with a stable code for localized UI messages. */
export class ConfigError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = "ConfigError";
    this.code = code;
  }
}

export const DEFAULT_CONFIG: Readonly<ConnectionConfig> = Object.freeze({
  schema_version: CONFIG_SCHEMA_VERSION,
  server_url: DEFAULT_SERVER_URL,
  token: "",
  connected: false,
  connected_at: null,
  project_id: null,
  profile: null,
  projects: [],
});

function isLoopbackHostname(hostname: string): boolean {
  const host = hostname.toLowerCase();
  return host === "localhost" || host === "127.0.0.1" || host === "[::1]" || host === "::1";
}

export function normalizeServerUrl(value: unknown): string {
  const text = String(value ?? "").trim();
  if (!text) throw new ConfigError("validation_failed", "Server URL is required.");
  let url: URL;
  try {
    url = new URL(text);
  } catch {
    throw new ConfigError("validation_failed", "Server URL is invalid.");
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    throw new ConfigError("validation_failed", "Server URL must use http or https.");
  }
  if (url.protocol === "http:" && !isLoopbackHostname(url.hostname)) {
    throw new ConfigError(
      "validation_failed",
      "Server URL must use https; plain http is allowed only for localhost, 127.0.0.1 or ::1.",
    );
  }
  if (url.username || url.password) {
    throw new ConfigError("validation_failed", "Server URL must not contain credentials.");
  }
  if (url.search || url.hash) {
    throw new ConfigError("validation_failed", "Server URL must not contain a query string or fragment.");
  }
  const pathname = url.pathname.replace(/\/+$/, "");
  return `${url.origin}${pathname === "/" ? "" : pathname}`;
}

export function originPattern(serverUrl: string): string {
  const normalized = normalizeServerUrl(serverUrl);
  return `${new URL(normalized).origin}/*`;
}

export function validatePat(value: unknown): string {
  const token = String(value ?? "").trim();
  if (!token) throw new ConfigError("validation_failed", "A scoped personal access token is required.");
  if (!PAT_PATTERN.test(token)) {
    throw new ConfigError(
      "validation_failed",
      "Token must be a scoped Atrium PAT (atr_pat_… with 43 URL-safe characters).",
    );
  }
  return token;
}

export function maskToken(token: string): string {
  return token ? "atr_pat_…" : "";
}

function effectiveScope(scopes: readonly string[], scope: string): boolean {
  const [resource] = scope.split(":");
  return scopes.includes(scope) || scopes.includes(`${resource}:*`);
}

/** A local preflight based on the last verified pairing. The server rechecks
 * the current account, project and token for each request. */
export function intakeAccess(config: ConnectionConfig) {
  const { profile } = config;
  const project = config.projects.find(p => p.id === config.project_id);
  const available = !!(config.connected && config.token && profile?.account_id && project);
  const scope = (name: string) => available && effectiveScope(profile?.scopes ?? [], name);
  const archived = project?.status === "archived";
  const active = project?.status == null || project.status === "active";
  const capture = active && !profile?.read_only && scope("capture:write");
  const privileged = profile?.global_role === "owner" || profile?.global_role === "admin";
  const writer = privileged || project?.role === "manager" || project?.role === "member";
  const create = capture && writer && scope("task:write");
  const readTasks = scope("task:read");
  const attach = create && readTasks;
  const readComments = ["project:read", "task:read", "capture:read", "run:read"].some(scope);
  const discuss = create && scope("capture:read");
  const hint = !available ? null : archived ? "destination.archived" :
    !capture ? "destination.captureDenied" : !writer ? "destination.roleDenied" :
      !create ? "destination.writeScope" : !readTasks ? "destination.readScope" : null;
  return { archived, capture, create, readTasks, attach, readComments, discuss, hint } as const;
}

export function canUploadTo(config: ConnectionConfig, taskId?: string | null): boolean {
  const access = intakeAccess(config);
  return taskId ? access.attach : access.capture;
}

export interface PatProfileInput {
  kind?: string | null;
  read_only?: boolean | null;
  scopes?: readonly string[] | null;
}

/**
 * Enforce the extension PAT contract server-side profile: a PAT (not session/agent token),
 * not read-only, no admin scopes and with the capture:write scope.
 */
export function validatePatProfile(profile: PatProfileInput): void {
  if (typeof profile.kind === "string" && profile.kind !== "pat") {
    throw new ConfigError(
      "not_pat",
      "Use a scoped Atrium personal access token (atr_pat_…), not a session or agent token.",
    );
  }
  if (profile.read_only === true) {
    throw new ConfigError(
      "read_only_token",
      "This PAT is read-only. Use a scoped PAT with capture:write (not read-only).",
    );
  }
  const scopes = Array.isArray(profile.scopes)
    ? profile.scopes.filter((item): item is string => typeof item === "string")
    : [];
  if (scopes.length === 0) {
    throw new ConfigError(
      "unscoped_token",
      "This PAT has no scopes. Create a least-privilege token with capture:write.",
    );
  }
  for (const scope of scopes) {
    const [resource] = scope.split(":");
    if (
      (FORBIDDEN_EXTENSION_SCOPES as readonly string[]).includes(scope) ||
      ((resource === "ops" || resource === "token" || resource === "audit") && scope.endsWith(":*"))
    ) {
      throw new ConfigError(
        "admin_token",
        "Use a least-privilege PAT without administrative, token management or audit scopes.",
      );
    }
  }
  if (!effectiveScope(scopes, REQUIRED_CAPTURE_SCOPE)) {
    throw new ConfigError(
      "missing_capture_scope",
      "The PAT must include the capture:write scope.",
    );
  }
}

function sanitizeProfile(raw: unknown): ConnectionProfile | null {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return null;
  const record = raw as Record<string, unknown>;
  const scopes = Array.isArray(record.scopes)
    ? record.scopes.filter((item): item is string => typeof item === "string" && item.length <= 64).slice(0, 64)
    : [];
  return {
    account_id: typeof record.account_id === "string" && record.account_id.trim() ? record.account_id.trim() : null,
    ...(isUuidV7(record.token_id) && { token_id: record.token_id }),
    ...((record.global_role === "admin" || record.global_role === "owner" || record.global_role === "member") &&
      { global_role: record.global_role }),
    display_name:
      typeof record.display_name === "string" && record.display_name.trim()
        ? record.display_name.trim().slice(0, 200)
        : null,
    email: typeof record.email === "string" && record.email.trim() ? record.email.trim().slice(0, 320) : null,
    scopes,
    read_only: record.read_only === true,
  };
}

function sanitizeProjects(raw: unknown): ProjectOption[] {
  if (!Array.isArray(raw)) return [];
  const result: ProjectOption[] = [];
  const seen = new Set<string>();
  for (const item of raw) {
    if (result.length >= MAX_CACHED_PROJECTS) break;
    if (typeof item !== "object" || item === null || Array.isArray(item)) continue;
    const record = item as Record<string, unknown>;
    if (typeof record.id !== "string" || !record.id.trim() || seen.has(record.id)) continue;
    seen.add(record.id);
    const project: ProjectOption = {
      id: record.id.trim(),
      name: typeof record.name === "string" && record.name.trim() ? record.name.trim().slice(0, 240) : record.id.trim(),
      role: typeof record.role === "string" && record.role.trim() ? record.role.trim().slice(0, 64) : null,
    };
    if (typeof record.slug === "string" && record.slug.trim()) project.slug = record.slug.trim().slice(0, 240);
    if (typeof record.status === "string" && record.status.trim()) project.status = record.status.trim().slice(0, 32);
    result.push(project);
  }
  return result;
}

function sanitizeConfig(raw: unknown): ConnectionConfig {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) {
    return { ...DEFAULT_CONFIG, profile: null, projects: [] };
  }
  const record = raw as Record<string, unknown>;
  let serverUrl: string | null = null;
  if (typeof record.server_url === "string") {
    try {
      serverUrl = normalizeServerUrl(record.server_url);
    } catch {
      serverUrl = null;
    }
  }
  if (serverUrl === null) {
    // An invalid/insecure stored origin must never be paired with a retained token (which could
    // otherwise be replayed against the fallback loopback origin).
    return { ...DEFAULT_CONFIG, profile: null, projects: [] };
  }
  const token = typeof record.token === "string" ? record.token.trim() : "";
  const hasValidToken = token !== "" && PAT_PATTERN.test(token);
  const connected = record.connected === true && hasValidToken;
  const projects = sanitizeProjects(record.projects);
  let projectId = connected && typeof record.project_id === "string" ? record.project_id : null;
  if (projectId && projects.length > 0 && !projects.some((project) => project.id === projectId)) {
    projectId = null;
  }
  return {
    schema_version: CONFIG_SCHEMA_VERSION,
    server_url: serverUrl,
    token: hasValidToken ? token : "",
    connected,
    connected_at: connected && typeof record.connected_at === "string" ? record.connected_at : null,
    project_id: projectId,
    profile: connected ? sanitizeProfile(record.profile) : null,
    projects: connected ? projects : [],
  };
}

export async function loadConfig(storage?: StorageAreaLike): Promise<ConnectionConfig> {
  const area = storage ?? defaultLocalStorage();
  const stored = await area.get(CONFIG_STORAGE_KEY);
  return sanitizeConfig(stored[CONFIG_STORAGE_KEY]);
}

// Include grant changes even when two verifications share a timestamp. The
// opaque bearer credential stays in local storage and out of panel messages.
function grantReference(config: ConnectionConfig) {
  const project = config.projects?.find(p => p.id === config.project_id);
  const { profile } = config;
  return JSON.stringify([config.connected, profile?.token_id, profile?.global_role, profile?.read_only,
    profile?.scopes, project?.id, project?.status, project?.role]);
}

// Passed with panel actions so a delayed click cannot use a new pairing.
// In particular, two server installations can have identical project IDs.
export function connectionReference(config: ConnectionConfig) {
  return {
    server: config.server_url,
    account: config.profile?.account_id ?? null,
    project: config.project_id,
    verified: config.connected_at,
    grant: grantReference(config),
  };
}

export function requireExpectedConnection(config: ConnectionConfig, expected: unknown): void {
  if (expected === undefined) return; // worker-initiated retry or local command
  const actual = connectionReference(config);
  if (!expected || typeof expected !== "object" || Object.entries(actual).some(
    ([key, value]) => (expected as Record<string, unknown>)[key] !== value,
  )) throw new ConfigError("connection_changed", "Check the current pairing and project.");
}

export function sameConnection(a: ConnectionConfig, b: ConnectionConfig): boolean {
  return a.server_url === b.server_url && a.token === b.token && a.connected_at === b.connected_at &&
    a.project_id === b.project_id && a.profile?.account_id === b.profile?.account_id &&
    grantReference(a) === grantReference(b);
}

async function persist(config: ConnectionConfig, storage?: StorageAreaLike): Promise<ConnectionConfig> {
  const area = storage ?? defaultLocalStorage();
  await area.set({ [CONFIG_STORAGE_KEY]: config });
  return config;
}

interface GrantChange {
  permissions?: PermissionsLike;
  requestedUrl?: string;
  recheck?: boolean;
}

function usesOrigin(config: ConnectionConfig, url: string): boolean {
  return Boolean(config.token) && originPattern(config.server_url) === originPattern(url);
}

// Keep the comparison, write and grant cleanup together across panels and the
// worker. The native prompt must run before acquiring this lock (user gesture).
async function changeConfig(
  storage: StorageAreaLike | undefined,
  update: (current: ConnectionConfig) => ConnectionConfig,
  expected?: ConnectionConfig,
  grant?: GrantChange,
): Promise<ConnectionConfig> {
  const action = async () => {
    const current = await loadConfig(storage);
    let next: ConnectionConfig;
    try {
      if (expected && !sameConnection(current, expected)) {
        throw new ConfigError("connection_changed", "Pairing changed. Check the current connection.");
      }
      // Another panel may have released this grant while we waited for the lock.
      if (grant?.requestedUrl && grant.recheck &&
          !await hasOriginPermission(grant.requestedUrl, grant.permissions).catch(() => false)) {
        throw new ConfigError("host_permission_required", "Confirm server access again.");
      }
      next = await persist(update(current), storage);
    } catch (error) {
      if (grant?.requestedUrl && !usesOrigin(current, grant.requestedUrl)) {
        await removeOriginPermission(grant.requestedUrl, grant.permissions);
      }
      throw error;
    }
    if (grant && current.token && !usesOrigin(next, current.server_url)) {
      await removeOriginPermission(current.server_url, grant.permissions);
    }
    return next;
  };
  if (globalThis.navigator?.locks) return await navigator.locks.request(CONFIG_STORAGE_KEY, action);
  return action();
}

/** Validate and store server URL + PAT. `connected` starts false until a connection test passes. */
export async function saveConfig(
  input: SaveConfigInput,
  storage?: StorageAreaLike,
  expected?: ConnectionConfig,
  grant?: Pick<GrantChange, "permissions" | "recheck">,
): Promise<ConnectionConfig> {
  const serverUrl = normalizeServerUrl(input.server_url);
  const token = validatePat(input.token);
  const connected = input.connected === true;
  const config: ConnectionConfig = {
    schema_version: CONFIG_SCHEMA_VERSION,
    server_url: serverUrl,
    token,
    connected,
    connected_at: connected ? (input.connected_at ?? new Date().toISOString()) : null,
    project_id: connected && typeof input.project_id === "string" ? input.project_id : null,
    profile: connected ? sanitizeProfile(input.profile ?? null) : null,
    projects: connected ? sanitizeProjects(input.projects ?? []) : [],
  };
  return changeConfig(storage, () => config, expected, grant && { ...grant, requestedUrl: serverUrl });
}

/** Update connection state after a connection test; keeps server URL + token. */
export async function setConnectionState(
  state: {
    connected: boolean;
    connected_at?: string | null;
    project_id?: string | null;
    profile?: ConnectionProfile | null;
    projects?: ProjectOption[];
  },
  storage?: StorageAreaLike,
  expected?: ConnectionConfig,
): Promise<ConnectionConfig> {
  return changeConfig(storage, current => connectedConfig(current, state), expected);
}

function connectedConfig(current: ConnectionConfig, state: Parameters<typeof setConnectionState>[0]): ConnectionConfig {
  const connected = state.connected === true && current.token !== "";
  const projects = connected ? sanitizeProjects(state.projects ?? current.projects) : [];
  let projectId = connected && typeof state.project_id === "string" ? state.project_id : null;
  if (projectId && projects.length > 0 && !projects.some((project) => project.id === projectId)) {
    projectId = projects[0]?.id ?? null;
  }
  if (connected && !projectId && projects.length > 0) projectId = projects[0]?.id ?? null;
  const next: ConnectionConfig = {
    ...current,
    connected,
    connected_at: connected && typeof state.connected_at === "string" ? state.connected_at : null,
    project_id: projectId,
    profile: connected ? sanitizeProfile(state.profile ?? current.profile) : null,
    projects,
  };
  return next;
}

/** Update only the selected project (must be in the cached allowlist when projects exist). */
export async function setSelectedProject(
  projectId: string | null,
  storage?: StorageAreaLike,
  expected?: ConnectionConfig,
): Promise<ConnectionConfig> {
  return changeConfig(storage, current => selectedConfig(current, projectId), expected);
}

function selectedConfig(current: ConnectionConfig, projectId: string | null): ConnectionConfig {
  let nextId = projectId;
  if (nextId !== null) {
    if (typeof nextId !== "string" || !nextId.trim()) {
      throw new ConfigError("validation_failed", "A project id is required.");
    }
    nextId = nextId.trim();
    if (current.projects.length === 0) {
      throw new ConfigError("validation_failed", "Connect Atrium to load available projects.");
    }
    if (!current.projects.some((project) => project.id === nextId)) {
      throw new ConfigError("validation_failed", "Project is not available to this connection.");
    }
  }
  return { ...current, project_id: nextId };
}

/** Clear token and connection state; keep the server URL for convenience. */
export async function disconnectConfig(
  storage?: StorageAreaLike, expected?: ConnectionConfig, permissions?: PermissionsLike,
): Promise<ConnectionConfig> {
  return changeConfig(storage, current => ({
    schema_version: CONFIG_SCHEMA_VERSION,
    server_url: current.server_url,
    token: "",
    connected: false,
    connected_at: null,
    project_id: null,
    profile: null,
    projects: [],
  }), expected, { permissions });
}

/** Safe view for UI/tests: never includes token material. */
export function configForDisplay(config: ConnectionConfig): {
  server_url: string;
  connected: boolean;
  has_token: boolean;
  connected_at: string | null;
  project_id: string | null;
  profile: ConnectionProfile | null;
  projects: ProjectOption[];
} {
  return {
    server_url: config.server_url,
    connected: config.connected,
    has_token: config.token !== "",
    connected_at: config.connected_at,
    project_id: config.project_id,
    profile: config.profile ? { ...config.profile, scopes: [...config.profile.scopes] } : null,
    projects: config.projects.map((project) => ({ ...project })),
  };
}

export interface PermissionsLike {
  contains(query: { origins: string[] }): Promise<boolean>;
  request(query: { origins: string[] }): Promise<boolean>;
  remove?(query: { origins: string[] }): Promise<boolean>;
}

function defaultPermissions(): PermissionsLike {
  const permissions = (globalThis as { chrome?: typeof chrome }).chrome?.permissions;
  if (!permissions) throw new Error("Browser permissions API is unavailable.");
  return permissions as unknown as PermissionsLike;
}

/** Whether the extension already holds the host permission for this Atrium origin. */
export async function hasOriginPermission(
  serverUrl: string,
  permissions: PermissionsLike = defaultPermissions(),
): Promise<boolean> {
  return permissions.contains({ origins: [originPattern(serverUrl)] });
}

/** Request host permission for the configured Atrium origin only (call from a user gesture). */
export async function requestOriginPermission(
  serverUrl: string,
  permissions: PermissionsLike = defaultPermissions(),
): Promise<boolean> {
  return permissions.request({ origins: [originPattern(serverUrl)] });
}

/** A permission API failure must never turn a committed config change into a failed save. */
export async function removeOriginPermission(
  serverUrl: string,
  permissions?: PermissionsLike,
): Promise<boolean> {
  try {
    permissions ??= defaultPermissions();
    if (!permissions.remove) return false;
    return await permissions.remove({ origins: [originPattern(serverUrl)] });
  } catch {
    return false;
  }
}

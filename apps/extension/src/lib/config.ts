/**
 * Extension connection config: one Atrium server URL + scoped PAT (docs/CONTRACTS.md §3.2).
 * Stored only in chrome.storage.local (never sync, never exported). The token is never logged
 * or rendered back into the UI. Additional non-secret profile/project metadata is cached so the
 * side panel can offer a bounded project/role picker while offline.
 */
import { defaultLocalStorage, type StorageAreaLike } from "./storage.ts";

export const CONFIG_STORAGE_KEY = "atrium.config.v1";
export const CONFIG_SCHEMA_VERSION = 1 as const;
/** Matches .env.example ATRIUM_BIND default; placeholder until the user enters their server. */
export const DEFAULT_SERVER_URL = "http://127.0.0.1:8080";
export const MAX_CACHED_PROJECTS = 100;

/** PAT format from docs/CONTRACTS.md §3.2: atr_pat_<43 base62/url-safe chars>. */
export const PAT_PATTERN = /^atr_pat_[A-Za-z0-9_-]{43}$/;

/** Admin-level scopes that must never be stored in the extension (least-privilege PAT). */
export const FORBIDDEN_EXTENSION_SCOPES = ["ops:admin", "ops:read", "token:manage", "audit:read"] as const;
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
        "Use a least-privilege PAT without admin scopes (ops:admin, token:manage, audit:read).",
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

async function persist(config: ConnectionConfig, storage?: StorageAreaLike): Promise<ConnectionConfig> {
  const area = storage ?? defaultLocalStorage();
  await area.set({ [CONFIG_STORAGE_KEY]: config });
  return config;
}

/** Validate and store server URL + PAT. `connected` starts false until a connection test passes. */
export async function saveConfig(
  input: SaveConfigInput,
  storage?: StorageAreaLike,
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
  return persist(config, storage);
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
): Promise<ConnectionConfig> {
  const current = await loadConfig(storage);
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
  return persist(next, storage);
}

/** Update only the selected project (must be in the cached allowlist when projects exist). */
export async function setSelectedProject(
  projectId: string | null,
  storage?: StorageAreaLike,
): Promise<ConnectionConfig> {
  const current = await loadConfig(storage);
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
  return persist({ ...current, project_id: nextId }, storage);
}

/** Clear token and connection state; keep the server URL for convenience. */
export async function disconnectConfig(storage?: StorageAreaLike): Promise<ConnectionConfig> {
  const current = await loadConfig(storage);
  const next: ConnectionConfig = {
    schema_version: CONFIG_SCHEMA_VERSION,
    server_url: current.server_url,
    token: "",
    connected: false,
    connected_at: null,
    project_id: null,
    profile: null,
    projects: [],
  };
  return persist(next, storage);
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

/** Best-effort removal of the origin permission on disconnect. */
export async function removeOriginPermission(
  serverUrl: string,
  permissions: PermissionsLike = defaultPermissions(),
): Promise<boolean> {
  if (!permissions.remove) return false;
  try {
    return await permissions.remove({ origins: [originPattern(serverUrl)] });
  } catch {
    return false;
  }
}
